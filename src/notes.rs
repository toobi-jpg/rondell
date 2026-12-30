// The note window: a sticky note by the cursor (or the panel with every note) in settings/notes.html, over the
// theme's glass in a layer of its own, like the chat panel. Rust owns the notes (pure::Notes): read once at startup and
// written whole, each on a worker. A note's text and a quote's source are never logged. Files in a note (shortcuts and
// saved copies) are looked at on workers (notes_files.rs); the page knows them only by id, never by path.
use std::{
    collections::{hash_map::RandomState, HashMap},
    hash::{BuildHasher, Hasher},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Condvar, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};
use slint::Timer;
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow},
    },
};

use crate::{
    app::{with, Msg, MARGIN, PANEL_RADIUS},
    comp::{Comp, Shape, R},
    core::{self, capture, voice, CoreMsg, UiEvent},
    frame::{self, Frame},
    notes_files::{self, Checked, Fact, Made},
    panel::{Kind, Panel, Recovery},
    paths,
    pure::{self, FileSrc, Note, NoteBlock, NoteFg, NoteFile, Surface},
    store, win,
};

// Logical px: the sticky note grows with its text from MIN_H to MAX_H (then the page scrolls); the panel has the list
const W: f32 = 300.0;
const MIN_H: f32 = 64.0;
const MAX_H: f32 = 276.0;
const PANEL_W: f32 = 520.0;
const PANEL_H: f32 = 352.0;
const PANEL_MIN_W: f32 = 360.0; // the panel resized by its edges
const PANEL_MIN_H: f32 = 240.0;
const GAP: f32 = 16.0; // right of and below the cursor
const IN_MS: u32 = 160;
const OUT_MS: u32 = 200;
const GROW_MS: u32 = 160;
// WebView2 is dropped this long after the note closed: hidden at Low, a lone note still holds the ~100 MB WebView2
// process group
const IDLE: Duration = Duration::from_secs(120);
const FLUSH: Duration = Duration::from_millis(300); // the page's save after "hide" is here well within this
const PRESS_POLL: Duration = Duration::from_millis(50); // a press outside: how often tick looks whether it was let go

pub const PAGE: Kind = Kind {
    class: w!("Rondell.Notes"),
    title: w!("Rondell Notes"),
    scheme: "notes",
    query: "",
    topmost: true,
    page: Msg::NotesPage,
    close: || Msg::CloseNotes,
    // notes.html's own policy
    csp: "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'none'; base-uri 'none'; form-action 'none'; object-src 'none'",
    assets: "settings",
    template: false,
    files: pure::notes_served,
    drops: Some(Msg::NotesDrop),
    links: false,
    minimized: None,
    failed: |a| a.notes_mut().webview_failed(),
    private: false,
    esc_closes: false,
};

#[derive(PartialEq)]
enum Read {
    Waiting,
    Done,
    Kept,  // a newer Rondell's file (or blocks this one doesn't know): never written over
    Retry, // the file couldn't be opened (another program has it): read again at the next open, not written meanwhile
}

pub struct Notes {
    frame: Frame, // the layer's monitor and the note's rect, as the chat panel's
    page: Panel,
    shape: Option<Shape>,
    dying: Option<(Shape, Instant)>,
    panel: bool,
    panel_size: (f32, f32),             // logical px: the panel's, resized by its edges, kept across restarts (frame::kept)
    pinned: bool,                       // notes.pinned: a click outside never closes the panel
    calm: bool,                         // settings reduceMotion: the page's <html> gets class "calm"
    last: bool,                         // notes.place "last": the panel opens where it was left
    move_from: Option<(R, (i32, i32))>, // the panel being moved: its rect and the cursor at the press
    resize_from: Option<R>,             // the panel being resized by its edges: its rect at the press
    loaded: bool,                       // notes.html is in the WebView
    shows: Shows,                       // what the page was sent and what waits for its "ready"
    back: isize,                        // the window the press came from: it gets the keyboard back
    held: bool,                         // the note has had the foreground since it opened (pure::note_foreground)
    pressed: bool,                      // a press in another program took the foreground: tick looks again once it's let go (NoteFg::Wait)
    dropped: bool,                      // a drop came since that press
    idle_since: Option<Instant>,
    notes: pure::Notes,
    read: Read,
    told: bool,                   // the HUD said the file couldn't be opened (once)
    flush_until: Option<Instant>, // Exit: the page's last save may still come until then
    facts: HashMap<String, Fact>, // what a worker last found of each file (by id)
    queued: Vec<Value>,           // note steps' commands waiting for the read (waits), in the order they came
    voice: Value,                 // voice input's state for the page ({op: "voice", …}; voice::Client::state), also in show
}

impl Notes {
    pub fn new(comp: &Comp) -> windows::core::Result<Self> {
        let layer = comp.layer()?;
        let page = Panel::new(&PAGE)?;
        win::set_owner(page.hwnd, layer.hwnd);
        Ok(Self {
            frame: Frame::new(layer),
            page,
            shape: None,
            dying: None,
            panel: false,
            panel_size: (PANEL_W, PANEL_H),
            pinned: false,
            calm: false,
            last: true,
            move_from: None,
            resize_from: None,
            loaded: false,
            shows: Shows::default(),
            back: 0,
            held: false,
            pressed: false,
            dropped: false,
            idle_since: None,
            notes: pure::Notes::default(),
            read: Read::Waiting,
            told: false,
            flush_until: None,
            facts: HashMap::new(),
            queued: Vec::new(),
            voice: Value::Null,
        })
    }

    fn px(&self, logical: f32) -> f32 {
        self.frame.px(logical)
    }

    fn screen_rect(&self) -> RECT {
        self.frame.screen_rect(self.frame.rect)
    }

