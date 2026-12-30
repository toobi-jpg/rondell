// Jev, TypeSafe's answers: a ring rule's yes/no check (when: "jev"), the call and Ask AI's questions (ask_ai). Only Jev
// answers: a rule that still names a model ("Check with") is refused (ask).
//
// A check is a flow: blocks run in order; an "ask" block ends its list, and the lane its answer picks carries on. start /
// answer return Step::Ask (the request body and the state to answer with) while Jev is needed, then Step::Done. Request
// bodies are ASCII JSON in a fixed key order.
use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use super::{CancelToken, Press};
use crate::http;

pub const ENDPOINT: &str = "https://api.typesafe.ai/v1/systemone";
const MODEL: &str = "jev-latest";
// A call's whole budget, retries included
pub const BUDGET: Duration = Duration::from_secs(15);
// A request with a picture or a Find: Box questions need Jev 1.14, and a picture takes longer to send and read
const BOX_MODEL: &str = "jev-1.14.0";
pub const BOX_BUDGET: Duration = Duration::from_secs(30);

// --- The flow ---

// JavaScript's truthiness, for values read from settings and replies
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

// `v || default` for a value used as a number (a numeric string counts, as JavaScript would compare it)
fn num_or(v: &Value, default: f64) -> f64 {
    if !truthy(v) {
        return default;
    }
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(default)
}

// `v || default` for a value kept as it is
fn or(v: &Value, default: Value) -> Value {
    if truthy(v) {
        v.clone()
    } else {
        default
    }
}

// String(v) for a value used as an object key or shown as text
fn key_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

// Math.round(p * 100) + "%"
fn pct(p: f64) -> String {
    format!("{}%", js_round(p * 100.0))
}

// Math.round: halves go up, and -0 prints as 0
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor() + 0.0
}

// A ring rule that asks Jev, as an ask block
fn ask_node(o: &Value, lanes: Value) -> Value {
    let mut n = json!({
        "type": "ask", "kind": "noul", "about": "selection",
        "question": or(&o["question"], "".into()), "sure": or(&o["sure"], 0.8.into()), "unsure": "no", "lanes": lanes,
    });
    if truthy(&o["criteria"]) {
        n["criteria"] = o["criteria"].clone();
    }
    // "Check with" a model on this PC, from before only Jev answered: ask refuses it
    if o["model"].as_str().is_some_and(|m| !m.is_empty()) {
        n["model"] = o["model"].clone();
    }
    n
}

fn local_model(o: &Value) -> Option<&str> {
    o["model"].as_str().filter(|m| !m.is_empty())
}

// A ring rule's flow: yes opens its ring
pub fn rule_check(rule: &Value) -> Vec<Value> {
    vec![ask_node(rule, json!({"yes": [{"type": "ring", "ring": rule["ring"]}], "no": []}))]
}

// A check on its way: where it is in its flow and what it has found so far
#[derive(Clone, Debug)]
pub struct State {
    selection: String,
    prompt: String,
    nodes: Vec<Value>,
    i: usize,
    pending: Option<Value>,
    actions: Vec<Value>,
    vars: Map<String, Value>,
    last: Option<Value>,
}

#[derive(Debug)]
pub enum Step {
    Ask { body: String, state: State, actions: Vec<Value> }, // actions: shown before this ask
    Done(Done),
}

// end: "continue", "stop", "ring", "pill"; vars: decision, confidence; answer: the last read (null: none)
#[derive(Debug, Default)]
#[cfg_attr(not(test), allow(dead_code))] // a rule needs only its end; the tests read the rest
pub struct Done {
    pub end: String,
    pub actions: Vec<Value>,
    pub vars: Map<String, Value>,
    pub answer: Option<Value>,
    pub ring: Option<Value>,
    pub pill: Option<Value>,
}

pub fn start(flow: Vec<Value>, selection: &str, prompt: &str) -> Step {
    walk(State { selection: selection.into(), prompt: prompt.into(), nodes: flow, i: 0, pending: None, actions: Vec::new(), vars: Map::new(), last: None })
}

// Jev's reply (status 0: no reply) to the request that came with this state
pub fn answer(mut st: State, text: &str, status: u16) -> Step {
    let node = st.pending.take().unwrap_or(Value::Null);
    let r: Value = if status == 200 { serde_json::from_str(text).unwrap_or(Value::Null) } else { Value::Null };
    let answers = r.get("answers").filter(|a| truthy(a));
    let Some(answers) = answers else {
        st.actions.push(json!({"type": "error", "text": error_text(text, status)}));
        return done(st, "continue", None);
    };
    let read = read(&node, answers);
    st.vars.insert("decision".into(), read["text"].clone());
    st.vars.insert("confidence".into(), read["pct"].clone());
    let lane = key_of(&read["lane"]);
    st.nodes = node["lanes"].get(&lane).and_then(Value::as_array).cloned().unwrap_or_default();
    st.i = 0;
    let stop = read["lane"] == "stop";
    st.last = Some(read);
    if stop {
        return done(st, "stop", None);
    }
    walk(st)
}

fn walk(mut st: State) -> Step {
    while st.i < st.nodes.len() {
        let n = st.nodes[st.i].clone();
        st.i += 1;
        let kind = n["type"].as_str().unwrap_or("").to_string();
        match kind.as_str() {
            "ask" => {
                let body = body(&n, &st.selection, &st.prompt);
                st.pending = Some(n);
                let actions = std::mem::take(&mut st.actions);
                return Step::Ask { body: ascii(&body), state: st, actions };
            }
            "show" => {
                let shown = shown(&st, &kind);
                st.actions.push(shown);
            }
            _ => return done(st, &kind, Some(&n)),
        }
    }
    done(st, "continue", None)
}

fn done(st: State, end: &str, node: Option<&Value>) -> Step {
    let pick = |k: &str| node.map(|n| &n[k]).filter(|v| truthy(v)).cloned();
    Step::Done(Done { end: end.into(), actions: st.actions, vars: st.vars, answer: st.last, ring: pick("ring"), pill: pick("pill") })
}

fn shown(st: &State, kind: &str) -> Value {
    let empty = json!({"text": "", "pct": "", "tone": ""});
    let r = st.last.as_ref().unwrap_or(&empty);
    let mut a = json!({"type": kind, "question": or(&r["question"], "".into()), "text": r["text"], "pct": r["pct"], "tone": r["tone"]});
    // a model answered, not Jev: its name goes with the answer
    if truthy(&r["by"]) {
        a["by"] = r["by"].clone();
    }
    a
}

// The text Jev looks at: as JSON text
fn state_json(about: &Value, sel: &str, typed: &str) -> String {
    let pick = |a: &str, b: &str| js_str(if a.is_empty() { b } else { a });
    if about == "prompt" {
        return pick(typed, sel);
    }
    if about == "both" && !sel.is_empty() && !typed.is_empty() {
        return obj(&[("selected_text", js_str(sel)), ("typed_text", js_str(typed))]);
    }
    pick(sel, typed)
}

