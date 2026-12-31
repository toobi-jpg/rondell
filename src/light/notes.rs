// The light build's note window: a sticky note by the cursor, or the panel with every note, in Slint (ui/light/notes.slint)
// over the theme's glass in a layer of its own. It keeps the same notes file as the full build (notes.rs, notes_model.rs),
// edited in place: a block or a field this version doesn't know stays as it is. A note's text and a quote's source are
// never logged. The window is made as a note opens and dropped once it has faded out.
use std::{
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use serde_json::{json, Map, Value};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel,
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    System::DataExchange::IsClipboardFormatAvailable,
    System::Ole::CF_UNICODETEXT,
    UI::WindowsAndMessaging::GetForegroundWindow,
};

use crate::{
    app::{post, with, Msg, MARGIN, PANEL_RADIUS},
    comp::{Comp, Shape, R},
    core::{self, clipboard::ring, engine::launch, files, CoreMsg, UiEvent},
    frame::{self, Frame},
    notes_files::{self, Checked, Fact, Made},
    notes_model::{
        added_text, file_json, file_of, load_later, new_id, now_ms, retry_now, save_later, saving, unqueue, Read, Step, Which, GONE, NOTHING, UNREAD,
    },
    pure::{self, FileSrc, NoteFg, NoteFile, Surface},
    qsguard,
    shell::Shell,
    store, win, NoteEntry, NoteRow, NotesWindow,
};

// Logical px, as the full build's window (notes.rs): the sticky note grows with its text from MIN_H to MAX_H (then it
// scrolls); the panel has the list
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
const PRESS_POLL: Duration = Duration::from_millis(50); // a press outside: how often tick looks whether it was let go
const NEWER: &str = "Notes were saved by a newer version";
const SAVE: Duration = Duration::from_millis(400); // after the last edit
const END: i32 = i32::MAX; // the caret after a text's last letter

pub struct Notes {
    frame: Frame, // the layer's monitor and the note's rect, as the chat panel's
    shell: Option<Shell<NotesWindow>>,
    shape: Option<Shape>,
    dying: Option<(Shape, Instant)>,
    panel: bool,
    panel_size: (f32, f32),             // logical px: the panel's, resized by its edges, kept across restarts (frame::kept)
    pinned: bool,                       // notes.pinned: a click outside never closes the panel
    last: bool,                         // notes.place "last": the panel opens where it was left
    drag_from: Option<(R, (i32, i32))>, // the panel being moved or resized: its rect and the cursor at the press
    back: isize,                        // the window the press came from: it gets the keyboard back
    held: bool,                         // the note has had the foreground since it opened (pure::note_foreground)
    pressed: bool,                      // a press in another program took the foreground: tick looks again once it's let go (NoteFg::Wait)
    dropped: bool,                      // a drop came since that press
    book: Book,
    read: Read,
    told: bool,                  // the HUD said the file couldn't be opened (once)
    dirty: bool,                 // edits not handed to the writer yet
    timer: Timer,                // writes them SAVE after the last one
    rows: Rc<VecModel<NoteRow>>, // the note on screen (`shown`): a row for each block, then an empty text to write in
    shown: String,
    key: i32, // the last row's key
    list: Rc<VecModel<NoteEntry>>,
    query: String,                  // the panel's search
    facts: HashMap<String, Fact>,   // what a worker last found of each file (by id)
    thumbs: HashMap<String, Image>, // the previews of the note on screen (by file id)
    queued: Vec<Value>,             // note steps' commands waiting for the read (waits), in the order they came
}

impl Notes {
    pub fn new(comp: &Comp) -> windows::core::Result<Self> {
        Ok(Self {
            frame: Frame::new(comp.layer()?),
            shell: None,
            shape: None,
            dying: None,
            panel: false,
            panel_size: (PANEL_W, PANEL_H),
            pinned: false,
            last: true,
            drag_from: None,
            back: 0,
            held: false,
            pressed: false,
            dropped: false,
            book: Book::default(),
            read: Read::Waiting,
            told: false,
            dirty: false,
            timer: Timer::default(),
            rows: Rc::default(),
            shown: String::new(),
            key: 0,
            list: Rc::default(),
            query: String::new(),
            facts: HashMap::new(),
            thumbs: HashMap::new(),
            queued: Vec::new(),
        })
    }

    fn px(&self, logical: f32) -> f32 {
        self.frame.px(logical)
    }

    fn screen_rect(&self) -> RECT {
        self.frame.screen_rect(self.frame.rect)
    }

    fn ui(&self) -> Option<&NotesWindow> {
        self.shell.as_ref().map(Shell::ui)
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
        if self.read == Read::Waiting && matches!(&s.which, Which::Id(id) if self.book.note(id).is_none()) {
            // the note it picked may be in the file still being read: it runs once the read is done (loaded)
            self.queued.push(v.clone());
            return (String::new(), 1100);
        }
        self.pull();
        let shown = self.shape.is_some();
        let panel = s.show == "panel";
        let out = stepped(&mut self.book, &mut self.facts, shown, s, now_ms(), new_id);
        if out.changed {
            self.write();
        }
        if shown {
            self.show_note(out.from);
            if out.open && panel && !self.panel {
                self.become_panel(comp);
            }
        }
        if out.open && !self.open(comp, target, panel) {
            return ("Notes couldn't open".into(), 4000);
        }
        out.said.map_or((String::new(), 1100), |t| (t, 2500))
    }

    // Settings' Note dropdown: every note's id and title, newest first; `loaded` false while the file isn't read (the
    // list may lack some), which a wanted list reads again when it couldn't be opened
    pub fn list_reply(&mut self) -> Value {
        self.read_again();
        self.pull();
        let notes: Vec<Value> = self.book.listed().map(|n| json!({"id": id_of(n), "title": title(n)})).collect();
        json!({"op": "notes", "notes": notes, "loaded": self.read == Read::Done})
    }

    // The file couldn't be opened at startup: read again now that a note is wanted
    fn read_again(&mut self) {
        if self.read == Read::Retry {
            self.read = Read::Waiting;
            load_later();
        }
    }

    // The current note by the cursor (panel: as the panel, where it was left or its top-left there). Already open, it
    // stays where it is. back: the press's window. false: no window.
    fn open(&mut self, comp: &Comp, back: isize, panel: bool) -> bool {
        if back != 0 && !self.owns(HWND(back as _)) {
            self.back = back;
        }
        if self.shape.is_none() {
            self.book.open(new_id(), now_ms());
            if let Some((s, _)) = self.dying.take() {
                comp.remove(&s);
            }
            self.shell = None;
            let ui = match NotesWindow::new() {
                Ok(ui) => ui,
                Err(e) => {
                    crate::log(&format!("notes: no window ({e})"));
                    return false;
                }
            };
            wire(&ui, &self.rows, &self.list);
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
            let Ok(shape) = comp.shape_on(&self.frame.layer, self.frame.rect, self.px(PANEL_RADIUS), Surface::Note, scale) else { return false };
            let _ = comp.opacity(&shape, 1.0, IN_MS, 0);
            if !store::reduced_motion() {
                let _ = comp.scale(&shape, Some(0.96), 1.0, IN_MS, 0);
            }
            self.shape = Some(shape);
            self.panel = panel;
            self.drag_from = None;
            self.held = false;
            self.pressed = false;
            self.query.clear();
            ui.set_panel(panel);
            ui.set_pinned(self.pinned);
            let shell = Shell::panel(ui, self.frame.layer.hwnd);
            shell.on_close(|| post(Msg::CloseNotes));
            self.shell = Some(shell);
            self.show_note(Some(0));
        }
        let Some(shell) = &self.shell else { return false };
        shell.place(self.screen_rect());
        shell.show(true);
        shell.focus();
        // The core wins the foreground for it when Windows refuses this process
        shell.when_ready(|h| core::emit(UiEvent::Focus(h.0 as isize)));
        if !panel {
            // (its first height, which no change tells)
            post(Msg::NotesPage(format!("height:{}", shell.ui().get_content())));
        }
        true
    }