    // A note step (App's "note" command, engine note_command): Close closes the note window; Add and Open on the note it
    // names (stepped), shown as the sticky note or the panel (the pill's hotkey again over the open note closes it) or,
    // an Add, not at all. What the status pill says next, ("", 1100) clearing it: the engine left it to this.
    pub fn step(&mut self, comp: &Comp, v: &Value) -> (String, u64) {
        let target = v["target"].as_i64().unwrap_or(0) as isize;
        let s = Step::of(v);
        if s.act == "close" || (s.show != "none" && self.holds(target)) {
            self.close(comp, true);
            return (String::new(), 1100);
        }
        self.read_again();
        if waits(&self.read, &self.notes, &s) {
            // the note it picked may be in the file still being read: it runs once the read is done (loaded)
            self.queued.push(v.clone());
            return (String::new(), 1100);
        }
        let shown = self.shape.is_some();
        let (panel, quote) = (s.show == "panel", s.quote.clone());
        let out = stepped(&mut self.notes, &mut self.shows, &mut self.facts, (shown, self.panel), s, now_ms(), new_id);
        for op in &out.ops {
            self.host(op);
        }
        if out.panel {
            self.become_panel(comp);
        }
        if !out.added.is_empty() {
            self.cards(&out.added);
            self.props(&out.added);
        }
        if out.write {
            self.write();
        }
        if out.open {
            let (text, src) = quote.map_or((None, String::new()), |(t, s)| (Some(t), s));
            if !self.open(comp, text.as_deref(), &src, target, panel) {
                return ("Notes need the WebView2 Runtime".into(), 4000);
            }
            if out.check {
                self.check_files();
            }
        } else if out.refresh {
            // the page still loading: the show waiting for its "ready" gets the addition
            let (panel, pinned, calm, facts, voice) = (self.panel, self.pinned, self.calm, &self.facts, &self.voice);
            self.shows.open(&mut self.notes, true, None, |n| show_json(n, panel, pinned, calm, facts, voice));
        } else if out.write && shown {
            self.relist();
        }
        out.said.map_or((String::new(), 1100), |t| (t, 2500))
    }

    // Settings' Note dropdown (its "notes" op): every note's id and title, newest first; `loaded` false while the file
    // isn't read (the list may lack some), which a wanted list reads again when it couldn't be opened
    pub fn list_reply(&mut self) -> Value {
        self.read_again();
        notes_reply(&self.notes, self.read == Read::Done)
    }

    // The file couldn't be opened at startup: read again now that a note is wanted
    fn read_again(&mut self) {
        if self.read == Read::Retry {
            self.read = Read::Waiting;
            load_later();
        }
    }

    // A note step (step): the current note by the cursor (panel: as the panel, where it was left or its top-left there),
    // `quote` (from `src`) added at its end by the page. Already open, the quote goes into it where it is, in the mode it
    // has. back: the press's window. false: no WebView2 to show it in.
    fn open(&mut self, comp: &Comp, quote: Option<&str>, src: &str, back: isize, panel: bool) -> bool {
        if back != 0 && !self.owns(HWND(back as _)) {
            self.back = back;
        }
        self.read_again();
        self.notes.open(new_id(), now_ms());
        let shown = self.shape.is_some();
        if !shown {
            if let Some((s, _)) = self.dying.take() {
                comp.remove(&s);
            }
            let at = if panel { self.kept_place() } else { None };
            // The nearest monitor: one that's gone falls back to one there is
            let (work, scale) = at.map_or_else(win::cursor_monitor, |(x, y)| win::monitor_at(x, y));
            self.frame.place(work, scale);
            win::show(self.frame.layer.hwnd, true);
            // Where its full height fits, so it never moves as it grows
            let (cx, cy) = win::cursor();
            let (m, w) = (self.px(MARGIN), self.px(W));
            let x = ((cx - work.left) as f32 + self.px(GAP)).min(self.frame.size.0 - m - w).max(m);
            let y = ((cy - work.top) as f32 + self.px(GAP)).min(self.frame.size.1 - m - self.px(MAX_H)).max(m);
            self.frame.rect = match at {
                Some((kx, ky)) => self.kept_rect(kx, ky),
                None if panel => self.panel_rect(x, y),
                None => R::new(x, y, w, self.px(MIN_H)),
            };
            let Ok(shape) = comp.shape_on(&self.frame.layer, self.frame.rect, self.px(PANEL_RADIUS), Surface::Note, scale) else { return true };
            let _ = comp.opacity(&shape, 1.0, IN_MS, 0);
            // (only the fade under reduced motion, as the page's #app)
            if !store::reduced_motion() {
                let _ = comp.scale(&shape, Some(0.96), 1.0, IN_MS, 0);
            }
            self.shape = Some(shape);
            self.panel = panel;
            self.move_from = None;
            self.resize_from = None;
            self.held = false;
            self.pressed = false;
            self.idle_since = None;
            self.page.place(self.screen_rect());
            if !self.loaded {
                self.shows.ready = false;
                // Making its WebView blocks here (1.7 s on a slow PC), and the page loads after that: the note takes the
                // keyboard first, so what's typed meanwhile is held by its window (not the app below) for "ready"
                self.page.hold_keys();
                win::show(self.page.hwnd, true);
                capture::force_foreground(self.page.hwnd.0 as isize);
                if !self.page.load(Path::new("notes.html")) {
                    self.page.take_keys();
                    self.close(comp, false);
                    return false;
                }
                self.loaded = true;
            }
            self.page.show(true);
            // With Listen when a note opens on, voice input's model loads meanwhile
            core::emit(UiEvent::Voice(voice::Ask::Opened(Some("notes"))));
        }
        let quote = quote.map(|q| json!({"text": q, "src": src}));
        let (panel, pinned, calm, facts, voice) = (self.panel, self.pinned, self.calm, &self.facts, &self.voice);
        let (op, quoted) = self.shows.open(&mut self.notes, shown, quote, |n| show_json(n, panel, pinned, calm, facts, voice));
        if quoted {
            self.write();
        }
        if let Some(op) = op {
            self.host(&op);
            if !shown {
                self.check_files();
            }
        }
        // It takes the keyboard like Settings; the core wins the foreground for it when Windows refuses this process
        unsafe {
            let _ = SetForegroundWindow(self.page.hwnd);
        }
        // (a page still coming keeps the focus on its window, holding the keys, till "ready")
        if !self.page.holds_keys() {
            self.page.focus();
        }
        core::emit(UiEvent::Focus(self.page.hwnd.0 as isize));
        true
    }

    fn current_json(&self) -> Value {
        self.notes.current().map(|n| note_json(n, &self.facts)).unwrap_or(Value::Null)
    }

    fn host(&self, op: &Value) {
        self.page.script(&format!("window.notesHost && window.notesHost({op})"));
    }

    fn view(&self, f: &NoteFile) -> Value {
        view_json(f, &self.facts.get(&f.id).cloned().unwrap_or_else(|| Fact::guess(f)))
    }