// An ask block's request
fn body(node: &Value, sel: &str, typed: &str) -> String {
    let kind = or(&node["kind"], "noul".into());
    let mut q = vec![("type", kind.to_string()), ("instructions", or(&node["question"], "".into()).to_string())];
    if kind == "noul" {
        let c = &node["criteria"];
        if truthy(&c["true"]) || truthy(&c["false"]) {
            let mut fields = Vec::new();
            for k in ["true", "false"] {
                if truthy(&c[k]) {
                    fields.push((k, c[k].to_string()));
                }
            }
            q.push(("criteria", obj(&fields)));
        }
    } else if kind == "choice" {
        let options = node["options"].as_array().cloned().unwrap_or_default();
        let labels: Vec<String> = options.iter().map(|o| key_of(&o["label"])).collect();
        let mut fields: Vec<(&str, String)> = Vec::new();
        for (o, label) in options.iter().zip(&labels) {
            let desc = or(&o["desc"], Value::Null).to_string();
            // A label given twice keeps its first place and its last description, as a JavaScript object does
            match fields.iter_mut().find(|(k, _)| *k == label.as_str()) {
                Some(f) => f.1 = desc,
                None => fields.push((label.as_str(), desc)),
            }
        }
        q.push(("criteria", obj(&fields)));
    } else {
        q.push(("criteria", Value::Array(node["levels"].as_array().cloned().unwrap_or_default()).to_string()));
    }
    obj(&[("model", js_str(MODEL)), ("state", state_json(&node["about"], sel, typed)), ("questions", obj(&[("q", obj(&q))]))])
}

// An object as JSON text, fields in this order (values are JSON text already)
fn obj(fields: &[(&str, String)]) -> String {
    let inner: Vec<String> = fields.iter().map(|(k, v)| format!("{}:{v}", js_str(k))).collect();
    format!("{{{}}}", inner.join(","))
}

fn js_str(s: &str) -> String {
    Value::from(s).to_string()
}

// Every character from U+007F as \uXXXX (UTF-16 units, so a surrogate pair is two): the request body is ASCII
fn ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if (c as u32) < 0x7f {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{:04x}", u));
            }
        }
    }
    out
}

// An ask block's answer
fn read(node: &Value, answers: &Value) -> Value {
    let empty = json!({});
    let a = answers.get("q").filter(|a| truthy(a)).unwrap_or(&empty);
    let sure = num_or(&node["sure"], 0.8);
    let kind = or(&node["kind"], "noul".into());
    let mut out = if kind == "noul" {
        let p = num_or(&a["noul"], 0.0);
        if p >= 0.5 {
            json!({"lane": "yes", "text": "Yes", "tone": "yes", "p": p})
        } else {
            json!({"lane": "no", "text": "No", "tone": "no", "p": 1.0 - p})
        }
    } else if kind == "choice" {
        let top = a["probabilities"].get(key_of(&a["choice"]));
        let p = match top {
            Some(t) => t.as_f64().unwrap_or(0.0),
            None => num_or(&a["confidence"], 0.0),
        };
        json!({"lane": a["choice"], "text": a["choice"], "tone": "", "p": p})
    } else {
        let levels = node["levels"].as_array().map_or(0, Vec::len) as f64;
        let cut = match node.get("cut") {
            Some(c) => c.as_f64().unwrap_or(0.0),
            None => ((levels - 1.0) / 2.0).ceil(),
        };
        let p = num_or(&a["confidence"], 0.0);
        let score = num_or(&a["score"], 0.0);
        let text = format!("{} / {}", js_round(score * 10.0) / 10.0 + 0.0, levels - 1.0);
        json!({"lane": if score >= cut { "high" } else { "low" }, "text": text, "tone": "", "p": p})
    };
    let p = out["p"].as_f64().unwrap_or(0.0);
    out["pct"] = pct(p).into();
    out["question"] = or(&node["question"], "".into());
    if truthy(&node["by"]) {
        out["by"] = node["by"].clone();
    }
    if p < sure {
        out["unsure"] = true.into();
        out["text"] = "Not sure".into();
        out["tone"] = "".into();
        out["lane"] = or(&node["unsure"], "stop".into());
    }
    out
}

// Try it's decision for an Ask AI step's one yes/no answer `a` (read's), the start of its line: "No, Jev is 91% sure",
// "Not sure"
pub fn try_line(a: &Value) -> String {
    if truthy(&a["unsure"]) {
        return "Not sure".into();
    }
    let (text, pct) = (a["text"].as_str().unwrap_or(""), a["pct"].as_str().unwrap_or(""));
    let by = a["by"].as_str().filter(|b| !b.is_empty()).unwrap_or("Jev");
    format!("{text}, {by} is {pct} sure")
}

// An Ask AI step's one yes/no answer (`p`: its probability of yes) as a Check reads it (read): "Yes" / "No", or "Not sure"
// below `sure` (0-1), going the no way
pub fn yes_no(p: f64, sure: f64) -> Value {
    // read takes a missing or 0 sure as 0.8, as a Check's
    let node = json!({"sure": sure.max(f64::MIN_POSITIVE), "unsure": "no"});
    read(&node, &json!({"q": {"noul": p}}))
}

// The error Jev sent ({detail: string | [{msg}]}), else its HTTP status
fn error_text(text: &str, status: u16) -> String {
    let fallback = || if status != 0 { format!("Jev: HTTP {status}") } else { "Jev couldn't be reached".into() };
    let Ok(r) = serde_json::from_str::<Value>(text) else { return fallback() };
    let d = &r["detail"];
    let said = match d {
        Value::String(s) => Value::from(s.as_str()),
        Value::Array(a) => match a.first() {
            Some(first) if !first.is_null() => first.get("msg").cloned().unwrap_or(Value::Null),
            _ => return fallback(),
        },
        Value::Object(o) => match o.get("0") {
            Some(first) if !first.is_null() => first.get("msg").cloned().unwrap_or(Value::Null),
            _ => return fallback(),
        },
        _ => return fallback(),
    };
    if truthy(&said) {
        let s = match &said {
            Value::String(s) => s.clone(),
            Value::Object(_) => "[object Object]".into(),
            other => other.to_string(),
        };
        format!("Jev: {s}")
    } else {
        format!("Jev: HTTP {status}")
    }
}

// --- Calls ---

// The Jev key, and why there's none: the typesafe provider's key when it's set up in Settings, else the
// TYPESAFE_API_KEY environment variable
pub fn key(settings: &Value) -> (String, String) {
    if truthy(&settings["providers"]["typesafe"]) {
        return super::provider::provider_key(settings, "typesafe");
    }
    (crate::settings::env_value("TYPESAFE_API_KEY"), "TYPESAFE_API_KEY not set".into())
}

// How long to wait before attempt `attempt + 1` (1-based attempt that got `status`), None: don't.
// 1 s, then 3 s, or a numeric retry-after (0: at once); only if it leaves 2 s before the deadline.
pub fn retry_pause(status: u16, attempt: u32, retry_after: Option<f64>, left: Duration) -> Option<Duration> {
    if attempt >= 3 || !matches!(status, 408 | 429 | 500 | 502 | 503 | 504 | 529) {
        return None;
    }
    let ms = match retry_after {
        Some(s) if s.is_finite() => (s * 1000.0).round().max(0.0) as u64,
        _ if attempt == 1 => 1000,
        _ => 3000,
    };
    let pause = Duration::from_millis(ms);
    (pause + Duration::from_secs(2) < left).then_some(pause)
}

pub fn retry_after(res: &http::Response) -> Option<f64> {
    res.header("retry-after").and_then(|v| v.trim().parse::<f64>().ok())
}

// One request to Jev, retried on 429 / 5xx within the deadline. (0, ""): no reply (a network error,
// the deadline, a stop).
pub fn post(body: &str, key: &str, deadline: Instant, cancel: Option<&CancelToken>) -> (u16, String) {
    post_to(ENDPOINT, body, key, false, deadline, cancel)
}

