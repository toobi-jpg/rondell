// File search's index (docs/file-index.md): off until Settings turns it on (files.on); then a background indexer keeps
// one SQLite file (paths::index_file) of the files under the roots Settings names (the home folder when none), minus the
// skip list (rules.rs) and the user's excludes. Names and paths are in within seconds (the walk); snippets and
// embeddings follow at low priority, slowly while the PC is in use and faster once it's idle (gate.rs), and the watchers keep it up
// to date. The file search pill's query (find_as reads its kind, time and folder words first: query.rs) goes to
// search_also: keyword (FTS5 bm25) and meaning (int8 cosine over every vector) fused by reciprocal rank,
// support files last; once the Find files bar shows a list, the query translated into the user's other languages may
// bring other files, and the built-in reranker reorders the first ones (rerank_later). Nothing about a file (name,
// path, text) is ever logged.
mod db;
mod gate;
mod indexer;
mod ocr;
pub mod preview;
pub mod query;
pub mod rank;
pub mod rules;
mod text;
pub mod thumbs;
mod walk;
mod watch;

use std::{
    collections::{HashMap, HashSet},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, TryLockError,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};

pub use gate::{on_battery, Gate, Why, HIGH};
pub use indexer::Background;
#[cfg(test)]
pub use ocr::tests::picture_of;
pub use text::{extract_helper, picture_text, picture_words, PictureError};

use super::{builtin, launcher, reply_later, route, send, spawn_job, BarId, CancelToken, CoreMsg};
use crate::{paths, pure, store};

// What runs: the roots, the excludes, where the index is
#[derive(Clone)]
pub struct Config {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
    pub db: PathBuf,
    pub idle_after: Option<std::time::Duration>, // input this recent slows it down (None: gate::IDLE_AFTER)
    pub pace: Option<gate::Pace>,                // tests: this pace, whatever the desktop does (None: gate.rs decides)
    pub report: fn(Value),                       // where the status goes (the Settings page)
}

impl Config {
    fn key(&self) -> String {
        format!("{:?} {:?} {}", self.roots, self.excludes, self.db.display())
    }
}

// The roots to walk: Settings' full paths, else the home folder; one inside another is walked with it
pub fn roots(list: &[String], home: Option<&Path>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let drive = |r: &str| r.len() == 2 && r.as_bytes()[1] == b':' && r.as_bytes()[0].is_ascii_alphabetic();
    let given: Vec<String> = list.iter().map(|r| r.trim().replace('/', "\\")).filter(|r| Path::new(r).is_absolute() || drive(r)).collect();
    let all = if given.is_empty() { home.map(|h| vec![h.to_string_lossy().to_string()]).unwrap_or_default() } else { given };
    for r in all {
        // "C:" and "C:\" are the drive's root; anything else without its last backslash
        let r = if r.len() <= 3 && r.as_bytes().get(1) == Some(&b':') { format!("{}\\", &r[..2]) } else { r.trim_end_matches('\\').to_string() };
        let l = r.to_lowercase();
        let inside = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|x| x.starts_with('\\') || b.ends_with('\\'));
        if out.iter().any(|o| inside(&l, &o.to_lowercase())) {
            continue;
        }
        out.retain(|o| !inside(&o.to_lowercase(), &l));
        out.push(r);
    }
    out
}

pub fn config(settings: &Value) -> Option<Config> {
    let f = &settings["files"];
    if f["on"] != true {
        return None;
    }
    let strings = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>();
    Some(Config {
        roots: roots(&strings(&f["roots"]), paths::home_dir().as_deref()),
        excludes: strings(&f["exclude"]),
        db: paths::index_file(),
        idle_after: None,
        pace: None,
        report: |v| send(CoreMsg::Reply(v)),
    })
}

// --- The shared status ---

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub state: &'static str, // off | walking | indexing | paused | done | error
    pub files: i64,
    pub read: i64,
    pub embedded: i64,
    pub found: usize, // while walking
    pub why: Option<Why>,
    pub error: String,
    pub model: bool,         // the embedding model is there (else progress counts files read)
    pub level: &'static str, // the pace: off | low | high ("" when it isn't indexing)
    pub rate: f64,           // files done a second while indexing
    pub ocr: (i64, i64),     // pictures whose text was read, of those to read ((0, 0): none left)
}

struct Shared {
    status: Status,
    run: Option<(String, CancelToken)>,
    paused: bool, // the user's pause (tray, Settings); until resumed or Rondell restarts
    sent: Option<(Instant, Status)>,
}

fn shared() -> MutexGuard<'static, Shared> {
    const OFF: Status =
        Status { state: "off", files: 0, read: 0, embedded: 0, found: 0, why: None, error: String::new(), model: false, level: "", rate: 0.0, ocr: (0, 0) };
    static S: Mutex<Shared> = Mutex::new(Shared { status: OFF, run: None, paused: false, sent: None });
    S.lock().unwrap_or_else(|e| e.into_inner())
}

// The vectors' generation: the indexer counts up when it writes some (search's cache reloads)
static GEN: AtomicU64 = AtomicU64::new(0);

// The indexer changes the status; a change goes to the page at once when the state changes, else at most once a second
fn set_status(cfg: &Config, f: impl FnOnce(&mut Status)) {
    let send = {
        let mut sh = shared();
        f(&mut sh.status);
        let st = &sh.status;
        let due = match &sh.sent {
            None => true,
            Some((t, s)) => {
                let same = (s.files, s.read, s.embedded, s.found, &s.error, s.ocr) == (st.files, st.read, st.embedded, st.found, &st.error, st.ocr);
                s.state != st.state || s.why != st.why || s.level != st.level || (!same && t.elapsed() >= Duration::from_secs(1))
            }
        };
        if due {
            sh.sent = Some((Instant::now(), st.clone()));
        }
        due
    };
    if send {
        (cfg.report)(status_json(Value::Null));
    }
}

pub fn paused() -> bool {
    shared().paused
}

// The tray's and Settings' Pause / Resume
pub fn set_paused(on: bool) {
    let report = {
        let mut sh = shared();
        sh.paused = on;
        sh.run.is_some()
    };
    indexer::wake();
    if report {
        reply_later("file search status", "filesStatus", Value::Null, || status_json(Value::Null));
    }
}

fn db_bytes(db: &Path) -> u64 {
    ["", "-wal"].iter().filter_map(|x| std::fs::metadata(format!("{}{x}", db.display())).ok()).map(|m| m.len()).sum()
}

// The Settings page's view: {op: "filesStatus", id, on, state, files, read, embedded, found, why, paused, error, bytes,
// home, model: {id, name, bytes, ready}, level, phase, done, total, rate, waitModel}. level: the pace (off | low | high;
// "" when not indexing); phase: walking | reading | embedding | ocr | done, with its own done / total; waitModel: the
// embedding model's id while files wait for it. Reads the catalog: workers only.
pub fn status_json(id: Value) -> Value {
    let settings = store::snapshot();
    let (st, paused, on) = {
        let sh = shared();
        (sh.status.clone(), sh.paused, sh.run.is_some())
    };
    // Search by meaning's download: the embedding model and the reranker that comes with it
    // bytes: what's still to fetch; ready: the meaning search works; complete: the reranker is here too; off: it's here
    // but switched off; the download's progress (it's the embedding model's job, a click's or fetch_missing's) and its
    // last error
    let rerank = builtin::rerank_model(&settings);
    let model = builtin::embed_model(&settings).map(|(id, name, bytes, ready, off)| {
        let missing = rerank.filter(|r| !r.1).map_or(0, |r| r.0);
        let (download, error) = builtin::download_of(&id);
        json!({"id": id, "name": name, "bytes": if ready { 0 } else { bytes } + missing, "ready": ready, "complete": ready && missing == 0,
               "off": off, "download": download, "error": error})
    });
    // An indexer that ended by itself (an error) still says why
    let state = if on || st.state == "error" { st.state } else { "off" };
    let ready = model.as_ref().is_some_and(|m| m["ready"] == true);
    let (phase, done, total) = match state {
        "walking" => ("walking", st.found as i64, 0),
        // done: nothing runs (embedding that failed waits for its retry), whatever is left
        "off" | "error" | "done" => ("done", st.files, st.files),
        _ if st.model && st.embedded < st.files => ("embedding", st.embedded, st.files),
        _ if st.read < st.files => ("reading", st.read, st.files),
        _ if st.ocr.0 < st.ocr.1 => ("ocr", st.ocr.0, st.ocr.1),
        _ => ("done", st.files, st.files),
    };
    // Files whose vectors wait for the model (its download; not one switched off)
    let off = model.as_ref().is_some_and(|m| m["off"] == true);
    let wait_model = (on && !ready && !off && st.files > 0).then(|| model.as_ref().map(|m| m["id"].clone())).flatten();
    json!({
        "op": "filesStatus", "id": id, "on": on, "state": state, "files": st.files, "read": st.read,
        "embedded": st.embedded, "found": st.found, "why": st.why.map(Why::key), "paused": paused, "error": st.error,
        "bytes": db_bytes(&paths::index_file()), "home": paths::home_dir().map(|h| h.display().to_string()), "model": model,
        "level": if on && !paused { st.level } else { "" }, "phase": phase, "done": done, "total": total,
        "rate": (st.rate * 10.0).round() / 10.0, "waitModel": wait_model,
    })
}

// --- Settings → the indexer ---

fn start(cfg: Config) {
    let cancel = CancelToken::new();
    {
        let mut sh = shared();
        if let Some((_, old)) = sh.run.replace((cfg.key(), cancel.clone())) {
            old.cancel();
        }
        sh.status = Status { state: "walking", ..Default::default() };
    }
    let token = cancel.clone();
    let report = cfg.report;
    let spawned = spawn_job("file index", move || {
        let _ended = Ended(token.clone(), report);
        indexer::run(cfg, token)
    });
    if !spawned {
        cancel.cancel();
        shared().run = None;
    }
}

// An indexer that ends by itself (its index can't be opened, a panic) lets go of file search, so the next settings
// change starts one again; one that was stopped or replaced (cancelled) has nothing to do
struct Ended(CancelToken, fn(Value));

impl Drop for Ended {
    fn drop(&mut self) {
        {
            let mut sh = shared();
            if self.0.is_cancelled() {
                return;
            }
            self.0.cancel();
            sh.run = None;
            if std::thread::panicking() {
                sh.status = Status { state: "error", ..Default::default() };
            }
        }
        (self.1)(status_json(Value::Null));
    }
}

// The settings now (startup, every save): the indexer starts, stops, or starts again with other roots or excludes; a
// running one paces itself to the new battery choice
pub fn sync(settings: &Value) {
    gate::set_battery(gate::Battery::parse(settings["files"]["battery"].as_str().unwrap_or("")));
    let cfg = config(settings);
    let same = {
        let sh = shared();
        sh.run.as_ref().map(|(k, _)| k.clone()) == cfg.as_ref().map(Config::key)
    };
    if same {
        return;
    }
    match cfg {
        Some(cfg) => start(cfg),
        None => stop(),
    }
    reply_later("file search status", "filesStatus", Value::Null, || status_json(Value::Null));
}

// Exit, file search turned off
pub fn stop() {
    let mut sh = shared();
    if let Some((_, c)) = sh.run.take() {
        c.cancel();
    }
    sh.status = Status { state: "off", ..Default::default() };
}