    // The note shown: where its files are now and their facts, on a worker; the page gets them as a "files" op, then the
    // previews of those that are there
    fn check_files(&self) {
        let Some(files) = self.notes.current().map(|n| n.files.clone()).filter(|f| !f.is_empty()) else { return };
        core::spawn_job("notes files", move || {
            let checked = notes_files::check(files);
            to_notes(move |n| {
                let ok: Vec<String> = checked.iter().filter(|c| c.fact.state == "ok").map(|c| c.id.clone()).collect();
                n.checked(checked);
                n.cards(&ok);
                n.props(&ok);
            });
        });
    }

    // A file the page may show now: one of the note shown, or one just attached
    fn shown(&self, id: &str) -> bool {
        self.notes.current().is_some_and(|n| n.files.iter().any(|f| f.id == id)) || self.notes.pending.iter().any(|f| f.id == id)
    }

    fn shown_files(&self, ids: &[String]) -> Vec<NoteFile> {
        ids.iter().filter(|id| self.shown(id)).filter_map(|id| self.notes.file(id)).cloned().collect()
    }

    // Previews of these files (by id) of the note shown or just attached, made on the thumbnail workers
    fn cards(&self, ids: &[String]) {
        let files = self.shown_files(ids).into_iter().filter_map(|f| Some((f.id.clone(), notes_files::path_of(&f.src)?)));
        core::files::thumbs::cards(&self.notes.current, files.collect(), self.frame.scale);
    }

    // A video's length and an image's size in px, from the shell's property handlers on a worker of their own (one that
    // hangs mustn't hold back an attach or a show): each a "files" update as it comes
    fn props(&self, ids: &[String]) {
        let files = self.shown_files(ids);
        if files.is_empty() {
            return;
        }
        core::spawn_job("notes props", move || notes_files::props(files, |c| to_notes(move |n| n.checked(vec![c]))));
    }

    // A preview made (App command "notes-thumb"): for a row of the note shown
    pub fn thumb(&self, v: &Value) {
        let (Some(id), Some(url)) = (v["id"].as_str(), v["url"].as_str()) else { return };
        if self.shown(id) {
            self.host(&json!({"op": "thumb", "id": id, "url": url}));
        }
    }

    // A drop on the page (panel.rs: "drop:<token>" with the dropped files' paths, in order)
    pub fn dropped(&mut self, text: &str, paths: Vec<PathBuf>) {
        self.dropped = true;
        let Some(token) = token_of(text, "drop:") else { return };
        core::spawn_job("notes drop", move || {
            let (made, hud) = notes_files::take(paths);
            to_notes(move |n| n.attached(token, made, hud));
        });
    }

    // What a drop or paste made: each file gets its id and waits for the page's save to name it (pure::Notes::attach);
    // the page inserts a row for each at the token's place
    fn attached(&mut self, token: u32, made: Vec<Made>, hud: Option<String>) {
        if let Some(text) = hud {
            core::send(CoreMsg::Hud { text, ms: 2500 });
        }
        let files: Vec<NoteFile> = made
            .into_iter()
            .map(|m| {
                let f = NoteFile { id: new_id(), name: m.name, src: m.src };
                self.facts.insert(f.id.clone(), m.fact);
                f
            })
            .collect();
        let views: Vec<Value> = files.iter().map(|f| self.view(f)).collect();
        let ids: Vec<String> = files.iter().map(|f| f.id.clone()).collect();
        self.notes.attach(files);
        self.host(&attach_op(token, views));
        if !ids.is_empty() {
            self.cards(&ids);
            self.props(&ids);
        }
    }

    // Files looked at again: their facts, and a moved one's new place is kept
    fn checked(&mut self, checked: Vec<Checked>) {
        let mut moved = false;
        for c in &checked {
            if let Some((name, src)) = &c.moved {
                moved |= self.notes.set_file(&c.id, name, src);
            }
            self.facts.insert(c.id.clone(), c.fact.clone());
        }
        if moved {
            self.write();
            // A moved file's new name may be its note's title
            self.relist();
        }
        let Some(n) = self.notes.current() else { return };
        let views: Vec<Value> = n.files.iter().filter(|f| checked.iter().any(|c| c.id == f.id)).map(|f| self.view(f)).collect();
        if !views.is_empty() {
            self.host(&json!({"op": "files", "files": views}));
        }
    }

    // A row clicked (open:<id>) or its Show in folder (reveal:<id>, a shortcut's only)
    fn open_file(&self, id: &str, reveal: bool) {
        let Some(f) = self.notes.file(id).cloned() else { return };
        if reveal && matches!(f.src, FileSrc::Copy { .. }) {
            return;
        }
        core::spawn_job("notes open", move || {
            let (checked, done) = notes_files::open(f, reveal);
            if let Err(text) = done {
                core::send(CoreMsg::Hud { text, ms: 2500 });
            }
            to_notes(move |n| n.checked(vec![checked]));
        });
    }

    // The note is open and `target` (a press's window) is it: a second press of the pill's hotkey closes it
    pub fn holds(&self, target: isize) -> bool {
        self.shape.is_some() && self.owns(HWND(target as _))
    }

    // The note's windows: its layer owns the page window, which hosts WebView2 (its child windows)
    fn owns(&self, h: HWND) -> bool {
        let mine = [self.frame.layer.hwnd, self.page.hwnd];
        mine.contains(&h) || mine.contains(&win::root_owner(h)) || win::is_child(self.page.hwnd, h)
    }

