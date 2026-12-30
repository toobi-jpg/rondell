// Which recent conversation a new prompt continues (a chat panel Ask AI's `continue`, "Follow up recent answers"). As the
// prompt bar's text pauses, a prompt that repeats a recent conversation's question (db::recent, window;
// pure::session_repeat) is that conversation with no model. Else the embedding model (e5) finds the most similar one,
// and from FLOOR up the small built-in model (builtin::small_model) answers one yes/no: does the prompt continue it? The
// small model is used only while it's loaded: never started in another's place (builtin::standby_warm starts it into an
// empty chat slot), and a request for another model cancels a check on it; when it can't answer, e5 alone routes from
// SURE. One check at a time, the latest text's (route_later); the reply is App's "continue" command. Only conversations
// on the provider of the pill's chat panel Ask AI are offered (built-in and local each are one), so a prompt never goes
// to a provider the pill doesn't name. A prompt sent into the conversation is a follow-up on its page, on its own model
// (continue_in); one that can't be (a turn runs there, it's being deleted or gone) is a new search. Never logs a prompt.
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{answer_command, answer_page, claim, db, disk, start_follow, worker, NewFile};
use crate::{
    core::{
        builtin::{self, Prefix},
        engine,
        files::Latest,
        provider::{self, Endpoint},
        route::yesno,
        send, spawn_job, BarId, CancelToken, CoreMsg,
    },
    paths, pure, store,
    store::truthy,
};

// The conversations a prompt may continue: active within panel.continueMin (Continue chats: 15 minutes to a day, an hour
// by default; store::continue_min), at most 10
fn window(settings: &Value) -> Duration {
    Duration::from_secs(store::continue_min(&settings["panel"]["continueMin"]) * 60)
}
const MAX: usize = 10;
// The embedding model's cosine below which a prompt is new without asking the small model. With titles and summaries in
// the text most conversations score 0.75-0.92, so it spares the model only clearly unrelated prompts; leave-one-out
// on 42 conversations never moved it.
pub const FLOOR: f32 = 0.75;
// The cosine from which the embedding model alone routes a prompt when the small model can't answer: above every
// non-repeat prompt measured (0.747-0.918)
pub const SURE: f32 = 0.94;
// A check's embeddings (the model's load included: the bar warms it as it opens) and its yes/no
const EMBED_WAIT: Duration = Duration::from_secs(10);
const ASK_WAIT: Duration = Duration::from_secs(5);
// What the yes/no reads of an answer without a summary yet
const ANSWER_CHARS: usize = 300;
// The yes/no's question: a change to it needs the thresholds above measured again
const QUESTION: &str =
    "Does the new message continue this earlier conversation (it refers to or builds on its answer), rather than ask something new that stands on its own?";

static ROUTING: Mutex<Latest<(BarId, u64, String, String)>> = Mutex::new(Latest::new());

// The provider a pill's routed prompts may go to: its chat panel Ask AI step's model's (the steps that follow up recent
// answers, which must agree). None: no such step, a model that isn't in Settings or makes something (answer_step never
// routes it, so the bar offers no Continue), or steps on different providers.
pub fn provider(settings: &Value, pill: &Value) -> Option<String> {
    let models = settings["models"].as_array()?;
    let mut found: Option<String> = None;
    for step in engine::pill_steps(pill).into_iter().filter(|s| engine::shows_answer(s) && truthy(&s["continue"])) {
        let preset = models.iter().find(|p| p["id"] == step["model"])?;
        let p = provider::provider_of(preset).to_string();
        if engine::generate::makes(&p, preset["model"].as_str().unwrap_or("")).route.generates() {
            return None;
        }
        if found.as_ref().is_some_and(|f| *f != p) {
            return None;
        }
        found = Some(p);
    }
    found
}

