// The notes apart from their window (notes.rs, light/notes.rs): what a note step does to them, their JSON, and the notes file,
// read once at startup and written whole, each on a worker. A note's text and a quote's source are never logged.
use std::{
    collections::{hash_map::RandomState, HashMap},
    hash::{BuildHasher, Hasher},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Condvar, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};

use crate::{
    core::{self, CoreMsg},
    notes_files::{self, Fact, Made},
    paths,
    pure::{self, FileSrc, Note, NoteBlock, NoteFile},
    store,
};

#[derive(PartialEq)]
pub enum Read {
    Waiting,
    Done,
    Kept,  // a newer Rondell's file (or blocks this one doesn't know): never written over
    Retry, // the file couldn't be opened (another program has it): read again at the next open, not written meanwhile
}

// What the page is sent as the note opens, the page loads and the note closes, apart from the windows (tested without
// one). A show waits until the page says "ready"; a note step's quote for a note already shown goes into the page's
// live editor (a "quote" op), never as a show from Rust's copy over typing not saved yet.
#[derive(Default)]
pub struct Shows {
    pub ready: bool,            // notes.html said it's loaded
    pub pending: Option<Value>, // a show the page wasn't ready for
}

impl Shows {
    // A note step with its quote ({text, src}); shown: the note was up already. The op to send now, if any, and whether
    // a quote went into the note here (to be written): a page still loading has one show waiting, and a quote it holds
    // goes into the note before this one, or stays with the show when this one has none.
    pub fn open(&mut self, notes: &mut pure::Notes, shown: bool, quote: Option<Value>, show: impl Fn(&pure::Notes) -> Value) -> (Option<Value>, bool) {
        if shown && self.ready {
            return (quote.map(|q| json!({"op": "quote", "quote": q})), false);
        }
        let (mut quote, mut quoted) = (quote, false);
        if let Some(old) = self.pending.take().map(|p| p["quote"].clone()).filter(Value::is_object) {
            if quote.is_some() {
                add_quote(notes, &old);
                quoted = true;
            } else {
                quote = Some(old);
            }
        }
        let mut op = show(notes);
        if let Some(q) = quote {
            op["quote"] = q;
        }
        if self.ready {
            return (Some(op), quoted);
        }
        self.pending = Some(op);
        (None, quoted)
    }

    // "ready": the show waiting, else one of the note as it is, when the note is up
    pub fn ready(&mut self, notes: &pure::Notes, shown: bool, show: impl Fn(&pure::Notes) -> Value) -> Option<Value> {
        self.ready = true;
        shown.then(|| self.pending.take().unwrap_or_else(|| show(notes)))
    }

    // The note closes: a quote the page never got goes into the note here. true: one did (to be written).
    pub fn close(&mut self, notes: &mut pure::Notes) -> bool {
        let Some(q) = self.pending.take().map(|p| p["quote"].clone()).filter(Value::is_object) else { return false };
        add_quote(notes, &q);
        true
    }

    // The list changed outside the page: a "list" op for a page showing the note, or the show waiting gets it
    pub fn listed(&mut self, notes: &pure::Notes, shown: bool) -> Option<Value> {
        if let Some(p) = &mut self.pending {
            p["list"] = list_json(notes);
            return None;
        }
        (shown && self.ready).then(|| json!({"op": "list", "list": list_json(notes)}))
    }
}

pub const GONE: &str = "Note: that note is gone";
pub const NOTHING: &str = "Note: nothing to add";

// A note step's command as the engine sent it (note_command); missing = add · the current note · the sticky note
pub struct Step {
    pub act: &'static str, // add | open | close
    pub which: Which,
    pub show: &'static str,              // sticky | panel | none (an Add's only)
    pub quote: Option<(String, String)>, // the selected text and its source
    pub text: Option<String>,            // a step's text
    pub files: Vec<Made>,                // made on the run's worker: shortcuts, a saved copy
    pub hud: Option<String>,             // what couldn't be added
}

#[derive(Debug, PartialEq)]
pub enum Which {
    Current,
    New,
    Id(String),
}

impl Step {
    pub fn of(v: &Value) -> Self {
        let s = |k: &str| v[k].as_str().unwrap_or("");
        let act = match s("do") {
            "open" => "open",
            "close" => "close",
            _ => "add",
        };
        let which = match s("note") {
            "new" => Which::New,
            id if pure::note_id_ok(id) => Which::Id(id.to_string()),
            _ => Which::Current,
        };
        let show = match s("show") {
            "panel" => "panel",
            "none" if act == "add" => "none",
            _ => "sticky",
        };
        let add = act == "add";
        let quote = v["quote"].as_str().filter(|q| add && !q.trim().is_empty()).map(|q| (q.to_string(), s("src").to_string()));
        let text = v["text"].as_str().map(note_text).filter(|t| add && !t.is_empty());
        let files = v["files"].as_array().into_iter().flatten().filter(|_| add).filter_map(made_of).collect();
        let hud = v["hud"].as_str().filter(|h| !h.is_empty()).map(str::to_string);
        Step { act, which, show, quote, text, files, hud }
    }
}

pub const UNREAD: &str = "Notes couldn't be read; trying again next time";
pub const NEWER: &str = concat!("Notes were saved by a newer ", crate::brand::app_name!());

// The read is over: the note steps that waited for it, to run in the order they came (Ok) when it was done; else they're
// dropped and the status pill tells them why (Err: None when none waited)
pub fn unqueue(queued: &mut Vec<Value>, done: bool, why: &str) -> Result<Vec<Value>, Option<String>> {
    let waited = std::mem::take(queued);
    if done {
        return Ok(waited);
    }
    Err((!waited.is_empty()).then(|| why.to_string()))
}

// A note step that names a note not known yet while the notes file is still being read: it waits for the read, so that
// note isn't said to be gone
pub fn waits(read: &Read, notes: &pure::Notes, s: &Step) -> bool {
    *read == Read::Waiting && matches!(&s.which, Which::Id(id) if !notes.notes.iter().any(|n| n.id == *id))
}

// What a note step does to the notes and what the page is sent now, apart from the windows (tested without one)
#[derive(Debug, Default, PartialEq)]
pub struct Stepped {
    pub ops: Vec<Value>,      // for the page, which shows the note and is ready
    pub added: Vec<String>,   // files the page got rows for now: their previews and facts follow
    pub write: bool,          // the notes changed here
    pub open: bool,           // the note window shows the current note (Notes::open, with the step's quote)
    pub check: bool,          // the page was switched to another note: its files are looked at
    pub refresh: bool,        // the page is still loading the current note, which changed
    pub panel: bool,          // the sticky note shown becomes the panel (a "mode" op tells a ready page)
    pub said: Option<String>, // the status pill's text
}