    // Messages from the page: "ready", "height:<css px>", "save:{id, blocks}", "select:<id>", "new", "panel", "close",
    // "paste:<token>" (a paste without text), "open:<file id>", "reveal:<file id>", the panel's "move:…", "resize:…" and
    // "pin:<0|1>", voice input's "voiceStart", "voiceStop", "voiceCancel", "voiceDevice:<id>", "voiceHold:<0|1>" and
    // "voicePrivacy"; a drop comes as dropped()
    pub fn page_message(&mut self, comp: &Comp, text: &str) {
        if text == "ready" {
            // What was typed into the note's window while its page loaded (open: hold_keys) goes into the note first
            let typed = self.page.take_keys().filter(|t| !t.is_empty());
            // The keys go to the editor from now on (a WebView focused before its document loaded drops them), while
            // the note still has the foreground
            if self.shape.is_some() && self.owns(unsafe { GetForegroundWindow() }) {
                self.page.focus();
            }
            let (panel, pinned, calm, facts, voice) = (self.panel, self.pinned, self.calm, &self.facts, &self.voice);
            if let Some(mut show) = self.shows.ready(&self.notes, self.shape.is_some(), |n| show_json(n, panel, pinned, calm, facts, voice)) {
                if let Some(t) = typed {
                    show["typed"] = t.into();
                }
                self.host(&show);
                self.check_files();
            }
        } else if let Some(h) = text.strip_prefix("height:") {
            if let (Some(h), false) = (height_of(h), self.panel) {
                self.resize(comp, R { h: self.px(h).ceil(), ..self.frame.rect });
            }
        } else if let Some(s) = text.strip_prefix("save:") {
            let v: Value = serde_json::from_str(s).unwrap_or_default();
            let Some(id) = v["id"].as_str() else { return };
            let (blocks, now) = (blocks_of(&v["blocks"]), now_ms());
            // The flush of a note that has closed: one it emptied goes, like at the close
            let saved = if self.shape.is_some() { self.notes.save(id, blocks, now) } else { self.notes.save_closed(id, blocks, now) };
            let Some(listed) = saved else { return };
            if listed {
                self.host(&json!({"op": "list", "list": list_json(&self.notes)}));
            }
            self.write();
        } else if let Some(id) = text.strip_prefix("select:") {
            if self.notes.select(id) {
                self.host(&json!({"op": "note", "note": self.current_json(), "list": list_json(&self.notes)}));
                self.check_files();
                self.write();
            }
        } else if text == "new" {
            self.notes.new_note(new_id(), now_ms());
            self.host(&json!({"op": "note", "note": self.current_json(), "list": list_json(&self.notes)}));
            self.write();
        } else if let Some(token) = token_of(text, "paste:") {
            // The clipboard is read on a worker (it can wait on the app that owns it, N1, N68)
            core::spawn_job("notes paste", move || {
                let (made, hud) = notes_files::paste();
                to_notes(move |n| n.attached(token, made, hud));
            });
        } else if let Some(id) = text.strip_prefix("open:") {
            self.open_file(id, false);
        } else if let Some(id) = text.strip_prefix("reveal:") {
            self.open_file(id, true);
        } else if text == "panel" {
            if !self.panel && self.shape.is_some() {
                self.become_panel(comp);
            }
        } else if let Some(m) = text.strip_prefix("move:") {
            self.move_message(comp, m);
        } else if let Some(r) = text.strip_prefix("resize:") {
            self.resize_message(comp, r);
        } else if let Some(p) = text.strip_prefix("pin:") {
            self.pin(p == "1");
        } else if text.starts_with("voice") {
            if let Some(ask) = voice::ask_of(text, Some(voice::Owner::Note)) {
                core::emit(UiEvent::Voice(ask));
            }
        } else if text == "close" {
            self.close(comp, true);
        }
    }

    // Voice input's state for the page ({op: "voice", on, hold, listen, device, devices}): now, and in each show
    pub fn voice_state(&mut self, op: Value) {
        if self.shape.is_some() && self.shows.ready {
            self.host(&op);
        }
        self.voice = op;
    }

    // What voice input heard for the note (voiceReady, voicePartial, …), while it's up
    pub fn voice_op(&self, op: &Value) {
        if self.shape.is_some() && self.shows.ready {
            self.host(op);
        }
    }

    // The panel moved by the page: "start", "<dx>:<dy>" (CSS px the pointer moved on the screen since the press; the
    // page window moves along, so they apply to the panel as it was at the press), "end". The glass follows onto another
    // monitor (Frame), where the drop gives the panel its logical size.
    fn move_message(&mut self, comp: &Comp, msg: &str) {
        match msg {
            "start" => self.move_from = (self.panel && self.shape.is_some()).then(|| (self.frame.rect, win::cursor())),
            "end" => {
                let (Some(_), Some(shape)) = (self.move_from.take(), &self.shape) else { return };
                let h = self.frame.rect.h;
                let Some(screen) = self.frame.release(comp, shape, h) else { return self.remember() };
                let (w, h) = self.frame.fit(self.panel_size);
                self.frame.rect = self.frame.inside(screen.left as f32, screen.top as f32, w, h);
                self.frame.land(comp, shape, PANEL_RADIUS);
                self.page.place(self.screen_rect());
                self.remember();
            }
            _ => {
                // The page's post is only the tick: its CSS px change scale where the window crosses onto a monitor
                // with another one, so the panel follows the cursor's own screen px since the press
                let (Some((from, (cx, cy))), Some(shape)) = (self.move_from, &self.shape) else { return };
                let (nx, ny) = win::cursor();
                let (dx, dy) = ((nx - cx) as f32, (ny - cy) as f32);
                let (x, y) = (self.frame.origin.0 as f32 + from.x + dx, self.frame.origin.1 as f32 + from.y + dy);
                let h = self.frame.rect.h;
                self.frame.drag(comp, shape, x, y, h);
                self.page.place(self.screen_rect());
            }
        }
    }

    // The panel resized by its edges: "start", "<edges>:<dx>:<dy>" (any of l, r, b; CSS px since the press), "end". Its
    // logical size is kept for the next panel.
    fn resize_message(&mut self, comp: &Comp, msg: &str) {
        match msg {
            "start" => self.resize_from = (self.panel && self.shape.is_some()).then_some(self.frame.rect),
            "end" => {
                if self.resize_from.take().is_some() {
                    self.remember();
                }
            }
            _ => {
                let (Some(from), Some(shape), Some((edges, dx, dy))) = (self.resize_from, &self.shape, frame::edges_of(msg)) else { return };
                let r = self.frame.resized(from, edges, dx, dy, (PANEL_MIN_W, PANEL_MIN_H));
                if edges.contains(['l', 'r']) {
                    self.panel_size.0 = r.w / self.frame.scale;
                }
                if edges.contains('b') {
                    self.panel_size.1 = r.h / self.frame.scale;
                }
                self.frame.rect = r;
                let _ = comp.rect(shape, self.frame.glass(r), 0);
                self.page.place(self.screen_rect());
            }
        }
    }

    // The panel's pin ("pin:1" / "pin:0"), saved as notes.pinned
    fn pin(&mut self, on: bool) {
        self.pinned = on;
        if let Err(e) = store::set_pinned("notes", on) {
            crate::log(&format!("notes pin: {e}"));
        }
    }

