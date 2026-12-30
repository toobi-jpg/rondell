// One turn's state: the request it sends, the provider's server-sent events assembled into the
// response it would have sent whole, the pushes the page should show at once, and what the turn leaves on disk: the
// page data, the conversation (follow-ups go on from it) and the history line.
//
// Pushes ("qs-stream" ops, docs/answer-panel.md): "delta" {t: text, c: cited sources ending a part}, "sources" {sources,
// queries}, "status" {phase, query}. `live` keeps the sources as the page numbers them while streaming; the final page
// data ("done") replaces all of it.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde_json::{json, Map, Value};

use super::{
    disk, made,
    request::{self, Cfg},
};
use crate::{
    core::{
        antigravity,
        engine::{
            generate::{self, Input},
            model::{Output, Reply},
        },
        provider::{self, Endpoint},
    },
    pure::SseParser,
    qsguard,
};

pub const STOPPED: &str = "Stopped.";
pub const NO_WEB: &str = "Answered without web search";

// What the page shows about the first question (a conversation's meta)
#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub question: String,
    pub context: String,
    pub label: String,
    pub created: String,
    pub files: Value, // the attachments' names
    pub file: String, // the page's name
    pub keep_days: i64,
}

impl Meta {
    fn from_json(m: &Value) -> Self {
        let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
        Meta {
            question: s("question"),
            context: s("context"),
            label: s("label"),
            created: s("created"),
            files: if m["files"].is_array() { m["files"].clone() } else { json!([]) },
            file: String::new(),
            keep_days: 0,
        }
    }
}

// A follow-up (or a Retry) asked on a page
pub struct Follow<'a> {
    pub question: &'a str,
    pub created: &'a str,
    pub file: &'a str,
    pub nonce: &'a str,
    pub retry: &'a str,                 // the failed turn's nonce, asked again; "" = a new question
    pub files: &'a [(String, PathBuf)], // its new attachments (name, the page's copy), after the conversation's files
}

// Why a follow-up didn't start: what the page says (it may name a file) and what the log may (a file by its number)
#[derive(Debug, PartialEq)]
pub struct Refused {
    pub page: String,
    pub log: String,
}

impl From<String> for Refused {
    fn from(e: String) -> Self {
        Refused { log: e.clone(), page: e }
    }
}

#[derive(Default)]
struct Usage {
    input: u64,
    output: u64,
    searches: u64,
    cache_read: u64,
    cache_write: u64,
}

#[derive(Default)]
struct Live {
    sources: Vec<Value>,
    by_url: HashMap<String, usize>,
    queries: Vec<Value>,
    by_id: HashMap<String, usize>,
    shown: bool,
    phase: String,
}

// One request's stream
#[derive(Default)]
struct Sse {
    parser: SseParser,
    error: String,
    error_type: String,
    ended: bool,
    // Claude
    blocks: Vec<Option<Value>>,
    msg: Value,
    stop: String,
    stop_details: Value,
    usage: Map<String, Value>,
    // Gemini
    parts: Vec<Value>,
    finish: String,
    grounding: Option<Value>,
    g_usage: Option<Value>,
    g_model: String,
    feedback: Option<Value>,
    // OpenAI
    text: String,
    refusal: String,
    o_model: String,
    o_usage: Option<Value>,
}

pub struct Turn {
    pub cfg: Cfg,
    key: String, // never written anywhere
    pub meta: Meta,
    history: Vec<Value>,
    prev: Value,                      // the page before this turn (follow-ups, a retried first answer)
    follow: Option<(String, String)>, // a follow-up's question and created
    files: (Vec<String>, Vec<usize>), // a follow-up's attachments: names, and their numbers in cfg.files (1-based)
    notes: Vec<String>,               // shown under the answer (a file left out, one that couldn't be fetched)
    quiet: Vec<String>,               // shown under it as one muted line (answered without web search)
    made: HashMap<String, Value>,     // files Claude's code execution made, fetched: file_id -> {mime, data, name}
    outputs: Vec<Output>,             // what a generating model made, for the steps after the turn
    content: Vec<Value>,              // Claude's content blocks, across pause_turn continuations
    usage: Usage,
    stop: String,
    stop_details: Value,
    model: String,
    turn: Value,
    pub last: Value,                                    // the page data as last built
    page: Option<(Vec<Value>, Vec<Value>, Vec<Value>)>, // all but Claude: queries, sources, parts
    reply: Value,                                       // all but Claude: the answer as a message in their format
    pub nonce: String,
    started: u64,
    pub deadline: u64, // epoch ms
    retry_first: bool,
    sse: Sse,
    live: Live,
    out: Vec<Value>,
}

// JavaScript truthiness of a JSON value
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn u(v: &Value) -> u64 {
    v.as_u64().unwrap_or_else(|| v.as_f64().map(|f| f.max(0.0) as u64).unwrap_or(0))
}

fn str_of(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn zero_usage() -> Value {
    json!({"input": 0, "cached": 0, "output": 0, "searches": 0, "usd": 0})
}

// A Gemini part's inline data (an image the model made): {mime, data (base64)} for the page
fn inline_media(p: &Value) -> Option<Value> {
    let d = &p["inlineData"];
    let (mime, data) = (d["mimeType"].as_str()?, d["data"].as_str().filter(|s| !s.is_empty())?);
    Some(json!({"mime": mime, "data": data}))
}

// The file ids in a code execution result: {content: {type: "…_result", content: [{type: "…_output", file_id}]}}
fn made_in(b: &Value) -> Vec<String> {
    b["content"]["content"].as_array().into_iter().flatten().filter_map(|o| o["file_id"].as_str()).map(String::from).collect()
}

// Claude's citations left as text: inside a string it escapes (an OpenUI answer) it writes `<cite index=\"26-2\">…</cite>`,
// which the API doesn't turn into citations. The text in pieces, each with the search results its tags named (`26-2`: the
// conversation's 27th result, sentence 2; "26-2,19-9" names two); the tags go
pub(super) fn literal_cites(text: &str) -> Vec<(String, Vec<usize>)> {
    const OPEN: &str = "<cite index=";
    let (mut out, mut rest) = (Vec::new(), text);
    while let Some(at) = rest.find(OPEN) {
        let after = &rest[at + OPEN.len()..];
        let quoted = after.strip_prefix("\\\"").or_else(|| after.strip_prefix('"'));
        let tag = quoted.and_then(|q| {
            let end = q.find(|c: char| !(c.is_ascii_digit() || ",-: ".contains(c)))?;
            let close = q[end..].strip_prefix("\\\">").or_else(|| q[end..].strip_prefix("\">"))?;
            let inner_end = close.find("</cite>")?;
            let docs = q[..end].split(',').filter_map(|d| d.trim().split('-').next()?.parse().ok()).collect::<Vec<usize>>();
            Some((docs, &close[..inner_end], &close[inner_end + "</cite>".len()..]))
        });
        let Some((docs, inner, after)) = tag else {
            out.push((rest[..at + OPEN.len()].to_string(), Vec::new()));
            rest = &rest[at + OPEN.len()..];
            continue;
        };
        out.push((rest[..at].to_string(), Vec::new()));
        out.push((inner.to_string(), docs));
        rest = after;
    }
    out.push((rest.to_string(), Vec::new()));
    // a plain piece follows on the one before it (a tag that didn't parse stays as text)
    let mut merged: Vec<(String, Vec<usize>)> = Vec::new();
    for (t, d) in out {
        match merged.last_mut() {
            Some(last) if last.1.is_empty() && d.is_empty() => last.0 += &t,
            _ if t.is_empty() && d.is_empty() => {}
            _ => merged.push((t, d)),
        }
    }
    if merged.is_empty() {
        merged.push((String::new(), Vec::new()));
    }
    merged
}

// What a conversation reads in place of an answer that was only a made thing
pub(super) fn made_said(mime: &str) -> &'static str {
    match mime.split('/').next().unwrap_or("") {
        "video" => "[A video]",
        "audio" => "[A sound]",
        _ => "[A picture]",
    }
}