// images: the request has an image or a Box question, which TypeSafe takes only with its images header
fn post_to(url: &str, body: &str, key: &str, images: bool, deadline: Instant, cancel: Option<&CancelToken>) -> (u16, String) {
    let auth = format!("Bearer {key}");
    let mut headers = vec![("Authorization", auth.as_str()), ("content-type", "application/json")];
    if images {
        headers.push(("TypeSafe-Danger-Zone-Images", "true"));
    }
    for attempt in 1..=3 {
        let wait = deadline.saturating_duration_since(Instant::now()).max(Duration::from_secs(1)).as_millis() as u32;
        let req = http::Request {
            method: "POST",
            url,
            headers: &headers,
            body: body.as_bytes(),
            timeouts: http::Timeouts { resolve: 3000, connect: 3000, send: wait, receive: wait },
            deadline: Some(deadline),
            cancel,
            max_body: http::MAX_BODY,
        };
        let res = match http::send(&req, None) {
            Ok(r) => r,
            Err(_) => return (0, String::new()),
        };
        let pause = retry_pause(res.status, attempt, retry_after(&res), deadline.saturating_duration_since(Instant::now()));
        let Some(pause) = pause else { return (res.status, res.text()) };
        let slept = match cancel {
            Some(c) => c.sleep(pause),
            None => {
                std::thread::sleep(pause);
                true
            }
        };
        if !slept {
            return (0, String::new());
        }
    }
    (0, String::new())
}

// The reply without a key: what the key lacks, as Jev's own error
fn no_key(why: &str) -> (u16, String) {
    (401, json!({"detail": why}).to_string())
}

// The checks' one answer to a yes/no question that names a model: none, only Jev answers questions now
pub const ONLY_JEV: &str = "Only Jev answers yes/no checks: pick Jev";

// An ask block's answer: Jev's. A block that names a model (a ring rule's "Check with" a model on this PC, from before
// only Jev answered) is an error, like Jev's: neither lane runs, and its text never goes to Jev instead.
fn ask(mut st: State, body: &str, key: &(String, String), deadline: Instant, cancel: Option<&CancelToken>) -> Step {
    let node = st.pending.clone().unwrap_or(Value::Null);
    if local_model(&node).is_some() {
        st.pending = None;
        st.actions.push(json!({"type": "error", "text": ONLY_JEV}));
        return done(st, "continue", None);
    }
    let (status, text) = if key.0.is_empty() { no_key(&key.1) } else { post(body, &key.0, deadline, cancel) };
    answer(st, &text, status)
}

// Runs a check to its end: every action goes to `show` (true: it showed something), each ask is one
// call to Jev within `deadline`. Returns the end and whether anything was shown.
pub fn run_check(
    flow: Vec<Value>,
    selection: &str,
    prompt: &str,
    settings: &Value,
    deadline: Instant,
    cancel: Option<&CancelToken>,
    show: &mut dyn FnMut(&Value) -> bool,
) -> (Done, bool) {
    let key = key(settings);
    let mut res = start(flow, selection, prompt);
    let mut shown = false;
    loop {
        match res {
            Step::Done(d) => {
                for a in &d.actions {
                    shown = show(a) || shown;
                }
                return (d, shown);
            }
            Step::Ask { body, state, actions } => {
                for a in &actions {
                    shown = show(a) || shown;
                }
                res = ask(state, &body, &key, deadline, cancel);
            }
        }
    }
}

// A rule with `when: "jev"`: does the press match? Err: Jev's error (the rule doesn't match; the caller
// shows it)
pub fn rule_matches(rule: &Value, press: &Press, settings: &Value, cancel: &CancelToken) -> Result<bool, String> {
    let mut error = None;
    let mut show = |a: &Value| {
        if a["type"] == "error" {
            error = a["text"].as_str().map(String::from);
        }
        false
    };
    let deadline = Instant::now() + BUDGET;
    let (done, _) = run_check(rule_check(rule), &press.selection, "", settings, deadline, Some(cancel), &mut show);
    match error {
        Some(e) => Err(e),
        None => Ok(done.end == "ring"),
    }
}

// Where a Find question's answer is in the picture (Find on screen's)
#[derive(Debug, PartialEq)]
pub struct Found {
    pub edges: [f64; 4], // top, bottom, left, right: fractions of the picture from its top left
    pub confidence: f64, // the box's
}

impl Found {
    // The box as the step's {box}, in Jev's own terms (Render element reads it: pure::box_value)
    pub fn var(&self) -> String {
        let [top, bottom, left, right] = self.edges;
        json!({"top": top, "bottom": bottom, "left": left, "right": right, "confidence": self.confidence}).to_string()
    }
}

// --- Ask AI: many questions about one text or picture in one request (docs/jev-and-find-on-screen.md) ---

// A picture as Jev takes it: a PNG or JPEG within its limits (screen::fit_picture makes one)
pub struct Picture {
    pub bytes: Vec<u8>,
    pub format: Format,
}

#[derive(Clone, Copy)]
pub enum Format {
    Jpeg,
    #[allow(dead_code)] // the step sends fit_picture's JPEGs; the request takes a PNG as it is
    Png,
}

impl Format {
    fn name(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
        }
    }
}

// What the step looks at: the request's state, sent once. Fields: several texts as one object, each by its name
// ("typed_text", "selected_text", "s2_answer"), which the wordings can name in backticks
pub enum Input {
    Text(String),
    Fields(Vec<(String, String)>),
    Picture(Picture),
}

pub struct Choice {
    pub name: String,
    pub description: Option<String>,
}

pub enum Kind {
    YesNo { yes_means: Option<String>, no_means: Option<String> },
    SortInto(Vec<Choice>),
    Rate(Vec<String>), // its levels, lowest first
    Find,
}

// One question: `id` is the step's own (its answer's key), `wording` has its data filled in and each picture as its
// asset key
pub struct Question {
    pub id: String,
    pub wording: String,
    pub kind: Kind,
}

// One Ask AI request: what it looks at, the questions, and the pictures their wording names (asset key, picture)
pub struct Ask {
    pub input: Input,
    pub questions: Vec<Question>,
    pub assets: Vec<(String, Picture)>,
}

// A question's answer; each confidence is a whole percent, half up
#[derive(Debug, PartialEq)]
pub enum Answer {
    YesNo { p_yes: f64, yes: bool, confidence: u32 },
    SortInto { choice: String, p: f64, probabilities: Vec<(String, f64)>, confidence: u32 },
    // level: the most probable one (the lower on a tie); score: Jev's weighted one; probabilities by level
    Rate { level: usize, score: f64, probabilities: Vec<f64>, confidence: u32 },
    // edges (top, bottom, left, right: fractions of the picture from its top left, as Found's) and the box's confidence
    // only when found
    Find { found: bool, edges: Option<[f64; 4]>, confidence: Option<u32> },
}

struct AskBody {
    body: String,
    images: bool,
}

// The noul that says whether a Find question's target is there at all (a Box always answers with a box)
fn found_id(id: &str) -> String {
    format!("{id}-found")
}

// Why TypeSafe would refuse this question about `input` (the step names the question it refuses)
pub fn question_problem(q: &Question, input: &Input) -> Option<&'static str> {
    match &q.kind {
        Kind::SortInto(c) if !(1..=255).contains(&c.len()) => Some("Sort into needs 1 to 255 choices"),
        Kind::Rate(l) if !(1..=10).contains(&l.len()) => Some("Rate needs 1 to 10 levels"),
        Kind::Find if !matches!(input, Input::Picture(_)) => Some("Find needs a picture to look at"),
        _ => None,
    }
}

