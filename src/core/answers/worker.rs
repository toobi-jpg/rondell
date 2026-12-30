// A turn on its worker: the pending page, the request with its retries and pause_turn continuations, pushes to the page at most every 40 ms, then the final page, the conversation
// and the history. Stop cancels the turn's token, which closes the request at once; the deadline does the same.
use std::{
    collections::HashMap,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{
    db, disk, history, made, title,
    turn::{self, Turn, STOPPED},
    Claim,
};
use crate::{
    core::{
        antigravity::{self, Fail},
        builtin,
        engine::{
            generate::{self, Makes},
            model::Output,
        },
        provider, send, spawn_job, CancelToken, CoreMsg,
    },
    http, paths, pure, store,
};

// A turn ends by then, answer or not; the page gives up a minute later
pub const DEADLINE_MS: u64 = 600_000;
const PUSH_EVERY: Duration = Duration::from_millis(40);
const MAX_RETRIES: u32 = 2;
const MAX_CONTINUATIONS: u32 = 3;
// The characters of a provider's error worker.log keeps
const LOGGED_ERROR: usize = 160;

pub fn push(op: Value) {
    #[cfg(test)]
    if super::tests::pushed(&op) {
        return;
    }
    send(CoreMsg::Stream(op));
}

fn push_all(ops: Vec<Value>) {
    ops.into_iter().for_each(push);
}

// A request's ops not pushed yet. The reads push them at most every PUSH_EVERY; a timer (`trail`) pushes what waits
// once PUSH_EVERY has passed with no more bytes, so text before a pause (thinking, a server tool, a stall) isn't held
// until the next read. Pushes happen under the lock, so they stay in order.
#[derive(Default)]
struct Held {
    ops: Vec<Value>,
    last: Option<Instant>,
    done: bool,
}

type Shared = std::sync::Arc<(std::sync::Mutex<Held>, std::sync::Condvar)>;

impl Held {
    // Consecutive text deltas go out as one, as Turn::op joins them
    fn hold(&mut self, ops: Vec<Value>) {
        for op in ops {
            let text = |o: &Value| o["op"] == "delta" && o.get("t").is_some() && o.get("c").is_none();
            match self.ops.last_mut() {
                Some(last) if text(last) && text(&op) => {
                    let t = last["t"].as_str().unwrap_or("").to_string() + op["t"].as_str().unwrap_or("");
                    last["t"] = t.into();
                }
                _ => self.ops.push(op),
            }
        }
    }

    fn due(&self) -> bool {
        !self.ops.is_empty() && self.last.is_none_or(|t| t.elapsed() >= PUSH_EVERY)
    }

    fn flush(&mut self) {
        push_all(std::mem::take(&mut self.ops));
        self.last = Some(Instant::now());
    }
}

fn lock(s: &Shared) -> std::sync::MutexGuard<'_, Held> {
    s.0.lock().unwrap_or_else(|e| e.into_inner())
}

// One request's pushes with their timer; the second ends them
fn holding() -> (Shared, Ending) {
    let held: Shared = Default::default();
    lock(&held).last = Some(Instant::now());
    let ending = Ending(held.clone());
    // Tests read pushes on this thread only: there the reads and the end push everything
    #[cfg(not(test))]
    {
        let s = held.clone();
        spawn_job("answer trail", move || trail(s));
    }
    (held, ending)
}

// What the turn has for the page, after a read
fn show(t: &mut Turn, held: &Shared) {
    let mut h = lock(held);
    h.hold(t.take());
    if h.due() {
        h.flush();
    } else if !h.ops.is_empty() {
        held.1.notify_one(); // the timer waits for these
    }
}

// The rest of it, after the last read
fn show_rest(t: &mut Turn, held: &Shared) {
    let mut h = lock(held);
    h.done = true;
    h.hold(t.take());
    h.flush();
    drop(h);
    held.1.notify_one();
}

// The request is over, also by a panic in a read: the timer stops, and pushes nothing after the turn's error
struct Ending(Shared);

impl Drop for Ending {
    fn drop(&mut self) {
        let mut h = lock(&self.0);
        if !h.done {
            h.done = true;
            h.ops.clear();
        }
        drop(h);
        self.0 .1.notify_one();
    }
}

