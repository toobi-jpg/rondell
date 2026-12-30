// Chats from ChatGPT, Claude and Gemini in the answer history (Settings → Backup → Import chats): their data exports,
// read on a worker, each conversation written as an answer page with its follow-ups, a conversation to follow up (on
// the user's model for that provider, else their first) and a history line, all on this PC; nothing is sent anywhere.
// A ZIP is read as it inflates and a conversations.json one conversation at a time, so an export never has to fit in
// memory; what an import reads is capped (MAX_ENTRY, MAX_TOTAL). Importing the same export again changes nothing: a page's name comes from the source's id, and a
// page is replaced only when the source's copy is newer and Rondell added nothing to it. docs/answer-history.md.
//
// ChatGPT: conversations.json, a tree of messages per conversation (`mapping`), its active branch from `current_node`
// up. Claude: conversations.json, `chat_messages` (newer exports keep every branch: `parent_message_uuid` from the
// newest message up). Gemini: Google Takeout's My Activity → Gemini Apps (MyActivity.json or .html), one entry per
// prompt with its answer as HTML and no conversation id: prompts less than SESSION_GAP apart are one chat.
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{db, disk, disk::Look, history, request, title, worker, STANDARD_SYSTEM};
use crate::{
    core::{builtin::zip, files::query, provider, send, CoreMsg},
    paths, pure, store,
};

const OP: &str = "chatsImported";
const NOT_EXPORT: &str = "That file isn't a ChatGPT, Claude or Gemini export.";
const NO_CHATS: &str = "There are no chats in that file.";
const NO_ANSWER: &str = "No answer in the export.";
const IMAGE: &str = "[Image]";
// Gemini's prompts this close together are one chat
const SESSION_GAP: i64 = 30 * 60_000;
// One conversation's JSON at most (a whole export is read a conversation at a time)
const MAX_ELEMENT: usize = 256 << 20;
// A bare number, true or null at most: never a conversation, so one longer is a forged file
const MAX_SCALAR: usize = 4 << 10;
// Bytes read from one file or ZIP entry, and from the whole import, counted as they inflate (a ZIP of a few MB can
// inflate to many GB and its declared sizes are its word). A heavy user's conversations.json runs past 1 GB, so JSON's
// caps are high (it streams); tests use small ones so a crafted ZIP stays quick. The activity page is read whole.
const MAX_ENTRY: u64 = if cfg!(test) { 256 << 20 } else { 4 << 30 };
const MAX_TOTAL: u64 = if cfg!(test) { 512 << 20 } else { 8 << 30 };
const MAX_HTML: u64 = 256 << 20;
const TOO_LARGE: &str = "That file is too large to import.";
// Times outside 2000–2100 are no times
const VALID: std::ops::Range<i64> = 946_684_800_000..4_102_444_800_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    ChatGpt,
    Claude,
    Gemini,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::ChatGpt => "ChatGPT",
            Source::Claude => "Claude",
            Source::Gemini => "Gemini",
        }
    }

    // The provider whose models it goes on with, when the user has one
    fn provider(self) -> &'static str {
        match self {
            Source::ChatGpt => "openai",
            Source::Claude => "anthropic",
            Source::Gemini => "google",
        }
    }
}

// One conversation, as the source had it; times are ms since 1970, UTC
#[derive(Debug, Default)]
struct Chat {
    id: String,
    title: String,
    summary: String,
    created: Option<i64>,
    updated: Option<i64>,
    turns: Vec<Exchange>,
}

#[derive(Debug, Default, PartialEq)]
struct Exchange {
    question: String,
    answer: String, // "" when the export has none
    at: Option<i64>,
}

struct Said {
    user: bool,
    text: String,
    at: Option<i64>,
}

// A Gemini prompt with its answer (Takeout lists them one by one, newest first)
#[derive(Debug)]
struct Prompt {
    at: Option<i64>,
    prompt: String,
    answer: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Counts {
    pub added: usize,
    pub updated: usize,
    pub same: usize,    // already there (or Rondell's follow-ups since: kept)
    pub skipped: usize, // not a conversation, or one without a question
    pub cut: bool,      // the file ended early: what came before is in
}

// What saving takes: a history line in (history::entry's shape) with the source's title and summary ("" = none)
type Put<'a> = dyn FnMut(&Value, &str, &str) -> Result<(), String> + 'a;

static BUSY: AtomicBool = AtomicBool::new(false);

// Settings → Backup → Import chats, on reply_later's worker: {path} → {op: chatsImported, ok, added, updated, same,
// skipped, cut} or {ok: false, error}; chatsProgress {n} on the way, at most every 250 ms. worker.log gets the counts
// only, never a chat's name or the file's.
pub fn page_op(req: &Value) -> Value {
    let id = req["id"].clone();
    let path = PathBuf::from(req["path"].as_str().unwrap_or(""));
    if BUSY.swap(true, Ordering::AcqRel) {
        return json!({"op": OP, "id": id, "ok": false, "error": "An import is already running."});
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::Release);
        }
    }
    let _done = Done;
    let settings = store::snapshot();
    let template = disk::template(&Look::from_settings(&settings));
    let mut last = Instant::now();
    let mut progress = |n: usize| {
        if last.elapsed() >= Duration::from_millis(250) {
            last = Instant::now();
            send(CoreMsg::Reply(json!({"op": "chatsProgress", "id": id, "n": n})));
        }
    };
    let mut put = |line: &Value, title: &str, summary: &str| db::with(|db| put_line(db, line, title, summary));
    let r = import(&path, &paths::answers_dir(), &template, &settings, &mut put, &mut progress);
    // What was written stays, also when the import stopped part-way: the history page and the titles catch up
    if let Err(e) = db::with(|db| worker::write_index(db, &template)) {
        disk::log(&format!("history not updated: {e}"));
    }
    title::backfill();
    match r {
        Ok(c) => {
            disk::log(&format!(
                "chats imported: {} new, {} updated, {} already there, {} skipped{}",
                c.added,
                c.updated,
                c.same,
                c.skipped,
                if c.cut { ", the file ended early" } else { "" }
            ));
            json!({"op": OP, "id": id, "ok": true, "added": c.added, "updated": c.updated, "same": c.same, "skipped": c.skipped, "cut": c.cut})
        }
        Err(e) => {
            disk::log("chats not imported");
            json!({"op": OP, "id": id, "ok": false, "error": e})
        }
    }
}

// A line in: replaced as a turn's would be (so its title is asked again), then the source's title counts as its title
fn put_line(db: &db::Db, line: &Value, title: &str, summary: &str) -> Result<(), String> {
    db.put(line, false)?;
    if !title.is_empty() {
        db.set_title(line["file"].as_str().unwrap_or(""), line["updated"].as_str(), title, summary)?;
    }
    Ok(())
}

fn read_error(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::FileTooLarge {
        return TOO_LARGE.into();
    }
    format!("That file couldn't be read ({e}).")
}

// The file: a ZIP (its conversations.json and Gemini activity files), or one of those files itself. Pages go into
// `dir`, written with `template`; `progress` hears how many conversations were read so far.
fn import<'b>(path: &Path, dir: &Path, template: &str, settings: &Value, put: &mut Put<'b>, progress: &mut (dyn FnMut(usize) + 'b)) -> Result<Counts, String> {
    let mut f = File::open(path).map_err(|e| read_error(&e))?;
    let mut head = [0u8; 4];
    let n = f.read(&mut head).map_err(|e| read_error(&e))?;
    let mut run =
        Run { dir, template, settings, now: disk::now().iso(), put, progress, counts: Counts::default(), prompts: Vec::new(), seen: 0, left: MAX_TOTAL };
    if head[..n] == *b"PK\x03\x04" {
        let entries = zip::entries(&mut f).map_err(|_| NOT_EXPORT.to_string())?;
        let wanted = wanted(&entries);
        if wanted.is_empty() {
            return Err(NOT_EXPORT.into());
        }
        // An entry that only looks like one (another Gemini file, a damaged entry) is skipped; the rest still come in
        for e in wanted {
            let known = match File::open(path).map_err(|e| read_error(&e)).and_then(|f| zip::stream(f, e).map_err(|_| NOT_EXPORT.to_string())) {
                Ok(stream) if e.name.to_lowercase().ends_with(".html") => run.html(stream)?,
                Ok(stream) => run.json(stream)?,
                Err(_) => false,
            };
            if !known {
                run.counts.skipped += 1;
            }
        }
    } else {
        drop(f);
        let f = File::open(path).map_err(|e| read_error(&e))?;
        let known = if head[..n].iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<') { run.html(f)? } else { run.json(f)? };
        if !known {
            return Err(NOT_EXPORT.into());
        }
    }
    run.gemini()?;
    let c = run.counts;
    if c.added + c.updated + c.same == 0 && !c.cut {
        return Err(if c.skipped > 0 { NOT_EXPORT } else { NO_CHATS }.into());
    }
    Ok(c)
}

