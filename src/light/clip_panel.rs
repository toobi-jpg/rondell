// The clipboard panel of the light build (a Clipboard history step with show "panel"; docs/clipboard.md): what
// clip_panel.rs and settings/clip.js are in the full build, in a Slint window (ui/light/clip.slint) over the same glass,
// at the cursor or where it was left, taking the keyboard. The list is made on workers from the history (N1); a pick goes
// on the clipboard and into the window that was in front (back). Never logged: a copy's text, pixels or file names (N115).
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};

use serde_json::Value;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, VecModel};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Globalization::{NormalizationD, NormalizeString},
};

use crate::{
    app::{post, with, Msg, MARGIN, PANEL_RADIUS},
    attach::MemIcon,
    comp::{Comp, Shape, R},
    core::{self, clipboard, CoreMsg, UiEvent},
    frame::{self, Frame},
    pure::{self, NoteFg, Surface},
    shell::Shell,
    store, win, ClipRow, ClipWindow,
};

// Logical px: its width, and its height (the window's `wanted`: search, rows, Clear all), MIN_H to MAX_H (search, about 7
// rows, Clear all), within the work area (its list scrolls past that)
const W: f32 = 420.0;
const H: f32 = 480.0; // till the first list came
const MIN_H: f32 = 48.0;
const MAX_H: f32 = 540.0;
const GAP: f32 = 16.0; // right of and below the cursor
const TILE: f32 = 40.0; // a row's picture (clip.slint)
const IN_MS: u32 = 160;
const OUT_MS: u32 = 200;
const GROW_MS: u32 = 160;

pub struct ClipPanel {
    frame: Frame,
    shell: Option<Shell<ClipWindow>>, // made by an open, dropped once a close has faded
    shape: Option<Shape>,
    dying: Option<(Shape, Instant)>,
    want: f32,                          // logical px: the wanted height, kept for the next open
    move_from: Option<(R, (i32, i32))>, // being moved: its rect and the cursor at the press
    anchor: Option<f32>,                // opened by the cursor (not moved since): the y its top wants, below the cursor
    opening: bool,                      // the open's copies haven't come: they start at the first row
    asked: u64,                         // the newest list asked for (load): an older one coming later is dropped
    list: List,
    rows: Rc<VecModel<ClipRow>>, // list.shown, as the window draws it
    thumbs: HashMap<u64, Image>, // the thumbnails and type icons made since it opened
    back: isize,                 // the window in front when it opened: it gets the keyboard back, and a paste
    held: bool,                  // it has had the foreground since it opened (pure::note_foreground)
}

impl ClipPanel {
    pub fn new(comp: &Comp) -> windows::core::Result<Self> {
        Ok(Self {
            frame: Frame::new(comp.layer()?),
            shell: None,
            shape: None,
            dying: None,
            want: H,
            move_from: None,
            anchor: None,
            opening: false,
            asked: 0,
            list: List::default(),
            rows: Rc::default(),
            thumbs: HashMap::new(),
            back: 0,
            held: false,
        })
    }

    // settings reduceMotion: read where it moves (store::reduced_motion); its window only fades
    pub fn set_calm(&mut self, _on: bool) {}

    fn px(&self, logical: f32) -> f32 {
        self.frame.px(logical)
    }

    fn screen_rect(&self) -> RECT {
        self.frame.screen_rect(self.frame.rect)
    }

    fn place(&self) {
        if let Some(s) = &self.shell {
            s.place(self.screen_rect());
        }
    }