// An output as the page holds it. A picture while `left` lasts: only its base64 in the page, as Claude's and Gemini's files.
// Anything else, and a picture past that: a file beside the page, named only by its plain name (N43: never served), and also
// its base64 while `left` lasts, for the page's player. An Output with no bytes in memory then names that file, which outlives
// the run, for the steps after it. The caller holds the page's claim (N45).
pub fn media_of(o: &mut Output, page: &Path, left: &mut usize) -> Result<Value, String> {
    let ext = generate::ext_of(&o.mime);
    let size = o.file.as_ref().map_or(Ok(o.bytes.len() as u64), |f| std::fs::metadata(&f.path).map(|m| m.len())).map_err(|_| "What it made couldn't be kept")?
        as usize;
    let mut m = json!({"mime": o.mime, "name": format!("Generated.{ext}"), "size": size});
    let inline = size <= *left;
    if inline {
        *left -= size;
        let bytes = o.file.as_ref().map_or(Ok(o.bytes.clone()), |f| std::fs::read(&f.path)).map_err(|_| "What it made couldn't be kept")?;
        m["data"] = disk::base64(&bytes).into();
    }
    let picture = generate::is_picture(&o.mime);
    if picture && inline {
        return Ok(m);
    }
    let dir = disk::sibling(page, ".files");
    let name = (1..).map(|n| format!("made {n}.{ext}")).find(|n| !dir.join(n).exists()).unwrap_or_default();
    let to = dir.join(&name);
    let kept = std::fs::create_dir_all(&dir).and_then(|_| match &o.file {
        // a run's own file moves when nothing else holds it; the temp folder may be on another drive
        Some(f) if std::sync::Arc::strong_count(f) == 1 && std::fs::rename(&f.path, &to).is_ok() => Ok(()),
        Some(f) => std::fs::copy(&f.path, &to).map(|_| ()),
        None => std::fs::write(&to, &o.bytes),
    });
    kept.map_err(|e| format!("What it made couldn't be kept ({e})"))?;
    if !picture || o.bytes.is_empty() {
        o.file = Some(generate::MadeFile::kept(to));
        o.bytes = Vec::new();
    }
    m["made"] = name.into();
    Ok(m)
}

// The media go between the text parts where they came (`at`: a byte offset into the joined text); a part cut in two
// keeps its citations on its second half, which ends where the cited text ends
fn place_media(parts: Vec<Value>, media: Vec<(usize, Value)>) -> Vec<Value> {
    let mut media = media.into_iter().peekable();
    let (mut out, mut pos) = (Vec::new(), 0);
    for p in parts {
        let t = str_of(&p["t"]);
        let mut from = 0;
        while let Some((at, m)) = media.next_if(|(at, _)| *at < pos + t.len()) {
            let cut = at.saturating_sub(pos).max(from);
            if cut > from {
                out.push(json!({"t": &t[from..cut], "c": []}));
                from = cut;
            }
            out.push(json!({"t": "", "c": [], "m": m}));
        }
        if from < t.len() || p["c"].as_array().is_some_and(|c| !c.is_empty()) || from == 0 {
            out.push(json!({"t": &t[from..], "c": p["c"]}));
        }
        pos += t.len();
    }
    out.extend(media.map(|(_, m)| json!({"t": "", "c": [], "m": m})));
    out
}

impl Turn {
    fn new(cfg: Cfg, meta: Meta, key: String, nonce: String) -> Self {
        let started = disk::epoch_ms();
        Turn {
            cfg,
            key,
            meta,
            history: Vec::new(),
            prev: Value::Null,
            follow: None,
            files: Default::default(),
            notes: Vec::new(),
            quiet: Vec::new(),
            made: HashMap::new(),
            outputs: Vec::new(),
            content: Vec::new(),
            usage: Usage::default(),
            stop: String::new(),
            stop_details: Value::Null,
            model: String::new(),
            turn: Value::Null,
            last: Value::Null,
            page: None,
            reply: Value::Null,
            nonce,
            started,
            deadline: started,
            retry_first: false,
            sse: Sse::default(),
            live: Live::default(),
            out: Vec::new(),
        }
    }

    // A new search. Web search never fails a turn: a provider without one answers without it, the first
    // answer says so, and the conversation keeps web off so follow-ups don't say it again.
    pub fn start(mut cfg: Cfg, meta: Meta, key: String, nonce: String) -> Self {
        let no_web = cfg.web && provider::known(&cfg.provider) && !provider::web_search(&cfg.provider);
        if no_web {
            cfg.web = false;
        }
        let mut t = Turn::new(cfg, meta, key, nonce);
        if no_web {
            t.quiet.push(NO_WEB.into());
        }
        t
    }

    // A follow-up or a Retry on a page. page: the page's data as it is now, so the new turn goes after
    // whatever it shows, including turns that failed after the conversation was saved; a pending turn is a turn that
    // died and is dropped, a retried one is replaced. Follow-ups keep the first question's model, effort, system
    // prompt, web search, fallback and files.
    pub fn follow(conv: &Value, page: Option<Value>, f: &Follow, key: String, key_error: String) -> Result<Self, Refused> {
        let page = page.filter(|p| p["kind"] == "answer").unwrap_or_else(|| conv["page"].clone());
        if !page.is_object() {
            return Err(String::from("this answer can't be followed up").into());
        }
        let mut cfg = Cfg::from_json(&conv["cfg"]);
        cfg.key_error = key_error;
        let mut meta = Meta::from_json(&conv["meta"]);
        meta.file = f.file.to_string();
        let nonce = if f.nonce.is_empty() { disk::nonce() } else { f.nonce.to_string() };
        let mut t = Turn::new(cfg, meta, key, nonce);
        t.history = conv["messages"].as_array().cloned().unwrap_or_default();
        let turns: Vec<Value> = page["followups"]
            .as_array()
            .map(|a| a.iter().filter(|t| !js_truthy(&t["pending"]) && !(!f.retry.is_empty() && t["nonce"] == f.retry)).cloned().collect())
            .unwrap_or_default();
        t.prev = page.clone();
        t.prev["followups"] = Value::Array(turns);
        if !f.retry.is_empty() && page["nonce"] == f.retry {
            // The first answer failed: asked again with its own message and files (kept in the conversation for this)
            t.retry_first = true;
            t.history.clear();
            return Ok(t);
        }
        // A stopped turn's messages are in the conversation; asked again, they leave it
        if !f.retry.is_empty() && conv["lastNonce"] == f.retry && t.history.len() >= 2 {
            t.history.truncate(t.history.len() - 2);
        }
        t.cfg.user_msg = f.question.to_string();
        t.cfg.parts = t.attach(f, &page)?;
        t.follow = Some((f.question.to_string(), f.created.to_string()));
        Ok(t)
    }