// A ZIP's chats: ChatGPT's and Claude's conversations.json, Takeout's Gemini Apps activity (its JSON when it has both)
fn wanted(entries: &[zip::Entry]) -> Vec<&zip::Entry> {
    let lower = |e: &zip::Entry| e.name.replace('\\', "/").to_lowercase();
    let base = |e: &zip::Entry| lower(e).rsplit('/').next().unwrap_or("").to_string();
    let gemini = |e: &zip::Entry| lower(e).contains("gemini") && (lower(e).ends_with(".json") || lower(e).ends_with(".html"));
    let json_beside = |e: &zip::Entry| {
        let folder = lower(e).rsplit_once('/').map_or(String::new(), |(f, _)| f.to_string());
        entries.iter().any(|o| gemini(o) && lower(o).ends_with(".json") && lower(o).rsplit_once('/').map_or(String::new(), |(f, _)| f.to_string()) == folder)
    };
    entries
        .iter()
        .filter(|e| {
            let b = base(e);
            (b.starts_with("conversations") && b.ends_with(".json")) || (gemini(e) && !(lower(e).ends_with(".html") && json_beside(e)))
        })
        .collect()
}

struct Run<'a, 'b> {
    dir: &'a Path,
    template: &'a str,
    settings: &'a Value,
    now: String, // the import's time: the lines' `updated` (retention counts from it)
    put: &'a mut Put<'b>,
    progress: &'a mut (dyn FnMut(usize) + 'b),
    counts: Counts,
    prompts: Vec<Prompt>, // Gemini's, made into chats at the end
    seen: usize,
    left: u64, // bytes the import may still read (MAX_TOTAL)
}

impl Run<'_, '_> {
    // false: not a JSON array
    fn json(&mut self, r: impl Read) -> Result<bool, String> {
        let mut left = self.left;
        let read = each_element(Capped { r, entry: MAX_ENTRY, left: &mut left }, |bytes| self.element(bytes));
        self.left = left;
        match read {
            Err(Cut::Early) => {
                self.counts.cut = true;
                Ok(true)
            }
            Err(Cut::Not) => Ok(false),
            Err(Cut::Fail(e)) => Err(e),
            Ok(()) => Ok(true),
        }
    }

    fn element(&mut self, bytes: &[u8]) -> Result<(), String> {
        let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
            self.counts.skipped += 1;
            return Ok(());
        };
        if v.get("mapping").is_some() {
            self.chat(Source::ChatGpt, chatgpt(&v))
        } else if v.get("chat_messages").is_some() {
            self.chat(Source::Claude, claude(&v))
        } else if let Some(p) = v.get("time").and_then(|_| gemini_entry(&v)) {
            self.prompts.push(p);
            Ok(())
        } else {
            self.counts.skipped += 1;
            Ok(())
        }
    }

    // false: not Takeout's activity page
    fn html(&mut self, r: impl Read) -> Result<bool, String> {
        let mut bytes = Vec::new();
        Capped { r, entry: MAX_HTML, left: &mut self.left }.read_to_end(&mut bytes).map_err(|e| read_error(&e))?;
        let found = gemini_html(&String::from_utf8_lossy(&bytes));
        if found.is_empty() && !bytes.windows(10).any(|w| w == b"outer-cell") {
            return Ok(false);
        }
        self.prompts.extend(found);
        Ok(true)
    }

    fn gemini(&mut self) -> Result<(), String> {
        for chat in sessions(std::mem::take(&mut self.prompts)) {
            self.chat(Source::Gemini, Some(chat))?;
        }
        Ok(())
    }

    fn chat(&mut self, source: Source, chat: Option<Chat>) -> Result<(), String> {
        self.seen += 1;
        (self.progress)(self.seen);
        match chat.filter(|c| !c.turns.is_empty()) {
            None => self.counts.skipped += 1,
            Some(c) => match save(self.dir, self.template, self.settings, source, &c, &self.now, &mut *self.put)? {
                Saved::New => self.counts.added += 1,
                Saved::Updated => self.counts.updated += 1,
                Saved::Same => self.counts.same += 1,
            },
        }
        Ok(())
    }
}

// `r`, failing with FileTooLarge (read_error: TOO_LARGE) past `entry` bytes or the import's `left`, which it counts down
struct Capped<'a, R> {
    r: R,
    entry: u64,
    left: &'a mut u64,
}

impl<R: Read> Read for Capped<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(buf)?;
        if n as u64 > self.entry.min(*self.left) {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.entry -= n as u64;
        *self.left -= n as u64;
        Ok(n)
    }
}

// --- Reading a JSON array a conversation at a time ---

enum Cut {
    Not,          // not a JSON array
    Early,        // it ends inside the array
    Fail(String), // `f` failed
}