    // The step (Core::clip_panel_opened): the panel where it was left (frame::kept "clip"), else by the cursor, with the
    // copies listed on a worker; `back` the press's window. Open already, it lists them again, or (the press was over it:
    // the pill's hotkey again) closes. false: its window couldn't be made.
    pub fn open(&mut self, comp: &Comp, back: isize) -> bool {
        let ours = back != 0 && self.owns(HWND(back as _));
        if ours && self.shape.is_some() {
            self.close(comp, true);
            return true;
        }
        // A press with no window (0) keeps none: its paste fails as a gone window's, never into an older one
        if !ours {
            self.back = back;
        }
        if self.shape.is_none() {
            if let Some((s, _)) = self.dying.take() {
                comp.remove(&s);
            }
            self.shell = None;
            let ui = match ClipWindow::new() {
                Ok(ui) => ui,
                Err(e) => {
                    crate::log(&format!("clipboard panel: no window ({e})"));
                    core::hook::clip_opening(false);
                    return false;
                }
            };
            let kept = frame::kept("clip");
            // The nearest monitor: one that's gone falls back to one there is
            let (work, scale) = kept.map_or_else(win::cursor_monitor, |k| win::monitor_at(k.x, k.y));
            self.frame.place(work, scale);
            win::show(self.frame.layer.hwnd, true);
            let (w, h) = self.frame.fit((W, self.want));
            self.anchor = None;
            self.frame.rect = match kept {
                Some(k) => self.frame.inside(k.x as f32, k.y as f32, w, h),
                None => {
                    let (cx, cy) = win::cursor();
                    let m = self.px(MARGIN);
                    let x = ((cx - work.left) as f32 + self.px(GAP)).min(self.frame.size.0 - m - w).max(m);
                    let anchor = (cy - work.top) as f32 + self.px(GAP);
                    self.anchor = Some(anchor);
                    R::new(x, top_at(anchor, h, self.frame.size.1, m), w, h)
                }
            };
            let Ok(shape) = comp.shape_on(&self.frame.layer, self.frame.rect, self.px(PANEL_RADIUS), Surface::Note, scale) else { return true };
            let _ = comp.opacity(&shape, 1.0, IN_MS, 0);
            if !store::reduced_motion() {
                let _ = comp.scale(&shape, Some(0.96), 1.0, IN_MS, 0);
            }
            self.shape = Some(shape);
            // Till a key reaches its window ("keys") an Esc, wherever it went, is the hook's: it closes the panel
            core::hook::clip_opening(true);
            self.move_from = None;
            self.held = false;
            self.list = List::default();
            self.rows = Rc::default();
            ui.set_rows(ModelRc::from(self.rows.clone()));
            ui.set_shown(false);
            listen(&ui);
            let shell = Shell::panel(ui, self.frame.layer.hwnd);
            shell.on_close(|| post(Msg::CloseClip));
            shell.place(self.screen_rect());
            shell.show(true);
            shell.when_ready(|_| with(|a| a.clip_mut().arrived()));
            self.shell = Some(shell);
        } else {
            self.arrived();
        }
        self.opening = true;
        self.load();
        true
    }

    // Its window is there: it fades in and takes the foreground, its search the keyboard
    fn arrived(&mut self) {
        let Some(shell) = self.shell.as_ref().filter(|_| self.shape.is_some()) else { return };
        shell.place(self.screen_rect());
        shell.ui().set_shown(true);
        shell.focus();
        shell.ui().invoke_focus_search();
        core::emit(UiEvent::Focus(shell.hwnd().0 as isize));
    }

    // The copies listed again on a worker (clipboard::list clones them, N1), then each picture's and file type's icon it
    // hasn't got
    fn load(&mut self) {
        self.asked += 1;
        let (gen, have): (u64, HashSet<u64>) = (self.asked, self.thumbs.keys().copied().collect());
        core::spawn_job("clipboard panel", move || {
            let list = clipboard::list();
            let items: Vec<Item> = list.iter().filter_map(|e| Item::of(&clipboard::ring::panel_item(e))).collect();
            to_clip(move |c| c.listed(gen, items));
            clipboard::ring::panel_mems(&list, &have, |_, id, icon| to_clip(move |c| c.thumbed(id, icon)));
        });
    }

    // A change to the history on a worker (pin, delete, clear), then the copies listed again
    fn change(&mut self, name: &'static str, f: impl FnOnce() + Send + 'static) {
        core::spawn_job(name, move || {
            f();
            to_clip(|c| c.copied());
        });
    }