// The tray's line ("File search: 12,340 of 50,000") and its pause: Some(paused) while there's something to pause or
// resume, None when it's done; None: file search is off
pub fn tray() -> Option<(String, Option<bool>)> {
    let sh = shared();
    sh.run.as_ref()?;
    let s = &sh.status;
    let n = |x: i64| {
        let d = x.to_string();
        let mut out = String::new();
        for (i, c) in d.chars().enumerate() {
            if i > 0 && (d.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    };
    // As the Settings card counts: embedded files, or read ones while there's no embedding model
    let got = if s.model { s.embedded } else { s.read };
    let line = match s.state {
        "walking" => format!("File search: listing files ({})", n(s.found as i64)),
        "error" => "File search: something went wrong".into(),
        _ if got >= s.files => format!("File search: {} files", n(s.files)),
        _ => format!("File search: {} of {}", n(got), n(s.files)),
    };
    // Pause while it walks, indexes or waits for the PC, Resume while the user's pause holds (the Settings card's idxView
    // also hides Pause while the phase is done)
    let working = matches!(s.state, "walking" | "indexing") || (s.state == "paused" && s.why != Some(Why::Paused));
    Some((line, (sh.paused || working).then_some(sh.paused)))
}

// Settings' Delete index: file search goes off, the indexer stops, and the index's files go once it has
pub fn delete(id: Value) {
    stop();
    if let Err(e) = store::update(|s| {
        if let Some(f) = s.get_mut("files").and_then(Value::as_object_mut) {
            f.insert("on".into(), false.into());
        }
    }) {
        crate::log(&format!("file search: {e}"));
    }
    reply_later("file search delete", "filesStatus", id.clone(), move || {
        let gone = remove_when_free(&paths::index_file());
        if gone.is_ok() {
            crate::log("file search: index deleted");
        }
        let mut st = status_json(id);
        if let Err(e) = gone {
            st["deleteError"] = e.into();
        }
        st
    });
}

// The index's files, once the stopping indexer has let go of them. Blocks: a worker's.
fn remove_when_free(db: &Path) -> Result<(), String> {
    // The indexer stops within a second or two (a PDF being read is given up); 30 s, longer than a PDF may take
    for _ in 0..300 {
        // An indexer that panicked left it poisoned: it's free all the same
        let one = match indexer::RUNNING.try_lock() {
            Ok(g) => Some(g),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        };
        if let Some(_one) = one {
            return remove_index(db);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("It's still in use. Try again in a moment.".to_string())
}

fn remove_index(db: &Path) -> Result<(), String> {
    *vectors() = None;
    for x in ["", "-wal", "-shm"] {
        let p = PathBuf::from(format!("{}{x}", db.display()));
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", p.display())),
            _ => {}
        }
    }
    // The opens go too: one held this moment (an open being counted) is tried again for a second, then left
    let opens = db::opened_file(db);
    for x in ["", "-journal"] {
        let p = PathBuf::from(format!("{}{x}", opens.display()));
        for _ in 0..20 {
            match std::fs::remove_file(&p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(50)),
                _ => break,
            }
        }
    }
    Ok(())
}

// Settings' ops: filesStatus {id}, filesPause {paused}, filesDelete {id}, filesWhy {id, path}
pub fn page_op(v: Value) {
    let id = v["id"].clone();
    match v["op"].as_str().unwrap_or("") {
        "filesStatus" => reply_later("file search status", "filesStatus", id.clone(), move || status_json(id)),
        "filesPause" => set_paused(v["paused"] == true),
        "filesDelete" => delete(id),
        "filesWhy" => {
            let path = v["path"].as_str().unwrap_or("").to_string();
            reply_later("file search why", "filesWhy", id.clone(), move || why_json(id, &path, &store::snapshot(), &paths::index_file()))
        }
        _ => {}
    }
}

// Why a file or folder is or isn't found (walk::explain with the settings' roots and excludes, also while file search
// is off): {op: "filesWhy", id, path, on, why: outside | missing | program | skipped | nameOnly | indexed, rule (program,
// skipped: rules::Skip::key), at (the folder or file the rule matched), state (a file that's nameOnly or indexed:
// waiting, not in the index yet | found | read | done)}. Program Files, ProgramData, AppData and installed programs are
// "program": skipped on purpose. Reads the disk and the index: a worker's.
fn why_json(id: Value, path: &str, settings: &Value, db_path: &Path) -> Value {
    let f = &settings["files"];
    let strings = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>();
    let roots = roots(&strings(&f["roots"]), paths::home_dir().as_deref());
    let excludes = rules::Excludes::new(strings(&f["exclude"]).iter().map(String::as_str));
    let mut out = json!({"op": "filesWhy", "id": id, "path": path, "on": f["on"] == true});
    let (why, rule) = match walk::explain(path, &roots, &excludes) {
        walk::Verdict::NotUnderRoot => ("outside", None),
        walk::Verdict::Missing => ("missing", None),
        walk::Verdict::Program(s, at) => ("program", Some((s, at))),
        walk::Verdict::Skipped(s, at) => ("skipped", Some((s, at))),
        walk::Verdict::NameOnly => ("nameOnly", None),
        walk::Verdict::Indexed => ("indexed", None),
    };
    out["why"] = why.into();
    if let Some((s, at)) = rule {
        out["rule"] = s.key().into();
        out["at"] = at.into();
    }
    let key = path.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let state = || -> Option<i64> { db::reader(db_path).ok()?.query_row("SELECT state FROM files WHERE key = ?1", [&key], |r| r.get(0)).ok() };
    if matches!(why, "nameOnly" | "indexed") && !std::path::Path::new(path.trim()).is_dir() {
        out["state"] = match state() {
            None => "waiting",
            Some(0) => "found",
            Some(1) => "read",
            Some(_) => "done",
        }
        .into();
    }
    out
}

// --- Search (the file search pill's) ---

#[derive(Clone, Debug, Default)]
pub struct Filters {
    pub ext: Vec<String>,               // lowercase, no dot
    pub kinds: Vec<String>,             // rules::KINDS
    pub after: Option<i64>,             // modified at or after (ms since 1970)
    pub before: Option<i64>,            // modified before
    pub folder: Option<String>,         // in this folder or below it
    pub limit: usize,                   // 0: LIMIT
    pub ids: Option<Arc<HashSet<i64>>>, // only these files (the search syntax's names, phrases, sizes: hard)
    pub not: Option<Arc<HashSet<i64>>>, // never these (its -words)
}

impl Filters {
    // It keeps fewer files than all
    fn any(&self) -> bool {
        !self.ext.is_empty()
            || !self.kinds.is_empty()
            || self.after.is_some()
            || self.before.is_some()
            || self.folder.is_some()
            || self.ids.is_some()
            || self.not.is_some()
    }

    fn keep(&self, m: &db::Meta) -> bool {
        if self.ids.as_ref().is_some_and(|s| !s.contains(&m.id)) || self.not.as_ref().is_some_and(|s| s.contains(&m.id)) {
            return false;
        }
        (self.ext.is_empty() || self.ext.contains(&m.ext))
            && (self.kinds.is_empty() || self.kinds.contains(&m.kind))
            && self.after.is_none_or(|t| m.mtime >= t)
            && self.before.is_none_or(|t| m.mtime < t)
            && self.under(&m.folder)
    }

    // A folder is its folder or below it
    fn under(&self, folder: &str) -> bool {
        self.folder.as_ref().is_none_or(|f| {
            let (m, f) = (folder.to_lowercase(), f.trim_end_matches('\\').to_lowercase());
            m == f || m.strip_prefix(&f).is_some_and(|r| r.starts_with('\\'))
        })
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size: i64,
    pub mtime: i64,
    pub snippet: String,          // the start of its text ("" when it wasn't read), or where the query is (deepen)
    pub score: f64,               // the fused score (higher is better)
    pub keyword: Option<usize>,   // its place in the keyword list (from 1)
    pub chunk: Option<i64>,       // the chunk of its text that matched the query's meaning best (else its start)
    pub support: bool,            // a support file (ranked after the others)
    pub used: Option<(i64, i64)>, // times used and when last (ms), for the order (by_use, rerank_hits)
    pub named: u8,                // how its name has the query's words (rank::name_rank; 2 for a listing)
}

const LIMIT: usize = 100;
// Each list's length before they're fused
const DEPTH: usize = 200;
// How long a query may wait for the embedding model (its load included); then keyword results only
const QUERY_WAIT: Duration = Duration::from_secs(10);
// A cached set of vectors older than this is read again if the index has new ones; unused, it's dropped
const CACHE_STALE: Duration = Duration::from_secs(30);
const CACHE_IDLE: Duration = Duration::from_secs(600);

struct Vectors {
    db: PathBuf,
    gen: u64,
    loaded: Instant,
    used: Instant,
    set: db::VecSet,
}

static VECTORS: Mutex<Option<Vectors>> = Mutex::new(None);

fn vectors() -> MutexGuard<'static, Option<Vectors>> {
    VECTORS.lock().unwrap_or_else(|e| e.into_inner())
}

// A query's embedding came back since the embedding server was last seen unloaded. The first one after a start (the
// model's files checked, the server's first request) and the vectors' first read are slow, so until both are done the
// bar's first pass goes by words and meaning_later brings the rest. READ: the index's vectors are in VECTORS (set under
// its lock, read without it, so a search holding it never makes another look cold).
static EMBEDDED: AtomicBool = AtomicBool::new(false);
static READ: AtomicBool = AtomicBool::new(false);

// Whether a search that doesn't `wait` goes by words alone: the model is here (`present`) but not loaded, or, for the
// bar's typed first pass (`first`), not yet warm (a query embedded and the vectors read). Others (a Find files step, a
// translation's search) only skip an unloaded model, as their meaning never comes later.
fn by_words_first(wait: bool, first: bool, present: bool, loaded: bool, warm: bool) -> bool {
    !wait && present && (!loaded || (first && !warm))
}

// The indexer's loop drops vectors no search used for a while (~18 MB for 50,000 files)
fn trim_cache() {
    let mut v = vectors();
    if v.as_ref().is_some_and(|v| v.used.elapsed() >= CACHE_IDLE) {
        *v = None;
        READ.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
fn search_in(db_path: &Path, settings: &Value, query: &str, filters: &Filters) -> Result<Vec<Hit>, String> {
    search_also(db_path, settings, query, filters, None, true)
}

// The query in the user's other languages (translations): its words are searched with the query's, and its meaning
// is a list of its own
pub struct Also {
    pub words: String,
    pub vec: Option<Vec<f32>>,
}

// Hybrid search over the index (the module's head), the query's translation beside it; meaning: false searches by words
// alone (the bar's first pass while the embedding model isn't loaded: meaning_later brings the rest). Blocks (the query's
// embedding): a worker's.
fn search_also(db_path: &Path, settings: &Value, query: &str, filters: &Filters, also: Option<&Also>, meaning: bool) -> Result<Vec<Hit>, String> {
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let c = {
        let _p = crate::perf::span("find.db.open");
        db::reader(db_path)?
    };
    // An index whose tables aren't made yet (the indexer just created its file): nothing yet, not an error
    if !db::ready(&c) {
        return Ok(Vec::new());
    }
    let words = also.map_or_else(|| query.to_string(), |a| format!("{query} {}", a.words));
    // The query's typos' corrections (not the translation's: a model's words) are searched with its words, so a file
    // with both ("Knigth prefab" → Knight.prefab) ranks by both. A correction is only ever for a word no file has, so it
    // never outranks a file with that word as typed.
    let mut terms = rank::query_words(&words);
    let known = index_words(db_path);
    let fixes = {
        let _p = crate::perf::span("find.typos");
        known.as_ref().map(|w| rank::corrections(&w.words, query)).unwrap_or_default()
    };
    for f in fixes {
        if !terms.contains(&f) {
            terms.push(f);
        }
    }
    // A word in a name, folder or snippet first; one only deeper in the text after them. The filters pick before the
    // lists are cut, so a file they keep that ranks low on a common word still comes.
    let mut kw: Vec<i64> = Vec::new();
    let keep = |m: &db::Meta| filters.keep(m);
    let keep: db::Keep = filters.any().then_some(&keep as &dyn Fn(&db::Meta) -> bool);
    let matching = crate::perf::span("find.match");
    for found in [rank::fts_any(&terms).map(|q| db::keyword(&c, &q, DEPTH * 2, keep)), Some(db::in_body(&c, &terms, DEPTH * 2, keep))].into_iter().flatten() {
        for m in found? {
            if kw.len() < DEPTH && filters.keep(&m) && !kw.contains(&m.id) {
                kw.push(m.id);
            }
        }
    }
    drop(matching);
    // Meaning: only once the model is there (a query never starts a download: builtin::fetch_missing does)
    let q = builtin::embed_model(settings)
        .filter(|m| m.3 && meaning)
        .and_then(|_| {
            let _p = crate::perf::span("find.embed");
            builtin::embed(settings, &[query], builtin::Prefix::Query, None, Instant::now() + QUERY_WAIT).ok()
        })
        .and_then(|mut v| v.pop());
    if q.is_some() {
        EMBEDDED.store(true, Ordering::Relaxed);
    }
    let mut cosines: Vec<(i64, f32, i64)> = Vec::new();
    let mut also_ids: Vec<i64> = Vec::new();
    if let Some(q) = q {
        let mut cache = vectors();
        let gen = GEN.load(Ordering::Relaxed);
        let fresh = cache.as_ref().is_some_and(|v| v.db == db_path && (v.gen == gen || v.loaded.elapsed() < CACHE_STALE));
        if !fresh {
            let _p = crate::perf::span("find.vectors");
            *cache = Some(Vectors { db: db_path.to_path_buf(), gen, loaded: Instant::now(), used: Instant::now(), set: db::vectors(&c)? });
            READ.store(db_path == paths::index_file(), Ordering::Relaxed);
        }
        if let Some(v) = cache.as_mut().filter(|v| v.set.dim == q.len() && v.set.dim > 0) {
            v.used = Instant::now();
            let set = &v.set;
            let keep: Vec<bool> = set.metas.iter().map(|m| filters.keep(m)).collect();
            // Each file's best: its own vector or one of its chunks' (which one: for its excerpt)
            let nearest = |q: &[f32]| {
                let (qq, qs) = rank::quantize(q);
                let mut best: Vec<(f32, i64)> = vec![(f32::NEG_INFINITY, -1); set.metas.len()];
                for (((row, s), &o), &chunk) in set.rows.chunks_exact(set.dim).zip(&set.scales).zip(&set.owner).zip(&set.chunk) {
                    if keep[o as usize] {
                        let cos = rank::dot_i8(&qq, row) as f32 * qs * s;
                        if cos > best[o as usize].0 {
                            best[o as usize] = (cos, chunk);
                        }
                    }
                }
                let mut out: Vec<(i64, f32, i64)> =
                    best.into_iter().enumerate().filter(|(_, b)| b.0 > f32::NEG_INFINITY).map(|(i, (cos, chunk))| (set.metas[i].id, cos, chunk)).collect();
                out.sort_by(|a, b| b.1.total_cmp(&a.1));
                out.truncate(DEPTH);
                out
            };
            cosines = {
                let _p = crate::perf::span("find.cosine");
                nearest(&q)
            };
            if let Some(a) = also.and_then(|a| a.vec.as_deref()).filter(|a| a.len() == set.dim) {
                also_ids = nearest(a).into_iter().map(|x| x.0).collect();
            }
        }
    }
    let vec_ids: Vec<i64> = cosines.iter().map(|x| x.0).collect();
    // Folders by name, a list of their own (ids -1, -2, …); one named the query counts twice, as a file found both ways
    let folders = known.map(|k| folders_named(&k.folders, query, filters)).unwrap_or_default();
    let folder_ids: Vec<i64> = (1..=folders.len() as i64).map(|i| -i).collect();
    let whole: Vec<i64> = folder_ids.iter().zip(&folders).filter(|x| x.1 .1).map(|x| *x.0).collect();
    // The fusion, its rows and their recency and usage
    let _p = crate::perf::span("find.rank");
    let mut fused = rank::fuse(&[&kw, &vec_ids, &also_ids, &folder_ids, &whole], 60.0);
    files_first(&mut fused);
    let mut found = hits(&c, fused, &kw, &cosines, Some(&rank::name_query(query)), usize::MAX, &folders)?;
    by_use(db_path, &mut found);
    found.truncate(if filters.limit == 0 { LIMIT } else { filters.limit });
    Ok(found)
}

// --- Recency and usage: the order of what a search found, never what it finds ---

// What each of the two lists weighs against the match's: USE_ALPHA / (60 + place) (measured: docs/find-files.md)
const USE_ALPHA: f64 = 0.25;
// The same against the reranker's order (rank::rerank_with_use)
const RERANK_USE_ALPHA: f64 = 0.1;
// The shell's Recent folder is read again once this has passed
const RECENT_EVERY: Duration = Duration::from_secs(600);

// Hits reordered by rank::with_use, support files still after the others, and names that are the query's words before
// the rest (rank::name_rank)
fn by_use(db_path: &Path, hits: &mut Vec<Hit>) {
    let (opened, recent) = (db::opened(&db::opened_file(db_path)), recent_files());
    let used: Vec<Option<(i64, i64)>> = hits
        .iter()
        .map(|h| {
            let key = h.path.to_lowercase();
            let shell = recent.as_ref().and_then(|r| r.get(&key)).copied();
            match (opened.get(&key).copied(), shell) {
                (Some((n, last)), Some(t)) => Some((n + 1, last.max(t))),
                (o, s) => o.or(s.map(|t| (1, t))),
            }
        })
        .collect();
    let scores: Vec<f64> = hits.iter().map(|h| h.score).collect();
    let mtimes: Vec<i64> = hits.iter().map(|h| h.mtime).collect();
    let (named, hit): (Vec<u8>, Vec<bool>) = hits.iter().map(|h| (h.named, h.keyword.is_some())).unzip();
    for (h, u) in hits.iter_mut().zip(&used) {
        h.used = *u;
    }
    let mut old: Vec<Option<Hit>> = std::mem::take(hits).into_iter().map(Some).collect();
    for (i, score) in rank::with_use(&scores, &mtimes, &used, &named, &hit, USE_ALPHA) {
        if let Some(mut h) = old[i].take() {
            h.score = score;
            hits.push(h);
        }
    }
    hits.sort_by_key(|h| (h.support, h.named > 0));
}

struct RecentFiles {
    read: Option<Instant>,
    reading: bool,
    files: Option<Arc<HashMap<String, i64>>>, // key → when last opened (ms)
}

static RECENT: Mutex<RecentFiles> = Mutex::new(RecentFiles { read: None, reading: false, files: None });

// The files in the shell's Recent folder, read on a worker when RECENT_EVERY has passed: a search takes what there is
// and never waits (the first one has none)
fn recent_files() -> Option<Arc<HashMap<String, i64>>> {
    let lock = || RECENT.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = lock();
    if !r.reading && r.read.is_none_or(|t| t.elapsed() >= RECENT_EVERY) {
        r.reading = spawn_job("recent files", move || {
            let read = catch_unwind(launcher::apps::recent_files).unwrap_or_default();
            let files = read.into_iter().map(|(k, t)| (k, ms_of(t))).collect();
            let mut r = lock();
            (r.reading, r.read, r.files) = (false, Some(Instant::now()), Some(Arc::new(files)));
        });
    }
    r.files.clone()
}

fn ms_of(t: std::time::SystemTime) -> i64 {
    t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

// A file opened (or shown in its folder) from the Find files bar: counted for its order in the searches to come.
// Blocks (another open may be writing it): a worker's.
pub fn opened(path: &Path) {
    if let Err(e) = db::count_open(&db::opened_file(&paths::index_file()), &path.to_string_lossy().to_lowercase(), ms_of(std::time::SystemTime::now())) {
        crate::log(&format!("file search: {e}"));
    }
}

// The words of the index's names and folders for typo corrections (rank::Words), and its text's words, which are no typos:
// made on a worker from the index, and again when its files changed (their count, highest id or how many are read, looked
// at once WORDS_CHECK has passed, on a search). A search takes the list there is and never waits for one: the first
// searches on an index have no corrections.
const WORDS_CHECK: Duration = Duration::from_secs(30);

struct IndexWords {
    db: PathBuf,
    of: (i64, i64, i64), // the files' count, highest id and read ones it was made from
    checked: Option<Instant>,
    building: bool,
    words: Option<Arc<Known>>,
}

// What the word list's worker reads from the index: its words, and its folders for the bar's folder rows
struct Known {
    words: rank::Words,
    folders: Vec<Folder>,
}

// A folder of the index: one its files are in, or one between such a folder and the highest indexed one above it (a
// folder of folders)
#[derive(Clone, Debug)]
struct Folder {
    path: String,
    words: Vec<String>, // rank::name_words of its name
    whole: String,
    mtime: i64, // its newest file's
}

// The folders of (folder, its newest file's time) rows: Folder's
fn folders_of(rows: Vec<(String, i64)>) -> Vec<Folder> {
    let mut at: HashMap<String, (String, i64)> = HashMap::new();
    let put = |at: &mut HashMap<String, (String, i64)>, path: String, t: i64| {
        let e = at.entry(path.to_lowercase()).or_insert((path, t));
        e.1 = e.1.max(t);
    };
    for (p, t) in rows {
        put(&mut at, p, t);
    }
    let known: Vec<(String, i64)> = at.values().cloned().collect();
    for (path, t) in known {
        let chain: Vec<String> = Path::new(&path).ancestors().skip(1).map(|p| p.to_string_lossy().into_owned()).collect();
        let top = chain.iter().rposition(|p| at.contains_key(&p.to_lowercase())).unwrap_or(0);
        for p in chain.into_iter().take(top) {
            put(&mut at, p, t);
        }
    }
    at.into_values()
        .filter_map(|(path, mtime)| {
            let name = Path::new(&path).file_name()?.to_string_lossy().into_owned();
            let (words, whole) = rank::name_words(&name);
            Some(Folder { path, words, whole, mtime })
        })
        .collect()
}

static WORDS: Mutex<Option<IndexWords>> = Mutex::new(None);

fn index_words(db_path: &Path) -> Option<Arc<Known>> {
    let lock = || WORDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = lock();
    if w.as_ref().is_none_or(|x| x.db != db_path) {
        *w = Some(IndexWords { db: db_path.to_path_buf(), of: (-1, -1, -1), checked: None, building: false, words: None });
    }
    let x = w.as_mut()?;
    if !x.building && x.checked.is_none_or(|t| t.elapsed() >= WORDS_CHECK) {
        x.building = true;
        let (db, of) = (x.db.clone(), x.of);
        let started = spawn_job("file search words", move || {
            let made = catch_unwind(AssertUnwindSafe(|| words_of(&db, of)));
            let mut w = lock();
            if let Some(x) = w.as_mut().filter(|x| x.db == db) {
                (x.building, x.checked) = (false, Some(Instant::now()));
                if let Ok(Ok(Some((of, words)))) = made {
                    (x.of, x.words) = (of, Some(Arc::new(words)));
                }
            }
        });
        x.building = started;
    }
    x.words.clone()
}

// The index's words and folders (None: its files are the same as `of`'s). Blocks: a worker's.
fn words_of(db_path: &Path, of: (i64, i64, i64)) -> Result<Option<((i64, i64, i64), Known)>, String> {
    let c = db::reader(db_path)?;
    let err = |e: rusqlite::Error| e.to_string();
    let now = c.query_row("SELECT count(*), coalesce(max(id), 0), count(snippet) FROM files", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(err)?;
    if now == of {
        return Ok(None);
    }
    let mut counts: HashMap<String, u32> = HashMap::new();
    // Names and folders as the keyword index has them (the folders whole: a root's own words too)
    for sql in ["SELECT name FROM files", "SELECT DISTINCT folder FROM files"] {
        let mut st = c.prepare(sql).map_err(err)?;
        let mut rows = st.query([]).map_err(err)?;
        while let Some(r) = rows.next().map_err(err)? {
            for w in rank::fts_text(&r.get::<_, String>(0).map_err(err)?).split(' ').filter(|w| !w.is_empty()) {
                *counts.entry(w.to_string()).or_default() += 1;
            }
        }
    }
    // The text's words: the keyword index's terms (names, folders, snippets) and the rest of the texts'
    c.execute_batch("CREATE VIRTUAL TABLE IF NOT EXISTS temp.fts_words USING fts5vocab(main, fts, row)").map_err(err)?;
    let mut text: Vec<String> = Vec::new();
    for sql in ["SELECT term FROM temp.fts_words", "SELECT term FROM body_words"] {
        let mut st = c.prepare(sql).map_err(err)?;
        let mut rows = st.query([]).map_err(err)?;
        while let Some(r) = rows.next().map_err(err)? {
            text.push(r.get(0).map_err(err)?);
        }
    }
    let mut st = c.prepare("SELECT folder, max(mtime) FROM files GROUP BY folder").map_err(err)?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?.collect::<Result<Vec<_>, _>>().map_err(err)?;
    Ok(Some((now, Known { words: rank::Words::new(counts).with_text(text), folders: folders_of(rows) })))
}

// A fused order's ties go to the file (fuse breaks them by id, which puts every folder, a negative id, first)
fn files_first(fused: &mut [(i64, f64)]) {
    fused.sort_by(|a, b| b.1.total_cmp(&a.1).then((a.0 < 0).cmp(&(b.0 < 0))));
}

// The folders whose names have the query's words (rank::name_match) that the filters' folder and dates keep: those
// named the query first, then the newest. None for a kind or extension, or the search syntax's names, phrases, sizes and
// -words: they're about files.
fn folders_named(folders: &[Folder], query: &str, filters: &Filters) -> Vec<(Folder, bool)> {
    if !filters.ext.is_empty() || !filters.kinds.is_empty() || filters.ids.is_some() || filters.not.is_some() {
        return Vec::new();
    }
    let q = rank::name_query(query);
    let mut named: Vec<(Folder, bool)> = folders
        .iter()
        .filter(|f| filters.under(&f.path) && filters.after.is_none_or(|t| f.mtime >= t) && filters.before.is_none_or(|t| f.mtime < t))
        .filter_map(|f| rank::name_match(&f.words, &f.whole, &q).map(|whole| (f.clone(), whole)))
        .collect();
    named.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.mtime.cmp(&a.0.mtime)));
    named.truncate(DEPTH);
    named
}

// The ranked ids as hits, support files after the others (stable: each part keeps its order) unless the query (q, its
// rank::name_query; None: a listing) asks for them or names one (support_named). cosines: (file, its cosine, the chunk
// that matched best or -1). A negative id is folders[-id - 1] (folders_named): kind "folder", its place in their list as
// its keyword place (a match by words).
fn hits(
    c: &rusqlite::Connection,
    ranked: Vec<(i64, f64)>,
    kw: &[i64],
    cosines: &[(i64, f32, i64)],
    q: Option<&[String]>,
    limit: usize,
    folders: &[(Folder, bool)],
) -> Result<Vec<Hit>, String> {
    let ids: Vec<i64> = ranked.iter().map(|x| x.0).filter(|&id| id > 0).collect();
    let rows = db::files(c, &ids)?;
    let asks = q.is_some_and(rules::asks_for_support);
    let last = |path: &str, name: &str| !asks && rules::support(&path.to_lowercase()) && !q.is_some_and(|q| support_named(name, q));
    let named = |name: &str| q.map_or(2, |q| rank::name_rank(name, q));
    let mut hits: Vec<Hit> = ranked
        .into_iter()
        .filter_map(|(id, score)| {
            if id < 0 {
                let f = &folders.get((-id - 1) as usize)?.0;
                let name = Path::new(&f.path).file_name()?.to_string_lossy().into_owned();
                let (support, keyword, named) = (last(&f.path, &name), Some((-id) as usize), named(&name));
                return Some(Hit {
                    path: f.path.clone(),
                    name,
                    kind: "folder".into(),
                    size: 0,
                    mtime: f.mtime,
                    snippet: String::new(),
                    score,
                    keyword,
                    chunk: None,
                    support,
                    used: None,
                    named,
                });
            }
            let (path, name, kind, size, mtime, snippet) = rows.get(&id)?.clone();
            let cos = cosines.iter().find(|x| x.0 == id);
            Some(Hit {
                support: last(&path, &name),
                named: named(&name),
                keyword: kw.iter().position(|x| *x == id).map(|p| p + 1),
                chunk: cos.map(|x| x.2).filter(|&k| k >= 0),
                path,
                name,
                kind,
                size,
                mtime,
                snippet,
                score,
                used: None,
            })
        })
        .collect();
    hits.sort_by_key(|h| h.support);
    hits.truncate(if limit == 0 { LIMIT } else { limit });
    Ok(hits)
}

// A file's name, or its name but the extension, is the query's words (rank::name_rank): "acme-big" names
// acme-big.log, which then ranks with the others
fn support_named(name: &str, q: &[String]) -> bool {
    rank::name_rank(name, q) == 0
}

// The first `n` hits' snippets moved to where the query is: to the part of the text with more of its words than the
// start has (a prose file's chunk, or for text and code up to text::OTHER_TEXT the part around the first, read again
// here), else, when the start has none, to the chunk that matched its meaning best. Only for a word match the name and
// folder don't explain (it's deep in the text) or a chunk's meaning match. For the bar's excerpt and the reranker.
// Blocks: a worker's.
fn deepen(c: &rusqlite::Connection, hits: &mut [Hit], terms: &[String], n: usize) {
    // A moved snippet's length: what the bar's excerpt and the reranker read, around the first word
    const WINDOW: usize = 300;
    let has = |s: &str| query::count_terms(s, terms);
    for h in hits.iter_mut().take(n) {
        let deep_words = !terms.is_empty() && h.keyword.is_some() && has(&format!("{} {}", h.name, h.path)) == 0;
        let prose = rules::prose(&rules::ext(&h.name));
        let start = has(&h.snippet);
        let best = if prose && (h.chunk.is_some() || deep_words) {
            let chunks = db::chunk_texts(c, &h.path).unwrap_or_default();
            let by_words = chunks.iter().map(|x| &x.1).max_by_key(|t| has(t)).filter(|t| has(t) > start);
            let by_meaning = h.chunk.and_then(|k| chunks.iter().find(|x| x.0 == k)).map(|x| &x.1).filter(|t| start == 0 || has(t) > start);
            // From shortly before its first word (the reranker reads the first rank::RERANK_SNIPPET characters)
            by_meaning.or(by_words).map(|t| query::window_of(t, terms, WINDOW).unwrap_or_else(|| t.clone()))
        } else if deep_words
            && start == 0
            && !prose
            && rules::text_like(&rules::ext(&h.name))
            && (h.size as usize) <= text::OTHER_TEXT
            && here(thumbs::stat(&h.path).map(|s| (s.0, s.3)))
        {
            query::window_of(&text::read_plain(&h.path), terms, WINDOW)
        } else {
            None
        };
        if let Some(b) = best {
            h.snippet = b;
        }
    }
}

// A file whose text can be read without the cloud provider fetching it or following a link (its folder entry's
// attributes and reparse tag: not a placeholder or offline file, as the indexer's rules::name_only, nor a link, as the
// walk's rules::file); None: it can't be looked at
fn here(stat: Option<(u32, u32)>) -> bool {
    stat.is_some_and(|(a, tag)| a & (rules::OFFLINE | rules::RECALL_ON_OPEN | rules::RECALL_ON_DATA_ACCESS) == 0 && !rules::link(a, tag))
}

// --- What the pill asks: the query understood (query.rs), then search ---

// How many files the Find files bar shows
pub const SHOWN: usize = 30;

pub struct Found {
    pub hits: Vec<Hit>,
    pub understood: query::Understood,
    pub dropped: bool,  // its filters left nothing: these are found by the query as typed, without them
    pub matched: usize, // the first hits that passed the filters (the rest: found without them)
}

impl Found {
    // Where "More matches" goes: the files the filters kept end there and those found without them begin (None: no
    // such line)
    pub fn more(&self) -> Option<usize> {
        (self.understood.filtered() && !self.dropped && self.matched < self.hits.len()).then_some(self.matched)
    }

    // The newest files the filters keep, no words left ("pdf from last week"): their order is the date's, on purpose,
    // so the reranker leaves it
    pub fn listing(&self) -> bool {
        self.understood.words.is_empty() && !self.dropped
    }
}

// The known folder a query names ("in Downloads")
fn place_dir(place: query::Place) -> Option<PathBuf> {
    use query::Place;
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos};
    paths::known_folder(match place {
        Place::Desktop => &FOLDERID_Desktop,
        Place::Documents => &FOLDERID_Documents,
        Place::Downloads => &FOLDERID_Downloads,
        Place::Pictures => &FOLDERID_Pictures,
        Place::Music => &FOLDERID_Music,
        Place::Videos => &FOLDERID_Videos,
    })
}

// What the query understood asks for, on top of its search syntax's (`hard`, whose extensions win). Kinds and
// extensions together ("excel or photos") are one list of kinds, so either is found.
fn filters_of(u: &query::Understood, limit: usize, place: Places, hard: &Filters) -> Filters {
    let (mut kinds, mut ext) = (u.kinds.clone(), u.ext.clone());
    if !kinds.is_empty() && !ext.is_empty() {
        for e in ext.drain(..) {
            let k = rules::kind(&e).to_string();
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
    }
    if !hard.ext.is_empty() {
        ext = hard.ext.clone();
    }
    let folder = u.place.and_then(place).map(|p| p.to_string_lossy().into_owned());
    Filters { ext, kinds, after: u.after, before: u.before, folder, limit, ids: hard.ids.clone(), not: hard.not.clone() }
}

// The search syntax's constraints (query::Ops) as filters that every search of the query keeps, the query as typed's
// too: they're what was asked for, exactly. Names by their globs (whole name or without its extension), phrases and
// -words by the keyword index (a -word as a prefix in a name, folder or snippet, whole in the rest of the text), sizes
// from the files' table. Reads the index: a worker's.
fn hard(c: &rusqlite::Connection, ops: &query::Ops) -> Result<Filters, String> {
    let err = |e: rusqlite::Error| e.to_string();
    let ids = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Result<HashSet<i64>, String> {
        let mut st = c.prepare(sql).map_err(err)?;
        let rows = st.query_map(p, |r| r.get(0)).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    };
    let in_text = "SELECT rowid FROM fts WHERE fts MATCH ?1 UNION SELECT rowid FROM body WHERE body MATCH ?2";
    let mut only: Option<HashSet<i64>> = None;
    let mut narrow = |s: HashSet<i64>| {
        only = Some(match only.take() {
            Some(o) => o.intersection(&s).copied().collect(),
            None => s,
        })
    };
    if !ops.names.is_empty() {
        let mut st = c.prepare("SELECT id, name FROM files").map_err(err)?;
        let mut rows = st.query([]).map_err(err)?;
        let mut named = HashSet::new();
        while let Some(r) = rows.next().map_err(err)? {
            let name = r.get::<_, String>(1).map_err(err)?.to_lowercase();
            let stem = name.rsplit_once('.').map_or(name.as_str(), |s| s.0);
            if ops.names.iter().all(|g| rules::glob(g, &name) || rules::glob(g, stem)) {
                named.insert(r.get(0).map_err(err)?);
            }
        }
        narrow(named);
    }
    for p in &ops.phrases {
        let phrase = format!("\"{}\"", rank::tokens(p).join(" "));
        if phrase.len() > 2 {
            narrow(ids(in_text, &[&phrase, &phrase])?);
        }
    }
    if ops.min_size.is_some() || ops.max_size.is_some() {
        narrow(ids("SELECT id FROM files WHERE size >= ?1 AND size <= ?2", &[&ops.min_size.unwrap_or(0), &ops.max_size.unwrap_or(i64::MAX)])?);
    }
    let words: Vec<String> = ops.not.iter().flat_map(|w| rank::tokens(w)).collect();
    let not = match (rank::fts_any(&words), rank::fts_whole(&words)) {
        (Some(any), Some(whole)) => Some(Arc::new(ids(in_text, &[&any, &whole])?)),
        _ => None,
    };
    Ok(Filters { ext: ops.ext.clone(), ids: only.map(Arc::new), not, ..Default::default() })
}

// Where a query's folder is (place_dir; a test's own)
pub type Places = fn(query::Place) -> Option<PathBuf>;

// Now, and the local time's offset from UTC (to the minute)
pub fn clock() -> query::Clock {
    use windows::Win32::{
        Foundation::SYSTEMTIME,
        System::SystemInformation::{GetLocalTime, GetSystemTime},
    };
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let ms = |t: SYSTEMTIME| query::civil_ms(t.wYear as i64, t.wMonth as i64, t.wDay as i64, t.wHour as i64, t.wMinute as i64, t.wSecond as i64);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    // The two calls may fall on either side of a second
    query::Clock { now, offset: ((ms(local) - ms(utc)) as f64 / 60_000.0).round() as i64 * 60_000, offset_at: local_offset }
}

// The local time's offset from UTC at a local time (ms as if UTC), by the time zone's rules for that date (summer time)
fn local_offset(local: i64) -> i64 {
    use windows::Win32::{Foundation::SYSTEMTIME, System::Time::TzSpecificLocalTimeToSystemTime};
    let (y, mo, d, h, mi, s) = query::civil(local);
    let st = SYSTEMTIME { wYear: y as u16, wMonth: mo as u16, wDay: d as u16, wHour: h as u16, wMinute: mi as u16, wSecond: s as u16, ..Default::default() };
    let mut utc = SYSTEMTIME::default();
    if unsafe { TzSpecificLocalTimeToSystemTime(None, &st, &mut utc) }.is_err() {
        return clock().offset;
    }
    local - query::civil_ms(utc.wYear as i64, utc.wMonth as i64, utc.wDay as i64, utc.wHour as i64, utc.wMinute as i64, utc.wSecond as i64)
}

// The pill's search: filters from the query's words; no words left lists the newest files they keep. With words, what
// the filters keep comes first only where its words matched (the meaning search finds something for any query), then
// the query as typed without them, then what the filters keep by meaning alone; nothing that matched both ways means the
// filters were dropped. The query's translation is searched beside each of its searches; the files shown get their
// excerpt from where the query is in them (deepen); meaning: false searches by words alone (search_also). Blocks: a
// worker's.
fn find_as(db_path: &Path, settings: &Value, q: &str, clock: query::Clock, place: Places, also: Option<&Also>, meaning: bool) -> Result<Found, String> {
    let mut found = found(db_path, settings, q, clock, place, also, meaning)?;
    if !found.listing() && db_path.is_file() {
        let words = if found.dropped { found.understood.typed.as_str() } else { found.understood.words.as_str() };
        let terms = rank::with_stems(query::terms(&also.map_or_else(|| words.to_string(), |a| format!("{words} {}", a.words))));
        let c = {
            let _p = crate::perf::span("find.db.open");
            db::reader(db_path)?
        };
        let _p = crate::perf::span("find.deepen");
        deepen(&c, &mut found.hits, &terms, SHOWN);
    }
    Ok(found)
}

fn found(db_path: &Path, settings: &Value, q: &str, clock: query::Clock, place: Places, also: Option<&Also>, meaning: bool) -> Result<Found, String> {
    let mut u = query::understand(q, clock);
    let ready = db_path.is_file();
    let c = if ready && u.ops.any() {
        let c = {
            let _p = crate::perf::span("find.db.open");
            db::reader(db_path)?
        };
        Some(c).filter(db::ready)
    } else {
        None
    };
    let hard = match c {
        Some(c) => hard(&c, &u.ops)?,
        None => Filters { ext: u.ops.ext.clone(), ..Default::default() },
    };
    let all = Filters { limit: SHOWN, ..hard.clone() };
    let search = |words: &str, f: &Filters| if words.trim().is_empty() { Ok(Vec::new()) } else { search_also(db_path, settings, words, f, also, meaning) };
    // The newest files a filter keeps (no words to look for)
    let newest = |f: &Filters| -> Result<Vec<Hit>, String> {
        if !ready {
            return Ok(Vec::new());
        }
        let c = {
            let _p = crate::perf::span("find.db.open");
            db::reader(db_path)?
        };
        let ids = db::recent(&c, f.after, f.before, |m| f.keep(m), SHOWN)?;
        hits(&c, ids.into_iter().map(|id| (id, 0.0)).collect(), &[], &[], None, SHOWN, &[])
    };
    // A year among the words is part of a name when a file the words find has it in its name; else it's a date
    if let Some(y) = u.year.map(|y| y.to_string()) {
        if !search(&u.words, &all)?.iter().any(|h| rank::fts_text(&h.name).split(' ').any(|w| w == y)) {
            (u.after, u.before) = query::year_span(clock, y.parse().unwrap_or(0));
            u.said.push(y.clone());
            u.words = u.words.split(' ').filter(|w| *w != y).collect::<Vec<_>>().join(" ");
        }
    }
    if !u.filtered() {
        let list = if u.words.is_empty() && all.any() { newest(&all)? } else { search(&u.words, &all)? };
        return Ok(Found { matched: list.len(), hits: list, understood: u, dropped: false });
    }
    let f = filters_of(&u, SHOWN, place, &hard);
    if u.words.is_empty() {
        let list = newest(&f)?;
        if !list.is_empty() {
            return Ok(Found { matched: list.len(), hits: list, understood: u, dropped: false });
        }
        let typed = if u.typed.trim().is_empty() && all.any() { newest(&all)? } else { search(&u.typed, &all)? };
        return Ok(Found { hits: typed, understood: u, dropped: true, matched: 0 });
    }
    let (list, matched) = merged(search(&u.words, &f)?, search(&u.typed, &all)?);
    Ok(Found { hits: list, understood: u, dropped: matched == 0, matched })
}

// A filtered search's list from what the filters kept (`kept`) and what the query as typed finds without them (`typed`):
// the kept files whose words matched first, then the other two in turn, the filters' by meaning first (a right filter's
// still lead). When none of the kept files has the words the filters
// are dropped: the query as typed in its own order, then what they keep by meaning, so a wrong filter never moves the
// file the words meant. Each file once, SHOWN at most; how many lead because their words matched.
fn merged(kept: Vec<Hit>, typed: Vec<Hit>) -> (Vec<Hit>, usize) {
    let (mut list, by_meaning): (Vec<Hit>, Vec<Hit>) = kept.into_iter().partition(|h| h.keyword.is_some());
    let matched = list.len();
    let mut rest = Vec::new();
    if matched == 0 {
        rest.extend(typed);
        rest.extend(by_meaning);
    } else {
        let mut typed = typed.into_iter();
        for m in by_meaning {
            rest.push(m);
            rest.extend(typed.next());
        }
        rest.extend(typed);
    }
    for h in rest {
        if !list.iter().any(|x| x.path == h.path) {
            list.push(h);
        }
    }
    list.truncate(SHOWN);
    (list, matched)
}

// How many characters of a file's text its row shows (after its folder, date and size, on one line)
const EXCERPT: usize = 100;

// What the Find files bar shows (app.rs find_view): the apps and Windows settings pages the query names (`apps`, above
// the files, also while file search is off), what it found, or why nothing can be (file search is off, there's no index
// yet, an error). `more`: where the files the query's filters kept end and those found without them begin ("More
// matches"; -1: none). With it, the files the reranker may reorder (none for a listing by date: Found::listing). also:
// the query's translation, searched beside it (its words are marked too). meaning: false when the embedding model
// isn't installed, so the bar can say what would find more (a search that ran only); fetching: it's downloading. wait:
// false searches by words
// alone while the embedding model isn't loaded, and `first` (the bar's typed search) also until it is warm
// (by_words_first; `later`: meaning_later brings what it finds), so the rows never wait for its load, first embed or the
// vectors' read. typed: the user typed q in the bar (not the selection it opened with, a step's query or a re-search).
// Blocks: a worker's.
fn results(settings: &Value, q: &str, also: Option<&Also>, wait: bool, first: bool, typed: bool) -> (Value, Vec<Hit>) {
    let _p = crate::perf::span("find.results");
    let home = paths::home_dir().map(|h| h.to_string_lossy().into_owned());
    // A path typed: its folder's list, also while file search is off (no index, no apps). Text not typed (a page's, an
    // attacker's) never lists a \\ path, which for a share connects to its host and sends the user's NTLM hash.
    let path = query::path_query(q, home.as_deref(), |v| std::env::var(v).ok()).filter(|(dir, _)| typed || !(dir.starts_with(r"\\") || dir.starts_with("//")));
    if let Some((dir, start)) = path {
        let terms: Vec<&str> = [start.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
        let mut data = json!({"query": q, "state": "ok", "error": "", "said": [], "more": -1, "terms": terms, "files": [], "apps": []});
        let browsed = {
            let _p = crate::perf::span("find.browse");
            browse(Path::new(&dir), &start)
        };
        match browsed {
            Ok(found) => {
                let _p = crate::perf::span("find.browse.rows");
                let clock = clock();
                let row = |h: &Hit| {
                    let size = if h.kind == "folder" { String::new() } else { query::size(h.size) };
                    let meta = [query::when(h.mtime, clock), size].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    json!({"name": h.name, "path": h.path, "kind": h.kind, "meta": meta, "snippet": ""})
                };
                data["files"] = found.iter().map(row).collect::<Vec<_>>().into();
            }
            Err(e) => (data["state"], data["error"]) = ("error".into(), e.into()),
        }
        return (data, Vec::new());
    }
    // Not a path: a kept listing (up to BROWSE_MAX entries) isn't held until the next one
    forget_listing();
    let mut data = json!({"query": q, "state": "ok", "error": "", "said": [], "more": -1, "terms": [], "files": [], "apps": launch_rows(&query::ops(q).1)});
    let db = paths::index_file();
    if settings["files"]["on"] != true {
        data["state"] = "off".into();
        return (data, Vec::new());
    }
    if !db.is_file() {
        data["state"] = "empty".into();
        return (data, Vec::new());
    }
    let clock = clock();
    let model = builtin::embed_model(settings).filter(|m| m.3);
    let loaded = model.as_ref().is_some_and(|m| builtin::loaded(&m.0));
    if model.is_some() && !loaded {
        EMBEDDED.store(false, Ordering::Relaxed); // the next server's first embed is slow again
    }
    let warm = EMBEDDED.load(Ordering::Relaxed) && READ.load(Ordering::Relaxed);
    let cold = by_words_first(wait, first, model.is_some(), loaded, warm);
    if cold {
        crate::perf::count("find.cold");
    }
    let found = if q.trim().is_empty() {
        let _p = crate::perf::span("find.recent");
        recent_hits(&db).map(|hits| Found { matched: hits.len(), hits, understood: query::understand("", clock), dropped: false })
    } else {
        let _p = crate::perf::span("find.search");
        find_as(&db, settings, q, clock, place_dir, also, !cold)
    };
    match found {
        Err(e) => {
            data["state"] = "error".into();
            data["error"] = e.into();
            (data, Vec::new())
        }
        Ok(found) => {
            let words = if found.dropped { &found.understood.typed } else { &found.understood.words };
            let mut terms = rank::with_stems(query::terms(&also.map_or_else(|| words.to_string(), |a| format!("{words} {}", a.words))));
            // What a typo's correction found is marked too
            for f in index_words(&db).map(|w| rank::corrections(&w.words, words)).unwrap_or_default() {
                if !terms.contains(&f) {
                    terms.push(f);
                }
            }
            let files: Vec<Value> = found
                .hits
                .iter()
                .map(|h| {
                    let folder = Path::new(&h.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    let size = if h.kind == "folder" { String::new() } else { query::size(h.size) };
                    let meta = [query::folder_label(&folder, home.as_deref()), query::when(h.mtime, clock), size];
                    json!({"name": h.name, "path": h.path, "kind": h.kind, "meta": meta.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
                           "snippet": query::excerpt(&h.snippet, &terms, EXCERPT)})
                })
                .collect();
            if let Some(m) = found.more() {
                data["more"] = m.into();
            }
            data["files"] = files.into();
            data["said"] = json!(found.understood.said);
            data["terms"] = json!(terms);
            let model = builtin::embed_model(settings);
            data["meaning"] = model.as_ref().is_some_and(|m| m.3 || m.4).into(); // off on purpose: no nudge
            data["fetching"] = model.is_some_and(|m| !m.3 && !builtin::download_of(&m.0).0.is_null()).into();
            data["later"] = (cold && !found.listing()).into();
            let rank = if found.listing() { Vec::new() } else { found.hits };
            (data, rank)
        }
    }
}

// What the bar lists before anything is typed: the files and folders opened from it last (opened.db) and the newest
// modified files, by when that was, newest first; support files left out, SHOWN at most. A listing (never reranked).
// Blocks: a worker's.
fn recent_hits(db_path: &Path) -> Result<Vec<Hit>, String> {
    use rusqlite::OptionalExtension;
    let c = {
        let _p = crate::perf::span("find.db.open");
        db::reader(db_path)?
    };
    if !db::ready(&c) {
        return Ok(Vec::new());
    }
    let mut opened: Vec<(String, (i64, i64))> = db::opened(&db::opened_file(db_path)).into_iter().collect();
    opened.sort_by_key(|x| std::cmp::Reverse(x.1 .1));
    let known = index_words(db_path);
    // By lowercase path, made once a key isn't an indexed file's
    let mut folders: Option<HashMap<String, &Folder>> = None;
    let mut st = c.prepare("SELECT id FROM files WHERE key = ?1").map_err(|e| e.to_string())?;
    let (mut ranked, mut dirs): (Vec<(i64, f64)>, Vec<(Folder, bool)>) = (Vec::new(), Vec::new());
    for (key, (_, last)) in opened.into_iter().take(SHOWN) {
        if let Some(id) = st.query_row([&key], |r| r.get::<_, i64>(0)).optional().map_err(|e| e.to_string())? {
            ranked.push((id, last as f64));
        } else if let Some(f) = folders.get_or_insert_with(|| known.iter().flat_map(|k| &k.folders).map(|f| (f.path.to_lowercase(), f)).collect()).get(&key) {
            dirs.push(((*f).clone(), false));
            ranked.push((-(dirs.len() as i64), last as f64));
        }
    }
    for id in db::recent(&c, None, None, |_| true, SHOWN * 2)? {
        if !ranked.iter().any(|x| x.0 == id) {
            ranked.push((id, 0.0));
        }
    }
    let mut list = hits(&c, ranked, &[], &[], None, usize::MAX, &dirs)?;
    list.retain(|h| !h.support);
    for h in &mut list {
        h.score = h.score.max(h.mtime as f64);
    }
    list.sort_by(|a, b| b.score.total_cmp(&a.score));
    list.truncate(SHOWN);
    Ok(list)
}

// A typed path's folder (query::path_query) listed: the names that start with what's typed after its last \, then
// those that have it, folders before files, by name, SHOWN at most; hidden and system ones left out. The entries'
// attributes, times and sizes come from the folder's listing: no file is opened, so a cloud placeholder isn't fetched.
// A folder that isn't there lists nothing. It reads BROWSE_MAX entries for BROWSE_TIME at most (a huge folder, a slow
// share: the search worker is the bar's only one). The last folder's listing is kept BROWSE_KEEP from its read and
// filtered in memory, so typing the name part doesn't read the folder (a share) again for each key, while the folder's
// own modified time is the same: an entry made, deleted or renamed shows at once, an entry's new size or time after
// that. Blocks (a share): a worker's.
const BROWSE_MAX: usize = 20_000;
const BROWSE_TIME: Duration = Duration::from_millis(1500);
const BROWSE_KEEP: Duration = Duration::from_secs(3);

// A folder's entry as browse shows it (hidden and system ones aren't kept)
struct Entry {
    name: String,
    low: String,
    dir: bool,
    kind: String,
    mtime: i64,
    size: i64,
    path: String,
}

// The last folder listed: `dir` as typed (its entries' paths are built from it), when it was read, the folder's own
// modified time then (a create, delete or rename in it changes that, on NTFS and SMB)
struct Listing {
    dir: std::ffi::OsString,
    read: Instant,
    modified: std::time::SystemTime,
    entries: Vec<Entry>,
}

static LISTING: Mutex<Option<Listing>> = Mutex::new(None);

// Drops the kept listing: a row's act changed a folder (core/engine/rowacts.rs), or a search isn't a path's
pub fn forget_listing() {
    *LISTING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn browse(dir: &Path, start: &str) -> Result<Vec<Hit>, String> {
    browse_in(&LISTING, dir, start, Instant::now())
}

// browse with its cache and clock given (tests). A failed read, a folder that isn't there (it may appear) or whose
// modified time can't be read isn't kept. The read runs with the cache unlocked: another search (a pill's files step)
// doesn't wait for it.
fn browse_in(cache: &Mutex<Option<Listing>>, dir: &Path, start: &str, now: Instant) -> Result<Vec<Hit>, String> {
    let modified = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    {
        let mut kept = cache.lock().unwrap_or_else(|e| e.into_inner());
        let same = |l: &&Listing| l.dir.as_os_str() == dir.as_os_str() && now < l.read + BROWSE_KEEP && Some(l.modified) == modified;
        if let Some(l) = kept.as_ref().filter(same) {
            crate::perf::count("find.browse.cached");
            return Ok(pick(&l.entries, start));
        }
        *kept = None;
    }
    let Some(entries) = list_dir(dir)? else { return Ok(Vec::new()) };
    let found = pick(&entries, start);
    if let Some(modified) = modified {
        *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(Listing { dir: dir.as_os_str().to_owned(), read: now, modified, entries });
    }
    Ok(found)
}

// The folder's shown entries in listing order, None when it isn't there
fn list_dir(dir: &Path) -> Result<Option<Vec<Entry>>, String> {
    use std::os::windows::fs::MetadataExt;
    let read = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let until = Instant::now() + BROWSE_TIME;
    let mut entries = Vec::new();
    for (i, e) in read.flatten().enumerate() {
        if i >= BROWSE_MAX || Instant::now() >= until {
            break;
        }
        let Ok(m) = e.metadata() else { continue };
        let attrs = m.file_attributes();
        if attrs & (rules::HIDDEN | rules::SYSTEM) != 0 {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let low = name.to_lowercase();
        let dir = attrs & rules::DIRECTORY != 0;
        let kind = if dir { "folder".to_string() } else { rules::kind(&rules::ext(&name)).to_string() };
        let mtime = m.modified().map_or(0, ms_of);
        let size = if dir { 0 } else { m.len() as i64 };
        let path = e.path().to_string_lossy().into_owned();
        entries.push(Entry { name, low, dir, kind, mtime, size, path });
    }
    Ok(Some(entries))
}

// The entries whose names have `start`: those starting with it first, folders before files, by name (a stable sort:
// equal names stay in listing order), SHOWN at most
fn pick(entries: &[Entry], start: &str) -> Vec<Hit> {
    let start = start.to_lowercase();
    let mut found: Vec<(bool, bool, &Entry)> = entries.iter().filter(|e| e.low.contains(&start)).map(|e| (!e.low.starts_with(&start), !e.dir, e)).collect();
    found.sort_by(|a, b| (a.0, a.1, &a.2.low).cmp(&(b.0, b.1, &b.2.low)));
    found.truncate(SHOWN);
    let hit = |e: &Entry| Hit {
        path: e.path.clone(),
        name: e.name.clone(),
        kind: e.kind.clone(),
        size: e.size,
        mtime: e.mtime,
        snippet: String::new(),
        score: 0.0,
        keyword: None,
        chunk: None,
        support: false,
        used: None,
        named: 2,
    };
    found.into_iter().map(|x| hit(x.2)).collect()
}

// The apps and settings pages whose names match the query well enough to go above the files (launcher::find's
// `above`): their id (what UiEvent::Launch opens), name and line
fn launch_rows(q: &str) -> Vec<Value> {
    let _p = crate::perf::span("find.apps");
    let found = launcher::find(q);
    let rows = found.above.iter().map(|e| {
        let (kind, line) = match e.kind {
            launcher::Kind::App => ("app", "App".to_string()),
            launcher::Kind::Setting if e.area.is_empty() => ("setting", "Settings".to_string()),
            launcher::Kind::Setting => ("setting", format!("Settings · {}", e.area)),
        };
        json!({"id": e.id, "name": e.name, "kind": kind, "line": line})
    });
    rows.collect()
}

// The Find files bar's searches as you type (UiEvent::FindFiles): one worker at a time; a query typed while it searches
// waits, and only the latest one runs. Each reply is App's "find" command with the bar and the query's number, so the
// bar shows only newer results than it has; a search that panics still replies (never a bar left waiting). typed: false
// for the selection the bar opened with (results).
static FINDING: Mutex<Latest<(BarId, u64, String, bool)>> = Mutex::new(Latest::new());

// One job at a time, and of what's asked meanwhile only the latest waits (also the prompt bar's routing,
// answers::session::route_later)
pub(crate) struct Latest<T> {
    pub(crate) busy: bool,
    next: Option<T>,
}

impl<T> Latest<T> {
    pub(crate) const fn new() -> Self {
        Latest { busy: false, next: None }
    }

    // true: nothing runs, so start a worker for it
    pub(crate) fn put(&mut self, t: T) -> bool {
        self.next = Some(t);
        !std::mem::replace(&mut self.busy, true)
    }

    // The worker's next job; None: it's done (and the next put starts one)
    pub(crate) fn take(&mut self) -> Option<T> {
        let next = self.next.take();
        self.busy = next.is_some();
        next
    }
}

pub fn find_later(bar: BarId, seq: u64, q: String, typed: bool) {
    let lock = || FINDING.lock().unwrap_or_else(|e| e.into_inner());
    if !lock().put((bar, seq, q, typed)) {
        return;
    }
    let reply = |bar: BarId, seq: u64, q: &str, data: Value| send(CoreMsg::Command(json!({"cmd": "find", "bar": bar, "seq": seq, "query": q, "data": data})));
    let failed = |e: &str| json!({"state": "error", "error": e, "files": []});
    let started = spawn_job("find files", move || loop {
        // Its own statement, so the lock isn't held while it searches
        let next = lock().take();
        let Some((bar, seq, q, typed)) = next else { break };
        let job = crate::perf::span("find.job");
        let settings = store::snapshot();
        let (data, hits) = catch_unwind(AssertUnwindSafe(|| {
            warm(&settings);
            results(&settings, &q, None, false, true, typed)
        }))
        .unwrap_or_else(|_| (failed("something went wrong (rondell.log)"), Vec::new()));
        drop(job);
        let rank = RankLater::of(bar, seq, &q, &data, hits);
        reply(bar, seq, &q, data);
        rank.start();
    });
    if !started {
        let next = lock().take();
        if let Some((bar, seq, q, _)) = next {
            reply(bar, seq, &q, failed("no worker for it"));
        }
        lock().busy = false;
    }
}

// --- The reranker: the bar's first files in a model's order, once the list is shown ---

// How soon after a list is shown its new order may come (App drops a later one: by then someone may be reading the list
// or about to press Enter); the rerank, its server's load included, gets that long from when the list was sent. The CPU's
// N is picked for about 0.5 s.
pub const RERANK_WINDOW: Duration = Duration::from_millis(600);

// A shown list to rerank: the bar, its search's number, the query as typed, its files, where "More matches" is and when
// the list was sent
struct Ranking {
    bar: BarId,
    seq: u64,
    q: String,
    hits: Vec<Hit>,
    kept: usize,
    at: Instant,
}

// A list's rerank, started once the list itself is sent (start); nothing for fewer than two files or a list that isn't
// ranked. `later`: the list was searched by words alone while the embedding model loads, so the search
// by meaning follows (meaning_later).
pub struct RankLater {
    rank: Option<Ranking>,
    later: Option<(BarId, u64, String)>,
}

impl RankLater {
    fn of(bar: BarId, seq: u64, q: &str, data: &Value, hits: Vec<Hit>) -> Self {
        // The files the filters kept, before "More matches" (0: no such line)
        let kept = data["more"].as_u64().unwrap_or(0) as usize;
        RankLater {
            rank: (hits.len() >= 2).then(|| Ranking { bar, seq, q: query::ops(q).1, hits, kept, at: Instant::now() }),
            later: (data["later"] == true).then(|| (bar, seq, q.to_string())),
        }
    }

    pub fn start(self) {
        if let Some(j) = self.rank {
            rerank_later(j);
        }
        if let Some(l) = self.later {
            meaning_later(l);
        }
    }
}

// The bar's lists searched by words alone while the embedding model loaded (results' `later`): the query searched again
// once the model is there (its load waited for here, QUERY_WAIT at most) on a worker that runs only the latest, answered
// with App's "find-meaning" command, which adds what it found to the list without moving a row under the user. Never
// reranked: the reranker's window is long past.
static MEANING: Mutex<Latest<(BarId, u64, String)>> = Mutex::new(Latest::new());

fn meaning_later(job: (BarId, u64, String)) {
    let lock = || MEANING.lock().unwrap_or_else(|e| e.into_inner());
    if !lock().put(job) {
        return;
    }
    let started = spawn_job("find by meaning", move || loop {
        let next = lock().take();
        let Some((bar, seq, q)) = next else { break };
        let settings = store::snapshot();
        if let Ok((data, _)) = catch_unwind(AssertUnwindSafe(|| results(&settings, &q, None, true, false, false))) {
            if data["state"] == "ok" {
                send(CoreMsg::Command(json!({"cmd": "find-meaning", "bar": bar, "seq": seq, "data": data})));
            }
        }
    });
    if !started {
        let _ = lock().take();
        lock().busy = false;
    }
}

// A Find files step's results (results) and their rerank: the step takes the number of the bar it will open (the "files"
// command names it, App's find_open gives it to the bar) and its list is that bar's list 0, so the order applies to it on
// the same terms as a typed search's
pub fn step_results(settings: &Value, q: &str) -> (BarId, Value, RankLater) {
    let bar = super::new_bar();
    let (data, hits) = results(settings, q, None, false, false, false);
    let rank = RankLater::of(bar, 0, q, &data, hits);
    (bar, data, rank)
}

static RANKING: Mutex<Latest<Ranking>> = Mutex::new(Latest { busy: false, next: None });

// A find bar searches (or a Find files step opens one): the reranker's server starts for the searches to come, and the
// translations' chat model when the user has two languages or more and none runs (builtin::translate_warm). Only on a
// user's search, so they never run otherwise. A worker's (it looks at the model's files).
pub fn warm(settings: &Value) {
    if settings["files"]["on"] == true {
        builtin::rerank_warm(settings);
        if translating(settings).is_some() {
            builtin::translate_warm(settings);
        }
    }
}

// --- The query in the user's other languages ---

// The most languages a query is translated into (a request each, at once)
const TRANSLATE_LANGUAGES: usize = 3;
// How long a translation may take, from when it's asked: the search with it and the reranker must still come within
// RERANK_WINDOW, which needs AFTER_TRANSLATE (graphics card: translating p50 0.12 s, p90 0.14; the search 0.04, the
// rerank p90 0.22). With less than TRANSLATE_MIN left (a list that waited behind another one's pass), none.
const TRANSLATE_WAIT: Duration = Duration::from_millis(300);
const AFTER_TRANSLATE: Duration = Duration::from_millis(250);
const TRANSLATE_MIN: Duration = Duration::from_millis(100);
// Translations that missed their full TRANSLATE_WAIT one after another: then none for the rest of the session (a chat
// model on the CPU takes ~0.6 s, so it would never come in time)
const TRANSLATE_MISSES: u32 = 2;
static MISSES: AtomicU32 = AtomicU32::new(0);

// When a translation asked now must be in (the second pass's window ends at window_end), and whether that's its full
// time (only a miss with it counts against translating here); None: too little time left, nothing asked
fn translate_budget(now: Instant, window_end: Instant) -> Option<(Instant, bool)> {
    let end = (now + TRANSLATE_WAIT).min(window_end.checked_sub(AFTER_TRANSLATE).unwrap_or(now));
    let left = end.saturating_duration_since(now);
    (left >= TRANSLATE_MIN).then_some((end, left >= TRANSLATE_WAIT))
}

// The misses in a row after a translation: one that came starts again, one that missed its full time counts
fn misses_after(misses: u32, came: bool, missed_full: bool) -> u32 {
    if came {
        0
    } else {
        misses + u32::from(missed_full)
    }
}

// The languages a search is translated into here (pure::translation_languages), when it is: two or more of the user's,
// the reranker on a graphics card (the budgets above are a card's: with the CPU's reranker, sized for 0.5 s, a
// translation would leave it no time, and a PC without a card would load a chat model it can't use in time), and
// translations not too slow this session. warm() starts the chat model only then too.
fn translating(settings: &Value) -> Option<Vec<&'static str>> {
    let card = builtin::rerank_device().is_some_and(|(gpu, _)| gpu);
    (card && MISSES.load(Ordering::Relaxed) < TRANSLATE_MISSES).then_some(())?;
    pure::translation_languages(&route::user_languages(settings), TRANSLATE_LANGUAGES)
}

// The query in the user's languages (Settings' "Your languages", else Windows'), when it's translated here
// (translating), by the built-in chat model that's loaded (builtin::translate), with the translation's meaning. Words
// and compounds of the other language find what the query's own can't ("employment contract" → "arbeitsvertrag");
// the meaning side already crosses languages, but its own words are nearer. window_end: when the second pass must be
// done. None: not translated here, no model loaded, no time left, or it failed. Nothing about the query is logged.
// Blocks: a worker's.
pub fn translations(settings: &Value, q: &str, window_end: Instant) -> Option<Also> {
    let langs = translating(settings)?;
    let (end, full) = translate_budget(Instant::now(), window_end)?;
    let got = builtin::translate(q, &langs, end);
    let missed = got.is_err() && Instant::now() >= end;
    MISSES.store(misses_after(MISSES.load(Ordering::Relaxed), got.is_ok(), full && missed), Ordering::Relaxed);
    let words = got.ok()?.join(" ");
    // Its meaning, on the embedding model's server the search just used
    let vec = builtin::embed_model(settings)
        .filter(|m| m.3)
        .and_then(|_| builtin::embed(settings, &[&words], builtin::Prefix::Query, None, Instant::now() + Duration::from_secs(1)).ok())
        .and_then(|mut v| v.pop());
    Some(Also { words, vec })
}

// How many of a list's files the reranker gets here (rank::rerank_n); None: it isn't ready (not downloaded, or its
// warm-up hasn't timed it yet)
fn rerank_n_here(files: usize) -> Option<usize> {
    let (gpu, doc_ms) = builtin::rerank_device()?;
    Some(rank::rerank_n(gpu, doc_ms, SHOWN).min(files))
}

// The reranker's order for a list's first n files, as places in the list, best first (rank::rerank_order: what the
// filters kept stays before "More matches", support files after the others, names that are the query's words first),
// with recency and usage on top (rank::rerank_with_use). folder: a file's folder as the reranker reads it. Blocks: a
// worker's.
#[allow(clippy::too_many_arguments)]
pub fn rerank_hits(
    settings: &Value,
    q: &str,
    hits: &[Hit],
    n: usize,
    kept: usize,
    folder: &dyn Fn(&Hit) -> String,
    deadline: Instant,
) -> Result<Vec<usize>, String> {
    let hits = &hits[..n.min(hits.len())];
    let docs: Vec<String> =
        hits.iter().map(|h| rank::rerank_text(&h.name, &folder(h), &rules::type_label(&rules::ext(&h.name)), h.mtime, &h.snippet)).collect();
    let scores = builtin::rerank(settings, q, &docs, deadline)?;
    let (support, named): (Vec<bool>, Vec<u8>) = hits.iter().map(|h| (h.support, h.named)).unzip();
    let (mtimes, used): (Vec<i64>, Vec<Option<(i64, i64)>>) = hits.iter().map(|h| (h.mtime, h.used)).unzip();
    let hit: Vec<bool> = hits.iter().map(|h| h.keyword.is_some()).collect();
    Ok(rank::rerank_order(kept, &support, &named, &rank::rerank_with_use(&scores, &mtimes, &used, &named, &hit, RERANK_USE_ALPHA)))
}

// What a shown list becomes once it's on screen, as App's command for it (None: it stays as it is): when the query's
// translation (translations) finds files the list doesn't have, its own list (`search`: results with the translation),
// in the reranker's order, replaces it ("find-more": data); else the reranker's order for the list's first files
// ("find-rank": order). Err: the reranker failed (a new list still comes, in its search's order). folder: a file's
// folder as the reranker reads it. Blocks: a worker's.
#[allow(clippy::type_complexity)]
fn after_shown(
    settings: &Value,
    j: &Ranking,
    also: Option<&Also>,
    search: &dyn Fn(&Also) -> (Value, Vec<Hit>),
    folder: &dyn Fn(&Hit) -> String,
    deadline: Instant,
) -> (Option<Value>, Result<(), String>) {
    let more = also.map(search).filter(|(_, hits)| hits.iter().any(|h| !j.hits.iter().any(|x| x.path == h.path)));
    let (hits, kept) = match &more {
        Some((data, hits)) => (hits.as_slice(), data["more"].as_u64().unwrap_or(0) as usize),
        None => (j.hits.as_slice(), j.kept),
    };
    let ranked = match rerank_n_here(hits.len()).filter(|&n| n >= 2) {
        Some(n) => rerank_hits(settings, &j.q, hits, n, kept, folder, deadline).map(Some),
        None => Ok(None),
    };
    let order = ranked.as_ref().ok().cloned().flatten();
    let cmd = match (more, order) {
        (Some((mut data, _)), order) => {
            let files = data["files"].as_array().cloned().unwrap_or_default();
            if let Some(files) = order.and_then(|o| pure::reorder_head(&files, &o)) {
                data["files"] = files.into();
            }
            Some(json!({"cmd": "find-more", "bar": j.bar, "seq": j.seq, "data": data}))
        }
        (None, Some(order)) => Some(json!({"cmd": "find-rank", "bar": j.bar, "seq": j.seq, "order": order})),
        (None, None) => None,
    };
    (cmd, ranked.map(drop))
}

// After a search's reply: its translation's files and the reranker's order (after_shown) on a worker that runs only the
// latest list, answered with App's "find-more" or "find-rank" command, which the bar applies only to the list it still
// shows untouched. Anything that goes wrong leaves the list as it is: logged once a minute at most, never with the query
// or a file.
fn rerank_later(job: Ranking) {
    let lock = || RANKING.lock().unwrap_or_else(|e| e.into_inner());
    if !lock().put(job) {
        return;
    }
    let started = spawn_job("rerank files", move || loop {
        let next = lock().take();
        let Some(j) = next else { break };
        let home = paths::home_dir().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = |h: &Hit| rank::folder_words(&Path::new(&h.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), &home);
        // A list that waited behind another one's rerank may be too old already
        let deadline = j.at + RERANK_WINDOW;
        if Instant::now() >= deadline {
            continue;
        }
        let settings = store::snapshot();
        let search = |a: &Also| results(&settings, &j.q, Some(a), false, false, false);
        let after = catch_unwind(AssertUnwindSafe(|| {
            let _p = crate::perf::span("find.rank.later");
            let also = translations(&settings, &j.q, deadline);
            after_shown(&settings, &j, also.as_ref(), &search, &folder, deadline)
        }));
        if let Ok((Some(cmd), _)) = &after {
            send(CoreMsg::Command(cmd.clone()));
        }
        match after {
            Ok((_, Ok(()))) => {}
            _ => {
                static LOGGED: Mutex<Option<Instant>> = Mutex::new(None);
                let mut at = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
                if at.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
                    *at = Some(Instant::now());
                    crate::log("file search: a rerank didn't answer; the list keeps its order");
                }
            }
        }
    });
    if !started {
        let _ = lock().take();
        lock().busy = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // find_later's queue: one worker, and only the latest query waits for it
    #[test]
    fn only_the_latest_search_waits() {
        let mut l = Latest { busy: false, next: None };
        assert!(l.put(1), "nothing runs: a worker starts");
        assert!(!l.put(2) && !l.put(3), "one runs: they wait");
        assert_eq!(l.take(), Some(3), "only the latest");
        assert_eq!(l.take(), None, "then the worker is done");
        assert!(!l.busy && l.put(4), "and the next query starts one again");
    }

    // The bar's typed first pass searches by meaning at once only with the model loaded and warm (a query embedded since,
    // the vectors read); a step's or a translation's search only skips an unloaded model; meaning_later's pass (wait)
    // and a PC without the model never go by words first
    #[test]
    fn the_first_pass_never_waits_for_meaning() {
        // (wait, first, present, loaded, warm)
        assert!(!by_words_first(false, true, true, true, true), "warm: at once, as every later search");
        assert!(by_words_first(false, true, true, false, true), "not loaded");
        assert!(by_words_first(false, true, true, true, false), "a fresh server's first embed or unread vectors");
        assert!(!by_words_first(false, false, true, true, false), "a step or translation: loaded is enough");
        assert!(by_words_first(false, false, true, false, false), "but not unloaded");
        assert!(!by_words_first(true, true, true, false, false), "meaning_later waits");
        assert!(!by_words_first(false, true, false, false, false), "no model: words are all there is");
    }

    // What a shown list becomes: a translation that finds other files replaces it (find-more, with its search's data);
    // one that finds the same files, or none, leaves it to the reranker's order (no reranker here: nothing)
    #[test]
    fn a_translation_with_other_files_replaces_the_list() {
        let hit = |p: &str| Hit {
            path: p.into(),
            name: p.into(),
            kind: "document".into(),
            size: 1,
            mtime: 0,
            snippet: String::new(),
            score: 0.0,
            keyword: None,
            chunk: None,
            support: false,
            used: None,
            named: 2,
        };
        let j = Ranking { bar: 7, seq: 3, q: "employment contract".into(), hits: vec![hit("a"), hit("b")], kept: 0, at: Instant::now() };
        let settings = json!({"builtin": {"modelsDir": std::env::temp_dir().join("rondell-no-models").to_string_lossy()}});
        let also = Also { words: "arbeitsvertrag".into(), vec: None };
        let folder = |_: &Hit| String::new();
        let deadline = Instant::now() + Duration::from_secs(2);
        let list = |paths: Vec<&'static str>| {
            move |_: &Also| {
                (json!({"files": paths.iter().map(|p| json!({"path": p})).collect::<Vec<_>>(), "more": -1}), paths.iter().map(|p| hit(p)).collect::<Vec<_>>())
            }
        };
        let (cmd, _) = after_shown(&settings, &j, Some(&also), &list(vec!["c", "a", "b"]), &folder, deadline);
        let cmd = cmd.expect("a new list");
        assert_eq!((cmd["cmd"].as_str(), cmd["bar"].as_u64(), cmd["seq"].as_u64()), (Some("find-more"), Some(7), Some(3)));
        assert_eq!(cmd["data"]["files"][0]["path"], "c", "in its search's order without the reranker");
        let (cmd, _) = after_shown(&settings, &j, Some(&also), &list(vec!["b", "a"]), &folder, deadline);
        assert!(cmd.is_none(), "the same files: the reranker's order or nothing");
        let (cmd, _) = after_shown(&settings, &j, None, &list(vec!["c"]), &folder, deadline);
        assert!(cmd.is_none(), "no translation: nothing new");
    }

    // A Find files step's list is tagged with the bar it will open, a number no other bar gets (App's open_bar keeps it),
    // so the rerank's reply reaches that bar instead of being dropped as another's
    #[test]
    fn a_steps_rerank_names_its_bar() {
        let settings = json!({"files": {"on": false}});
        let (a, data, _) = step_results(&settings, "invoice");
        let (b, _, _) = step_results(&settings, "invoice");
        assert_eq!(data["state"], "off");
        assert!(a > 0 && b > a && super::super::new_bar() > b, "each step its own bar, never one App gives another");
        let hit = |p: &str| Hit {
            path: p.into(),
            name: p.into(),
            kind: "document".into(),
            size: 1,
            mtime: 0,
            snippet: String::new(),
            score: 0.0,
            keyword: None,
            chunk: None,
            support: false,
            used: None,
            named: 2,
        };
        let rank = RankLater::of(a, 0, "invoice", &json!({"more": -1}), vec![hit("x"), hit("y")]);
        assert_eq!(rank.rank.as_ref().map(|j| (j.bar, j.seq)), Some((a, 0)), "the bar's list 0");
        // A list searched by words alone while the meaning model loads is searched again by meaning, for its bar
        let later = RankLater::of(a, 2, "invoice", &json!({"more": -1, "later": true}), vec![]);
        assert_eq!((later.rank.is_none(), later.later), (true, Some((a, 2, "invoice".to_string()))), "also with no file found by words");
        assert!(RankLater::of(a, 2, "invoice", &json!({"more": -1, "later": false}), vec![]).later.is_none());
    }

    // A Find files step's query is the selection (attacker text), not typed: one that names a \\ path (a share, or a
    // \\?\ or \\.\ device path; with either slash, or a %VAR% that expands to one) never lists that folder, which for a
    // share would connect to its host and send the user's NTLM hash. Local \\?\ and \\.\ folders stand in for a share:
    // the same gate, and no test touches the network.
    #[test]
    fn a_steps_selection_never_browses_a_backslash_path() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-seeded-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("marker.txt"), "").unwrap();
        let local = tmp.to_string_lossy().into_owned();
        let var = format!("RONDELL_SEEDED_{}", std::process::id());
        std::env::set_var(&var, format!(r"\\?\{local}"));
        let settings = json!({"files": {"on": false}});
        let queries = [
            format!(r"\\?\{local}\"),
            format!(r"\\.\{local}\"),
            format!(r"\\?\{local}\mark"),
            format!("//?/{}/", local.replace('\\', "/")),
            format!(r"%{var}%\"),
        ];
        let browsed: Vec<&String> = queries.iter().filter(|q| step_results(&settings, q).1["files"].to_string().contains("marker.txt")).collect();
        std::env::remove_var(&var);
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(browsed.is_empty(), "listed from a step's selection: {browsed:?}");
    }

    // The bar's own: a \\ path typed in it lists its folder; the same text as the selection it opened with doesn't
    #[test]
    fn only_a_typed_backslash_path_browses() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-typed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("marker.txt"), "").unwrap();
        let q = format!(r"\\?\{}\", tmp.to_string_lossy());
        let settings = json!({"files": {"on": false}});
        let lists = |typed: bool| results(&settings, &q, None, false, true, typed).0["files"].to_string().contains("marker.txt");
        let (typed, seeded) = (lists(true), lists(false));
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(typed, "typed in the bar");
        assert!(!seeded, "the selection the bar opened with");
    }

    // A translation's time is its own, from when it's asked, short of what the rest of the pass needs; too little left
    // asks none; only a miss with the full time counts, and one that came starts the count again
    #[test]
    fn translation_budget_and_misses() {
        let now = Instant::now();
        let ms = |n: u64| Duration::from_millis(n);
        assert_eq!(translate_budget(now, now + RERANK_WINDOW), Some((now + TRANSLATE_WAIT, true)), "a list just sent: the full time");
        assert_eq!(translate_budget(now, now + ms(450)), Some((now + ms(200), false)), "it waited a while: less, not counted");
        assert_eq!(translate_budget(now, now + ms(300)), None, "too little left: none");
        assert_eq!(translate_budget(now, now), None, "past the window");
        assert_eq!([misses_after(0, false, true), misses_after(1, false, false), misses_after(1, true, false)], [1, 1, 0]);
        assert!(misses_after(misses_after(0, false, true), false, true) >= TRANSLATE_MISSES, "two full misses in a row: done for the session");
    }

    // The bar marks what a stem found: "banker" marks "Bank statement"
    #[test]
    fn stems_are_marked() {
        let terms = rank::with_stems(query::terms("banker 2023"));
        assert_eq!(
            query::marks("Bank statement 2023.pdf", &terms),
            [("".to_string(), "Bank".to_string()), ("Bank statement ".to_string(), "2023".to_string())]
        );
    }

    // A wrong filter never moves the file the words meant: with no kept file matching the words, the query as typed leads
    // in its own order; with some, they lead and the filters' meaning-only files take turns with the typed ones
    #[test]
    fn a_wrong_filter_never_pushes_the_file_down() {
        let hit = |p: &str, kw: bool| Hit {
            path: p.into(),
            name: p.into(),
            kind: "document".into(),
            size: 1,
            mtime: 0,
            snippet: String::new(),
            score: 0.0,
            keyword: kw.then_some(1),
            chunk: None,
            support: false,
            used: None,
            named: 2,
        };
        let names = |l: &[Hit]| l.iter().map(|h| h.path.clone()).collect::<Vec<_>>();
        // "invoice electrician spreadsheet": no spreadsheet has the words; two are near by meaning
        let (list, matched) =
            merged(vec![hit("budget.xlsx", false), hit("rates.xlsx", false)], vec![hit("invoice.pdf", true), hit("notes.txt", true), hit("rates.xlsx", false)]);
        assert_eq!((names(&list), matched), (s(&["invoice.pdf", "notes.txt", "rates.xlsx", "budget.xlsx"]), 0));
        // A right filter: its matching file leads, then its meaning-only files and the typed ones in turn
        let (list, matched) = merged(
            vec![hit("invoice.xlsx", true), hit("budget.xlsx", false)],
            vec![hit("invoice.pdf", true), hit("invoice.xlsx", true), hit("notes.txt", true)],
        );
        assert_eq!((names(&list), matched), (s(&["invoice.xlsx", "budget.xlsx", "invoice.pdf", "notes.txt"]), 1));
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    // An excerpt never reads a cloud placeholder or offline file (reading it would download it), a link, nor a file it
    // can't see
    #[test]
    fn excerpts_skip_placeholders() {
        assert!(here(Some((0x20, 0))) && here(Some((rules::REPARSE, 0x9000_001A))), "a file that's here (a present cloud file is a reparse point)");
        assert!(
            !here(Some((rules::RECALL_ON_DATA_ACCESS, 0))) && !here(Some((rules::RECALL_ON_OPEN | 0x20, 0))) && !here(Some((rules::OFFLINE, 0))) && !here(None)
        );
        assert!(!here(Some((rules::REPARSE, 0xA000_000C))) && !here(Some((rules::REPARSE, 0xA000_0003))), "a symlink or junction would be followed");
    }

    #[test]
    fn roots_from_settings() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let home = Path::new("C:\\Users\\me");
        assert_eq!(roots(&[], Some(home)), ["C:\\Users\\me"]);
        assert_eq!(roots(&s(&["relative\\x", " "]), Some(home)), ["C:\\Users\\me"], "only full paths count");
        assert_eq!(roots(&s(&["D:", "D:\\Photos", "C:\\Work\\", "c:\\work\\a", "\\\\nas\\share"]), Some(home)), ["D:\\", "C:\\Work", "\\\\nas\\share"]);
        assert_eq!(roots(&s(&["C:\\Users\\me\\Documents", "C:\\Users\\me"]), None), ["C:\\Users\\me"], "an outer root takes in an inner one");
        assert_eq!(roots(&s(&["C:\\Work", "C:\\Workshop"]), None), ["C:\\Work", "C:\\Workshop"]);
    }

    #[test]
    fn filters() {
        let m = |ext: &str, kind: &str, mtime: i64, folder: &str| db::Meta { id: 1, ext: ext.into(), kind: kind.into(), mtime, folder: folder.into() };
        let f = Filters { ext: vec!["pdf".into()], after: Some(100), folder: Some("C:\\Docs\\".into()), ..Default::default() };
        assert!(f.keep(&m("pdf", "document", 100, "C:\\Docs")));
        assert!(f.keep(&m("pdf", "document", 200, "c:\\docs\\tax")));
        assert!(!f.keep(&m("pdf", "document", 99, "C:\\Docs")));
        assert!(!f.keep(&m("docx", "document", 200, "C:\\Docs")));
        assert!(!f.keep(&m("pdf", "document", 200, "C:\\Docsx")));
        let k = Filters { kinds: vec!["image".into()], before: Some(50), ..Default::default() };
        assert!(k.keep(&m("jpg", "image", 10, "D:\\")) && !k.keep(&m("jpg", "image", 50, "D:\\")) && !k.keep(&m("pdf", "document", 10, "D:\\")));
    }

    // The filters pick before the keyword list is cut: a PDF ranked below hundreds of files on a common word is found
    #[test]
    fn filters_pick_before_the_cut() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let add = |name: &str, ext: &str, kind: &str| {
            let p = format!("C:\\Docs\\{name}");
            let nf = db::NewFile {
                path: &p,
                folder: "C:\\Docs",
                name,
                ext,
                kind,
                size: 10,
                mtime: 1000,
                state: 0,
                cloud: false,
                words: (&rank::fts_text(name), "docs"),
            };
            d.insert(&nf).unwrap();
        };
        for i in 0..(DEPTH * 2 + 50) {
            add(&format!("data {i}.txt"), "txt", "text");
        }
        // The longest name: bm25 puts it last of them all
        add("data quarterly summary for the board final version.pdf", "pdf", "document");
        drop(d);
        let settings = json!({"builtin": {"modelsDir": tmp.join("no-models").to_string_lossy()}});
        let pdf = Filters { ext: vec!["pdf".into()], ..Default::default() };
        let found = search_in(&path, &settings, "data", &pdf).unwrap();
        assert_eq!(found.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["data quarterly summary for the board final version.pdf"]);
        assert_eq!(search_in(&path, &settings, "data", &Filters::default()).unwrap().len(), LIMIT, "no filters: the best as before");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A word only a file's text has (its snippet or the rest of it) is no typo: it isn't "corrected" to a name's word
    #[test]
    fn text_words_are_no_typos() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let add = |name: &str| {
            let p = format!("C:\\Docs\\{name}");
            d.insert(&db::NewFile {
                path: &p,
                folder: "C:\\Docs",
                name,
                ext: "txt",
                kind: "text",
                size: 10,
                mtime: 1000,
                state: 0,
                cloud: false,
                words: (&rank::fts_text(name), "docs"),
            })
            .unwrap()
        };
        add("electrocian.txt");
        let notes = add("notes.txt");
        d.set_read(notes, "Call the electrician", "встреча с клиентом", (&rank::fts_text("notes.txt"), "docs"), &[]).unwrap();
        drop(d);
        let (_, known) = words_of(&path, (-1, -1, -1)).unwrap().unwrap();
        let words = &known.words;
        assert!(rank::corrections(words, "electrician").is_empty(), "the snippet's word");
        assert!(rank::corrections(words, "клиентом").is_empty(), "the rest of the text's");
        assert_eq!(rank::corrections(words, "electrocain"), ["electrocian"], "a name's typo still");
        assert!(words_of(&path, words_of(&path, (-1, -1, -1)).unwrap().unwrap().0).unwrap().is_none(), "nothing changed: not made again");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Folders by name: an indexed file's folder and those between it and the highest indexed one above it, each with its
    // newest file's time; those named the query first, then the newest; none for a kind or the search syntax's file
    // constraints. A folder's hit is a row of kind "folder" in the fused order.
    #[test]
    fn folder_rows() {
        let rows = vec![
            (r"C:\Docs".to_string(), 5),
            (r"C:\Docs\Taxes\2023".to_string(), 30),
            (r"C:\Docs\Taxes Old".to_string(), 10),
            (r"C:\Docs\Проекты\会议记录".to_string(), 20),
        ];
        let folders = folders_of(rows);
        let mut paths: Vec<&str> = folders.iter().map(|f| f.path.as_str()).collect();
        paths.sort();
        assert_eq!(paths, [r"C:\Docs", r"C:\Docs\Taxes", r"C:\Docs\Taxes Old", r"C:\Docs\Taxes\2023", r"C:\Docs\Проекты", r"C:\Docs\Проекты\会议记录"]);
        let named = |q: &str, f: &Filters| folders_named(&folders, q, f).into_iter().map(|(f, whole)| (f.path, f.mtime, whole)).collect::<Vec<_>>();
        let none = Filters::default();
        assert_eq!(named("taxes", &none), [(r"C:\Docs\Taxes".to_string(), 30, true), (r"C:\Docs\Taxes Old".to_string(), 10, false)]);
        assert_eq!(named("old tax", &none), [(r"C:\Docs\Taxes Old".to_string(), 10, false)]);
        assert_eq!((named("проекты", &none).len(), named("会议记录", &none).len()), (1, 1));
        assert_eq!(named("taxes", &Filters { after: Some(20), ..Default::default() }).len(), 1, "a date keeps the newer");
        assert_eq!(named("taxes", &Filters { folder: Some(r"C:\Docs\Taxes\".into()), ..Default::default() }).len(), 1, "in a folder: it and below");
        assert!(named("taxes", &Filters { kinds: vec!["document".into()], ..Default::default() }).is_empty());
        assert!(named("taxes", &Filters { not: Some(Arc::new(HashSet::new())), ..Default::default() }).is_empty());

        let mut tied = rank::fuse(&[&[7, 8], &[-1, -2]], 60.0);
        files_first(&mut tied);
        assert_eq!(tied.iter().map(|x| x.0).collect::<Vec<_>>(), [7, -1, 8, -2], "a folder level with a file comes after it");

        let tmp = std::env::temp_dir().join(format!("rondell-files-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let id = d
            .insert(&db::NewFile {
                path: r"C:\Docs\taxes.pdf",
                folder: r"C:\Docs",
                name: "taxes.pdf",
                ext: "pdf",
                kind: "document",
                size: 10,
                mtime: 7,
                state: 0,
                cloud: false,
                words: (&rank::fts_text("taxes.pdf"), "docs"),
            })
            .unwrap();
        drop(d);
        let c = db::reader(&path).unwrap();
        let found = folders_named(&folders, "taxes", &none);
        let h = hits(&c, vec![(-1, 0.3), (id, 0.2), (-2, 0.1)], &[id], &[], None, 0, &found).unwrap();
        let got: Vec<(&str, &str, Option<usize>)> = h.iter().map(|h| (h.name.as_str(), h.kind.as_str(), h.keyword)).collect();
        assert_eq!(got, [("Taxes", "folder", Some(1)), ("taxes.pdf", "document", Some(1)), ("Taxes Old", "folder", Some(2))]);
        drop(c);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A support file the query names (its name, or its name but the extension, in any script) keeps its place; one it
    // only matches still goes after the others, unless the query asks for such files
    #[test]
    fn a_support_file_the_query_names_keeps_its_place() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-support-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let mut ids = Vec::new();
        for name in ["acme-big.log", "acme notes.docx", "Отчёт 2025.bak", "会议记录.log", "readme.txt"] {
            let ext = rules::ext(name);
            let p = format!(r"C:\Docs\{name}");
            ids.push(
                d.insert(&db::NewFile {
                    path: &p,
                    folder: r"C:\Docs",
                    name,
                    ext: &ext,
                    kind: "document",
                    size: 10,
                    mtime: 7,
                    state: 0,
                    cloud: false,
                    words: (&rank::fts_text(name), "docs"),
                })
                .unwrap(),
            );
        }
        drop(d);
        let c = db::reader(&path).unwrap();
        let first = |query: &str, order: &[usize]| {
            let ranked = order.iter().enumerate().map(|(k, &i)| (ids[i], 1.0 - k as f64 / 10.0)).collect();
            hits(&c, ranked, &[], &[], Some(&rank::name_query(query)), 0, &[]).unwrap()[0].name.clone()
        };
        assert_eq!(first("acme-big", &[0, 1]), "acme-big.log");
        assert_eq!(first("Acme Big", &[0, 1]), "acme-big.log");
        assert_eq!(first("acme", &[0, 1]), "acme notes.docx", "only matched: last");
        assert_eq!(first("acme log", &[0, 1]), "acme-big.log", "asked for");
        assert_eq!(first("отчёт 2025", &[2, 1]), "Отчёт 2025.bak");
        assert_eq!(first("会议记录", &[3, 1]), "会议记录.log");
        assert_eq!(first("readme.txt", &[4, 1]), "readme.txt");
        assert_eq!(first("notes", &[4, 1]), "acme notes.docx");
        drop(c);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A new file named the query, found by its words only (not embedded yet), against files meaning found first,
    // one opened four times: use and recency would put that one first; the name the user typed stays first
    #[test]
    fn a_file_named_the_query_beats_use_and_recency() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let mut ids = Vec::new();
        for (name, mtime) in [("meeting-notes.txt", 1000), ("ZQXST005J.txt", 2000), ("rename-me-ZQXFF0018.txt", 3000)] {
            let p = format!(r"C:\Seed\{name}");
            ids.push(
                d.insert(&db::NewFile {
                    path: &p,
                    folder: r"C:\Seed",
                    name,
                    ext: "txt",
                    kind: "text",
                    size: 10,
                    mtime,
                    state: 0,
                    cloud: false,
                    words: (&rank::fts_text(name), "seed"),
                })
                .unwrap(),
            );
        }
        drop(d);
        for t in 1..=4 {
            db::count_open(&db::opened_file(&path), r"c:\seed\meeting-notes.txt", t).unwrap();
        }
        let c = db::reader(&path).unwrap();
        // Meaning's first two, then the keyword list's only file (fuse: 1 / 61 each, ties by id)
        let ranked = rank::fuse(&[&[ids[2]], &[ids[0], ids[1]]], 60.0);
        let found = hits(&c, ranked, &[ids[2]], &[], Some(&rank::name_query("rename-me-ZQXFF0018")), usize::MAX, &[]).unwrap();
        let first = |mut h: Vec<Hit>| {
            by_use(&path, &mut h);
            h[0].name.clone()
        };
        assert_eq!(first(found.clone()), "rename-me-ZQXFF0018.txt");
        assert_eq!(first(found.into_iter().map(|h| Hit { named: 2, ..h }).collect()), "meeting-notes.txt", "without the name's rank: the bug");
        drop(c);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // "contract": two names have the word as a prefix; the file meaning put first stays first, and a file found by
    // meaning alone, opened four times (use alone would put it first), stays under the names the match had above it
    #[test]
    fn a_name_with_the_words_keeps_the_matchs_order() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-contract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let mut ids = Vec::new();
        for (name, ext, mtime) in
            [("Arbeitsvertrag.pdf", "pdf", 4000), ("Contractions.mp3", "mp3", 1000), ("contractor list.xlsx", "xlsx", 2000), ("notes.txt", "txt", 3000)]
        {
            let p = format!(r"C:\Seed\{name}");
            ids.push(
                d.insert(&db::NewFile {
                    path: &p,
                    folder: r"C:\Seed",
                    name,
                    ext,
                    kind: "document",
                    size: 10,
                    mtime,
                    state: 0,
                    cloud: false,
                    words: (&rank::fts_text(name), "seed"),
                })
                .unwrap(),
            );
        }
        drop(d);
        for t in 1..=4 {
            db::count_open(&db::opened_file(&path), r"c:\seed\notes.txt", t).unwrap();
        }
        let c = db::reader(&path).unwrap();
        // Meaning: the contract, then the notes; words: the two names (fuse: 1 / 61, 1 / 61, 1 / 62, 1 / 62)
        let ranked = rank::fuse(&[&[ids[0], ids[3]], &[ids[1], ids[2]]], 60.0);
        let mut found = hits(&c, ranked, &[ids[1], ids[2]], &[], Some(&rank::name_query("contract")), usize::MAX, &[]).unwrap();
        assert_eq!(found.iter().map(|h| h.named).collect::<Vec<_>>(), [2, 1, 1, 2]);
        by_use(&path, &mut found);
        let names: Vec<&str> = found.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["Arbeitsvertrag.pdf", "Contractions.mp3", "contractor list.xlsx", "notes.txt"]);
        drop(c);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Nothing typed: the files opened from the bar and the newest modified, by when, support files left out
    #[test]
    fn nothing_typed_lists_recent_files() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let d = db::open(&path).unwrap();
        let add = |folder: &str, name: &str, mtime: i64| {
            let p = format!("{folder}\\{name}");
            d.insert(&db::NewFile {
                path: &p,
                folder,
                name,
                ext: &rules::ext(name),
                kind: "document",
                size: 10,
                mtime,
                state: 0,
                cloud: false,
                words: (&rank::fts_text(name), "docs"),
            })
            .unwrap()
        };
        add(r"C:\Docs", "старый отчёт.pdf", 50);
        add(r"C:\Docs", "budget.xlsx", 300);
        add(r"C:\Docs", "会议.docx", 100);
        add(r"C:\Docs\temp", "scratch.pdf", 900);
        drop(d);
        db::count_open(&db::opened_file(&path), r"c:\docs\старый отчёт.pdf", 1000).unwrap();
        db::count_open(&db::opened_file(&path), r"c:\gone\deleted.pdf", 2000).unwrap();
        let names: Vec<String> = recent_hits(&path).unwrap().into_iter().map(|h| h.name).collect();
        assert_eq!(names, ["старый отчёт.pdf", "budget.xlsx", "会议.docx"], "opened, then newest; a file gone and a support file left out");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A typed path lists its folder: names starting with what's typed first, folders before files, hidden ones left out;
    // a folder that isn't there lists nothing
    #[test]
    fn typed_path_lists_its_folder() {
        use windows::{
            core::HSTRING,
            Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN},
        };
        let tmp = std::env::temp_dir().join(format!("rondell-files-browse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("Проекты")).unwrap();
        std::fs::create_dir_all(tmp.join("会议")).unwrap();
        for (name, text) in [("photo.JPG", "x"), ("про запас.txt", "abc"), ("secret.txt", ""), ("Reports.pdf", "")] {
            std::fs::write(tmp.join(name), text).unwrap();
        }
        unsafe { SetFileAttributesW(&HSTRING::from(tmp.join("secret.txt").as_os_str()), FILE_ATTRIBUTE_HIDDEN) }.unwrap();
        let list = |start: &str| browse(&tmp, start).unwrap().into_iter().map(|h| (h.name, h.kind, h.size)).collect::<Vec<_>>();
        let all: Vec<String> = list("").into_iter().map(|x| x.0).collect();
        assert_eq!(all, ["Проекты", "会议", "photo.JPG", "Reports.pdf", "про запас.txt"]);
        assert_eq!(list("про"), [("Проекты".to_string(), "folder".to_string(), 0), ("про запас.txt".to_string(), "text".to_string(), 3)]);
        assert_eq!(list("port").into_iter().map(|x| x.0).collect::<Vec<_>>(), ["Reports.pdf"], "then names that have it");
        assert_eq!((list("PHO")[0].1.as_str(), list("会").len()), ("image", 1));
        assert!(browse(&tmp.join("nope"), "").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // browse as it was before its listing was kept: read, filtered and pruned to the best as it goes
    fn browse_reference(dir: &Path, start: &str) -> Result<Vec<Hit>, String> {
        use std::os::windows::fs::MetadataExt;
        let start = start.to_lowercase();
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        let until = Instant::now() + BROWSE_TIME;
        let mut found: Vec<(bool, bool, String, Hit)> = Vec::new();
        let best = |found: &mut Vec<(bool, bool, String, Hit)>| {
            found.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
            found.truncate(SHOWN);
        };
        for (i, e) in entries.flatten().enumerate() {
            if i >= BROWSE_MAX || Instant::now() >= until {
                break;
            }
            if found.len() >= SHOWN * 8 {
                best(&mut found);
            }
            let Ok(m) = e.metadata() else { continue };
            let attrs = m.file_attributes();
            let name = e.file_name().to_string_lossy().into_owned();
            let low = name.to_lowercase();
            if attrs & (rules::HIDDEN | rules::SYSTEM) != 0 || !low.contains(&start) {
                continue;
            }
            let dir = attrs & rules::DIRECTORY != 0;
            let kind = if dir { "folder".to_string() } else { rules::kind(&rules::ext(&name)).to_string() };
            let mtime = m.modified().map_or(0, ms_of);
            let size = if dir { 0 } else { m.len() as i64 };
            let path = e.path().to_string_lossy().into_owned();
            let hit =
                Hit { path, name, kind, size, mtime, snippet: String::new(), score: 0.0, keyword: None, chunk: None, support: false, used: None, named: 2 };
            found.push((!low.starts_with(&start), !dir, low, hit));
        }
        best(&mut found);
        Ok(found.into_iter().map(|x| x.3).collect())
    }

    // The kept listing filtered in memory gives what reading the folder for each start gave, also past the SHOWN * 8 prune
    #[test]
    fn kept_listing_picks_as_a_read_did() {
        use windows::{
            core::HSTRING,
            Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN},
        };
        let tmp = std::env::temp_dir().join(format!("rondell-files-pick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("Reports")).unwrap();
        std::fs::create_dir_all(tmp.join("old reports")).unwrap();
        for (name, text) in [("Report.txt", "abc"), ("report-2.md", "x"), ("a report", ""), ("hidden report.txt", "")] {
            std::fs::write(tmp.join(name), text).unwrap();
        }
        for i in 0..300 {
            std::fs::write(tmp.join(format!("rep {i}.txt")), "x".repeat(i % 7)).unwrap();
        }
        unsafe { SetFileAttributesW(&HSTRING::from(tmp.join("hidden report.txt").as_os_str()), FILE_ATTRIBUTE_HIDDEN) }.unwrap();
        let rows = |hits: Vec<Hit>| hits.into_iter().map(|h| (h.name, h.path, h.kind, h.size, h.mtime)).collect::<Vec<_>>();
        let entries = list_dir(&tmp).unwrap().unwrap();
        for start in ["", "rep", "REP", "port", "1", "zzz"] {
            let want = rows(browse_reference(&tmp, start).unwrap());
            assert_eq!(rows(pick(&entries, start)), want, "{start:?}");
            assert_eq!(rows(browse_in(&Mutex::new(None), &tmp, start, Instant::now()).unwrap()), want, "{start:?}");
        }
        assert_eq!(rows(pick(&entries, "rep")).len(), SHOWN);
        assert!(pick(&entries, "zzz").is_empty() && !pick(&entries, "").iter().any(|h| h.name.starts_with("hidden")));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A folder's modified time set an hour back, so the next change in it moves it whatever the clock's tick (~15 ms)
    fn aged(dir: &Path) {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
        let f = std::fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES.0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(dir).unwrap();
        f.set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
    }

    // The last folder's listing is kept BROWSE_KEEP from its read while the folder's modified time is the same: an entry
    // made or deleted shows at once, an entry changed in place after that; another folder replaces it; a folder that
    // isn't there isn't kept (it shows as soon as it's made)
    #[test]
    fn browse_keeps_the_last_listing() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("rondell-files-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (a, b, c) = (tmp.join("a"), tmp.join("b"), tmp.join("c"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("one.txt"), "").unwrap();
        aged(&a);
        let names = |hits: Vec<Hit>| hits.into_iter().map(|h| h.name).collect::<Vec<_>>();
        let sizes = |hits: Vec<Hit>| hits.into_iter().map(|h| h.size).collect::<Vec<_>>();
        let (cache, now) = (Mutex::new(None), Instant::now());
        assert_eq!(names(browse_in(&cache, &a, "", now).unwrap()), ["one.txt"]);
        std::fs::OpenOptions::new().write(true).open(a.join("one.txt")).unwrap().write_all(b"abc").unwrap();
        assert_eq!(sizes(browse_in(&cache, &a, "", now + Duration::from_secs(1)).unwrap()), [0], "not read again");
        let later = now + BROWSE_KEEP + Duration::from_millis(1);
        assert_eq!(sizes(browse_in(&cache, &a, "", later).unwrap()), [3], "read again");
        std::fs::write(a.join("two.txt"), "").unwrap();
        assert_eq!(names(browse_in(&cache, &a, "t", later).unwrap()), ["two.txt", "one.txt"], "a new one shows at once");
        aged(&a);
        assert_eq!(names(browse_in(&cache, &a, "t", later).unwrap()), ["two.txt", "one.txt"]);
        std::fs::remove_file(a.join("two.txt")).unwrap();
        assert_eq!(names(browse_in(&cache, &a, "t", later).unwrap()), ["one.txt"], "a deleted one leaves at once");
        assert!(browse_in(&cache, &b, "", later).unwrap().is_empty());
        assert_eq!(cache.lock().unwrap().as_ref().map(|l| l.dir.clone()), Some(b.clone().into_os_string()), "another folder replaces it");
        std::fs::write(a.join("three.txt"), "").unwrap();
        assert_eq!(names(browse_in(&cache, &a, "th", later).unwrap()), ["three.txt"]);
        assert!(browse_in(&cache, &c, "", later).unwrap().is_empty());
        assert!(cache.lock().unwrap().is_none(), "a folder that isn't there isn't kept");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("new.txt"), "").unwrap();
        assert_eq!(names(browse_in(&cache, &c, "", later).unwrap()), ["new.txt"]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // forget_listing drops the kept listing (another test's browse may keep its own folder meanwhile)
    #[test]
    fn forget_drops_the_listing() {
        let dir = std::ffi::OsString::from(r"C:\rondell-forget-test");
        let listing = Listing { dir: dir.clone(), read: Instant::now(), modified: std::time::SystemTime::now(), entries: Vec::new() };
        *LISTING.lock().unwrap_or_else(|e| e.into_inner()) = Some(listing);
        forget_listing();
        assert!(LISTING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|l| l.dir != dir));
    }

    // A test's indexer, cancelled and waited for when the test ends, also when an assert fails first: a leaked one keeps
    // RUNNING from the next test
    struct Running(CancelToken, Option<std::thread::JoinHandle<()>>, #[allow(dead_code)] MutexGuard<'static, ()>);

    impl Running {
        fn start(cfg: Config) -> Running {
            let turn = indexer::test_turn();
            let cancel = CancelToken::new();
            let token = cancel.clone();
            Running(cancel, Some(std::thread::spawn(move || indexer::run(cfg, token))), turn)
        }

        fn finished(&self) -> bool {
            self.1.as_ref().is_none_or(|t| t.is_finished())
        }

        // Cancels it (its watchers stop too) and returns how its thread ended
        fn stop(&mut self) -> std::thread::Result<()> {
            self.0.cancel();
            self.1.take().map_or(Ok(()), |t| t.join())
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.stop();
        }
    }

    // A small tree indexed by the real indexer (names and snippets; no embedding model asked for: the catalog's isn't
    // here in a test), then found by keyword, with filters, support files last; a change on disk is picked up
    #[test]
    fn indexes_and_finds_a_tree() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let w = |rel: &str, body: &str| {
            let p = tmp.join("root").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        w("Taxes\\tax_return-2023.txt", "Income tax return for 2023");
        w("Taxes\\notes.md", "Call the electrician about the invoice");
        w("Code\\MyReportBuilder.rs", "fn build() {}");
        w("Code\\README.md", "Report builder: how to build the report");
        w("Code\\node_modules\\x\\report.js", "never indexed");
        w("Work\\meeting notes.txt", "Agenda");
        w("Media\\standup notes.mp4", "");
        let root = tmp.join("root").to_string_lossy().to_string();
        let db = tmp.join("index").join("files.db");
        // The high pace: a full-screen window or Battery Saver here would pause it
        let cfg = Config { roots: vec![root.clone()], excludes: vec![], db: db.clone(), idle_after: Some(Duration::ZERO), pace: Some(HIGH), report: |_| {} };
        let mut ix = Running::start(cfg);
        let settings = json!({"builtin": {"modelsDir": tmp.join("no-models").to_string_lossy()}});
        let find = |q: &str, f: &Filters| search_in(&db, &settings, q, f).unwrap().into_iter().map(|h| h.name).collect::<Vec<_>>();
        // Up to 30 s: with the whole suite and a release build sharing the CPU, 10 s sometimes ran out
        let wait = |q: &str, want: &str| {
            (0..300).any(|_| {
                find(q, &Filters::default()).contains(&want.to_string()) || {
                    std::thread::sleep(Duration::from_millis(100));
                    false
                }
            })
        };
        assert!(wait("invoice", "notes.md"), "a snippet's words are found once it's read");
        assert_eq!(find("tax return", &Filters::default())[0], "tax_return-2023.txt");
        assert_eq!(find("report", &Filters::default()), ["MyReportBuilder.rs", "README.md"], "camelCase splits; a readme comes after");
        assert_eq!(find("report readme", &Filters::default())[0], "README.md", "unless it's asked for");
        assert_eq!(find("report", &Filters { kinds: vec!["text".into()], ..Default::default() }), ["README.md"]);
        assert_eq!(find("report", &Filters { folder: Some(format!("{root}\\Taxes")), ..Default::default() }), Vec::<String>::new());
        // The pill's search: kind words filter, no words left lists the newest of that kind, filters that leave nothing
        // are dropped; what they keep comes first, then what the query as typed finds
        let clock = query::Clock { now: 1_791_972_000_000, offset: 0, offset_at: |_| 0 };
        let pill = |q: &str| {
            let f = find_as(&db, &settings, q, clock, place_dir, None, true).unwrap();
            (f.hits.into_iter().map(|h| h.name).collect::<Vec<_>>(), f.dropped)
        };
        assert_eq!(pill("report source code"), (vec!["MyReportBuilder.rs".to_string(), "README.md".to_string()], false));
        // "video" makes it a Video search, but the file meant is the meeting's notes: it isn't dropped
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let (names, dropped) = pill("meeting notes video");
        assert_eq!((&names[..2], dropped), (&s(&["standup notes.mp4", "meeting notes.txt"])[..], false));
        assert_eq!(find_as(&db, &settings, "meeting notes video", clock, place_dir, None, true).unwrap().matched, 1);
        assert_eq!(pill("find my scripts"), (vec!["MyReportBuilder.rs".to_string()], false), "no words left: the newest code files");
        // A listing by date isn't reranked; a search with words, or a listing whose filters were dropped, is
        let listing = |q: &str| find_as(&db, &settings, q, clock, place_dir, None, true).unwrap().listing();
        assert_eq!([listing("find my scripts"), listing("report source code"), listing("report pdf")], [true, false, false]);
        assert_eq!(pill("report pdf"), (vec!["MyReportBuilder.rs".to_string(), "README.md".to_string()], true), "no PDF: the words alone");
        assert_eq!(pill("report last year"), (vec!["MyReportBuilder.rs".to_string(), "README.md".to_string()], true), "nothing from then");
        assert_eq!(pill("tax return spreadsheet").0[0], "tax_return-2023.txt", "a filter wrong for the file: the file still first");
        // The search syntax: exact, never dropped
        assert_eq!(pill("ext:md report"), (s(&["README.md"]), false));
        assert_eq!(pill("report -readme").0, ["MyReportBuilder.rs"]);
        assert_eq!(pill("\"income tax\"").0, ["tax_return-2023.txt"], "a phrase in the text");
        assert!(pill("\"tax income\"").0.is_empty(), "in that order only");
        assert_eq!(pill("*builder*").0, ["MyReportBuilder.rs"], "a name's wildcards alone list the newest it fits");
        assert_eq!((pill("<1kb report").0.len(), pill(">1mb report").0.len()), (2, 0));
        // A year: a date when no name found has it, else a word
        let said = |q: &str| find_as(&db, &settings, q, clock, place_dir, None, true).unwrap().understood.said;
        assert!(said("tax return 2023").is_empty(), "the name has it");
        assert_eq!((said("meeting notes 2026"), pill("meeting notes 2026").0[0].as_str()), (s(&["2026"]), "meeting notes.txt"));
        assert_eq!(pill("find the file"), (vec![], false), "nothing to look for");
        assert!(find_as(&db, &settings, "invoice", clock, place_dir, None, true).unwrap().hits[0].snippet.contains("electrician"), "a hit has its snippet");
        // A typo in a name's word finds it once the index's words are listed (on a worker); words it has change nothing
        assert!(wait("biulder", "MyReportBuilder.rs"), "a swap");
        assert_eq!(find("reprot biulder", &Filters::default())[0], "MyReportBuilder.rs");
        assert_eq!(find("report", &Filters::default()), ["MyReportBuilder.rs", "README.md"]);
        assert!(find("invioce", &Filters::default()).is_empty(), "only names' and folders' words are corrections");
        // A new file is seen by the watcher and indexed
        w("Taxes\\reçu café.txt", "Reçu");
        assert!(wait("cafe", "reçu café.txt"), "a new file is found (and café by cafe)");
        std::fs::remove_file(tmp.join("root").join("Taxes").join("notes.md")).unwrap();
        assert!(
            (0..100).any(|_| !find("invoice", &Filters::default()).contains(&"notes.md".to_string()) || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }),
            "a deleted file goes"
        );
        ix.stop().unwrap();
        // An open is counted in its own file beside the index and read back; Delete index removes both
        let opens = db::opened_file(&db);
        db::count_open(&opens, "c:\\x\\notes.md", 10).unwrap();
        assert_eq!(db::opened(&opens).get("c:\\x\\notes.md"), Some(&(1, 10)));
        assert!(remove_index(&db).is_ok() && !db.exists() && !opens.exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An idle indexer waits for work, not on a timer: the watcher's mark wakes it, and the new file is read once its
    // folder is quiet (QUIET, 3 s), long before the idle wait's 30 s
    #[test]
    fn an_idle_index_takes_in_a_new_file_once_its_folder_is_quiet() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-idle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let docs = tmp.join("root").join("Docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("notes.txt"), "Call the electrician").unwrap();
        let db = tmp.join("index").join("files.db");
        let cfg = Config {
            roots: vec![tmp.join("root").to_string_lossy().to_string()],
            excludes: vec![],
            db: db.clone(),
            idle_after: Some(Duration::ZERO),
            pace: Some(HIGH),
            report: |_| {},
        };
        let mut ix = Running::start(cfg);
        let settings = json!({"builtin": {"modelsDir": tmp.join("no-models").to_string_lossy()}});
        let found = |q: &str, want: &str| search_in(&db, &settings, q, &Filters::default()).is_ok_and(|h| h.iter().any(|h| h.name == want));
        assert!(
            (0..300).any(|_| found("electrician", "notes.txt") || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }),
            "the first file is read"
        );
        // Idle by now (reading a file can mark its folder: that rescan comes QUIET later)
        std::thread::sleep(Duration::from_millis(4500));
        let t = Instant::now();
        std::fs::write(docs.join("receipt.txt"), "Receipt from the plumber").unwrap();
        assert!(
            (0..400).any(|_| found("plumber", "receipt.txt") || {
                std::thread::sleep(Duration::from_millis(50));
                false
            }),
            "the new file is read"
        );
        // Woken by its watcher: QUIET and a moment, well before the idle wait's fallback (IDLE_WAIT); slack for a busy PC
        assert!(t.elapsed() < Duration::from_secs(15), "read {:?} after it was written", t.elapsed());
        ix.stop().unwrap();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A reader that panics (a file that trips it) ends the indexer with the panic, as the indexer's own thread did, and
    // the index is let go (Delete index, the next indexer); the pipeline never waits for it
    #[test]
    fn a_readers_panic_ends_the_indexer() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-panic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("root")).unwrap();
        std::fs::write(tmp.join("root").join("notes.txt"), "Call the electrician").unwrap();
        std::fs::write(tmp.join("root").join("rondell-test-panic.txt"), "boom").unwrap();
        let db = tmp.join("index").join("files.db");
        let cfg = Config {
            roots: vec![tmp.join("root").to_string_lossy().to_string()],
            excludes: vec![],
            db,
            idle_after: Some(Duration::ZERO),
            pace: Some(HIGH),
            report: |_| {},
        };
        let mut ix = Running::start(cfg);
        let until = Instant::now() + Duration::from_secs(60);
        while !ix.finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(ix.finished(), "the indexer ended");
        // As spawn_job's Ended does: the watchers stop
        assert!(ix.stop().is_err(), "with the reader's panic");
        // Free (or poisoned, which Delete index takes as free); no other test's indexer can have it during this one's turn
        let free = (0..300).any(|_| {
            !matches!(indexer::RUNNING.try_lock(), Err(TryLockError::WouldBlock)) || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }
        });
        assert!(free, "the index is let go");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