// A bar's text paused (UiEvent::Draft): checked on a worker that runs only the latest text, among the conversations on
// `provider` (the pill's: session::provider); the reply is App's "continue" command with the bar, the check's number
// and its text, and the conversation's page, title and model's name (null: none)
pub fn route_later(bar: BarId, seq: u64, text: String, provider: String) {
    let lock = || ROUTING.lock().unwrap_or_else(|e| e.into_inner());
    if !lock().put((bar, seq, text, provider)) {
        return;
    }
    let reply = |bar: BarId, seq: u64, text: &str, found: Option<db::Recent>| {
        let (file, title, model) = found.map_or((None, None, None), |r| (Some(r.file), Some(r.title), Some(r.model)));
        send(CoreMsg::Command(json!({"cmd": "continue", "bar": bar, "seq": seq, "text": text, "file": file, "title": title, "model": model})));
    };
    let started = spawn_job("route prompt", move || loop {
        // Its own statement, so the lock isn't held while it checks
        let next = lock().take();
        let Some((bar, seq, text, provider)) = next else { break };
        // A check that panics is no match (never a held Enter left waiting)
        let found = catch_unwind(AssertUnwindSafe(|| route(&store::snapshot(), &text, &provider))).unwrap_or_default();
        reply(bar, seq, &text, found);
    });
    if !started {
        let next = lock().take();
        if let Some((bar, seq, text, _)) = next {
            reply(bar, seq, &text, None);
        }
        lock().busy = false;
    }
}

// The bar just opened (Draft with seq 0): with conversations on `provider` in the window, the embedding model loads and
// their vectors are made now, and the small model starts into an empty chat slot, so the first check doesn't wait. One
// at a time.
pub fn warm(settings: &Value, provider: String) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let settings = settings.clone();
    let started = spawn_job("route warm-up", move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                BUSY.store(false, Ordering::Release);
            }
        }
        let _done = Done;
        let recent = db::recent(&provider, window(&settings), MAX).unwrap_or_default();
        if recent.is_empty() {
            return;
        }
        if !builtin::embed_model(&settings).is_some_and(|m| m.3) {
            builtin::fetch_for_follow_up();
            return;
        }
        if let Some(small) = builtin::small_model(&settings).filter(|s| !builtin::loaded(&s.id)) {
            builtin::standby_warm(&settings, &small.id);
        }
        let _ = vectors(&settings, &recent, "", Instant::now() + EMBED_WAIT);
    });
    if !started {
        BUSY.store(false, Ordering::Release);
    }
}

// The conversation on `provider` that `prompt` continues, if any (pure::session_route): one whose question it repeats,
// with no model; else from the embeddings and the small model's yes/no, or the embeddings alone from SURE when the small
// model can't answer. None: none in the window, below the floor, the model said no, or no embedding model (said once).
pub fn route(settings: &Value, prompt: &str, provider: &str) -> Option<db::Recent> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return None;
    }
    let recent = db::recent(provider, window(settings), MAX).ok().filter(|r| !r.is_empty())?;
    let repeat = pure::session_repeat(prompt, recent.iter().map(|r| r.question.as_str()));
    let (mut sims, mut p_yes, mut yes_at) = (Vec::new(), None, 1.0);
    if repeat.is_none() {
        if !builtin::embed_model(settings).is_some_and(|m| m.3) {
            builtin::fetch_for_follow_up();
            said_once("no embedding model");
            return None;
        }
        let (vecs, q) = vectors(settings, &recent, prompt, Instant::now() + EMBED_WAIT).map_err(|e| said_once(&pure::log_safe(&e, &[prompt], 160))).ok()?;
        sims = similarities(&vecs, &q?);
        if let (Some(best), Some(small)) = (pure::session_pick(&sims, FLOOR), builtin::small_model(settings)) {
            p_yes = yes(settings, &small, &recent[best], prompt);
            yes_at = small.yes_at;
        }
    }
    pure::session_route(repeat, &sims, p_yes, yes_at, FLOOR, SURE).map(|i| recent[i].clone())
}

// The small model's P(yes) that `prompt` continues `best`. None: it isn't loaded (then started for the next check when
// the chat slot is empty), a request for another model took the slot meanwhile, or the request failed (said once).
fn yes(settings: &Value, small: &builtin::Small, best: &db::Recent, prompt: &str) -> Option<f64> {
    let cancel = CancelToken::new();
    let Some(lease) = builtin::lease_loaded(&small.id, &cancel) else {
        builtin::standby_warm(settings, &small.id);
        return None;
    };
    let preset = json!({"provider": "builtin", "model": small.id, "name": small.name});
    let ep = Endpoint { base: lease.base.clone(), key: lease.key.clone(), why: String::new() };
    let minutes = disk::secs_since(&best.updated).unwrap_or(0) / 60;
    let text = ask(best, &said(best), minutes, prompt);
    let p = yesno::p_yes_on(&preset, &ep, &text, Some(&cancel), Instant::now() + ASK_WAIT);
    // Routing in use keeps a standby small model from its idle stop
    if p.is_ok() {
        builtin::touch(&lease);
    }
    drop(lease);
    match p {
        Ok(p) => Some(p),
        Err(_) if cancel.is_cancelled() => None,
        Err(e) => {
            said_once(&pure::log_safe(&e, &[&text], 160));
            None
        }
    }
}