// shown: the note window is up, ready: its page too, panel: it's the panel (Show panel turns a sticky note into it; Show
// sticky leaves the panel as it is). Which note: the current one, a new one (the empty one left goes)
// or the picked one, which must be there; shown, it becomes the current one (Open, or Add shown) or, an Add not shown,
// it stays the one shown (a new one is made beside it). The addition goes into the page's live editor when that shows
// the note (the page saves it), else into the note here. Ids: new_id.
pub fn stepped(
    notes: &mut pure::Notes,
    shows: &mut Shows,
    facts: &mut HashMap<String, Fact>,
    (shown, panel): (bool, bool),
    s: Step,
    now: u64,
    mut new_id: impl FnMut() -> String,
) -> Stepped {
    let ready = shows.ready;
    let mut out = Stepped { said: s.hud, ..Default::default() };
    if let Which::Id(id) = &s.which {
        if !notes.notes.iter().any(|n| n.id == *id) {
            out.said = Some(GONE.into());
            return out;
        }
    }
    let files: Vec<NoteFile> = s
        .files
        .into_iter()
        .map(|m| {
            let f = NoteFile { id: new_id(), name: m.name, src: m.src };
            facts.insert(f.id.clone(), m.fact);
            f
        })
        .collect();
    let quiet = s.show == "none";
    if quiet && s.quote.is_none() && s.text.is_none() && files.is_empty() {
        out.said = out.said.or_else(|| Some(NOTHING.into()));
        return out;
    }
    // Its blocks; a quote to show goes to the page with the note instead (Notes::open, Shows: the page's insert and caret)
    let mut blocks: Vec<NoteBlock> = s.text.iter().map(|t| NoteBlock::Text(t.clone())).collect();
    blocks.extend(files.iter().map(|f| NoteBlock::File(f.id.clone())));
    let before = notes.current.clone();
    let switches = match &s.which {
        Which::Id(id) => !(quiet && shown) && *id != before,
        Which::New => !(quiet && shown),
        Which::Current => false,
    };
    // A quote the page loading hasn't got yet is the note's it was for, as at a close
    if switches && shows.close(notes) {
        out.write = true;
    }
    let id = match s.which {
        Which::Id(id) if quiet && shown => id,
        Which::Id(id) => {
            notes.select(&id);
            id
        }
        Which::New if quiet && shown => {
            let id = new_id();
            notes.notes.insert(0, Note { id: id.clone(), created: now, updated: now, blocks: Vec::new(), files: Vec::new() });
            id
        }
        Which::New => {
            notes.new_note(new_id(), now);
            notes.current.clone()
        }
        Which::Current => {
            notes.open(new_id(), now);
            notes.current.clone()
        }
    };
    let switched = notes.current != before;
    let live = shown && ready && id == notes.current && !switched;
    let quote_here = quiet.then_some(s.quote).flatten();
    if live {
        if let Some((text, src)) = &quote_here {
            out.ops.push(json!({"op": "quote", "quote": {"text": text, "src": src}}));
        }
        if let Some(text) = &s.text {
            out.ops.push(json!({"op": "add", "text": text}));
        }
        if !files.is_empty() {
            out.ops.push(json!({"op": "add", "files": files.iter().map(|f| view_json(f, &facts[&f.id])).collect::<Vec<_>>()}));
            out.added = files.iter().map(|f| f.id.clone()).collect();
        }
    }
    if let Some((text, src)) = quote_here {
        blocks.insert(0, NoteBlock::Quote { text, src });
    }
    // What its title will be once added (the page saves a live one)
    let mut note = notes.notes.iter().find(|n| n.id == id).cloned();
    if let Some(n) = note.as_mut() {
        n.add(blocks.clone(), files.clone());
    }
    if live {
        notes.attach(files);
    } else if !blocks.is_empty() {
        notes.add(&id, blocks, files, now);
        out.write = true;
        out.refresh = quiet && shown && !ready && id == notes.current;
    }
    out.write |= switched;
    if quiet {
        out.said = out.said.or_else(|| Some(added_text(&note.map(|n| n.title()).unwrap_or_default())));
        return out;
    }
    if switched && shown && ready {
        out.ops.insert(0, json!({"op": "note", "note": notes.current().map(|n| note_json(n, facts)).unwrap_or(Value::Null), "list": list_json(notes)}));
        out.check = true;
    }
    if shown && !panel && s.show == "panel" {
        out.panel = true;
        if ready {
            out.ops.push(json!({"op": "mode", "mode": "panel"}));
        }
    }
    out.open = true;
    out
}

// "Added to “Groceries”" (the title cut to 40 characters)
pub fn added_text(title: &str) -> String {
    match title.trim() {
        "" => "Added to the note".into(),
        t => format!("Added to “{}”", core::engine::text::clip(t, 40)),
    }
}

// A step's text as note lines: Windows line ends become the page's, no empty lines before or after it
pub fn note_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim_start_matches('\n').trim_end().to_string()
}

pub fn add_quote(notes: &mut pure::Notes, q: &Value) {
    notes.add_quote(q["text"].as_str().unwrap_or(""), q["src"].as_str().unwrap_or(""), now_ms());
}

// Whether a read (the "notes-loaded" command) lets the sweep delete copies: only a notes file that was there and read
// whole names every blob in use. None yet (deleted, a fresh profile) or moved aside to .bad, its blobs may still be
// named by the file a user puts back.
pub fn sweeps(v: &Value) -> bool {
    v["error"].is_null() && v["moved"].is_null() && v["data"].is_object() && from_file(&v["data"]).is_ok()
}

// Reads the notes file on a worker; the App gets it as the "notes-loaded" command
pub fn load_later() {
    let file = paths::notes_file();
    core::spawn_job("notes", move || core::send(CoreMsg::Command(read_file(&file))));
}

// The "notes-loaded" command for the file. One that isn't JSON is moved aside to <name>.bad (an older .bad goes), so
// notes start afresh and save again; one that can't be opened stays as it is.
pub fn read_file(file: &Path) -> Value {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return json!({"cmd": "notes-loaded", "data": null}),
        Err(e) => return json!({"cmd": "notes-loaded", "error": e.to_string()}),
    };
    if let Ok(data) = serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)) {
        return json!({"cmd": "notes-loaded", "data": data});
    }
    let mut bad = file.as_os_str().to_owned();
    bad.push(".bad");
    let bad = PathBuf::from(bad);
    match std::fs::rename(file, &bad) {
        Ok(()) => json!({"cmd": "notes-loaded", "data": null, "moved": bad.file_name().map(|n| n.to_string_lossy().into_owned())}),
        Err(e) => json!({"cmd": "notes-loaded", "error": e.to_string()}),
    }
}

// The newest bytes wait here for the one worker writing them
pub struct Slot {
    bytes: Option<Vec<u8>>,
    running: bool,
    now: bool, // newer bytes came or Exit asked (retry_now): a failed write's back-off ends
}

static SLOT: Mutex<Slot> = Mutex::new(Slot { bytes: None, running: false, now: false });
static WAKE: Condvar = Condvar::new();