    // A follow-up's own files: new ones are numbered on from the conversation's (earlier turns keep their numbers, and
    // every request sends them all again); a Retry without new ones asks with the files of the turn it replaces. One
    // that can't be read: the page names it, the log gives its number.
    fn attach(&mut self, f: &Follow, page: &Value) -> Result<Vec<Value>, Refused> {
        let (named, first) = if !f.files.is_empty() {
            let first = self.cfg.files.len();
            self.cfg.files.extend(f.files.iter().map(|(_, p)| p.to_string_lossy().into_owned()));
            (f.files.to_vec(), first)
        } else {
            let old = page["followups"].as_array().and_then(|a| a.iter().find(|t| !f.retry.is_empty() && t["nonce"] == f.retry));
            let nums: Vec<usize> = old.and_then(|t| t["fileNums"].as_array()).into_iter().flatten().filter_map(Value::as_u64).map(|n| n as usize).collect();
            let all = &self.cfg.files;
            if nums.is_empty() || nums.iter().any(|n| *n == 0 || *n > all.len()) || nums.windows(2).any(|w| w[1] != w[0] + 1) {
                return Ok(Vec::new());
            }
            let names = old.map_or(&Value::Null, |t| &t["files"]);
            let named = nums.iter().enumerate().map(|(i, n)| {
                let path = PathBuf::from(&all[n - 1]);
                (names[i].as_str().map_or_else(|| request::file_name(&path), String::from), path)
            });
            (named.collect::<Vec<_>>(), nums[0] - 1)
        };
        if named.is_empty() {
            return Ok(Vec::new());
        }
        self.files = (named.iter().map(|(n, _)| n.clone()).collect(), (first + 1..=first + named.len()).collect());
        self.note_unread(&named);
        let mut parts = Vec::new();
        for (i, one) in named.chunks(1).enumerate() {
            let n = first + i;
            let got = provider::attach_named(&self.cfg.provider, one, true, n).map_err(|e| {
                let why = e.strip_prefix(&format!("{}: ", one[0].0)).unwrap_or("it can't be read");
                Refused { log: format!("attachment {}: {why}", n + 1), page: e }
            })?;
            parts.extend(got);
        }
        Ok(parts)
    }

    // A local model gets text and images only: what it can't read is left out, and the answer says so
    pub fn note_unread(&mut self, named: &[(String, PathBuf)]) {
        let who = if self.cfg.provider_name.is_empty() { "This model" } else { &self.cfg.provider_name };
        let notes: Vec<String> =
            provider::unread(&self.cfg.provider, named).iter().map(|n| format!("{n} wasn't sent: {who} reads only images and text.")).collect();
        self.notes.extend(notes);
    }

    // A first answer asked again with no message of its own: what its page shows. A writing turn's only: on a generating
    // route those words would be drawn, and paid for
    pub fn fill_retry(&mut self) {
        if self.retry_first && self.cfg.user_msg.is_empty() {
            self.cfg.user_msg = Some(self.meta.question.clone()).filter(|q| !q.is_empty()).unwrap_or_else(|| "Explain the selected text.".into());
        }
    }

    // Under the answer, after it's done
    pub fn note(&mut self, text: String) {
        self.notes.push(text);
    }

    // The files Claude's code execution made in this turn (bash_code_execution_tool_result, the older
    // code_execution_tool_result): their Files API ids, in order
    pub fn made_ids(&self) -> Vec<String> {
        let results = self.content.iter().filter(|b| str_of(&b["type"]).ends_with("code_execution_tool_result"));
        results.flat_map(made_in).collect()
    }

    // One fetched: {mime, data (base64), name}; it shows in the page where its result came
    pub fn set_made(&mut self, id: &str, media: Value) {
        self.made.insert(id.to_string(), media);
    }

    pub fn files_headers(&self) -> Vec<(String, String)> {
        request::files_headers(&self.key)
    }

    // The turn's own deadline (ms from its start); the page waits a little longer than this
    pub fn set_deadline(&mut self, ms: u64) {
        self.deadline = self.started + ms;
    }

    pub fn is_follow(&self) -> bool {
        self.follow.is_some()
    }

    // 0 = the first answer, n = the n-th follow-up
    pub fn turn_index(&self) -> usize {
        match self.follow {
            Some(_) => self.prev["followups"].as_array().map_or(0, Vec::len) + 1,
            None => 0,
        }
    }

    pub fn precheck(&self) -> Option<String> {
        request::precheck(&self.cfg, &self.key)
    }

    pub fn url(&self) -> String {
        request::url(&self.cfg)
    }

    pub fn headers(&self) -> Vec<(String, String)> {
        request::headers(&self.cfg, &self.key)
    }

    // A pause_turn continuation sends the paused content back
    pub fn body(&self) -> Value {
        request::body(&self.cfg, &self.history, if self.cfg.anthropic() { &self.content } else { &[] })
    }

    // The same for the Antigravity CLI: content blocks, the earlier turns first
    pub fn agent_prompt(&self) -> Vec<Value> {
        antigravity::blocks(&self.history, &request::user_message(&self.cfg), &disk::nonce())
    }

    pub fn forget_key(&mut self) {
        self.key.clear();
    }

    // A built-in model's server, started for this turn: its address and its key (both for this turn only)
    pub fn set_server(&mut self, base: &str, key: &str) {
        self.cfg.base = base.to_string();
        self.key = key.to_string();
    }

    // --- A generating model's turn (generate.rs): one call, no stream ---

    pub fn endpoint(&self) -> Endpoint {
        Endpoint { base: self.cfg.base.clone(), key: self.key.clone(), why: self.cfg.key_error.clone() }
    }

    // A first question is the step's instruction and its message; a follow-up is the new words alone, on the picture it
    // goes on from (make_inputs)
    pub fn make_prompt(&self) -> String {
        if self.is_follow() {
            self.cfg.user_msg.clone()
        } else {
            generate::prompt_of(&self.cfg.system, &self.cfg.user_msg)
        }
    }

    // What goes with the prompt: the picture a follow-up goes on from, this turn's own files (the conversation's aren't
    // sent again: the model has no conversation), then its Screenshots, from memory (N42)
    pub fn make_inputs(&self, takes_images: bool, shots: &[Vec<u8>], page: &Path) -> Result<Vec<Input>, String> {
        let files: Vec<PathBuf> = if self.is_follow() {
            self.files.1.iter().filter_map(|n| self.cfg.files.get(n - 1)).map(PathBuf::from).collect()
        } else {
            self.cfg.files.iter().map(PathBuf::from).collect()
        };
        let shots: Vec<&[u8]> = shots.iter().map(Vec::as_slice).collect();
        let mut all: Vec<Input> = self.prev_picture(page).filter(|_| takes_images).into_iter().collect();
        all.extend(generate::inputs(&files, &shots)?);
        Ok(all)
    }

    // The last picture of the newest earlier turn that made one (a failed turn made none)
    fn prev_picture(&self, page: &Path) -> Option<Input> {
        if !self.is_follow() {
            return None;
        }
        let turns = self.prev["followups"].as_array().into_iter().flatten().rev().chain(std::iter::once(&self.prev));
        let picture = |p: &Value| Some(&p["m"]).filter(|m| generate::is_picture(str_of(&m["mime"]))).cloned();
        let m = turns.filter_map(|t| t["parts"].as_array()).find_map(|p| p.iter().rev().find_map(picture))?;
        let mime = str_of(&m["mime"]).to_string();
        if let Some(data) = m["data"].as_str() {
            return Some(Input { mime, data: data.to_string() });
        }
        let name = m["made"].as_str().filter(|n| qsguard::plain_name(n))?;
        let bytes = std::fs::read(disk::sibling(page, ".files").join(name)).ok()?;
        Some(Input { mime, data: disk::base64(&bytes) })
    }