// Why TypeSafe would refuse the request (or its answers couldn't be told apart), as the step says it
fn ask_problem(ask: &Ask) -> Result<(), String> {
    if ask.questions.is_empty() {
        return Err("Ask AI: add a question".into());
    }
    let mut ids = HashSet::new();
    for q in &ask.questions {
        if let Some(why) = question_problem(q, &ask.input) {
            return Err(format!("Ask AI: {why}"));
        }
        if !(ids.insert(q.id.clone()) && (!matches!(q.kind, Kind::Find) || ids.insert(found_id(&q.id)))) {
            return Err("Ask AI: two questions have one id".into());
        }
    }
    // An asset no string names is a 400; a choice's name is a key, which TypeSafe doesn't look in
    let named = |key: &str| {
        ask.questions.iter().any(|q| {
            let mut said = vec![q.wording.as_str()];
            match &q.kind {
                Kind::YesNo { yes_means, no_means } => said.extend(yes_means.iter().chain(no_means).map(String::as_str)),
                Kind::SortInto(c) => said.extend(c.iter().filter_map(|o| o.description.as_deref())),
                Kind::Rate(l) => said.extend(l.iter().map(String::as_str)),
                Kind::Find => {}
            }
            said.iter().any(|s| s.contains(key))
        })
    };
    if ask.assets.iter().any(|(key, _)| key.is_empty() || !named(key)) {
        return Err("Ask AI: a picture isn't in any question".into());
    }
    Ok(())
}

// One request for every question. A picture input is the state's `picture`, named once by `reference`; each Find is a
// noul (`<id>-found`) and a box (`<id>`), as Find on screen's. Box questions need BOX_MODEL; any picture, the images header.
fn ask_body(ask: &Ask, reference: &str) -> Result<AskBody, String> {
    ask_problem(ask)?;
    let mut pictures: Vec<(&str, &Picture)> = Vec::new();
    let state = match &ask.input {
        Input::Text(t) => js_str(t),
        Input::Fields(f) => obj(&f.iter().map(|(k, v)| (k.as_str(), js_str(v))).collect::<Vec<_>>()),
        Input::Picture(p) => {
            pictures.push((reference, p));
            obj(&[("picture", js_str(reference))])
        }
    };
    pictures.extend(ask.assets.iter().map(|(k, p)| (k.as_str(), p)));
    let mut assets = Vec::new();
    for (key, p) in &pictures {
        let data = crate::settings::b64_encode(&p.bytes).ok_or("Ask AI: a picture couldn't be sent")?;
        assets.push((*key, obj(&[("type", js_str("image")), ("format", js_str(p.format.name())), ("data_base64", js_str(&data))])));
    }
    let typed = |kind: &str, instructions: &str| vec![("type", js_str(kind)), ("instructions", js_str(instructions))];
    let mut questions: Vec<(String, String)> = Vec::new();
    for q in &ask.questions {
        match &q.kind {
            Kind::YesNo { yes_means, no_means } => {
                let mut f = typed("noul", &q.wording);
                let means: Vec<(&str, String)> = [("true", yes_means), ("false", no_means)]
                    .into_iter()
                    .filter_map(|(k, m)| m.as_deref().filter(|m| !m.is_empty()).map(|m| (k, js_str(m))))
                    .collect();
                if !means.is_empty() {
                    f.push(("criteria", obj(&means)));
                }
                questions.push((q.id.clone(), obj(&f)));
            }
            Kind::SortInto(choices) => {
                let mut f = typed("choice", &q.wording);
                let criteria: Vec<(&str, String)> =
                    choices.iter().map(|c| (c.name.as_str(), c.description.as_deref().filter(|d| !d.is_empty()).map_or("null".into(), js_str))).collect();
                f.push(("criteria", obj(&criteria)));
                questions.push((q.id.clone(), obj(&f)));
            }
            Kind::Rate(levels) => {
                let mut f = typed("score", &q.wording);
                f.push(("criteria", json!(levels).to_string()));
                questions.push((q.id.clone(), obj(&f)));
            }
            Kind::Find => {
                let what = js_str(&q.wording);
                questions.push((found_id(&q.id), obj(&typed("noul", &format!("What this request looks for is visible in `picture`: {what}")))));
                questions.push((q.id.clone(), obj(&typed("box", &format!("the element or area of `picture` that this request looks for: {what}")))));
            }
        }
    }
    let model = if ask.questions.iter().any(|q| matches!(q.kind, Kind::Find)) { BOX_MODEL } else { MODEL };
    let questions: Vec<(&str, String)> = questions.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let mut fields = vec![("model", js_str(model)), ("state", state)];
    if !assets.is_empty() {
        fields.push(("assets", obj(&assets)));
    }
    fields.push(("questions", obj(&questions)));
    Ok(AskBody { body: ascii(&obj(&fields)), images: !assets.is_empty() })
}

// Jev's reply to ask_body (status 0: no reply), by question id. Err: the request's own error; a question's missing or
// unreadable answer is its own entry's.
fn ask_read(ask: &Ask, text: &str, status: u16) -> Result<BTreeMap<String, Result<Answer, String>>, String> {
    if status != 200 {
        return Err(error_text(text, status));
    }
    let r: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let answers = r["answers"].as_object().ok_or("Jev: no answers in its reply")?;
    Ok(ask.questions.iter().map(|q| (q.id.clone(), ask_answer(q, answers))).collect())
}

fn ask_answer(q: &Question, answers: &Map<String, Value>) -> Result<Answer, String> {
    let bad = || "Jev: its answer couldn't be read".to_string();
    let got = |id: &str, kind: &str| -> Result<&Value, String> {
        let a = answers.get(id).filter(|a| a.is_object()).ok_or("Jev: no answer to this question")?;
        if a.get("type").is_some_and(|t| t != kind) {
            return Err(bad());
        }
        Ok(a)
    };
    let whole = |p: f64| crate::pure::percent(p) as u32;
    match &q.kind {
        Kind::YesNo { .. } => {
            let p = got(&q.id, "noul")?["noul"].as_f64().ok_or_else(bad)?;
            // yes from 0.5, as a Check reads it
            Ok(Answer::YesNo { p_yes: p, yes: p >= 0.5, confidence: whole(p.max(1.0 - p)) })
        }
        Kind::SortInto(choices) => {
            let a = got(&q.id, "choice")?;
            let choice = a["choice"].as_str().filter(|c| choices.iter().any(|o| o.name == *c)).ok_or_else(bad)?;
            let probabilities: Vec<(String, f64)> =
                choices.iter().map(|o| (o.name.clone(), a["probabilities"][o.name.as_str()].as_f64().unwrap_or(0.0))).collect();
            let p = probabilities.iter().find(|(n, _)| n == choice).map_or(0.0, |(_, p)| *p);
            Ok(Answer::SortInto { choice: choice.into(), p, probabilities, confidence: whole(a["confidence"].as_f64().unwrap_or(p)) })
        }
        Kind::Rate(levels) => {
            let a = got(&q.id, "score")?;
            let score = a["score"].as_f64().ok_or_else(bad)?;
            if !a["probabilities"].is_object() {
                return Err(bad());
            }
            let probabilities: Vec<f64> = (0..levels.len()).map(|i| a["probabilities"][i.to_string()].as_f64().unwrap_or(0.0)).collect();
            let level = (0..probabilities.len()).fold(0, |best, i| if probabilities[i] > probabilities[best] { i } else { best });
            let p = probabilities.get(level).copied().unwrap_or(0.0);
            Ok(Answer::Rate { level, score, probabilities, confidence: whole(a["confidence"].as_f64().unwrap_or(p)) })
        }
        Kind::Find => {
            let seen = got(&found_id(&q.id), "noul")?["noul"].as_f64().ok_or_else(bad)?;
            if seen < 0.5 {
                return Ok(Answer::Find { found: false, edges: None, confidence: None });
            }
            let a = got(&q.id, "box")?;
            let edge = |k: &str| a["box"][k].as_f64();
            match (edge("top"), edge("bottom"), edge("left"), edge("right")) {
                (Some(top), Some(bottom), Some(left), Some(right)) => {
                    Ok(Answer::Find { found: true, edges: Some([top, bottom, left, right]), confidence: Some(whole(a["confidence"].as_f64().unwrap_or(0.0))) })
                }
                _ => Err(bad()),
            }
        }
    }
}

