// Each answer's title and summary, for the history list and for telling which conversation a new prompt continues. The
// small built-in model writes them (builtin::small_model: the 2B or, on a weaker PC, the 0.8B), never the answer's own
// model or its system prompt: Settings' panel.titlePrompt (instructions only), then the conversation and a JSON ask,
// with a schema for the reply. Until then, and when the model isn't there, the list shows the question's start
// (pure::short_title). A turn that finished kicks it (a follow-up asks again); answers without one are titled in the
// background while the PC is idle (files' gate), 2 s apart, newest first. The model is used only when it's loaded or
// the chat slot is empty (it's then started as standby, never in another's place), and never on battery; a request for
// another model stops a title (asked again later), and a title that came keeps a standby model from its idle stop.
use std::{
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{db, disk, worker};
use crate::{
    core::{builtin, engine::model, files, provider::Endpoint, spawn_job, CancelToken},
    paths, pure, store,
};

// What's asked for; the schema caps both (llama.cpp turns it into a grammar)
const SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string","maxLength":80},"summary":{"type":"string","maxLength":400}},"required":["title","summary"],"additionalProperties":false}"#;
const TITLE_CHARS: usize = 80;
const SUMMARY_CHARS: usize = 400;
// What of a conversation the model reads (its 8192-token context, and a quick answer on a CPU)
const CONVERSATION_CHARS: usize = 6000;
// A load into the empty chat slot, and one request
const LOAD_WAIT: Duration = Duration::from_secs(90);
const ASK_WAIT: Duration = Duration::from_secs(60);
// The background's pace: between answers, and while the PC is busy or the model's slot is taken
const BETWEEN: Duration = Duration::from_secs(2);
const LATER: Duration = Duration::from_secs(60);

struct Work {
    queue: Vec<String>, // pages a turn just finished, the latest last
    backfill: bool,     // look for answers without a title too
    running: bool,      // the worker runs
    tried: Vec<String>, // failed this session: not asked again until a turn kicks it
}

static WORK: Mutex<Work> = Mutex::new(Work { queue: Vec::new(), backfill: false, running: false, tried: Vec::new() });

fn work() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

// A turn wrote its page and the history: the page gets its title now (the background ones wait)
pub fn kick(file: &str) {
    let mut w = work();
    w.queue.retain(|f| !f.eq_ignore_ascii_case(file));
    w.queue.push(file.to_string());
    w.tried.retain(|f| !f.eq_ignore_ascii_case(file));
    w.backfill = true;
    start(w);
}

// At startup: answers without a title get one in the background
pub fn backfill() {
    let mut w = work();
    w.backfill = true;
    start(w);
}

fn start(mut w: MutexGuard<Work>) {
    if w.running {
        return;
    }
    w.running = true;
    drop(w);
    if !spawn_job("answer titles", run) {
        work().running = false;
    }
}

enum Next {
    Now(String),
    Idle,
    Done,
}

fn run() {
    // A panic ends it too (a normal end says so under the lock, so a kick meanwhile starts another)
    struct Stopped;
    impl Drop for Stopped {
        fn drop(&mut self) {
            if std::thread::panicking() {
                work().running = false;
            }
        }
    }
    let _stopped = Stopped;
    let mut gate = files::Gate::default();
    loop {
        let next = {
            let mut w = work();
            match w.queue.pop() {
                Some(f) => Next::Now(f),
                None if w.backfill => Next::Idle,
                None => {
                    w.running = false;
                    Next::Done
                }
            }
        };
        if matches!(next, Next::Done) {
            return;
        }
        let settings = store::snapshot();
        // On battery, or no model for it on this PC: the question's start stays, until a later turn kicks it again
        let small = if files::on_battery() { None } else { builtin::small_model(&settings) };
        let Some(small) = small else {
            let mut w = work();
            w.queue.clear();
            w.backfill = false;
            w.running = false;
            return;
        };
        let file = match next {
            Next::Done => return,
            Next::Now(f) => f,
            Next::Idle => {
                if gate.check() != files::HIGH {
                    nap(LATER);
                    continue;
                }
                let tried = work().tried.clone();
                match db::with(|db| db.untitled(&tried)) {
                    Ok(Some(f)) => f,
                    _ => {
                        work().backfill = false;
                        continue;
                    }
                }
            }
        };
        match title(&settings, &small, &file) {
            Outcome::Done => nap(BETWEEN),
            Outcome::Failed => work().tried.push(file),
            // The slot runs another model (or it didn't load): later, in the background
            Outcome::NoModel => nap(LATER),
        }
    }
}

// A pause in the background's pace that a kick cuts short
fn nap(d: Duration) {
    let until = Instant::now() + d;
    while Instant::now() < until && work().queue.is_empty() {
        std::thread::sleep(Duration::from_millis(250));
    }
}

enum Outcome {
    Done,
    Failed,
    NoModel,
}

fn title(settings: &Value, small: &builtin::Small, file: &str) -> Outcome {
    let id = disk::log_id(file);
    let Ok(Some((updated, _))) = db::with(|db| db.title_state(file)) else { return Outcome::Done };
    let page = paths::answers_dir().join(file);
    // A kick comes just before its turn lets the page go; a turn still running kicks it again when it's done
    let until = Instant::now() + Duration::from_secs(2);
    while super::is_running(file) {
        if Instant::now() > until {
            return Outcome::Failed;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let Some(d) = disk::read_page_data(&page).filter(|d| d["kind"] == "answer") else {
        // Gone or not an answer: nothing to name, and not asked again
        let _ = db::with(|db| db.set_title(file, updated.as_deref(), "", ""));
        return Outcome::Done;
    };
    // A request for another model cancels it (lease_loaded) rather than wait: the title is asked again later
    let cancel = CancelToken::new();
    let Some(lease) = builtin::lease_loaded(&small.id, &cancel).or_else(|| wait_for(settings, &small.id, &cancel)) else { return Outcome::NoModel };
    let instructions = settings["panel"]["titlePrompt"].as_str().unwrap_or("");
    let ep = Endpoint { base: lease.base.clone(), key: lease.key.clone(), why: String::new() };
    let reply = request(&ep, &small.id, instructions, &d, Some(&cancel), Instant::now() + ASK_WAIT);
    if reply.is_ok() {
        builtin::touch(&lease);
    }
    drop(lease);
    if cancel.is_cancelled() {
        return Outcome::NoModel;
    }
    let (title, summary) = match reply {
        Ok(t) => t,
        Err(e) => {
            disk::log(&format!("{id} title: {e}"));
            return Outcome::Failed;
        }
    };
    let template = disk::template(&disk::Look::from_settings(settings));
    // A follow-up wrote the page meanwhile (set_title is false): its turn asks again
    match db::with(|db| if db.set_title(file, updated.as_deref(), &title, &summary)? { worker::write_index(db, &template).map(|_| true) } else { Ok(false) }) {
        Ok(written) => {
            // The panel's header, if it shows this page
            if written && !title.is_empty() {
                super::send_title(file, &title);
            }
            Outcome::Done
        }
        Err(e) => {
            disk::log(&format!("{id} title: {e}"));
            Outcome::Failed
        }
    }
}

// The small model, loaded now; or, when the chat slot is empty, started as standby and waited for. None: another
// model has the slot (it's never replaced for a title), or it didn't load in time.
fn wait_for(settings: &Value, model: &str, cancel: &CancelToken) -> Option<builtin::Lease> {
    if !builtin::standby_warm(settings, model) {
        return None;
    }
    let until = Instant::now() + LOAD_WAIT;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(250));
        if let Some(lease) = builtin::lease_loaded(model, cancel) {
            return Some(lease);
        }
    }
    None
}

// The small model's title and summary for an answer page's data, on a server that's there (ep: its lease's address and
// key, which the caller holds). Err: what the log may say of it.
pub(super) fn request(
    ep: &Endpoint,
    model: &str,
    instructions: &str,
    d: &Value,
    cancel: Option<&CancelToken>,
    deadline: Instant,
) -> Result<(String, String), String> {
    let prompt = ask(instructions, &conversation(d));
    let preset = json!({"provider": "builtin", "model": model, "effort": "low"});
    let mut b = model::build(&preset, ep, &json!(""), &prompt, SCHEMA, vec![])?;
    b.body = with_limits(&b.body);
    let r = model::send(&b, "builtin", deadline, cancel);
    if !r.error.is_empty() {
        return Err(pure::log_safe(&r.detail, &[&prompt], 160));
    }
    Ok(read(&r.text))
}

// The reply's length (the schema's 480 characters, a token each in some scripts) and its randomness, set in the request
// model::build made
fn with_limits(body: &str) -> String {
    let mut v: Value = serde_json::from_str(body).unwrap_or_default();
    v["max_tokens"] = 700.into();
    v["temperature"] = 0.into();
    v.to_string()
}

// The user's instructions (Settings), then the conversation, then what to reply
fn ask(instructions: &str, conversation: &str) -> String {
    format!("{}\n\n<conversation>\n{conversation}\n</conversation>\n\nReply with JSON only: {{\"title\": \"…\", \"summary\": \"…\"}}", instructions.trim())
}

// The conversation as the model reads it: the selected text the first question was about, each question and the
// answer's text, each cut, the whole at most CONVERSATION_CHARS
fn conversation(d: &Value) -> String {
    let text = |t: &Value| {
        let said = pure::answer_plain(&t["parts"].as_array().map(|p| p.iter().filter_map(|p| p["t"].as_str()).collect::<String>()).unwrap_or_default());
        // A model that only made something: the question names it, and the title isn't made of an empty answer
        let made = t["parts"].as_array().and_then(|p| p.iter().find_map(|p| p.get("m")));
        match made {
            Some(m) if said.is_empty() => super::turn::made_said(m["mime"].as_str().unwrap_or("")).to_string(),
            _ => said,
        }
    };
    let cut = |s: &str, n: usize| {
        let s = s.trim();
        let c = pure::cut_chars(s, n);
        if c.len() < s.len() {
            format!("{c}…")
        } else {
            c.to_string()
        }
    };
    let question = |t: &Value| t["question"].as_str().filter(|q| !q.trim().is_empty()).unwrap_or("Explain the selected text").to_string();
    let mut out = d["context"].as_str().filter(|c| !c.trim().is_empty()).map(|c| format!("Selected text: {}\n", cut(c, 800))).unwrap_or_default();
    out += &format!("User: {}\nAssistant: {}", cut(&question(d), 500), cut(&text(d), 1500));
    for f in d["followups"].as_array().into_iter().flatten() {
        out += &format!("\nUser: {}\nAssistant: {}", cut(&question(f), 300), cut(&text(f), 600));
    }
    pure::cut_chars(&out, CONVERSATION_CHARS).to_string()
}

// The title and summary from the reply, cleaned: one line each, no quotes or full stop around a title. An empty or
// unreadable title is "" (the question's start stays).
fn read(reply: &str) -> (String, String) {
    let v: Value = serde_json::from_str(reply.trim()).unwrap_or_default();
    let one_line = |k: &str| v[k].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let title = one_line("title");
    let title = title.trim_matches(|c: char| "\"'“”‘’«»`*#".contains(c) || c.is_whitespace()).trim_end_matches('.');
    let summary = one_line("summary");
    (pure::cut_chars(title, TITLE_CHARS).trim().to_string(), pure::cut_chars(&summary, SUMMARY_CHARS).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_cope_with_no_text() {
        let picture = json!({"kind": "answer", "question": "Draw a fox", "parts": [{"t": "", "c": [], "m": {"mime": "image/png", "data": "iVBORw0KGgo="}}],
                             "followups": [{"question": "Make it blue", "parts": [{"t": "", "c": [], "m": {"mime": "image/png", "made": "made 1.png"}}]}]});
        let c = conversation(&picture);
        assert_eq!(c, "User: Draw a fox\nAssistant: [A picture]\nUser: Make it blue\nAssistant: [A picture]");
        assert!(!c.contains("iVBOR"), "no picture's bytes reach the model");
        assert_eq!(conversation(&json!({"question": "Q", "error": "Stopped.", "parts": []})), "User: Q\nAssistant: ", "nothing made: nothing said");
    }

    #[test]
    fn the_conversation_and_the_reply() {
        let d = json!({"kind": "answer", "question": "", "context": "Niemand hat auf meine Mail geantwortet!",
                       "parts": [{"t": "It's a complaint", "c": [0]}, {"t": " about a slow reply."}],
                       "followups": [{"question": "Make it shorter", "parts": [{"t": "A complaint."}]}]});
        let c = conversation(&d);
        assert_eq!(c, "Selected text: Niemand hat auf meine Mail geantwortet!\nUser: Explain the selected text\nAssistant: It's a complaint about a slow reply.\nUser: Make it shorter\nAssistant: A complaint.");
        let long = conversation(&json!({"question": "Q", "parts": [{"t": "x".repeat(5000)}]}));
        assert!(long.ends_with("x…") && long.chars().count() < 1600, "each part is cut");
        let p = ask("  Name it.\n", &c);
        assert!(
            p.starts_with("Name it.\n\n<conversation>\nSelected text: Niemand")
                && p.ends_with("</conversation>\n\nReply with JSON only: {\"title\": \"…\", \"summary\": \"…\"}"),
            "{p}"
        );
        // Only the user's instructions and the conversation: never the answer's system prompt
        assert!(!p.contains("Your answer is shown to the user"));
        assert_eq!(
            read(r#"{"title": " \"Slow reply complaint.\" ", "summary": "A customer\ncomplains."}"#),
            ("Slow reply complaint".into(), "A customer complains.".into())
        );
        assert_eq!(read(r#"{"title": "", "summary": "x"}"#).0, "", "an empty title keeps the question's start");
        assert_eq!(read("not json"), (String::new(), String::new()));
        assert_eq!(read(&json!({"title": "t".repeat(200), "summary": "s".repeat(900)}).to_string()).0.len(), TITLE_CHARS);
        let body: Value = serde_json::from_str(&with_limits(r#"{"model":"m","messages":[]}"#)).unwrap();
        assert_eq!((body["max_tokens"].as_u64(), body["temperature"].as_u64()), (Some(700), Some(0)));
        let schema: Value = serde_json::from_str(SCHEMA).unwrap();
        assert_eq!((schema["properties"]["title"]["maxLength"].as_u64(), schema["properties"]["summary"]["maxLength"].as_u64()), (Some(80), Some(400)));
    }
}