    // The current note on screen: its rows from `from` on made anew (all of them for another note, none for None), the
    // keyboard after its last letter, and the list
    fn show_note(&mut self, from: Option<usize>) {
        let other = self.shown != self.book.current;
        if let Some(from) = if other { Some(0) } else { from } {
            if other || from == 0 {
                self.shown = self.book.current.clone();
                self.thumbs.clear();
            }
            self.fill(from);
            self.caret(self.rows.row_count().saturating_sub(1), END);
            self.check_files();
        }
        self.relist();
    }

    fn fill(&mut self, from: usize) {
        while self.rows.row_count() > from {
            self.rows.remove(self.rows.row_count() - 1);
        }
        let Some(note) = self.book.note(&self.shown) else { return };
        let files = files_of(note);
        for i in self.rows.row_count()..rows_of(note) {
            self.key += 1;
            let row = match blocks(note).get(i) {
                Some(b) => self.row(self.key, b, &files),
                None => NoteRow { key: self.key, kind: "text".into(), ..Default::default() },
            };
            self.rows.push(row);
        }
    }

    fn row(&self, key: i32, b: &Value, files: &[NoteFile]) -> NoteRow {
        let s = |k: &str| b[k].as_str().unwrap_or("");
        let file = || files.iter().find(|f| kind(b) == "file" && f.id == s("id"));
        match (kind(b), file()) {
            ("text", _) => NoteRow { key, kind: "text".into(), text: s("text").into(), ..Default::default() },
            ("quote", _) => {
                NoteRow { key, kind: "quote".into(), text: s("text").into(), meta: s("src").into(), link: link(s("src")).is_some(), ..Default::default() }
            }
            (_, Some(f)) => {
                let fact = self.facts.get(&f.id).cloned().unwrap_or_else(|| Fact::guess(f));
                let thumb = self.thumbs.get(&f.id);
                NoteRow {
                    key,
                    kind: "file".into(),
                    name: f.name.as_str().into(),
                    meta: fact.meta.into(),
                    icon: if fact.state == "ok" { fact.kind } else { fact.state }.into(),
                    broken: fact.state != "ok",
                    reveal: matches!(f.src, FileSrc::Ref { .. }),
                    has_thumb: thumb.is_some(),
                    thumb: thumb.cloned().unwrap_or_default(),
                    ..Default::default()
                }
            }
            _ => NoteRow { key, kind: "other".into(), name: "Can't be shown".into(), icon: "file".into(), ..Default::default() },
        }
    }

    // The keyboard goes to row i, its caret at `at` (a byte of its text)
    fn caret(&self, i: usize, at: i32) {
        let (Some(ui), Some(r)) = (self.ui(), self.rows.row_data(i)) else { return };
        ui.set_focus_key(r.key);
        ui.set_focus_at(at);
        ui.set_focus_tick(ui.get_focus_tick().wrapping_add(1));
    }

    // What was typed, from the rows into the note
    fn pull(&mut self) {
        // (the rows are the note's blocks, one for one: nothing goes into a block that isn't its own)
        if self.book.note(&self.shown).map(rows_of) != Some(self.rows.row_count()) {
            return;
        }
        for (i, r) in self.rows.iter().enumerate().filter(|(_, r)| r.kind == "text") {
            self.dirty |= self.book.set_text(&self.shown, i, &r.text, now_ms());
        }
    }

    // The rows' files as they are now known (their facts, a preview)
    fn refresh_files(&self) {
        let Some(note) = self.book.note(&self.shown) else { return };
        if rows_of(note) != self.rows.row_count() {
            return;
        }
        let files = files_of(note);
        for (i, b) in blocks(note).iter().enumerate().filter(|(_, b)| kind(b) == "file") {
            if let Some(old) = self.rows.row_data(i) {
                let new = self.row(old.key, b, &files);
                if new != old {
                    self.rows.set_row_data(i, new);
                }
            }
        }
    }

    fn relist(&self) {
        let Some(ui) = self.ui() else { return };
        let (q, clock) = (self.query.trim().to_lowercase(), files::clock());
        let found = |n: &&Value| q.is_empty() || texts(n).any(|t| t.to_lowercase().contains(&q));
        let entry =
            |n: &Value| NoteEntry { id: id_of(n).into(), title: title(n).into(), date: files::query::when(n["updated"].as_i64().unwrap_or(0), clock).into() };
        let now: Vec<NoteEntry> = self.book.listed().filter(found).map(entry).collect();
        if !self.list.iter().eq(now.iter().cloned()) {
            self.list.set_vec(now);
        }
        ui.set_current(self.book.current.as_str().into());
        ui.set_fresh(self.book.note(&self.book.current).is_none_or(is_empty));
    }

    // The note shown: where its files are now and their facts, on a worker; then the previews of those that are there
    fn check_files(&self) {
        let Some(files) = self.book.note(&self.shown).map(files_of).filter(|f| !f.is_empty()) else { return };
        core::spawn_job("notes files", move || {
            let checked = notes_files::check(files);
            to_notes(move |n| {
                let ok: Vec<String> = checked.iter().filter(|c| c.fact.state == "ok").map(|c| c.id.clone()).collect();
                n.checked(checked);
                n.previews(&ok);
            });
        });
    }

    // Previews of these files of the note shown, on the thumbnail workers; a video's length and an image's size in px,
    // from the shell's property handlers on a worker of their own (one that hangs mustn't hold back a show)
    fn previews(&self, ids: &[String]) {
        let files: Vec<NoteFile> = self.book.note(&self.shown).map(files_of).unwrap_or_default().into_iter().filter(|f| ids.contains(&f.id)).collect();
        if files.is_empty() {
            return;
        }
        let paths = files.iter().filter_map(|f| Some((f.id.clone(), notes_files::path_of(&f.src)?))).collect();
        files::thumbs::cards(&self.shown, paths, self.frame.scale);
        core::spawn_job("notes props", move || notes_files::props(files, |c| to_notes(move |n| n.checked(vec![c]))));
    }

    // A preview made (App command "notes-thumb"): a small square of it for its row
    pub fn thumb(&self, v: &Value) {
        let (Some(id), Some(url)) = (v["id"].as_str().map(str::to_string), v["url"].as_str().map(str::to_string)) else { return };
        core::spawn_job("notes thumb", move || {
            let Some(tile) = tile(&url) else { return };
            to_notes(move |n| {
                if n.book.note(&n.shown).is_some_and(|note| files_of(note).iter().any(|f| f.id == id)) {
                    n.thumbs.insert(id, Image::from_rgba8_premultiplied(tile));
                    n.refresh_files();
                }
            });
        });
    }