// A failed write (a full disk, notes.json held by another program) is tried again after RETRY, doubling to RETRY_MOST
pub const RETRY: Duration = Duration::from_secs(1);
pub const RETRY_MOST: Duration = Duration::from_secs(60);

pub fn save_later(bytes: Vec<u8>) {
    let mut slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
    slot.bytes = Some(bytes);
    slot.now = true;
    WAKE.notify_all();
    if slot.running {
        return;
    }
    slot.running = true;
    drop(slot);
    let file = paths::notes_file();
    let started = core::spawn_job("notes save", move || write_waiting(&file, RETRY));
    if !started {
        SLOT.lock().unwrap_or_else(|e| e.into_inner()).running = false;
    }
}

// Writes what waits in SLOT until nothing does. A failed write's bytes go back (unless newer came) and are tried again
// after `wait`, doubling to RETRY_MOST, or at once when newer come or Exit asks: the session's typing isn't dropped.
pub fn write_waiting(file: &Path, first: Duration) {
    let mut wait = first;
    loop {
        let next = {
            let mut slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
            slot.now = false;
            let next = slot.bytes.take();
            slot.running = next.is_some();
            next
        };
        let Some(bytes) = next else { return };
        let Err(e) = store::write_atomic(file, &bytes) else {
            wait = first;
            continue;
        };
        crate::log(&format!("notes: couldn't save, trying again ({e})"));
        let mut slot = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        slot.bytes.get_or_insert(bytes);
        drop(WAKE.wait_timeout_while(slot, wait, |s| !s.now).unwrap_or_else(|e| e.into_inner()));
        wait = (wait * 2).min(RETRY_MOST);
    }
}

// Exit: a save waiting out a failed write's back-off is tried again now, before Exit gives up on it
pub fn retry_now() {
    SLOT.lock().unwrap_or_else(|e| e.into_inner()).now = true;
    WAKE.notify_all();
}

// A save is still being written (Exit waits for it)
pub fn saving() -> bool {
    SLOT.lock().unwrap_or_else(|e| e.into_inner()).running
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

// 16 hex digits (pure::note_id_ok)
pub fn new_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let mut h = RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    h.write_u64(N.fetch_add(1, Ordering::Relaxed));
    format!("{:016x}", h.finish())
}

// --- The notes as JSON: the file {"v": 1, "current", "notes": [{id, created, updated, blocks}]} and the page's ops ---

pub fn block_json(b: &NoteBlock) -> Value {
    match b {
        NoteBlock::Text(text) => json!({"t": "text", "text": text}),
        NoteBlock::Quote { text, src } => json!({"t": "quote", "text": text, "src": src}),
        NoteBlock::File(id) => json!({"t": "file", "id": id}),
    }
}

pub fn block_of(b: &Value) -> Option<NoteBlock> {
    let text = || b["text"].as_str().map(str::to_string);
    match b["t"].as_str()? {
        "text" => Some(NoteBlock::Text(text()?)),
        "quote" => Some(NoteBlock::Quote { text: text()?, src: b["src"].as_str().unwrap_or("").to_string() }),
        // An id no file of the note has is dropped where the note's files are known (from_file, pure::Notes::save)
        "file" => Some(NoteBlock::File(b["id"].as_str().unwrap_or("").to_string())),
        _ => None,
    }
}

// Blocks as the page posts them; anything else is dropped
pub fn blocks_of(v: &Value) -> Vec<NoteBlock> {
    v.as_array().into_iter().flatten().filter_map(block_of).collect()
}

// A file as the notes file keeps it: {id, name, ref: {path, vol, rel, fid, dir?}} or {id, name, copy: {blob, bytes, w, h}}
pub fn file_json(f: &NoteFile) -> Value {
    match &f.src {
        FileSrc::Ref { path, vol, rel, fid, dir } => {
            let mut r = json!({"path": path, "vol": vol, "rel": rel, "fid": fid});
            if *dir {
                r["dir"] = json!(true);
            }
            json!({"id": f.id, "name": f.name, "ref": r})
        }
        FileSrc::Copy { blob, bytes, w, h } => json!({"id": f.id, "name": f.name, "copy": {"blob": blob, "bytes": bytes, "w": w, "h": h}}),
    }
}

// None: a bad id, a copy whose blob isn't one of ours (pure::blob_ok), neither kind
pub fn file_of(v: &Value) -> Option<NoteFile> {
    let id = v["id"].as_str().filter(|id| pure::note_id_ok(id))?.to_string();
    let name = v["name"].as_str()?.to_string();
    Some(NoteFile { id, name, src: src_of(v)? })
}

pub fn src_of(v: &Value) -> Option<FileSrc> {
    let s = |o: &Value, k: &str| o[k].as_str().unwrap_or("").to_string();
    Some(if let Some(r) = v.get("ref").filter(|r| r.is_object()) {
        FileSrc::Ref {
            path: r["path"].as_str().filter(|p| !p.is_empty())?.to_string(),
            vol: s(r, "vol"),
            rel: s(r, "rel"),
            fid: s(r, "fid"),
            dir: r["dir"] == true,
        }
    } else {
        let c = &v["copy"];
        let n = |k: &str| c[k].as_u64().unwrap_or(0);
        FileSrc::Copy { blob: c["blob"].as_str().filter(|b| pure::blob_ok(b))?.to_string(), bytes: n("bytes"), w: n("w") as u32, h: n("h") as u32 }
    })
}

// A file a note step made on its worker (notes_files::take, picture), as its "note" command carries it: the file as the
// notes file keeps it, with no id yet, and its quiet line
pub fn made_json(m: &Made) -> Value {
    let mut v = file_json(&NoteFile { id: String::new(), name: m.name.clone(), src: m.src.clone() });
    if let Some(o) = v.as_object_mut() {
        o.remove("id");
    }
    v["meta"] = m.fact.meta.clone().into();
    v
}

pub fn made_of(v: &Value) -> Option<Made> {
    let (name, src) = (v["name"].as_str()?.to_string(), src_of(v)?);
    let fact = Fact { kind: notes_files::kind_of(&name, &src), state: "ok", meta: v["meta"].as_str().unwrap_or("").to_string() };
    Some(Made { name, src, fact })
}

// What the page gets of a file: never its path
pub fn view_json(f: &NoteFile, fact: &Fact) -> Value {
    json!({"id": f.id, "name": f.name, "kind": fact.kind, "state": fact.state, "meta": fact.meta, "copy": matches!(f.src, FileSrc::Copy { .. })})
}

pub fn note_json(n: &Note, facts: &HashMap<String, Fact>) -> Value {
    let files: Vec<Value> = n.files.iter().map(|f| view_json(f, &facts.get(&f.id).cloned().unwrap_or_else(|| Fact::guess(f)))).collect();
    json!({"id": n.id, "blocks": n.blocks.iter().map(block_json).collect::<Vec<_>>(), "files": files})
}

