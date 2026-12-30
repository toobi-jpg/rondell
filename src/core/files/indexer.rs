// The indexer's thread, one at a time (RUNNING), in Windows' background mode (low CPU, I/O and memory priority). First a
// walk of every root, compared with the index by path, size and time: new and changed files go in (names and paths are
// searchable as soon as each 2,000 are committed), files that are gone go out. Then the watchers' changes, each folder
// once it has been quiet for QUIET, and the files to read and embed, newest first, through a pipeline (work): reader
// threads read each file's text (text.rs) while requests of BATCH texts (files and their chunks) embed on indexing's own server
// (builtin::embed_for_index) and this thread, the index's only writer, writes what comes back; at the gate's pace
// (gate.rs): while the PC is in use one reader and one small request at a time, else as many as the disk and the
// device take. Without the embedding model it reads only, and embeds once the model is there. Counts go to the
// shared status; names and contents never go to the log.
use std::{
    collections::{HashMap, HashSet, VecDeque},
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
        Condvar, Mutex,
    },
    time::{Duration, Instant},
};

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadInformation, SetThreadPriority, ThreadPowerThrottling, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
    THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE,
};

use super::{
    db::{self, Db, Known, NewFile},
    gate::{Gate, Level, Pace, Why, HIGH, IDLE_AFTER},
    rank, rules, text,
    walk::{self, Found, Stats},
    watch, Config,
};
use serde_json::Value;

use crate::{
    core::{builtin, CancelToken},
    store,
};

// Files per embedding request: under a second of embedding from 2 threads up, so a pause comes quickly; on the CPU at
// the low pace (one thread) fewer, so a request is as short
const BATCH: usize = 32;
const BATCH_LOW_CPU: usize = 8;
// Requests in flight on a graphics card: the server reads the next one while the card runs one (on the CPU one: a second
// only made each wait longer). At the low pace one, and on a card at least LOW_GAP between them (~120 files a second,
// a quarter of a core)
const IN_FLIGHT: usize = 2;
const LOW_GAP: Duration = Duration::from_millis(200);
// Snippet readers at the high pace: most of a read is waiting (for the disk, or an antivirus scanning the file as it's
// opened); a disk without a seek penalty takes many at once, a hard disk or a share few. One at the low pace.
const READERS_SSD: usize = 8;
const READERS_HDD: usize = 2;
// Files taken from the index at a time to read and embed
const FETCH: usize = 256;
// How often the pipeline asks the gate (and whether a rescan is due), and commits what it wrote (searches see it)
const ASK_EVERY: Duration = Duration::from_millis(20);
const COMMIT_AFTER: Duration = Duration::from_secs(1);
// A changed folder is rescanned once nothing in it changed for this long
const QUIET: Duration = Duration::from_secs(3);
// With nothing to do the indexer waits for a wake (wake()) or for what comes due by itself (next_due), at most this long
const IDLE_WAIT: Duration = Duration::from_secs(30);
// How often the embedding model's files are looked for (embed_ready)
const MODEL_CHECK: Duration = Duration::from_secs(30);
// After the embedding failed (the server didn't start, the model went away): then twice as long each time it fails
// again, up to RETRY_MAX
const RETRY: Duration = Duration::from_secs(60);
const RETRY_MAX: Duration = Duration::from_secs(3600);
// How long a batch's embeddings may take, a load of the model included
const EMBED_WAIT: Duration = Duration::from_secs(120);
const COMMIT_EVERY: usize = 2000;
// The status's files a second are counted over this long
const RATE_OVER: Duration = Duration::from_secs(10);
// At the low pace a picture's OCR starts this long after the last one ended (the helper runs at idle priority)
const OCR_GAP: Duration = Duration::from_millis(500);
// Pictures with text read before the pipeline embeds them, and pictures taken from the index at a time
const OCR_BATCH: usize = 32;
const OCR_LIST: usize = 256;
// No OCR recognizer is installed: looked for again after this long
const NO_RECOGNIZER: Duration = Duration::from_secs(600);
// A PDF whose read ran late is read again at the next start, or this long after the last one ran late once there's
// nothing else to do
const LATE_AGAIN: Duration = Duration::from_secs(600);
// Idle, the index's free pages are given back a step at a time (compact), at the low pace this long apart; a failed
// step or VACUUM isn't tried again for COMPACT_RETRY
const COMPACT_GAP: Duration = Duration::from_millis(500);
const COMPACT_RETRY: Duration = Duration::from_secs(3600);
// The one VACUUM of an older index goes at the low pace too (on battery as files.battery lets it read, other programs
// busy) once there was no input for this long; at the high pace at once
const VACUUM_IDLE: Duration = Duration::from_secs(180);
// A WAL a search kept from being cut after compacting is tried again at an idle pass this long after
const TRUNCATE_RETRY: Duration = Duration::from_secs(60);
// Files an idle call of regram looks at (an index from before the keyword grams, once), each batch one short write,
// at the low pace COMPACT_GAP apart
const GRAMS_BATCH: usize = 256;

// The indexer that has the index; a new one waits for the old one to stop
pub static RUNNING: Mutex<()> = Mutex::new(());

// One indexer test at a time, from start to end: with RUNNING alone, a test's time limits also count the indexers queued
// ahead of it, and one that checks RUNNING is free can find another test's indexer there
#[cfg(test)]
pub fn test_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

// Wakes an idle indexer (a watcher marked a new folder, the user's pause changed, a stop). A count: a wake between the
// indexer's look for work and its wait isn't lost.
static WAKES: Mutex<u64> = Mutex::new(0);
static WAKE: Condvar = Condvar::new();

pub fn wake() {
    *WAKES.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    WAKE.notify_all();
}

fn wakes() -> u64 {
    *WAKES.lock().unwrap_or_else(|e| e.into_inner())
}

// The thread's CPU, disk and memory priority low while it lives
pub struct Background;

impl Background {
    pub fn begin() -> Background {
        // Not in a test: any busy thread on the PC starves a background one, and tests wait for its work by the clock
        if cfg!(test) {
            return Background;
        }
        Background::always()
    }

    fn always() -> Background {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
        Background
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
        }
    }
}

// The thread's EcoQoS: on, Windows runs it on efficient cores at a low clock (Windows 11; a no-op before); off, Windows
// decides
fn eco(on: bool) {
    let mask = if on { THREAD_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
    let state = THREAD_POWER_THROTTLING_STATE { Version: THREAD_POWER_THROTTLING_CURRENT_VERSION, ControlMask: mask, StateMask: mask };
    let size = std::mem::size_of::<THREAD_POWER_THROTTLING_STATE>() as u32;
    let _ = unsafe { SetThreadInformation(GetCurrentThread(), ThreadPowerThrottling, &state as *const _ as _, size) };
}

pub fn run(cfg: Config, cancel: CancelToken) {
    let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if cancel.is_cancelled() {
        return;
    }
    let _bg = Background::begin();
    let db = match db::open(&cfg.db) {
        Ok(db) => db,
        Err(e) => {
            crate::log(&format!("file search: {e}"));
            super::set_status(&cfg, |s| {
                s.state = "error";
                s.error = e.clone();
            });
            return;
        }
    };
    if let Err(e) = db.retry_pictures().and_then(|_| db.retry_late()) {
        crate::log(&format!("file search: {e}"));
    }
    let roots = walk_roots(&cfg.roots);
    let excludes = rules::Excludes::new(cfg.excludes.iter().map(String::as_str));
    let mut ix = Indexer {
        cfg,
        cancel,
        db,
        roots,
        excludes,
        kept: HashMap::new(),
        dirty: Default::default(),
        extract: text::Extractors::default(),
        known: known_folders(),
        projects: HashMap::new(),
        ocr_at: None,
        ocr_off: None,
        ocr_done: 0,
        ocr_total: 0,
        pictures_due: true,
        late_at: None,
        gate: Gate::default(),
        compacting: None,
        compact_off: None,
        wal_left: None,
        vacuum_at: None,
        vacuum_said: Vec::new(),
        grams_due: true,
        regramming: None,
        model_checked: None,
        model_ready: false,
        retry_at: None,
        retry_wait: RETRY,
        embed_error: None,
        pace: HIGH,
        readers: 0,
        rate: (Instant::now(), 0, 0.0),
    };
    ix.readers = if ix.roots.iter().all(|(_, r)| no_seek_penalty(r) == Some(true)) { READERS_SSD } else { READERS_HDD };
    ix.gate.idle_after = ix.cfg.idle_after;
    ix.gate.pace = ix.cfg.pace;
    ix.run();
}

// The roots walked and watched, (lowercase, as given): local ones only (store::local_root), whatever reached the config
fn walk_roots(roots: &[String]) -> Vec<(String, String)> {
    roots.iter().filter(|r| store::local_root(r)).map(|r| (r.to_lowercase(), r.clone())).collect()
}

pub struct Indexer {
    cfg: Config,
    cancel: CancelToken,
    db: Db,
    roots: Vec<(String, String)>, // (lowercase, as given)
    excludes: rules::Excludes,
    kept: HashMap<String, String>, // every folder walked: lowercase → as found
    dirty: watch::Shared,
    extract: text::Extractors,
    known: Vec<String>,              // Pictures, Desktop, Downloads, Documents (lowercase): the order pictures are read in
    projects: HashMap<String, bool>, // folders (lowercase) and whether they are in a game engine's project
    ocr_at: Option<Instant>,         // when the last picture was read (at the low pace, the next one waits OCR_GAP)
    ocr_off: Option<Instant>,        // no helper could start: no OCR before then
    ocr_done: i64,                   // pictures read since some were left to read (the status's count)
    ocr_total: i64,                  // pictures there were to read then
    pictures_due: bool,              // files were read since none was left for the OCR (pictures_left)
    late_at: Option<Instant>,        // when a PDF's read last ran late (read again LATE_AGAIN after)
    gate: Gate,
    compacting: Option<(Instant, i64)>,   // a run of compact's steps: when it began, the free bytes then
    compact_off: Option<Instant>,         // compacting failed: not tried again before then
    wal_left: Option<Instant>,            // the WAL wasn't cut after compacting: tried again then
    vacuum_at: Option<Instant>,           // the VACUUM put off till the input's wait is over: the idle wait wakes then
    vacuum_said: Vec<&'static str>,       // the reasons it was put off for that were logged (each once a start)
    grams_due: bool,                      // the keyword rows may be from before the grams (regram): until it says none are
    regramming: Option<(Instant, usize)>, // a rebuild of them under way: when it began, the files looked at so far
    model_checked: Option<Instant>,
    model_ready: bool,
    retry_at: Option<Instant>,   // the embedding failed: not tried again before then
    retry_wait: Duration,        // the wait after the next failure
    embed_error: Option<String>, // why the last embedding failed (the Settings card says it until one works)
    pace: Pace,                  // the pace the pipeline runs at (or last ran at)
    readers: usize,              // readers at the high pace (the roots' disks)
    rate: (Instant, i64, f64),   // files done a second: since when it's counted, how many were done then, the last rate
}

// A file the walk found, into the index (new, changed or as it was). A cloud placeholder downloaded since keeps its
// size and time: it's read now (true). Any other file whose attributes alone changed is as it was.
fn put(db: &Db, known: &mut HashMap<String, Known>, f: &Found, root: &str) -> Result<bool, String> {
    let k = known.remove(&f.path.to_lowercase());
    if k.is_some_and(|k| k.size == f.size && k.mtime == f.mtime && !(k.cloud && !f.name_only)) {
        return Ok(false);
    }
    let here = k.is_some_and(|k| k.cloud && !f.name_only);
    let folder = walk::parent(&f.path).unwrap_or("");
    let (name_words, folder_words) = (rank::fts_text(&f.name), rank::fts_text(&rank::folder_words(folder, root)));
    let nf = NewFile {
        path: &f.path,
        folder,
        name: &f.name,
        ext: &f.ext,
        kind: rules::kind(&f.ext),
        size: f.size,
        mtime: f.mtime,
        state: if f.name_only { db::READ } else { db::NEW },
        cloud: f.cloud,
        words: (&name_words, &folder_words),
    };
    match k {
        Some(k) => db.changed(k.id, &nf),
        None => db.insert(&nf).map(|_| ()),
    }
    .map(|_| here)
}

fn under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|r| r.starts_with('\\') || folder.ends_with('\\'))
}

