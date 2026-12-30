// The Antigravity CLI's half of Rondell against a fake one: the test program runs itself again (fake_agy) with the same
// arguments the real one gets. No test looks for, starts or asks the real one.
use std::{cell::RefCell, sync::atomic::AtomicU64};

use super::*;
use crate::core::engine;

const LOW: &str = "gemini-4-hydrogen-low";

const QUICK: Times = Times {
    start: Duration::from_secs(30),
    call: Duration::from_secs(20),
    stop: Duration::from_millis(700),
    slow: Duration::from_secs(10),
    check: Duration::from_secs(20),
    idle: Duration::from_secs(60),
    end: Duration::from_secs(20),
    quit: Duration::from_secs(20),
};

thread_local! {
    static HOST: RefCell<Option<Arc<Host>>> = const { RefCell::new(None) };
}

// This thread's fake; without one, a host that finds no program
pub fn host() -> Option<Arc<Host>> {
    let none = || Arc::new(Host::new(Some(PathBuf::from(r"C:\no such folder\agy.exe")), Vec::new(), PathBuf::new(), QUICK));
    Some(HOST.with(|h| h.borrow().clone()).unwrap_or_else(none))
}

pub struct Fake {
    root: PathBuf,
    host: Arc<Host>,
}

// script: {login: its exit code, start: "dies" | "silent", new: session/new's error, models: what it says of its models,
// deaf: it answers no session/new after so many, late: it uses a tool once a turn was stopped,
// stays: it runs on once its input closed, until there's a file `go`}
pub fn fake(script: Value) -> Fake {
    fake_with(script, QUICK)
}