    fn listed(&mut self, gen: u64, items: Vec<Item>) {
        if gen != self.asked || self.shape.is_none() {
            return;
        }
        self.thumbs.retain(|id, _| items.iter().any(|i| i.id == *id));
        self.list.items = items;
        self.list.filter(!std::mem::take(&mut self.opening));
        self.fill();
    }

    // The rows as the list says, its selection in view; the height follows (post: it needs Comp)
    fn fill(&self) {
        let Some(shell) = &self.shell else { return };
        let ui = shell.ui();
        let shown = self.list.shown();
        let split = split_at(&shown);
        self.rows.set_vec(shown.iter().enumerate().map(|(i, it)| self.row(it, split == Some(i))).collect::<Vec<_>>());
        ui.set_split(split.is_some());
        ui.set_empty(if self.list.items.is_empty() { "Nothing copied yet" } else { "No match" }.into());
        ui.set_can_clear(self.list.items.iter().any(|it| !it.pinned));
        self.select();
        post(Msg::ClipPage("height".into()));
    }

    fn row(&self, it: &Item, line: bool) -> ClipRow {
        let pic = self.thumbs.get(&it.id);
        ClipRow {
            id: it.id.to_string().into(),
            kind: it.kind.into(),
            text: it.text.as_str().into(),
            pinned: it.pinned,
            line,
            has_pic: pic.is_some(),
            pic: pic.cloned().unwrap_or_default(),
        }
    }

    fn select(&self) {
        let Some(shell) = &self.shell else { return };
        let i = self.list.at();
        shell.ui().set_selected(i.map_or(-1, |i| i as i32));
        if let Some(i) = i {
            shell.ui().invoke_reveal(i as i32, split_at(&self.list.shown()).is_some_and(|s| i >= s));
        }
    }