impl Indexer {
    fn run(&mut self) {
        for (_, root) in &self.roots {
            watch::start(root.clone(), self.dirty.clone(), self.cancel.clone());
        }
        let _ = self.cancel.on_cancel(wake);
        let mut walked = false;
        while !self.cancel.is_cancelled() {
            // SQLite found the index unreadable (an error since the last pass): it starts again empty and is walked again
            if db::take_unreadable() {
                self.start_again();
                walked = false;
                continue;
            }
            let seen = wakes();
            super::trim_cache();
            if super::paused() {
                self.rate = (Instant::now(), -1, 0.0);
                self.status(|s| (s.state, s.why, s.level, s.rate) = ("paused", Some(Why::Paused), Level::Off.key(), 0.0));
                self.extract = text::Extractors::default();
                self.wait(seen, Instant::now() + IDLE_WAIT);
                continue;
            }
            if !walked {
                walked = self.walk_all();
                continue;
            }
            self.rescans();
            // Without the embedding model (or while it waits after a failure, or the pace allows no model) only files
            // to read are work: the rest is done as far as it can be
            let ready = self.embed_ready();
            let some = self.db.pending(ready).unwrap_or(false);
            let pictures = !some && self.ocr_off.is_none_or(|t| Instant::now() >= t) && self.pictures_left();
            // Nothing to read, embed or OCR: done whatever the pace, so the gate isn't asked (but to give the file's
            // free pages back: compact); it waits for work
            if !some && !pictures {
                if self.late_due() {
                    continue;
                }
                if super::shared().status.state != "done" {
                    self.counts("done");
                }
                self.extract = text::Extractors::default();
                if self.regram(seen) || self.compact(seen) {
                    continue;
                }
                let until = self.next_due();
                self.wait(seen, until);
                continue;
            }
            crate::perf::count("index.gate");
            let pace = self.gate.check();
            let embed = ready && pace.models;
            let todo = if embed == ready { some } else { self.db.pending(embed).unwrap_or(false) };
            if !todo {
                // The text in pictures and scanned PDFs once the rest is read (and embedded, with the model): never while
                // it's off, on battery or short of memory
                if pace.level != Level::Off && pace.models && pictures {
                    if let Err(e) = self.pictures(pace) {
                        crate::log(&format!("file search: {e}"));
                        self.status(|s| (s.state, s.error) = ("error", e.clone()));
                        self.cancel.sleep(Duration::from_secs(10));
                    }
                    continue;
                }
                // Only embedding is left, and the pace allows no model (battery, little memory): it waits
                if ready && !embed && self.db.pending(true).unwrap_or(false) {
                    let why = if pace.why == Some(Why::Battery) { pace.why } else { Some(Why::Memory) };
                    self.rate = (Instant::now(), -1, 0.0);
                    self.status(|s| (s.state, s.why, s.level, s.rate) = ("paused", why, Level::Off.key(), 0.0));
                } else if super::shared().status.state != "done" {
                    self.counts("done");
                }
                self.extract = text::Extractors::default();
                // Work the pace holds back: the gate is asked again in a second
                self.wait(seen, Instant::now() + Duration::from_secs(1));
                continue;
            }
            if pace.level == Level::Off {
                self.rate = (Instant::now(), -1, 0.0);
                self.status(|s| (s.state, s.why, s.level, s.rate) = ("paused", pace.why, Level::Off.key(), 0.0));
                self.extract = text::Extractors::default();
                self.cancel.sleep(Duration::from_secs(2));
                continue;
            }
            let worked = self.work(pace, embed);
            // What it read may be a picture or a scanned PDF
            self.pictures_due = true;
            if let Err(e) = worked {
                crate::log(&format!("file search: {e}"));
                self.status(|s| (s.state, s.error) = ("error", e.clone()));
                self.cancel.sleep(Duration::from_secs(10));
            }
        }
    }