    // notes.pinned as the settings have it (App::panel_restyle): a change shows on the open page
    pub fn set_pinned(&mut self, on: bool) {
        if std::mem::replace(&mut self.pinned, on) == on {
            return;
        }
        if let Some(p) = &mut self.shows.pending {
            p["pinned"] = on.into();
        } else if self.shape.is_some() && self.shows.ready {
            self.host(&json!({"op": "pin", "pinned": on}));
        }
    }

    // settings reduceMotion (App::panel_restyle): the open page goes calm at once, the next show says it
    pub fn set_calm(&mut self, on: bool) {
        if std::mem::replace(&mut self.calm, on) == on {
            return;
        }
        if let Some(p) = &mut self.shows.pending {
            p["calm"] = on.into();
        } else if self.shape.is_some() && self.shows.ready {
            self.host(&json!({"op": "calm", "calm": on}));
        }
    }

    // notes.place as the settings have it (App::panel_restyle): "last" (true) or "cursor"
    pub fn set_place(&mut self, last: bool) {
        self.last = last;
    }

    // The panel (its size: panel_size) keeps the note's top-left corner (x, y in the layer) where it fits
    fn panel_rect(&self, x: f32, y: f32) -> R {
        let m = self.px(MARGIN);
        let (w, h) = self.frame.fit(self.panel_size);
        R::new(x.min(self.frame.size.0 - m - w).max(m), y.min(self.frame.size.1 - m - h).max(m), w, h)
    }

    // The panel at a kept top-left (screen px), clamped into the layer's work area
    fn kept_rect(&self, x: i32, y: i32) -> R {
        let (w, h) = self.frame.fit(self.panel_size);
        self.frame.inside(x as f32, y as f32, w, h)
    }

    // The panel opening: its size from where it was left, and that place (panel_place)
    fn kept_place(&mut self) -> Option<(i32, i32)> {
        let (at, size) = panel_place(self.last, frame::kept("notes"), self.panel_size);
        self.panel_size = size;
        at
    }

    // The sticky note becomes the panel: where it was left (on another monitor the layer goes there, as a move's drop
    // onto it does), else keeping the note's top-left
    fn become_panel(&mut self, comp: &Comp) {
        self.panel = true;
        let Some((x, y)) = self.kept_place() else { return self.resize(comp, self.panel_rect(self.frame.rect.x, self.frame.rect.y)) };
        let (work, scale) = win::monitor_at(x, y);
        if self.frame.is_on(work, scale) {
            return self.resize(comp, self.kept_rect(x, y));
        }
        let Some(shape) = &self.shape else { return };
        self.frame.place(work, scale);
        self.frame.rect = self.kept_rect(x, y);
        self.frame.land(comp, shape, PANEL_RADIUS);
        self.page.place(self.screen_rect());
    }

    // Where the panel was left, for notes.place "last"; kept whatever notes.place is, so switching to "last" later opens it there
    fn remember(&self) {
        let at = self.screen_rect();
        frame::keep("notes", frame::Kept { x: at.left, y: at.top, w: self.panel_size.0, h: Some(self.panel_size.1) });
    }

    fn resize(&mut self, comp: &Comp, r: R) {
        let Some(shape) = &self.shape else { return };
        if r == self.frame.rect {
            return;
        }
        self.frame.rect = r;
        // (at once under reduced motion)
        let _ = comp.grow(shape, r, if store::reduced_motion() { 0 } else { GROW_MS });
        self.page.place(self.screen_rect());
    }

    // Esc, the panel's ×, Alt+F4, a second press: it fades where it stands and the press's window gets the keyboard back
    // (give_back); a click outside leaves it where the user went. The page window is hidden, not emptied, so the next
    // note opens at once.
    pub fn close(&mut self, comp: &Comp, give_back: bool) {
        let Some(shape) = self.shape.take() else { return };
        // Closed before its page came: what its window held goes with it, and the focus is the page's again
        self.page.take_keys();
        self.host(&json!({"op": "hide"}));
        // The page cancels on hide too; a page that never loaded can't
        core::emit(UiEvent::Voice(voice::Ask::Cancel(voice::Owner::Note)));
        let _ = comp.opacity(&shape, 0.0, OUT_MS, 0);
        if !store::reduced_motion() {
            let _ = comp.scale(&shape, None, 0.96, OUT_MS, 0);
        }
        self.dying = Some((shape, Instant::now() + Duration::from_millis(OUT_MS as u64)));
        self.pressed = false;
        let quoted = self.shows.close(&mut self.notes);
        if self.notes.leave() || quoted {
            self.write();
        }
        if give_back && self.back != 0 {
            core::emit(UiEvent::Focus(self.back));
        }
        // WebView2 (~110 MB) is released after a while unless a note opens again
        self.idle_since = Some(Instant::now());
        Timer::single_shot(IDLE + Duration::from_secs(1), || {
            with(|a| {
                let n = a.notes_mut();
                if n.shape.is_none() && n.idle_since.is_some_and(|t| t.elapsed() >= IDLE) {
                    n.page.drop_webview();
                    n.loaded = false;
                    n.shows.ready = false;
                    n.idle_since = None;
                }
            })
        });
    }

    // Its WebView's process died (PAGE.failed): an open note loads the page again, and its "ready" gets the note as Rust
    // holds it. Lost is only typing of the last 400 ms before the page stopped (notes.js saves 400 ms after an edit; a
    // hung page can't save either).
    fn webview_failed(&mut self) {
        self.shows.ready = false;
        self.loaded = self.page.recover(self.shape.is_some(), None) == Recovery::Reloaded;
    }

    fn fg_of(&self, h: HWND) -> pure::Fg {
        if self.owns(h) {
            pure::Fg::Panel { click: false }
        } else if win::is_own(h) {
            pure::Fg::Own
        } else {
            pure::Fg::Other
        }
    }

    // A window became the foreground window (win::watch_foreground). A press in another program may be a file dragged
    // in: the note waits for its release (tick).
    pub fn foreground(&mut self, comp: &Comp, h: HWND) {
        let act = pure::note_foreground(self.shape.is_some(), self.held, self.fg_of(h), win::mouse_down(), self.panel && self.pinned);
        self.act(comp, act);
    }