#[cfg_attr(test, allow(dead_code))]
fn trail(s: Shared) {
    let mut h = lock(&s);
    while !h.done {
        let wait = match h.last {
            Some(t) if !h.ops.is_empty() => PUSH_EVERY.saturating_sub(t.elapsed()),
            _ => ALIVE_EVERY,
        };
        h = s.1.wait_timeout(h, wait).map(|(g, _)| g).unwrap_or_else(|e| e.into_inner().0);
        if h.due() {
            h.flush();
        }
    }
}

// The turn starts: its pending page (the panel shows it at once), then "waiting" with the deadline
pub fn begin(t: &mut Turn, page: &Path, template: &str, makes: &Makes) -> Result<(), String> {
    t.set_deadline((makes.route.deadline().as_millis() as u64).max(DEADLINE_MS));
    disk::write_page(page, template, &t.pending())?;
    push(t.status_op("waiting", ""));
    Ok(())
}

// What a panel ai's pill gets of its turn: its text and what it made, both empty when there's no answer
#[derive(Debug, Default, PartialEq)]
pub struct Answered {
    pub text: String,
    pub made: Vec<Output>,
}

pub struct Job {
    pub turn: Turn,
    pub page: PathBuf,
    pub template: String,
    pub cancel: CancelToken,
    pub claim: Claim,                         // the page stays the turn's until it's done
    pub done: Option<mpsc::Sender<Answered>>, // a panel ai's pill waits for the answer
    pub shots: Vec<Vec<u8>>,                  // a generating model's Screenshots: memory only, never in the turn or its files (N42)
    pub makes: Makes,                         // its route, decided once by who built the turn, whose words went by it
}

pub fn run(job: Job) {
    let Job { mut turn, page, template, cancel, claim, done, shots, makes } = job;
    let t0 = Instant::now();
    let what = format!("{}{}", disk::log_id(&turn.meta.file), if turn.is_follow() { " follow-up" } else { "" });
    let beat = alive(turn.alive_op());
    // A failure anywhere in the request still ends the turn in its page; a panic's text never goes to the log or the
    // page (N3), rondell.log has where it happened
    let (error, retry) = catch_unwind(AssertUnwindSafe(|| {
        let r = if makes.route.generates() { make_turn(&mut turn, &cancel, &what, &makes, &shots, &page, t0) } else { requests(&mut turn, &cancel, &what, t0) };
        made::fetch(&mut turn, &cancel, &what);
        r
    }))
    .unwrap_or_else(|_| {
        disk::log(&format!("{what}: {PANICKED}"));
        (PANICKED.into(), false)
    });
    drop(beat);
    turn.forget_key();
    let written = catch_unwind(AssertUnwindSafe(|| finish(&mut turn, &page, &template, t0, &error, retry, claim))).unwrap_or_else(|_| {
        disk::log(&format!("failed: {PANICKED}"));
        push(turn::error_op(&turn.meta.file, &turn.nonce, PANICKED, false));
        false
    });
    if let Some(done) = done {
        let _ = done.send(if written { Answered { text: turn.answer(), made: turn.take_outputs() } } else { Answered::default() });
    }
}

const PANICKED: &str = "Quick Search stopped unexpectedly.";

// While the turn runs, the page hears from it at least this often: a long think or a model loading streams nothing it
// shows, and the page gives up after 4 minutes without a push
const ALIVE_EVERY: Duration = Duration::from_secs(60);

// Pushes `op` every ALIVE_EVERY until the returned sender is dropped
fn alive(op: Value) -> mpsc::Sender<()> {
    let (tx, rx) = mpsc::channel::<()>();
    spawn_job("answer alive", move || {
        while let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(ALIVE_EVERY) {
            push(op.clone());
        }
    });
    tx
}

fn making_note(what: &str, secs: u64) -> String {
    format!("Making {what}… {}:{:02}", secs / 60, secs % 60)
}