// Each element of the top-level JSON array in `r`, its bytes, read a piece at a time (ChatGPT's conversations.json can
// run to gigabytes; only one conversation is ever held). Strings are skipped over, so brackets in them don't count.
fn each_element(mut r: impl Read, mut f: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), Cut> {
    let mut piece = vec![0u8; 64 * 1024];
    let mut el: Vec<u8> = Vec::new();
    let (mut started, mut ended, mut scalar, mut in_str, mut esc, mut depth) = (false, false, false, false, false, 0usize);
    loop {
        let n = match r.read(&mut piece) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // A damaged ZIP entry: what came before is in
            Err(e) if started && e.kind() != std::io::ErrorKind::FileTooLarge => return Err(Cut::Early),
            Err(e) => return Err(Cut::Fail(read_error(&e))),
        };
        if n == 0 {
            break;
        }
        for &b in &piece[..n] {
            if ended {
                continue;
            }
            if !started {
                match b {
                    b'[' => started = true,
                    0xEF | 0xBB | 0xBF => {} // a BOM
                    b if b.is_ascii_whitespace() => {}
                    _ => return Err(Cut::Not),
                }
                continue;
            }
            if el.is_empty() {
                match b {
                    b']' => ended = true,
                    b',' => {}
                    b if b.is_ascii_whitespace() => {}
                    _ => {
                        el.push(b);
                        (scalar, in_str, depth) = (!matches!(b, b'"' | b'{' | b'['), b == b'"', usize::from(matches!(b, b'{' | b'[')));
                    }
                }
                continue;
            }
            if scalar {
                if b == b',' || b == b']' || b.is_ascii_whitespace() {
                    f(&el).map_err(Cut::Fail)?;
                    el.clear();
                    ended = b == b']';
                } else if el.len() >= MAX_SCALAR {
                    return Err(Cut::Fail(NOT_EXPORT.into()));
                } else {
                    el.push(b);
                }
                continue;
            }
            el.push(b);
            if in_str {
                if esc {
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == b'"' {
                    in_str = false;
                }
            } else {
                match b {
                    b'"' => in_str = true,
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
            if depth == 0 && !in_str {
                f(&el).map_err(Cut::Fail)?;
                el.clear();
            } else if el.len() > MAX_ELEMENT {
                return Err(Cut::Fail("A conversation in that file is too large to import.".into()));
            }
        }
    }
    match (started, ended) {
        (false, _) => Err(Cut::Not),
        (true, false) => Err(Cut::Early),
        _ => Ok(()),
    }
}

// --- The sources ---

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

// Questions and answers from what was said in order: a run of one side's messages is one message (an answer around a
// tool call, two questions in a row), what the assistant said before the first question is left out
fn exchanges(said: Vec<Said>) -> Vec<Exchange> {
    let mut merged: Vec<Said> = Vec::new();
    for m in said.into_iter().filter(|m| !m.text.trim().is_empty()) {
        match merged.last_mut() {
            Some(last) if last.user == m.user => {
                last.text.push_str("\n\n");
                last.text.push_str(&m.text);
            }
            _ => merged.push(m),
        }
    }
    let mut it = merged.into_iter().skip_while(|m| !m.user).peekable();
    let mut out = Vec::new();
    while let Some(q) = it.next() {
        let answer = it.next_if(|m| !m.user).map(|a| a.text.trim().to_string()).unwrap_or_default();
        out.push(Exchange { question: q.text.trim().to_string(), answer, at: q.at });
    }
    out
}

// ChatGPT's text without its citation marks: private-use spans (\u{e200}cite…\u{e201}) and 【3†source】
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((i, c)) = rest.char_indices().find(|&(_, c)| c == '\u{e200}' || c == '【' || ('\u{e000}'..='\u{f8ff}').contains(&c)) {
        out.push_str(&rest[..i]);
        let close = match c {
            '\u{e200}' => rest[i..].find('\u{e201}').map(|j| i + j + '\u{e201}'.len_utf8()),
            '【' => rest[i..].find('】').filter(|j| rest[i..i + j].contains('†')).map(|j| i + j + '】'.len_utf8()),
            _ => Some(i + c.len_utf8()),
        };
        let Some(end) = close else {
            out.push(c);
            rest = &rest[i + c.len_utf8()..];
            continue;
        };
        rest = &rest[end..];
        // "works <mark> for": one space stays
        if out.ends_with(' ') && rest.starts_with(|n: char| n == ' ' || ".,;:!?)".contains(n)) {
            out.pop();
        }
    }
    out.push_str(rest);
    out
}

fn attached(name: &str) -> String {
    format!("[Attached: {name}]")
}

fn secs_ms(v: &Value) -> Option<i64> {
    v.as_f64().map(|s| (s * 1000.0) as i64).filter(|ms| VALID.contains(ms))
}

fn chatgpt(v: &Value) -> Option<Chat> {
    let mapping = v["mapping"].as_object()?;
    let created = |id: &str| secs_ms(&mapping[id]["message"]["create_time"]).unwrap_or(0);
    // The active branch, from current_node up (editing a question or regenerating an answer leaves the others in the
    // tree); without one, the newest leaf
    let leaf = v["current_node"].as_str().filter(|n| mapping.contains_key(*n)).map(String::from).or_else(|| {
        let leaves = mapping.iter().filter(|(_, n)| n["children"].as_array().is_none_or(Vec::is_empty));
        leaves.max_by_key(|(id, _)| created(id)).map(|(id, _)| id.clone())
    })?;
    let mut path = Vec::new();
    let mut at = Some(leaf);
    while let Some(id) = at.filter(|_| path.len() <= mapping.len()) {
        let node = &mapping[&id];
        path.push(node);
        at = node["parent"].as_str().filter(|p| mapping.contains_key(*p)).map(String::from);
    }
    let said = path.iter().rev().filter_map(|n| chatgpt_said(&n["message"])).collect();
    let id = [&v["conversation_id"], &v["id"]].into_iter().map(s).find(|i| !i.is_empty()).map(String::from);
    let title = s(&v["title"]).trim();
    Some(Chat {
        id: id.unwrap_or_else(|| format!("{}:{title}", v["create_time"])),
        // ChatGPT's name for a chat it never titled
        title: if title == "New chat" { String::new() } else { title.to_string() },
        summary: String::new(),
        created: secs_ms(&v["create_time"]),
        updated: secs_ms(&v["update_time"]),
        turns: exchanges(said),
    })
}

fn chatgpt_said(m: &Value) -> Option<Said> {
    let user = match s(&m["author"]["role"]) {
        "user" => true,
        "assistant" => false,
        _ => return None, // system, tool output
    };
    // Custom instructions, memory and the like; an assistant message to a tool is a tool call
    if m["metadata"]["is_visually_hidden_from_conversation"] == true || (!user && m["recipient"].as_str().is_some_and(|r| r != "all")) {
        return None;
    }
    let c = &m["content"];
    // Code, browsing, reasoning and custom instructions aren't what was said
    if !matches!(c["content_type"].as_str().unwrap_or("text"), "text" | "multimodal_text") {
        return None;
    }
    let (mut lines, mut marks) = (Vec::new(), Vec::new());
    for p in c["parts"].as_array().into_iter().flatten() {
        match p {
            Value::String(t) => lines.push(clean(t)),
            Value::Object(o) => match o.get("content_type").and_then(Value::as_str) {
                Some("image_asset_pointer") => marks.push(IMAGE.into()),
                Some("audio_transcription") => lines.push(clean(s(&p["text"]))),
                _ => {}
            },
            _ => {}
        }
    }
    if user {
        let files = m["metadata"]["attachments"].as_array().into_iter().flatten();
        marks.extend(
            files
                .filter(|a| !s(&a["mime_type"]).starts_with("image/") && !s(&a["mimeType"]).starts_with("image/"))
                .filter_map(|a| a["name"].as_str())
                .map(attached),
        );
    }
    Some(Said { user, text: with_marks(lines, marks), at: secs_ms(&m["create_time"]) })
}

// What was written, then a line per image or file it came with (so a question's first line is still its text: the
// history's title until it has one)
fn with_marks(lines: Vec<String>, marks: Vec<String>) -> String {
    lines.into_iter().chain(marks).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

fn claude(v: &Value) -> Option<Chat> {
    let list = v["chat_messages"].as_array()?;
    let mut msgs: Vec<&Value> = list.iter().collect();
    // Newer exports keep every branch (an edited question, a retried answer): the active one runs from the newest
    // message up its parents
    if list.iter().any(|m| m["parent_message_uuid"].is_string()) {
        let by_id: HashMap<&str, &Value> = list.iter().filter_map(|m| Some((m["uuid"].as_str()?, m))).collect();
        let newest = list.iter().enumerate().max_by_key(|(i, m)| (s(&m["created_at"]), *i)).map(|(_, m)| m);
        let mut path = Vec::new();
        let mut at = newest;
        while let Some(m) = at.filter(|_| path.len() <= list.len()) {
            path.push(m);
            at = m["parent_message_uuid"].as_str().and_then(|p| by_id.get(p).copied());
        }
        path.reverse();
        msgs = path;
    }
    let said = msgs.into_iter().filter_map(claude_said).collect();
    Some(Chat {
        id: s(&v["uuid"]).to_string(),
        title: s(&v["name"]).trim().to_string(),
        summary: s(&v["summary"]).trim().to_string(),
        created: iso_ms(s(&v["created_at"])),
        updated: iso_ms(s(&v["updated_at"])),
        turns: exchanges(said),
    })
}

fn claude_said(m: &Value) -> Option<Said> {
    let user = match s(&m["sender"]) {
        "human" => true,
        "assistant" => false,
        _ => return None,
    };
    // Its text blocks (not thinking or tools), else the older exports' text
    let blocks = m["content"].as_array().map(|c| {
        c.iter()
            .filter_map(|b| match s(&b["type"]) {
                "text" => Some(s(&b["text"]).to_string()),
                "image" => Some(IMAGE.to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    let text = blocks.filter(|b| !b.is_empty()).map_or_else(|| s(&m["text"]).to_string(), |b| b.join("\n\n"));
    let marks =
        ["attachments", "files"].iter().flat_map(|k| m[*k].as_array().into_iter().flatten()).filter_map(|a| a["file_name"].as_str()).map(attached).collect();
    Some(Said { user, text: with_marks(vec![text], marks), at: iso_ms(s(&m["created_at"])) })
}

// "Prompted <text>" (English Takeout; another language's word for it stays in front of the prompt)
fn prompted(t: &str) -> Option<&str> {
    t.strip_prefix("Prompted").filter(|r| r.starts_with([' ', '\u{a0}'])).map(str::trim)
}

// A Takeout Gemini Apps entry: a prompt (the title) with its answer as HTML; feedback and other activity without an
// answer aren't prompts
fn gemini_entry(v: &Value) -> Option<Prompt> {
    let title = v["title"].as_str()?;
    let html: Vec<&str> = v["safeHtmlItem"].as_array().into_iter().flatten().filter_map(|h| h["html"].as_str()).collect();
    let answer = html_md(&html.join("\n"));
    let asked = prompted(title);
    if asked.is_none() && answer.is_empty() {
        return None;
    }
    let files = v["attachedFiles"].as_array().into_iter().flatten().filter_map(|f| f.as_str().or(f["name"].as_str()));
    let prompt = with_marks(vec![asked.unwrap_or(title).trim().to_string()], files.map(attached).collect());
    Some(Prompt { at: iso_ms(s(&v["time"])), prompt, answer })
}

// Takeout's MyActivity.html: per entry (an outer-cell) its first content cell holds the prompt, a <br>, the time, a
// <br>, then the answer
fn gemini_html(html: &str) -> Vec<Prompt> {
    let mut out = Vec::new();
    for cell in html.split("class=\"outer-cell").skip(1) {
        let Some(i) = cell.find("class=\"content-cell") else { continue };
        let Some(open) = cell[i..].find('>') else { continue };
        let inner = div_inner(&cell[i + open + 1..]);
        let mut parts = inner.splitn(3, "<br>");
        let (head, when, answer) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let head = html_md(head);
        let answer = html_md(answer);
        let asked = prompted(&head);
        if head.is_empty() || (asked.is_none() && answer.is_empty()) {
            continue;
        }
        let at = takeout_date(&html_md(when)).map(local_to_utc);
        out.push(Prompt { at, prompt: asked.unwrap_or(&head).to_string(), answer });
    }
    out
}

// What a <div> holds, up to its own </div>
fn div_inner(s: &str) -> &str {
    let (mut depth, mut i) = (1usize, 0);
    while let Some(j) = s[i..].find('<') {
        let at = i + j;
        let tag = &s[at..];
        if tag.starts_with("</div") {
            depth -= 1;
            if depth == 0 {
                return &s[..at];
            }
        } else if tag.starts_with("<div") {
            depth += 1;
        }
        i = at + 1;
    }
    s
}

// Prompts into chats: oldest first, a new chat after a pause of SESSION_GAP (a prompt without a time is a chat of its
// own). Its id: its first prompt's time and text.
fn sessions(mut prompts: Vec<Prompt>) -> Vec<Chat> {
    prompts.reverse(); // Takeout lists the newest first: those without a time keep their order
    prompts.sort_by_key(|p| p.at.unwrap_or(i64::MAX));
    let mut out: Vec<Chat> = Vec::new();
    let mut last: Option<i64> = None;
    for p in prompts {
        let joins = matches!((last, p.at), (Some(l), Some(t)) if t - l <= SESSION_GAP) && !out.is_empty();
        if !joins {
            let id = format!("{}:{:016x}", p.at.unwrap_or(0), pure::fnv1a(p.prompt.as_bytes()));
            out.push(Chat { id, created: p.at, ..Default::default() });
        }
        let chat = out.last_mut().expect("pushed");
        chat.updated = p.at.or(chat.updated);
        chat.turns.push(Exchange { question: p.prompt, answer: p.answer, at: p.at });
        last = p.at;
    }
    out
}

// --- HTML (Gemini's answers) to Markdown ---

// Gemini's answers are HTML (Takeout's safeHtmlItem and activity page): back to Markdown as far as it goes:
// paragraphs, breaks, headings, lists, code, emphasis, links, tables and rules; any other tag leaves its text
fn html_md(html: &str) -> String {
    let mut m = Md::default();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        m.text(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            m.text(&rest[lt..]);
            rest = "";
            break;
        };
        m.tag(&rest[lt + 1..lt + gt]);
        rest = &rest[lt + gt + 1..];
    }
    m.text(rest);
    // Trailing spaces off, at most one empty line in a row
    let mut out = String::new();
    let mut blank = 0;
    for line in m.out.lines().map(str::trim_end) {
        blank = if line.is_empty() { blank + 1 } else { 0 };
        if blank < 2 {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

#[derive(Default)]
struct Md {
    out: String,
    lists: Vec<Option<u32>>, // None: bullets; Some: the next number
    links: Vec<Option<String>>,
    pre: bool,
    fence: bool, // a code block's fence is open, its language may follow
    skip: bool,  // inside <script> or <style>
    row: usize,  // the table's row
    cells: usize,
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let at = lower.find(&format!("{name}="))? + name.len() + 1;
    let quote = tag[at..].chars().next()?;
    let v = if quote == '"' || quote == '\'' {
        let body = &tag[at + 1..];
        &body[..body.find(quote)?]
    } else {
        tag[at..].split_whitespace().next()?
    };
    Some(entities(v))
}

impl Md {
    fn block(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push_str(if self.out.ends_with('\n') { "\n" } else { "\n\n" });
        }
    }

    fn line(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn open_fence(&mut self) {
        if self.fence {
            self.out.push('\n');
            self.fence = false;
        }
    }

    fn text(&mut self, t: &str) {
        if self.skip || t.is_empty() {
            return;
        }
        let t = entities(t);
        if self.pre {
            self.open_fence();
            self.out.push_str(&t);
            return;
        }
        // Runs of white space are one space (a no-break space stays a space of its own)
        let ws = |c: char| c.is_whitespace() && c != '\u{a0}';
        if t.starts_with(ws) && !self.out.is_empty() && !self.out.ends_with([' ', '\n']) {
            self.out.push(' ');
        }
        let joined = t.split(ws).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").replace('\u{a0}', " ");
        if joined.is_empty() {
            return;
        }
        self.out.push_str(&joined);
        if t.ends_with(ws) {
            self.out.push(' ');
        }
    }

    fn tag(&mut self, raw: &str) {
        if raw.starts_with('!') {
            return; // a comment or doctype
        }
        let close = raw.starts_with('/');
        let name: String = raw.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        if self.skip {
            if close && (name == "script" || name == "style") {
                self.skip = false;
            }
            return;
        }
        match name.as_str() {
            "script" | "style" if !close => self.skip = true,
            "br" => {
                if self.pre {
                    self.out.push('\n');
                } else {
                    self.line();
                }
            }
            "p" | "div" | "section" | "article" | "blockquote" | "figure" => self.block(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.block();
                if !close {
                    self.out.push_str(&"#".repeat(name[1..].parse().unwrap_or(1)));
                    self.out.push(' ');
                }
            }
            "ul" | "ol" => {
                if close {
                    self.lists.pop();
                    if self.lists.is_empty() {
                        self.block();
                    }
                } else {
                    if self.lists.is_empty() {
                        self.block();
                    }
                    let start = attr(raw, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
                    self.lists.push((name == "ol").then_some(start));
                }
            }
            "li" if !close => {
                self.line();
                self.out.push_str(&"   ".repeat(self.lists.len().saturating_sub(1)));
                match self.lists.last_mut() {
                    Some(Some(n)) => {
                        self.out.push_str(&format!("{n}. "));
                        *n += 1;
                    }
                    _ => self.out.push_str("- "),
                }
            }
            "pre" => {
                if close {
                    self.open_fence();
                    self.line();
                    self.out.push_str("```");
                    self.pre = false;
                } else {
                    self.block();
                    self.out.push_str("```");
                    (self.pre, self.fence) = (true, true);
                }
                if close {
                    self.block();
                }
            }
            "code" if self.pre => {
                if !close && self.fence {
                    let lang = attr(raw, "class").and_then(|c| c.split_whitespace().find_map(|k| k.strip_prefix("language-").map(String::from)));
                    if let Some(l) = lang.filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || "+-#_.".contains(c))) {
                        self.out.push_str(&l);
                    }
                }
            }
            "code" => self.out.push('`'),
            "strong" | "b" => self.out.push_str("**"),
            "em" | "i" => self.out.push('*'),
            "a" => {
                if close {
                    if let Some(Some(href)) = self.links.pop() {
                        self.out.push_str(&format!("]({href})"));
                    }
                } else {
                    let href = attr(raw, "href").filter(|h| h.starts_with("https://") || h.starts_with("http://"));
                    if href.is_some() {
                        self.out.push('[');
                    }
                    self.links.push(href);
                }
            }
            "table" => {
                self.block();
                self.row = 0;
            }
            "tr" if !close => {
                self.line();
                self.cells = 0;
            }
            "tr" => {
                self.out.push('|');
                self.row += 1;
                if self.row == 1 {
                    self.out.push('\n');
                    self.out.push_str(&"|---".repeat(self.cells.max(1)));
                    self.out.push('|');
                }
            }
            "td" | "th" if !close => {
                self.out.push_str("| ");
                self.cells += 1;
            }
            "td" | "th" => self.out.push(' '),
            "hr" => {
                self.block();
                self.out.push_str("---");
                self.block();
            }
            "img" => self.out.push_str(IMAGE),
            _ => {}
        }
    }
}

// &amp;, &lt;, &#39;, &#x2014;, … as their characters; one that isn't known stays as it is
fn entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        // Its ';' within 12 characters (counted as characters: the text around it can be any script)
        let end = rest.char_indices().take(12).find(|&(_, c)| c == ';').map(|(i, _)| i);
        let ch = end.and_then(|e| {
            let name = &rest[1..e];
            let num = |n: &str, radix| u32::from_str_radix(n, radix).ok().and_then(char::from_u32);
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                "emsp" | "ensp" | "thinsp" => Some(' '),
                "deg" => Some('°'),
                "hellip" => Some('…'),
                "mdash" => Some('—'),
                "ndash" => Some('–'),
                "lsquo" => Some('‘'),
                "rsquo" => Some('’'),
                "ldquo" => Some('“'),
                "rdquo" => Some('”'),
                "times" => Some('×'),
                "copy" => Some('©'),
                n if n.starts_with("#x") || n.starts_with("#X") => num(&n[2..], 16),
                n if n.starts_with('#') => num(&n[1..], 10),
                _ => None,
            }
        });
        match (ch, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// --- Times ---

// 2024-07-01T08:00:00.000000Z, …+09:00, without a zone UTC: ms since 1970
fn iso_ms(t: &str) -> Option<i64> {
    let t = t.trim();
    let b = t.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| t.get(r.clone()).filter(|d| d.bytes().all(|c| c.is_ascii_digit())).and_then(|d| d.parse::<i64>().ok());
    let mut ms = query::civil_ms(n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    let mut rest = t.get(19..)?;
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        ms += format!("{:0<3}", &frac[..digits.min(3)]).parse::<i64>().unwrap_or(0);
        rest = &frac[digits..];
    }
    match rest {
        "" | "Z" | "z" => {}
        z if z.starts_with(['+', '-']) => {
            let d: String = z[1..].chars().filter(char::is_ascii_digit).collect();
            let off = d.get(..2)?.parse::<i64>().ok()? * 60 + d.get(2..4).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0);
            ms -= if z.starts_with('-') { -off } else { off } * 60_000;
        }
        _ => return None,
    }
    Some(ms).filter(|m| VALID.contains(m))
}

// Takeout's activity page writes times in the account's language and zone: "Mar 10, 2025, 10:05:00 AM PDT" or
// "10 Mar 2025, 10:05:00 GMT". English month names only (another language's prompts keep their order, without a time);
// the zone is taken for this PC's. Local, ms as if UTC.
fn takeout_date(t: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (mut year, mut month, mut day, mut time, mut pm) = (None, None, None, None, None);
    for tok in t.split(|c: char| c.is_whitespace() || c == ',' || c == '\u{202f}').filter(|w| !w.is_empty()) {
        let low = tok.to_lowercase();
        if low.contains(':') {
            // 10:05:00 or 10:05 (a zone such as GMT+09:00 isn't one)
            let f: Vec<Option<i64>> = low.split(':').map(|p| p.parse().ok()).collect();
            if let [Some(h), Some(m), rest @ ..] = f.as_slice() {
                time = Some((*h, *m, rest.first().copied().flatten().unwrap_or(0)));
            }
        } else if low == "am" || low == "pm" {
            pm = Some(low == "pm");
        } else if low.bytes().all(|b| b.is_ascii_digit()) {
            match low.len() {
                4 => year = low.parse().ok(),
                1 | 2 => day = low.parse().ok(),
                _ => {}
            }
        } else if let Some(i) = MONTHS.iter().position(|m| low.starts_with(m)) {
            month = Some(i as i64 + 1);
        }
    }
    let (mut h, mi, sec) = time?;
    match pm {
        Some(true) if h < 12 => h += 12,
        Some(false) if h == 12 => h = 0,
        _ => {}
    }
    Some(query::civil_ms(year?, month?, day?, h, mi, sec))
}

fn system_time(ms: i64) -> windows::Win32::Foundation::SYSTEMTIME {
    let (y, mo, d, h, mi, s) = query::civil(ms);
    windows::Win32::Foundation::SYSTEMTIME {
        wYear: y as u16,
        wMonth: mo as u16,
        wDay: d as u16,
        wHour: h as u16,
        wMinute: mi as u16,
        wSecond: s as u16,
        ..Default::default()
    }
}

fn ms_of(st: &windows::Win32::Foundation::SYSTEMTIME) -> i64 {
    query::civil_ms(st.wYear as i64, st.wMonth as i64, st.wDay as i64, st.wHour as i64, st.wMinute as i64, st.wSecond as i64)
}

// A UTC time as the pages write times: local, yyyy-MM-ddTHH:mm:ss, by the time zone's rules for that date
fn local_iso(ms: i64) -> String {
    use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;
    let mut local = windows::Win32::Foundation::SYSTEMTIME::default();
    let at = if unsafe { SystemTimeToTzSpecificLocalTime(None, &system_time(ms), &mut local) }.is_ok() { ms_of(&local) } else { ms };
    let (y, mo, d, h, mi, s) = query::civil(at);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}

// A local time (ms as if UTC) as UTC, by the time zone's rules for that date
fn local_to_utc(ms: i64) -> i64 {
    use windows::Win32::System::Time::TzSpecificLocalTimeToSystemTime;
    let mut utc = windows::Win32::Foundation::SYSTEMTIME::default();
    if unsafe { TzSpecificLocalTimeToSystemTime(None, &system_time(ms), &mut utc) }.is_ok() {
        ms_of(&utc)
    } else {
        ms
    }
}

// --- Writing ---

enum Saved {
    New,
    Updated,
    Same,
}

// The page's name from the source's id (and its first time, in UTC, so the name doesn't move with the time zone):
// the same conversation always lands on the same page. No question in it: the log names pages by their name's start.
fn page_name(source: Source, chat: &Chat) -> String {
    let hash = pure::fnv1a(format!("{}\n{}", source.name(), chat.id).as_bytes());
    match chat.created.or(chat.turns.first().and_then(|t| t.at)) {
        Some(ms) => {
            let (y, mo, d, h, mi, s) = query::civil(ms);
            format!("{y:04}-{mo:02}-{d:02} {h:02}{mi:02}{s:02} {} {hash:016x}.html", source.name())
        }
        None => format!("{} {hash:016x}.html", source.name()),
    }
}

// The model an imported chat goes on with: the user's first model on its own provider (ChatGPT's on OpenAI, Claude's on
// Anthropic, Gemini's on Google), else their first model; None (no models at all): it can be read, not followed up
fn preset_for(settings: &Value, source: Source) -> Option<&Value> {
    let models = settings["models"].as_array()?;
    models.iter().find(|m| provider::provider_of(m) == source.provider()).or(models.first())
}

// One message of the conversation in the provider's own format (request::user_message, Turn::reply_message)
fn message(provider: &str, user: bool, text: &str) -> Value {
    if provider == "google" {
        json!({"role": if user { "user" } else { "model" }, "parts": [{"text": text}]})
    } else if user || provider::chat_completions(provider) {
        json!({"role": if user { "user" } else { "assistant" }, "content": text})
    } else {
        json!({"role": "assistant", "content": [{"type": "text", "text": text}]})
    }
}

fn nonce(source: Source, chat: &Chat, i: usize) -> String {
    format!("{:016x}", pure::fnv1a(format!("{}\n{}\n{i}", source.name(), chat.id).as_bytes()))
}

// The page data (Turn::page's shape): the first exchange as the answer, the rest as its follow-ups; no stats (no
// usage beyond an unknown cost), and `imported` says from where, the source's last change and how many turns it brought
fn page_data(source: Source, chat: &Chat, label: &str, preset: Option<&Value>, now: &str) -> Value {
    let when = |at: Option<i64>| at.or(chat.created).map_or_else(|| now.to_string(), local_iso);
    let turn = |i: usize, e: &Exchange| {
        let mut t = json!({"nonce": nonce(source, chat, i), "error": "", "retry": false, "model": "", "stop": "end_turn", "stopDetails": null,
                           "queries": [], "sources": [], "parts": [{"t": e.answer, "c": []}], "fallback": false, "usage": {"usd": null}});
        if e.answer.is_empty() {
            t["notes"] = json!([NO_ANSWER]);
        }
        t
    };
    let first = &chat.turns[0];
    let p = |k: &str| preset.map_or("", |p| s(&p[k]));
    let mut d = json!({
        "kind": "answer", "provider": preset.map_or(source.name(), |p| provider::provider_name(provider::provider_of(p))),
        "question": first.question, "context": "", "files": [], "label": label, "created": when(first.at),
        "requestedModel": p("model"), "effort": preset.map_or("", |p| p["effort"].as_str().unwrap_or("medium")), "followup": preset.is_some(),
        "imported": {"from": source.name(), "id": chat.id, "updated": chat.updated, "turns": chat.turns.len()},
    });
    for (k, v) in turn(0, first).as_object().into_iter().flatten() {
        d[k] = v.clone();
    }
    let rest: Vec<Value> = chat.turns[1..]
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut t = turn(i + 1, e);
            t["question"] = e.question.clone().into();
            t["created"] = when(e.at).into();
            t
        })
        .collect();
    d["followups"] = rest.into();
    d
}

// The conversation follow-ups go on from (Turn::conv's shape) on `preset`'s model, with the standard system prompt;
// web search where the provider has it. Exchanges without an answer aren't in it.
fn conv_data(chat: &Chat, data: &Value, preset: &Value, last_nonce: &str) -> Value {
    let provider = provider::provider_of(preset).to_string();
    let messages: Vec<Value> = chat
        .turns
        .iter()
        .filter(|e| !e.answer.is_empty())
        .flat_map(|e| [message(&provider, true, &e.question), message(&provider, false, &e.answer)])
        .collect();
    let cfg = json!({"provider": provider, "providerName": provider::provider_name(&provider), "model": preset["model"],
                     "effort": preset["effort"].as_str().unwrap_or("medium"), "maxUses": request::MAX_USES, "fallback": preset["fallback"] == true,
                     "web": provider::web_search(&provider), "system": STANDARD_SYSTEM.replace("{date}", &disk::now().date()), "files": []});
    json!({"cfg": cfg, "meta": {"question": data["question"], "context": "", "label": data["label"], "created": data["created"], "files": []},
           "messages": messages, "page": data, "lastNonce": last_nonce})
}

fn save(dir: &Path, template: &str, settings: &Value, source: Source, chat: &Chat, now: &str, put: &mut Put) -> Result<Saved, String> {
    let name = page_name(source, chat);
    let page = dir.join(&name);
    // A follow-up running on it, or Remove at work: it stays as it is
    let Some((_claim, _)) = super::claim(&name, "", false) else { return Ok(Saved::Same) };
    let fresh = !page.exists();
    if !fresh {
        // Only an import Rondell added nothing to, when the source's copy is newer
        let old = disk::read_page_data(&page).unwrap_or(Value::Null);
        let turns = 1 + old["followups"].as_array().map_or(0, Vec::len) as u64;
        let theirs = old["imported"]["updated"].as_i64();
        let newer = chat.updated.is_some_and(|u| theirs.is_none_or(|t| u > t));
        if old["imported"]["turns"].as_u64() != Some(turns) || !newer {
            return Ok(Saved::Same);
        }
    }
    let preset = preset_for(settings, source);
    let label = match preset {
        Some(p) => format!("{} · {}", source.name(), s(&p["name"])),
        None => source.name().to_string(),
    };
    let data = page_data(source, chat, &label, preset, now);
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't write the history ({e})."))?;
    let conv_file = disk::sibling(&page, ".conv.json");
    // As a turn's end writes them: the conversation in full first, in its place only once the page is
    let conv = match preset {
        Some(p) => Some(disk::write_tmp(&conv_file, &conv_data(chat, &data, p, &nonce(source, chat, chat.turns.len() - 1)).to_string())?),
        None => None,
    };
    if let Err(e) = disk::write_page(&page, template, &data) {
        if let Some(tmp) = &conv {
            let _ = std::fs::remove_file(tmp);
        }
        return Err(format!("Couldn't write the history ({e})."));
    }
    match conv {
        Some(tmp) => disk::replace(&tmp, &conv_file)?,
        None => drop(std::fs::remove_file(&conv_file)),
    }
    let title: String = chat.title.lines().next().unwrap_or("").trim().chars().take(80).collect();
    let summary: String = chat.summary.chars().take(400).collect();
    put(&history::entry(&name, &data, now), &title, &summary)?;
    Ok(if fresh { Saved::New } else { Saved::Updated })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{
        answers::turn::{Follow, Turn},
        builtin::zip::tests::zip,
    };

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    // The tests that write pages, one at a time: a page is claimed by its name (super::claim), and two of them write
    // pages of the same names into their own folders
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn writing() -> std::sync::MutexGuard<'static, ()> {
        WRITING.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rondell-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // Each element of a JSON file, parsed as the import does
    fn chats(bytes: &[u8], parse: fn(&Value) -> Option<Chat>) -> Vec<Chat> {
        let mut out = Vec::new();
        each_element(bytes, |b| {
            out.extend(parse(&serde_json::from_slice(b).unwrap()));
            Ok(())
        })
        .map_err(|_| "cut")
        .unwrap();
        out
    }

    fn turns(c: &Chat) -> Vec<(&str, &str)> {
        c.turns.iter().map(|t| (t.question.as_str(), t.answer.as_str())).collect()
    }

    #[test]
    fn chatgpt_takes_the_active_branch() {
        let c = chats(&fixture("import-chatgpt.json"), chatgpt);
        assert_eq!(c.len(), 2);
        assert_eq!(
            turns(&c[0]),
            [
                ("What should I pack for a weekend hike?", "Water, snacks and a rain jacket."),
                ("What about this tent?\n[Image]\n[Attached: tent-specs.pdf]", "That tent works for two people.\n\nBring stakes too:\n\n```\nstakes: 6\n```"),
            ],
            "the edited branch (current_node), no hidden or tool messages, citation marks gone"
        );
        assert_eq!((c[0].id.as_str(), c[0].title.as_str()), ("c0ffee00-0000-4000-8000-000000000001", "Packing list for a weekend hike"));
        assert_eq!((c[0].created, c[0].updated, c[0].turns[0].at), (Some(1_717_236_000_500), Some(1_717_236_900_250), Some(1_717_236_000_600)));
        // No current_node: the newest leaf; a question without an answer is kept; "New chat" is no title
        assert_eq!(turns(&c[1]), [("Translate 'thank you' into Japanese.", "ありがとう (arigatō)."), ("And into Ukrainian?", "")]);
        assert_eq!((c[1].id.as_str(), c[1].title.as_str()), ("c0ffee00-0000-4000-8000-000000000002", ""));
        assert_eq!(clean("a \u{e200}cite\u{e202}x\u{e201} b\u{e203}【1†s】 【note】"), "a b 【note】");
    }

    #[test]
    fn claude_takes_text_blocks_and_the_newest_branch() {
        let c = chats(&fixture("import-claude.json"), claude);
        assert_eq!(c.len(), 2);
        assert_eq!(
            turns(&c[0]),
            [("Как найти все числа в строке?\n[Attached: notes.txt]\n[Attached: screen.png]", "Use `\\d+`:\n\n```js\nstr.match(/\\d+/g)\n```")]
        );
        assert_eq!((c[0].title.as_str(), c[0].summary.as_str()), ("Числа в строке", "A regex that finds every number in a string."));
        assert_eq!(c[0].created, iso_ms("2024-07-01T08:00:00Z"));
        assert_eq!(
            turns(&c[1]),
            [("Write a haiku about rain.", "Grey clouds gather low"), ("Now one about snow.", "白い雪 静かに積もる 朝の道")],
            "the retried answer's branch"
        );
        assert_eq!(c[1].created, iso_ms("2024-07-02T07:00:00Z"), "+09:00 counted");
    }

    #[test]
    fn gemini_prompts_become_chats() {
        let mut prompts = Vec::new();
        each_element(&fixture("import-gemini.json")[..], |b| {
            prompts.extend(gemini_entry(&serde_json::from_slice(b).unwrap()));
            Ok(())
        })
        .map_err(|_| "cut")
        .unwrap();
        assert_eq!(prompts.len(), 3, "feedback isn't a prompt");
        let c = sessions(prompts);
        assert_eq!(c.len(), 2, "two days apart");
        assert_eq!(turns(&c[0]), [("Hola, ¿qué tal?\n[Attached: photo.jpg]", "¡Muy bien!")]);
        assert_eq!(c[1].turns.len(), 2, "16 minutes apart: one chat");
        assert_eq!(
            c[1].turns[0],
            Exchange {
                question: "What is the tallest mountain in Japan?".into(),
                answer: "Mount Fuji, at 3,776 m.".into(),
                at: iso_ms("2025-03-10T09:15:00Z")
            }
        );
        assert_eq!(
            c[1].turns[1].answer,
            "Here is a plan:\n\n1. **Day 1**: temples\n2. Day 2: [Arashiyama](https://example.com/arashiyama)\n\n| Day | Area |\n|---|---|\n| 1 | Higashiyama |\n\n```python\nprint(\"hi\")\nx = 1 < 2\n```\n\nEnjoy *Kyoto*!"
        );
        assert_eq!((c[1].created, c[1].updated), (iso_ms("2025-03-10T09:15:00Z"), iso_ms("2025-03-10T09:31:00Z")));
        // The activity page: the same, with local times
        let h = gemini_html(&String::from_utf8(fixture("import-gemini.html")).unwrap());
        assert_eq!(
            h.iter().map(|p| (p.prompt.as_str(), p.answer.as_str())).collect::<Vec<_>>(),
            [("And in Fahrenheit?", "About 59 °F.\n\nRounded."), ("What is 15 °C & why?", "15 degrees Celsius.")]
        );
        let c = sessions(h);
        assert_eq!(c.len(), 1);
        assert_eq!(local_iso(c[0].created.unwrap()), "2025-03-10T10:00:00");
        assert_eq!(local_iso(c[0].turns[1].at.unwrap()), "2025-03-10T10:05:00");
        assert_eq!(takeout_date("10 Mar 2025, 22:05:09 GMT"), Some(query::civil_ms(2025, 3, 10, 22, 5, 9)));
        assert_eq!(takeout_date("Dec 1, 2024, 12:30:00\u{202f}AM PST"), Some(query::civil_ms(2024, 12, 1, 0, 30, 0)));
        assert_eq!(takeout_date("1 März 2025, 10:00"), None, "a month name it doesn't know");
    }

    #[test]
    fn markdown_from_html_and_times() {
        assert_eq!(
            html_md(
                "<h2>Title</h2><ul><li>a<ul><li>b</li></ul></li><li>c</li></ul><hr><p>x&lt;y &amp;&#x2014; <code>k</code><br>next</p><script>alert(1)</script>"
            ),
            "## Title\n\n- a\n   - b\n- c\n\n---\n\nx<y &— `k`\nnext"
        );
        assert_eq!(html_md("<p>A <a href=\"javascript:x\">link</a> &bogus; <img src=x></p>"), "A link &bogus; [Image]");
        assert_eq!(iso_ms("2024-07-01T08:00:00.5Z"), Some(query::civil_ms(2024, 7, 1, 8, 0, 0) + 500));
        assert_eq!(iso_ms("2024-07-01 08:00:00-0130"), Some(query::civil_ms(2024, 7, 1, 9, 30, 0)));
        assert_eq!((iso_ms("1970-01-01T00:00:00Z"), iso_ms("yesterday"), iso_ms("2024-07-01T08:00:00 GMT")), (None, None, None));
        let t = query::civil_ms(2024, 7, 1, 12, 0, 0);
        assert_eq!(local_iso(local_to_utc(t)), "2024-07-01T12:00:00", "there and back");
    }

    fn settings(models: Value) -> Value {
        json!({"models": models, "panel": {}})
    }

    // Imports `file` into `dir` with the history in `db`
    fn run(file: &Path, dir: &Path, db: &db::Db, settings: &Value) -> Result<Counts, String> {
        let mut put = |line: &Value, title: &str, summary: &str| put_line(db, line, title, summary);
        let mut seen = 0;
        let r = import(file, dir, "<script type=\"application/json\" id=\"qs-data\">__QS_DATA__</script>", settings, &mut put, &mut |n| seen = n);
        if let Ok(c) = &r {
            assert!(seen >= c.added + c.updated + c.same, "progress counted every conversation: {seen}");
        }
        r
    }

    fn page(dir: &Path, file: &str) -> Value {
        disk::read_page_data(&dir.join(file)).unwrap()
    }

    fn conv(dir: &Path, file: &str) -> Value {
        serde_json::from_slice(&std::fs::read(disk::sibling(&dir.join(file), ".conv.json")).unwrap()).unwrap()
    }

    #[test]
    fn writes_pages_once_and_continues_them() {
        let _one = writing();
        let dir = tmp("write");
        let answers = dir.join("Answers");
        let db = db::open(&answers).unwrap();
        let models = settings(json!([
            {"id": "sonnet", "name": "Sonnet", "provider": "anthropic", "model": "claude-sonnet-5-5", "effort": "high"},
            {"id": "gpt", "name": "GPT-5", "provider": "openai", "model": "gpt-5", "effort": "low"},
        ]));
        // ChatGPT's export as its ZIP, deflated, in a folder; Claude's conversations.json as it is
        let zipped = dir.join("chatgpt-export.zip");
        std::fs::write(&zipped, zip(&[("user.json", b"{}", false), ("export/conversations.json", &fixture("import-chatgpt.json")[..], true)])).unwrap();
        let claude_file = dir.join("conversations.json");
        std::fs::write(&claude_file, fixture("import-claude.json")).unwrap();
        assert_eq!(run(&zipped, &answers, &db, &models), Ok(Counts { added: 2, ..Default::default() }));
        assert_eq!(run(&claude_file, &answers, &db, &models), Ok(Counts { added: 2, ..Default::default() }));

        let e = db.entries().unwrap();
        let titles: Vec<&str> = e.iter().map(|l| l["title"].as_str().unwrap()).collect();
        assert_eq!(
            titles,
            ["Write a haiku about rain.", "Числа в строке", "Translate 'thank you' into Japanese.", "Packing list for a weekend hike"],
            "newest first by when they began; the source's title, else the question's start"
        );
        assert_eq!(e[1]["summary"], "A regex that finds every number in a string.");
        assert!(e.iter().all(|l| l["usd"].is_null() && l["sources"] == 0 && l["error"] == ""), "no cost, no sources");
        assert!(
            db.recent("anthropic", "2000-01-01T00:00:00", 10).unwrap().is_empty() && db.recent("openai", "2000-01-01T00:00:00", 10).unwrap().is_empty(),
            "never routed to until followed up here"
        );

        // The ChatGPT chat: on the user's OpenAI model, its answer and follow-up as Rondell's own
        let hike = e[3]["file"].as_str().unwrap().to_string();
        assert!(hike.starts_with("2024-06-01 100000 ChatGPT ") && hike.ends_with(".html") && super::history::safe_name(&hike), "{hike}");
        let d = page(&answers, &hike);
        assert_eq!(
            (d["kind"].as_str(), d["label"].as_str(), d["provider"].as_str(), d["requestedModel"].as_str()),
            (Some("answer"), Some("ChatGPT · GPT-5"), Some("OpenAI"), Some("gpt-5"))
        );
        assert_eq!(
            (d["question"].as_str(), d["parts"][0]["t"].as_str(), d["followup"].as_bool()),
            (Some("What should I pack for a weekend hike?"), Some("Water, snacks and a rain jacket."), Some(true))
        );
        assert_eq!(d["followups"].as_array().unwrap().len(), 1);
        assert_eq!(d["created"], local_iso(1_717_236_000_600));
        assert_eq!(d["followups"][0]["created"], local_iso(1_717_236_200_000));
        assert!(d["usage"]["usd"].is_null() && d.get("elapsedMs").is_none(), "no stats line");
        let c = conv(&answers, &hike);
        assert_eq!(c["cfg"]["provider"], "openai");
        assert_eq!(c["cfg"]["web"], false, "OpenAI has no web search here");
        assert_eq!(c["messages"][1], json!({"role": "assistant", "content": "Water, snacks and a rain jacket."}));
        assert_eq!(c["messages"].as_array().unwrap().len(), 4);
        // A follow-up goes on from it like any conversation's
        let f = Follow { question: "Thanks!", created: "2026-10-20T10:00:00", file: &hike, nonce: "n1", retry: "", files: &[] };
        let t = Turn::follow(&c, Some(d.clone()), &f, "key".into(), String::new()).unwrap();
        let body = t.body();
        assert_eq!(body["model"], "gpt-5");
        assert_eq!(body["messages"].as_array().unwrap().len(), 6, "the system prompt, four imported messages, the question");
        assert_eq!(t.pending()["followups"].as_array().unwrap().len(), 2, "after the imported follow-up");

        // The Claude chats: Anthropic's format; the unanswered ChatGPT question isn't in its conversation
        let rain = e[0]["file"].as_str().unwrap();
        let c = conv(&answers, rain);
        assert_eq!(
            (c["cfg"]["provider"].as_str(), c["cfg"]["model"].as_str(), c["cfg"]["web"].as_bool()),
            (Some("anthropic"), Some("claude-sonnet-5-5"), Some(true))
        );
        assert_eq!(c["messages"][1], json!({"role": "assistant", "content": [{"type": "text", "text": "Grey clouds gather low"}]}));
        let jp = conv(&answers, e[2]["file"].as_str().unwrap());
        assert_eq!(jp["messages"].as_array().unwrap().len(), 2);
        assert_eq!(page(&answers, e[2]["file"].as_str().unwrap())["followups"][0]["notes"], json!([NO_ANSWER]));

        // The same exports again: nothing changes
        assert_eq!(run(&zipped, &answers, &db, &models), Ok(Counts { same: 2, ..Default::default() }));
        assert_eq!(run(&claude_file, &answers, &db, &models), Ok(Counts { same: 2, ..Default::default() }));
        assert_eq!(db.entries().unwrap().len(), 4);
        // A newer export: a chat that went on is replaced, unless Rondell followed it up meanwhile
        let mut newer: Value = serde_json::from_slice(&fixture("import-claude.json")).unwrap();
        for c in newer.as_array_mut().unwrap() {
            c["updated_at"] = "2024-08-01T00:00:00Z".into();
            c["chat_messages"]
                .as_array_mut()
                .unwrap()
                .push(json!({"uuid": "late", "text": "One more?", "sender": "human", "created_at": "2024-08-01T00:00:00Z"}));
        }
        newer[1]["chat_messages"][5]["parent_message_uuid"] = "a-2".into();
        let mut followed = page(&answers, rain);
        followed["followups"].as_array_mut().unwrap().push(json!({"question": "Asked in Rondell", "nonce": "r1", "parts": [{"t": "ok", "c": []}]}));
        disk::write_page(&answers.join(rain), "<script type=\"application/json\" id=\"qs-data\">__QS_DATA__</script>", &followed).unwrap();
        std::fs::write(&claude_file, newer.to_string()).unwrap();
        assert_eq!(run(&claude_file, &answers, &db, &models), Ok(Counts { updated: 1, same: 1, ..Default::default() }));
        assert_eq!(page(&answers, e[1]["file"].as_str().unwrap())["followups"][0]["question"], "One more?");
        assert_eq!(page(&answers, rain)["followups"][1]["question"], "Asked in Rondell", "Rondell's follow-up kept");

        // Without a model on its provider: the user's first; without any: readable, not followed up
        let gem = dir.join("MyActivity.json");
        std::fs::write(&gem, fixture("import-gemini.json")).unwrap();
        assert_eq!(run(&gem, &answers, &db, &models), Ok(Counts { added: 2, skipped: 1, ..Default::default() }), "the feedback isn't a prompt");
        let kyoto = db.entries().unwrap()[0]["file"].as_str().unwrap().to_string();
        assert_eq!(page(&answers, &kyoto)["label"], "Gemini · Sonnet");
        assert_eq!(conv(&answers, &kyoto)["messages"][1]["content"][0]["text"], "Mount Fuji, at 3,776 m.");
        let html = dir.join("MyActivity.html");
        std::fs::write(&html, fixture("import-gemini.html")).unwrap();
        assert_eq!(run(&html, &answers, &db, &settings(json!([]))), Ok(Counts { added: 1, ..Default::default() }));
        let f = db.entries().unwrap().iter().find(|l| l["question"] == "What is 15 °C & why?").unwrap()["file"].as_str().unwrap().to_string();
        assert_eq!((page(&answers, &f)["label"].as_str(), page(&answers, &f)["followup"].as_bool()), (Some("Gemini"), Some(false)));
        assert!(!disk::sibling(&answers.join(&f), ".conv.json").exists());
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Entities next to any script (a character's bytes never cut), a ZIP's stray Gemini files skipped while its export
    // comes in, and the last answer is the last written turn, never an imported chat
    #[test]
    fn other_scripts_and_stray_zip_entries() {
        assert_eq!(entities("研究&amp;开发工作"), "研究&开发工作");
        assert_eq!(entities("Here&#39;s 🎉🎉"), "Here's 🎉🎉");
        assert_eq!(entities("&🎉🎉🎉🎉🎉🎉🎉🎉🎉🎉🎉🎉;x &Ж"), "&🎉🎉🎉🎉🎉🎉🎉🎉🎉🎉🎉🎉;x &Ж", "no ';' in reach: as it is");
        assert_eq!(html_md("<p>Валовой&nbsp;продукт &mdash; это</p>"), "Валовой продукт — это");
        assert_eq!(iso_ms("2024-07-01T08:00:0é"), None);

        let _one = writing();
        let dir = tmp("intl");
        let answers = dir.join("Answers");
        let db = db::open(&answers).unwrap();
        let s = settings(json!([{"id": "g", "name": "Gemini 3.5 Flash", "provider": "google", "model": "gemini-3.5-flash"}]));
        let takeout = dir.join("takeout.zip");
        std::fs::write(
            &takeout,
            zip(&[
                ("Takeout/Gemini/settings.json", b"{\"a\": 1}", false),
                ("Takeout/My Activity/Gemini Apps/MyActivity.json", &fixture("import-gemini-intl.json")[..], true),
                ("Takeout/Gemini Gems/info.html", b"<html>hi</html>", false),
            ]),
        )
        .unwrap();
        assert_eq!(
            run(&takeout, &answers, &db, &s),
            Ok(Counts { added: 3, skipped: 2, ..Default::default() }),
            "the two files that aren't activity are skipped"
        );
        let e = db.entries().unwrap();
        let answer =
            |q: &str| page(&answers, e.iter().find(|l| l["question"] == q).unwrap()["file"].as_str().unwrap())["parts"][0]["t"].as_str().unwrap().to_string();
        assert_eq!(answer("研究&开发工作是什么？"), "研究&开发工作（研发）是指……");
        assert_eq!(answer("Что такое ВВП?"), "Валовой внутренний продукт — это…");
        assert_eq!(answer("Say hi 🎉"), "Here's 🎉🎉 a party…");
        let stray = dir.join("stray.zip");
        std::fs::write(&stray, zip(&[("Takeout/Gemini/settings.json", b"{\"a\": 1}", false)])).unwrap();
        assert_eq!(run(&stray, &answers, &db, &s).unwrap_err(), NOT_EXPORT);
        // A turn written before the import: still the last answer, though the history lists the chats by their date
        db.put(
            &json!({"file": "turn.html", "question": "Q", "created": "2020-01-01T00:00:00", "updated": "2020-01-01T00:00:00", "provider": "anthropic"}),
            false,
        )
        .unwrap();
        std::fs::write(dir.join("more.json"), fixture("import-gemini.json")).unwrap();
        run(&dir.join("more.json"), &answers, &db, &s).unwrap();
        assert_eq!(db.latest().unwrap()[0]["file"], "turn.html");
        assert_ne!(db.entries().unwrap()[0]["file"], "turn.html");
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn malformed_files_say_why() {
        let _one = writing();
        let dir = tmp("bad");
        let answers = dir.join("Answers");
        let db = db::open(&answers).unwrap();
        let s = settings(json!([{"id": "h", "name": "Haiku", "provider": "anthropic", "model": "claude-haiku-5-5"}]));
        let try_bytes = |name: &str, bytes: &[u8]| {
            let f = dir.join(name);
            std::fs::write(&f, bytes).unwrap();
            run(&f, &answers, &db, &s)
        };
        assert_eq!(try_bytes("a.json", b"not json").unwrap_err(), NOT_EXPORT);
        assert_eq!(try_bytes("b.json", b"{\"title\": \"x\"}").unwrap_err(), NOT_EXPORT);
        assert_eq!(try_bytes("c.json", b"[1, \"x\", {\"a\": [\"]\"]}, null]").unwrap_err(), NOT_EXPORT);
        assert_eq!(try_bytes("d.json", b"\xEF\xBB\xBF [ ]").unwrap_err(), NO_CHATS);
        assert_eq!(try_bytes("e.json", b"").unwrap_err(), NOT_EXPORT);
        assert_eq!(try_bytes("f.html", b"<html><body>hello</body></html>").unwrap_err(), NOT_EXPORT);
        assert_eq!(try_bytes("g.zip", &zip(&[("readme.txt", b"hi", false)])).unwrap_err(), NOT_EXPORT);
        assert_eq!(try_bytes("h.zip", b"PK\x03\x04 and then nothing").unwrap_err(), NOT_EXPORT);
        assert!(run(&dir.join("missing.json"), &answers, &db, &s).unwrap_err().starts_with("That file couldn't be read"));
        // A conversation that isn't one is skipped, the rest come in; a file cut short keeps what came before
        let mut text = String::from_utf8(fixture("import-chatgpt.json")).unwrap();
        text.insert_str(1, "{\"mapping\": {}}, 42, ");
        assert_eq!(try_bytes("i.json", text.as_bytes()), Ok(Counts { added: 2, skipped: 2, ..Default::default() }));
        let cut = &fixture("import-claude.json")[..1700];
        assert_eq!(try_bytes("j.json", cut), Ok(Counts { added: 1, cut: true, ..Default::default() }));
        assert_eq!(db.entries().unwrap().len(), 3);
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // --- Crafted exports that inflate past what an import holds (a few MB on disk, hundreds of MB inflated) ---

    // A raw deflate stream (one fixed-Huffman block) of `prefix`, `n` times `fill`, then `suffix`: the run is one literal
    // and back-references of 258 bytes at distance 1, so 300 MB of it takes about 2 MB, built without the 300 MB
    fn deflate_run(prefix: &[u8], fill: u8, n: usize, suffix: &[u8]) -> Vec<u8> {
        struct Bits(Vec<u8>, u64, u32);
        impl Bits {
            fn put(&mut self, v: u64, len: u32) {
                self.1 |= v << self.2;
                self.2 += len;
                while self.2 >= 8 {
                    self.0.push(self.1 as u8);
                    (self.1, self.2) = (self.1 >> 8, self.2 - 8);
                }
            }
            // Huffman codes go most significant bit first
            fn code(&mut self, c: u64, len: u32) {
                self.put(c.reverse_bits() >> (64 - len), len);
            }
            fn lit(&mut self, b: u8) {
                if b < 144 {
                    self.code(0x30 + b as u64, 8)
                } else {
                    self.code(0x190 + b as u64 - 144, 9)
                }
            }
        }
        let mut w = Bits(Vec::new(), 0, 0);
        w.put(0b011, 3); // the last block, fixed codes
        prefix.iter().for_each(|&b| w.lit(b));
        if n > 0 {
            w.lit(fill);
            for _ in 0..(n - 1) / 258 {
                w.code(0xC5, 8); // length 258 (code 285)
                w.code(0, 5); // distance 1
            }
            (0..(n - 1) % 258).for_each(|_| w.lit(fill));
        }
        suffix.iter().for_each(|&b| w.lit(b));
        w.code(0, 7); // end of block
        w.put(0, 7);
        w.0
    }

    // A ZIP of already deflated entries, each declaring its compressed length as its size (a forged export lies)
    fn zip_deflated(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, body) in files {
            let at = out.len() as u32;
            let sizes = [(body.len() as u32).to_le_bytes(), (body.len() as u32).to_le_bytes()].concat();
            out.extend(0x0403_4b50u32.to_le_bytes());
            out.extend([20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // version, flags, deflate, time, date, crc
            out.extend(&sizes);
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(name.as_bytes());
            out.extend(*body);
            dir.extend(0x0201_4b50u32.to_le_bytes());
            dir.extend([20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            dir.extend(&sizes);
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0; 12]); // extra, comment, disk, attributes
            dir.extend(at.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    // ChatGPT's two conversations with the array left open, so a run of padding can follow before its `]`
    fn chatgpt_open() -> Vec<u8> {
        let f = fixture("import-chatgpt.json");
        let end = f.iter().rposition(|&b| b == b']').unwrap();
        f[..end].to_vec()
    }

    const MB: usize = 1 << 20;

    #[test]
    fn crafted_deflate_inflates_to_what_it_says() {
        let raw = deflate_run(b"[{}", b' ', 1000, b"]");
        assert_eq!(miniz_oxide::inflate::decompress_to_vec(&raw).unwrap(), [&b"[{}"[..], &[b' '; 1000], b"]"].concat());
        assert!(deflate_run(b"", b' ', 300 * MB, b"").len() < 3 * MB, "a few MB on disk");
    }

    // A bare scalar can't be a conversation: one that runs past a conversation's limit is refused, never buffered whole
    // (`[1111…` grew `el` until the allocator aborted the process)
    #[test]
    fn a_huge_scalar_element_is_refused() {
        struct Ones(usize, bool);
        impl Read for Ones {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let n = buf.len().min(self.0);
                buf[..n].fill(b'1');
                if !self.1 && n > 0 {
                    (buf[0], self.1) = (b'[', true);
                }
                self.0 -= n;
                Ok(n)
            }
        }
        let mut longest = 0;
        let r = each_element(Ones(MAX_ELEMENT + MB, false), |b| {
            longest = longest.max(b.len());
            Ok(())
        });
        assert!(longest <= MAX_ELEMENT, "no element past the limit reaches the parser: {longest}");
        let got = match r {
            Ok(()) => "Ok".to_string(),
            Err(Cut::Not) => "Not".to_string(),
            Err(Cut::Early) => "Early (the whole scalar was buffered)".to_string(),
            Err(Cut::Fail(e)) => return assert!(!e.is_empty()),
        };
        panic!("a scalar of {} MB must fail the import, got {got}", (MAX_ELEMENT + MB) / MB);
    }

    // A ZIP entry that inflates past 256 MB is refused with an error the page shows, though each element in it is small
    // (here: a conversation, then 300 MB of whitespace between elements)
    #[test]
    fn a_zip_entry_inflating_past_its_cap_is_refused() {
        let _one = writing();
        let dir = tmp("bomb");
        let answers = dir.join("Answers");
        let db = db::open(&answers).unwrap();
        let file = dir.join("chatgpt-export.zip");
        std::fs::write(&file, zip_deflated(&[("conversations.json", &deflate_run(&chatgpt_open(), b' ', 300 * MB, b"]"))])).unwrap();
        let r = run(&file, &answers, &db, &settings(json!([])));
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
        let e = r.expect_err("300 MB inflated from one entry");
        assert!(e != NOT_EXPORT && e != NO_CHATS, "a size error, not {e:?}");
    }

    // Entries each under the per-entry cap still stop once the import has inflated 512 MB in all
    #[test]
    fn a_zip_inflating_past_the_import_total_is_refused() {
        let _one = writing();
        let dir = tmp("bomb-total");
        let answers = dir.join("Answers");
        let db = db::open(&answers).unwrap();
        let file = dir.join("chatgpt-export.zip");
        let padding = deflate_run(b"[", b' ', 200 * MB, b"]");
        let first = deflate_run(&chatgpt_open(), b' ', 200 * MB, b"]");
        std::fs::write(&file, zip_deflated(&[("conversations.json", &first), ("conversations-2.json", &padding), ("conversations-3.json", &padding)])).unwrap();
        let r = run(&file, &answers, &db, &settings(json!([])));
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
        let e = r.expect_err("600 MB inflated in all");
        assert!(e != NOT_EXPORT && e != NO_CHATS, "a size error, not {e:?}");
    }

    // Takeout's activity page past the cap is refused, not read whole (it was read up to 1 GiB, then parsed)
    #[test]
    fn a_gemini_html_entry_past_its_cap_is_refused() {
        let _one = writing();
        let dir = tmp("bomb-html");
        let answers = dir.join("Answers");
        let db = db::open(&answers).unwrap();
        let file = dir.join("takeout.zip");
        let page = deflate_run(&fixture("import-gemini.html"), b' ', 300 * MB, b"");
        std::fs::write(&file, zip_deflated(&[("Takeout/My Activity/Gemini Apps/MyActivity.html", &page)])).unwrap();
        let r = run(&file, &answers, &db, &settings(json!([])));
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
        let e = r.expect_err("a 300 MB activity page");
        assert!(e != NOT_EXPORT && e != NO_CHATS, "a size error, not {e:?}");
    }
}