    fn act(&mut self, comp: &Comp, act: NoteFg) {
        match act {
            NoteFg::Keep => {}
            NoteFg::Hold => {
                self.held = true;
                self.pressed = false;
            }
            NoteFg::Wait => {
                self.pressed = true;
                self.dropped = false;
            }
            NoteFg::Close => self.close(comp, false),
        }
    }

    // The press that waited was let go: the foreground as it is now decides, as at a click outside, unless it was a drag
    // into the note (a drop came, or it was let go over the note)
    fn released(&mut self, comp: &Comp) {
        self.pressed = false;
        let (x, y) = win::cursor();
        let r = self.screen_rect();
        let over = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let fg = self.fg_of(unsafe { GetForegroundWindow() });
        let act = pure::note_released(self.shape.is_some(), fg, std::mem::take(&mut self.dropped), over, self.panel && self.pinned);
        self.act(comp, act);
    }

    // Exit (App::quit): an open note closes, so the page flushes its last edit (hide), which may take until FLUSH; a save
    // that failed is tried once more
    pub fn quit(&mut self, comp: &Comp) {
        retry_now();
        if self.shape.is_some() {
            self.close(comp, false);
            self.flush_until = Some(Instant::now() + FLUSH);
        }
    }

    // Exit may go on: no save coming from the page and none being written
    pub fn settled(&self) -> bool {
        self.flush_until.is_none_or(|t| Instant::now() >= t) && !saving()
    }

    // RustyFiles' look came, changed or went (App::relook); its glass is restyle's
    pub fn relook(&mut self, comp: &Comp) {
        self.page.relook();
        self.frame.set_zoom(comp, self.shape.as_ref(), PANEL_RADIUS);
        if self.shape.is_some() {
            self.page.place(self.screen_rect());
        }
    }

    // The theme changed (App::set_theme)
    pub fn restyle(&self, comp: &Comp) {
        if let Some(s) = &self.shape {
            let _ = comp.restyle(s);
        }
    }

    pub fn tick(&mut self, comp: &Comp) {
        if self.pressed && !win::mouse_down() {
            self.released(comp);
        }
        if self.dying.as_ref().is_some_and(|(_, t)| Instant::now() >= *t) {
            if let Some((s, _)) = self.dying.take() {
                comp.remove(&s);
            }
            if self.shape.is_none() {
                self.page.hide_keep();
                win::show(self.frame.layer.hwnd, false);
            }
        }
    }

    // When tick() next has something to do
    pub fn wake(&self) -> Option<Instant> {
        let press = self.pressed.then(|| Instant::now() + PRESS_POLL);
        self.dying.as_ref().map(|(_, t)| *t).into_iter().chain(press).min()
    }

    // The file as read (load_later): {"data": its JSON or null (none yet), "moved": the name it was moved aside to when
    // it wasn't JSON} or {"error"}. Some: what the HUD says. The note steps that waited for it (queued) run now, in
    // order, that the notes are known, or (no read) are told why not.
    pub fn loaded(&mut self, comp: &Comp, v: &Value) -> Option<String> {
        if let Some(e) = v["error"].as_str() {
            crate::log(&format!("notes: couldn't read the notes file, so it isn't written; read again at the next note ({e})"));
            self.read = Read::Retry;
            let told = std::mem::replace(&mut self.told, true);
            let waited = unqueue(&mut self.queued, false, UNREAD).err().flatten();
            return waited.or_else(|| (!told).then(|| UNREAD.into()));
        }
        let Ok(read) = from_file(&v["data"]) else {
            crate::log("notes: the notes file is from a newer Rondell, so it isn't written");
            self.read = Read::Kept;
            let _ = unqueue(&mut self.queued, false, NEWER);
            return Some(NEWER.into());
        };
        let made_here = !self.notes.notes.is_empty();
        self.notes.merge(read);
        self.read = Read::Done;
        // Saved copies no note names go, now that every note is known (sweeps)
        let (done, kept) = (self.read == Read::Done && sweeps(v), self.notes.blobs());
        core::spawn_job("notes sweep", move || notes_files::sweep(done, kept));
        if made_here {
            self.write();
        }
        self.relist();
        for q in unqueue(&mut self.queued, true, "").unwrap_or_default() {
            let (text, ms) = self.step(comp, &q);
            if !text.is_empty() {
                core::send(CoreMsg::Hud { text, ms });
            }
        }
        let moved = v["moved"].as_str()?;
        crate::log(&format!("notes: the notes file wasn't readable JSON; moved it to {moved}"));
        Some(format!("Notes couldn't be read; saved a copy as {moved}"))
    }

    // The list changed outside the page (the file was read, a file moved): sent to the page, or put in the show waiting
    // for its "ready"
    fn relist(&mut self) {
        if let Some(op) = self.shows.listed(&self.notes, self.shape.is_some()) {
            self.host(&op);
        }
    }

    // Never before the file was read (it would be written over), nor when it couldn't be
    fn write(&self) {
        if self.read == Read::Done {
            save_later(file_bytes(&self.notes));
        }
    }
}

// What the page is sent as the note opens, the page loads and the note closes, apart from the windows (tested without
// one). A show waits until the page says "ready"; a note step's quote for a note already shown goes into the page's
// live editor (a "quote" op), never as a show from Rust's copy over typing not saved yet.
#[derive(Default)]
struct Shows {
    ready: bool,            // notes.html said it's loaded
    pending: Option<Value>, // a show the page wasn't ready for
}