    // Files dropped on the window
    pub fn dropped(&mut self, _: &str, paths: Vec<PathBuf>) {
        self.dropped = true;
        self.take(move || notes_files::take(paths));
    }

    // A drop or a paste, made on a worker and put at the end of the note it was for
    fn take(&self, make: impl FnOnce() -> (Vec<Made>, Option<String>) + Send + 'static) {
        let note = self.book.current.clone();
        core::spawn_job("notes attach", move || {
            let (made, hud) = make();
            to_notes(move |n| n.attached(&note, made, hud));
        });
    }

    fn attached(&mut self, note: &str, made: Vec<Made>, hud: Option<String>) {
        if let Some(text) = hud {
            core::send(CoreMsg::Hud { text, ms: 2500 });
        }
        if made.is_empty() {
            return;
        }
        self.pull();
        let files = with_ids(made, &mut self.facts, new_id);
        let blocks = files.iter().map(file_block).collect();
        // (its note left empty and closed meanwhile is gone: they go into one of their own)
        if self.book.note(note).is_none() {
            self.book.insert(note, now_ms());
        }
        let from = self.book.add(note, blocks, &files, now_ms());
        self.write();
        if self.shape.is_some() {
            self.show_note(from.filter(|_| note == self.shown));
        }
    }

    // Files looked at again: their facts, and a moved one's new place is kept
    fn checked(&mut self, checked: Vec<Checked>) {
        let mut moved = false;
        for c in checked {
            if let Some((name, src)) = &c.moved {
                moved |= self.book.set_file(&c.id, name, src);
            }
            self.facts.insert(c.id, c.fact);
        }
        self.refresh_files();
        if moved {
            self.write();
            // A moved file's new name may be its note's title
            self.relist();
        }
    }