// A turn on a model that makes something: its one call (generate.rs), which says nothing until it's done, so the status
// repeats with its time every TICK. A turn that sent Screenshots has no Retry: it couldn't resend them, and would quietly
// make something else. Returns as requests does.
fn make_turn(t: &mut Turn, cancel: &CancelToken, what: &str, makes: &Makes, shots: &[Vec<u8>], page: &Path, t0: Instant) -> (String, bool) {
    if let Some(problem) = t.precheck() {
        disk::log(&format!("{what}: {problem}"));
        return (problem, false);
    }
    let inputs = match t.make_inputs(makes.takes_images, shots, page) {
        Ok(i) => i,
        // It can name a file: not for the log
        Err(e) => {
            disk::log(&format!("{what}: an attachment couldn't be read"));
            return (e, false);
        }
    };
    let making = makes.route.what();
    push(t.status_op("waiting", &format!("Making {making}…")));
    let (tick, ticks) = mpsc::channel::<()>();
    let waiting = t.status_op("waiting", "");
    spawn_job("answer ticker", move || {
        let from = Instant::now();
        while let Err(mpsc::RecvTimeoutError::Timeout) = ticks.recv_timeout(generate::TICK) {
            let mut op = waiting.clone();
            op["note"] = making_note(making, from.elapsed().as_secs()).into();
            push(op);
        }
    });
    let reply = generate::run(makes, &t.endpoint(), &t.cfg.model, &t.make_prompt(), &inputs, Instant::now() + makes.route.deadline(), Some(cancel));
    drop(tick);
    let again = shots.is_empty();
    if cancel.is_cancelled() {
        disk::log(&format!("{what}: stopped"));
        return (STOPPED.into(), again);
    }
    if !reply.error.is_empty() {
        let failure = if reply.detail.is_empty() { reply.error } else { reply.detail };
        disk::log(&format!("{what}: {}", logged(t, &failure)));
        return (failure, again && (reply.status == 0 || pure::retryable_status(reply.status)));
    }
    disk::log(&format!("{what}: made {} after {:.1} s, {} sent", reply.outputs.len(), t0.elapsed().as_secs_f64(), inputs.len()));
    t.set_generated(reply, page);
    push_all(t.take());
    (String::new(), false)
}

// The first request, retries before anything showed, and up to 3 pause_turn continuations (Claude). Returns the
// turn's error ("" = none) and whether it's worth a Retry.
pub(super) fn requests(t: &mut Turn, cancel: &CancelToken, what: &str, t0: Instant) -> (String, bool) {
    t.fill_retry();
    if let Some(problem) = t.precheck() {
        disk::log(&format!("{what}: {problem}"));
        return (problem, false);
    }
    let deadline = Instant::now() + Duration::from_millis(t.deadline.saturating_sub(disk::epoch_ms()));
    let files = t.cfg.files.clone();
    if t.cfg.antigravity() {
        return ask_antigravity(t, cancel, what, &files, deadline, t0);
    }
    // A built-in model: its server, started (and loaded, which the page says) for this turn if need be, and kept until
    // the turn is done
    let _lease = if t.cfg.provider == "builtin" {
        let vision = files.iter().any(|f| provider::file_type(Path::new(f)).0 == "image");
        let loading = t.status_op("waiting", "Loading model…");
        match builtin::ready(&store::snapshot(), &t.cfg.model, vision, Some(cancel), deadline, &mut || push(loading.clone())) {
            Ok(lease) => {
                t.set_server(&lease.base, &lease.key);
                Some(lease)
            }
            Err(_) if cancel.is_cancelled() => {
                disk::log(&format!("{what}: stopped"));
                return (STOPPED.into(), true);
            }
            Err(e) => {
                disk::log(&format!("{what}: {e}"));
                return (format!("{e}."), true);
            }
        }
    } else {
        None
    };
    let mut data = HashMap::new(); // the files' base64, read once
    let (mut attempt, mut continuation) = (0, 0);
    loop {
        t.stream_begin(attempt > 0 && continuation == 0);
        let body = match fill_files(t.body().to_string(), &files, &mut data) {
            Ok(b) => b,
            Err((i, e)) => return unread(what, &files, i, e),
        };
        #[cfg(test)]
        let url = super::tests::url().unwrap_or_else(|| t.url());
        #[cfg(not(test))]
        let url = t.url();
        let headers = t.headers();
        let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
        // A local server may load the model before its first byte: it gets until the deadline, not the cloud's 3 minutes
        let timeouts = if t.cfg.local() { http::Timeouts { receive: DEADLINE_MS as u32, ..Default::default() } } else { http::Timeouts::default() };
        let req = http::Request {
            method: "POST",
            url: &url,
            headers: &headers,
            body: body.as_bytes(),
            timeouts,
            deadline: Some(deadline),
            cancel: Some(cancel),
            max_body: http::MAX_BODY,
        };
        let (held, _ending) = holding();
        let res = {
            let mut sink = |bytes: &[u8]| {
                t.feed(bytes);
                show(t, &held);
            };
            http::send(&req, Some(&mut sink))
        };
        show_rest(t, &held);

        let (failure, again, status, after) = match &res {
            Err(http::Error::Cancelled) => {
                // Stopped: the turn keeps what arrived (it can be followed up, or asked again)
                t.stream_end();
                disk::log(&format!("{what}: stopped"));
                return (STOPPED.into(), true);
            }
            Err(http::Error::Deadline) => (format!("No answer after {} minutes.", DEADLINE_MS / 60_000), true, 0, None),
            // Nothing listens there: said at once (no tries in between), with Retry for once it runs
            Err(e) if t.cfg.local() && e.cannot_connect() => {
                let down = format!("{}.", provider::not_running(&url));
                disk::log(&format!("{what}: {down}"));
                return (down, true);
            }
            Err(e) => (e.to_string(), true, 0, None),
            Ok(r) if r.status != 200 => (super::request::api_error(&t.cfg, &r.text(), r.status), pure::retryable_status(r.status), r.status, r.retry_after()),
            Ok(r) => (t.stream_error().to_string(), t.stream_retryable(), r.status, None),
        };
        if !failure.is_empty() && again && !t.shown() && attempt < MAX_RETRIES {
            let wait = pure::retry_wait(attempt, after);
            if Instant::now() + wait + Duration::from_secs(30) < deadline {
                attempt += 1;
                let http = if status != 0 { format!(" (HTTP {status})") } else { String::new() };
                disk::log(&format!("{what}: {}{http}, retrying in {} s", logged(t, &failure), wait.as_secs()));
                push(t.status_op("retrying", &format!("Busy, trying again in {} s", wait.as_secs())));
                cancel.sleep(wait); // a Stop meanwhile ends the next request at once
                continue;
            }
        }
        if !failure.is_empty() {
            if t.shown() {
                t.stream_end(); // keep what arrived
            }
            disk::log(&format!("{what}: {}", logged(t, &failure)));
            return (failure, again);
        }
        let stop = t.stream_end();
        disk::log(&format!("{what}: HTTP 200 after {:.1} s, {} chars sent", t0.elapsed().as_secs_f64(), body.len()));
        if !t.stream_complete() {
            return ("The connection closed before the answer finished.".into(), true);
        }
        if stop != "pause_turn" || continuation >= MAX_CONTINUATIONS {
            return (String::new(), false);
        }
        continuation += 1;
    }
}