impl Shows {
    // A note step with its quote ({text, src}); shown: the note was up already. The op to send now, if any, and whether
    // a quote went into the note here (to be written): a page still loading has one show waiting, and a quote it holds
    // goes into the note before this one, or stays with the show when this one has none.
    fn open(&mut self, notes: &mut pure::Notes, shown: bool, quote: Option<Value>, show: impl Fn(&pure::Notes) -> Value) -> (Option<Value>, bool) {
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
    fn ready(&mut self, notes: &pure::Notes, shown: bool, show: impl Fn(&pure::Notes) -> Value) -> Option<Value> {
        self.ready = true;
        shown.then(|| self.pending.take().unwrap_or_else(|| show(notes)))
    }

    // The note closes: a quote the page never got goes into the note here. true: one did (to be written).
    fn close(&mut self, notes: &mut pure::Notes) -> bool {
        let Some(q) = self.pending.take().map(|p| p["quote"].clone()).filter(Value::is_object) else { return false };
        add_quote(notes, &q);
        true
    }

    // The list changed outside the page: a "list" op for a page showing the note, or the show waiting gets it
    fn listed(&mut self, notes: &pure::Notes, shown: bool) -> Option<Value> {
        if let Some(p) = &mut self.pending {
            p["list"] = list_json(notes);
            return None;
        }
        (shown && self.ready).then(|| json!({"op": "list", "list": list_json(notes)}))
    }
}

const GONE: &str = "Note: that note is gone";
const NOTHING: &str = "Note: nothing to add";

// A note step's command as the engine sent it (note_command); missing = add · the current note · the sticky note
struct Step {
    act: &'static str, // add | open | close
    which: Which,
    show: &'static str,              // sticky | panel | none (an Add's only)
    quote: Option<(String, String)>, // the selected text and its source
    text: Option<String>,            // a step's text
    files: Vec<Made>,                // made on the run's worker: shortcuts, a saved copy
    hud: Option<String>,             // what couldn't be added
}

#[derive(Debug, PartialEq)]
enum Which {
    Current,
    New,
    Id(String),
}