    // A thumbnail or type icon made (load's worker), kept while open and drawn in its copy's row
    fn thumbed(&mut self, id: u64, icon: MemIcon) {
        if self.shape.is_none() || !self.list.items.iter().any(|it| it.id == id) {
            return;
        }
        let (mut px, w, h) = pure::fit_box(&icon.px, icon.w, icon.h, (self.px(TILE).round() as u32).max(1), false);
        if icon.round {
            pure::round_corners(&mut px, w, h, w as f32 * 10.0 / TILE);
        }
        self.thumbs.insert(id, Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(&px, w, h)));
        let shown = self.list.shown();
        if let Some(i) = shown.iter().position(|it| it.id == id) {
            self.rows.set_row_data(i, self.row(shown[i], split_at(&shown) == Some(i)));
        }
    }

    // The history changed (CoreMsg::ClipAdded: the listener kept a copy, Settings' Clear history): an open panel lists
    // the copies again
    pub fn copied(&mut self) {
        if self.shape.is_some() {
            self.load();
        }
    }

    // What its window's callbacks posted (listen), in the order they came; none once it's closing
    pub fn page_message(&mut self, comp: &Comp, text: &str) {
        let Some(op) = page_op(text).filter(|_| self.shape.is_some()) else { return };
        match op {
            Op::Keys => core::hook::clip_opening(false),
            Op::Search(text) => {
                self.list.query = text.into();
                self.list.filter(false);
                self.fill();
            }
            Op::Go(to) => {
                self.list.go(to);
                self.select();
            }
            Op::Escape => {
                if self.list.query.is_empty() {
                    return self.close(comp, true);
                }
                if let Some(s) = &self.shell {
                    s.ui().set_query("".into());
                }
                self.list.query.clear();
                self.list.filter(false);
                self.fill();
            }
            Op::Paste(id) => {
                let Some(id) = id.or(self.list.sel) else { return };
                let back = self.back;
                self.close(comp, true);
                core::hook::clip_paste(id, back);
            }
            Op::Pin(id) => {
                let Some(it) = id.or(self.list.sel).and_then(|id| self.list.items.iter().find(|it| it.id == id)) else { return };
                let (id, on) = (it.id, !it.pinned);
                self.change("clipboard pin", move || {
                    if let Err(text) = clipboard::ring::pin_copy(id, on) {
                        core::send(CoreMsg::Hud { text: text.into(), ms: 2000 });
                    }
                });
            }
            Op::Delete(id) => {
                let Some(id) = id.or(self.list.sel) else { return };
                self.change("clipboard delete", move || {
                    clipboard::remove(id);
                });
            }
            Op::Clear => self.change("clipboard clear", || {
                clipboard::clear();
            }),
            Op::Close => self.close(comp, true),
            Op::Move(m) => self.move_message(comp, m),
            Op::Height => self.fit(comp),
        }
    }

    // The panel as high as its window wants
    fn fit(&mut self, comp: &Comp) {
        let (Some(shape), Some(shell)) = (&self.shape, &self.shell) else { return };
        self.want = shell.ui().get_wanted().clamp(MIN_H, MAX_H);
        if self.move_from.is_some() {
            return;
        }
        // By the cursor: placed again by its real height, so near the bottom edge it shrinks down to the cursor rather
        // than keeping a top that was pushed up for a taller list; else its top stays, unless the bottom would leave the
        // work area
        let (m, h) = (self.px(MARGIN), self.frame.fit((W, self.want)).1.ceil());
        let r = self.frame.rect;
        let r = R { y: top_at(self.anchor.unwrap_or(r.y), h, self.frame.size.1, m), h, ..r };
        if r == self.frame.rect {
            return;
        }
        self.frame.rect = r;
        // (at once under reduced motion)
        let _ = comp.grow(shape, r, if store::reduced_motion() { 0 } else { GROW_MS });
        self.place();
    }

    // Moved by its top edge: "start", "step", "end"; kept where it was dropped (frame::keep "clip"), the next open's place
    fn move_message(&mut self, comp: &Comp, msg: &str) {
        match msg {
            "start" => {
                self.move_from = Some((self.frame.rect, win::cursor()));
                self.anchor = None; // moved: its top stays where it was dropped
            }
            "end" => {
                let (Some(_), Some(shape)) = (self.move_from.take(), &self.shape) else { return };
                let h = self.frame.rect.h;
                if let Some(screen) = self.frame.release(comp, shape, h) {
                    let (w, h) = self.frame.fit((W, self.want));
                    self.frame.rect = self.frame.inside(screen.left as f32, screen.top as f32, w, h);
                    self.frame.land(comp, shape, PANEL_RADIUS);
                    self.place();
                }
                let at = self.screen_rect();
                frame::keep("clip", frame::Kept { x: at.left, y: at.top, w: W, h: None });
                // A list that came meanwhile
                self.fit(comp);
            }
            _ => {
                let (Some((from, (cx, cy))), Some(shape)) = (self.move_from, &self.shape) else { return };
                let (nx, ny) = win::cursor();
                let (x, y) = (self.frame.origin.0 as f32 + from.x + (nx - cx) as f32, self.frame.origin.1 as f32 + from.y + (ny - cy) as f32);
                let h = self.frame.rect.h;
                self.frame.drag(comp, shape, x, y, h);
                self.place();
            }
        }
    }

    // Esc, ×, Alt+F4, a paste, the hotkey again: it fades where it stands and `back` gets the keyboard (give_back); a
    // click outside leaves it where the user went. tick drops its window.
    pub fn close(&mut self, comp: &Comp, give_back: bool) {
        core::hook::clip_opening(false);
        let Some(shape) = self.shape.take() else { return };
        if let Some(s) = &self.shell {
            s.ui().set_shown(false);
        }
        let _ = comp.opacity(&shape, 0.0, OUT_MS, 0);
        if !store::reduced_motion() {
            let _ = comp.scale(&shape, None, 0.96, OUT_MS, 0);
        }
        self.dying = Some((shape, Instant::now() + Duration::from_millis(OUT_MS as u64)));
        self.move_from = None;
        self.opening = false;
        // No copy lingers in memory
        self.list = List::default();
        self.thumbs.clear();
        if give_back && self.back != 0 {
            core::emit(UiEvent::Focus(self.back));
        }
    }

    // Its layer owns its window
    fn owns(&self, h: HWND) -> bool {
        let page = self.shell.as_ref().map(|s| s.hwnd()).filter(|p| !p.is_invalid());
        let mine = |h: HWND| h == self.frame.layer.hwnd || Some(h) == page;
        mine(h) || mine(win::root_owner(h))
    }

    // A window became the foreground window (win::watch_foreground): another program's, once the panel had it, closes it
    pub fn foreground(&mut self, comp: &Comp, h: HWND) {
        let fg = if self.owns(h) {
            pure::Fg::Panel { click: false }
        } else if win::is_own(h) {
            pure::Fg::Own
        } else {
            pure::Fg::Other
        };
        match pure::note_foreground(self.shape.is_some(), self.held, fg, false, false) {
            NoteFg::Hold => self.held = true,
            NoteFg::Close => self.close(comp, false),
            NoteFg::Keep | NoteFg::Wait => {}
        }
    }

    // RustyFiles' look came, changed or went (App::relook); its glass is restyle's. Its text grows, not the panel's
    // width: no Frame::set_zoom
    pub fn relook(&mut self, comp: &Comp) {
        if let Some(s) = &self.shell {
            s.relook();
        }
        self.fit(comp);
    }

    // The theme changed (App::restyle_shown)
    pub fn restyle(&self, comp: &Comp) {
        if let Some(s) = &self.shape {
            let _ = comp.restyle(s);
        }
    }

    pub fn tick(&mut self, comp: &Comp) {
        if self.dying.as_ref().is_some_and(|(_, t)| Instant::now() >= *t) {
            if let Some((s, _)) = self.dying.take() {
                comp.remove(&s);
            }
            if self.shape.is_none() {
                self.shell = None;
                self.rows = Rc::default();
                win::show(self.frame.layer.hwnd, false);
            }
        }
    }

    // When tick() next has something to do
    pub fn wake(&self) -> Option<Instant> {
        self.dying.as_ref().map(|(_, t)| *t)
    }
}