// Each conversation's cosine with the prompt; NaN for one without a vector (never picked: pure::session_pick)
fn similarities(vecs: &[Option<Vec<f32>>], q: &[f32]) -> Vec<f32> {
    vecs.iter().map(|v| v.as_ref().filter(|v| !v.is_empty() && v.len() == q.len()).map_or(f32::NAN, |v| pure::dot(v, q))).collect()
}

// A failure goes to rondell.log once until it changes (a check runs at every pause in typing)
fn said_once(e: &str) {
    static SAID: Mutex<String> = Mutex::new(String::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if *said != e {
        crate::log(&format!("route prompt: {e}"));
        *said = e.to_string();
    }
}

// Each conversation's vector, in order (None: it has none), and the prompt's (if any). The ones not made yet, or made of
// another text or by another model (the key: builtin::embedder's and a hash of what the text is made of), are embedded
// now and kept.
fn vectors(settings: &Value, recent: &[db::Recent], prompt: &str, deadline: Instant) -> Result<(Vec<Option<Vec<f32>>>, Option<Vec<f32>>), String> {
    let (_, model_key) = builtin::embedder()?;
    let keys: Vec<String> = recent.iter().map(|r| vec_key(&model_key, r)).collect();
    let stale: Vec<usize> = (0..recent.len()).filter(|&i| recent[i].vec.is_none() || recent[i].vec_key != keys[i]).collect();
    let mut texts: Vec<String> = stale.iter().map(|&i| embed_text(&recent[i], &said(&recent[i]))).collect();
    if !prompt.is_empty() {
        texts.push(prompt.to_string());
    }
    let got = if texts.is_empty() {
        Vec::new()
    } else {
        builtin::embed(settings, &texts.iter().map(String::as_str).collect::<Vec<_>>(), Prefix::Query, None, deadline)?
    };
    let (all, q) = assemble(recent.iter().map(|r| r.vec.clone()).collect(), &stale, got, !prompt.is_empty());
    // A vector that isn't kept is made again next time
    let _ = db::with(|db| stale.iter().filter_map(|&i| Some((i, all[i].as_ref()?))).try_for_each(|(i, v)| db.set_vec(&recent[i].file, v, &keys[i])));
    Ok((all, q))
}

// The kept vectors with the new ones in place (`got`: the stale ones' in order, then the prompt's when `prompt`). A
// reply that doesn't hold them all gives none: a vector is never taken for another's, and an empty one is none.
fn assemble(kept: Vec<Option<Vec<f32>>>, stale: &[usize], got: Vec<Vec<f32>>, prompt: bool) -> (Vec<Option<Vec<f32>>>, Option<Vec<f32>>) {
    let mut all: Vec<Option<Vec<f32>>> = kept.into_iter().map(|v| v.filter(|v| !v.is_empty())).collect();
    for &i in stale {
        all[i] = None;
    }
    if got.len() != stale.len() + usize::from(prompt) {
        return (all, None);
    }
    let mut got: Vec<Option<Vec<f32>>> = got.into_iter().map(|v| Some(v).filter(|v| !v.is_empty())).collect();
    let q = if prompt { got.pop().flatten() } else { None };
    for (&i, v) in stale.iter().zip(got) {
        all[i] = v;
    }
    (all, q)
}

fn vec_key(model_key: &str, r: &db::Recent) -> String {
    let made_of = format!("{}\n{}\n{}\n{}", r.title, r.question, r.summary, r.updated);
    format!("{model_key} {:016x}", pure::fnv1a(made_of.as_bytes()))
}

// What's embedded of a conversation (as a query, e5's "query: ", like the prompt): its title, question and what the
// answer said
pub(super) fn embed_text(r: &db::Recent, said: &str) -> String {
    [r.title.as_str(), r.question.trim(), said].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\n")
}

// What the answer said: its summary, else the start of its text (the page, read on this worker)
fn said(r: &db::Recent) -> String {
    if !r.summary.is_empty() {
        return r.summary.clone();
    }
    let d = disk::read_page_data(&paths::answers_dir().join(&r.file)).unwrap_or_default();
    let text = pure::answer_plain(&d["parts"].as_array().into_iter().flatten().filter_map(|p| p["t"].as_str()).collect::<String>());
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut = pure::cut_chars(&text, ANSWER_CHARS);
    if cut.len() < text.len() {
        format!("{cut}…")
    } else {
        text
    }
}

// The yes/no (Rondell's yes/no prompt, yesno::prompt): the conversation, how long ago, and the new prompt. A title that's
// only the question's start (none written yet) isn't said twice.
pub(super) fn ask(r: &db::Recent, said: &str, minutes: i64, prompt: &str) -> String {
    let ago = match minutes.max(1) {
        1 => "1 minute ago".to_string(),
        m => format!("{m} minutes ago"),
    };
    let title = if r.title.is_empty() || r.title == pure::short_title(&r.question) { String::new() } else { format!("Title: {}\n", r.title) };
    let text = format!("Earlier conversation ({ago}):\n{title}Question: {}\nAnswer: {said}\n\nNew message: {}", r.question.trim(), prompt.trim());
    yesno::prompt(QUESTION, &Value::Null, &text)
}

// A prompt the bar sent into a recent conversation (the chat panel Ask AI, StepCtx::cont): a follow-up on that page with its
// files, which the panel then shows. false: it can't be continued now (a turn runs on it, it's being deleted, it's gone,
// its conversation isn't on `provider`, the step's own, or it refused it, say its model can't take the files): the step
// starts a new search instead. done: where the turn's answer goes (worker::Job).
pub fn continue_in(
    settings: &Value,
    file: &str,
    question: &str,
    files: &[PathBuf],
    provider: &str,
    done: Option<mpsc::Sender<worker::Answered>>,
) -> Result<bool, String> {
    let page = paths::answers_dir().join(file);
    let Some(name) = answer_page(&page) else { return Ok(false) };
    let id = disk::log_id(&name);
    let nonce = disk::nonce();
    let Some((claim, cancel)) = claim(&name, &nonce, false) else {
        disk::log(&format!("{id} follow-up (routed): busy or being deleted, a new search instead"));
        return Ok(false);
    };
    if !disk::sibling(&page, ".conv.json").is_file() {
        return Ok(false);
    }
    let files: Vec<NewFile> = files.iter().cloned().map(NewFile::Path).collect();
    let question = if question.is_empty() && !files.is_empty() { "Explain the attached files" } else { question };
    disk::rotate_log();
    let (turn, template, makes) = match start_follow(&page, question, &disk::now().iso(), &nonce, "", &files, settings, Some(provider)) {
        Ok(t) => t,
        Err(r) => {
            disk::log(&format!("{id} follow-up (routed): {}, a new search instead", r.log));
            return Ok(false);
        }
    };
    disk::log(&format!("{id} follow-up: started (routed)"));
    let names: Vec<String> = files.iter().filter_map(|f| if let NewFile::Path(p) = f { Some(super::request::file_name(p)) } else { None }).collect();
    // The header: the first question's start until the page asks for the conversation's title
    let open = answer_command(settings, &page, question, &names, &pure::short_title(&turn.meta.question));
    if !spawn_job("answer", move || worker::run(worker::Job { turn, page, template, cancel, claim, done, shots: Vec::new(), makes })) {
        return Err("Quick Search: couldn't start".into());
    }
    send(CoreMsg::Command(open));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recent(title: &str, question: &str, summary: &str) -> db::Recent {
        db::Recent {
            file: "2025-03-14 101500 Boiling point.html".into(),
            question: question.into(),
            title: title.into(),
            summary: summary.into(),
            updated: "2026-10-16T10:15:00".into(),
            model: "Claude Opus 5.5".into(),
            vec: None,
            vec_key: String::new(),
        }
    }

    // The yes/no's text and what's embedded of a conversation
    #[test]
    fn the_check_reads_the_conversation() {
        let r = recent("Boiling point at altitude", "What's the boiling point of water at 2000 m?", "About 93 °C: the air pressure is lower.");
        let p = ask(&r, &r.summary, 12, " why is it lower up there? ");
        assert!(
            p.starts_with("Answer this question about the selected text with yes or no. Reply with yes or no only.\nQuestion: Does the new message continue"),
            "{p}"
        );
        assert!(p.ends_with("<text>\nEarlier conversation (12 minutes ago):\nTitle: Boiling point at altitude\nQuestion: What's the boiling point of water at 2000 m?\nAnswer: About 93 °C: the air pressure is lower.\n\nNew message: why is it lower up there?\n</text>"), "{p}");
        // No title written yet (the question's start): not said twice; under a minute is a minute
        let untitled = recent(&pure::short_title("Translate 'see you tomorrow' to German"), "Translate 'see you tomorrow' to German", "");
        let p = ask(&untitled, "'Bis morgen'…", 0, "and in German?");
        assert!(p.contains("Earlier conversation (1 minute ago):\nQuestion: Translate") && !p.contains("Title:"), "{p}");
        assert_eq!(
            embed_text(&r, &r.summary),
            "Boiling point at altitude\nWhat's the boiling point of water at 2000 m?\nAbout 93 °C: the air pressure is lower."
        );
        // A vector is made again when what it was made of changes (a new title, a follow-up), or the model does
        let k = vec_key("e5", &r);
        assert_ne!(k, vec_key("e5", &recent("Boiling water", &r.question, &r.summary)));
        assert_ne!(k, vec_key("e5 b2", &r));
        assert_eq!(k, vec_key("e5", &r.clone()));
    }

    // The same question twice routes into the first one's conversation with the small model unavailable or saying no;
    // without a repeat, e5 alone routes only from SURE, and the small model's answer stands when it gives one
    #[test]
    fn a_repeat_routes_without_a_model() {
        let rows = [recent("", "Weather in Kyoto", ""), recent("", "Night trains: Rome to Milan", "")];
        let repeat = pure::session_repeat("night trains rome to milan ", rows.iter().map(|r| r.question.as_str()));
        assert_eq!(repeat, Some(1));
        assert_eq!(pure::session_route(repeat, &[], None, 0.41, FLOOR, SURE), Some(1), "no model");
        assert_eq!(pure::session_route(repeat, &[0.2, 0.97], Some(0.05), 0.41, FLOOR, SURE), Some(1), "the model said no");
        assert_eq!(pure::session_route(None, &[0.5, 0.9], None, 0.41, FLOOR, SURE), None, "unrelated, no model");
        assert_eq!(pure::session_route(None, &[0.5, 0.95], None, 0.41, FLOOR, SURE), Some(1), "e5 is sure");
        assert_eq!(pure::session_route(None, &[0.5, 0.95], Some(0.2), 0.41, FLOOR, SURE), None, "the model's no stands");
        assert_eq!(pure::session_route(None, &[0.5, 0.8], Some(0.6), 0.41, FLOOR, SURE), Some(1), "the model's yes");
        assert_eq!(pure::session_route(None, &[0.5, 0.7], Some(0.9), 0.41, FLOOR, SURE), None, "below the floor");
    }

    // A prompt routed into a conversation that a turn has, that's being deleted or that's gone falls back to a new search
    #[test]
    fn falls_back_to_a_new_search() {
        let settings = json!({});
        let name = "2025-03-14 101500 routed busy.html";
        let (held, _) = claim(name, "n1", false).expect("free");
        assert_eq!(continue_in(&settings, name, "and in German?", &[], "anthropic", None), Ok(false), "a turn runs there");
        drop(held);
        let _deleting = super::super::Deleting::mark(Some(&[name.to_string()]));
        assert_eq!(continue_in(&settings, name, "and in German?", &[], "anthropic", None), Ok(false), "being deleted");
        assert_eq!(continue_in(&settings, "2026-10-16 101501 gone.html", "q", &[], "anthropic", None), Ok(false), "no conversation to follow up");
        assert_eq!(continue_in(&settings, "..\\outside.html", "q", &[], "anthropic", None), Ok(false), "only pages in the answers folder");
        assert!(!super::super::is_running("2026-10-16 101501 gone.html"), "the claim went with it");
    }

    // A routed prompt goes only to the provider of the pill's chat panel Ask AI step: built-in and local are each their
    // own, steps that disagree route nothing, and continue_in checks the conversation's own provider again
    #[test]
    fn only_the_pills_provider() {
        let settings =
            json!({"models": [{"id": "c", "provider": "anthropic"}, {"id": "q", "provider": "builtin"}, {"id": "l", "provider": "local"}, {"id": "d"}]});
        let pill = |steps: Value| json!({"input": "prompt", "steps": steps});
        let step = |model: &str| json!({"type": "ai", "panel": true, "model": model, "continue": true});
        assert_eq!(provider(&settings, &pill(json!([step("q")]))).as_deref(), Some("builtin"));
        assert_eq!(provider(&settings, &pill(json!([step("l")]))).as_deref(), Some("local"));
        assert_eq!(provider(&settings, &pill(json!([step("d")]))).as_deref(), Some("anthropic"), "the default provider, as the step runs it");
        assert_eq!(
            provider(&settings, &pill(json!([{"type": "ai", "panel": true, "model": "q"}, step("c")]))).as_deref(),
            Some("anthropic"),
            "the step that follows up"
        );
        assert_eq!(provider(&settings, &pill(json!([{"type": "if", "yesSteps": [step("c")], "noSteps": [step("q")]}]))), None, "steps on two providers");
        assert_eq!(provider(&settings, &pill(json!([step("gone")]))), None, "a model not in Settings");
        assert_eq!(provider(&settings, &pill(json!([{"type": "ai", "panel": true, "model": "c"}]))), None);
        assert_eq!(provider(&settings, &pill(json!([{"type": "ai", "model": "c", "continue": true}]))), None, "an ai without the panel");
        let deciding = json!({"type": "ai", "panel": true, "model": "c", "continue": true, "questions": [{"id": "q1", "kind": "yesno"}]});
        assert_eq!(provider(&settings, &pill(json!([deciding]))), None, "a deciding ai shows no panel");
        let made = json!({"models": [{"id": "c", "provider": "anthropic"}, {"id": "i", "provider": "openai", "model": "gpt-image-2"}]});
        assert_eq!(provider(&made, &pill(json!([step("i")]))), None, "a model that makes something");

        let name = "2026-10-16 101502 routed provider.html";
        let page = paths::answers_dir().join(name);
        std::fs::create_dir_all(paths::answers_dir()).unwrap();
        std::fs::write(&page, "<p>").unwrap();
        let conv = json!({"cfg": {"provider": "anthropic", "model": "claude-opus-5-5"}, "meta": {"label": "Quick Search · Claude Opus 5.5"}, "messages": [], "page": {"kind": "answer"}});
        std::fs::write(disk::sibling(&page, ".conv.json"), conv.to_string()).unwrap();
        for other in ["builtin", "local", "google"] {
            assert_eq!(continue_in(&json!({}), name, "and in German?", &[], other, None), Ok(false), "{other}: a new search on the step's own model");
        }
        assert!(!super::super::is_running(name));
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "<p>", "the page wasn't touched");
        std::fs::remove_file(&page).unwrap();
        std::fs::remove_file(disk::sibling(&page, ".conv.json")).unwrap();
    }

    // The vectors a check compares: a conversation without one is None (never an empty vector), and a reply that's short
    // gives none rather than take one vector for another's
    #[test]
    fn vectors_never_stand_in() {
        let kept = vec![Some(vec![1.0, 0.0]), None, Some(vec![]), Some(vec![0.0, 1.0])];
        let (all, q) = assemble(kept.clone(), &[1, 3], vec![vec![0.6, 0.8], vec![0.8, 0.6], vec![1.0, 0.0]], true);
        assert_eq!((all.clone(), q.clone()), (vec![Some(vec![1.0, 0.0]), Some(vec![0.6, 0.8]), None, Some(vec![0.8, 0.6])], Some(vec![1.0, 0.0])));
        let sims = similarities(&all, &q.unwrap());
        assert!(sims[2].is_nan() && sims[0] == 1.0, "{sims:?}");
        assert_eq!(pure::session_pick(&sims, FLOOR), Some(0));
        // Short: the prompt's would have been a conversation's
        let (all, q) = assemble(kept.clone(), &[1, 3], vec![vec![0.6, 0.8], vec![0.8, 0.6]], true);
        assert_eq!((all, q), (vec![Some(vec![1.0, 0.0]), None, None, None], None));
        let (all, q) = assemble(kept, &[], vec![], false);
        assert_eq!((all[2].clone(), q), (None, None));
        assert!(similarities(&[Some(vec![1.0])], &[1.0, 0.0])[0].is_nan(), "another model's length");
    }
}