    // Until a wake since `seen` (wakes()), the stop or `until`
    fn wait(&self, seen: u64, until: Instant) {
        let mut n = WAKES.lock().unwrap_or_else(|e| e.into_inner());
        while *n == seen && !self.cancel.is_cancelled() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            n = WAKE.wait_timeout(n, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    // When work comes due by itself while idle: a marked folder is quiet, a failed embedding's or the OCR's wait ends,
    // the missing embedding model's files are looked for again, late PDFs are read again, the VACUUM may go; IDLE_WAIT
    // at the latest
    fn next_due(&self) -> Instant {
        let now = Instant::now();
        let quiet = watch::lock(&self.dirty).dirs.values().map(|(_, t)| *t + QUIET).min();
        let model = self.model_checked.filter(|_| !self.model_ready).map(|t| t + MODEL_CHECK);
        let ends = [self.retry_at, self.ocr_off, model, self.late_at.map(|t| t + LATE_AGAIN), self.wal_left, self.vacuum_at];
        let ends = ends.into_iter().flatten().filter(|&t| t > now);
        quiet.into_iter().chain(ends).fold(now + IDLE_WAIT, Instant::min)
    }

    // With nothing else to do, LATE_AGAIN after a PDF's read last ran late: the late ones are read again (each counts
    // its tries: db::LATE_TRIES); true: some are
    fn late_due(&mut self) -> bool {
        if self.late_at.is_none_or(|t| t.elapsed() < LATE_AGAIN) {
            return false;
        }
        self.late_at = None;
        self.db.retry_late().is_ok_and(|n| n > 0)
    }

    // Idle: the free pages deleted rows left in the index's file given back to the disk (db::Pages::due), one step a
    // call, so the loop looks for work, a pause or a stop between steps. Only at a pace that reads (never at Off; on
    // battery as files.battery says), at the low pace COMPACT_GAP apart. The one VACUUM that switches an older file to
    // steps goes only as vacuum_now allows (may_vacuum), and rolls back at a stop, a pause or the pace going Off
    // (vacuum_stop): tried again then, not after COMPACT_RETRY. true: a step ran
    fn compact(&mut self, seen: u64) -> bool {
        if self.wal_left.take_if(|t| Instant::now() >= *t).is_some() {
            self.truncate();
        }
        if self.compact_off.is_some_and(|t| Instant::now() < t) {
            return false;
        }
        let Ok(p) = self.db.pages() else { return false };
        let Some(due) = p.due(self.compacting.is_some()) else {
            if let Some((t, free)) = self.compacting.take() {
                gave_back(t, free, p.size);
                self.truncate();
            }
            return false;
        };
        let pace = self.gate.check();
        let go = match due {
            db::Compact::Vacuum => self.may_vacuum(pace, &p),
            db::Compact::Step => pace.level != Level::Off,
        };
        if !go {
            return false;
        }
        let low = pace.level == Level::Low;
        eco(low);
        let t = Instant::now();
        let r = match due {
            db::Compact::Vacuum => self.db.vacuum(self.vacuum_stop()).inspect(|&done| {
                if !done {
                    crate::log("file search: the index's compaction stopped");
                    return;
                }
                let mb = |b: i64| b >> 20;
                crate::log(&format!(
                    "file search: the index compacted from {} to {} MB ({} pages given back) in {} ms",
                    mb(p.all * p.size),
                    mb(p.data()),
                    p.free,
                    t.elapsed().as_millis()
                ));
                self.truncate();
            }),
            db::Compact::Step => {
                self.compacting.get_or_insert((t, p.free * p.size));
                self.db.reclaim(&p).map(|_| true)
            }
        };
        eco(false);
        if r == Ok(false) {
            return false;
        }
        if let Err(e) = r {
            crate::log(&format!("file search: {e}"));
            // What the run gave back before the failure
            if let Some((t, free)) = self.compacting.take() {
                let left = self.db.pages().map_or(free, |q| q.free * q.size);
                if free > left {
                    gave_back(t, free - left, p.size);
                }
            }
            self.compact_off = Some(Instant::now() + COMPACT_RETRY);
            return false;
        }
        if low {
            self.wait(seen, Instant::now() + COMPACT_GAP);
        }
        true
    }

    // Whether the VACUUM may go now (vacuum_now; room: the file's data free twice on its disk, for the copy and the
    // WAL). Put off for input, the idle wait wakes when that wait is over; each reason a start puts it off for is logged
    // once
    fn may_vacuum(&mut self, pace: Pace, p: &db::Pages) -> bool {
        let Err((why, wait)) = vacuum_now(pace, self.gate.idle(), room(&self.cfg.db, 2 * p.data())) else { return true };
        self.vacuum_at = wait.map(|w| Instant::now() + w);
        if !self.vacuum_said.contains(&why) {
            self.vacuum_said.push(why);
            crate::log(&format!("file search: the index's compaction waits ({why})"));
        }
        false
    }

    // What stops the VACUUM midway (asked as SQLite runs it): the stop (Delete index waits for it), the user's pause, or
    // the pace going Off (a gate of its own: this one is the loop's)
    fn vacuum_stop(&self) -> impl FnMut() -> bool + Send + 'static {
        let cancel = self.cancel.clone();
        let mut gate = Gate::default();
        (gate.idle_after, gate.pace, gate.away) = (self.gate.idle_after, self.gate.pace, self.gate.away);
        move || cancel.is_cancelled() || super::paused() || gate.check().level == Level::Off
    }

    // The WAL compacting went through cut to nothing; a search still on an older snapshot keeps it for an idle pass
    // TRUNCATE_RETRY later (later checkpoints cut it to db's WAL_LIMIT meanwhile)
    fn truncate(&mut self) {
        match self.db.checkpoint() {
            Ok(true) => {}
            Ok(false) => self.wal_left = Some(Instant::now() + TRUNCATE_RETRY),
            Err(e) => crate::log(&format!("file search: {e}")),
        }
    }

    // Idle, once for an index from before the keyword grams: GRAMS_BATCH files' keyword rows written again from what it
    // stores (db::Db::regram), a batch a call, so the loop looks for work, a pause or a stop between them; a search reads
    // the rows not yet written as before (rank::fts_any still asks for a run as written). Only at a pace that reads, at
    // the low pace COMPACT_GAP apart; a failure leaves it until the next start. true: a batch ran, more are left
    fn regram(&mut self, seen: u64) -> bool {
        if !self.grams_due {
            return false;
        }
        let pace = self.gate.check();
        if pace.level == Level::Off {
            return false;
        }
        let low = pace.level == Level::Low;
        eco(low);
        let t = Instant::now();
        let more = self.db.regram(GRAMS_BATCH, |p| self.root_of(p).unwrap_or("").to_string());
        eco(false);
        match more {
            Ok((more, looked)) => {
                self.grams_due = more;
                self.regramming.get_or_insert((t, 0)).1 += looked;
                // Done: one line for the whole rebuild (none for an index that had the grams)
                if let Some((t, n)) = self.regramming.take_if(|_| !more).filter(|r| r.1 > 0) {
                    crate::log(&format!(
                        "file search: the keyword rows rebuilt for Chinese, Japanese and Thai over {n} files in {} ms",
                        t.elapsed().as_millis()
                    ));
                }
            }
            Err(e) => {
                crate::log(&format!("file search: {e}"));
                (self.grams_due, self.regramming) = (false, None);
                return false;
            }
        }
        if self.grams_due && low {
            self.wait(seen, Instant::now() + COMPACT_GAP);
        }
        self.grams_due
    }

    // A replaced indexer (stopping) no longer speaks for file search
    fn status(&self, f: impl FnOnce(&mut super::Status)) {
        if !self.cancel.is_cancelled() {
            super::set_status(&self.cfg, f);
        }
    }

    // The counts from the index, in this state (while indexing: at the pipeline's pace, and why it isn't high)
    fn counts(&mut self, state: &'static str) {
        let c = self.db.counts().unwrap_or_default();
        let model = self.model_ready;
        let embed_error = self.embed_error.clone().unwrap_or_default();
        // Files done a second over the last RATE_OVER (embedded, or read without the model)
        let got = if model { c.2 } else { c.1 };
        let (since, then, mut rate) = self.rate;
        // (then < 0: it was paused; counted again from now)
        if state != "indexing" || then < 0 {
            (self.rate, rate) = ((Instant::now(), got, 0.0), 0.0);
        } else if since.elapsed() >= RATE_OVER {
            rate = (got - then).max(0) as f64 / since.elapsed().as_secs_f64();
            self.rate = (Instant::now(), got, rate);
        }
        let (why, level) = if state == "indexing" { (self.pace.why, self.pace.level.key()) } else { (None, "") };
        self.status(|s| {
            (s.state, s.why, s.model, s.level, s.rate) = (state, why, model, level, rate);
            (s.files, s.read, s.embedded) = c;
            if state != "error" {
                s.error = embed_error;
            }
        });
    }

    fn root_of(&self, path: &str) -> Option<&str> {
        let p = path.to_lowercase();
        self.roots.iter().find(|(l, _)| p == *l || under(&p, l)).map(|(_, r)| r.as_str())
    }

    // Every root, compared with the index; false: cancelled
    fn walk_all(&mut self) -> bool {
        self.status(|s| (s.state, s.found, s.why) = ("walking", 0, None));
        let mut known = match self.db.known() {
            Ok(k) => k,
            Err(e) => {
                self.status(|s| (s.state, s.error) = ("error", e.clone()));
                return true;
            }
        };
        self.kept.clear();
        let mut failed: Vec<String> = Vec::new();
        let mut errors = 0usize;
        let mut found = 0usize;
        let mut here = 0usize; // cloud files the index has name only that are here now
        let mut stats = Stats::default();
        let (db, kept, excludes, cancel, cfg) = (&self.db, &mut self.kept, &self.excludes, &self.cancel, &self.cfg);
        for (lower, root) in &self.roots {
            let _ = db.c.execute_batch("BEGIN");
            let mut n = 0usize;
            let res = walk::walk(root, true, excludes, cancel, &mut stats, |dir, listing| {
                kept.insert(dir.to_lowercase(), dir.to_string());
                for f in &listing.files {
                    match put(db, &mut known, f, root) {
                        Ok(again) => here += again as usize,
                        Err(_) => errors += 1,
                    }
                    n += 1;
                    if n.is_multiple_of(COMMIT_EVERY) {
                        let _ = db.c.execute_batch("COMMIT; BEGIN");
                        if !cancel.is_cancelled() {
                            super::set_status(cfg, |s| s.found = found + n);
                        }
                    }
                }
            });
            let _ = db.c.execute_batch("COMMIT");
            found += n;
            match res {
                Ok(true) => {}
                Ok(false) => return false,
                Err(e) => {
                    crate::log(&format!("file search: a root couldn't be listed ({e})"));
                    failed.push(lower.clone());
                }
            }
        }
        // Not found again: gone (unless its root or a folder above it couldn't be listed now, or only in part, or it's
        // under no root any more and was kept)
        failed.extend(stats.failed.iter().map(|f| f.to_lowercase()));
        let _ = db.c.execute_batch("BEGIN");
        for (p, k) in &known {
            if !failed.iter().any(|r| under(p, r)) && db.delete(k.id).is_err() {
                errors += 1;
            }
        }
        let _ = db.c.execute_batch("COMMIT");
        if errors > 0 {
            crate::log(&format!("file search: {errors} files couldn't be written to the index"));
        }
        if here > 0 {
            crate::log(&format!("file search: {here} files name only while in the cloud are here now: read again"));
        }
        self.counts("indexing");
        true
    }

    // The index SQLite can't read (not a database, malformed): a cache, so its files go and it starts empty (N50: this
    // thread only). A search holding the file a moment keeps it: tried again in 10 s.
    fn start_again(&mut self) {
        crate::log("file search: the index was unreadable; it starts again");
        while !self.cancel.is_cancelled() {
            // Its connection goes first: Windows deletes no open file
            if let Ok(none) = rusqlite::Connection::open_in_memory() {
                self.db.c = none;
            }
            match db::remove(&self.cfg.db).and_then(|_| db::open(&self.cfg.db)) {
                Ok(db) => {
                    self.db = db;
                    (self.regramming, self.compacting, self.wal_left, self.vacuum_at) = (None, None, None, None);
                    (self.ocr_done, self.ocr_total, self.pictures_due) = (0, 0, true);
                    // the new file's ids start at 1 again: a search never reads the old file's vectors against them
                    *super::vectors() = None;
                    super::GEN.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                Err(e) => {
                    crate::log(&format!("file search: {e}"));
                    self.status(|s| (s.state, s.error) = ("error", e.clone()));
                    self.cancel.sleep(Duration::from_secs(10));
                }
            }
        }
    }

    // Folders the watchers marked, once they're quiet; a root that overflowed is walked again
    fn rescans(&mut self) {
        let (again, dirs) = {
            let mut d = watch::lock(&self.dirty);
            let ready: Vec<String> = d.dirs.iter().filter(|(_, (_, t))| t.elapsed() >= QUIET).map(|(k, _)| k.clone()).collect();
            let dirs: Vec<String> = ready.iter().filter_map(|k| d.dirs.remove(k)).map(|(dir, _)| dir).collect();
            (std::mem::take(&mut d.roots), dirs)
        };
        if !again.is_empty() {
            self.walk_all();
            return;
        }
        if dirs.is_empty() {
            return;
        }
        let _ = self.db.c.execute_batch("BEGIN");
        for dir in dirs {
            if let Err(e) = self.rescan(&dir) {
                crate::log(&format!("file search: {e}"));
            }
        }
        let _ = self.db.c.execute_batch("COMMIT");
        // Only the counts: work() says "indexing" when the rescan left work, so one that found nothing new never flashes
        // "indexing" (and the page's Pause) between two "done"s
        let c = self.db.counts().unwrap_or_default();
        self.status(|s| (s.files, s.read, s.embedded) = c);
    }

    fn forget_under(&mut self, lower: &str) {
        self.kept.retain(|k, _| k != lower && !under(k, lower));
    }

    // One folder again (the nearest one the walk knows): its files, folders that went, new folders
    pub fn rescan(&mut self, dir: &str) -> Result<(), String> {
        let mut d = dir.to_string();
        while !self.kept.contains_key(&d.to_lowercase()) {
            match walk::parent(&d) {
                Some(p) if p.len() < d.len() => d = p.to_string(),
                _ => return Ok(()),
            }
        }
        let Some(root) = self.root_of(&d).map(str::to_string) else { return Ok(()) };
        let lower = d.to_lowercase();
        let is_root = lower == root.to_lowercase();
        let listing = walk::list(&d, is_root, &self.excludes, &mut Stats::default());
        let l = match listing {
            Ok(l) if l.gone.is_none() => l,
            // A root, or a folder that's there but can't be listed now (or only in part), is kept as it was
            _ if is_root => return Ok(()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Ok(()),
            _ => {
                self.db.delete_under(&d)?;
                self.forget_under(&lower);
                return Ok(());
            }
        };
        let mut known = self.db.known_in(&d)?;
        for f in &l.files {
            put(&self.db, &mut known, f, &root)?;
        }
        for k in known.values() {
            self.db.delete(k.id)?;
        }
        let listed: HashSet<String> = l.dirs.iter().map(|s| s.to_lowercase()).collect();
        let gone: Vec<(String, String)> = self
            .kept
            .iter()
            .filter(|(k, _)| walk::parent(k) == Some(lower.as_str()) && **k != lower && !listed.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (k, folder) in gone {
            self.db.delete_under(&folder)?;
            self.forget_under(&k);
        }
        let new: Vec<String> = l.dirs.iter().filter(|s| !self.kept.contains_key(&s.to_lowercase())).cloned().collect();
        for sub in &new {
            let (db, kept) = (&self.db, &mut self.kept);
            let mut none = HashMap::new();
            let _ = walk::walk(sub, false, &self.excludes, &self.cancel, &mut Stats::default(), |dir, listing| {
                kept.insert(dir.to_lowercase(), dir.to_string());
                for f in &listing.files {
                    let _ = put(db, &mut none, f, &root);
                }
            });
        }
        Ok(())
    }

    // Can files be embedded now? The model's files are looked for at most every 30 s; a failure waits (RETRY, then
    // longer). Another
    // model (or runtime, or server settings) than the vectors were made with: every vector is made again.
    fn embed_ready(&mut self) -> bool {
        if self.retry_at.is_some_and(|t| Instant::now() < t) {
            return false;
        }
        if self.model_checked.is_none_or(|t| t.elapsed() >= MODEL_CHECK) {
            self.model_checked = Some(Instant::now());
            let was = self.model_ready;
            self.model_ready = builtin::embed_model(&store::snapshot()).is_some_and(|m| m.3);
            if self.model_ready && !was {
                // A model downloaded again: tried at once
                (self.retry_at, self.retry_wait) = (None, RETRY);
                if let Ok((_, key)) = builtin::embedder() {
                    if self.db.meta("embedder").ok().flatten().is_some_and(|k| k != key) {
                        let _ = self.db.reset_vectors();
                    }
                    let _ = self.db.set_meta("embedder", &key);
                }
            }
        }
        self.model_ready
    }

    fn doc(&self, t: &db::Todo) -> String {
        let stem = t.name.rsplit_once('.').map_or(t.name.as_str(), |(s, _)| if s.is_empty() { t.name.as_str() } else { s });
        let folder = rank::folder_words(&t.folder, self.root_of(&t.path).unwrap_or(""));
        // What the model reads of it (its chunks hold the rest): the embedding request leaves file search's texts whole
        crate::pure::cut_chars(rank::doc_text(stem, &folder, &rules::type_label(&t.ext), t.mtime, &t.snippet).trim(), rank::DOC_TEXT).to_string()
    }

    // Its chunks as embedded: the name in words, then the chunk
    fn chunk_docs<'a>(&self, t: &'a db::Todo) -> impl Iterator<Item = String> + 'a {
        let stem = t.name.rsplit_once('.').map_or(t.name.as_str(), |(s, _)| if s.is_empty() { t.name.as_str() } else { s });
        let name = rank::spaced(stem);
        t.chunks.iter().map(move |(_, c)| format!("{name}\n{c}"))
    }

    // Is a rescan due (a folder the watchers marked is quiet, or a root overflowed)? The pipeline stops for it.
    fn rescan_due(&self) -> bool {
        let d = watch::lock(&self.dirty);
        !d.roots.is_empty() || d.dirs.values().any(|(_, t)| t.elapsed() >= QUIET)
    }

    // Is this folder in a game engine's project (it or a folder above it)? Each folder is looked at once.
    fn in_project(&mut self, folder: &str) -> bool {
        let key = folder.to_lowercase();
        if let Some(&p) = self.projects.get(&key) {
            return p;
        }
        let p = rules::engine_project(&walk::child_names(folder))
            || walk::parent(folder).filter(|up| up.len() < folder.len()).is_some_and(|up| self.in_project(up));
        self.projects.insert(key, p);
        p
    }

    // The next OCR_LIST pictures and scanned PDFs whose text the OCR reads, in its order (db::pictures: screenshots
    // first, newest first). Assets among them (rules::ocr_candidate, a game engine's project) are left, each once.
    fn picture_list(&mut self) -> Result<Vec<db::Picture>, String> {
        let next = self.db.pictures(rules::OCR_SIZE, &self.known, OCR_LIST)?;
        let mut list = Vec::new();
        self.db.c.execute_batch("BEGIN").map_err(|e| format!("File index: {e}"))?;
        for p in next {
            if p.ext == "pdf" || (rules::ocr_candidate(&p.path.to_lowercase(), &p.ext, p.size) && !self.in_project(&p.folder)) {
                list.push(p);
            } else {
                self.db.set_picture(p.id, db::PICTURE_LEFT)?;
                self.ocr_done += 1;
            }
        }
        self.db.c.execute_batch("COMMIT").map_err(|e| format!("File index: {e}"))?;
        Ok(list)
    }

    // Pictures left for the OCR? The index is asked only after files were read (pictures_due): with none left, an idle
    // tick doesn't read every file's row again
    fn pictures_left(&mut self) -> bool {
        self.pictures_due = self.pictures_due && db::pictures_left(&self.db.c, rules::OCR_SIZE);
        self.pictures_due
    }

    // What the OCR read in a picture (None: it couldn't, or it's too small) into its snippet and body, so it's found
    // and embedded by it; true: it had text. A scanned PDF keeps the little text it had.
    fn picture_text(&self, p: &db::Picture, got: Option<&str>) -> Result<bool, String> {
        let t = text::split(&got.map(|g| if p.ext == "pdf" { format!("{} {g}", p.snippet) } else { g.to_string() }).unwrap_or_default(), text::cap(&p.ext));
        self.db.c.execute_batch("BEGIN").map_err(|e| format!("File index: {e}"))?;
        if !t.snippet.is_empty() {
            let folder = rank::folder_words(&p.folder, self.root_of(&p.path).unwrap_or(""));
            let chunks = if rules::prose(&p.ext) && !t.body.is_empty() { rank::chunks(&format!("{} {}", t.snippet, t.body)) } else { Vec::new() };
            self.db.set_read(p.id, &t.snippet, &t.body, (&rank::fts_text(&p.name), &rank::fts_text(&folder)), &chunks)?;
        }
        self.db.set_picture(p.id, if got.is_some() { db::PICTURE_READ } else { db::PICTURE_LEFT })?;
        self.db.c.execute_batch("COMMIT").map_err(|e| format!("File index: {e}"))?;
        Ok(!t.snippet.is_empty())
    }

    // The text in pictures and scanned PDFs (OCR, picture_list's order): one at a time, at the low pace OCR_GAP apart.
    // A file reading would fetch (online-only, a network share's) is skipped until the next start. Returns once
    // OCR_BATCH had text (the pipeline embeds them), the list is done, or something holds it (another pace, a pause, a
    // stop, a due rescan, files to read, no recognizer, no helper).
    fn pictures(&mut self, pace: Pace) -> Result<(), String> {
        if self.ocr_done == 0 {
            self.ocr_total = db::pictures_count(&self.db.c, rules::OCR_SIZE);
        }
        let list = self.picture_list()?;
        let total = self.ocr_total.max(self.ocr_done + list.len() as i64);
        self.pace = pace;
        self.counts("indexing");
        let langs = crate::core::route::user_languages(&store::snapshot());
        let mut read = 0;
        for p in list {
            if pace.level == Level::Low {
                if let Some(wait) = self.ocr_at.map(|t| OCR_GAP.saturating_sub(t.elapsed())) {
                    self.cancel.sleep(wait);
                }
            }
            let now = self.gate.check();
            if self.cancel.is_cancelled()
                || super::paused()
                || (now.level, now.models) != (pace.level, pace.models)
                || self.rescan_due()
                || self.db.pending(false)?
            {
                break;
            }
            // Its attributes now, not the walk's: a cloud provider may have freed it up since, size and time unchanged
            if super::thumbs::may_fetch(&p.path) {
                self.db.set_picture(p.id, db::PICTURE_SKIPPED)?;
                self.ocr_done += 1;
                continue;
            }
            let op = if p.ext == "pdf" { "pdf-ocr" } else { "ocr" };
            let reply = self.extract.reply(&serde_json::json!({"op": op, "path": p.path, "langs": langs}), &self.cancel);
            self.ocr_at = Some(Instant::now());
            if self.cancel.is_cancelled() {
                break;
            }
            match outcome(reply, p.retry, self.extract.failed()) {
                Ocr::Text(got) => {
                    if self.picture_text(&p, got.as_deref())? {
                        read += 1;
                    }
                }
                Ocr::Late => self.db.set_picture(p.id, db::PICTURE_LATE)?,
                Ocr::Off(wait) => {
                    self.ocr_off = Some(Instant::now() + wait);
                    break;
                }
            }
            self.ocr_done += 1;
            let done = self.ocr_done;
            self.status(|s| s.ocr = (done, total));
            if read >= OCR_BATCH {
                break;
            }
        }
        if !self.pictures_left() {
            self.ocr_done = 0;
            self.status(|s| s.ocr = (0, 0));
        }
        self.counts("indexing");
        Ok(())
    }

    // The files to read and embed, all at once until none is left or something holds it (another pace, a pause, a stop,
    // a due rescan, a failed embedding): reader threads read snippets, requests embed BATCH files each, and this thread
    // keeps them fed and writes what comes back, as many of each as the pace allows. A hold starts nothing new: what's
    // in flight finishes (the file each reader is on, the requests sent), which is under a second.
    fn work(&mut self, pace: Pace, embed: bool) -> Result<(), String> {
        self.pace = pace;
        // Indexing's server on the CPU at this pace's threads (one started at the other pace goes; nothing uses it now)
        builtin::index_pace(pace.level == Level::Low);
        self.counts("indexing");
        let low = pace.level == Level::Low;
        let readers = if low { 1 } else { self.readers };
        // At the low pace (the PC in use) this thread, the readers and the requests on efficient cores too; at the high
        // pace EcoQoS made reading 6-11x slower
        eco(low);
        let settings = store::snapshot();
        let hold = AtomicBool::new(false);
        let (done_tx, done_rx) = mpsc::channel();
        let (read_tx, read_rx) = mpsc::sync_channel::<db::Todo>(readers * 2);
        let (embed_tx, embed_rx) = mpsc::sync_channel::<(Vec<db::Todo>, Vec<String>)>(IN_FLIGHT);
        let (read_rx, embed_rx) = (Mutex::new(read_rx), Mutex::new(embed_rx));
        let (extract, cancel) = (std::mem::take(&mut self.extract), self.cancel.clone());
        let r = std::thread::scope(|s| {
            for _ in 0..readers {
                let (done, hold, read_rx, extract, cancel) = (done_tx.clone(), &hold, &read_rx, &extract, &cancel);
                s.spawn(move || {
                    let _bg = Background::begin();
                    eco(low);
                    while let Ok(t) = recv(read_rx) {
                        // Held: what's queued goes back unread
                        if hold.load(Ordering::Relaxed) || cancel.is_cancelled() {
                            let _ = done.send(Done::Skipped(t.id));
                            continue;
                        }
                        // A panic (a file that trips the reader) tells the writer before it goes on to the scope, so the
                        // writer stops waiting and the indexer ends with the panic, as one thread did. Its attributes
                        // now, not the walk's: a file swapped for a link (or freed up) since is kept by name only
                        let read = || {
                            if super::thumbs::may_fetch(&t.path) {
                                text::Text::default()
                            } else {
                                text::read(&t.path, &t.ext, t.size.max(0) as u64, extract, cancel)
                            }
                        };
                        match catch_unwind(AssertUnwindSafe(read)) {
                            Ok(x) => {
                                let _ = done.send(read_done(t, x));
                            }
                            Err(p) => {
                                let _ = done.send(Done::Panicked);
                                resume_unwind(p);
                            }
                        }
                    }
                });
            }
            for _ in 0..if embed { IN_FLIGHT } else { 0 } {
                let (done, hold, embed_rx, settings, cancel) = (done_tx.clone(), &hold, &embed_rx, &settings, &cancel);
                s.spawn(move || {
                    let _bg = Background::begin();
                    eco(low);
                    while let Ok((todo, docs)) = recv(embed_rx) {
                        // Held: a request not sent yet isn't (its files stay read, embedded next time)
                        if hold.load(Ordering::Relaxed) || cancel.is_cancelled() {
                            let _ = done.send(Done::Unsent(todo));
                            continue;
                        }
                        match catch_unwind(AssertUnwindSafe(|| embed_docs(settings, &docs, cancel))) {
                            Ok(r) => {
                                let _ = done.send(Done::Embedded(todo, r));
                            }
                            Err(p) => {
                                let _ = done.send(Done::Panicked);
                                resume_unwind(p);
                            }
                        }
                    }
                });
            }
            drop(done_tx);
            // The senders go with feed: the threads end
            self.feed(read_tx, embed_tx, &done_rx, &hold, embed, readers)
        });
        self.extract = extract;
        eco(false);
        self.counts("indexing");
        r
    }

    // The pipeline's writer (work)
    fn feed(
        &mut self,
        read_tx: SyncSender<db::Todo>,
        embed_tx: SyncSender<(Vec<db::Todo>, Vec<String>)>,
        done: &Receiver<Done>,
        hold: &AtomicBool,
        mut embed: bool,
        readers: usize,
    ) -> Result<(), String> {
        let pace = self.pace;
        let low = pace.level == Level::Low;
        let mut sent = Instant::now().checked_sub(LOW_GAP).unwrap_or_else(Instant::now);
        let mut queue: VecDeque<db::Todo> = VecDeque::new();
        let mut taken: HashSet<i64> = HashSet::new(); // queued, being read, or waiting for or in an embedding
        let mut ready: Vec<db::Todo> = Vec::new(); // read, for the next request
        let (mut reading, mut embedding, mut more, mut vectors) = (0usize, 0usize, true, false);
        let (mut asked, mut committed) = (Instant::now(), Instant::now());
        self.db.c.execute_batch("BEGIN").map_err(|e| format!("File index: {e}"))?;
        let mut step = || -> Result<bool, String> {
            if !hold.load(Ordering::Relaxed) && asked.elapsed() >= ASK_EVERY {
                asked = Instant::now();
                crate::perf::count("index.gate");
                let now = self.gate.check();
                if self.cancel.is_cancelled() || super::paused() || (now.level, now.models) != (pace.level, pace.models) || self.rescan_due() {
                    hold.store(true, Ordering::Relaxed);
                }
            }
            let held = hold.load(Ordering::Relaxed);
            if !held {
                if more && queue.len() < FETCH / 2 {
                    let want = FETCH + taken.len();
                    let got = self.db.todo(want, embed)?;
                    more = got.len() == want;
                    queue.extend(got.into_iter().filter(|t| taken.insert(t.id)));
                }
                // Read only so far ahead of the embedding (it may be waiting for its server to load)
                // A file read holds its text (up to text::PROSE_TEXT) until it's written: so few are read ahead of the writer
                while ready.len() < FETCH && reading < readers * 3 {
                    let Some(mut t) = queue.pop_front() else { break };
                    if t.state == db::READ {
                        // Read before (a run that ended): its chunks wait in the index
                        if embed && rules::prose(&t.ext) {
                            t.chunks = self.db.chunks_todo(t.id)?;
                        }
                        ready.push(t);
                        continue;
                    }
                    match read_tx.try_send(t) {
                        Ok(()) => reading += 1,
                        Err(TrySendError::Full(t) | TrySendError::Disconnected(t)) => {
                            queue.push_front(t);
                            break;
                        }
                    }
                }
                // A full request, or the last files
                let last = !more && queue.is_empty() && reading == 0;
                let gpu = builtin::index_on_gpu();
                let in_flight = if gpu && !low { IN_FLIGHT } else { 1 };
                let batch = if low && !gpu { BATCH_LOW_CPU } else { BATCH };
                // Texts a file brings: its own and its chunks'
                let texts = |t: &db::Todo| 1 + t.chunks.len();
                while embed
                    && embedding < in_flight
                    && (ready.iter().map(texts).sum::<usize>() >= batch || (last && !ready.is_empty()))
                    && !(low && gpu && sent.elapsed() < LOW_GAP)
                {
                    // A server that was loading when the pipeline started has loaded by now: at this pace's threads
                    if embedding == 0 {
                        builtin::index_pace(low);
                    }
                    // Files up to `batch` texts (one file at least, however many chunks it has)
                    let (mut take, mut n) = (0, 0);
                    while take < ready.len() && (take == 0 || n + texts(&ready[take]) <= batch) {
                        n += texts(&ready[take]);
                        take += 1;
                    }
                    let todo: Vec<db::Todo> = ready.drain(..take).collect();
                    let docs = todo.iter().flat_map(|t| std::iter::once(self.doc(t)).chain(self.chunk_docs(t))).collect();
                    if embed_tx.send((todo, docs)).is_err() {
                        break;
                    }
                    embedding += 1;
                    sent = Instant::now();
                }
            }
            if reading == 0 && embedding == 0 && (held || (!more && queue.is_empty() && (ready.is_empty() || !embed))) {
                return Ok(false);
            }
            match done.recv_timeout(ASK_EVERY) {
                Ok(Done::Skipped(id)) => {
                    reading -= 1;
                    taken.remove(&id);
                }
                Ok(Done::Unsent(todo)) => {
                    embedding -= 1;
                    for t in &todo {
                        taken.remove(&t.id);
                    }
                }
                // Its PDF's helper was silent past WAIT: name-only until it's read again later. Held meanwhile (another
                // pace, a pause, a stop) it isn't counted: read next time
                Ok(Done::Late(id)) => {
                    reading -= 1;
                    taken.remove(&id);
                    if !held {
                        self.db.set_late(id)?;
                        self.late_at = Some(Instant::now());
                    }
                }
                // A reader or a request panicked: what's in flight isn't waited for (the panic ends the indexer)
                Ok(Done::Panicked) => return Ok(false),
                Ok(Done::Read(mut t)) => {
                    reading -= 1;
                    let folder = rank::folder_words(&t.folder, self.root_of(&t.path).unwrap_or(""));
                    // Prose's whole text in chunks, embedded with the file
                    let chunks = if rules::prose(&t.ext) && !t.body.is_empty() { rank::chunks(&format!("{} {}", t.snippet, t.body)) } else { Vec::new() };
                    let ids = self.db.set_read(t.id, &t.snippet, &t.body, (&rank::fts_text(&t.name), &rank::fts_text(&folder)), &chunks)?;
                    t.chunks = ids.into_iter().zip(chunks).collect();
                    t.body = String::new();
                    t.state = db::READ;
                    if embed && !held {
                        ready.push(t);
                    } else {
                        taken.remove(&t.id);
                    }
                }
                Ok(Done::Embedded(todo, Ok(vs))) => {
                    embedding -= 1;
                    // The vectors in the docs' order: each file's own, then its chunks'
                    let mut vs = vs.iter();
                    let mut next = || vs.next().and_then(|v| v.as_ref().map(|v| rank::quantize(v)));
                    for t in &todo {
                        let q = next();
                        self.db.set_vector(t.id, q.as_ref().map(|(q, s)| (q.as_slice(), *s)))?;
                        for (id, _) in &t.chunks {
                            let q = next();
                            self.db.set_chunk_vector(*id, q.as_ref().map(|(q, s)| (q.as_slice(), *s)))?;
                        }
                        taken.remove(&t.id);
                    }
                    vectors = true;
                    (self.retry_wait, self.embed_error) = (RETRY, None);
                }
                Ok(Done::Embedded(todo, Err(e))) => {
                    embedding -= 1;
                    for t in &todo {
                        taken.remove(&t.id);
                    }
                    // The server failed (once is enough to say): reading goes on without it until RETRY
                    if embed && !self.cancel.is_cancelled() {
                        // Not the server's message: it could quote a file's text
                        crate::log(&format!("file search: embedding failed; tried again in {} min", self.retry_wait.as_secs() / 60));
                        self.retry_at = Some(Instant::now() + self.retry_wait);
                        self.retry_wait = (self.retry_wait * 2).min(RETRY_MAX);
                        self.embed_error = Some(e);
                        embed = false;
                        hold.store(true, Ordering::Relaxed);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(false),
            }
            if committed.elapsed() >= COMMIT_AFTER {
                self.db.c.execute_batch("COMMIT; BEGIN").map_err(|e| format!("File index: {e}"))?;
                committed = Instant::now();
                if std::mem::take(&mut vectors) {
                    super::GEN.fetch_add(1, Ordering::Relaxed);
                }
                self.counts("indexing");
            }
            Ok(true)
        };
        let r = loop {
            match step() {
                Ok(true) => {}
                other => break other.map(|_| ()),
            }
        };
        // However it ended (an error too): nothing queued is read or sent any more
        hold.store(true, Ordering::Relaxed);
        let c = self.db.c.execute_batch("COMMIT").map_err(|e| format!("File index: {e}"));
        if vectors {
            super::GEN.fetch_add(1, Ordering::Relaxed);
        }
        r.and(c)
    }
}

// Pictures, Desktop, Downloads and Documents (lowercase, "" where there's none): the order pictures are read in
fn known_folders() -> Vec<String> {
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures};
    [&FOLDERID_Pictures, &FOLDERID_Desktop, &FOLDERID_Downloads, &FOLDERID_Documents]
        .into_iter()
        .map(|id| crate::paths::known_folder(id).map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default())
        .collect()
}

// Whether the disk a root is on has no seek penalty (an SSD): IOCTL_STORAGE_QUERY_PROPERTY's
// StorageDeviceSeekPenaltyProperty on its volume, opened without access rights. None: not a local drive letter, or the
// disk doesn't say (a network share, some USB drives).
fn no_seek_penalty(root: &str) -> Option<bool> {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::CloseHandle,
            Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
            System::IO::DeviceIoControl,
        },
    };
    // winioctl.h's, by hand (the windows crate's Ioctl feature isn't built for this one call)
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: u32 = 7;
    #[repr(C)]
    struct Query {
        property: u32,
        query_type: u32, // PropertyStandardQuery
        extra: [u8; 1],
    }
    #[repr(C)]
    #[derive(Default)]
    struct SeekPenalty {
        version: u32,
        size: u32,
        incurs_seek_penalty: u8,
    }
    let drive = root.get(..2).filter(|d| d.as_bytes()[0].is_ascii_alphabetic() && d.as_bytes()[1] == b':')?;
    let name: Vec<u16> = format!("\\\\.\\{drive}").encode_utf16().chain(std::iter::once(0)).collect();
    let h =
        unsafe { CreateFileW(PCWSTR(name.as_ptr()), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok()?;
    let q = Query { property: STORAGE_DEVICE_SEEK_PENALTY_PROPERTY, query_type: 0, extra: [0] };
    let mut d = SeekPenalty::default();
    let mut got = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&q as *const Query as _),
            size_of::<Query>() as u32,
            Some(&mut d as *mut SeekPenalty as _),
            size_of::<SeekPenalty>() as u32,
            Some(&mut got),
            None,
        )
    };
    let _ = unsafe { CloseHandle(h) };
    (ok.is_ok() && got as usize >= size_of::<SeekPenalty>() - 3).then_some(d.incurs_seek_penalty == 0)
}