// The page names the file, the log only its number
fn unread(what: &str, files: &[String], i: usize, e: std::io::Error) -> (String, bool) {
    disk::log(&format!("{what}: attachment {}: {e}", i + 1));
    (format!("{}: {e}", super::request::file_name(Path::new(&files[i]))), false)
}

// A turn through the Antigravity CLI (core/antigravity.rs): one session, asked once. Its own error text goes to the page
// only (N131). Returns as requests does.
fn ask_antigravity(t: &mut Turn, cancel: &CancelToken, what: &str, files: &[String], deadline: Instant, t0: Instant) -> (String, bool) {
    t.stream_begin(false);
    let prompt = match fill_files(Value::Array(t.agent_prompt()).to_string(), files, &mut HashMap::new()) {
        Ok(p) => serde_json::from_str(&p).unwrap_or_default(),
        Err((i, e)) => return unread(what, files, i, e),
    };
    let (model, system) = (t.cfg.model.clone(), t.cfg.system.clone());
    let ask = antigravity::Ask { web: t.cfg.web, model: &model, or_default: false, system: &system, prompt };
    let (held, _ending) = holding();
    let end = antigravity::ask(ask, deadline, Some(cancel), &mut |said| {
        t.agent_said(said);
        show(t, &held);
    });
    show_rest(t, &held);
    match end {
        Ok(end) => {
            t.agent_end(&end.stop, &end.usage);
            disk::log(&format!("{what}: Antigravity CLI answered after {:.1} s", t0.elapsed().as_secs_f64()));
            (String::new(), false)
        }
        Err(e) => {
            t.agent_end("", &Value::Null); // keep what arrived
            disk::log(&format!("{what}: {}", e.log()));
            match e {
                Fail::Cancelled => (STOPPED.into(), true),
                Fail::Deadline => (format!("No answer after {} minutes.", DEADLINE_MS / 60_000), true),
                Fail::Model(_) => (e.text(), false),
                e => (e.text(), true),
            }
        }
    }
}