    // A row's Open (a file, a quote's link) or its Show in folder (a shortcut's only)
    fn open_row(&self, i: usize, reveal: bool) {
        let Some(note) = self.book.note(&self.shown) else { return };
        let Some(b) = blocks(note).get(i) else { return };
        if kind(b) == "quote" {
            let Some(url) = b["src"].as_str().and_then(link) else { return };
            core::spawn_job("notes link", move || {
                if let Err(e) = launch::shell_open(&url, "") {
                    core::send(CoreMsg::Hud { text: format!("Open: {e}"), ms: 2500 });
                }
            });
            return;
        }
        let Some(f) = files_of(note).into_iter().find(|f| b["id"] == f.id.as_str()) else { return };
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

    // The note's windows: its layer owns the window with the text
    fn owns(&self, h: HWND) -> bool {
        let mine = [self.frame.layer.hwnd, self.shell.as_ref().map(Shell::hwnd).unwrap_or_default()];
        [h, win::root_owner(h)].iter().any(|h| !h.is_invalid() && mine.contains(h))
    }

    // Messages from the window (wire): "edited", "join:<row key>", "open:…", "reveal:…", "remove:…", "paste",
    // "height:<logical px>", "select:<id>", "new", "delete:<id>", "search:<text>", "panel", "pin:<0|1>", "close",
    // "move:<start|move|end>", "resize:<edges>:<start|move|end>"
    pub fn page_message(&mut self, comp: &Comp, text: &str) {
        if self.shape.is_none() {
            return;
        }
        let (what, rest) = text.split_once(':').unwrap_or((text, ""));
        // What's typed is in the note before anything else happens to it
        self.pull();
        let row = rest.parse().ok().and_then(|key: i32| self.rows.iter().position(|r| r.key == key));
        match what {
            "edited" => {
                if self.dirty {
                    self.relist();
                    self.timer.start(TimerMode::SingleShot, SAVE, || to_notes(Notes::flush));
                }
            }
            "join" => {
                if let Some((i, at)) = row.and_then(|i| self.book.join(&self.shown, i, now_ms())) {
                    self.changed(i, at);
                }
            }
            "remove" => {
                if let Some((i, at)) = row.and_then(|i| self.book.remove(&self.shown, i, now_ms())) {
                    self.changed(i, at);
                }
            }
            "open" | "reveal" => {
                if let Some(i) = row {
                    self.open_row(i, what == "reveal");
                }
            }
            "paste" => self.take(notes_files::paste),
            "height" => {
                if let (Ok(h), false) = (rest.parse::<f32>(), self.panel) {
                    self.resize(comp, R { h: self.px(h.clamp(MIN_H, MAX_H)).ceil(), ..self.frame.rect });
                }
            }
            "select" => {
                if self.book.select(rest) {
                    self.write();
                    self.show_note(None);
                }
            }
            "new" => {
                self.book.new_note(new_id(), now_ms());
                self.write();
                self.show_note(None);
            }
            "delete" => {
                self.book.delete(rest);
                self.book.open(new_id(), now_ms());
                self.write();
                self.show_note(None);
            }
            "search" => {
                self.query = rest.to_string();
                self.relist();
            }
            "panel" => {
                if !self.panel && self.shape.is_some() {
                    self.become_panel(comp);
                }
            }
            "pin" => self.pin(rest == "1"),
            "move" => self.move_message(comp, rest),
            "resize" => {
                if let Some((edges, m)) = rest.split_once(':') {
                    self.resize_message(comp, edges, m);
                }
            }
            "close" => self.close(comp, true),
            _ => {}
        }
    }

    // The note on screen lost a row or two were joined: the rows from there on, and the caret where it happened
    fn changed(&mut self, i: usize, at: i32) {
        self.write();
        self.fill(i);
        if i < self.rows.row_count() {
            self.caret(i, at);
        } else {
            self.caret(self.rows.row_count() - 1, END);
        }
        self.relist();
    }

    // The panel moved by its top band: it follows the cursor's own screen px since the press, the glass onto another
    // monitor too (Frame), where the drop gives the panel its logical size
    fn move_message(&mut self, comp: &Comp, msg: &str) {
        let Some(shape) = self.shape.as_ref().filter(|_| self.panel) else { return };
        match msg {
            "start" => self.drag_from = Some((self.frame.rect, win::cursor())),
            "end" => {
                if self.drag_from.take().is_none() {
                    return;
                }
                let h = self.frame.rect.h;
                if let Some(screen) = self.frame.release(comp, shape, h) {
                    let (w, h) = self.frame.fit(self.panel_size);
                    self.frame.rect = self.frame.inside(screen.left as f32, screen.top as f32, w, h);
                    self.frame.land(comp, shape, PANEL_RADIUS);
                    self.place();
                }
                self.remember();
            }
            _ => {
                let Some((from, (cx, cy))) = self.drag_from else { return };
                let (nx, ny) = win::cursor();
                let (x, y) = (self.frame.origin.0 as f32 + from.x + (nx - cx) as f32, self.frame.origin.1 as f32 + from.y + (ny - cy) as f32);
                self.frame.drag(comp, shape, x, y, from.h);
                self.place();
            }
        }
    }

    // The panel resized by its edges (any of l, r, b). Its logical size is kept for the next panel.
    fn resize_message(&mut self, comp: &Comp, edges: &str, msg: &str) {
        let Some(shape) = self.shape.as_ref().filter(|_| self.panel) else { return };
        match msg {
            "start" => self.drag_from = Some((self.frame.rect, win::cursor())),
            "end" => {
                if self.drag_from.take().is_some() {
                    self.remember();
                }
            }
            _ => {
                let Some((from, (cx, cy))) = self.drag_from else { return };
                let (nx, ny) = win::cursor();
                let k = self.frame.scale;
                let r = self.frame.resized(from, edges, (nx - cx) as f32 / k, (ny - cy) as f32 / k, (PANEL_MIN_W, PANEL_MIN_H));
                if edges.contains(['l', 'r']) {
                    self.panel_size.0 = r.w / k;
                }
                if edges.contains('b') {
                    self.panel_size.1 = r.h / k;
                }
                self.frame.rect = r;
                let _ = comp.rect(shape, self.frame.glass(r), 0);
                self.place();
            }
        }
    }

    fn place(&self) {
        if let Some(s) = &self.shell {
            s.place(self.screen_rect());
        }
    }

    // The panel's pin, saved as notes.pinned
    fn pin(&mut self, on: bool) {
        self.set_pinned(on);
        if let Err(e) = store::set_pinned("notes", on) {
            crate::log(&format!("notes pin: {e}"));
        }
    }

    // notes.pinned as the settings have it (App::panel_restyle): a change shows on the open panel
    pub fn set_pinned(&mut self, on: bool) {
        self.pinned = on;
        if let Some(ui) = self.ui() {
            ui.set_pinned(on);
        }
    }

    // settings reduceMotion: the glass asks store::reduced_motion, and nothing else moves
    pub fn set_calm(&mut self, _: bool) {}

    // Voice input has no place in the light build's notes
    pub fn voice_state(&mut self, _: Value) {}

    pub fn voice_op(&self, _: &Value) {}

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

    // The panel opening: its size as it was left, and that place for notes.place "last"
    fn kept_place(&mut self) -> Option<(i32, i32)> {
        let k = frame::kept("notes")?;
        self.panel_size = (k.w.max(PANEL_MIN_W), k.h.unwrap_or(self.panel_size.1).max(PANEL_MIN_H));
        self.last.then_some((k.x, k.y))
    }

    // The sticky note becomes the panel: where it was left (on another monitor the layer goes there, as a move's drop
    // onto it does), else keeping the note's top-left
    fn become_panel(&mut self, comp: &Comp) {
        self.panel = true;
        if let Some(ui) = self.ui() {
            ui.set_panel(true);
        }
        let Some((x, y)) = self.kept_place() else { return self.resize(comp, self.panel_rect(self.frame.rect.x, self.frame.rect.y)) };
        let (work, scale) = win::monitor_at(x, y);
        if self.frame.is_on(work, scale) {
            return self.resize(comp, self.kept_rect(x, y));
        }
        let Some(shape) = &self.shape else { return };
        self.frame.place(work, scale);
        self.frame.rect = self.kept_rect(x, y);
        self.frame.land(comp, shape, PANEL_RADIUS);
        self.place();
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
        self.place();
    }

    // Esc, the panel's ×, Alt+F4, a second press: it fades where it stands and the press's window gets the keyboard back
    // (give_back); a click outside leaves it where the user went. The window goes with the glass (tick).
    pub fn close(&mut self, comp: &Comp, give_back: bool) {
        let Some(shape) = self.shape.take() else { return };
        self.pull();
        if self.book.leave() {
            self.dirty = true;
        }
        self.flush();
        self.shown.clear();
        if let Some(ui) = self.ui() {
            ui.set_closing(true);
        }
        let _ = comp.opacity(&shape, 0.0, OUT_MS, 0);
        if !store::reduced_motion() {
            let _ = comp.scale(&shape, None, 0.96, OUT_MS, 0);
        }
        self.dying = Some((shape, Instant::now() + Duration::from_millis(OUT_MS as u64)));
        self.pressed = false;
        if give_back && self.back != 0 {
            core::emit(UiEvent::Focus(self.back));
        }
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

    // Exit (App::quit): an open note closes, which writes its last edit; a save that failed is tried once more
    pub fn quit(&mut self, comp: &Comp) {
        retry_now();
        self.close(comp, false);
    }

    // Exit may go on: no save is being written
    pub fn settled(&self) -> bool {
        !saving()
    }

    // RustyFiles' look came, changed or went (App::relook); its glass is restyle's
    pub fn relook(&mut self, _: &Comp) {
        if let Some(s) = &self.shell {
            s.relook();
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
                self.shell = None;
                self.rows.set_vec(Vec::new());
                self.list.set_vec(Vec::new());
                self.thumbs.clear();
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
        let Some(read) = Book::from_file(&v["data"]) else {
            crate::log("notes: the notes file is from a newer version, so it isn't written");
            self.read = Read::Kept;
            let _ = unqueue(&mut self.queued, false, NEWER);
            return Some(NEWER.into());
        };
        self.pull();
        let made_here = !self.book.notes.is_empty();
        self.book.merge(read);
        self.read = Read::Done;
        // Saved copies no note names go, now that every note is known: only after a notes file that was there and read
        // whole (one deleted or moved aside to .bad may be put back by the user)
        let (whole, kept) = (v["moved"].is_null() && v["data"].is_object(), self.book.blobs());
        core::spawn_job("notes sweep", move || notes_files::sweep(whole, kept));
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

    // Edits not written yet go to the writer
    fn flush(&mut self) {
        self.pull();
        if self.dirty {
            self.write();
        }
    }

    // Never before the file was read (it would be written over), nor when it couldn't be
    fn write(&mut self) {
        self.timer.stop();
        self.dirty = false;
        if self.read == Read::Done {
            save_later(serde_json::to_vec(&self.book.to_file()).unwrap_or_default());
        }
    }
}

// What the window tells: each comes back as a Msg::NotesPage (page_message), once App is free. A text is in its row
// by then.
fn wire(ui: &NotesWindow, rows: &Rc<VecModel<NoteRow>>, list: &Rc<VecModel<NoteEntry>>) {
    fn say(m: String) {
        post(Msg::NotesPage(m));
    }
    ui.set_rows(ModelRc::from(rows.clone()));
    ui.set_list(ModelRc::from(list.clone()));
    let rows = rows.clone();
    ui.on_edited(move |key, text| {
        if let Some((i, mut r)) = rows.iter().enumerate().find(|(_, r)| r.key == key && r.text != text) {
            r.text = text;
            rows.set_row_data(i, r);
        }
        say("edited".into());
    });
    ui.on_join(|key| say(format!("join:{key}")));
    ui.on_open(|key| say(format!("open:{key}")));
    ui.on_reveal(|key| say(format!("reveal:{key}")));
    ui.on_remove(|key| say(format!("remove:{key}")));
    ui.on_paste(|| {
        // Text goes into the text with the caret; the clipboard is read on a worker (it can wait on the app that
        // owns it, N1, N68)
        let text = unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32) }.is_ok();
        if !text {
            say("paste".into());
        }
        !text
    });
    ui.on_measured(|h| say(format!("height:{h}")));
    ui.window().on_winit_window_event(|_, event| match event {
        WindowEvent::DroppedFile(path) => {
            post(Msg::NotesDrop(String::new(), vec![path.clone()]));
            EventResult::PreventDefault
        }
        _ => EventResult::Propagate,
    });
    ui.on_select(|id| say(format!("select:{id}")));
    ui.on_new_note(|| say("new".into()));
    ui.on_delete_note(|id| say(format!("delete:{id}")));
    ui.on_search(|q| say(format!("search:{q}")));
    ui.on_all_notes(|| say("panel".into()));
    ui.on_set_pin(|on| say(format!("pin:{}", on as u8)));
    ui.on_leave(|| say("close".into()));
    ui.on_move(|m| say(format!("move:{m}")));
    ui.on_resize(|edges, m| say(format!("resize:{edges}:{m}")));
}

// A worker's answer, run on the notes on the UI thread
fn to_notes(f: impl FnOnce(&mut Notes) + Send + 'static) {
    if slint::invoke_from_event_loop(move || with(|a| f(a.notes_mut()))).is_err() {
        crate::log("notes: a worker's answer came after the event loop ended");
    }
}

// What a note step does to the notes, apart from the windows (tested without one)
#[derive(Debug, Default, PartialEq)]
struct Stepped {
    changed: bool,
    open: bool,           // the note window shows the current note
    from: Option<usize>,  // the current note's rows from here on are new
    said: Option<String>, // the status pill's text
}

// shown: the note window is up. Which note: the current one, a new one (the empty one left goes) or the picked one, which
// must be there; shown, it becomes the current one (Open, or Add shown) or, an Add not shown, it stays the one shown (a
// new one is made beside it). Ids: new_id.
fn stepped(book: &mut Book, facts: &mut HashMap<String, Fact>, shown: bool, s: Step, now: u64, mut new_id: impl FnMut() -> String) -> Stepped {
    let mut out = Stepped { said: s.hud, ..Default::default() };
    if let Which::Id(id) = &s.which {
        if book.note(id).is_none() {
            out.said = Some(GONE.into());
            return out;
        }
    }
    let files = with_ids(s.files, facts, &mut new_id);
    let quiet = s.show == "none";
    let quote = s.quote.map(|(text, src)| json!({"t": "quote", "text": text, "src": src}));
    let text = s.text.map(|t| json!({"t": "text", "text": t}));
    let blocks: Vec<Value> = quote.into_iter().chain(text).chain(files.iter().map(file_block)).collect();
    if quiet && blocks.is_empty() {
        out.said = out.said.or_else(|| Some(NOTHING.into()));
        return out;
    }
    let before = book.current.clone();
    let id = match s.which {
        Which::Id(id) => {
            if !(quiet && shown) {
                book.select(&id);
            }
            id
        }
        Which::New if quiet && shown => {
            let id = new_id();
            book.insert(&id, now);
            id
        }
        Which::New => {
            book.new_note(new_id(), now);
            book.current.clone()
        }
        Which::Current => {
            book.open(new_id(), now);
            book.current.clone()
        }
    };
    out.changed = book.current != before;
    if !blocks.is_empty() {
        out.from = book.add(&id, blocks, &files, now).filter(|_| id == book.current);
        out.changed = true;
    }
    if quiet {
        out.said = out.said.or_else(|| Some(added_text(&book.note(&id).map(title).unwrap_or_default())));
    }
    out.open = !quiet;
    out
}

// What a worker made as a note's files: each gets its id, and its first facts are kept
fn with_ids(made: Vec<Made>, facts: &mut HashMap<String, Fact>, mut new_id: impl FnMut() -> String) -> Vec<NoteFile> {
    made.into_iter()
        .map(|m| {
            let f = NoteFile { id: new_id(), name: m.name, src: m.src };
            facts.insert(f.id.clone(), m.fact);
            f
        })
        .collect()
}

// A quote's source as the link it opens: an http(s) address, or a site's name as capture::source_host keeps it (lower
// case, with a dot; an app's name has none)
fn link(src: &str) -> Option<String> {
    let host = |h: &str| {
        h.contains('.') && !h.starts_with('.') && !h.ends_with('.') && h.chars().all(|c| c.is_alphanumeric() && !c.is_uppercase() || "-.".contains(c))
    };
    match qsguard::scheme_host(src) {
        Some((s, h)) if (s == "https" || s == "http") && host(&h) => Some(src.to_string()),
        None if host(src) => Some(format!("https://{src}")),
        _ => None,
    }
}

// A preview (a PNG data URL, files::thumbs::cards) as a small square with round corners, premultiplied
fn tile(url: &str) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let png = qsguard::base64_decode(url.split_once(";base64,")?.1)?;
    let mut icon = unsafe { ring::thumb(&notes_files::wic()?, &png) }?;
    pure::round_corners(&mut icon.px, icon.w, icon.h, icon.w as f32 / 4.0);
    Some(SharedPixelBuffer::clone_from_slice(&icon.px, icon.w, icon.h))
}

// --- The notes, as the JSON of their file ---

// {"v": 1, "current", "notes": [{id, created, updated, blocks: [{t: "text", text} | {t: "quote", text, src} |
// {t: "file", id}], files?: [{id, name, ref | copy}]}]}. Edited in place, so that whatever else a newer version put
// there stays: `rest` has the file's other fields, a block of another type is a row that can't be edited. Newest `updated`
// first. Only the current note may be left empty by an edit: leaving it removes it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Book {
    current: String,
    notes: Vec<Value>,
    rest: Map<String, Value>,
}