    // The reply, as add leaves a streamed one: its text and outputs as pushes and page parts, and what the conversation
    // keeps of it, so continues() holds and Retry and follow-ups work. An output that can't be kept is said under the answer.
    pub fn set_generated(&mut self, mut reply: Reply, page: &Path) {
        let mut parts = Vec::new();
        if !reply.text.is_empty() {
            self.text(&reply.text);
            parts.push(json!({"t": reply.text, "c": []}));
        }
        let mut left = made::MAX_ALL;
        for o in &mut reply.outputs {
            match media_of(o, page, &mut left) {
                Ok(m) => {
                    self.media(m.clone());
                    parts.push(json!({"t": "", "c": [], "m": m}));
                }
                Err(note) => self.note(note),
            }
        }
        self.page = Some((Vec::new(), Vec::new(), parts));
        let said = made_said(reply.outputs.first().map_or("", |o| o.mime.as_str()));
        self.reply = json!({"role": "assistant", "content": if reply.text.is_empty() { said } else { reply.text.as_str() }});
        self.model = self.cfg.model.clone();
        self.stop = "end_turn".into();
        self.outputs = reply.outputs;
    }

    pub fn take_outputs(&mut self) -> Vec<Output> {
        std::mem::take(&mut self.outputs)
    }

    // --- Streaming ---

    // One request starts: the first, a retry (fresh: what the failed one showed is forgotten) or a continuation
    pub fn stream_begin(&mut self, fresh: bool) {
        if fresh {
            self.live = Live::default();
        }
        self.sse = Sse::default();
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for ev in self.sse.parser.feed(bytes) {
            self.dispatch(&ev.event, &ev.data);
        }
    }