// The window's callbacks, each a message (page_op): one can come while App is busy, and typing, then Enter must stay in
// order
fn listen(ui: &ClipWindow) {
    let say = |m: String| post(Msg::ClipPage(m));
    ui.on_edited(move |t| say(format!("search:{t}")));
    ui.on_command(move |k| say(k.into()));
    ui.on_paste(move |id| say(format!("paste:{id}")));
    ui.on_pin(move |id| say(format!("pin:{id}")));
    ui.on_delete(move |id| say(format!("delete:{id}")));
    ui.on_clear(move || say("clear".into()));
    ui.on_dismiss(move || say("close".into()));
    ui.on_drag(move |m| say(format!("move:{m}")));
    let mut keyed = false;
    ui.on_keyed(move || {
        if !std::mem::replace(&mut keyed, true) {
            say("keys".into());
        }
    });
    ui.on_caret_last(|text, caret, anchor| caret == anchor && caret as usize == text.len());
}

#[derive(Debug, PartialEq)]
enum Op<'a> {
    Keys, // a key reached the window since it opened: Esc is its own from now on
    Search(&'a str),
    Go(Go),
    Escape,
    Paste(Option<u64>), // None: the selected copy
    Pin(Option<u64>),
    Delete(Option<u64>),
    Clear,
    Close,
    Move(&'a str), // "start", "step", "end"
    Height,        // the rows changed: as high as the window wants
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Go {
    Up,
    Down,
    Home,
    End,
}

fn page_op(text: &str) -> Option<Op<'_>> {
    Some(match text {
        "keys" => Op::Keys,
        "up" => Op::Go(Go::Up),
        "down" => Op::Go(Go::Down),
        "home" => Op::Go(Go::Home),
        "end" => Op::Go(Go::End),
        "escape" => Op::Escape,
        "paste" => Op::Paste(None),
        "pin" => Op::Pin(None),
        "delete" => Op::Delete(None),
        "clear" => Op::Clear,
        "close" => Op::Close,
        "height" => Op::Height,
        _ => {
            let (name, rest) = text.split_once(':')?;
            match name {
                "search" => Op::Search(rest),
                "paste" => Op::Paste(Some(rest.parse().ok()?)),
                "pin" => Op::Pin(Some(rest.parse().ok()?)),
                "delete" => Op::Delete(Some(rest.parse().ok()?)),
                "move" => Op::Move(rest),
                _ => return None,
            }
        }
    })
}

// A copy as the panel lists it (clipboard::ring::panel_item: a start of it only)
#[derive(Clone, Debug, PartialEq)]
struct Item {
    id: u64,
    kind: &'static str, // clip.slint ClipRow.kind
    text: String,       // what its row says
    pinned: bool,
    find: String, // folded, what a search reads; "" for a picture: only an empty search lists it
}

impl Item {
    fn of(v: &Value) -> Option<Self> {
        let text = v["text"].as_str().unwrap_or("");
        let (kind, shown, find) = match v["kind"].as_str()? {
            "image" => ("image", format!("{} × {}", v["w"], v["h"]), String::new()),
            "files" => {
                let names: Vec<&str> = v["names"].as_array()?.iter().filter_map(Value::as_str).collect();
                let more = v["more"].as_u64().map_or(String::new(), |n| format!(" +{n}"));
                ("files", names.join(", ") + &more, fold(&names.join(" ")))
            }
            _ => {
                // Its lines that aren't blank, their spaces as one
                let lines: Vec<String> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
                (kind_of(text), lines.join("\n"), fold(v["find"].as_str().unwrap_or(text)))
            }
        };
        Some(Self { id: v["id"].as_str()?.parse().ok()?, kind, text: shown, pinned: v["pinned"] == true, find })
    }
}

// The copies, what the search leaves of them and the selected one
#[derive(Default)]
struct List {
    items: Vec<Item>, // the pinned first, each part newest first (clipboard::list)
    query: String,
    sel: Option<u64>,
    ids: Vec<u64>, // those shown, in order (filter)
}

impl List {
    // What's shown, from the items and the search. The selection stays on its copy, else at its place (`keep`), else it
    // goes to the first
    fn filter(&mut self, keep: bool) {
        let was = self.at().unwrap_or(0);
        let query = fold(&self.query);
        let words: Vec<&str> = query.split_whitespace().collect();
        let hit = |it: &&Item| words.is_empty() || it.kind != "image" && words.iter().all(|w| it.find.contains(w));
        self.ids = self.items.iter().filter(hit).map(|it| it.id).collect();
        if !keep || self.at().is_none() {
            self.sel = self.ids.get(if keep { was.min(self.ids.len().saturating_sub(1)) } else { 0 }).copied();
        }
    }

    fn shown(&self) -> Vec<&Item> {
        self.ids.iter().filter_map(|id| self.items.iter().find(|it| it.id == *id)).collect()
    }

    // The selected copy's place among those shown
    fn at(&self) -> Option<usize> {
        self.ids.iter().position(|id| Some(*id) == self.sel)
    }

    fn go(&mut self, to: Go) {
        let (Some(at), last) = (self.at(), self.ids.len().saturating_sub(1)) else { return };
        let i = match to {
            Go::Up => at.saturating_sub(1),
            Go::Down => (at + 1).min(last),
            Go::Home => 0,
            Go::End => last,
        };
        self.sel = Some(self.ids[i]);
    }
}

// The first row after the pinned ones, when there are both: the line is above it
fn split_at(shown: &[&Item]) -> Option<usize> {
    shown.iter().position(|it| !it.pinned).filter(|i| *i > 0)
}

// What a text copy looks like: one web address ("link"), code (a line ending in ; { or }, an arrow, a tag or a keyword line
// with brackets), else "text"
fn kind_of(text: &str) -> &'static str {
    const KEYWORDS: [&str; 11] = ["const", "let", "var", "function", "def", "class", "import", "return", "public", "private", "select"];
    let one = text.trim();
    let lower = one.to_ascii_lowercase();
    let web = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    if web.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace)) {
        return "link";
    }
    let tag = |l: &str| {
        let Some(rest) = l.strip_prefix('<') else { return false };
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        rest.starts_with(|c: char| c.is_ascii_alphabetic())
            && rest
                .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                .starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>')
    };
    let keyword = |l: &str| {
        let word = l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '#')).next().unwrap_or("").to_ascii_lowercase();
        (KEYWORDS.contains(&word.as_str()) || word == "#include") && l[word.len()..].contains(['(', ')', '{', '}', '=', ';', ':'])
    };
    let code = |l: &str| l.ends_with([';', '{', '}']) || l.contains("=>") || tag(l) || keyword(l);
    if text.lines().any(|l| code(l.trim())) {
        "code"
    } else {
        "text"
    }
}