fn id_of(n: &Value) -> &str {
    n["id"].as_str().unwrap_or("")
}

fn blocks(n: &Value) -> &[Value] {
    n["blocks"].as_array().map_or(&[], Vec::as_slice)
}

fn kind(b: &Value) -> &str {
    match b["t"].as_str() {
        Some(t @ ("text" | "quote")) if b["text"].is_string() => t,
        Some("file") => "file",
        _ => "",
    }
}

// A text with nothing else in it: two of them can become one
fn plain(b: &Value) -> bool {
    kind(b) == "text" && b.as_object().is_some_and(|o| o.len() == 2)
}

fn file_block(f: &NoteFile) -> Value {
    json!({"t": "file", "id": f.id})
}

// Its rows on screen: one for each block, and an empty text after them when the last one isn't a text
fn rows_of(n: &Value) -> usize {
    blocks(n).len() + blocks(n).last().is_none_or(|b| kind(b) != "text") as usize
}

fn files_of(n: &Value) -> Vec<NoteFile> {
    n["files"].as_array().into_iter().flatten().filter_map(file_of).collect()
}

fn is_empty(n: &Value) -> bool {
    blocks(n).iter().all(|b| kind(b) == "text" && b["text"].as_str().unwrap_or("").trim().is_empty())
}

// The texts, the quotes and the files' names
fn texts(n: &Value) -> impl Iterator<Item = String> + '_ {
    let said = blocks(n).iter().filter(|b| matches!(kind(b), "text" | "quote")).filter_map(|b| b["text"].as_str().map(str::to_string));
    said.chain(files_of(n).into_iter().map(|f| f.name))
}

// Its first non-empty line, of a text or a quote, else its first file's name (texts), at most 200 characters
fn title(n: &Value) -> String {
    let line = |t: String| t.lines().map(str::trim).find(|l| !l.is_empty()).map(|l| l.chars().take(200).collect());
    texts(n).find_map(line).unwrap_or_default()
}

// Every string in it, whatever holds it
fn strings<'a>(v: &'a Value, f: &mut impl FnMut(&'a str)) {
    match v {
        Value::String(s) => f(s),
        Value::Array(a) => a.iter().for_each(|v| strings(v, f)),
        Value::Object(o) => o.values().for_each(|v| strings(v, f)),
        _ => {}
    }
}