impl Step {
    fn of(v: &Value) -> Self {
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

const UNREAD: &str = "Notes couldn't be read; trying again next time";
const NEWER: &str = "Notes were saved by a newer Rondell";

// The read is over: the note steps that waited for it, to run in the order they came (Ok) when it was done; else they're
// dropped and the status pill tells them why (Err: None when none waited)
fn unqueue(queued: &mut Vec<Value>, done: bool, why: &str) -> Result<Vec<Value>, Option<String>> {
    let waited = std::mem::take(queued);
    if done {
        return Ok(waited);
    }
    Err((!waited.is_empty()).then(|| why.to_string()))
}

// A note step that names a note not known yet while the notes file is still being read: it waits for the read, so that
// note isn't said to be gone
fn waits(read: &Read, notes: &pure::Notes, s: &Step) -> bool {
    *read == Read::Waiting && matches!(&s.which, Which::Id(id) if !notes.notes.iter().any(|n| n.id == *id))
}

// What a note step does to the notes and what the page is sent now, apart from the windows (tested without one)
#[derive(Debug, Default, PartialEq)]
struct Stepped {
    ops: Vec<Value>,      // for the page, which shows the note and is ready
    added: Vec<String>,   // files the page got rows for now: their previews and facts follow
    write: bool,          // the notes changed here
    open: bool,           // the note window shows the current note (Notes::open, with the step's quote)
    check: bool,          // the page was switched to another note: its files are looked at
    refresh: bool,        // the page is still loading the current note, which changed
    panel: bool,          // the sticky note shown becomes the panel (a "mode" op tells a ready page)
    said: Option<String>, // the status pill's text
}

// shown: the note window is up, ready: its page too, panel: it's the panel (Show panel turns a sticky note into it; Show
// sticky leaves the panel as it is). Which note: the current one, a new one (the empty one left goes)
// or the picked one, which must be there; shown, it becomes the current one (Open, or Add shown) or, an Add not shown,
// it stays the one shown (a new one is made beside it). The addition goes into the page's live editor when that shows
// the note (the page saves it), else into the note here. Ids: new_id.
fn stepped(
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
fn added_text(title: &str) -> String {
    match title.trim() {
        "" => "Added to the note".into(),
        t => format!("Added to “{}”", core::engine::text::clip(t, 40)),
    }
}

// A step's text as note lines: Windows line ends become the page's, no empty lines before or after it
fn note_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim_start_matches('\n').trim_end().to_string()
}

fn add_quote(notes: &mut pure::Notes, q: &Value) {
    notes.add_quote(q["text"].as_str().unwrap_or(""), q["src"].as_str().unwrap_or(""), now_ms());
}

// A drop's or a paste's token ("drop:<n>", "paste:<n>"): the page's number for the place its rows go; None: not a number
fn token_of(text: &str, prefix: &str) -> Option<u32> {
    text.strip_prefix(prefix)?.parse().ok()
}

// The sticky note's height from the page's "height:<css px>", MIN_H to MAX_H; None: not a finite number
fn height_of(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|h| h.is_finite()).map(|h| h.clamp(MIN_H, MAX_H))
}

// Where the panel opens: the top-left it was left at (screen px) for notes.place "last" (`last`), else None (it keeps the
// note's top-left); its logical size the kept one in either place, else the session's
fn panel_place(last: bool, kept: Option<frame::Kept>, size: (f32, f32)) -> (Option<(i32, i32)>, (f32, f32)) {
    let size = kept.map_or(size, |k| (k.w.max(PANEL_MIN_W), k.h.unwrap_or(size.1).max(PANEL_MIN_H)));
    (kept.filter(|_| last).map(|k| (k.x, k.y)), size)
}

// Whether a read (the "notes-loaded" command) lets the sweep delete copies: only a notes file that was there and read
// whole names every blob in use. None yet (deleted, a fresh profile) or moved aside to .bad, its blobs may still be
// named by the file a user puts back.
fn sweeps(v: &Value) -> bool {
    v["error"].is_null() && v["moved"].is_null() && v["data"].is_object() && from_file(&v["data"]).is_ok()
}

// Reads the notes file on a worker; the App gets it as the "notes-loaded" command
pub fn load_later() {
    let file = paths::notes_file();
    core::spawn_job("notes", move || core::send(CoreMsg::Command(read_file(&file))));
}

// The "notes-loaded" command for the file. One that isn't JSON is moved aside to <name>.bad (an older .bad goes), so
// notes start afresh and save again; one that can't be opened stays as it is.
fn read_file(file: &Path) -> Value {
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
struct Slot {
    bytes: Option<Vec<u8>>,
    running: bool,
    now: bool, // newer bytes came or Exit asked (retry_now): a failed write's back-off ends
}

static SLOT: Mutex<Slot> = Mutex::new(Slot { bytes: None, running: false, now: false });
static WAKE: Condvar = Condvar::new();

// A failed write (a full disk, notes.json held by another program) is tried again after RETRY, doubling to RETRY_MOST
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MOST: Duration = Duration::from_secs(60);

fn save_later(bytes: Vec<u8>) {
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
fn write_waiting(file: &Path, first: Duration) {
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
fn retry_now() {
    SLOT.lock().unwrap_or_else(|e| e.into_inner()).now = true;
    WAKE.notify_all();
}

// A save is still being written (Exit waits for it)
pub fn saving() -> bool {
    SLOT.lock().unwrap_or_else(|e| e.into_inner()).running
}

// A worker's answer, run on the notes on the UI thread
fn to_notes(f: impl FnOnce(&mut Notes) + Send + 'static) {
    if slint::invoke_from_event_loop(move || with(|a| f(a.notes_mut()))).is_err() {
        crate::log("notes: a worker's answer came after the event loop ended");
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

// 16 hex digits (pure::note_id_ok)
fn new_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let mut h = RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    h.write_u64(N.fetch_add(1, Ordering::Relaxed));
    format!("{:016x}", h.finish())
}

// --- The notes as JSON: the file {"v": 1, "current", "notes": [{id, created, updated, blocks}]} and the page's ops ---

fn block_json(b: &NoteBlock) -> Value {
    match b {
        NoteBlock::Text(text) => json!({"t": "text", "text": text}),
        NoteBlock::Quote { text, src } => json!({"t": "quote", "text": text, "src": src}),
        NoteBlock::File(id) => json!({"t": "file", "id": id}),
    }
}

fn block_of(b: &Value) -> Option<NoteBlock> {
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
fn blocks_of(v: &Value) -> Vec<NoteBlock> {
    v.as_array().into_iter().flatten().filter_map(block_of).collect()
}

// A file as the notes file keeps it: {id, name, ref: {path, vol, rel, fid, dir?}} or {id, name, copy: {blob, bytes, w, h}}
fn file_json(f: &NoteFile) -> Value {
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
fn file_of(v: &Value) -> Option<NoteFile> {
    let id = v["id"].as_str().filter(|id| pure::note_id_ok(id))?.to_string();
    let name = v["name"].as_str()?.to_string();
    Some(NoteFile { id, name, src: src_of(v)? })
}

fn src_of(v: &Value) -> Option<FileSrc> {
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

fn made_of(v: &Value) -> Option<Made> {
    let (name, src) = (v["name"].as_str()?.to_string(), src_of(v)?);
    let fact = Fact { kind: notes_files::kind_of(&name, &src), state: "ok", meta: v["meta"].as_str().unwrap_or("").to_string() };
    Some(Made { name, src, fact })
}

// What the page gets of a file: never its path
fn view_json(f: &NoteFile, fact: &Fact) -> Value {
    json!({"id": f.id, "name": f.name, "kind": fact.kind, "state": fact.state, "meta": fact.meta, "copy": matches!(f.src, FileSrc::Copy { .. })})
}

fn note_json(n: &Note, facts: &HashMap<String, Fact>) -> Value {
    let files: Vec<Value> = n.files.iter().map(|f| view_json(f, &facts.get(&f.id).cloned().unwrap_or_else(|| Fact::guess(f)))).collect();
    json!({"id": n.id, "blocks": n.blocks.iter().map(block_json).collect::<Vec<_>>(), "files": files})
}

fn list_json(notes: &pure::Notes) -> Value {
    notes.list().into_iter().map(|(id, title)| json!({"id": id, "title": title})).collect()
}

fn notes_reply(notes: &pure::Notes, loaded: bool) -> Value {
    json!({"op": "notes", "notes": list_json(notes), "loaded": loaded})
}

// calm: settings reduceMotion; voice: voice input's state, once known (Null: none yet)
fn show_json(notes: &pure::Notes, panel: bool, pinned: bool, calm: bool, facts: &HashMap<String, Fact>, voice: &Value) -> Value {
    let note = notes.current().map(|n| note_json(n, facts)).unwrap_or(Value::Null);
    let mut op = json!({"op": "show", "mode": if panel { "panel" } else { "note" }, "note": note, "list": list_json(notes), "pinned": pinned, "calm": calm});
    if voice.is_object() {
        op["voice"] = voice.clone();
    }
    op
}

// Rows for the files a drop or paste made, at the place the page numbered `token`
fn attach_op(token: u32, files: Vec<Value>) -> Value {
    json!({"op": "attach", "token": token, "files": files})
}

// Empty notes aren't kept
fn file_bytes(notes: &pure::Notes) -> Vec<u8> {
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
fn from_file(v: &Value) -> Result<pure::Notes, ()> {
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

    // A drop's and a paste's token is the page's number, sent back as a number; the page's height only when finite
    #[test]
    fn tokens_and_heights() {
        assert_eq!([token_of("drop:7", "drop:"), token_of("paste:12", "paste:")], [Some(7), Some(12)]);
        for (text, prefix) in [("drop:x", "drop:"), ("drop:-1", "drop:"), ("drop:", "drop:"), ("paste:7", "drop:"), ("drop:1.5", "drop:")] {
            assert_eq!(token_of(text, prefix), None, "{text}");
        }
        let op = attach_op(7, vec![json!({"id": "00000000000000f1"})]);
        assert_eq!(op, json!({"op": "attach", "token": 7, "files": [{"id": "00000000000000f1"}]}));
        assert!(op["token"].is_u64());
        assert_eq!([height_of("120"), height_of(" 80.5 "), height_of("10"), height_of("1e9")], [Some(120.0), Some(80.5), Some(MIN_H), Some(MAX_H)]);
        for bad in ["NaN", "nan", "inf", "-inf", "infinity", "", "12px"] {
            assert_eq!(height_of(bad), None, "{bad}");
        }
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

    // "last" opens the panel where it was left; "cursor" or nothing kept keeps the note's corner. The kept size counts in both.
    #[test]
    fn the_panel_opens_where_it_was_left() {
        let session = (PANEL_W, PANEL_H);
        let k = frame::Kept { x: -1900, y: 40, w: 610.5, h: Some(400.0) };
        assert_eq!(panel_place(true, Some(k), session), (Some((-1900, 40)), (610.5, 400.0)));
        assert_eq!(panel_place(false, Some(k), session), (None, (610.5, 400.0)));
        for last in [true, false] {
            assert_eq!(panel_place(last, None, (700.0, 500.0)), (None, (700.0, 500.0)), "nothing kept: the session's");
        }
        assert_eq!(panel_place(true, Some(frame::Kept { h: None, ..k }), session), (Some((-1900, 40)), (610.5, PANEL_H)), "no height kept");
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