pub fn list_json(notes: &pure::Notes) -> Value {
    notes.list().into_iter().map(|(id, title)| json!({"id": id, "title": title})).collect()
}

pub fn notes_reply(notes: &pure::Notes, loaded: bool) -> Value {
    json!({"op": "notes", "notes": list_json(notes), "loaded": loaded})
}

// calm: settings reduceMotion; voice: voice input's state, once known (Null: none yet)
pub fn show_json(notes: &pure::Notes, panel: bool, pinned: bool, calm: bool, facts: &HashMap<String, Fact>, voice: &Value) -> Value {
    let note = notes.current().map(|n| note_json(n, facts)).unwrap_or(Value::Null);
    let mut op = json!({"op": "show", "mode": if panel { "panel" } else { "note" }, "note": note, "list": list_json(notes), "pinned": pinned, "calm": calm});
    if voice.is_object() {
        op["voice"] = voice.clone();
    }
    op
}

// Empty notes aren't kept
pub fn file_bytes(notes: &pure::Notes) -> Vec<u8> {
    let kept: Vec<Value> = notes
        .notes
        .iter()
        .filter(|n| !n.is_empty())
        .map(|n| {
            let mut v = json!({"id": n.id, "created": n.created, "updated": n.updated, "blocks": n.blocks.iter().map(block_json).collect::<Vec<_>>()});
            if !n.files.is_empty() {
                v["files"] = n.files.iter().map(file_json).collect();
            }
            v
        })
        .collect();
    serde_json::to_vec(&json!({"v": 1, "current": notes.current, "notes": kept})).unwrap_or_default()
}