impl Book {
    // null: no file yet. None: a file this version can't take whole, which is kept as it is.
    fn from_file(v: &Value) -> Option<Self> {
        if v.is_null() {
            return Some(Self::default());
        }
        let mut rest = v.as_object().filter(|_| v["v"] == 1)?.clone();
        let Some(Value::Array(notes)) = rest.remove("notes") else { return None };
        if !notes.iter().all(|n| n["blocks"].is_array()) {
            return None;
        }
        let current = rest.remove("current").and_then(|c| c.as_str().map(str::to_string)).unwrap_or_default();
        let mut book = Self { current, notes, rest };
        book.sort();
        Some(book)
    }

    // The current note isn't kept while it's empty
    fn to_file(&self) -> Value {
        let mut v = self.rest.clone();
        v.insert("v".into(), 1.into());
        v.insert("current".into(), self.current.as_str().into());
        v.insert("notes".into(), self.notes.iter().filter(|n| id_of(n) != self.current || !is_empty(n)).cloned().collect());
        Value::Object(v)
    }

    // The file as read, under what was made before it came
    fn merge(&mut self, read: Book) {
        if self.notes.is_empty() {
            self.current = read.current;
        }
        for n in read.notes {
            if self.note(id_of(&n)).is_none() {
                self.notes.push(n);
            }
        }
        self.rest = read.rest;
        self.sort();
    }

    fn sort(&mut self) {
        self.notes.sort_by_key(|n| std::cmp::Reverse(n["updated"].as_u64().unwrap_or(0)));
        // stable: equal times keep their order
    }

    // By an id of ours only: a note with another one stays in the file, unseen
    fn note(&self, id: &str) -> Option<&Value> {
        self.notes.iter().find(|n| pure::note_id_ok(id) && id_of(n) == id)
    }

    // What the panel's list shows
    fn listed(&self) -> impl Iterator<Item = &Value> {
        self.notes.iter().filter(|n| pure::note_id_ok(id_of(n)) && !is_empty(n))
    }

    // An edit of note `id`'s blocks (true: they changed), which makes it the newest
    fn edit(&mut self, id: &str, now: u64, f: impl FnOnce(&mut Vec<Value>) -> bool) -> bool {
        let Some(n) = self.notes.iter_mut().find(|n| id_of(n) == id) else { return false };
        let Some(blocks) = n["blocks"].as_array_mut() else { return false };
        if !f(blocks) {
            return false;
        }
        n["updated"] = now.into();
        self.sort();
        true
    }

    // Row i's text as it is now (past the last block: the empty text at the end, a block once there's something in it)
    fn set_text(&mut self, id: &str, i: usize, text: &str, now: u64) -> bool {
        self.edit(id, now, |blocks| {
            if i == blocks.len() && blocks.last().is_none_or(|b| kind(b) != "text") && !text.is_empty() {
                blocks.push(json!({"t": "text", "text": text}));
                return true;
            }
            let Some(b) = blocks.get_mut(i).filter(|b| kind(b) == "text" && b["text"] != text) else { return false };
            b["text"] = text.into();
            true
        })
    }

    // Row i, a quote or a file, goes; the texts around it become one. The row and the byte the caret goes to; None:
    // nothing went (a block of another version stays).
    fn remove(&mut self, id: &str, i: usize, now: u64) -> Option<(usize, i32)> {
        let mut at = None;
        let mut gone = Value::Null;
        self.edit(id, now, |blocks| {
            if !blocks.get(i).is_some_and(|b| matches!(kind(b), "quote" | "file")) {
                return false;
            }
            gone = blocks.remove(i);
            let joined = i > 0 && i < blocks.len() && plain(&blocks[i - 1]) && plain(&blocks[i]);
            at = Some(if joined { join_at(blocks, i, "\n") } else { (i, 0) });
            true
        });
        if let (Some(fid), Some(n)) = (gone["id"].as_str(), self.notes.iter_mut().find(|n| id_of(n) == id)) {
            drop_file(n, fid);
        }
        at
    }

    // The text of row i goes on at the end of the text before it, as Backspace joins two lines
    fn join(&mut self, id: &str, i: usize, now: u64) -> Option<(usize, i32)> {
        let mut at = None;
        self.edit(id, now, |blocks| {
            if i == 0 || i >= blocks.len() || !plain(&blocks[i - 1]) || !plain(&blocks[i]) {
                return false;
            }
            at = Some(join_at(blocks, i, ""));
            true
        });
        at
    }

    // An addition at a note's end (blocks, and the files they name): the empty lines it ends with go first. The first
    // block that's new or changed; None: no such note.
    fn add(&mut self, id: &str, new: Vec<Value>, files: &[NoteFile], now: u64) -> Option<usize> {
        let mut from = None;
        self.edit(id, now, |blocks| {
            let mut at = blocks.len();
            if let Some(b) = blocks.last_mut().filter(|b| kind(b) == "text") {
                let kept = b["text"].as_str().unwrap_or("").trim_end().to_string();
                if kept.is_empty() && plain(b) {
                    blocks.pop();
                    at -= 1;
                } else if b["text"] != kept.as_str() {
                    b["text"] = kept.into();
                    at -= 1;
                }
            }
            blocks.extend(new);
            from = Some(at);
            true
        });
        let n = self.notes.iter_mut().find(|n| id_of(n) == id)?;
        if !files.is_empty() {
            if !n["files"].is_array() {
                n["files"] = json!([]);
            }
            n["files"].as_array_mut()?.extend(files.iter().map(file_json));
        }
        from
    }

    fn insert(&mut self, id: &str, now: u64) {
        self.notes.insert(0, json!({"id": id, "created": now, "updated": now, "blocks": []}));
    }

    // Opening the note window: the current note, or a new empty one (`id`) when there's none
    fn open(&mut self, id: String, now: u64) {
        if self.note(&self.current).is_none() {
            self.insert(&id, now);
            self.current = id;
        }
    }

    // Leaving the current note (closing, another note, a new one): an empty one goes. true: it was removed.
    fn leave(&mut self) -> bool {
        if !self.note(&self.current).is_some_and(is_empty) {
            return false;
        }
        let current = std::mem::take(&mut self.current);
        self.delete(&current);
        true
    }

    fn new_note(&mut self, id: String, now: u64) {
        self.leave();
        self.current.clear();
        self.open(id, now);
    }

    // false: no such note, or it's the current one already
    fn select(&mut self, id: &str) -> bool {
        if id == self.current || self.note(id).is_none() {
            return false;
        }
        self.leave();
        self.current = id.to_string();
        true
    }

    // The note goes; after the current one, the newest is current
    fn delete(&mut self, id: &str) {
        self.notes.retain(|n| id_of(n) != id);
        if self.current == id {
            let newest = self.listed().next().map(|n| id_of(n).to_string());
            self.current = newest.unwrap_or_default();
        }
    }

    // A file found elsewhere (it moved): every record of it, in any note; its other fields stay. false: none.
    fn set_file(&mut self, id: &str, name: &str, src: &FileSrc) -> bool {
        let new = file_json(&NoteFile { id: id.to_string(), name: name.to_string(), src: src.clone() });
        let mut found = false;
        let files = self.notes.iter_mut().filter_map(|n| n.get_mut("files")?.as_array_mut()).flatten();
        for f in files.filter(|f| f["id"] == id) {
            for part in ["ref", "copy"] {
                let (Some(old), Some(new)) = (f[part].as_object_mut(), new[part].as_object()) else { continue };
                old.remove("dir");
                old.extend(new.clone());
            }
            f["name"] = name.into();
            found = true;
        }
        found
    }