// Asks Jev every question of `ask` in one request within `deadline`, at most BUDGET (BOX_BUDGET with a picture). Err:
// the key's reason, a refused step, or the request's error; else each question's answer or error by its id.
pub fn ask_ai(settings: &Value, ask: &Ask, deadline: Instant, cancel: Option<&CancelToken>) -> Result<BTreeMap<String, Result<Answer, String>>, String> {
    let (key, why) = key(settings);
    if key.is_empty() {
        return Err(format!("Jev: {why}"));
    }
    // A reference no typed text holds by chance, as find_on_screen's
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    ask_at(&ask_url(), &key, ask, &format!("rondell-picture-{nanos:x}"), deadline, cancel)
}

// Where ask_ai sends: TypeSafe, or in a test the local server that test's thread set (ASK_URL)
fn ask_url() -> String {
    #[cfg(test)]
    if let Some(url) = ASK_URL.with(|u| u.borrow().clone()) {
        return url;
    }
    ENDPOINT.into()
}

#[cfg(test)]
thread_local! {
    pub static ASK_URL: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn ask_at(
    url: &str,
    key: &str,
    ask: &Ask,
    reference: &str,
    deadline: Instant,
    cancel: Option<&CancelToken>,
) -> Result<BTreeMap<String, Result<Answer, String>>, String> {
    let req = ask_body(ask, reference)?;
    let budget = if req.images { BOX_BUDGET } else { BUDGET };
    let (status, text) = post_to(url, &req.body, key, req.images, deadline.min(Instant::now() + budget), cancel);
    ask_read(ask, &text, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A check under test; its state goes back with each request
    struct T {
        state: Option<State>,
    }

    struct R {
        ask: Option<Value>,
        done: Option<Done>,
    }

    impl T {
        fn take(&mut self, s: Step) -> R {
            match s {
                Step::Ask { body, state, .. } => {
                    self.state = Some(state);
                    R { ask: Some(serde_json::from_str(&body).unwrap()), done: None }
                }
                Step::Done(d) => {
                    self.state = None;
                    R { ask: None, done: Some(d) }
                }
            }
        }
        fn start(&mut self, flow: &Value, sel: &str, prompt: &str) -> R {
            let s = start(flow["flow"].as_array().unwrap().clone(), sel, prompt);
            self.take(s)
        }
        fn answer(&mut self, answers: Value) -> R {
            let text = json!({"model": "jev-1", "answers": answers, "usage": {}}).to_string();
            let s = answer(self.state.take().unwrap(), &text, 200);
            self.take(s)
        }
        fn raw(&mut self, text: &str, status: u16) -> Done {
            match answer(self.state.take().unwrap(), text, status) {
                Step::Done(d) => d,
                _ => panic!("not done"),
            }
        }
    }

    fn d(r: R) -> Done {
        r.done.expect("done")
    }

    fn checks(flow: Vec<Value>) -> Value {
        json!({ "flow": flow })
    }

    #[test]
    fn ask_checks() {
        let mut t = T { state: None };
        let scam = json!({"trigger": "pill", "flow": [{"type": "ask", "kind": "noul", "question": "Is it a scam?", "about": "selection", "sure": 0.8, "unsure": "no",
            "criteria": {"true": "Phishing", "false": ""}, "lanes": {"yes": [{"type": "show"}, {"type": "stop"}], "no": [{"type": "show"}]}}]});
        let r = t.start(&scam, "Verify now", "");
        let ask = r.ask.unwrap();
        assert!(ask["state"] == "Verify now" && ask["questions"]["q"]["type"] == "noul", "noul request about the selection");
        assert!(
            ask["questions"]["q"]["criteria"]["true"] == "Phishing" && ask["questions"]["q"]["criteria"].get("false").is_none(),
            "only filled criteria sent"
        );
        assert_eq!(ask["model"], "jev-latest");
        let r = d(t.answer(json!({"q": {"type": "noul", "noul": 0.97}})));
        assert!(
            r.end == "stop" && r.actions[0]["type"] == "show" && r.actions[0]["text"] == "Yes" && r.actions[0]["tone"] == "yes" && r.actions[0]["pct"] == "97%"
        );
        assert!(r.vars["decision"] == "Yes" && r.vars["confidence"] == "97%", "vars set");
        t.start(&scam, "hi", "");
        let r = d(t.answer(json!({"q": {"type": "noul", "noul": 0.03}})));
        assert!(r.end == "continue" && r.actions[0]["text"] == "No" && r.actions[0]["tone"] == "no", "no lane: show, lane end continues");
        t.start(&scam, "hm", "");
        let r = d(t.answer(json!({"q": {"type": "noul", "noul": 0.6}})));
        assert!(r.end == "continue" && r.actions[0]["text"] == "Not sure" && r.actions[0]["tone"] == "", "unsure goes the 'no' way");

        let lang = json!({"trigger": "hotkey", "flow": [{"type": "ask", "kind": "choice", "question": "Which language?", "sure": 0.7, "unsure": "stop",
            "options": [{"label": "English", "desc": "Mostly English"}, {"label": "German"}], "lanes": {"English": [{"type": "ring", "ring": "text"}], "German": [{"type": "pill", "pill": "translate"}]}}]});
        let r = t.start(&lang, "Hallo", "");
        let ask = r.ask.unwrap();
        assert!(ask["questions"]["q"]["criteria"]["English"] == "Mostly English" && ask["questions"]["q"]["criteria"]["German"].is_null(), "choice criteria");
        let r = d(t.answer(json!({"q": {"type": "choice", "choice": "German", "confidence": 0.9, "probabilities": {"German": 0.92, "English": 0.08}}})));
        assert!(r.end == "pill" && r.pill == Some("translate".into()), "choice lane runs a pill");
        t.start(&lang, "x", "");
        let r = d(t.answer(json!({"q": {"type": "choice", "choice": "English", "confidence": 0.4, "probabilities": {"English": 0.5, "German": 0.5}}})));
        assert_eq!(r.end, "stop", "unsure choice stops");

        let nested = json!({"trigger": "hotkey", "flow": [{"type": "ask", "kind": "noul", "question": "Is it code?", "sure": 0.85, "unsure": "no",
            "lanes": {"yes": [{"type": "ring", "ring": "code"}], "no": [{"type": "ask", "kind": "score", "question": "How urgent?", "levels": ["low", "mid", "high"], "sure": 0.5, "unsure": "continue",
                "lanes": {"high": [{"type": "show"}, {"type": "ring", "ring": "urgent"}], "low": []}}]}}]});
        t.start(&nested, "Fix ASAP", "");
        let r = t.answer(json!({"q": {"type": "noul", "noul": 0.02}}));
        assert_eq!(r.ask.unwrap()["questions"]["q"]["criteria"].as_array().unwrap().len(), 3, "nested ask: score request");
        let r = d(t.answer(json!({"q": {"type": "score", "score": 1.8, "confidence": 0.7}})));
        assert!(r.end == "ring" && r.ring == Some("urgent".into()) && r.actions[0]["text"] == "1.8 / 2", "score high lane");
        t.start(&nested, "meh", "");
        t.answer(json!({"q": {"type": "noul", "noul": 0.02}}));
        let r = d(t.answer(json!({"q": {"type": "score", "score": 0.2, "confidence": 0.9}})));
        assert_eq!(r.end, "continue", "empty lane: hotkey goes on to the rules");
    }

    // Try it's decision: what Jev said and how sure, or Not sure
    #[test]
    fn try_lines() {
        let check = read(&json!({"sure": 0.8}), &json!({"q": {"noul": 0.09}}));
        assert_eq!(try_line(&check), "No, Jev is 91% sure");
        assert_eq!(try_line(&read(&json!({"sure": 0.8}), &json!({"q": {"noul": 0.6}}))), "Not sure");
        assert_eq!(try_line(&yes_no(0.97, 0.8)), "Yes, Jev is 97% sure");
    }

    #[test]
    fn errors_and_bodies() {
        let mut t = T { state: None };
        let scam = json!({"flow": [{"type": "ask", "kind": "noul", "question": "Is it a scam?", "lanes": {"yes": [], "no": []}}]});
        t.start(&scam, "x", "");
        let r = t.raw("{\"detail\":\"Invalid API key\"}", 401);
        assert!(r.end == "continue" && r.actions[0]["type"] == "error" && r.actions[0]["text"] == "Jev: Invalid API key" && r.answer.is_none());
        t.start(&scam, "x", "");
        let r = t.raw("", 0);
        assert!(r.end == "continue" && r.actions[0]["text"] == "Jev couldn't be reached");
        t.start(&scam, "x", "");
        assert_eq!(t.raw("{\"detail\":[{\"msg\":\"field required\"}]}", 422).actions[0]["text"], "Jev: field required");
        t.start(&scam, "x", "");
        assert_eq!(t.raw("oops", 500).actions[0]["text"], "Jev: HTTP 500");
        t.start(&scam, "x", "");
        assert_eq!(t.raw("{}", 200).actions[0]["text"], "Jev: HTTP 200");

        let r = t.start(&json!({"flow": [{"type": "ask", "kind": "noul", "question": "Q", "about": "both"}]}), "S", "P");
        let ask = r.ask.unwrap();
        assert!(ask["state"]["selected_text"] == "S" && ask["state"]["typed_text"] == "P", "about both");
        let r = d(t.start(&json!({"flow": [{"type": "stop"}]}), "S", ""));
        assert_eq!(r.end, "stop", "a flow without Jev");
        let body = match start(scam["flow"].as_array().unwrap().clone(), "Überweisung echt? 😀", "") {
            Step::Ask { body, .. } => body,
            _ => panic!(),
        };
        assert!(body.is_ascii() && serde_json::from_str::<Value>(&body).unwrap()["state"] == "Überweisung echt? 😀", "ASCII body round-trips");
        assert!(body.contains("\\ud83d\\ude00"), "a surrogate pair is two escapes: {body}");
        assert!(body.starts_with("{\"model\":\"jev-latest\",\"state\":"), "the fixed key order: {body}");
    }

    #[test]
    fn rules() {
        let mut t = T { state: None };
        let rule = checks(rule_check(&json!({"when": "jev", "question": "Scam?", "sure": 0.7, "criteria": {"true": "Phishing"}, "ring": "r"})));
        let ask = t.start(&rule, "Verify now", "").ask.unwrap();
        assert!(ask["questions"]["q"]["instructions"] == "Scam?" && ask["questions"]["q"]["criteria"]["true"] == "Phishing");
        t.start(&rule, "x", "");
        let r = d(t.answer(json!({"q": {"type": "noul", "noul": 0.65}})));
        assert!(r.end == "continue" && r.actions.is_empty(), "unsure counts as no and carries on");
        let rule = checks(rule_check(&json!({"when": "jev", "question": "Is it code?", "ring": "code"})));
        t.start(&rule, "let x = 1", "");
        let r = d(t.answer(json!({"q": {"type": "noul", "noul": 0.95}})));
        assert!(r.end == "ring" && r.ring == Some("code".into()) && r.actions.is_empty());
        t.start(&rule, "hello", "");
        assert_eq!(d(t.answer(json!({"q": {"type": "noul", "noul": 0.1}}))).end, "continue");

        // Two checks waiting at once: each answer goes to its own check
        let mut a = T { state: None };
        let mut b = T { state: None };
        a.start(&checks(vec![ask_node(&json!({"question": "Scam?"}), json!({"yes": [{"type": "show"}, {"type": "stop"}], "no": []}))]), "A", "");
        b.start(&rule, "B", "");
        let r = d(a.answer(json!({"q": {"noul": 0.95}})));
        assert!(r.end == "stop" && r.actions[0]["text"] == "Yes");
        let r = d(b.answer(json!({"q": {"noul": 0.95}})));
        assert!(r.end == "ring" && r.actions.is_empty());
    }

    // A ring rule that still names a model ("Check with", from before only Jev answered) is an error: neither lane runs,
    // nothing is sent anywhere, Jev included
    #[test]
    fn only_jev_checks() {
        let flow = rule_check(&json!({"when": "jev", "question": "Scam?", "model": "q", "ring": "r"}));
        assert_eq!(flow[0]["model"], "q");
        let settings = json!({"providers": {"typesafe": {"keySource": "paste", "key": crate::settings::protect("k").unwrap()}},
            "models": [{"id": "q", "provider": "local", "model": "m", "name": "Qwen"}]});
        let (d, _) = run_check(flow, "Click here to claim your prize", "", &settings, Instant::now() + Duration::from_secs(1), None, &mut |_| false);
        assert!(d.end == "continue" && d.answer.is_none(), "neither lane");
        assert_eq!(d.actions, [json!({"type": "error", "text": ONLY_JEV})]);
        let rule = json!({"when": "jev", "question": "Q", "model": "q", "ring": "r"});
        assert_eq!(rule_matches(&rule, &Press::empty(1), &settings, &CancelToken::new()), Err(ONLY_JEV.to_string()));
    }

    #[test]
    fn retry_pauses() {
        let left = Duration::from_secs(14);
        assert_eq!(retry_pause(503, 1, None, left), Some(Duration::from_millis(1000)));
        assert_eq!(retry_pause(529, 2, None, left), Some(Duration::from_millis(3000)));
        assert_eq!(retry_pause(503, 3, None, left), None, "three tries at most");
        assert_eq!(retry_pause(400, 1, None, left), None);
        assert_eq!(retry_pause(429, 1, Some(0.0), left), Some(Duration::ZERO), "retry-after 0: at once");
        assert_eq!(retry_pause(429, 1, Some(1.5), left), Some(Duration::from_millis(1500)));
        assert_eq!(retry_pause(429, 1, Some(20.0), left), None, "past the deadline");
        assert_eq!(retry_pause(408, 1, None, Duration::from_millis(2500)), None, "2 s must be left");
    }

    // JevPost against a local server: a busy reply is retried, the second answers
    #[test]
    fn post_retries_a_busy_reply() {
        use std::{io::Write, net::TcpListener};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for reply in [
                "HTTP/1.1 503 Busy\r\nretry-after: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
            ] {
                let Ok((mut s, _)) = listener.accept() else { return };
                crate::http::read_request(&mut s);
                let _ = s.write_all(reply.as_bytes());
            }
        });
        let url = format!("http://127.0.0.1:{port}/");
        let (status, text) = post_to(&url, "{}", "k", false, Instant::now() + Duration::from_secs(10), None);
        assert_eq!((status, text.as_str()), (200, "ok"));
        // Nobody there: no reply, no panic. A connected socket's own port, as nothing listens there while it's held: a port
        // freed again can go to a parallel test's server, and this request would take one of its replies
        let down = TcpListener::bind("127.0.0.1:0").unwrap();
        let held = std::net::TcpStream::connect(down.local_addr().unwrap()).unwrap();
        let url = format!("http://127.0.0.1:{}/", held.local_addr().unwrap().port());
        let (status, text) = post_to(&url, "{}", "k", false, Instant::now() + Duration::from_secs(3), None);
        assert_eq!((status, text.as_str()), (0, ""));
    }

    // An image or Box request carries TypeSafe's images header, a plain one doesn't
    #[test]
    fn box_requests_turn_images_on() {
        use std::{io::Write, net::TcpListener};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (saw, seen) = std::sync::mpsc::channel();
        // Not joined: a request that gave up before it connected (a busy PC) would leave it in accept for good
        std::thread::spawn(move || {
            while let Ok((mut s, _)) = listener.accept() {
                let request = crate::http::read_request(&mut s);
                if !request.is_empty() {
                    let _ = saw.send(request.contains("typesafe-danger-zone-images: true"));
                }
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
            }
        });
        let url = format!("http://127.0.0.1:{port}/");
        for images in [true, false] {
            // Asked again if a busy PC's request times out; each copy says the same, and a 200 means the server saw it
            assert!((0..5).any(|_| post_to(&url, "{}", "k", images, Instant::now() + Duration::from_secs(10), None).0 == 200), "{images}");
            let got: Vec<bool> = seen.try_iter().collect();
            assert!(!got.is_empty() && got.iter().all(|g| *g == images), "{images}: {got:?}");
        }
    }

    // Ask AI's sample: a picture, then yes/no, sort into (one choice described), rate, and a find whose wording holds a picture
    fn mixed() -> Ask {
        let pic = |b: &[u8], format| Picture { bytes: b.to_vec(), format };
        let choice = |name: &str, description: Option<&str>| Choice { name: name.into(), description: description.map(String::from) };
        Ask {
            input: Input::Picture(pic(b"ABC", Format::Jpeg)),
            questions: vec![
                Question {
                    id: "drinkable".into(),
                    wording: "Is it drinkable? ✓".into(),
                    kind: Kind::YesNo { yes_means: Some("Safe to drink".into()), no_means: None },
                },
                Question {
                    id: "kind".into(),
                    wording: "What kind is it?".into(),
                    kind: Kind::SortInto(vec![choice("Cleaning", Some("Soap, bleach")), choice("Food", None), choice("Drink", Some(""))]),
                },
                Question { id: "fill".into(), wording: "How full is it?".into(), kind: Kind::Rate(vec!["Empty".into(), "Half".into(), "Full".into()]) },
                Question { id: "molecule".into(), wording: "Where is mol-1?".into(), kind: Kind::Find },
            ],
            assets: vec![("mol-1".into(), pic(b"PNG", Format::Png))],
        }
    }

    fn mixed_reply() -> Value {
        json!({"model": "jev-1.14.0", "answers": {
            "drinkable": {"type": "noul", "noul": 0.875},
            "kind": {"type": "choice", "choice": "Cleaning", "confidence": 0.7, "probabilities": {"Cleaning": 0.8, "Food": 0.15, "Drink": 0.05}},
            "fill": {"type": "score", "score": 1.7, "confidence": 0.55, "legend": {"0": "Empty", "1": "Half", "2": "Full"}, "probabilities": {"0": 0.1, "1": 0.1, "2": 0.8}},
            "molecule-found": {"type": "noul", "noul": 0.93},
            "molecule": {"type": "box", "box": {"top": 0.25, "bottom": 0.82, "left": 0.44, "right": 0.84}, "confidence": 0.92},
        }})
    }

    fn mixed_answers() -> BTreeMap<String, Result<Answer, String>> {
        let probabilities = vec![("Cleaning".into(), 0.8), ("Food".into(), 0.15), ("Drink".into(), 0.05)];
        [
            ("drinkable", Answer::YesNo { p_yes: 0.875, yes: true, confidence: 88 }),
            ("kind", Answer::SortInto { choice: "Cleaning".into(), p: 0.8, probabilities, confidence: 70 }),
            ("fill", Answer::Rate { level: 2, score: 1.7, probabilities: vec![0.1, 0.1, 0.8], confidence: 55 }),
            ("molecule", Answer::Find { found: true, edges: Some([0.25, 0.82, 0.44, 0.84]), confidence: Some(92) }),
        ]
        .into_iter()
        .map(|(k, a)| (k.to_string(), Ok(a)))
        .collect()
    }

    // One body for every question, in the step's order and the fixed key order: the picture in the state once, then the
    // assets; a Find is a noul and a box on Jev 1.14
    #[test]
    fn ask_ai_bodies() {
        let model = |req: &AskBody| serde_json::from_str::<Value>(&req.body).unwrap()["model"].as_str().unwrap().to_string();
        let req = ask_body(&mixed(), "ref-in").unwrap();
        assert_eq!((model(&req), req.images), (BOX_MODEL.into(), true));
        let want = concat!(
            r#"{"model":"jev-1.14.0","state":{"picture":"ref-in"},"#,
            r#""assets":{"ref-in":{"type":"image","format":"jpg","data_base64":"QUJD"},"mol-1":{"type":"image","format":"png","data_base64":"UE5H"}},"#,
            r#""questions":{"drinkable":{"type":"noul","instructions":"Is it drinkable? ✓","criteria":{"true":"Safe to drink"}},"#,
            r#""kind":{"type":"choice","instructions":"What kind is it?","criteria":{"Cleaning":"Soap, bleach","Food":null,"Drink":null}},"#,
            r#""fill":{"type":"score","instructions":"How full is it?","criteria":["Empty","Half","Full"]},"#,
            r#""molecule-found":{"type":"noul","instructions":"What this request looks for is visible in `picture`: \"Where is mol-1?\""},"#,
            r#""molecule":{"type":"box","instructions":"the element or area of `picture` that this request looks for: \"Where is mol-1?\""}}}"#,
        );
        assert_eq!(req.body, want.replace('✓', &ascii("✓")));
        assert!(req.body.is_ascii());
        assert_eq!(serde_json::from_str::<Value>(&req.body).unwrap()["questions"]["drinkable"]["instructions"], "Is it drinkable? ✓");

        // No Find: MODEL; the images header with any picture, the input or one in a wording
        let text = |kind: Kind, assets: Vec<(String, Picture)>| Ask {
            input: Input::Text("Überweisung echt?".into()),
            questions: vec![Question { id: "q".into(), wording: "Is it a scam?".into(), kind }],
            assets,
        };
        let req = ask_body(&text(Kind::YesNo { yes_means: None, no_means: Some(String::new()) }, vec![]), "r").unwrap();
        assert_eq!((model(&req), req.images), (MODEL.into(), false));
        let want = r#"{"model":"jev-latest","state":"Überweisung echt?","questions":{"q":{"type":"noul","instructions":"Is it a scam?"}}}"#;
        assert_eq!(req.body, want.replace('Ü', &ascii("Ü")));
        // several texts: one state object by their names, in order; a Find still needs a picture
        let mut fields = text(Kind::YesNo { yes_means: None, no_means: None }, vec![]);
        fields.input = Input::Fields(vec![("typed_text".into(), "Is it?".into()), ("selected_text".into(), "Mail".into())]);
        let req = ask_body(&fields, "r").unwrap();
        assert!(req.body.contains(r#""state":{"typed_text":"Is it?","selected_text":"Mail"},"questions""#) && !req.images, "{}", req.body);
        fields.questions[0].kind = Kind::Find;
        assert_eq!(ask_body(&fields, "r").err().as_deref(), Some("Ask AI: Find needs a picture to look at"));
        let like = vec![("poster-1".into(), Picture { bytes: b"x".to_vec(), format: Format::Png })];
        let req = ask_body(&text(Kind::YesNo { yes_means: Some("It looks like poster-1".into()), no_means: None }, like), "r").unwrap();
        assert!(model(&req) == MODEL && req.images && req.body.contains(r#""assets":{"poster-1":"#), "{}", req.body);
        let mut picture = mixed();
        picture.questions.pop();
        picture.assets.clear();
        let req = ask_body(&picture, "r").unwrap();
        assert!(model(&req) == MODEL && req.images, "a picture without a Find");
    }

    // What TypeSafe would refuse never goes
    #[test]
    fn ask_ai_refusals() {
        let refused = |change: &dyn Fn(&mut Ask)| {
            let mut a = mixed();
            change(&mut a);
            ask_body(&a, "ref-in").err()
        };
        let choices = |n: usize| Kind::SortInto((0..n).map(|i| Choice { name: format!("c{i}"), description: None }).collect());
        let levels = |n: usize| Kind::Rate((0..n).map(|i| format!("level {i}")).collect());
        assert_eq!(refused(&|a| a.questions.clear()), Some("Ask AI: add a question".into()));
        for n in [0, 256] {
            assert_eq!(refused(&|a| a.questions[1].kind = choices(n)), Some("Ask AI: Sort into needs 1 to 255 choices".into()), "{n}");
        }
        for n in [0, 11] {
            assert_eq!(refused(&|a| a.questions[2].kind = levels(n)), Some("Ask AI: Rate needs 1 to 10 levels".into()), "{n}");
        }
        assert_eq!(refused(&|a| (a.questions[1].kind, a.questions[2].kind) = (choices(255), levels(10))), None, "the most there may be");
        assert_eq!(refused(&|a| a.input = Input::Text("x".into())), Some("Ask AI: Find needs a picture to look at".into()));
        let unnamed = Some("Ask AI: a picture isn't in any question".into());
        assert_eq!(refused(&|a| a.questions[3].wording = "Where is the molecule?".into()), unnamed);
        assert_eq!(refused(&|a| a.assets[0].0 = String::new()), unnamed);
        let in_choice = |name: &str, description: &str| {
            refused(&|a| {
                a.questions[3].wording = "Where is it?".into();
                a.questions[1].kind = Kind::SortInto(vec![Choice { name: name.into(), description: Some(description.into()) }]);
            })
        };
        assert_eq!(in_choice("mol-1", "A molecule"), unnamed, "a choice's name is a key: TypeSafe doesn't replace it");
        assert_eq!(in_choice("Molecule", "Like mol-1"), None, "its description is a string");
        let one_id = Some("Ask AI: two questions have one id".into());
        assert_eq!(refused(&|a| a.questions[1].id = "drinkable".into()), one_id);
        assert_eq!(refused(&|a| a.questions[0].id = "molecule-found".into()), one_id, "a Find's own noul");
    }

    // Each question's answer by its id; a missing or unreadable one is that question's error
    #[test]
    fn ask_ai_answers() {
        let ask = mixed();
        assert_eq!(ask_read(&ask, &mixed_reply().to_string(), 200), Ok(mixed_answers()));
        let read = |answers: Value| ask_read(&ask, &json!({"answers": answers}).to_string(), 200).unwrap();
        let (none, bad) = (Err("Jev: no answer to this question".to_string()), Err("Jev: its answer couldn't be read".to_string()));
        let r = read(json!({"drinkable": {"type": "noul", "noul": "high"}, "kind": {"type": "choice", "choice": "Toys"}, "molecule-found": {"noul": 0.2}}));
        assert_eq!((&r["drinkable"], &r["kind"], &r["fill"]), (&bad, &bad, &none));
        assert_eq!(r["molecule"], Ok(Answer::Find { found: false, edges: None, confidence: None }), "not found: no box needed");
        let r = read(json!({"drinkable": {"noul": 0.125}, "kind": {"type": "score", "score": 1}, "fill": {"score": 1.2},
            "molecule-found": {"noul": 0.9}, "molecule": {"type": "box", "box": {"top": 0.1}}}));
        assert_eq!(r["drinkable"], Ok(Answer::YesNo { p_yes: 0.125, yes: false, confidence: 88 }), "no: how sure it's no, half up");
        assert_eq!((&r["kind"], &r["fill"], &r["molecule"]), (&bad, &bad, &bad), "another type, no probabilities, three edges");
        assert_eq!(read(json!({"molecule-found": {"noul": 0.9}}))["molecule"], none, "found, but no box");
        let r = read(json!({"kind": {"choice": "Food", "probabilities": {"Food": 0.6}}, "fill": {"score": 0.5, "probabilities": {"0": 0.5, "1": 0.5}}}));
        let probabilities = vec![("Cleaning".into(), 0.0), ("Food".into(), 0.6), ("Drink".into(), 0.0)];
        assert_eq!(r["kind"], Ok(Answer::SortInto { choice: "Food".into(), p: 0.6, probabilities, confidence: 60 }), "no confidence: the choice's");
        assert_eq!(r["fill"], Ok(Answer::Rate { level: 0, score: 0.5, probabilities: vec![0.5, 0.5, 0.0], confidence: 50 }), "a tie: the lower level");
        assert_eq!(ask_read(&ask, "", 0), Err("Jev couldn't be reached".into()));
        assert_eq!(ask_read(&ask, r#"{"detail": "Invalid API key"}"#, 401), Err("Jev: Invalid API key".into()));
        assert_eq!(ask_read(&ask, "{}", 200), Err("Jev: no answers in its reply".into()));
        let no_key = json!({"providers": {"typesafe": {"keySource": "env", "env": "RONDELL_TEST_NO_SUCH_KEY"}}});
        assert!(ask_ai(&no_key, &ask, Instant::now() + Duration::from_secs(1), None).is_err_and(|e| e.starts_with("Jev: ")), "no key: no request");
    }

    // The mixed request against a local server: the images header, the body as built, every answer read
    #[test]
    fn ask_ai_round_trip() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let reply = mixed_reply().to_string();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
            // the headers, then as much body as they announce
            let request = loop {
                let n = s.read(&mut buf).unwrap_or(0);
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                let Some(end) = text.find("\r\n\r\n") else {
                    if n == 0 {
                        break text;
                    }
                    continue;
                };
                let length = text[..end].to_ascii_lowercase().lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse().ok()));
                if n == 0 || got.len() >= end + 4 + length.unwrap_or(0) {
                    break text;
                }
            };
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{reply}", reply.len()).as_bytes());
            request
        });
        let answers = ask_at(&format!("http://127.0.0.1:{port}/"), "k", &mixed(), "ref-in", Instant::now() + Duration::from_secs(10), None);
        let request = server.join().unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(head.to_ascii_lowercase().contains("typesafe-danger-zone-images: true"), "{head}");
        assert_eq!(body, ask_body(&mixed(), "ref-in").unwrap().body);
        assert_eq!(answers, Ok(mixed_answers()));
    }
}