    fn dispatch(&mut self, name: &str, data: &str) {
        if data == "[DONE]" {
            self.sse.ended = true;
            return;
        }
        let Ok(ev) = serde_json::from_str::<Value>(data) else { return };
        if js_truthy(&ev["error"]) && !self.cfg.anthropic() {
            let e = &ev["error"];
            self.sse.error = e["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("error").to_string();
            self.sse.error_type = [&e["status"], &e["type"]].iter().find_map(|v| v.as_str().filter(|s| !s.is_empty())).unwrap_or("").to_string();
            return;
        }
        if self.cfg.google() {
            self.gemini_event(&ev);
        } else if self.cfg.openai() {
            self.openai_event(&ev);
        } else {
            let kind = if name.is_empty() { str_of(&ev["type"]).to_string() } else { name.to_string() };
            self.claude_event(&kind, &ev);
        }
    }

    fn op(&mut self, op: Value) {
        let kind = str_of(&op["op"]).to_string();
        // Consecutive text deltas go out as one
        if kind == "delta" && op.get("t").is_some() && op.get("c").is_none() {
            if let Some(last) = self.out.last_mut().filter(|l| l["op"] == "delta" && l.get("c").is_none()) {
                let t = str_of(&last["t"]).to_string() + str_of(&op["t"]);
                last["t"] = t.into();
                return;
            }
        }
        if kind == "status" {
            if op["phase"] == self.live.phase.as_str() && !js_truthy(&op["query"]) {
                return;
            }
            self.live.phase = str_of(&op["phase"]).to_string();
        }
        if kind == "delta" || kind == "media" {
            self.live.shown = true;
        }
        self.out.push(op);
    }

    fn status(&mut self, phase: &str) {
        self.op(json!({"op": "status", "phase": phase}));
    }

    fn text(&mut self, t: &str) {
        if t.is_empty() {
            return;
        }
        if self.live.phase != "writing" {
            self.status("writing");
        }
        self.op(json!({"op": "delta", "t": t}));
    }

    // An image (or other file) the model made, between the text around it
    fn media(&mut self, m: Value) {
        if self.live.phase != "writing" {
            self.status("writing");
        }
        self.op(json!({"op": "media", "m": m}));
    }

    fn live_source(&mut self, url: &str, title: &str, age: &str) -> Option<usize> {
        if url.is_empty() {
            return None;
        }
        let l = &mut self.live;
        if !l.by_url.contains_key(url) {
            l.by_url.insert(url.to_string(), l.sources.len());
            let title = if title.is_empty() { url } else { title };
            l.sources.push(json!({"url": url, "title": title, "host": request::host(url), "age": age}));
        }
        l.by_url.get(url).copied()
    }

    // The page gets the sources as they are when the pushes go out
    fn live_sources(&mut self) {
        self.op(json!({"op": "sources"}));
    }

    fn claude_event(&mut self, kind: &str, ev: &Value) {
        let index = ev["index"].as_u64().unwrap_or(0) as usize;
        match kind {
            "message_start" => {
                self.sse.msg = if ev["message"].is_object() { ev["message"].clone() } else { json!({}) };
                self.sse.usage = self.sse.msg["usage"].as_object().cloned().unwrap_or_default();
            }
            "content_block_start" => {
                let mut b = if ev["content_block"].is_object() { ev["content_block"].clone() } else { json!({}) };
                let t = str_of(&b["type"]).to_string();
                match t.as_str() {
                    "server_tool_use" => {
                        b["_json"] = "".into();
                        if !js_truthy(&b["input"]) {
                            b["input"] = json!({});
                        }
                    }
                    "web_search_tool_result" => self.claude_results(&b),
                    _ => {}
                }
                if self.sse.blocks.len() <= index {
                    self.sse.blocks.resize(index + 1, None);
                }
                let text = str_of(&b["text"]).to_string();
                self.sse.blocks[index] = Some(b);
                match t.as_str() {
                    "text" => self.text(&text),
                    "thinking" | "redacted_thinking" => self.status("thinking"),
                    _ => {}
                }
            }
            "content_block_delta" => {
                let d = &ev["delta"];
                let Some(Some(b)) = self.sse.blocks.get_mut(index) else { return };
                let append = |b: &mut Value, k: &str, s: &str| {
                    let v = str_of(&b[k]).to_string() + s;
                    b[k] = v.into();
                };
                match str_of(&d["type"]) {
                    "text_delta" => {
                        let t = str_of(&d["text"]).to_string();
                        append(b, "text", &t);
                        self.text(&t);
                    }
                    "thinking_delta" => append(b, "thinking", str_of(&d["thinking"])),
                    "signature_delta" => b["signature"] = d["signature"].clone(),
                    "input_json_delta" => append(b, "_json", str_of(&d["partial_json"])),
                    "citations_delta" => {
                        if !b["citations"].is_array() {
                            b["citations"] = json!([]);
                        }
                        if let Some(c) = b["citations"].as_array_mut() {
                            c.push(d["citation"].clone());
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let Some(Some(b)) = self.sse.blocks.get_mut(index) else { return };
                let mut query = None;
                if let Some(raw) = b.as_object_mut().and_then(|o| o.remove("_json")) {
                    if let Ok(input) = serde_json::from_str::<Value>(str_of(&raw)) {
                        b["input"] = input;
                    }
                    if b["type"] == "server_tool_use" && b["name"] == "web_search" {
                        let q = b["input"]["query"].as_str().unwrap_or("").to_string();
                        query = Some((str_of(&b["id"]).to_string(), q));
                    }
                }
                let cites: Vec<(String, String)> = match b["citations"].as_array() {
                    Some(c) if b["type"] == "text" && !c.is_empty() => {
                        c.iter().map(|c| (str_of(&c["url"]).to_string(), str_of(&c["title"]).to_string())).collect()
                    }
                    _ => Vec::new(),
                };
                let cited = !cites.is_empty();
                if let Some((id, q)) = query {
                    self.live.by_id.insert(id, self.live.queries.len());
                    self.live.queries.push(json!({"query": q, "results": [], "error": ""}));
                    self.op(json!({"op": "status", "phase": "searching", "query": q}));
                }
                if cited {
                    let mut idx: Vec<usize> = Vec::new();
                    for (url, title) in cites {
                        if let Some(i) = self.live_source(&url, &title, "") {
                            if !idx.contains(&i) {
                                idx.push(i);
                            }
                        }
                    }
                    self.live_sources();
                    self.op(json!({"op": "delta", "c": idx}));
                }
            }
            "message_delta" => {
                let d = &ev["delta"];
                if let Some(s) = d["stop_reason"].as_str().filter(|s| !s.is_empty()) {
                    self.sse.stop = s.to_string();
                }
                if js_truthy(&d["stop_details"]) {
                    self.sse.stop_details = d["stop_details"].clone();
                }
                if let Some(u) = ev["usage"].as_object() {
                    for (k, v) in u.iter().filter(|(_, v)| !v.is_null()) {
                        self.sse.usage.insert(k.clone(), v.clone());
                    }
                }
            }
            "message_stop" => self.sse.ended = true,
            "error" => {
                self.sse.error = ev["error"]["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("error").to_string();
                self.sse.error_type = str_of(&ev["error"]["type"]).to_string();
            }
            _ => {}
        }
    }

    fn claude_results(&mut self, b: &Value) {
        let target = self.live.by_id.get(str_of(&b["tool_use_id"])).copied();
        if let Some(list) = b["content"].as_array() {
            for res in list.iter().filter(|r| r["type"] == "web_search_result") {
                if let (Some(i), Some(t)) = (self.live_source(str_of(&res["url"]), str_of(&res["title"]), str_of(&res["page_age"])), target) {
                    if let Some(r) = self.live.queries[t]["results"].as_array_mut() {
                        r.push(i.into());
                    }
                }
            }
        } else if let (Some(t), true) = (target, b["content"].is_object()) {
            let code = b["content"]["error_code"].as_str().filter(|c| !c.is_empty()).unwrap_or("error");
            self.live.queries[t]["error"] = code.into();
        }
        self.live_sources();
        self.status("thinking");
    }

    // Gemini: each event is a GenerateContentResponse holding the new parts; usage is the running total
    fn gemini_event(&mut self, r: &Value) {
        let cand = &r["candidates"][0];
        if let Some(parts) = cand["content"]["parts"].as_array() {
            for p in parts {
                let thought = js_truthy(&p["thought"]);
                if thought {
                    self.status("thinking");
                } else if let Some(t) = p["text"].as_str().filter(|t| !t.is_empty()) {
                    self.text(t);
                } else if let Some(m) = inline_media(p) {
                    self.media(m);
                }
                // Text runs are joined; a thought signature stays on the text it came with
                let joins = p.get("text").is_some()
                    && self
                        .sse
                        .parts
                        .last()
                        .is_some_and(|l| l.get("text").is_some() && !js_truthy(&l["thoughtSignature"]) && js_truthy(&l["thought"]) == thought);
                match self.sse.parts.last_mut() {
                    Some(last) if joins => {
                        let t = str_of(&last["text"]).to_string() + str_of(&p["text"]);
                        last["text"] = t.into();
                        if js_truthy(&p["thoughtSignature"]) {
                            last["thoughtSignature"] = p["thoughtSignature"].clone();
                        }
                    }
                    _ => self.sse.parts.push(p.clone()),
                }
            }
        }
        if let Some(f) = cand["finishReason"].as_str().filter(|f| !f.is_empty()) {
            self.sse.finish = f.to_string();
        }
        if js_truthy(&cand["groundingMetadata"]) {
            let g = cand["groundingMetadata"].clone();
            let queries: Vec<String> = g["webSearchQueries"].as_array().map(|q| q.iter().map(|q| str_of(q).to_string()).collect()).unwrap_or_default();
            if !queries.is_empty() && self.live.queries.is_empty() {
                self.op(json!({"op": "status", "phase": "searching", "query": queries[0]}));
            }
            if let Some(chunks) = g["groundingChunks"].as_array().filter(|c| !c.is_empty()) {
                for c in chunks {
                    let (uri, title) = (str_of(&c["web"]["uri"]), str_of(&c["web"]["title"]));
                    if let Some(at) = self.live_source(uri, title, "") {
                        self.live.sources[at]["host"] = if title.is_empty() { request::host(uri) } else { title.to_string() }.into();
                    }
                }
                self.live.queries = queries.iter().map(|q| json!({"query": q, "results": [], "error": ""})).collect();
                self.live_sources();
            }
            self.sse.grounding = Some(g);
        }
        if js_truthy(&r["usageMetadata"]) {
            self.sse.g_usage = Some(r["usageMetadata"].clone());
        }
        if let Some(m) = r["modelVersion"].as_str().filter(|m| !m.is_empty()) {
            self.sse.g_model = m.to_string();
        }
        if js_truthy(&r["promptFeedback"]) {
            self.sse.feedback = Some(r["promptFeedback"].clone());
        }
    }

    fn openai_event(&mut self, r: &Value) {
        if let Some(m) = r["model"].as_str().filter(|m| !m.is_empty()) {
            self.sse.o_model = m.to_string();
        }
        if js_truthy(&r["usage"]) {
            self.sse.o_usage = Some(r["usage"].clone());
        }
        let ch = &r["choices"][0];
        if ch.is_null() {
            return;
        }
        // A local thinking model streams its reasoning first (Ollama: reasoning, llama.cpp: reasoning_content); not kept
        let d = &ch["delta"];
        if [&d["reasoning"], &d["reasoning_content"]].iter().any(|r| r.as_str().is_some_and(|r| !r.is_empty())) && self.live.phase != "writing" {
            self.status("thinking");
        }
        if let Some(t) = ch["delta"]["content"].as_str().filter(|t| !t.is_empty()) {
            self.sse.text.push_str(t);
            self.text(t);
        }
        if let Some(t) = ch["delta"]["refusal"].as_str().filter(|t| !t.is_empty()) {
            self.sse.refusal.push_str(t);
        }
        if let Some(f) = ch["finish_reason"].as_str().filter(|f| !f.is_empty()) {
            self.sse.finish = f.to_string();
        }
    }

    // The Antigravity CLI's answer as it comes. A search is only said: its links are in the answer's text
    pub fn agent_said(&mut self, said: antigravity::Said) {
        match said {
            antigravity::Said::Text(t) => {
                self.sse.text.push_str(t);
                self.text(t);
            }
            antigravity::Said::Thinking => self.status("thinking"),
            antigravity::Said::Searching => {
                self.usage.searches += 1;
                self.status("searching");
            }
        }
    }

    // It ended ("" = by an error or Stop: what arrived is kept)
    pub fn agent_end(&mut self, stop: &str, usage: &Value) {
        self.page = Some((vec![], vec![], vec![json!({"t": self.sse.text, "c": []})]));
        self.reply = json!({"role": "assistant", "content": self.sse.text});
        self.usage.input = u(&usage["inputTokens"]);
        self.usage.output = u(&usage["outputTokens"]); // (its thoughtTokens are in them)
        self.usage.cache_read = u(&usage["cachedReadTokens"]);
        self.model = self.cfg.model.clone();
        self.stop = match stop {
            "refusal" => "refusal",
            "max_tokens" | "max_turn_requests" => "max_tokens",
            _ => "end_turn",
        }
        .into();
    }

    // The ops queued since the last call, as pushes for the page
    pub fn take(&mut self) -> Vec<Value> {
        let turn = self.turn_index();
        let out = std::mem::take(&mut self.out);
        out.into_iter()
            .map(|mut op| {
                if op["op"] == "sources" {
                    op["sources"] = Value::Array(self.live.sources.clone());
                    op["queries"] = Value::Array(self.live.queries.clone());
                }
                op["cmd"] = "qs-stream".into();
                op["file"] = self.meta.file.clone().into();
                op["nonce"] = self.nonce.clone().into();
                op["turn"] = turn.into();
                op
            })
            .collect()
    }

    // A status push (waiting, retrying) that also carries the turn's deadline, so the page knows how long to wait
    pub fn status_op(&self, phase: &str, note: &str) -> Value {
        json!({"cmd": "qs-stream", "op": "status", "file": self.meta.file, "nonce": self.nonce, "turn": self.turn_index(), "phase": phase,
               "note": note, "deadline": self.deadline})
    }

    // Did the page get any of the answer's text yet? (Then a failed request isn't retried: its error shows instead.)
    pub fn shown(&self) -> bool {
        self.live.shown
    }

    pub fn stream_error(&self) -> &str {
        &self.sse.error
    }

    pub fn stream_retryable(&self) -> bool {
        request::stream_retryable(&self.sse.error_type)
    }

    // Did the response end properly? (A cut connection ends without message_stop / finishReason / [DONE]; Gemini's
    // blocked prompt has only promptFeedback's blockReason, a refusal.)
    pub fn stream_complete(&self) -> bool {
        if self.cfg.google() {
            !self.sse.finish.is_empty() || self.sse.feedback.as_ref().is_some_and(|f| f["blockReason"].as_str().is_some_and(|b| !b.is_empty()))
        } else if self.cfg.openai() {
            self.sse.ended || !self.sse.finish.is_empty()
        } else {
            self.sse.ended
        }
    }

    // The streamed response, assembled; returns the stop reason like add()
    pub fn stream_end(&mut self) -> String {
        for ev in self.sse.parser.finish() {
            self.dispatch(&ev.event, &ev.data);
        }
        let s = &self.sse;
        let r = if self.cfg.google() {
            let mut cand = json!({"content": {"role": "model", "parts": s.parts}, "finishReason": s.finish});
            if let Some(g) = &s.grounding {
                cand["groundingMetadata"] = g.clone();
            }
            json!({"candidates": [cand], "usageMetadata": s.g_usage.clone().unwrap_or_else(|| json!({})), "modelVersion": s.g_model,
                   "promptFeedback": s.feedback.clone().unwrap_or(Value::Null)})
        } else if self.cfg.openai() {
            let refusal = if s.refusal.is_empty() { Value::Null } else { s.refusal.clone().into() };
            json!({"choices": [{"message": {"content": s.text, "refusal": refusal}, "finish_reason": s.finish}],
                   "usage": s.o_usage.clone().unwrap_or_else(|| json!({})), "model": s.o_model})
        } else {
            let blocks: Vec<Value> = s
                .blocks
                .iter()
                .flatten()
                .map(|b| {
                    let mut b = b.clone();
                    if let Some(raw) = b.as_object_mut().and_then(|o| o.remove("_json")) {
                        if let Ok(input) = serde_json::from_str::<Value>(str_of(&raw)) {
                            b["input"] = input;
                        }
                    }
                    b
                })
                .collect();
            let stop = if !s.stop.is_empty() {
                s.stop.as_str()
            } else if s.ended {
                "end_turn"
            } else {
                ""
            };
            json!({"content": blocks, "stop_reason": stop, "stop_details": s.stop_details, "model": str_of(&s.msg["model"]), "usage": s.usage})
        };
        self.add(&r)
    }

    // A whole (non-streamed) response; streamed ones are assembled into the same shape by stream_end
    pub fn add(&mut self, r: &Value) -> String {
        if self.cfg.google() {
            return self.add_gemini(r);
        }
        if self.cfg.openai() {
            return self.add_openai(r);
        }
        if let Some(c) = r["content"].as_array() {
            self.content.extend(c.iter().cloned());
        }
        self.stop = str_of(&r["stop_reason"]).to_string();
        self.stop_details = if js_truthy(&r["stop_details"]) { r["stop_details"].clone() } else { Value::Null };
        self.model = r["model"].as_str().filter(|m| !m.is_empty()).unwrap_or(&self.cfg.model).to_string();
        let us = &r["usage"];
        self.usage.input += u(&us["input_tokens"]) + u(&us["cache_read_input_tokens"]) + u(&us["cache_creation_input_tokens"]);
        self.usage.cache_read += u(&us["cache_read_input_tokens"]);
        self.usage.cache_write += u(&us["cache_creation_input_tokens"]);
        self.usage.output += u(&us["output_tokens"]);
        self.usage.searches += u(&us["server_tool_use"]["web_search_requests"]);
        self.stop.clone()
    }

    fn add_gemini(&mut self, r: &Value) -> String {
        let cand = &r["candidates"][0];
        let cparts = cand["content"]["parts"].as_array().cloned().unwrap_or_default();
        let (mut text, mut media) = (String::new(), Vec::new());
        for p in cparts.iter().filter(|p| !js_truthy(&p["thought"])) {
            if let Some(t) = p["text"].as_str() {
                text.push_str(t);
            } else if let Some(m) = inline_media(p) {
                media.push((text.len(), m));
            }
        }

        // A chunk's title is the site's domain; its uri is a redirect to the page
        let g = &cand["groundingMetadata"];
        let chunks = g["groundingChunks"].as_array().cloned().unwrap_or_default();
        let mut sources = Vec::new();
        for c in &chunks {
            let (uri, title) = (str_of(&c["web"]["uri"]), str_of(&c["web"]["title"]));
            let host = if title.is_empty() { request::host(uri) } else { title.to_string() };
            sources.push(json!({"url": uri, "title": if title.is_empty() { uri } else { title }, "host": host, "age": ""}));
        }
        let all: Vec<usize> = (0..chunks.len()).collect();
        // Gemini doesn't say which query found which source: the first query lists them all
        let q = g["webSearchQueries"].as_array().cloned().unwrap_or_default();
        let queries: Vec<Value> =
            q.iter().enumerate().map(|(i, q)| json!({"query": q, "results": if i == 0 { all.clone() } else { vec![] }, "error": ""})).collect();

        // A support's endIndex counts UTF-8 bytes; inside a character it means the character's end
        let end_of = |bytes: u64| {
            let mut b = (bytes as usize).min(text.len());
            while !text.is_char_boundary(b) {
                b += 1;
            }
            b
        };
        let mut supports = g["groundingSupports"].as_array().cloned().unwrap_or_default();
        supports.sort_by_key(|s| u(&s["segment"]["endIndex"]));
        let mut parts: Vec<Value> = Vec::new();
        let mut pos = 0;
        for s in &supports {
            let end = end_of(u(&s["segment"]["endIndex"]));
            if end > pos {
                parts.push(json!({"t": &text[pos..end], "c": []}));
                pos = end;
            }
            if let Some(cites) = parts.last_mut().and_then(|p| p["c"].as_array_mut()) {
                for i in s["groundingChunkIndices"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                    if (i as usize) < sources.len() && !cites.contains(&i.into()) {
                        cites.push(i.into());
                    }
                }
            }
        }
        if pos < text.len() || parts.is_empty() {
            parts.push(json!({"t": &text[pos..], "c": []}));
        }
        let parts = place_media(parts, media);
        self.reply = json!({"role": "model", "parts": if cparts.is_empty() { vec![json!({"text": text})] } else { cparts }});
        self.page = Some((queries, sources, parts));

        let us = &r["usageMetadata"];
        self.usage.input += u(&us["promptTokenCount"]) + u(&us["toolUsePromptTokenCount"]);
        self.usage.output += u(&us["candidatesTokenCount"]) + u(&us["thoughtsTokenCount"]);
        self.usage.cache_read += u(&us["cachedContentTokenCount"]);
        self.usage.searches += q.len() as u64;
        self.model = r["modelVersion"].as_str().filter(|m| !m.is_empty()).unwrap_or(&self.cfg.model).to_string();
        let block = r["promptFeedback"]["blockReason"].as_str().filter(|b| !b.is_empty());
        let reason = cand["finishReason"].as_str().filter(|f| !f.is_empty()).or(block.map(|_| "SAFETY")).unwrap_or("");
        self.stop = match reason {
            "MAX_TOKENS" => "max_tokens",
            "SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII" | "RECITATION" => "refusal",
            _ => "end_turn",
        }
        .into();
        self.stop_details = if self.stop == "refusal" { json!({"category": block.unwrap_or(reason).to_lowercase().replace('_', " ")}) } else { Value::Null };
        self.stop.clone()
    }

    fn add_openai(&mut self, r: &Value) -> String {
        let ch = &r["choices"][0];
        let m = &ch["message"];
        let (content, refusal) = (str_of(&m["content"]), str_of(&m["refusal"]));
        let shown = if content.is_empty() { refusal } else { content };
        self.page = Some((vec![], vec![], vec![json!({"t": shown, "c": []})]));
        self.reply = json!({"role": "assistant", "content": content});
        let us = &r["usage"];
        self.usage.input += u(&us["prompt_tokens"]);
        self.usage.output += u(&us["completion_tokens"]);
        self.usage.cache_read += u(&us["prompt_tokens_details"]["cached_tokens"]);
        self.model = r["model"].as_str().filter(|m| !m.is_empty()).unwrap_or(&self.cfg.model).to_string();
        self.stop = if !refusal.is_empty() {
            "refusal"
        } else if ch["finish_reason"] == "length" {
            "max_tokens"
        } else {
            "end_turn"
        }
        .into();
        self.stop.clone()
    }

    // --- What the turn leaves ---

    // The answer as an assistant message in the provider's format (Gemini's parts keep their thought signatures).
    // Claude: a cut-off or stopped turn can end in a search without its result, a thinking block without its
    // signature or an empty text block; they're dropped so the next request is valid.
    fn reply_message(&self) -> Option<Value> {
        if !self.cfg.anthropic() {
            return Some(self.reply.clone()).filter(js_truthy);
        }
        let done: Vec<&str> = self.content.iter().filter_map(|b| b["tool_use_id"].as_str()).collect();
        let out: Vec<Value> = self
            .content
            .iter()
            .filter(|b| !(b["type"] == "server_tool_use" && !done.contains(&str_of(&b["id"]))))
            .filter(|b| !(b["type"] == "thinking" && !js_truthy(&b["signature"])))
            .filter(|b| !(b["type"] == "text" && str_of(&b["text"]).is_empty()))
            .cloned()
            .collect();
        (!out.is_empty()).then(|| json!({"role": "assistant", "content": out}))
    }

    // The turn can be followed up: it ended with an answer, also one cut off at the length or search limit (the user
    // can ask it to go on), or stopped with some text; never after another error or a refusal
    fn continues(&self) -> bool {
        let error = str_of(&self.turn["error"]);
        let wrote = self.turn["parts"].as_array().is_some_and(|p| p.iter().any(|p| !str_of(&p["t"]).is_empty()));
        let ok = if error.is_empty() {
            matches!(self.stop.as_str(), "end_turn" | "max_tokens" | "pause_turn")
        } else {
            error == STOPPED && self.stop != "refusal" && wrote
        };
        ok && self.reply_message().is_some()
    }

    // The page data for the finished turn. Drops encrypted search payloads and thinking signatures, which make up most
    // of the raw response. retry: the error is worth trying again (the page offers Retry).
    pub fn page(&mut self, elapsed_ms: u64, error: &str, retry: bool) -> Value {
        let (mut queries, mut sources, mut parts) = self.page.clone().unwrap_or_default();
        let mut by_id: HashMap<String, usize> = HashMap::new();
        let mut by_url: HashMap<String, usize> = HashMap::new();
        let mut source = |sources: &mut Vec<Value>, url: &str, title: &str, age: &str| -> Option<usize> {
            if url.is_empty() {
                return None;
            }
            Some(*by_url.entry(url.to_string()).or_insert_with(|| {
                sources.push(json!({"url": url, "title": if title.is_empty() { url } else { title }, "host": request::host(url), "age": age}));
                sources.len() - 1
            }))
        };
        // The search results in the order Claude numbers them for its tags: the conversation's, then this turn's
        let results: Vec<(String, String)> =
            (self.history.iter().filter(|m| m["role"] == "assistant").flat_map(|m| m["content"].as_array().into_iter().flatten()))
                .chain(self.content.iter())
                .filter(|b| b["type"] == "web_search_tool_result")
                .flat_map(|b| b["content"].as_array().into_iter().flatten())
                .filter(|r| r["type"] == "web_search_result")
                .map(|r| (str_of(&r["url"]).to_string(), str_of(&r["title"]).to_string()))
                .collect();
        for b in &self.content {
            match str_of(&b["type"]) {
                "server_tool_use" if b["name"] == "web_search" => {
                    by_id.insert(str_of(&b["id"]).to_string(), queries.len());
                    queries.push(json!({"query": b["input"]["query"].as_str().unwrap_or(""), "results": [], "error": ""}));
                }
                "web_search_tool_result" => {
                    let target = by_id.get(str_of(&b["tool_use_id"])).copied();
                    if let Some(list) = b["content"].as_array() {
                        for res in list.iter().filter(|r| r["type"] == "web_search_result") {
                            let idx = source(&mut sources, str_of(&res["url"]), str_of(&res["title"]), str_of(&res["page_age"]));
                            if let (Some(i), Some(t)) = (idx, target) {
                                if let Some(r) = queries[t]["results"].as_array_mut() {
                                    r.push(i.into());
                                }
                            }
                        }
                    } else if let (Some(t), true) = (target, b["content"].is_object()) {
                        queries[t]["error"] = b["content"]["error_code"].as_str().filter(|c| !c.is_empty()).unwrap_or("error").into();
                    }
                }
                "text" => {
                    let mut cites: Vec<usize> = Vec::new();
                    for c in b["citations"].as_array().into_iter().flatten() {
                        if let Some(i) = source(&mut sources, str_of(&c["url"]), str_of(&c["title"]), "") {
                            if !cites.contains(&i) {
                                cites.push(i);
                            }
                        }
                    }
                    // its own citations end the block; tags left as text cite their pieces
                    let pieces = literal_cites(str_of(&b["text"]));
                    let last = pieces.len() - 1;
                    for (k, (t, docs)) in pieces.into_iter().enumerate() {
                        let mut c: Vec<usize> = Vec::new();
                        for d in docs {
                            if let Some(i) = results.get(d).and_then(|(url, title)| source(&mut sources, url, title, "")) {
                                if !c.contains(&i) {
                                    c.push(i);
                                }
                            }
                        }
                        if k == last {
                            c.extend(cites.iter().filter(|i| !c.contains(i)).copied().collect::<Vec<_>>());
                        }
                        parts.push(json!({"t": t, "c": c}));
                    }
                }
                // What code execution made shows where it ran
                t if t.ends_with("code_execution_tool_result") => {
                    parts.extend(made_in(b).iter().filter_map(|id| self.made.get(id)).map(|m| json!({"t": "", "c": [], "m": m})));
                }
                _ => {}
            }
        }

        let u = &self.usage;
        // (the Antigravity CLI's models, Claude's too, are in the user's plan there)
        let priced = |m: &str| request::price(m).filter(|_| self.cfg.provider != "antigravity");
        let usd = priced(&self.model).or_else(|| priced(&self.cfg.model)).map(|p| {
            let uncached = u.input.saturating_sub(u.cache_read + u.cache_write) as f64;
            let tokens = (uncached + u.cache_write as f64 * 1.25 + u.cache_read as f64 * p[2]) / 1e6 * p[0] + u.output as f64 / 1e6 * p[1];
            tokens + if self.cfg.anthropic() { u.searches as f64 * 0.01 } else { 0.0 }
        });
        // Only Claude's server-side fallback answers with another model than asked (dated ids are the same model)
        let fallback = self.cfg.anthropic()
            && self.cfg.fallback
            && crate::core::provider::claude_caps(&self.cfg.model).fallback
            && !self.model.is_empty()
            && !(self.model.starts_with(&self.cfg.model) || self.cfg.model.starts_with(&self.model));

        let mut turn = json!({
            "nonce": self.nonce, "elapsedMs": elapsed_ms, "error": error, "retry": !error.is_empty() && retry, "model": self.model,
            "stop": self.stop, "stopDetails": self.stop_details, "queries": queries, "sources": sources, "parts": parts, "fallback": fallback,
            "usage": {"input": u.input, "cached": u.cache_read, "output": u.output, "searches": u.searches, "usd": usd},
        });
        if !self.notes.is_empty() {
            turn["notes"] = json!(self.notes);
        }
        if !self.quiet.is_empty() {
            turn["quiet"] = json!(self.quiet);
        }
        if let Some((question, created)) = &self.follow {
            turn["question"] = question.clone().into();
            turn["created"] = created.clone().into();
            self.with_files(&mut turn);
            self.turn = turn.clone();
            self.last = self.with_turn(turn);
        } else {
            self.turn = turn.clone();
            let m = &self.meta;
            let provider = if self.cfg.provider_name.is_empty() { "Claude" } else { &self.cfg.provider_name };
            let mut last = json!({
                "kind": "answer", "provider": provider, "question": m.question, "context": m.context, "files": m.files, "label": m.label,
                "created": m.created, "requestedModel": self.cfg.model, "effort": self.cfg.effort, "followup": self.continues(),
            });
            for (k, v) in turn.as_object().into_iter().flatten() {
                last[k] = v.clone();
            }
            if self.retry_first {
                last["followups"] = self.prev_followups();
            }
            self.last = last;
        }
        self.last.clone()
    }

    fn prev_followups(&self) -> Value {
        if self.prev["followups"].is_array() {
            self.prev["followups"].clone()
        } else {
            json!([])
        }
    }

    // A follow-up's attachments: their names for its bubble, their numbers for a Retry
    fn with_files(&self, turn: &mut Value) {
        if !self.files.0.is_empty() {
            turn["files"] = json!(self.files.0);
            turn["fileNums"] = json!(self.files.1);
        }
    }

    fn with_turn(&self, turn: Value) -> Value {
        let mut data = self.prev.clone();
        let mut turns = self.prev_followups();
        if let Some(a) = turns.as_array_mut() {
            a.push(turn);
        }
        data["followups"] = turns;
        data
    }

    // The page while the turn runs
    pub fn pending(&self) -> Value {
        if let Some((question, created)) = &self.follow {
            let mut turn = json!({"pending": true, "question": question, "created": created, "nonce": self.nonce, "deadline": self.deadline});
            self.with_files(&mut turn);
            return self.with_turn(turn);
        }
        let m = &self.meta;
        let provider = if self.cfg.provider_name.is_empty() { "Claude" } else { &self.cfg.provider_name };
        let mut d = json!({"kind": "pending", "question": m.question, "context": m.context, "files": m.files, "label": m.label, "created": m.created,
                           "nonce": self.nonce, "deadline": self.deadline, "provider": provider});
        if self.retry_first {
            d["followups"] = self.prev_followups();
        }
        d
    }

    // The conversation (no key, ever), also for a first answer that failed (Retry asks it again with cfg.userMsg and
    // cfg.parts). lastNonce: the turn whose messages end it (a stopped turn asked again leaves it).
    pub fn conv(&self) -> Value {
        let c = &self.cfg;
        let continues = self.continues();
        let mut messages = self.history.clone();
        if continues {
            messages.push(request::user_message(c));
            messages.extend(self.reply_message());
        }
        let mut cfg = json!({"provider": c.provider, "providerName": c.provider_name, "model": c.model, "effort": c.effort, "maxUses": c.max_uses,
                             "fallback": c.fallback, "web": c.web, "system": c.system, "files": c.files});
        if self.follow.is_none() && !str_of(&self.turn["error"]).is_empty() {
            cfg["userMsg"] = c.user_msg.clone().into();
            cfg["parts"] = Value::Array(c.parts.clone());
        }
        let m = &self.meta;
        let mut conv = json!({"cfg": cfg, "meta": {"question": m.question, "context": m.context, "label": m.label, "created": m.created, "files": m.files},
                              "messages": messages, "page": self.last});
        if continues {
            conv["lastNonce"] = self.nonce.clone().into();
        }
        conv
    }

    // A turn that says nothing for a while (a long think, a model loading) still runs: the page keeps waiting
    pub fn alive_op(&self) -> Value {
        json!({"cmd": "qs-stream", "op": "alive", "file": self.meta.file, "nonce": self.nonce, "turn": self.turn_index()})
    }

    // The finished turn's answer as plain text, for the steps after a panel ai ("": it failed or was stopped)
    pub fn answer(&self) -> String {
        if !str_of(&self.turn["error"]).is_empty() {
            return String::new();
        }
        crate::pure::answer_plain(&self.turn["parts"].as_array().into_iter().flatten().filter_map(|p| p["t"].as_str()).collect::<String>())
    }

    // The push with the final page data: the page renders the finished turn from it
    pub fn done_op(&self) -> Value {
        json!({"cmd": "qs-stream", "op": "done", "file": self.meta.file, "nonce": self.nonce, "turn": self.turn_index(), "data": self.last})
    }
}

// The push that tells an open page the turn failed
pub fn error_op(file: &str, nonce: &str, error: &str, retry: bool) -> Value {
    json!({"cmd": "qs-stream", "op": "error", "file": file, "nonce": nonce, "error": error, "retry": retry})
}

// A turn that will never finish (its worker died, or Rondell quit while it ran): a pending turn with that nonce (None:
// every pending one) gets the error. false: nothing to change.
pub fn abandon(d: &mut Value, nonce: Option<&str>, error: &str) -> bool {
    let mut hit = false;
    if d["kind"] == "pending" && nonce.is_none_or(|n| d["nonce"] == n) {
        d["kind"] = "answer".into();
        d["error"] = error.into();
        d["retry"] = false.into();
        for k in ["parts", "sources", "queries"] {
            d[k] = json!([]);
        }
        d["usage"] = zero_usage();
        hit = true;
    }
    for t in d["followups"].as_array_mut().into_iter().flatten() {
        if js_truthy(&t["pending"]) && nonce.is_none_or(|n| t["nonce"] == n) {
            let mut done = json!({"nonce": t["nonce"], "question": t["question"], "created": t["created"], "elapsedMs": 0, "error": error, "retry": false,
                                  "model": "", "stop": "", "queries": [], "sources": [], "parts": [], "usage": zero_usage()});
            for k in ["files", "fileNums"].iter().filter(|k| t.get(**k).is_some()) {
                done[*k] = t[*k].clone();
            }
            *t = done;
            hit = true;
        }
    }
    hit
}