// A run of compact's steps gave back `bytes` (pages of `page` bytes) since `t`: its one line
fn gave_back(t: Instant, bytes: i64, page: i64) {
    crate::log(&format!("file search: the index gave back {} MB ({} pages) in {} ms", bytes >> 20, bytes / page.max(1), t.elapsed().as_millis()));
}

// Whether the one VACUUM may start: at the high pace, at the low one once there was no input for VACUUM_IDLE (it never
// starts while the user types, so never during their search), never at Off, and only with room on the disk. Else why
// not (the pace's reason, or "disk") and, put off for input, how long until it may (the high pace's IDLE_AFTER first)
fn vacuum_now(pace: Pace, idle: Duration, room: bool) -> Result<(), (&'static str, Option<Duration>)> {
    let why = pace.why.map_or("", Why::key);
    match pace.level {
        Level::Off => Err((why, None)),
        Level::Low if idle < VACUUM_IDLE => Err((why, Some(if idle < IDLE_AFTER { IDLE_AFTER } else { VACUUM_IDLE } - idle))),
        _ if !room => Err(("disk", None)),
        _ => Ok(()),
    }
}

// Whether the disk holding `file` has `need` bytes free (unknown: no)
fn room(file: &std::path::Path, need: i64) -> bool {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    let Some(dir) = file.parent() else { return false };
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None) }.is_ok() && free >= need as u64
}

