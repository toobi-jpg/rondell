// The note window: a sticky note by the cursor (or the panel with every note) in settings/notes.html, over the
// theme's glass in a layer of its own, like the chat panel. Rust owns the notes (pure::Notes): read once at startup and
// written whole, each on a worker. A note's text and a quote's source are never logged. Files in a note (shortcuts and
// saved copies) are looked at on workers (notes_files.rs); the page knows them only by id, never by path.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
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
    notes_model::*,
    panel::{Kind, Panel, Recovery},
    pure::{self, FileSrc, NoteFg, NoteFile, Surface},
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

// A worker's answer, run on the notes on the UI thread
fn to_notes(f: impl FnOnce(&mut Notes) + Send + 'static) {
    if slint::invoke_from_event_loop(move || with(|a| f(a.notes_mut()))).is_err() {
        crate::log("notes: a worker's answer came after the event loop ended");
    }
}

// Rows for the files a drop or paste made, at the place the page numbered `token`
fn attach_op(token: u32, files: Vec<Value>) -> Value {
    json!({"op": "attach", "token": token, "files": files})
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