// null: no file yet. Err: a file this Rondell can't take whole (another version, a block it doesn't know), which is kept
// as it is. Notes with a bad id and empty ones are dropped, so are file blocks naming no file of the note and files no
// block names.
pub fn from_file(v: &Value) -> Result<pure::Notes, ()> {
    if v.is_null() {
        return Ok(pure::Notes::default());
    }
    let notes = v["notes"].as_array().filter(|_| v["v"] == 1).ok_or(())?;
    let mut read = Vec::new();
    for n in notes {
        let mut blocks = n["blocks"].as_array().ok_or(())?.iter().map(block_of).collect::<Option<Vec<_>>>().ok_or(())?;
        let Some(id) = n["id"].as_str().filter(|id| pure::note_id_ok(id)) else { continue };
        let mut files: Vec<NoteFile> = n["files"].as_array().into_iter().flatten().filter_map(file_of).collect();
        blocks.retain(|b| !matches!(b, NoteBlock::File(fid) if !files.iter().any(|f| &f.id == fid)));
        files.retain(|f| blocks.iter().any(|b| matches!(b, NoteBlock::File(fid) if *fid == f.id)));
        let note = Note { id: id.to_string(), created: n["created"].as_u64().unwrap_or(0), updated: n["updated"].as_u64().unwrap_or(0), blocks, files };
        if !note.is_empty() {
            read.push(note);
        }
    }
    let mut notes = pure::Notes { current: v["current"].as_str().unwrap_or("").to_string(), notes: read, ..Default::default() };
    notes.sort();
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_round_trip_the_file() {
        let notes = pure::Notes {
            current: "00000000000000a1".into(),
            notes: vec![
                Note {
                    id: "00000000000000a1".into(),
                    created: 1,
                    updated: 30,
                    blocks: vec![NoteBlock::Text("Tea\nline two".into()), NoteBlock::Quote { text: "Чай — напиток".into(), src: "ru.wikipedia.org".into() }],
                    files: Vec::new(),
                },
                Note {
                    id: "00000000000000b2".into(),
                    created: 2,
                    updated: 20,
                    blocks: vec![
                        NoteBlock::Quote { text: "お茶は\n飲み物です".into(), src: "ja.wikipedia.org".into() },
                        NoteBlock::Text("\"quoted\" \\ é".into()),
                    ],
                    files: Vec::new(),
                },
                Note { id: "00000000000000c3".into(), created: 3, updated: 10, blocks: vec![NoteBlock::Text("  ".into())], files: Vec::new() },
            ],
            ..Default::default()
        };
        let bytes = file_bytes(&notes);
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!((v["v"].as_u64(), v["notes"].as_array().map(Vec::len)), (Some(1), Some(2)), "the empty note isn't kept");
        assert_eq!(v["notes"][0]["blocks"][1], json!({"t": "quote", "text": "Чай — напиток", "src": "ru.wikipedia.org"}));
        let back = from_file(&v).unwrap();
        assert_eq!(back.current, notes.current);
        assert_eq!(back.notes, notes.notes[..2]);
        assert_eq!(list_json(&back), json!([{"id": "00000000000000a1", "title": "Tea"}, {"id": "00000000000000b2", "title": "お茶は"}]));
        // Read newest first, whatever the file's order; bad ids are dropped
        let mut v = json!({"v": 1, "current": "x", "notes": [
            {"id": "00000000000000c3", "updated": 1, "blocks": [{"t": "text", "text": "old"}]},
            {"id": "00000000000000d4", "updated": 9, "blocks": [{"t": "quote", "text": "q"}, {"t": "text", "text": "new"}]},
            {"id": "../evil", "updated": 5, "blocks": [{"t": "text", "text": "x"}]}]});
        let back = from_file(&v).unwrap();
        assert_eq!(back.list(), [("00000000000000d4".to_string(), "q".to_string()), ("00000000000000c3".to_string(), "old".to_string())]);
        assert_eq!(from_file(&Value::Null), Ok(pure::Notes::default()), "no file yet");
        // A newer Rondell's file, or a block this one doesn't know: refused whole, never partly read
        v["notes"][1]["blocks"][0]["t"] = json!("image");
        assert_eq!(from_file(&v), Err(()));
        for newer in [json!({"v": 2, "notes": []}), json!({"notes": []}), json!({"v": 1, "notes": {}}), json!([])] {
            assert_eq!(from_file(&newer), Err(()), "{newer}");
        }
        assert!(pure::note_id_ok(&new_id()) && new_id() != new_id());
    }

    // Files in notes: written with the note, read back; a block naming no file of its note and a file no block names go,
    // so does a copy whose blob isn't one of ours. The page's view never carries a path.
    #[test]
    fn notes_keep_their_files() {
        let blob = format!("{}.png", "ab".repeat(32));
        let shortcut = NoteFile {
            id: "00000000000000f1".into(),
            name: "Отчёт 2024.pdf".into(),
            src: FileSrc::Ref {
                path: r"C:\Users\me\Документы\Отчёт 2024.pdf".into(),
                vol: r"\\?\Volume{1b2c}\".into(),
                rel: r"Users\me\Документы\Отчёт 2024.pdf".into(),
                fid: "0".repeat(32),
                dir: false,
            },
        };
        let folder = NoteFile {
            id: "00000000000000f2".into(),
            name: "写真".into(),
            src: FileSrc::Ref { path: r"D:\写真".into(), vol: String::new(), rel: String::new(), fid: String::new(), dir: true },
        };
        let copy = NoteFile {
            id: "00000000000000f3".into(),
            name: "Pasted image.png".into(),
            src: FileSrc::Copy { blob: blob.clone(), bytes: 1234, w: 1280, h: 720 },
        };
        let blocks =
            vec![NoteBlock::File(shortcut.id.clone()), NoteBlock::Text("x".into()), NoteBlock::File(folder.id.clone()), NoteBlock::File(copy.id.clone())];
        let note = Note { id: "00000000000000a1".into(), created: 1, updated: 2, blocks, files: vec![shortcut.clone(), folder.clone(), copy.clone()] };
        let notes = pure::Notes { current: note.id.clone(), notes: vec![note], ..Default::default() };
        let mut v: Value = serde_json::from_slice(&file_bytes(&notes)).unwrap();
        assert_eq!(v["notes"][0]["blocks"][0], json!({"t": "file", "id": "00000000000000f1"}));
        assert_eq!(
            v["notes"][0]["files"][1],
            json!({"id": "00000000000000f2", "name": "写真", "ref": {"path": r"D:\写真", "vol": "", "rel": "", "fid": "", "dir": true}})
        );
        assert_eq!(v["notes"][0]["files"][2]["copy"], json!({"blob": blob, "bytes": 1234, "w": 1280, "h": 720}));
        assert_eq!(from_file(&v), Ok(notes.clone()));
        let only_files = Note { blocks: vec![NoteBlock::File(folder.id.clone())], files: vec![folder.clone()], ..notes.notes[0].clone() };
        assert_eq!(only_files.title(), "写真");
        // An unknown id's block and an unnamed file go; a blob that isn't a sha256 name drops its file (and its block)
        v["notes"][0]["blocks"].as_array_mut().unwrap().push(json!({"t": "file", "id": "00000000000000ff"}));
        v["notes"][0]["files"].as_array_mut().unwrap().push(json!({"id": "00000000000000f9", "name": "x", "ref": {"path": r"C:\x"}}));
        v["notes"][0]["files"][2]["copy"]["blob"] = json!(r"..\..\evil.png");
        let back = from_file(&v).unwrap();
        assert_eq!(back.notes[0].blocks, notes.notes[0].blocks[..3]);
        assert_eq!(back.notes[0].files, [shortcut.clone(), folder.clone()]);
        // The page's view: kind, state, line, copy; no path
        let view = note_json(&notes.notes[0], &HashMap::new());
        assert_eq!(view["files"][0], json!({"id": "00000000000000f1", "name": "Отчёт 2024.pdf", "kind": "pdf", "state": "ok", "meta": "", "copy": false}));
        assert_eq!(
            (view["files"][1]["kind"].as_str(), view["files"][2]["kind"].as_str(), view["files"][2]["copy"].as_bool()),
            (Some("folder"), Some("image"), Some(true))
        );
        assert!(!view.to_string().contains(r"Users\\me") && !view.to_string().contains("Volume"), "never a path");
    }

    // Copies are swept only after a notes file that was there was read whole: never with none yet, after one was moved
    // aside as not JSON, couldn't be opened or is a newer Rondell's
    #[test]
    fn the_sweep_waits_for_a_whole_read() {
        assert!(sweeps(&json!({"cmd": "notes-loaded", "data": {"v": 1, "notes": []}})));
        assert!(!sweeps(&json!({"cmd": "notes-loaded", "data": null})), "no file: the blobs may be named by one put back");
        assert!(!sweeps(&json!({"cmd": "notes-loaded", "error": "busy"})));
        assert!(!sweeps(&json!({"cmd": "notes-loaded", "data": {"v": 2, "notes": []}})));
        let file = paths::local_dir().join("notes-sweep-test.json");
        std::fs::write(&file, "{\"v\":1,\"notes\":[").unwrap();
        let read = read_file(&file);
        assert!(read["moved"].is_string() && !sweeps(&read), "moved aside");
        let _ = std::fs::remove_file(paths::local_dir().join("notes-sweep-test.json.bad"));
    }

    // A file that isn't JSON is moved aside to .bad (replacing an older one) and the notes start afresh
    #[test]
    fn a_broken_file_is_moved_aside() {
        let file = paths::local_dir().join("notes-bad-test.json");
        let bad = paths::local_dir().join("notes-bad-test.json.bad");
        std::fs::write(&bad, "older").unwrap();
        std::fs::write(&file, "{\"v\":1,\"notes\":[").unwrap();
        assert_eq!(read_file(&file), json!({"cmd": "notes-loaded", "data": null, "moved": "notes-bad-test.json.bad"}));
        assert!(!file.exists());
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{\"v\":1,\"notes\":[");
        assert_eq!(read_file(&file), json!({"cmd": "notes-loaded", "data": null}), "no file now");
        std::fs::write(&file, "\u{FEFF}{\"v\":1,\"notes\":[]}").unwrap();
        assert_eq!(read_file(&file)["data"]["v"], 1, "a BOM is fine");
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&bad);
    }

    // The page's side of the note window: a quote is never lost to a page still loading (closed before it was ready, two
    // quotes while it loads), a quote for a note shown and ready goes to its live editor, the list stays fresh
    #[test]
    fn quotes_wait_for_the_page() {
        let facts = HashMap::new();
        let show = |n: &pure::Notes| show_json(n, false, false, false, &facts, &Value::Null);
        let q = |t: &str| json!({"text": t, "src": "ja.wikipedia.org"});
        let quote = |t: &str| NoteBlock::Quote { text: t.into(), src: "ja.wikipedia.org".into() };
        let blocks = |n: &pure::Notes| n.current().map(|n| n.blocks.clone()).unwrap_or_default();
        let fresh = || {
            let mut notes = pure::Notes::default();
            notes.open("00000000000000a1".into(), 1);
            (Shows::default(), notes)
        };
        // Closed before the page was ready: the quote goes into the note, which is kept
        let (mut s, mut notes) = fresh();
        assert_eq!(s.open(&mut notes, false, Some(q("お茶")), show), (None, false));
        assert!(s.close(&mut notes) && s.pending.is_none());
        assert!(!notes.leave() && blocks(&notes) == [quote("お茶")]);
        assert!(!s.close(&mut notes), "nothing waits");
        // Two quotes while it loads: the first into the note here, the second with the show "ready" gets; a step without a
        // quote meanwhile keeps the one waiting
        let (mut s, mut notes) = fresh();
        s.open(&mut notes, false, Some(q("one")), show);
        assert_eq!(s.open(&mut notes, true, Some(q("two")), show), (None, true));
        assert_eq!(s.open(&mut notes, true, None, show), (None, false));
        let shown = s.ready(&notes, true, show).unwrap();
        assert_eq!((shown["op"].as_str(), &shown["quote"]), (Some("show"), &q("two")));
        assert_eq!(shown["note"]["blocks"], json!([{"t": "quote", "text": "one", "src": "ja.wikipedia.org"}]));
        // Shown and ready: a "quote" op, never a show over the live editor; nothing without a quote
        assert_eq!(
            s.open(&mut notes, true, Some(q("three")), show),
            (Some(json!({"op": "quote", "quote": {"text": "three", "src": "ja.wikipedia.org"}})), false)
        );
        assert_eq!(s.open(&mut notes, true, None, show), (None, false));
        assert_eq!(blocks(&notes), [quote("one")], "the page adds it and saves");
        assert!(!s.close(&mut notes));
        // Opened again with the page ready: a show at once; "ready" while the note is closed sends nothing
        assert_eq!(s.open(&mut notes, false, None, show).0.map(|op| op["op"].clone()), Some(json!("show")));
        assert_eq!(Shows::default().ready(&notes, false, show), None);
        // The file read while the page loads: the show waiting gets the list; once ready, a "list" op; closed, nothing
        let (mut s, mut notes) = fresh();
        s.open(&mut notes, false, None, show);
        let read = Note { id: "00000000000000b2".into(), created: 5, updated: 5, blocks: vec![NoteBlock::Text("read".into())], files: Vec::new() };
        notes.merge(pure::Notes { notes: vec![read], ..Default::default() });
        assert_eq!(s.listed(&notes, true), None);
        assert_eq!(s.pending.as_ref().map(|p| p["list"].clone()), Some(list_json(&notes)));
        assert_eq!(s.ready(&notes, true, show).map(|p| p["list"].clone()), Some(list_json(&notes)));
        assert_eq!(s.listed(&notes, true), Some(json!({"op": "list", "list": list_json(&notes)})));
        assert_eq!(s.listed(&notes, false), None);
    }

    fn note_of(id: &str, updated: u64, text: &str) -> Note {
        Note { id: id.into(), created: 1, updated, blocks: vec![NoteBlock::Text(text.into())], files: Vec::new() }
    }

    // A note step's command on the notes, without the windows: which note (current, new, picked; a gone one is said and
    // nothing else happens), what it adds (into the page's live editor when that shows the note, else into the note
    // here), how it shows, and the status pill's text
    #[test]
    fn note_steps() {
        let (a, b, gone) = ("00000000000000a1", "00000000000000b2", "00000000000000ff");
        let base = || pure::Notes { current: a.into(), notes: vec![note_of(a, 20, "Groceries"), note_of(b, 10, "Tea")], ..Default::default() };
        let ids = || {
            let mut n = 0u64;
            move || {
                n += 1;
                format!("{n:016x}")
            }
        };
        let run = |notes: &mut pure::Notes, facts: &mut HashMap<String, Fact>, (shown, ready): (bool, bool), v: Value| {
            stepped(notes, &mut Shows { ready, pending: None }, facts, (shown, false), Step::of(&v), 99, ids())
        };
        let (closed, ready, loading) = ((false, false), (true, true), (true, false));
        let blocks = |notes: &pure::Notes, id: &str| notes.notes.iter().find(|n| n.id == id).map(|n| n.blocks.clone()).unwrap_or_default();
        let t = |s: &str| NoteBlock::Text(s.into());
        let mut facts = HashMap::new();

        // A step's command without "do" (= Add · current · selection · sticky): the note opens and the page adds the quote
        let old = json!({"cmd": "note", "quote": "お茶", "src": "ja.wikipedia.org", "target": 0});
        let s = Step::of(&old);
        assert_eq!((s.act, &s.which, s.show, s.quote.clone()), ("add", &Which::Current, "sticky", Some(("お茶".to_string(), "ja.wikipedia.org".to_string()))));
        let mut notes = base();
        assert_eq!(run(&mut notes, &mut facts, closed, old), Stepped { open: true, ..Default::default() });
        assert_eq!(notes, base(), "the page adds the quote (Shows), not this");

        // A picked note that's gone: said, nothing else, however it would show
        for show in ["none", "panel"] {
            let out = run(&mut notes, &mut facts, ready, json!({"note": gone, "show": show, "text": "x"}));
            assert_eq!((out.said.as_deref(), out.open, out.write, out.ops.len()), (Some(GONE), false, false, 0));
            assert_eq!(notes, base());
        }

        // Don't show, the window closed: into the picked note here, which becomes current; Windows line ends go
        let out = run(&mut notes, &mut facts, closed, json!({"note": b, "show": "none", "text": "\r\nSummary\r\nline\n  "}));
        assert_eq!(blocks(&notes, b), [t("Tea"), t("Summary\nline")]);
        assert_eq!((notes.notes[0].id.as_str(), notes.current.as_str()), (b, b), "the newest, and current");
        assert_eq!((out.said.as_deref(), out.write, out.open, out.ops.len()), (Some("Added to “Tea”"), true, false, 0));
        // The window open on another note: added here, the window keeps its note (the list follows: Notes::relist)
        let mut notes = base();
        let out = run(&mut notes, &mut facts, ready, json!({"note": b, "show": "none", "text": "Summary"}));
        assert_eq!((blocks(&notes, b).len(), notes.current.as_str(), out.write, out.ops.len()), (2, a, true, 0));
        // Open on the note: its live editor gets it (the page saves it), nothing here; the title is the one it will have
        let mut notes = base();
        let out = run(&mut notes, &mut facts, ready, json!({"note": a, "show": "none", "text": "Summary"}));
        assert_eq!(out.ops, [json!({"op": "add", "text": "Summary"})]);
        assert_eq!((notes.clone(), out.write, out.said.as_deref()), (base(), false, Some("Added to “Groceries”")));
        let out = run(&mut notes, &mut facts, ready, json!({"show": "none", "quote": "Кто там?", "src": "ru.wikipedia.org"}));
        assert_eq!(out.ops, [json!({"op": "quote", "quote": {"text": "Кто там?", "src": "ru.wikipedia.org"}})]);
        let mut empty = pure::Notes { current: a.into(), notes: vec![note_of(a, 20, "")], ..Default::default() };
        let out = run(&mut empty, &mut facts, ready, json!({"show": "none", "text": "日本語のメモ"}));
        assert_eq!(out.said.as_deref(), Some("Added to “日本語のメモ”"), "an empty note's title is the addition");
        // The page still loading the note: into the note here, and the show waiting is made again (refresh)
        let mut notes = base();
        let out = run(&mut notes, &mut facts, loading, json!({"show": "none", "text": "Summary"}));
        assert_eq!((blocks(&notes, a), out.refresh, out.write), (vec![t("Groceries"), t("Summary")], true, true));

        // Files: rows with ids and their first facts; live, the page gets their views and they wait in pending
        let blob = format!("{}.jpg", "ab".repeat(32));
        let made = Made {
            name: "Screenshot.jpg".into(),
            src: FileSrc::Copy { blob: blob.clone(), bytes: 5, w: 4, h: 3 },
            fact: Fact { kind: "image", state: "ok", meta: "4 × 3".into() },
        };
        let files = json!([made_json(&made)]);
        let mut notes = base();
        let out = run(&mut notes, &mut facts, ready, json!({"show": "sticky", "files": files}));
        let id = "0000000000000001";
        assert_eq!(
            out.ops,
            [json!({"op": "add", "files": [{"id": id, "name": "Screenshot.jpg", "kind": "image", "state": "ok", "meta": "4 × 3", "copy": true}]})]
        );
        assert_eq!((out.added.clone(), out.open, notes.pending.len(), facts[id].meta.as_str()), (vec![id.to_string()], true, 1, "4 × 3"));
        // Closed: a new note with the rows, current; the one left (with content) stays
        let mut notes = base();
        let out = run(&mut notes, &mut facts, closed, json!({"note": "new", "show": "none", "files": files, "hud": "Only the first 64 were added"}));
        assert_eq!(
            (notes.notes.len(), notes.current.as_str(), blocks(&notes, &notes.current), notes.current().map(|n| n.files.len())),
            (3, "0000000000000002", vec![NoteBlock::File(id.into())], Some(1))
        );
        assert_eq!(out.said.as_deref(), Some("Only the first 64 were added"), "what couldn't be added comes first");
        // A new note while the window shows one: made beside it, which stays shown
        let mut notes = base();
        let out = run(&mut notes, &mut facts, ready, json!({"note": "new", "show": "none", "text": "Fresh"}));
        assert_eq!(
            (notes.notes.len(), notes.current.as_str(), notes.notes[0].title(), out.said.as_deref()),
            (3, a, "Fresh".to_string(), Some("Added to “Fresh”"))
        );

        // Nothing to add, not shown: said; what couldn't be added is said instead
        let mut notes = base();
        assert_eq!(run(&mut notes, &mut facts, closed, json!({"show": "none"})).said.as_deref(), Some(NOTHING));
        assert_eq!(
            run(&mut notes, &mut facts, closed, json!({"show": "none", "files": [], "hud": "Couldn't add that file"})).said.as_deref(),
            Some("Couldn't add that file")
        );
        assert_eq!(notes, base());

        // Shown on another note: the page switches to it (its save of the one it showed first) with the addition in it;
        // Show panel turns the sticky note into the panel
        let out = run(&mut notes, &mut facts, ready, json!({"note": b, "show": "panel", "text": "Summary"}));
        assert_eq!(notes.current, b);
        assert_eq!(
            (out.ops.len(), &out.ops[0]["op"], &out.ops[0]["note"]["blocks"]),
            (2, &json!("note"), &json!([{"t": "text", "text": "Tea"}, {"t": "text", "text": "Summary"}]))
        );
        assert_eq!(out.ops[1], json!({"op": "mode", "mode": "panel"}));
        assert!(out.open && out.check && out.write && out.panel && out.said.is_none());
        // Already the panel: stays; Show sticky leaves the panel as it is; still loading: no op (the show waiting has the mode)
        let panel = |(shown, ready, panel): (bool, bool, bool), show: &str| {
            stepped(
                &mut base(),
                &mut Shows { ready, pending: None },
                &mut HashMap::new(),
                (shown, panel),
                Step::of(&json!({"do": "open", "show": show})),
                99,
                ids(),
            )
        };
        assert_eq!(panel((true, true, true), "panel"), Stepped { open: true, ..Default::default() });
        assert_eq!(panel((true, true, true), "sticky"), Stepped { open: true, ..Default::default() });
        assert_eq!(panel((true, false, false), "panel"), Stepped { open: true, panel: true, ..Default::default() });
        assert_eq!(panel((false, false, false), "panel"), Stepped { open: true, ..Default::default() }, "closed: it opens as the panel (Notes::open)");
        // A quote waiting for the page loading stays with its note when a step moves on to another (picked or new) one
        let show = |n: &pure::Notes| show_json(n, false, false, false, &HashMap::new(), &Value::Null);
        for which in [json!(b), json!("new")] {
            let (mut notes, mut shows) = (base(), Shows::default());
            shows.open(&mut notes, true, Some(json!({"text": "お茶", "src": "ja.wikipedia.org"})), show);
            let out = stepped(&mut notes, &mut shows, &mut HashMap::new(), (true, false), Step::of(&json!({"note": which, "text": "Summary"})), 99, ids());
            assert_eq!(blocks(&notes, a), [t("Groceries"), NoteBlock::Quote { text: "お茶".into(), src: "ja.wikipedia.org".into() }], "{which}");
            assert!(shows.pending.is_none() && out.write && out.open && notes.current != a, "{which}");
        }
        // Not moving on (the same note): the quote waits with the show
        let (mut notes, mut shows) = (base(), Shows::default());
        shows.open(&mut notes, true, Some(json!({"text": "お茶", "src": "x"})), show);
        stepped(&mut notes, &mut shows, &mut HashMap::new(), (true, false), Step::of(&json!({"note": a, "text": "Summary"})), 99, ids());
        assert!(shows.pending.as_ref().is_some_and(|p| p["quote"]["text"] == "お茶") && blocks(&notes, a).len() == 2);
        // Closed: into the note here, then it opens; Open on a new note: an empty one, current
        let mut notes = base();
        let out = run(&mut notes, &mut facts, closed, json!({"text": "Summary"}));
        assert_eq!((blocks(&notes, a), out.open, out.write), (vec![t("Groceries"), t("Summary")], true, true));
        let mut notes = base();
        let out = run(&mut notes, &mut facts, closed, json!({"do": "open", "note": "new", "show": "panel", "text": "ignored"}));
        assert_eq!((notes.notes.len(), notes.current().map(Note::is_empty), out.open, out.write), (3, Some(true), true, true));
        let mut notes = base();
        let out = run(&mut notes, &mut facts, ready, json!({"do": "open", "note": a}));
        assert_eq!((out, notes), (Stepped { open: true, ..Default::default() }, base()), "Open on the note shown: nothing changes, not even its time");

        // The end-to-end pill's command (engine summary_into_a_note): the AI's answer at the end of the picked note, in the panel
        let mut notes = base();
        let c = json!({"cmd": "note", "do": "add", "note": b, "show": "panel", "text": "Чай: три пункта", "target": 0});
        assert_eq!(Step::of(&c).show, "panel");
        let out = run(&mut notes, &mut facts, closed, c);
        assert_eq!((blocks(&notes, b), notes.current.as_str(), out.open), (vec![t("Tea"), t("Чай: три пункта")], b, true));
    }

    // A note step naming a note the file still being read may hold waits for the read (loaded runs it); a known note, the
    // current or a new one, and any step once the read is done (or failed: Retry is read again first) don't
    #[test]
    fn note_steps_wait_for_the_read() {
        let a = "00000000000000a1";
        let notes = pure::Notes { current: a.into(), notes: vec![note_of(a, 1, "A")], ..Default::default() };
        let step = |v: Value| Step::of(&v);
        let picked = step(json!({"note": "00000000000000b2", "show": "none", "text": "x"}));
        assert!(waits(&Read::Waiting, &notes, &picked));
        assert!(!waits(&Read::Done, &notes, &picked), "read: it's gone");
        assert!(!waits(&Read::Kept, &notes, &picked));
        assert!(!waits(&Read::Waiting, &notes, &step(json!({"note": a, "text": "x"}))));
        assert!(!waits(&Read::Waiting, &notes, &step(json!({"note": "new", "text": "x"}))));
        assert!(!waits(&Read::Waiting, &notes, &step(json!({"text": "x"}))));
        // Every one that waited runs, in order, once the read is done; a failed read tells them why, and drops them
        let mut queued = vec![json!({"text": "1"}), json!({"text": "2"})];
        assert_eq!(unqueue(&mut queued, true, ""), Ok(vec![json!({"text": "1"}), json!({"text": "2"})]));
        assert!(queued.is_empty());
        queued.push(json!({"text": "3"}));
        assert_eq!(unqueue(&mut queued, false, UNREAD), Err(Some(UNREAD.to_string())));
        assert_eq!((queued.len(), unqueue(&mut queued, false, UNREAD)), (0, Err(None)), "none waited: nothing to say");
        // Settings' Note list says whether it's whole
        assert_eq!(notes_reply(&notes, false), json!({"op": "notes", "notes": [{"id": a, "title": "A"}], "loaded": false}));
        assert_eq!(notes_reply(&notes, true)["loaded"], true);
    }

    // A file a note step made, as its command carries it: no id, no fact but the quiet line; never a blob that isn't ours
    #[test]
    fn made_files_cross_to_the_app() {
        let copy = Made {
            name: "写真.jpg".into(),
            src: FileSrc::Copy { blob: format!("{}.jpg", "cd".repeat(32)), bytes: 5, w: 4, h: 3 },
            fact: Fact { kind: "image", state: "ok", meta: "4 × 3".into() },
        };
        let shortcut = Made {
            name: "Docs".into(),
            src: FileSrc::Ref { path: r"D:\Docs".into(), vol: String::new(), rel: String::new(), fid: String::new(), dir: true },
            fact: Fact { kind: "folder", state: "ok", meta: "3 items".into() },
        };
        for m in [copy, shortcut] {
            let v = made_json(&m);
            assert!(v.get("id").is_none());
            assert_eq!(made_of(&v), Some(m));
        }
        assert_eq!(made_of(&json!({"name": "x", "copy": {"blob": r"..\evil.png"}})), None);
        assert_eq!(made_of(&json!({"name": "x", "ref": {"path": ""}})), None);
        assert_eq!(added_text(&"字".repeat(60)), format!("Added to “{}…”", "字".repeat(40)));
    }

    // The show says the panel's pin, so the page's pin starts as saved, reduceMotion (calm), and voice input's state once
    // it's known
    #[test]
    fn the_show_says_the_pin() {
        for pinned in [false, true] {
            let op = show_json(&pure::Notes::default(), true, pinned, !pinned, &HashMap::new(), &Value::Null);
            assert_eq!((op["mode"].as_str(), op["pinned"].as_bool(), op["calm"].as_bool()), (Some("panel"), Some(pinned), Some(!pinned)));
            assert!(op.get("voice").is_none());
        }
        let voice = json!({"op": "voice", "on": true, "listen": true});
        assert_eq!(show_json(&pure::Notes::default(), false, false, false, &HashMap::new(), &voice)["voice"], voice);
    }

    #[test]
    fn notes_are_written_whole() {
        let file = paths::local_dir().join("notes-write-test.json");
        let tmp = paths::local_dir().join("notes-write-test.json.tmp");
        let long = pure::Notes {
            current: "00000000000000a1".into(),
            notes: vec![Note { id: "00000000000000a1".into(), created: 1, updated: 1, blocks: vec![NoteBlock::Text("x".repeat(5000))], files: Vec::new() }],
            ..Default::default()
        };
        store::write_atomic(&file, &file_bytes(&long)).unwrap();
        let short = pure::Notes {
            current: "00000000000000a1".into(),
            notes: vec![Note { id: "00000000000000a1".into(), created: 1, updated: 2, blocks: vec![NoteBlock::Text("日本".into())], files: Vec::new() }],
            ..Default::default()
        };
        store::write_atomic(&file, &file_bytes(&short)).unwrap();
        let read = std::fs::read(&file).unwrap();
        assert_eq!(read, file_bytes(&short), "replaced whole, nothing of the longer file left");
        assert_eq!(from_file(&serde_json::from_slice(&read).unwrap()), Ok(short));
        assert!(!tmp.exists(), "no .tmp left behind");
        let _ = std::fs::remove_file(&file);
    }

    // A failed write keeps its bytes for the next try, and a newer save (or Exit) ends the back-off at once
    #[test]
    fn a_failed_save_is_tried_again() {
        let dir = paths::local_dir().join("notes-retry-test");
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("notes.json"); // its folder isn't there: the write fails
                                           // A worker (an hour's back-off) whose first write failed: its bytes are back in the slot, `now` cleared
        let failed = |bytes: &[u8]| {
            let _ = std::fs::remove_dir_all(&dir);
            *SLOT.lock().unwrap() = Slot { bytes: Some(bytes.to_vec()), running: true, now: true };
            let (tx, done) = std::sync::mpsc::channel();
            let worker = file.clone();
            std::thread::spawn(move || {
                write_waiting(&worker, Duration::from_secs(3600));
                let _ = tx.send(());
            });
            let put_back = (0..5000).any(|_| {
                std::thread::sleep(Duration::from_millis(1));
                let s = SLOT.lock().unwrap();
                !s.now && s.bytes.is_some()
            });
            assert!(put_back && SLOT.lock().unwrap().bytes.as_deref() == Some(bytes), "the failed bytes wait again");
            std::fs::create_dir_all(&dir).unwrap();
            done
        };
        let done = failed(b"old".as_slice());
        save_later(b"new".to_vec());
        assert!(done.recv_timeout(Duration::from_secs(10)).is_ok(), "a newer save ends the back-off");
        assert_eq!(std::fs::read(&file).unwrap(), b"new", "the newer bytes, not the failed ones");
        let done = failed(b"last".as_slice());
        retry_now();
        assert!(done.recv_timeout(Duration::from_secs(10)).is_ok(), "Exit ends the back-off");
        assert_eq!(std::fs::read(&file).unwrap(), b"last");
        assert!(!saving());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