// What the readers and the embedding requests hand back to the writer
enum Done {
    Read(db::Todo),
    Skipped(i64),          // held before it was read (or its PDF's read was stopped): read next time
    Late(i64),             // its PDF's helper didn't answer in time: read again later
    Unsent(Vec<db::Todo>), // held before the request was sent: embedded next time
    Panicked,
    Embedded(Vec<db::Todo>, Result<Vec<Option<Vec<f32>>>, String>),
}

// A file a reader read, for the writer: a PDF whose read was cut off has no text to write
fn read_done(mut t: db::Todo, x: text::Text) -> Done {
    match x.cut {
        text::Cut::No => {
            (t.snippet, t.body) = (x.snippet, x.body);
            Done::Read(t)
        }
        text::Cut::Late => Done::Late(t.id),
        text::Cut::Stopped => Done::Skipped(t.id),
    }
}

fn recv<T>(rx: &Mutex<Receiver<T>>) -> Result<T, mpsc::RecvError> {
    rx.lock().unwrap_or_else(|e| e.into_inner()).recv()
}

// What the OCR makes of a helper's reply for a picture
#[derive(Debug, PartialEq)]
enum Ocr {
    Text(Option<String>), // the picture is done: its text (None: unreadable, too small, or it took the helper down)
    Late,                 // no answer in time (a starved idle-priority helper): tried again at the next start
    Off(Duration),        // no OCR for this long, nothing marked: no recognizer is installed, or no helper starts
}

// retry: the picture was late once before (late again: it's left); failed: no helper could start
fn outcome(reply: text::Reply, retry: bool, failed: bool) -> Ocr {
    match reply {
        text::Reply::Line(Value::Bool(false)) => Ocr::Off(NO_RECOGNIZER),
        text::Reply::Line(v) => Ocr::Text(v.as_str().map(String::from)),
        text::Reply::Late if retry => Ocr::Text(None),
        text::Reply::Late => Ocr::Late,
        text::Reply::Failed if failed => Ocr::Off(RETRY),
        text::Reply::Failed => Ocr::Text(None),
    }
}