// Case- and accent-folded (é → e, ё → е), so a search matches either way: the marks of its decomposed form go, as
// clip.js fold
fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let src: Vec<u16> = s.encode_utf16().collect();
    // (a UTF-16 unit decomposes to 18 at most)
    let mut dst = vec![0u16; src.len() * 18];
    let n = unsafe { NormalizeString(NormalizationD, &src, Some(&mut dst)) };
    let open = if n > 0 { String::from_utf16_lossy(&dst[..n as usize]) } else { s.to_string() };
    open.chars().filter(|c| !is_mark(*c)).flat_map(char::to_lowercase).collect()
}

// An accent of its own (Latin, Greek, Cyrillic, Hebrew, Arabic, kana)
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5bd}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}'
        | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{3099}' | '\u{309a}' | '\u{fe20}'..='\u{fe2f}')
}

// The top (work-area px) of an `h` px tall panel that wants its top at `want`: there if it fits above the work area's
// bottom margin, else as low as fits (so it ends just under the cursor's line, not where a taller list would have)
fn top_at(want: f32, h: f32, work_h: f32, margin: f32) -> f32 {
    want.min(work_h - margin - h).max(margin)
}

// A worker's answer, run on the panel on the UI thread
fn to_clip(f: impl FnOnce(&mut ClipPanel) + Send + 'static) {
    if slint::invoke_from_event_loop(move || with(|a| f(a.clip_mut()))).is_err() {
        crate::log("clipboard panel: a worker's answer came after the event loop ended");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn text(id: u64, pinned: bool, text: &str) -> Item {
        Item::of(&json!({"id": id.to_string(), "kind": "text", "pinned": pinned, "text": text})).unwrap()
    }

    fn list(items: Vec<Item>) -> List {
        let mut l = List { items, ..List::default() };
        l.filter(false);
        l
    }

    fn search(l: &mut List, q: &str) -> Vec<u64> {
        l.query = q.into();
        l.filter(false);
        l.ids.clone()
    }

    #[test]
    fn a_search_folds_accents_and_finds_any_script() {
        let mut l = list(vec![
            text(1, true, "Crème brûlée"),
            text(2, false, "Ёлка и чай"),
            text(3, false, "你好，世界"),
            text(4, false, "Ngày Tết"),
            Item::of(&json!({"id": "5", "kind": "image", "pinned": false, "w": 20, "h": 10})).unwrap(),
            Item::of(&json!({"id": "6", "kind": "files", "pinned": false, "names": ["Résumé.pdf", "b.txt"], "more": 3})).unwrap(),
        ]);
        assert_eq!(l.ids, [1, 2, 3, 4, 5, 6], "all of them, pictures too, with no search");
        assert_eq!(search(&mut l, "brulee CREME"), [1], "every word, in any order");
        assert_eq!(search(&mut l, "crème"), [1]);
        assert_eq!((search(&mut l, "елка"), search(&mut l, "ЧАЙ")), (vec![2], vec![2]));
        assert_eq!((search(&mut l, "世界"), search(&mut l, "tet")), (vec![3], vec![4]));
        assert_eq!(search(&mut l, "resume"), [6]);
        assert_eq!(search(&mut l, "20"), [] as [u64; 0], "never a picture");
        assert_eq!(l.sel, None);
        assert_eq!(l.items[5].text, "Résumé.pdf, b.txt +3");
        // a longer text's own search text wins over its start
        let long = Item::of(&json!({"id": "7", "kind": "text", "pinned": false, "text": "a", "find": "far down"})).unwrap();
        assert_eq!(search(&mut list(vec![long]), "down"), [7]);
    }

    #[test]
    fn the_keys_go_over_the_pinned_line() {
        let mut l = list(vec![text(9, true, "a"), text(8, true, "b"), text(7, false, "c"), text(6, false, "d")]);
        assert_eq!((l.sel, split_at(&l.shown())), (Some(9), Some(2)));
        let mut go = |to| {
            l.go(to);
            l.sel.unwrap()
        };
        assert_eq!([go(Go::Up), go(Go::Down), go(Go::Down), go(Go::Down), go(Go::Down)], [9, 8, 7, 6, 6]);
        assert_eq!([go(Go::Home), go(Go::End), go(Go::Up), go(Go::Up)], [9, 6, 7, 8]);
        assert_eq!(split_at(&list(vec![text(1, false, "a")]).shown()), None, "no line with none pinned");
        assert_eq!(split_at(&list(vec![text(1, true, "a")]).shown()), None, "nor with all pinned");
        let mut none = list(vec![]);
        none.go(Go::Down);
        assert_eq!(none.sel, None);
    }

    #[test]
    fn a_deleted_copy_leaves_the_selection_at_its_place() {
        let mut l = list(vec![text(3, false, "a"), text(2, false, "b"), text(1, false, "c")]);
        let mut without = |id: u64| {
            l.go(Go::Down);
            l.items.retain(|it| it.id != id);
            l.filter(true);
            l.sel
        };
        assert_eq!(without(2), Some(1), "the next one");
        assert_eq!(without(1), Some(3), "the last one gone: the one before");
        assert_eq!(without(3), None);
        // a new copy on top: the selection stays on its own
        let mut l = list(vec![text(1, false, "a")]);
        l.items.insert(0, text(2, false, "b"));
        l.filter(true);
        assert_eq!((l.sel, l.at()), (Some(1), Some(1)));
    }

    #[test]
    fn a_text_is_a_link_code_or_text() {
        assert_eq!(kind_of(" https://example.com/a?b=1 \n"), "link");
        for code in ["let x = 1", "fn a() {\n}", "a => b", "  <div class=\"x\">", "</p>", "#include <a>;", "SELECT a FROM b WHERE c = 1"] {
            assert_eq!(kind_of(code), "code", "{code}");
        }
        for plain in ["https://example.com and more", "Let me know", "a < b", "<3", "Привет, мир", "https://", ""] {
            assert_eq!(kind_of(plain), "text", "{plain}");
        }
        assert_eq!(text(1, false, "\n\n  one\t two \n\nthree").text, "one two\nthree");
    }

    // What's typed is a search whatever it says; a copy's id only a number
    #[test]
    fn messages_from_the_window() {
        assert_eq!(page_op("search:paste:3"), Some(Op::Search("paste:3")));
        assert_eq!((page_op("search:"), page_op("down")), (Some(Op::Search("")), Some(Op::Go(Go::Down))));
        assert_eq!((page_op("paste"), page_op("paste:12")), (Some(Op::Paste(None)), Some(Op::Paste(Some(12)))));
        assert_eq!((page_op("delete:x"), page_op("pin:"), page_op("open:3")), (None, None, None));
    }

    // Opened by the cursor near the bottom edge: it ends just under the cursor's line, whatever its height was before
    #[test]
    fn by_the_cursor_it_is_placed_by_its_real_height() {
        let (work_h, m) = (1040.0, 12.0);
        assert_eq!((top_at(1016.0, 540.0, work_h, m), top_at(1016.0, 112.0, work_h, m)), (488.0, 916.0));
        assert_eq!((top_at(300.0, 112.0, work_h, m), top_at(1016.0, 2000.0, work_h, m)), (300.0, m));
    }
}