    // The saved copies any part of the file names, also one this version doesn't know: the sweep keeps them
    fn blobs(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut keep = |s: &str| {
            if pure::blob_ok(s) {
                out.push(s.to_string());
            }
        };
        self.notes.iter().chain(self.rest.values()).for_each(|v| strings(v, &mut keep));
        out
    }
}

// Text i goes into the one before it, `between` them unless one is empty: the row and the byte where they meet
fn join_at(blocks: &mut Vec<Value>, i: usize, between: &str) -> (usize, i32) {
    let next = blocks.remove(i);
    let (a, b) = (blocks[i - 1]["text"].as_str().unwrap_or(""), next["text"].as_str().unwrap_or(""));
    let between = if a.is_empty() || b.is_empty() { "" } else { between };
    let at = (a.len() + between.len()) as i32;
    blocks[i - 1]["text"] = format!("{a}{between}{b}").into();
    (i - 1, at)
}

// The record of a file whose row went, unless another block names it still
fn drop_file(n: &mut Value, id: &str) {
    let mut named = false;
    strings(&n["blocks"], &mut |s| named |= s == id);
    let Some(files) = n["files"].as_array_mut().filter(|_| !named) else { return };
    files.retain(|f| f["id"] != id);
    if files.is_empty() {
        n.as_object_mut().map(|o| o.remove("files"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "00000000000000a1";
    const B: &str = "00000000000000b2";
    const F: &str = "00000000000000f1";
    const G: &str = "00000000000000f2";

    fn blob() -> String {
        format!("{}.png", "ab".repeat(32))
    }

    // Every block type, one no version has yet, and fields nobody knows at each level
    fn file() -> Value {
        json!({"v": 1, "current": A, "later": {"x": [1, 2.5, null]}, "notes": [
            {"id": A, "created": 1, "updated": 30, "tag": "red", "blocks": [
                {"t": "text", "text": "Tea\r\nline two\n"},
                {"t": "quote", "text": "Чай — напиток", "src": "ru.wikipedia.org", "at": 7},
                {"t": "text", "text": "after"},
                {"t": "file", "id": F},
                {"t": "sketch", "blob": blob(), "strokes": [[1, 2]]},
                {"t": "text", "text": "b", "bold": true},
                {"t": "file", "id": G},
                {"t": "text", "text": "end"},
            ], "files": [
                {"id": F, "name": "plan.pdf", "ref": {"path": "C:\\a\\plan.pdf", "vol": "v", "rel": "a\\plan.pdf", "fid": "01", "seen": 5}},
                {"id": G, "name": "Pasted image.png", "copy": {"blob": blob().replace("ab", "cd"), "bytes": 9, "w": 2, "h": 3}},
            ]},
            {"id": "not ours", "created": 2, "updated": 20, "blocks": [{"t": "text", "text": "kept"}]},
            {"id": B, "created": 2, "updated": 10, "blocks": [{"t": "text", "text": "  Second\n"}]},
        ]})
    }

    fn book() -> Book {
        Book::from_file(&file()).unwrap()
    }

    #[test]
    fn load_and_save_change_nothing() {
        let b = book();
        assert_eq!(b.to_file(), file());
        assert_eq!(rows_of(b.note(A).unwrap()), 8);
        let mut same = b.clone();
        assert!(!same.set_text(A, 0, "Tea\r\nline two\n", 99), "a text as it was isn't an edit");
        assert_eq!(same, b);
    }

    #[test]
    fn a_newer_file_is_refused() {
        assert_eq!(Book::from_file(&json!({"v": 2, "notes": []})), None);
        assert_eq!(Book::from_file(&json!({"v": 1})), None);
        assert_eq!(Book::from_file(&json!({"v": 1, "notes": [{"id": A}]})), None, "a note with no blocks");
        assert_eq!(Book::from_file(&Value::Null), Some(Book::default()));
    }

    #[test]
    fn an_edit_changes_its_text_only() {
        let mut b = book();
        assert!(b.set_text(A, 5, "bolder", 99));
        let mut want = file();
        want["notes"][0]["blocks"][5]["text"] = "bolder".into();
        want["notes"][0]["updated"] = 99.into();
        assert_eq!(b.to_file(), want);
        for i in [1, 3, 4, 6, 8, 9] {
            assert!(!b.set_text(A, i, "no", 100), "row {i} is no text of the note");
        }
        assert_eq!(b.to_file(), want);
    }

    #[test]
    fn the_empty_text_at_the_end_becomes_a_block() {
        let mut b = Book::default();
        b.open(A.into(), 1);
        assert_eq!(rows_of(b.note(A).unwrap()), 1);
        assert!(!b.set_text(A, 0, "", 2));
        assert_eq!(b.to_file()["notes"], json!([]), "an empty note isn't kept");
        assert!(b.set_text(A, 0, "Milk", 2));
        assert_eq!(b.to_file()["notes"][0]["blocks"], json!([{"t": "text", "text": "Milk"}]));
        b.add(A, vec![json!({"t": "quote", "text": "q", "src": ""})], &[], 3);
        assert_eq!(rows_of(b.note(A).unwrap()), 3);
        assert!(b.set_text(A, 2, "x", 4));
        assert_eq!(rows_of(b.note(A).unwrap()), 3);
    }

    #[test]
    fn a_removed_row_joins_its_neighbours() {
        let mut b = book();
        let blocks_of = |b: &Book| b.to_file()["notes"][0]["blocks"].clone();
        assert_eq!(b.remove(A, 1, 99), Some((0, "Tea\r\nline two\n\n".len() as i32)));
        assert_eq!(blocks_of(&b)[0], json!({"t": "text", "text": "Tea\r\nline two\n\nafter"}));
        assert_eq!(blocks_of(&b).as_array().unwrap().len(), 6);
        // "b" has a field of its own (bold): it isn't merged away
        assert_eq!(b.remove(A, 4, 99), Some((4, 0)));
        assert_eq!(blocks_of(&b)[3], json!({"t": "text", "text": "b", "bold": true}));
        assert_eq!(blocks_of(&b)[4], json!({"t": "text", "text": "end"}));
        let files = b.to_file()["notes"][0]["files"].clone();
        assert_eq!(files, json!([file()["notes"][0]["files"][0]]), "only the removed picture's record went");
        assert_eq!(b.remove(A, 0, 99), None, "a text isn't a row to remove");
        assert_eq!(b.remove(A, 1, 99), Some((1, 0)));
        assert!(b.to_file()["notes"][0].get("files").is_none());
    }

    #[test]
    fn an_unknown_block_survives() {
        let mut b = book();
        let sketch = file()["notes"][0]["blocks"][4].clone();
        assert_eq!(b.remove(A, 4, 99), None);
        assert!(b.set_text(A, 7, "ending", 99));
        b.remove(A, 6, 99);
        b.remove(A, 3, 99);
        b.remove(A, 1, 99);
        b.add(A, vec![json!({"t": "text", "text": "more"})], &[], 99);
        assert!(b.to_file()["notes"][0]["blocks"].as_array().unwrap().contains(&sketch));
        assert_eq!(b.to_file()["notes"][0]["tag"], "red");
        assert_eq!(b.to_file()["later"], file()["later"]);
        assert_eq!(b.blobs(), vec![blob()], "its picture isn't swept");
        let mut only = Book { current: B.into(), ..book() };
        only.notes[2]["blocks"] = json!([sketch]);
        assert!(!only.leave(), "a note of it alone isn't empty");
    }

    #[test]
    fn two_texts_join_as_lines_do() {
        let mut b = Book::default();
        b.open(A.into(), 1);
        b.add(A, vec![json!({"t": "text", "text": "é"}), json!({"t": "text", "text": "b"})], &[], 2);
        assert_eq!(b.join(A, 1, 3), Some((0, 2)));
        assert_eq!(b.to_file()["notes"][0]["blocks"], json!([{"t": "text", "text": "éb"}]));
        assert_eq!(b.join(A, 0, 4), None);
    }

    #[test]
    fn a_file_stays_while_a_block_names_it() {
        let mut b = book();
        b.add(A, vec![json!({"t": "file", "id": F})], &[], 99);
        assert!(b.remove(A, 3, 99).is_some());
        assert_eq!(files_of(b.note(A).unwrap()).len(), 2);
        let src = FileSrc::Ref { path: "D:\\plan 2.pdf".into(), vol: "w".into(), rel: "plan 2.pdf".into(), fid: "01".into(), dir: false };
        assert!(b.set_file(F, "plan 2.pdf", &src));
        let f = b.to_file()["notes"][0]["files"][0].clone();
        assert_eq!((f["name"].as_str(), f["ref"]["path"].as_str(), f["ref"]["seen"].as_i64()), (Some("plan 2.pdf"), Some("D:\\plan 2.pdf"), Some(5)));
        assert!(!b.set_file(B, "x", &src));
    }

    #[test]
    fn an_addition_goes_to_the_end() {
        let mut b = book();
        let quote = json!({"t": "quote", "text": "q", "src": ""});
        b.set_text(A, 7, "end\n\n", 40);
        assert_eq!(b.add(A, vec![quote.clone()], &[], 50), Some(7));
        assert_eq!(b.to_file()["notes"][0]["blocks"][7], json!({"t": "text", "text": "end"}));
        assert_eq!(b.to_file()["notes"][0]["blocks"][8], quote);
        assert_eq!(b.add("00000000000000ff", vec![quote], &[], 50), None);
    }

    fn step(b: &mut Book, shown: bool, v: Value) -> Stepped {
        let mut n = 0;
        stepped(b, &mut HashMap::new(), shown, Step::of(&v), 99, || {
            n += 1;
            format!("{n:016x}")
        })
    }

    #[test]
    fn steps_add_open_and_make_notes() {
        let mut b = book();
        let out = step(&mut b, true, json!({"quote": "said", "src": "example.org"}));
        assert_eq!(out, Stepped { changed: true, open: true, from: Some(8), said: None });
        let out = step(&mut b, true, json!({"text": "Call Ann", "note": B, "show": "none"}));
        assert_eq!((out.said.as_deref(), out.open, out.from), (Some("Added to “Second”"), false, None));
        assert_eq!(b.current, A, "an Add not shown leaves the note on screen");
        assert_eq!(blocks(b.note(B).unwrap()).last(), Some(&json!({"t": "text", "text": "Call Ann"})));
        let out = step(&mut b, false, json!({"do": "open", "note": B}));
        assert_eq!((out.open, b.current.as_str()), (true, B));
        let out = step(&mut b, false, json!({"note": "new", "show": "none"}));
        assert_eq!((out.said.as_deref(), out.changed), (Some(NOTHING), false));
        let out = step(&mut b, false, json!({"text": "x", "note": "00000000000000ff"}));
        assert_eq!((out.said.as_deref(), out.changed), (Some(GONE), false));
        step(&mut b, false, json!({"text": "Fresh", "note": "new"}));
        assert_eq!((title(b.note(&b.current).unwrap()).as_str(), b.listed().count()), ("Fresh", 3));
    }

    #[test]
    fn leaving_deleting_and_merging() {
        let mut b = book();
        b.new_note(F.into(), 50);
        assert_eq!((b.current.as_str(), b.listed().count()), (F, 2));
        assert!(b.select(B));
        assert!(b.note(F).is_none(), "the empty one left goes");
        b.delete(B);
        assert_eq!(b.current, A);
        assert_eq!(b.to_file()["notes"][1]["id"], "not ours");
        let mut early = Book::default();
        early.open(G.into(), 5);
        early.set_text(G, 0, "typed before the read", 60);
        early.merge(book());
        assert_eq!((early.current.as_str(), early.notes.len(), id_of(&early.notes[0])), (G, 4, G));
        assert_eq!(early.to_file()["later"], file()["later"]);
    }

    // What's typed is in its row at once, whichever text has the keyboard
    #[test]
    fn typing_goes_into_its_row() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        struct One(Rc<MinimalSoftwareWindow>);
        impl Platform for One {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(One(window.clone()))).expect("Slint's platform is set once per thread, and this test's thread is its own");
        let ui = NotesWindow::new().unwrap();
        let text = |key, text: &str| NoteRow { key, kind: "text".into(), text: text.into(), ..Default::default() };
        let quote = NoteRow { key: 2, kind: "quote".into(), text: "said".into(), ..Default::default() };
        let rows = Rc::new(VecModel::from(vec![text(1, "ab"), quote.clone(), text(3, "")]));
        // (as wire, without the App it posts to)
        ui.set_rows(ModelRc::from(rows.clone()));
        window.set_size(slint::PhysicalSize::new(300, 276));
        ui.show().unwrap();
        window.dispatch_event(WindowEvent::WindowActiveChanged(true));
        let typed = |key: i32, s: &str| {
            if key > 0 {
                ui.set_focus_key(key);
                ui.set_focus_at(END);
                ui.set_focus_tick(ui.get_focus_tick() + 1);
            }
            window.draw_if_needed(|r| {
                r.render(&mut vec![slint::Rgb8Pixel::default(); 300 * 276], 300);
            });
            slint::platform::update_timers_and_animations();
            for c in s.chars() {
                window.dispatch_event(WindowEvent::KeyPressed { text: c.to_string().into() });
                window.dispatch_event(WindowEvent::KeyReleased { text: c.to_string().into() });
            }
        };
        typed(3, "чай é");
        typed(1, "c");
        let now = || rows.iter().map(|r| r.text.to_string()).collect::<Vec<_>>();
        assert_eq!(now(), ["abc", "said", "чай é"]);
        // Rows changed from Rust, as a removed one and its joined neighbours are: the text goes on from there
        rows.remove(2);
        rows.remove(1);
        rows.set_row_data(0, text(1, "abc\nx"));
        typed(1, "y");
        assert_eq!(now(), ["abc\nxy"]);
        assert!(ui.get_content() > 24.0);
    }

    #[test]
    fn links() {
        assert_eq!(link("ru.wikipedia.org").as_deref(), Some("https://ru.wikipedia.org"));
        assert_eq!(link("https://example.org/a?b").as_deref(), Some("https://example.org/a?b"));
        for src in ["", "notepad", "Paint.NET", "file:///C:/x.exe", "javascript:alert(1)", "a b.com", "C:\\x.exe", "x.com/../y"] {
            assert_eq!(link(src), None, "{src}");
        }
    }
}