// A provider's error can quote what it was sent: the log keeps its start, without anything of the request
fn logged(t: &Turn, failure: &str) -> String {
    pure::log_safe(failure, &[&t.body().to_string(), &t.cfg.user_msg], LOGGED_ERROR)
}

// The body's __QS_FILE_<n>__ placeholders get the n-th file's base64 (every request re-sends earlier turns' files).
// Err: the file (its index) that couldn't be read.
pub(super) fn fill_files(mut body: String, files: &[String], data: &mut HashMap<usize, String>) -> Result<String, (usize, std::io::Error)> {
    for (i, path) in files.iter().enumerate() {
        let mark = format!("__QS_FILE_{}__", i + 1);
        if !body.contains(&mark) {
            continue;
        }
        if let std::collections::hash_map::Entry::Vacant(e) = data.entry(i) {
            let bytes = std::fs::read(path).map_err(|e| (i, e))?;
            e.insert(disk::base64(&bytes));
        }
        body = body.replace(&mark, &data[&i]);
    }
    Ok(body)
}

// The turn's end: the page, the conversation, the history, then the push with the final data. The conversation
// is written in full first but takes its place only after the page did, so a page that can't be written leaves the
// conversation as it was (page and conversation never disagree about the turn). The page is let go before the push, so
// a follow-up asked the moment the answer shows isn't refused as busy. False: the page couldn't be written.
fn finish(t: &mut Turn, page: &Path, template: &str, t0: Instant, error: &str, retry: bool, claim: Claim) -> bool {
    let data = t.page(t0.elapsed().as_millis() as u64, error, retry);
    let conv_file = disk::sibling(page, ".conv.json");
    let conv_tmp = disk::write_tmp(&conv_file, &t.conv().to_string());
    if let Err(e) = disk::write_page(page, template, &data) {
        if let Ok(tmp) = &conv_tmp {
            let _ = std::fs::remove_file(tmp);
        }
        let msg = format!("Quick Search stopped: {e}");
        disk::log(&format!("{}: {msg}", disk::log_id(&t.meta.file)));
        drop(claim);
        push(turn::error_op(&t.meta.file, &t.nonce, &msg, false));
        return false;
    }
    if let Ok(tmp) = conv_tmp {
        let _ = disk::replace(&tmp, &conv_file);
    }
    let expire = (!t.is_follow()).then_some(t.meta.keep_days);
    match update_history(&t.meta.file, &data, &t.cfg.provider, template, expire) {
        Ok(()) => title::kick(&t.meta.file),
        Err(e) => disk::log(&format!("{}: history not updated: {e}", disk::log_id(&t.meta.file))),
    }
    drop(claim);
    push(t.done_op());
    true
}

// index.html: the history page, written from answers.db (never its vectors)
pub fn write_index(db: &db::Db, template: &str) -> Result<(), String> {
    disk::write_page(&paths::answers_dir().join("index.html"), template, &history::index_data(&db.entries()?))
}

// The page's line in the history; expire (a new search): answers older than keepDays go too (retention)
// provider: the conversation's (routing offers a conversation only to a pill on it); "" keeps the row's
pub fn update_history(file: &str, data: &Value, provider: &str, template: &str, expire: Option<i64>) -> Result<(), String> {
    db::with(|db| {
        let mut line = history::entry(file, data, &disk::now().iso());
        line["provider"] = provider.into();
        db.put(&line, false)?;
        if let Some(keep) = expire {
            retention(db, keep)?;
        }
        write_index(db, template)
    })
}

// Answers whose last activity is older than keepDays, marked as Remove marks its pages (a turn that has one keeps it,
// none can claim one meanwhile), except a page a turn is still writing. A row goes only once its page did: one
// held open stays listed and is tried again by the next search.
fn retention(db: &db::Db, keep: i64) -> Result<(), String> {
    let dir = paths::answers_dir();
    let today = history::day(&disk::now().date()).unwrap_or(0);
    let (_, old) = history::expire(db.entries()?, keep, today, |f| disk::modified_day(&dir.join(f)), |_| false);
    if old.is_empty() {
        return Ok(());
    }
    let _marked = super::Deleting::mark(Some(&old));
    let old: Vec<String> = old.into_iter().filter(|f| !super::is_running(f)).collect();
    let failed = delete_answers(&dir, &old);
    if !failed.is_empty() {
        disk::log(&format!("retention: {} kept for now (open elsewhere)", failed.iter().map(|f| disk::log_id(f)).collect::<Vec<_>>().join(", ")));
    }
    db.delete(&gone(old, &failed))
}