// Each text's vector (None: the server refused that one, so it stays found by its words); Err: the server failed
fn embed_docs(settings: &Value, docs: &[String], cancel: &CancelToken) -> Result<Vec<Option<Vec<f32>>>, String> {
    let one = |texts: &[&str]| builtin::embed_for_index(settings, texts, Some(cancel), Instant::now() + EMBED_WAIT);
    let refs: Vec<&str> = docs.iter().map(String::as_str).collect();
    match one(&refs) {
        Ok(vs) => Ok(vs.into_iter().map(Some).collect()),
        Err(e) if cancel.is_cancelled() => Err(e),
        // One text the server refused (over 512 tokens) fails the request: one at a time. A text that fails while the
        // server runs was refused, and stays found by its words; one that fails when it doesn't is the server's failure
        Err(_) => refs
            .iter()
            .map(|d| match one(&[d]) {
                Ok(mut v) => Ok(v.pop()),
                Err(_) if builtin::index_server_up() && !cancel.is_cancelled() => Ok(None),
                Err(e) => Err(e),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The states the indexer reported (a state change always goes out at once)
    static SENT: Mutex<Vec<String>> = Mutex::new(Vec::new());

    // An indexer over `root` (not running: the test drives it), walked to "done"
    fn walked(root: &std::path::Path, db: &std::path::Path) -> Indexer {
        let r = root.to_string_lossy().to_string();
        let cfg = Config {
            roots: vec![r.clone()],
            excludes: vec![],
            db: db.to_path_buf(),
            idle_after: Some(Duration::ZERO),
            pace: Some(HIGH),
            report: |v| SENT.lock().unwrap_or_else(|e| e.into_inner()).push(v["state"].as_str().unwrap_or("").to_string()),
        };
        let mut ix = Indexer {
            db: db::open(&cfg.db).unwrap(),
            cfg,
            cancel: CancelToken::new(),
            roots: vec![(r.to_lowercase(), r)],
            excludes: rules::Excludes::new(std::iter::empty()),
            kept: HashMap::new(),
            dirty: Default::default(),
            extract: text::Extractors::default(),
            known: Vec::new(),
            projects: HashMap::new(),
            ocr_at: None,
            ocr_off: None,
            ocr_done: 0,
            ocr_total: 0,
            pictures_due: true,
            late_at: None,
            // As Config.pace in a run (T36): a real look at a busy PC, a full-screen app or someone typing would hold the readers
            gate: {
                let mut gate = Gate::default();
                gate.pace = Some(HIGH);
                gate
            },
            compacting: None,
            compact_off: None,
            wal_left: None,
            vacuum_at: None,
            vacuum_said: Vec::new(),
            grams_due: true,
            regramming: None,
            model_checked: None,
            model_ready: false,
            retry_at: None,
            retry_wait: RETRY,
            embed_error: None,
            pace: HIGH,
            readers: 1,
            rate: (Instant::now(), 0, 0.0),
        };
        assert!(ix.walk_all());
        ix.counts("done");
        ix
    }

    // A folder the watcher marked, quiet long enough to be rescanned
    fn mark(ix: &Indexer, dir: &std::path::Path) {
        let d = dir.to_string_lossy().to_string();
        watch::lock(&ix.dirty).dirs.insert(d.to_lowercase(), (d, Instant::now() - QUIET - Duration::from_millis(100)));
    }

    fn tree(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let tmp = std::env::temp_dir().join(format!("rondell-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("root").join("Taxes")).unwrap();
        std::fs::write(tmp.join("root").join("Taxes").join("notes.txt"), "Call the electrician").unwrap();
        (tmp.clone(), tmp.join("index").join("files.db"))
    }

    // The shared status is global: no indexer of another test may run meanwhile
    fn one() -> (std::sync::MutexGuard<'static, ()>, std::sync::MutexGuard<'static, ()>) {
        (test_turn(), RUNNING.lock().unwrap_or_else(|e| e.into_inner()))
    }

    #[test]
    fn shares_and_device_paths_are_never_walked() {
        let given: Vec<String> = ["C:\\Work", "\\\\evil\\share", "\\\\?\\UNC\\evil\\share", "\\\\.\\pipe\\x", "\\\\?\\C:\\x"].map(String::from).into();
        assert_eq!(walk_roots(&given), [("c:\\work".to_string(), "C:\\Work".to_string())]);
    }

    // An index found unreadable starts again: its file goes, a new one opens empty, and the walk fills it
    #[test]
    fn an_unreadable_index_starts_again() {
        let _one = one();
        let (tmp, db) = tree("start-again");
        let mut ix = walked(&tmp.join("root"), &db);
        assert_eq!(ix.db.counts().unwrap().0, 1);
        ix.db.c.execute_batch("CREATE TABLE stale(x)").unwrap();
        ix.start_again();
        let stale: i64 = ix.db.c.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'stale'", [], |r| r.get(0)).unwrap();
        assert_eq!((ix.db.counts().unwrap().0, stale), (0, 0), "a new file");
        assert!(ix.walk_all());
        assert_eq!(ix.db.counts().unwrap().0, 1, "walked again");
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_rescan_that_finds_nothing_never_says_indexing() {
        let _one = one();
        let (tmp, db) = tree("quiet-rescan");
        let mut ix = walked(&tmp.join("root"), &db);
        assert_eq!(super::super::shared().status.state, "done");
        SENT.lock().unwrap().clear();
        mark(&ix, &tmp.join("root").join("Taxes"));
        ix.rescans();
        assert!(watch::lock(&ix.dirty).dirs.is_empty(), "the marked folder was rescanned");
        let st = super::super::shared().status.clone();
        assert_eq!((st.state, st.files), ("done", 1), "still done, the same count");
        assert!(!SENT.lock().unwrap().iter().any(|s| s == "indexing"), "never reported indexing: {:?}", SENT.lock().unwrap());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A rescan that finds a new file refreshes the counts only; work() is what says "indexing"
    #[test]
    fn a_rescan_with_a_new_file_updates_the_counts_only() {
        let _one = one();
        let (tmp, db) = tree("new-rescan");
        let mut ix = walked(&tmp.join("root"), &db);
        std::fs::write(tmp.join("root").join("Taxes").join("receipt.txt"), "Receipt").unwrap();
        mark(&ix, &tmp.join("root").join("Taxes"));
        ix.rescans();
        let st = super::super::shared().status.clone();
        assert_eq!((st.state, st.files), ("done", 2), "the new file counted, the state left to work()");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // The offline attribute on or off, as a cloud provider frees up or downloads a file: its size and time stay
    fn offline(p: &std::path::Path, on: bool) {
        use windows::{
            core::HSTRING,
            Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_OFFLINE},
        };
        unsafe { SetFileAttributesW(&HSTRING::from(p.as_os_str()), if on { FILE_ATTRIBUTE_OFFLINE } else { FILE_ATTRIBUTE_NORMAL }) }.unwrap();
    }

    // A file's (state, cloud, snippet) in the index
    fn row(ix: &Indexer, name: &str) -> (i64, bool, Option<String>) {
        ix.db.c.query_row("SELECT state, cloud, snippet FROM files WHERE name = ?1", [name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    }

    // A placeholder is name only; downloaded (only its attributes change) it's read, at its folder's rescan or a walk
    #[test]
    fn a_downloaded_cloud_file_is_read() {
        let _one = one();
        let (tmp, db) = tree("cloud");
        let taxes = tmp.join("root").join("Taxes");
        for (name, text) in [("report.txt", "Quarterly budget"), ("plan.txt", "Ferry times")] {
            std::fs::write(taxes.join(name), text).unwrap();
            offline(&taxes.join(name), true);
        }
        let mut ix = walked(&tmp.join("root"), &db);
        assert_eq!((row(&ix, "report.txt"), row(&ix, "plan.txt")), ((db::READ, true, None), (db::READ, true, None)), "name only");
        mark(&ix, &taxes);
        ix.rescans();
        assert_eq!(row(&ix, "report.txt"), (db::READ, true, None), "still a placeholder: as it was");
        offline(&taxes.join("report.txt"), false);
        mark(&ix, &taxes);
        ix.rescans();
        assert_eq!(row(&ix, "report.txt"), (db::NEW, false, None), "here now: to read");
        offline(&taxes.join("plan.txt"), false);
        assert!(ix.walk_all());
        assert_eq!(row(&ix, "plan.txt"), (db::NEW, false, None), "at a walk too");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A file swapped for a symlink after the walk (here to a file outside the root; it could be \\host\share\x) is
    // never opened by the reader; a real file beside it is. Making a link needs Developer Mode or admin: without it the
    // test says so and passes.
    #[test]
    fn a_file_swapped_for_a_symlink_is_never_read() {
        let _one = one();
        let (tmp, db) = tree("link-read");
        let taxes = tmp.join("root").join("Taxes");
        std::fs::write(taxes.join("plan.txt"), "Ferry times").unwrap();
        std::fs::write(tmp.join("secret.txt"), "aws_secret_access_key").unwrap();
        let mut ix = walked(&tmp.join("root"), &db);
        std::fs::remove_file(taxes.join("notes.txt")).unwrap();
        let linked = std::os::windows::fs::symlink_file(tmp.join("secret.txt"), taxes.join("notes.txt"));
        ix.work(HIGH, false).unwrap();
        assert_eq!(row(&ix, "plan.txt").2.as_deref(), Some("Ferry times"), "the reader ran");
        match linked {
            Ok(()) => assert!(!row(&ix, "notes.txt").2.unwrap_or_default().contains("aws_secret"), "the link's target was read"),
            Err(e) => eprintln!("a_file_swapped_for_a_symlink_is_never_read: no symlink made ({e}); needs Developer Mode or admin"),
        }
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Any other file whose attributes alone change (freed up and downloaded again, say) keeps its text: never read again
    #[test]
    fn an_attribute_change_alone_reads_nothing_again() {
        let _one = one();
        let (tmp, db) = tree("attrs");
        let (taxes, mut ix) = (tmp.join("root").join("Taxes"), walked(&tmp.join("root"), &db));
        for t in ix.db.todo(10, false).unwrap() {
            ix.db.set_read(t.id, "Call the electrician", "", ("", ""), &[]).unwrap();
        }
        let read = (db::READ, false, Some("Call the electrician".to_string()));
        for on in [true, false] {
            offline(&taxes.join("notes.txt"), on);
            mark(&ix, &taxes);
            ix.rescans();
            assert_eq!(row(&ix, "notes.txt"), read, "offline {on}: as it was");
        }
        assert!(ix.walk_all());
        assert_eq!(row(&ix, "notes.txt"), read, "at a walk too");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An index from before `cloud` with a file stuck name only that's here now: it's read at the next start's walk, and
    // the index is swept for such files once
    #[test]
    fn a_file_stuck_name_only_in_an_old_index_is_read_once() {
        let _one = one();
        let (tmp, db) = tree("cloud-sweep");
        let report = tmp.join("root").join("Taxes").join("report.txt");
        std::fs::write(&report, "Quarterly budget").unwrap();
        offline(&report, true);
        let ix = walked(&tmp.join("root"), &db);
        ix.db.c.execute_batch("ALTER TABLE files DROP COLUMN cloud").unwrap();
        drop(ix);
        offline(&report, false);
        let ix = walked(&tmp.join("root"), &db);
        assert_eq!(row(&ix, "report.txt"), (db::NEW, false, None), "read");
        ix.db.c.execute("UPDATE files SET state = ?1 WHERE name = 'report.txt'", [db::READ]).unwrap();
        drop(ix);
        let ix = walked(&tmp.join("root"), &db);
        assert_eq!(row(&ix, "report.txt"), (db::READ, false, None), "never swept again");
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Pictures and a scanned PDF: assets are left, the rest read screenshots first, each once (again when it changes),
    // and found by the words the OCR read. The OCR runs in-process here (a test has no rondell.exe for the helper).
    #[test]
    fn the_text_in_pictures_is_found() {
        let _one = one();
        if !super::super::ocr::tests::reads_english() {
            println!("the_text_in_pictures_is_found: no English recognizer on this PC, not run");
            return;
        }
        // Not under %TEMP%: a picture in a folder named temp is a support file, never read
        let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("rondell-files-ocr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (root, db) = (tmp.join("root"), tmp.join("index").join("files.db"));
        let pic = |rel: &str, line: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            super::super::ocr::tests::picture_of(line, &p);
        };
        pic("Pictures\\Screenshots\\Screenshot 1.bmp", "Your order from the bakery");
        pic("Downloads\\receipt.bmp", "Receipt for the plumber");
        pic("Game\\Assets\\poster.bmp", "Never read");
        std::fs::create_dir_all(root.join("Game").join("ProjectSettings")).unwrap();
        pic("Pack\\icons\\home.bmp", "Never read");
        std::fs::create_dir_all(root.join("Docs")).unwrap();
        std::fs::write(root.join("Docs").join("scan.pdf"), text::tests::one_page_pdf("Invoice for the electrician")).unwrap();
        let mut ix = walked(&root, &db);
        ix.known = ["Pictures", "Desktop", "Downloads", "Documents"].map(|k| root.join(k).to_string_lossy().to_lowercase()).to_vec();
        // Read as a reader would: a picture has no text of its own, nor has this PDF (no helper)
        let read_all = |ix: &Indexer| {
            for t in ix.db.todo(100, false).unwrap() {
                ix.db.set_read(t.id, "", "", ("", ""), &[]).unwrap();
            }
        };
        read_all(&ix);
        let list = ix.picture_list().unwrap();
        assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Screenshot 1.bmp", "receipt.bmp", "scan.pdf"]);
        // The scan's page as a picture (ocr.rs: a PDF page rendered in a test can crash the test process at its exit)
        let page = tmp.join("page.bmp");
        super::super::ocr::tests::picture_of("Invoice for the electrician", &page);
        let en = ["en".to_string()];
        for p in &list {
            let got = super::super::ocr::image_text(if p.ext == "pdf" { page.to_str().unwrap() } else { &p.path }, &en);
            assert!(ix.picture_text(p, got.as_deref()).unwrap(), "{}: its text", p.name);
        }
        assert!(ix.picture_list().unwrap().is_empty() && !ix.pictures_left() && !ix.pictures_due, "each is read once");
        assert!(!ix.pictures_left(), "and the index isn't asked again until files are read");
        let settings = serde_json::json!({"builtin": {"modelsDir": tmp.join("no-models").to_string_lossy()}});
        let find = |q: &str| super::super::search_in(&db, &settings, q, &Default::default()).unwrap().into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!(
            (find("bakery"), find("plumber"), find("invoice")),
            (vec!["Screenshot 1.bmp".to_string()], vec!["receipt.bmp".to_string()], vec!["scan.pdf".to_string()])
        );
        assert!(find("never").is_empty(), "assets are never read");
        // A changed picture is read again
        pic("Downloads\\receipt.bmp", "Receipt for the roofer");
        mark(&ix, &root.join("Downloads"));
        ix.rescans();
        read_all(&ix);
        ix.pictures_due = true; // as after work()
        assert!(ix.pictures_left());
        assert_eq!(ix.picture_list().unwrap().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["receipt.bmp"]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A helper's reply: text or none marks the picture done; no recognizer or no helper turns the OCR off and marks
    // nothing; a first time-out waits for the next start, a second leaves it
    #[test]
    fn what_a_reply_does_to_a_picture() {
        use text::Reply;
        assert_eq!(outcome(Reply::Line(Value::from("Receipt")), false, false), Ocr::Text(Some("Receipt".into())));
        assert_eq!(outcome(Reply::Line(Value::Null), false, false), Ocr::Text(None));
        assert_eq!(outcome(Reply::Line(Value::Bool(false)), false, false), Ocr::Off(NO_RECOGNIZER));
        assert_eq!(outcome(Reply::Late, false, false), Ocr::Late);
        assert_eq!(outcome(Reply::Late, true, false), Ocr::Text(None));
        assert_eq!(outcome(Reply::Failed, false, true), Ocr::Off(RETRY));
        assert_eq!(outcome(Reply::Failed, false, false), Ocr::Text(None), "it took its helper down");
    }

    // A PDF whose read ran late is name-only (never taken for a scan) until it's read again: at a start, or LATE_AGAIN
    // after with nothing else to do; the third late read leaves it read with no text, as before. A stopped read goes
    // back unread; a changed file starts its tries again.
    #[test]
    fn a_late_pdf_is_read_again_three_tries_at_most() {
        let _one = one();
        let (tmp, db) = tree("late-pdf");
        let docs = tmp.join("root").join("Docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("slow.pdf"), text::tests::one_page_pdf("Invoice for the electrician")).unwrap();
        let mut ix = walked(&tmp.join("root"), &db);
        let pdf = |ix: &Indexer| ix.db.todo(10, false).unwrap().into_iter().find(|t| t.name == "slow.pdf").expect("slow.pdf to read");
        let cut = |cut| text::Text { cut, ..Default::default() };
        // As the writer does with a reader's late read
        let late = |ix: &Indexer| match read_done(pdf(ix), cut(text::Cut::Late)) {
            Done::Late(id) => ix.db.set_late(id).unwrap(),
            _ => panic!("a late read is Late"),
        };
        assert!(matches!(read_done(pdf(&ix), cut(text::Cut::Stopped)), Done::Skipped(_)), "a stopped read goes back unread");
        let read = text::Text { snippet: "Invoice".into(), ..Default::default() };
        assert!(matches!(read_done(pdf(&ix), read), Done::Read(t) if t.snippet == "Invoice"));
        let waiting = (db::READ, false, None);
        late(&ix);
        assert_eq!(row(&ix, "slow.pdf"), waiting, "name-only for now");
        assert!(!db::pictures_left(&ix.db.c, rules::OCR_SIZE), "never taken for a scan");
        ix.late_at = Some(Instant::now());
        assert!(!ix.late_due() && row(&ix, "slow.pdf") == waiting, "not again at once");
        ix.late_at = Some(Instant::now() - LATE_AGAIN);
        assert!(ix.late_due() && ix.late_at.is_none(), "LATE_AGAIN later");
        assert_eq!(row(&ix, "slow.pdf"), (db::NEW, false, None), "to read again");
        late(&ix);
        assert_eq!((row(&ix, "slow.pdf"), ix.db.retry_late().unwrap()), (waiting.clone(), 1), "late twice: again at a start");
        late(&ix);
        assert_eq!(row(&ix, "slow.pdf"), (db::READ, false, Some(String::new())), "the third time: read, no text");
        assert_eq!(ix.db.retry_late().unwrap(), 0, "never again");
        assert!(db::pictures_left(&ix.db.c, rules::OCR_SIZE), "the OCR may read its pages, as before");
        // Changed: three tries again
        std::fs::write(docs.join("slow.pdf"), text::tests::one_page_pdf("Invoice for the roofer, revised")).unwrap();
        mark(&ix, &docs);
        ix.rescans();
        assert_eq!(row(&ix, "slow.pdf"), (db::NEW, false, None));
        late(&ix);
        ix.db.retry_late().unwrap();
        late(&ix);
        assert_eq!(row(&ix, "slow.pdf"), waiting, "two late reads after the change: still to read again");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Idle, the free pages deleted rows left are given back a step at a time, never at Off; the files stay found
    #[test]
    fn an_idle_index_gives_its_free_pages_back() {
        let _one = one();
        let (tmp, db) = tree("compact");
        let mut ix = walked(&tmp.join("root"), &db);
        assert!(ix.db.pages().unwrap().steps, "a new index gives free pages back in steps");
        db::tests::fragment(&ix.db, 20, |_| {});
        let free = ix.db.pages().unwrap().free;
        ix.gate.pace = Some(Pace { level: Level::Off, models: false, why: Some(Why::FullScreen) });
        assert!(!ix.compact(wakes()) && ix.db.pages().unwrap().free == free, "never at Off");
        ix.gate.pace = Some(HIGH);
        let mut steps = 0;
        while ix.compact(wakes()) {
            steps += 1;
            assert!(steps < 100);
        }
        assert!(steps >= 5 && ix.db.pages().unwrap().free == 0 && ix.compacting.is_none(), "{steps} steps");
        assert!(std::fs::metadata(&db).unwrap().len() < 4 << 20, "the file shrank");
        let settings = serde_json::json!({"builtin": {"modelsDir": tmp.join("no-models").to_string_lossy()}});
        let found = super::super::search_in(&db, &settings, "notes", &Default::default()).unwrap();
        assert_eq!(found.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["notes.txt"]);
        // A search on an older snapshot keeps the WAL from being cut: tried again at an idle pass TRUNCATE_RETRY later
        db::tests::fragment(&ix.db, 20, |_| {});
        ix.db.c.busy_timeout(Duration::ZERO).unwrap();
        let r = db::reader(&db).unwrap();
        r.execute_batch("BEGIN").unwrap();
        r.query_row("SELECT count(*) FROM files", [], |_| Ok(())).unwrap();
        while ix.compact(wakes()) {}
        let wal = || std::fs::metadata(db.with_extension("db-wal")).map_or(0, |m| m.len());
        assert!(ix.wal_left.is_some() && wal() > 0, "kept for the search");
        r.execute_batch("COMMIT").unwrap();
        assert!(!ix.compact(wakes()) && ix.wal_left.is_some(), "not before TRUNCATE_RETRY");
        ix.wal_left = Some(Instant::now());
        assert!(!ix.compact(wakes()) && ix.wal_left.is_none() && wal() == 0, "cut at the next idle pass");
        drop((ix, r));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An older index's one VACUUM: with a quarter of it free, at the high pace, at the low one (battery as files.battery
    // says, other programs busy) after VACUUM_IDLE without input, told how long until then; never at Off or without room
    #[test]
    fn when_the_vacuum_may_go() {
        use super::super::gate::{decide, Battery, Now};
        let page = |free| db::Pages { all: 100_000, free, size: 4096, steps: false };
        assert_eq!((page(20_000).due(false), page(30_000).due(false)), (None, Some(db::Compact::Vacuum)), "a quarter free");
        let s = Duration::from_secs;
        let pace = |idle, battery, b| {
            let now = Now { idle: s(idle), full_screen: false, saver: false, battery, other_cpu: Some(0.1), free_mem: 8 << 30 };
            decide(&now, IDLE_AFTER, b, &mut false, &mut false)
        };
        let go = |idle, battery, b| vacuum_now(pace(idle, battery, b), s(idle), true);
        assert_eq!(go(70, false, Battery::Light), Ok(()), "mains, a minute idle: high");
        assert_eq!(go(20, false, Battery::Light), Err(("working", Some(s(40)))), "typing: woken when it's a minute");
        assert_eq!(go(90, true, Battery::Light), Err(("battery", Some(s(90)))), "light battery: reading only");
        assert_eq!(go(180, true, Battery::Light), Ok(()));
        assert_eq!(go(70, true, Battery::Full), Ok(()), "full: as on mains");
        assert_eq!(go(900, true, Battery::Pause), Err(("battery", None)), "pause: never");
        let busy = Pace { level: Level::Low, models: true, why: Some(Why::Busy) };
        assert_eq!((vacuum_now(busy, s(100), true), vacuum_now(busy, s(200), true)), (Err(("busy", Some(s(80)))), Ok(())));
        let full_screen = Pace { level: Level::Off, models: false, why: Some(Why::FullScreen) };
        assert_eq!(vacuum_now(full_screen, s(900), true), Err(("fullscreen", None)));
        assert_eq!((vacuum_now(HIGH, s(70), false), vacuum_now(busy, s(200), false)), (Err(("disk", None)), Err(("disk", None))));
    }

    // A VACUUM put off for input wakes the idle wait as that wait ends, and goes then; a start says each reason once
    #[test]
    fn the_idle_wait_wakes_for_the_vacuum() {
        let _one = one();
        let (tmp, db) = tree("vacuum-wake");
        let mut ix = walked(&tmp.join("root"), &db);
        let p = db::Pages { all: 3000, free: 2000, size: 4096, steps: false };
        let low = Pace { level: Level::Low, models: false, why: Some(Why::Battery) };
        ix.gate.away = Some(VACUUM_IDLE - Duration::from_secs(10));
        let t = Instant::now();
        assert!(!ix.may_vacuum(low, &p) && !ix.may_vacuum(low, &p) && ix.vacuum_said == ["battery"]);
        let at = ix.vacuum_at.unwrap();
        assert!(at >= t + Duration::from_secs(10) && at <= Instant::now() + Duration::from_secs(10));
        assert_eq!(ix.next_due(), at, "before IDLE_WAIT");
        ix.gate.away = Some(VACUUM_IDLE);
        assert!(ix.may_vacuum(low, &p) && ix.may_vacuum(HIGH, &p));
        assert!(!ix.may_vacuum(Pace { level: Level::Off, models: false, why: Some(Why::Saver) }, &p) && ix.vacuum_at.is_none());
        assert_eq!(ix.vacuum_said, ["battery", "saver"]);
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A VACUUM the stop comes during rolls back: the index as it was, still to switch, and it goes at the next idle pass
    // (no COMPACT_RETRY)
    #[test]
    fn a_stopped_vacuum_goes_again() {
        let _one = one();
        let (tmp, db) = tree("vacuum-stop");
        let mut ix = walked(&tmp.join("root"), &db);
        (ix.gate.pace, ix.gate.away) = (Some(HIGH), Some(VACUUM_IDLE));
        // An older file: no steps (the connection asks for them again, for its VACUUM), with rows enough to be stopped in
        ix.db.c.execute_batch("PRAGMA auto_vacuum = NONE; VACUUM; PRAGMA auto_vacuum = INCREMENTAL").unwrap();
        let rows = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 50000) INSERT INTO pad SELECT i FROM n";
        ix.db.c.execute_batch(&format!("CREATE TABLE pad(i); {rows}")).unwrap();
        db::tests::fragment(&ix.db, 70, |_| {});
        let p = ix.db.pages().unwrap();
        assert_eq!(p.due(false), Some(db::Compact::Vacuum), "{p:?}");
        ix.cancel.cancel();
        assert!(!ix.compact(wakes()));
        assert_eq!((ix.db.pages().unwrap(), ix.compact_off), (p, None), "as it was");
        assert_eq!(ix.db.c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        ix.cancel = CancelToken::new();
        assert!(ix.compact(wakes()));
        assert!(ix.db.pages().unwrap().steps);
        let settings = serde_json::json!({"builtin": {"modelsDir": tmp.join("no-models").to_string_lossy()}});
        let found = super::super::search_in(&db, &settings, "notes", &Default::default()).unwrap();
        assert_eq!(found.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["notes.txt"]);
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Files with Chinese, Japanese and Thai in their names, folders, snippets and the rest of their text, with Latin and
    // Cyrillic ones; read as work()'s writer reads them (their snippet, the rest, a prose file's chunks)
    fn scripts_tree(name: &str) -> (std::path::PathBuf, std::path::PathBuf, Indexer) {
        let (tmp, db) = tree(name);
        let root = tmp.join("root");
        let filler = "Quarterly notes and plans. ".repeat(25);
        for (rel, text) in [
            ("Taxes\\東京都の会議資料.txt", "Agenda for Monday".to_string()),
            ("Taxes\\zh.txt", "我们明天去北京开会，讨论预算。".to_string()),
            ("Taxes\\body.txt", format!("{filler}项目在上海完成。ประชุมพรุ่งนี้ที่กรุงเทพ")),
            ("Taxes\\code.py", format!("# {filler}\n# 数据库连接在深圳\n")),
            ("報告書\\plan.txt", "Plan".to_string()),
            ("Taxes\\invoice.txt", "Invoice for the plumber".to_string()),
            ("Taxes\\Протокол встречи.txt", "Встреча в понедельник".to_string()),
        ] {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), text).unwrap();
        }
        let ix = walked(&root, &db);
        let (x, c) = (text::Extractors::default(), CancelToken::new());
        for t in ix.db.todo(100, false).unwrap() {
            let r = text::read(&t.path, &t.ext, t.size as u64, &x, &c);
            let folder = rank::folder_words(&t.folder, ix.root_of(&t.path).unwrap_or(""));
            let chunks = if rules::prose(&t.ext) && !r.body.is_empty() { rank::chunks(&format!("{} {}", r.snippet, r.body)) } else { Vec::new() };
            ix.db.set_read(t.id, &r.snippet, &r.body, (&rank::fts_text(&t.name), &rank::fts_text(&folder)), &chunks).unwrap();
        }
        (tmp, db, ix)
    }

    // What a search finds, by name and sorted (no embedding model: by words only)
    fn names(db: &std::path::Path, q: &str) -> Vec<String> {
        let settings = serde_json::json!({"builtin": {"modelsDir": db.with_file_name("no-models").to_string_lossy()}});
        let mut found: Vec<String> = super::super::search_in(db, &settings, q, &Default::default()).unwrap().into_iter().map(|h| h.name).collect();
        found.sort();
        found
    }

    // A word inside a run of Chinese, Japanese or Thai is found in a name, folder, snippet or the rest of a text; Latin
    // and Cyrillic searches find what they did
    #[test]
    fn chinese_japanese_and_thai_words_are_found() {
        let _one = one();
        let (tmp, db, ix) = scripts_tree("scripts");
        assert_eq!(names(&db, "会議"), ["東京都の会議資料.txt"], "in a name");
        assert_eq!(names(&db, "報"), ["plan.txt"], "in a folder, one letter");
        assert_eq!(names(&db, "北京"), ["zh.txt"], "in a snippet");
        assert_eq!(
            (names(&db, "上海"), names(&db, "กรุงเทพ"), names(&db, "พรุ่งนี้")),
            (vec!["body.txt".to_string()], vec!["body.txt".to_string()], vec!["body.txt".to_string()]),
            "in the rest"
        );
        assert_eq!(names(&db, "深圳"), ["code.py"], "in code's rest too");
        assert!(names(&db, "会议").is_empty() && names(&db, "東京").contains(&"東京都の会議資料.txt".to_string()), "Chinese 会议 isn't Japanese 会議");
        assert_eq!(names(&db, "invoice"), ["invoice.txt"]);
        assert_eq!((names(&db, "протокол"), names(&db, "понедельник")), (vec!["Протокол встречи.txt".to_string()], vec!["Протокол встречи.txt".to_string()]));
        assert_eq!(names(&db, "quarterly"), ["body.txt", "code.py"]);
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An index from before the grams (its runs whole: the old rank::fts_text, the rest as written) has its keyword rows
    // written again from what it stores, idle and in batches, once; meanwhile a search finds a run by its start
    #[test]
    fn an_index_from_before_the_grams_is_rebuilt_once() {
        let _one = one();
        let (tmp, db, mut ix) = scripts_tree("regram");
        // As the old fts_text wrote them (these names have no camelCase or digits: their words), the rest as written
        let old = |ix: &Indexer, name: &str| {
            let (id, path, folder, snippet): (i64, String, String, String) = ix
                .db
                .c
                .query_row("SELECT id, path, folder, coalesce(snippet, '') FROM files WHERE name = ?1", [name], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .unwrap();
            let words = |s: &str| rank::tokens(s).join(" ");
            let folder = rank::folder_words(&folder, ix.root_of(&path).unwrap_or(""));
            let ext = rules::ext(name);
            let body = text::read(&path, &ext, std::fs::metadata(&path).unwrap().len(), &text::Extractors::default(), &CancelToken::new()).body;
            ix.db.c.execute("DELETE FROM fts WHERE rowid = ?1", [id]).unwrap();
            ix.db
                .c
                .execute(
                    "INSERT INTO fts(rowid, name, folder, snippet) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![id, words(name), words(&folder), words(&snippet)],
                )
                .unwrap();
            ix.db.c.execute("DELETE FROM body WHERE rowid = ?1", [id]).unwrap();
            ix.db.c.execute("INSERT INTO body(rowid, text) VALUES (?1, ?2)", rusqlite::params![id, body]).unwrap();
        };
        for name in ["東京都の会議資料.txt", "zh.txt", "body.txt", "code.py", "plan.txt"] {
            old(&ix, name);
        }
        ix.db.c.execute("DELETE FROM meta WHERE k = 'grams'", []).unwrap();
        assert!(names(&db, "会議").is_empty() && names(&db, "北京").is_empty() && names(&db, "上海").is_empty(), "old rows");
        assert_eq!(
            (names(&db, "東京都"), names(&db, "我们明天")),
            (vec!["東京都の会議資料.txt".to_string()], vec!["zh.txt".to_string()]),
            "a run's start still finds them"
        );
        // Never at Off
        ix.gate.pace = Some(Pace { level: Level::Off, models: false, why: Some(Why::FullScreen) });
        assert!(!ix.regram(wakes()) && ix.grams_due && names(&db, "会議").is_empty());
        ix.gate.pace = Some(HIGH);
        // In batches (8 files, 3 a batch), where it got to kept in meta; each says how many it looked at (the log's count)
        let batch = |ix: &Indexer| ix.db.regram(3, |p| ix.root_of(p).unwrap_or("").to_string()).unwrap();
        assert!(batch(&ix) == (true, 3) && ix.db.meta("grams_from").unwrap().is_some());
        assert_eq!((batch(&ix), batch(&ix)), ((true, 3), (false, 2)), "the third is the last");
        assert_eq!((ix.db.meta("grams").unwrap().as_deref(), ix.db.meta("grams_from").unwrap()), (Some(db::GRAMS), None));
        assert!(!ix.regram(wakes()) && !ix.grams_due, "done");
        // A whole rebuild by the indexer's own batches logs one line: a count and a time
        ix.db.c.execute("DELETE FROM meta WHERE k = 'grams'", []).unwrap();
        ix.grams_due = true;
        while ix.regram(wakes()) {}
        let log = std::fs::read_to_string(crate::paths::log_file()).unwrap_or_default();
        assert!(log.contains("file search: the keyword rows rebuilt for Chinese, Japanese and Thai over 8 files in "), "{log}");
        assert_eq!(
            (names(&db, "会議"), names(&db, "報"), names(&db, "北京")),
            (vec!["東京都の会議資料.txt".to_string()], vec!["plan.txt".to_string()], vec!["zh.txt".to_string()])
        );
        assert_eq!(
            (names(&db, "上海"), names(&db, "กรุงเทพ")),
            (vec!["body.txt".to_string()], vec!["body.txt".to_string()]),
            "a prose file's rest from its chunks"
        );
        assert_eq!(
            (names(&db, "quarterly"), names(&db, "invoice")),
            (vec!["body.txt".to_string(), "code.py".to_string()], vec!["invoice.txt".to_string()]),
            "its words as they were"
        );
        assert!(names(&db, "深圳").is_empty(), "code's rest has no chunks: as it was, till it changes");
        // Once: an index that has them never runs it again
        old(&ix, "zh.txt");
        drop(ix);
        let mut ix = walked(&tmp.join("root"), &db);
        assert!(!ix.regram(wakes()) && names(&db, "北京").is_empty());
        drop(ix);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // The reader stage as work() runs it (READERS_SSD threads, then one; Background per thread) with EcoQoS off and on:
    // 3,000 text and markdown files of 5–20 KB, 300 web pages and 300 docx, cache warm. Wall and the readers' CPU time.
    // `cargo test reader_stage_ecoqos -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reader_stage_ecoqos() {
        use std::sync::atomic::{AtomicU64, AtomicUsize};
        use windows::Win32::{Foundation::FILETIME, System::Threading::GetThreadTimes};
        let tmp = std::env::temp_dir().join(format!("rondell-files-bench-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let words = [
            "invoice",
            "electrician",
            "meeting",
            "the",
            "of",
            "quarterly",
            "report",
            "and",
            "Straße",
            "проект",
            "会議",
            "budget",
            "notes",
            "to",
            "a",
            "review",
        ];
        let mut seed = 1u32;
        let mut files = Vec::new();
        for i in 0..3600usize {
            let mut lines = String::new();
            while lines.len() < 5000 + i * 7919 % 15000 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                lines.push_str(words[(seed >> 16) as usize % words.len()]);
                lines.push(if seed.is_multiple_of(11) { '\n' } else { ' ' });
            }
            let ext = match i % 12 {
                10 => "html",
                11 => "docx",
                k if k % 2 == 0 => "txt",
                _ => "md",
            };
            let data = match ext {
                "html" => {
                    format!("<html><head><style>p {{ margin: 0 }}</style></head><body><p>{}</p></body></html>", lines.replace('\n', "</p><p>")).into_bytes()
                }
                "docx" => docx(&format!(
                    "<w:document><w:body><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:body></w:document>",
                    lines.replace('\n', "</w:t></w:r></w:p><w:p><w:r><w:t>")
                )),
                _ => lines.into_bytes(),
            };
            let path = tmp.join(format!("f{i}.{ext}"));
            std::fs::write(&path, &data).unwrap();
            files.push((path.to_string_lossy().to_string(), ext, data.len() as u64));
        }
        let (x, c) = (text::Extractors::default(), CancelToken::new());
        assert!(files[10..12].iter().all(|(p, ext, size)| !text::read(p, ext, *size, &x, &c).body.is_empty()), "a web page and a docx are read");
        let ms = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) / 10_000;
        let run = |readers: usize, on: bool| -> (u128, u64) {
            let (next, cpu, t0) = (AtomicUsize::new(0), AtomicU64::new(0), Instant::now());
            std::thread::scope(|s| {
                for _ in 0..readers {
                    s.spawn(|| {
                        let _bg = Background::always();
                        eco(on);
                        while let Some((p, ext, size)) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                            std::hint::black_box(text::read(p, ext, *size, &x, &c));
                        }
                        let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                        unsafe { GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut k, &mut u) }.unwrap();
                        cpu.fetch_add(ms(k) + ms(u), Ordering::Relaxed);
                    });
                }
            });
            (t0.elapsed().as_millis(), cpu.load(Ordering::Relaxed))
        };
        run(READERS_SSD, false);
        for readers in [READERS_SSD, 1] {
            for round in 1..=3 {
                for on in [false, true] {
                    let (wall, cpu) = run(readers, on);
                    println!("readers {readers} round {round} EcoQoS {}: wall {wall} ms, CPU {cpu} ms", if on { "on " } else { "off" });
                }
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A one-entry docx (word/document.xml deflated), text.rs's test layout
    fn docx(xml: &str) -> Vec<u8> {
        let body = miniz_oxide::deflate::compress_to_vec(xml.as_bytes(), 6);
        let name = b"word/document.xml";
        let sizes = [(body.len() as u32).to_le_bytes(), (xml.len() as u32).to_le_bytes()].concat();
        let mut z =
            [&0x0403_4b50u32.to_le_bytes()[..], &[20, 0, 0, 0, 8, 0], &[0; 8], &sizes, &(name.len() as u16).to_le_bytes(), &[0, 0], name, &body].concat();
        let at = z.len() as u32;
        let dir =
            [&0x0201_4b50u32.to_le_bytes()[..], &[20, 0, 20, 0, 0, 0, 8, 0], &[0; 8], &sizes, &(name.len() as u16).to_le_bytes(), &[0; 12], &[0; 4], name]
                .concat();
        z.extend(&dir);
        z.extend(
            [
                &0x0605_4b50u32.to_le_bytes()[..],
                &[0; 4],
                &1u16.to_le_bytes(),
                &1u16.to_le_bytes(),
                &(dir.len() as u32).to_le_bytes(),
                &at.to_le_bytes(),
                &[0, 0],
            ]
            .concat(),
        );
        z
    }
}