fn fake_with(script: Value, times: Times) -> Fake {
    static N: AtomicU64 = AtomicU64::new(0);
    let root = paths::local_dir().join(format!("agy-{}", N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("agy.json"), script.to_string()).unwrap();
    let pre = ["core::antigravity::tests::fake_agy", "--exact", "--ignored", "--nocapture", "--"].map(String::from).to_vec();
    let host = Arc::new(Host::new(Some(std::env::current_exe().unwrap()), pre, root.join("run"), times));
    let f = Fake { root, host };
    f.here();
    f
}

fn seen(root: &Path) -> Vec<Value> {
    let all = std::fs::read_to_string(root.join("seen.txt")).unwrap_or_default();
    all.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

// How it was run: each time's arguments that start with `first`
fn runs(root: &Path, first: &str) -> Vec<Vec<String>> {
    let runs = seen(root).into_iter().filter_map(|v| serde_json::from_value::<Vec<String>>(v["run"].clone()).ok());
    runs.filter(|r| r.first().is_some_and(|a| a == first)).collect()
}

fn files(dir: &Path) -> Vec<String> {
    fn add(at: &Path, dir: &Path, all: &mut Vec<String>) {
        for e in std::fs::read_dir(at).into_iter().flatten().flatten() {
            if e.file_type().unwrap().is_dir() {
                add(&e.path(), dir, all);
            } else {
                all.push(e.path().strip_prefix(dir).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut all = Vec::new();
    add(dir, dir, &mut all);
    all.sort();
    all
}

impl Fake {
    // Calls on this thread go to it
    fn here(&self) {
        HOST.with(|h| *h.borrow_mut() = Some(self.host.clone()));
    }

    fn runs(&self, first: &str) -> Vec<Vec<String>> {
        runs(&self.root, first)
    }

    // The parameters of each call of this method
    pub fn got(&self, method: &str) -> Vec<Value> {
        seen(&self.root).into_iter().filter(|v| v["got"]["method"] == method).map(|v| v["got"]["params"].clone()).collect()
    }

    // The files in a program's data folder, below it
    fn kept(&self, web: bool) -> Vec<String> {
        files(&self.host.data(web))
    }

    fn until(&self, what: &str, f: impl Fn(&Fake) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !f(self) {
            assert!(Instant::now() < end, "{what}: {:?}", seen(&self.root));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        HOST.with(|h| *h.borrow_mut() = None);
        self.host.stop();
        // (its programs' folder can go only when they have ended)
        for _ in 0..100 {
            if std::fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

// --- The program itself ---

fn note(root: &Path, v: Value) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(root.join("seen.txt")).unwrap();
    f.write_all(format!("{v}\n").as_bytes()).unwrap();
}

// Not a test: the fake program, only in a folder a test made for it
#[test]
#[ignore]
fn fake_agy() {
    let root = std::env::current_dir().unwrap().ancestors().nth(2).map(PathBuf::from).unwrap_or_default();
    let Ok(script) = std::fs::read_to_string(root.join("agy.json")) else { return };
    let script: Value = serde_json::from_str(&script).unwrap();
    let args: Vec<String> = std::env::args().skip_while(|a| a != "--").skip(1).collect();
    println!(); // libtest's own words stand on a line of their own
    note(&root, json!({"run": args, "vars": std::env::vars().filter(|(n, _)| n.starts_with("RONDELL_")).count()}));
    match args[0].as_str() {
        "login" => {
            println!("Signed in as someone@example.test");
            std::process::exit(script["login"].as_i64().unwrap_or(0) as i32);
        }
        _ => serve(&root, &script, Path::new(args.last().unwrap())),
    }
}

fn out(v: Value) {
    println!("{v}");
}

fn chunk(session: &str, kind: &str, text: &str) {
    let update = json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}});
    out(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": update}}));
}

fn tool(session: &str, step: &str, kind: &str) {
    let update = json!({"sessionUpdate": step, "kind": kind, "title": "words", "status": "pending"});
    out(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": session, "update": update}}));
}

fn done(id: &Value, stop: &str) {
    out(json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": stop, "usage": {"inputTokens": 12, "outputTokens": 3}}}));
}

fn refuse(id: &Value, code: i64, message: &str) {
    out(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}));
}

// What it keeps, as the real one: a file in its data folder with more words at its end
fn keep(data: &Path, name: &str, words: &str) {
    use std::os::windows::fs::OpenOptionsExt;
    let file = data.join("antigravity-cli").join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&file).unwrap();
    f.write_all(words.as_bytes()).unwrap();
    // Open until it ends, and not to be deleted meanwhile (FILE_SHARE_READ | FILE_SHARE_WRITE), as its database is
    std::mem::forget(std::fs::OpenOptions::new().read(true).share_mode(3).open(&file));
}

fn serve(root: &Path, script: &Value, data: &Path) -> ! {
    const TEXT: &str = "agent_message_chunk";
    note(root, json!({"settings": std::fs::read_to_string(data.join(HOME).join("settings.json")).unwrap_or_default()}));
    if !data.join(KEPT).exists() {
        keep(data, "installation_id", &format!("id-{}", std::process::id()));
    }
    keep(data, &format!(r"log\{}.log", std::process::id()), "started");
    if script["start"] == "dies" {
        eprintln!("first line\nThis PC is too old");
        std::process::exit(4);
    }
    let mut open: HashMap<String, Value> = HashMap::new(); // session → the prompt that waits
    let mut sessions = 0;
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let m: Value = serde_json::from_str(&line).unwrap();
        note(root, json!({"got": m}));
        let (id, p) = (&m["id"], &m["params"]);
        let s = p["sessionId"].as_str().unwrap_or("").to_string();
        match m["method"].as_str().unwrap_or("") {
            _ if script["start"] == "silent" => {}
            "initialize" => out(json!({"jsonrpc": "2.0", "id": id, "result": {"protocolVersion": 1}})),
            "session/new" if script["new"].is_string() => refuse(id, -32000, script["new"].as_str().unwrap()),
            "session/new" if script["deaf"].as_u64().is_some_and(|n| sessions >= n) => {}
            "session/new" => {
                sessions += 1;
                let all = json!([{"modelId": LOW, "name": "Gemini Hydrogen (Low)"}, {"modelId": "other", "name": "Other"}]);
                let models = script.get("models").cloned().unwrap_or(json!({"availableModels": all}));
                let new = format!("s{}-{sessions}", std::process::id());
                keep(data, &format!(r"conversations\{new}.db"), "chat");
                out(json!({"jsonrpc": "2.0", "id": id, "result": {"sessionId": new, "models": models}}));
            }
            "session/set_model" if p["modelId"] == LOW => out(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
            "session/set_model" => refuse(id, -32602, "Unknown model ID"),
            "session/prompt" => match {
                keep(data, &format!(r"brain\{s}\logs\transcript.jsonl"), &p["prompt"].to_string());
                p["prompt"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap_or("")
            } {
                "search" => {
                    chunk(&s, "agent_thought_chunk", "hm");
                    tool(&s, "tool_call", "search");
                    tool(&s, "tool_call_update", "search");
                    chunk(&s, TEXT, "Found.");
                    done(id, "end_turn");
                }
                // As its default agent would, which has every tool
                t if t.starts_with("tool") => {
                    chunk(&s, TEXT, "Half");
                    let (step, kind) = t.split_once(' ').unwrap();
                    tool(&s, step, kind);
                    open.insert(s, id.clone());
                }
                "wait" => {
                    chunk(&s, TEXT, "Half");
                    open.insert(s, id.clone());
                }
                "wait, deaf to a stop" => chunk(&s, TEXT, "Half"),
                // Answered when a second one is there too, the later one first
                "both" => {
                    chunk(&s, TEXT, &s);
                    open.insert(s, id.clone());
                    if open.len() == 2 {
                        let mut all: Vec<_> = open.drain().collect();
                        all.sort_by(|a, b| b.0.cmp(&a.0));
                        for (s, id) in all {
                            chunk(&s, TEXT, " done");
                            done(&id, "end_turn");
                        }
                    }
                }
                "may I" => {
                    open.insert(s.clone(), id.clone());
                    out(json!({"jsonrpc": "2.0", "id": s, "method": "session/request_permission", "params": {"sessionId": s}}));
                }
                "error" => refuse(id, -32000, "Your plan is used up\nmore words"),
                "die" => {
                    chunk(&s, TEXT, "Half");
                    std::process::exit(3);
                }
                _ => {
                    println!("not JSON");
                    for p in [json!([1]), json!("x"), Value::Null] {
                        out(json!({"jsonrpc": "2.0", "method": "session/update", "params": p}));
                    }
                    chunk("someone-else", TEXT, "NO");
                    for t in ["One ", "two ", "„three“"] {
                        chunk(&s, TEXT, t);
                    }
                    done(id, "end_turn");
                }
            },
            "session/cancel" => {
                if script["late"] == true {
                    tool(&s, "tool_call", "execute");
                }
                if let Some(id) = open.remove(&s) {
                    done(&id, "cancelled");
                }
            }
            "session/close" => out(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
            // The answer to its own question, by the session it named it after
            _ => {
                let s = id.as_str().unwrap_or("");
                if let Some(prompt) = open.remove(s) {
                    chunk(s, TEXT, if m["error"].is_object() { "refused" } else { "allowed" });
                    done(&prompt, "end_turn");
                }
            }
        }
    }
    while script["stays"] == true && !root.join("go").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    note(root, json!({"end": true}));
    std::process::exit(0);
}

// --- A turn ---

fn say_on(model: &str, text: &str, limit: Duration, cancel: Option<&CancelToken>, on: &mut dyn FnMut(&str)) -> (Result<End, Fail>, Vec<String>) {
    let mut all = Vec::new();
    let a = Ask { web: false, model, or_default: false, system: "SYS", prompt: vec![json!({"type": "text", "text": text})] };
    let r = ask(a, Instant::now() + limit, cancel, &mut |s| {
        if let Said::Text(t) = s {
            all.push(t.to_string());
            on(t);
        }
    });
    (r, all)
}

const LONG: Duration = Duration::from_secs(60);

fn say(text: &str) -> (Result<End, Fail>, Vec<String>) {
    say_on(LOW, text, LONG, None, &mut |_| {})
}

#[test]
fn a_turn_streams_and_ends_its_session() {
    let f = fake(json!({}));
    let (r, all) = say("hi");
    let end = r.unwrap();
    assert_eq!((end.stop.as_str(), end.usage["inputTokens"].as_u64()), ("end_turn", Some(12)));
    assert_eq!(all, ["One ", "two ", "„three“"], "in pieces; a line that isn't JSON or has no parts, and another session's text are skipped");
    let data = f.root.join(r"run\rondell").to_string_lossy().into_owned();
    let args = ["acp", "--agent", "rondell", "--include-default-customizations=false", "--disable-telemetry", "--gemini-dir", data.as_str()];
    assert_eq!(f.runs("acp"), [args], "in a data folder of Rondell's");
    let init = &f.got("initialize")[0];
    assert_eq!(init["clientCapabilities"], json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false}));
    let new = &f.got("session/new")[0];
    assert_eq!(new["_meta"], json!({"antigravity": {"systemPrompt": {"append": "SYS"}}}), "the only shape it reads");
    assert_eq!((&new["mcpServers"], new["cwd"].as_str()), (&json!([]), f.root.join(r"run\work").to_str()));
    assert_eq!(f.got("session/set_model")[0]["modelId"], LOW);
    f.until("the session is closed", |f| f.got("session/close").len() == 1);
    assert!(seen(&f.root).iter().all(|v| v["vars"].as_u64().unwrap_or(0) == 0), "none of Rondell's switches");
}

#[test]
fn the_agents_have_no_tool_but_the_search() {
    let f = fake(json!({}));
    let (mut phases, mut text) = (Vec::new(), String::new());
    let a = Ask { web: true, model: LOW, or_default: false, system: "", prompt: vec![json!({"type": "text", "text": "search"})] };
    ask(a, Instant::now() + LONG, None, &mut |s| match s {
        Said::Text(t) => text.push_str(t),
        Said::Thinking => phases.push("thinking"),
        Said::Searching => phases.push("searching"),
    })
    .unwrap();
    assert_eq!((phases, text.as_str()), (vec!["thinking", "searching"], "Found."));
    assert_eq!(f.runs("acp")[0][2], "rondell-search");
    assert!(f.kept(true).len() > 1 && f.kept(false).is_empty(), "a data folder of its own: {:?}", f.kept(true));
    assert!(f.got("session/new")[0].get("_meta").is_none(), "no system prompt, none sent");
    let agents = f.root.join(r"run\work\.agents\agents");
    let read = |n: &str| std::fs::read_to_string(agents.join(n)).unwrap();
    assert!(read("rondell.md").contains("\ntools: []\n") && read("rondell-search.md").contains("\ntools: [search_web]\n"));
    assert_eq!(std::fs::read_dir(&agents).unwrap().count(), 2);
    // One that was changed is written again before the next start
    std::fs::write(agents.join("rondell.md"), "tools: [run_command]").unwrap();
    std::fs::create_dir_all(f.host.data(false).join(HOME)).unwrap();
    std::fs::write(f.host.data(false).join(HOME).join("settings.json"), "{}").unwrap();
    say("hi").0.unwrap();
    assert_eq!(read("rondell.md"), agent_file("rondell", "[]"));
    // Should it not find them and take its default agent: its settings refuse every tool but the search
    let found: Vec<Value> = seen(&f.root).into_iter().filter(|v| v["settings"].is_string()).collect();
    assert_eq!(found, vec![json!({"settings": SETTINGS}); 2], "there before each start");
    let settings: Value = serde_json::from_str(SETTINGS).unwrap();
    assert_eq!(settings["toolPermission"], "strict");
    let deny = ["command(*)", "read_file(*)", "write_file(*)", "read_url(*)", "execute_url(*)", "mcp(*)"];
    assert_eq!(settings["permissions"], json!({"allow": [], "ask": [], "deny": deny}));
}

#[test]
fn a_tool_its_agent_does_not_have_ends_it() {
    let f = fake(json!({}));
    let turn = |web: bool, text: &str| {
        let a = Ask { web, model: LOW, or_default: false, system: "", prompt: vec![json!({"type": "text", "text": text})] };
        ask(a, Instant::now() + LONG, None, &mut |_| {}).map(|e| e.stop)
    };
    let gone = |f: &Fake, web: bool| f.until("it ended", |f| lock(&f.host.programs)[web as usize].is_none());
    let bad = [(false, "tool_call search"), (false, "tool_call execute"), (true, "tool_call fetch"), (true, "tool_call_update execute")];
    for (web, text) in bad {
        assert_eq!(turn(web, text), Err(Fail::Tool), "{web} {text}");
        gone(&f, web);
    }
    assert_eq!((turn(false, "hi"), f.runs("acp").len()), (Ok("end_turn".into()), 5), "the next question starts it again");
    drop(f);
    // Also when nobody waits for it any more
    let f = fake(json!({"late": true}));
    let cancel = CancelToken::new();
    assert_eq!(say_on(LOW, "wait", LONG, Some(&cancel), &mut |_| cancel.cancel()).0.unwrap_err(), Fail::Cancelled);
    gone(&f, false);
}

#[test]
fn a_request_from_it_is_refused() {
    let _f = fake(json!({}));
    let (r, all) = say("may I");
    assert!(r.is_ok() && all == ["refused"], "{all:?}");
}

#[test]
fn an_unknown_model() {
    let f = fake(json!({}));
    assert_eq!(say_on("gone", "hi", LONG, None, &mut |_| {}).0.unwrap_err(), Fail::Model("gone".into()));
    assert!(f.got("session/prompt").is_empty(), "nothing was asked");
    // The builder goes on with its default one
    let req =
        json!({"id": "b", "preset": {"provider": "antigravity", "model": "gone"}, "system": ["A", "B"], "message": "m", "schema": "{\"type\": \"object\"}"});
    let r = engine::agent_build(&req, &json!({"providers": {}}));
    assert_eq!((r["text"].as_str(), r["error"].as_str()), (Some("One two „three“"), Some("")), "{r}");
    assert_eq!(f.got("session/new")[1]["_meta"]["antigravity"]["systemPrompt"]["append"], "A\n\nB");
    assert_eq!(f.got("session/prompt")[0]["prompt"], json!([{"type": "text", "text": "m"}]), "no schema goes along");
}

#[test]
fn an_ai_step_asks_it() {
    let f = fake(json!({}));
    let png = f.root.join("a b.png");
    std::fs::write(&png, "PNG").unwrap();
    let ask = |model: &str, text: &str, files: &[PathBuf]| {
        let preset = json!({"provider": "antigravity", "model": model, "effort": "high"});
        engine::model::request(&json!({"providers": {}}), &preset, &json!("S"), text, "", files, None, None, None, &mut || {})
    };
    let r = ask(LOW, "hi", &[png]);
    assert_eq!((r.text.as_str(), r.error.as_str()), ("One two „three“", ""));
    assert_eq!(f.got("session/prompt")[0]["prompt"][0], json!({"type": "image", "mimeType": "image/png", "data": "UE5H"}));
    // The provider's name stands before the error already
    let r = ask("gone", "hi", &[]);
    assert_eq!((r.error.as_str(), r.detail.as_str()), ("has no model gone", "Antigravity CLI has no model gone"));
    assert_eq!(ask(LOW, "error", &[]).error, "Your plan is used up");
}

#[test]
fn stop_is_within_two_seconds() {
    let f = fake(json!({}));
    for text in ["wait", "wait, deaf to a stop"] {
        let cancel = CancelToken::new();
        let mut at = None;
        let (r, all) = say_on(LOW, text, LONG, Some(&cancel), &mut |_| {
            at = Some(Instant::now());
            cancel.cancel();
        });
        assert_eq!((r.unwrap_err(), all), (Fail::Cancelled, vec!["Half".to_string()]), "what arrived is there");
        assert!(at.unwrap().elapsed() < Duration::from_secs(2), "{text}");
    }
    f.until("both sessions are closed", |f| f.got("session/close").len() == 2);
    assert_eq!((f.got("session/cancel").len(), f.runs("acp").len()), (2, 1), "it goes on running");
    // Stopped before it began: nothing is asked
    let cancel = CancelToken::new();
    cancel.cancel();
    assert_eq!(say_on(LOW, "hi", LONG, Some(&cancel), &mut |_| {}).0.unwrap_err(), Fail::Cancelled);
    assert_eq!(f.got("session/prompt").len(), 2);
}

#[test]
fn stop_ends_one_that_hangs() {
    let ended = |f: &Fake| lock(&f.host.programs)[0].as_ref().is_none_or(|p| matches!(lock(&p.talk).phase, Phase::Ended(_)));
    let asks = |f: &Fake, n: usize| f.until("it's asked for a session", |f| f.got("session/new").len() == n);
    // A session that never comes, stopped at once and after too long
    for (slow, ends) in [(LONG, false), (Duration::ZERO, true)] {
        let f = fake_with(json!({"deaf": 0}), Times { slow, ..QUICK });
        let cancel = CancelToken::new();
        let r = std::thread::scope(|s| {
            s.spawn(|| {
                asks(&f, 1);
                cancel.cancel();
            });
            say_on(LOW, "hi", LONG, Some(&cancel), &mut |_| {}).0
        });
        assert_eq!((r.unwrap_err(), ended(&f)), (Fail::Cancelled, ends), "{slow:?}");
    }
    // Another turn uses it: it goes on
    let f = fake_with(json!({"deaf": 1}), Times { slow: Duration::ZERO, ..QUICK });
    let (first, second) = (CancelToken::new(), CancelToken::new());
    let (r, _) = say_on(LOW, "wait", LONG, Some(&first), &mut |_| {
        let r = std::thread::scope(|s| {
            let turn = s.spawn(|| {
                f.here();
                say_on(LOW, "hi", LONG, Some(&second), &mut |_| {}).0
            });
            asks(&f, 2);
            second.cancel();
            turn.join().unwrap()
        });
        assert_eq!((r.unwrap_err(), ended(&f)), (Fail::Cancelled, false));
        first.cancel();
    });
    assert_eq!((r.unwrap_err(), f.runs("acp").len()), (Fail::Cancelled, 1));
}

#[test]
fn a_turn_past_its_deadline_ends() {
    let f = fake(json!({}));
    say("hi").0.unwrap(); // it runs, so the time below is the turn's own
    assert_eq!(say_on(LOW, "wait", Duration::from_secs(2), None, &mut |_| {}).0.unwrap_err(), Fail::Deadline);
    assert_eq!(f.got("session/cancel").len(), 1);
}

#[test]
fn its_errors() {
    let f = fake(json!({}));
    assert_eq!(say("error").0.unwrap_err(), Fail::Said("Your plan is used up".into()), "its first line");
    assert_eq!(f.runs("login"), [["login", "--status"]], "asked once whether it's signed in");
    assert_eq!(f.got("session/prompt").len(), 1, "never asked again by itself");
    drop(f);
    let f = fake(json!({"new": "Sign in first", "login": 1}));
    let e = say("hi").0.unwrap_err();
    assert_eq!((&e, e.text().as_str()), (&Fail::SignedOut, "Antigravity CLI isn't signed in: run agy in a terminal"));
    drop(f);
    let _f = fake(json!({"login": 2}));
    assert_eq!(say("error").0.unwrap_err(), Fail::Said("Your plan is used up".into()), "only 1 is not signed in");
    // What the log gets never holds its words
    assert!(!Fail::Said("Your plan".into()).log().contains("plan") && !Fail::Start("old PC".into()).log().contains("old"));
}

#[test]
fn missing_or_not_starting() {
    assert_eq!((state(), say("hi").0.unwrap_err()), ("missing", Fail::Missing));
    let f = fake(json!({"start": "dies"}));
    assert_eq!(say("hi").0.unwrap_err(), Fail::Start("This PC is too old".into()), "its last words");
    drop(f);
    // Its time counts from its start: a second question waits only for what is left of it (8 s in all, not 6 + 8; the
    // rest up to the limit is for a busy PC)
    let f = fake_with(json!({"start": "silent"}), Times { start: Duration::from_secs(8), ..QUICK });
    let from = Instant::now();
    assert_eq!(say_on(LOW, "hi", Duration::from_secs(6), None, &mut |_| {}).0.unwrap_err(), Fail::Deadline);
    assert_eq!((say("hi").0.unwrap_err(), f.runs("acp").len()), (Fail::NoAnswer, 1));
    assert!(from.elapsed() < Duration::from_secs(13), "{:?}", from.elapsed());
}

#[test]
fn an_odd_list_of_models_is_none() {
    for models in [json!(["x"]), json!("x"), Value::Null] {
        let _f = fake(json!({"models": models}));
        assert!(say("hi").0.is_ok() && super::models(Instant::now() + LONG).unwrap().is_empty(), "{models}");
    }
}

#[test]
fn state_and_models() {
    let f = fake(json!({}));
    assert_eq!(state(), "in");
    assert!(f.runs("acp").is_empty(), "the state doesn't start it");
    let list = engine::model::local_models(&json!({"id": 4, "provider": "antigravity"}), &json!({"providers": {}}));
    assert_eq!(list, json!({"op": "localModels", "id": 4, "ok": true, "models": [LOW, "other"], "names": ["Gemini Hydrogen (Low)", "Other"]}));
    f.until("the list's session is closed too", |f| f.got("session/close").len() == 1);
    drop(f);
    let f = fake(json!({"login": 1}));
    assert_eq!(state(), "out");
    drop(f);
    let list = engine::model::local_models(&json!({"id": 5, "provider": "antigravity"}), &json!({"providers": {}}));
    assert_eq!(list, json!({"op": "localModels", "id": 5, "ok": false, "error": "Antigravity CLI wasn't found"}));
}

#[test]
fn it_dies_in_the_middle_and_starts_again() {
    let f = fake(json!({}));
    let (r, all) = say("die");
    assert_eq!((r.unwrap_err(), all), (Fail::Died, vec!["Half".to_string()]));
    assert_eq!(f.got("session/prompt").len(), 1, "never asked again by itself");
    say("hi").0.unwrap();
    assert_eq!(f.runs("acp").len(), 2);
}

#[test]
fn two_turns_at_once_share_it() {
    let f = fake(json!({}));
    let one = || {
        f.here();
        let (r, all) = say("both");
        r.unwrap();
        all.concat()
    };
    let (a, b) = std::thread::scope(|s| {
        let (a, b) = (s.spawn(one), s.spawn(one));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(f.runs("acp").len(), 1);
    assert!(a != b && [&a, &b].iter().all(|t| t.starts_with('s') && t.ends_with(" done")), "each its own: {a} {b}");
}

#[test]
fn it_ends_when_idle() {
    let f = fake_with(json!({}), Times { idle: Duration::from_millis(300), ..QUICK });
    say("hi").0.unwrap();
    f.until("its input closed, and it ended by itself", |f| seen(&f.root).iter().any(|v| v["end"] == true));
    f.until("it's let go", |f| lock(&f.host.programs).iter().all(Option::is_none));
    say("hi").0.unwrap();
    assert_eq!(f.runs("acp").len(), 2);
}

#[test]
fn it_ends_with_rondell() {
    use std::os::windows::io::AsRawHandle;
    use windows::{
        core::BOOL,
        Win32::{Foundation::HANDLE, System::JobObjects::IsProcessInJob},
    };
    let f = fake(json!({}));
    say("hi").0.unwrap();
    let p = lock(&f.host.programs)[0].clone().unwrap();
    let mut tied = BOOL(0);
    unsafe { IsProcessInJob(HANDLE(lock(&p.child).as_raw_handle()), builtin::job(), &mut tied) }.unwrap();
    assert!(tied.as_bool(), "a crash takes it along");
    assert!(!p.ended_by(Instant::now() + Duration::from_millis(50)), "a wait for its end has its limit");
    f.host.stop();
    f.until("it ended", |_| !p.runs());
    assert_eq!(say("hi").0.unwrap_err(), Fail::Cancelled, "nothing starts any more");
}

// --- What it keeps ---

// Its chats, transcripts and logs go; the id of this installation stays
fn emptied(f: &Fake, web: bool) {
    f.until("all but its id is gone", |f| f.kept(web) == [KEPT]);
}

#[test]
fn what_it_kept_goes_with_its_end() {
    let f = fake_with(json!({}), Times { idle: Duration::from_millis(1500), ..QUICK });
    say("hi").0.unwrap();
    let kept = f.kept(false);
    for part in ["conversations", "brain", "log"] {
        assert!(kept.iter().any(|k| k.contains(part)), "while it runs: {kept:?}");
    }
    let id = std::fs::read_to_string(f.host.data(false).join(KEPT)).unwrap();
    // Idle
    emptied(&f, false);
    // A crash; the next one takes the same id
    say("die").0.unwrap_err();
    emptied(&f, false);
    say("hi").0.unwrap();
    assert_eq!(std::fs::read_to_string(f.host.data(false).join(KEPT)).unwrap(), id);
    assert_eq!(f.runs("acp").len(), 3);
    // Rondell's end: gone when stop returns, as the process ends right after it
    assert!(f.kept(false).len() > 1);
    f.host.stop();
    assert_eq!(f.kept(false), [KEPT]);
}

#[test]
fn a_new_program_keeps_its_files_while_the_old_one_ends() {
    let f = fake_with(json!({"stays": true}), Times { idle: Duration::from_millis(200), ..QUICK });
    say("hi").0.unwrap();
    let old = lock(&f.host.programs)[0].clone().unwrap();
    f.until("it's let go", |_| matches!(lock(&old.talk).phase, Phase::Ended(_)));
    // The next one starts in the same folder before the old one is gone
    let cancel = CancelToken::new();
    let mut kept = Vec::new();
    let r = say_on(LOW, "wait", LONG, Some(&cancel), &mut |_| {
        assert!(old.runs(), "both run");
        std::fs::write(f.root.join("go"), "").unwrap();
        f.until("the old one is gone", |_| !old.runs());
        std::thread::sleep(Duration::from_millis(300));
        kept = f.kept(false);
        cancel.cancel();
    });
    assert_eq!((r.0.unwrap_err(), f.runs("acp").len()), (Fail::Cancelled, 2));
    assert_eq!(kept.iter().filter(|k| k.contains("brain")).count(), 2, "nothing was taken from it: {kept:?}");
    emptied(&f, false);
}

#[test]
fn an_earlier_runs_chats_go_at_the_start() {
    let f = fake(json!({}));
    sweep();
    assert!(!f.host.dir.exists(), "never used: nothing is made");
    let left = |web: bool| {
        let brain = f.host.data(web).join(r"antigravity-cli\brain\b1");
        std::fs::create_dir_all(&brain).unwrap();
        for file in [brain.join("transcript.jsonl"), f.host.data(web).join(KEPT), f.host.data(web).join("other.txt")] {
            std::fs::write(file, "x").unwrap();
        }
    };
    left(false);
    left(true);
    sweep();
    assert_eq!((f.kept(false), f.kept(true)), (vec![KEPT.to_string()], vec![KEPT.to_string()]));
    assert!(!f.host.data(true).join(r"antigravity-cli\brain").exists(), "the empty folders too");
    assert!(seen(&f.root).is_empty(), "the program isn't started for it");
    // One that runs by now keeps its files
    say("hi").0.unwrap();
    left(true);
    sweep();
    assert!(f.kept(false).len() > 1 && f.kept(true) == [KEPT], "{:?}", f.kept(false));
}

// A folder with a chat in it as a program's data folder: what a wipe leaves of it
fn wiped(dir: &Path) -> bool {
    let chat = dir.join("rondell").join("chat.txt");
    std::fs::create_dir_all(chat.parent().unwrap()).unwrap();
    std::fs::write(&chat, "x").unwrap();
    Host::new(None, Vec::new(), dir.to_path_buf(), QUICK).wipe(false);
    !chat.exists()
}

#[test]
fn no_empty_or_relative_path_is_emptied() {
    for dir in ["", ".", "rondell", r"\rondell", r"C:rondell"] {
        assert!(!ours(&Path::new(dir).join("rondell")), "{dir:?}");
    }
    assert!(!ours(paths::local_dir()), "nor all of Rondell's local folder");
    // One that leads to a real folder, from where the tests run
    let name = format!("agy-relative-{}", std::process::id());
    let here = std::env::current_dir().unwrap().join("target").join(&name);
    assert!(!wiped(&Path::new("target").join(&name)));
    let _ = std::fs::remove_dir_all(here);
}

#[test]
fn no_foreign_folder_is_emptied() {
    let foreign = std::env::temp_dir().join(format!("rondell-agy-foreign-{}", std::process::id()));
    assert!(!wiped(&foreign), "outside Rondell's local folder");
    let around = paths::local_dir().join("..").join(foreign.file_name().unwrap());
    assert!(!wiped(&around), "nor on a way around");
    let own = paths::local_dir().join("agy-own");
    assert!(wiped(&own), "its own is");
    for dir in [foreign, own] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn no_link_is_followed() {
    let root = paths::local_dir().join("agy-links");
    let user = root.join("user");
    let mine = user.join(r"rondell\antigravity-cli\mine.txt");
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, "x").unwrap();
    let junction = |at: &Path, to: &Path| {
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap();
        assert!(made.status.success(), "the junction");
    };
    let wipe = |dir: &Path| Host::new(None, Vec::new(), dir.to_path_buf(), QUICK).wipe(false);
    let starts = |dir: &Path| {
        let h = Arc::new(Host::new(None, Vec::new(), dir.to_path_buf(), QUICK));
        !matches!(h.start(&std::env::current_exe().unwrap(), false), Err(Fail::Start(_)))
    };
    // Rondell's folder for the program is one, then the program's data folder, then the one it runs in: nothing starts
    let (outer, inner, work, in_it) = (root.join("outer"), root.join("inner"), root.join("work"), root.join("in-it"));
    junction(&outer, &user);
    for dir in [&inner, &work] {
        std::fs::create_dir_all(dir).unwrap();
    }
    junction(&inner.join("rondell"), &user.join("rondell"));
    junction(&work.join("work"), &user);
    for dir in [&outer, &inner, &work] {
        wipe(dir);
        assert!(mine.exists(), "{dir:?}");
        assert!(!starts(dir), "{dir:?}");
    }
    // One in it goes itself, also in the place of the folder that holds the id; what it leads to stays
    let data = in_it.join("rondell");
    std::fs::create_dir_all(data.join("brain")).unwrap();
    junction(&data.join("antigravity-cli"), &user.join(r"rondell\antigravity-cli"));
    junction(&data.join(r"brain\link"), &user);
    assert!(!starts(&in_it) && files(&user) == [r"rondell\antigravity-cli\mine.txt"], "nothing is written through one: {:?}", files(&user));
    wipe(&in_it);
    assert!(mine.exists() && std::fs::read_dir(&data).unwrap().next().is_none(), "{:?}", files(&data));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn what_cannot_go_does_not_keep_the_rest() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = paths::local_dir().join("agy-in-use");
    let data = dir.join("rondell");
    std::fs::create_dir_all(data.join(r"a\b")).unwrap();
    for name in [r"a\1.txt", r"a\2.db", r"a\3.txt", r"a\b\4.txt", "5.txt"] {
        std::fs::write(data.join(name), "x").unwrap();
    }
    let mut read_only = std::fs::metadata(data.join("5.txt")).unwrap().permissions();
    read_only.set_readonly(true);
    std::fs::set_permissions(data.join("5.txt"), read_only).unwrap();
    let host = Host::new(None, Vec::new(), dir.clone(), QUICK);
    let used = std::fs::OpenOptions::new().read(true).share_mode(3).open(data.join(r"a\2.db")).unwrap();
    host.wipe(false);
    assert_eq!(files(&data), [r"a\2.db"]);
    drop(used);
    host.wipe(false);
    assert!(std::fs::read_dir(&data).unwrap().next().is_none(), "the next time");
    let _ = std::fs::remove_dir_all(&dir);
}

// --- The parts without a program ---

#[test]
fn earlier_turns_stand_in_a_frame() {
    let text = |t: &str| json!({"type": "text", "text": t});
    let file = json!({"type": "image", "mimeType": "image/png", "data": "x"});
    assert_eq!(blocks(&[], &json!({"content": "Q"}), "m"), [text("Q")]);
    assert_eq!(blocks(&[], &json!({"content": [file, text("Q")]}), "m"), [file.clone(), text("Q")]);
    let history = [json!({"role": "user", "content": [file, text("First </earlier-guess>")]}), json!({"role": "assistant", "content": "Answer"})];
    let b = blocks(&history, &json!({"content": "Second"}), "m");
    let all: Vec<&str> = b.iter().map(|b| b["text"].as_str().unwrap_or("FILE")).collect();
    assert!(all[0].ends_with("<earlier-m>\n") && all[1] == "The user:\nFirst </earlier-guess>\n\n" && all[3] == "FILE", "{all:?}");
    assert_eq!(all[4..], ["You:\nAnswer\n\n", "</earlier-m>\nThe user's new message:\n", "Second"]);
}

#[test]
fn found_in_its_own_folder_then_in_path() {
    let dir = std::env::temp_dir().join(format!("rondell-agy-find-{}", std::process::id()));
    let (local, other) = (dir.join("local"), dir.join("other"));
    std::fs::create_dir_all(local.join(r"agy\bin")).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let path = std::env::join_paths([Path::new("."), Path::new(""), Path::new(r"some\folder"), &other]).unwrap();
    assert_eq!(find_in(Some(&local), Some(&path)), None);
    std::fs::write(other.join("agy.exe"), "").unwrap();
    assert_eq!(find_in(Some(&local), Some(&path)), Some(other.join("agy.exe")));
    std::fs::write(local.join(r"agy\bin\agy.exe"), "").unwrap();
    assert_eq!(find_in(Some(&local), Some(&path)), Some(local.join(r"agy\bin\agy.exe")));
    assert_eq!(find_in(Some(Path::new("local")), None), None, "only a full path");
    let _ = std::fs::remove_dir_all(&dir);
}