fn gone(names: Vec<String>, failed: &[String]) -> Vec<String> {
    names.into_iter().filter(|n| !failed.contains(n)).collect()
}

// Deletes pages with their conversation and attachments; returns the pages that couldn't be deleted
pub fn delete_answers(dir: &Path, names: &[String]) -> Vec<String> {
    let mut failed = Vec::new();
    let mut n = 0;
    for name in names.iter().filter(|n| history::safe_name(n)) {
        let page = dir.join(name);
        if let Err(e) = std::fs::remove_file(&page) {
            if e.kind() != std::io::ErrorKind::NotFound {
                failed.push(name.clone());
                continue;
            }
        }
        let _ = std::fs::remove_file(disk::sibling(&page, ".conv.json"));
        let _ = std::fs::remove_dir_all(disk::sibling(&page, ".files"));
        n += 1;
    }
    if n > 0 {
        disk::log(&format!("deleted {n} {}", if n == 1 { "answer" } else { "answers" }));
    }
    failed
}

pub struct Removed {
    pub failed: Vec<String>, // still there (a file held open)
    pub running: usize,      // skipped: a turn is writing them
}

// The history page's Remove (names) or Clear all (None), all of it under the history's lock. The pages it may
// delete are marked first: a turn that has one keeps it, and no turn can claim one until they're gone. A row goes only
// once its page did (a page held open stays listed). Clear all also sweeps what the history doesn't list (pages from a
// lost history, leftovers), never what a running turn is writing.
pub fn remove(names: Option<&[String]>, template: &str) -> Result<Removed, String> {
    let dir = paths::answers_dir();
    db::with(|db| {
        let _marked = super::Deleting::mark(names);
        let (_, removed, skipped) = history::remove(db.entries()?, names, super::is_running);
        let failed = delete_answers(&dir, &removed);
        db.delete(&gone(removed, &failed))?;
        write_index(db, template)?;
        let mut running = skipped.len();
        if names.is_none() {
            running = running.max(super::running_names().len());
            sweep(&dir);
        }
        Ok(Removed { failed, running })
    })
}

// Clear all: whatever the history doesn't list goes too (a file held open stays), except a running turn's files, which
// are looked up for each file (a new search may start meanwhile), and the history's own (answers.db and what SQLite
// keeps beside it, an imported history.json)
pub(super) fn sweep(dir: &Path) {
    const KEEP: [&str; 9] =
        ["index.html", "history.json", "history.lock", "worker.log", "worker.log.1", "answers.db", "answers.db-wal", "answers.db-shm", "history.json.migrated"];
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let history_tmp = name.ends_with(".tmp") && (name.starts_with("history.json.") || name.starts_with("index.html."));
        let busy = super::running_names().iter().any(|b| name.starts_with(&format!("{}.", disk::base_name(b).to_lowercase())));
        if KEEP.contains(&name.as_str()) || history_tmp || busy {
            continue;
        }
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if name.ends_with(".files") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        } else if [".html", ".conv.json", ".tmp", ".stop", ".lock", ".bad"].iter().any(|x| name.ends_with(x)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_making_turns_status_counts_its_time() {
        assert_eq!(making_note("a picture", 80), "Making a picture… 1:20");
        assert_eq!(making_note("a video", 605), "Making a video… 10:05");
    }

    #[test]
    fn held_text_deltas_join_and_wait_their_turn() {
        let mut h = Held { last: Some(Instant::now()), ..Default::default() };
        h.hold(vec![json!({"op": "delta", "t": "Hel"}), json!({"op": "delta", "t": "lo"})]);
        h.hold(vec![json!({"op": "delta", "t": " there"}), json!({"op": "delta", "c": [1]}), json!({"op": "delta", "t": "!"})]);
        assert_eq!(h.ops.len(), 3, "a cited part starts anew");
        assert_eq!(h.ops[0]["t"], "Hello there");
        assert!(!h.due(), "pushed less than PUSH_EVERY ago");
        h.last = Some(Instant::now() - PUSH_EVERY);
        assert!(h.due());
        assert!(!Held::default().due(), "nothing to push");
    }
}
