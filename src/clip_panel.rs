// The clipboard panel (a Clipboard history step with show "panel"; docs/clipboard.md): the copies as a list in
// settings/clip.html over the note's glass, at the cursor or where it was left, taking the keyboard. The page
// knows a copy only by its id, a text's start, a picture's size, file names and data: thumbnails (N116), all made on
// workers from the history (N1); a pick goes on the clipboard and into the window that was in front (back). Never
// logged: a copy's text, pixels or file names (N115).
use std::{
    collections::{HashMap, HashSet},
    path::Path,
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
    core::{self, capture, clipboard, CoreMsg, UiEvent},
    frame::{self, Frame},
    panel::{Kind, Panel, Recovery},
    pure::{self, NoteFg, Surface},
    store, win,
};

// Logical px: its width, and the page's wanted height (height:, the whole page's: search, rows, Clear all), MIN_H to
// MAX_H (search, about 7 rows, Clear all), within the work area (its list scrolls past that)
const W: f32 = 420.0;
const H: f32 = 480.0; // till the page first says
const MIN_H: f32 = 48.0;
const MAX_H: f32 = 540.0;
const GAP: f32 = 16.0; // right of and below the cursor
const IN_MS: u32 = 160;
const OUT_MS: u32 = 200;
const GROW_MS: u32 = 160;
// WebView2 is dropped this long after the panel closed, as the note's (notes.rs IDLE)
const IDLE: Duration = Duration::from_secs(120);

pub const PAGE: Kind = Kind {
    class: w!("Rondell.Clip"),
    title: w!("Rondell Clipboard"),
    scheme: "clip",
    query: "",
    topmost: true,
    page: Msg::ClipPage,
    close: || Msg::CloseClip,
    // clip.html's own policy: no web load, pictures only as data: (N116)
    csp: "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'; object-src 'none'",
    assets: "settings",
    template: false,
    files: pure::clip_served,
    drops: None,
    links: false,
    minimized: None,
    failed: |a| a.clip_mut().webview_failed(),
    // copies never reach a kept profile (N108)
    private: true,
    esc_closes: true,
};

pub struct ClipPanel {
    frame: Frame,
    page: Panel,
    shape: Option<Shape>,
    dying: Option<(Shape, Instant)>,
    want: f32,                          // logical px: the page's wanted height, kept for the next open
    move_from: Option<(R, (i32, i32))>, // being moved: its rect and the cursor at the press
    anchor: Option<f32>,                // opened by the cursor (not moved since): the y its top wants, below the cursor
    loaded: bool,                       // clip.html is in the WebView
    ready: bool,                        // and said so
    pending: Option<Value>,             // an op for a page not ready yet: the show (its newest items)
    opening: bool,                      // the open's items haven't come: they come as the show
    asked: u64,                         // the newest list asked for (load): an older one coming later is dropped
    ids: Vec<u64>,                      // the copies the page lists, in order
    thumbs: HashMap<u64, String>,       // their thumbnails and type icons made since it opened (data: URLs)
    sent: HashSet<u64>,                 // those the page has had since its show
    typed: Option<String>,              // typed while a cold page loaded (hold_keys): the show's search starts with it
    back: isize,                        // the window in front when it opened: it gets the keyboard back, and a paste
    held: bool,                         // it has had the foreground since it opened (pure::note_foreground)
    calm: bool,                         // settings reduceMotion: the show says calm
    idle_since: Option<Instant>,
}

impl ClipPanel {
    pub fn new(comp: &Comp) -> windows::core::Result<Self> {
        let layer = comp.layer()?;
        let page = Panel::new(&PAGE)?;
        win::set_owner(page.hwnd, layer.hwnd);
        Ok(Self {
            frame: Frame::new(layer),
            page,
            shape: None,
            dying: None,
            want: H,
            move_from: None,
            anchor: None,
            loaded: false,
            ready: false,
            pending: None,
            opening: false,
            asked: 0,
            ids: Vec::new(),
            thumbs: HashMap::new(),
            sent: HashSet::new(),
            typed: None,
            back: 0,
            held: false,
            calm: false,
            idle_since: None,
        })
    }

    // settings reduceMotion (App::panel_restyle): the next show says it
    pub fn set_calm(&mut self, on: bool) {
        self.calm = on;
    }

    fn px(&self, logical: f32) -> f32 {
        self.frame.px(logical)
    }

    fn screen_rect(&self) -> RECT {
        self.frame.screen_rect(self.frame.rect)
    }

    fn host(&self, op: &Value) {
        self.page.script(&format!("window.clipHost && window.clipHost({op})"));
    }

    // The step (Core::clip_panel_opened): the panel where it was left (frame::kept "clip"), else by the cursor, with the
    // copies listed on a worker; `back` the press's window. Open already, it lists them again, or (the press was over it:
    // the pill's hotkey again) closes. false: no WebView2 to show it in.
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
            // Till a key reaches its page ("keys") an Esc, wherever it went, is the hook's: it closes the panel
            core::hook::clip_opening(true);
            self.move_from = None;
            self.held = false;
            self.idle_since = None;
            self.page.place(self.screen_rect());
            if !self.loaded {
                self.ready = false;
                // Making its WebView blocks here and the page loads after: its window holds the keys meanwhile (Esc
                // closes it), as the note's
                self.page.hold_keys();
                win::show(self.page.hwnd, true);
                capture::force_foreground(self.page.hwnd.0 as isize);
                if !self.page.load(Path::new("clip.html")) {
                    self.page.take_keys();
                    self.close(comp, false);
                    return false;
                }
                self.loaded = true;
            }
            self.page.show(true);
        }
        self.opening = true;
        self.pending = None;
        self.load();
        unsafe {
            let _ = SetForegroundWindow(self.page.hwnd);
        }
        if !self.page.holds_keys() {
            self.page.focus();
        }
        core::emit(UiEvent::Focus(self.page.hwnd.0 as isize));
        true
    }

    // The copies listed again on a worker (clipboard::list clones them, N1): the page's items, then each picture's and
    // file type's icon it hasn't got
    fn load(&mut self) {
        self.asked += 1;
        let (gen, have): (u64, HashSet<u64>) = (self.asked, self.thumbs.keys().copied().collect());
        core::spawn_job("clipboard panel", move || {
            let list = clipboard::list();
            let items: Vec<Value> = list.iter().map(clipboard::ring::panel_item).collect();
            let ids: Vec<u64> = list.iter().map(|e| e.id).collect();
            to_clip(move |c| c.listed(gen, items, ids));
            clipboard::ring::panel_icons(&list, &have, |id, url| to_clip(move |c| c.thumbed(id, url)));
        });
    }

    // A change to the history on a worker (pin, delete, clear), then the copies listed again
    fn change(&mut self, name: &'static str, f: impl FnOnce() + Send + 'static) {
        core::spawn_job(name, move || {
            f();
            to_clip(|c| {
                if c.shape.is_some() {
                    c.load();
                }
            });
        });
    }

    // A list made (load): the open's show, else an "items" op (the page keeps its selection by id); thumbnails made
    // before for these copies go with it
    fn listed(&mut self, gen: u64, items: Vec<Value>, ids: Vec<u64>) {
        if gen != self.asked {
            return;
        }
        self.thumbs.retain(|id, _| ids.contains(id));
        self.ids = ids;
        if self.shape.is_none() {
            return;
        }
        let opening = std::mem::take(&mut self.opening);
        let op = if opening { show_op(items, self.calm) } else { json!({"op": "items", "items": items}) };
        if !self.ready {
            // the page still loading: the show waiting gets the newest items
            match &mut self.pending {
                Some(p) => p["items"] = op["items"].clone(),
                None => self.pending = Some(op),
            }
            return;
        }
        if opening {
            self.show(op);
        } else {
            self.host(&op);
            self.send_thumbs();
        }
    }

    // The open's show (search set to what was typed while the page loaded), then every thumbnail made for it
    fn show(&mut self, mut show: Value) {
        if let Some(t) = self.typed.take() {
            show["typed"] = t.into();
        }
        self.sent.clear();
        self.host(&show);
        self.send_thumbs();
    }

    // A thumbnail or type icon made (load's worker): for a copy listed while open, kept and sent to a page showing the list
    fn thumbed(&mut self, id: u64, url: String) {
        if self.shape.is_none() || !self.ids.contains(&id) || !url.starts_with("data:image/png;base64,") {
            return;
        }
        if self.ready && self.pending.is_none() {
            self.host(&json!({"op": "thumb", "id": id.to_string(), "url": url}));
            self.sent.insert(id);
        }
        self.thumbs.insert(id, url);
    }

    // The thumbnails of the copies listed that the page hasn't had since its show
    fn send_thumbs(&mut self) {
        for id in &self.ids {
            if let Some(url) = self.thumbs.get(id).filter(|_| !self.sent.contains(id)) {
                self.host(&json!({"op": "thumb", "id": id.to_string(), "url": url}));
                self.sent.insert(*id);
            }
        }
    }

    // The history changed (CoreMsg::ClipAdded: the listener kept a copy, Settings' Clear history): an open panel lists
    // the copies again
    pub fn copied(&mut self) {
        if self.shape.is_some() {
            self.load();
        }
    }

    // Messages from the page (page_op); a copy's id is only ever a number here
    pub fn page_message(&mut self, comp: &Comp, text: &str) {
        let Some(op) = page_op(text) else { return };
        match op {
            Op::Ready => {
                // What was typed into its window while the page loaded (open: hold_keys) goes into the search first
                self.typed = self.page.take_keys().filter(|t| !t.is_empty() && self.shape.is_some());
                self.ready = true;
                // The keys go to the page from now on, while the panel still has the foreground
                if self.shape.is_some() && self.owns(unsafe { GetForegroundWindow() }) {
                    self.page.focus();
                }
                if let Some(show) = self.pending.take().filter(|_| self.shape.is_some()) {
                    self.show(show);
                }
            }
            Op::Keys => core::hook::clip_opening(false),
            Op::Paste(id) => {
                if self.shape.is_none() {
                    return;
                }
                let back = self.back;
                self.close(comp, true);
                core::hook::clip_paste(id, back);
            }
            Op::Pin(id, on) => self.change("clipboard pin", move || {
                if let Err(text) = clipboard::ring::pin_copy(id, on) {
                    core::send(CoreMsg::Hud { text: text.into(), ms: 2000 });
                }
            }),
            Op::Delete(id) => self.change("clipboard delete", move || {
                clipboard::remove(id);
            }),
            Op::Clear => self.change("clipboard clear", || {
                clipboard::clear();
            }),
            Op::Close => self.close(comp, true),
            Op::Move(m) => self.move_message(comp, m),
            Op::Height(h) => {
                self.want = h;
                let Some(shape) = &self.shape else { return };
                if self.move_from.is_some() {
                    return;
                }
                // By the cursor: placed again by its real height, so near the bottom edge it shrinks down to the cursor
                // rather than keeping a top that was pushed up for a taller list; else its top stays, unless the bottom
                // would leave the work area
                let (m, h) = (self.px(MARGIN), self.frame.fit((W, h)).1.ceil());
                let r = self.frame.rect;
                let r = R { y: top_at(self.anchor.unwrap_or(r.y), h, self.frame.size.1, m), h, ..r };
                if r == self.frame.rect {
                    return;
                }
                self.frame.rect = r;
                // (at once under reduced motion)
                let _ = comp.grow(shape, r, if store::reduced_motion() { 0 } else { GROW_MS });
                self.page.place(self.screen_rect());
            }
        }
    }

    // Moved by the page, as the notes panel is (notes.rs move_message): "start", "<dx>:<dy>", "end"; kept where it was
    // dropped (frame::keep "clip"), the next open's place
    fn move_message(&mut self, comp: &Comp, msg: &str) {
        match msg {
            "start" => {
                self.move_from = self.shape.is_some().then(|| (self.frame.rect, win::cursor()));
                self.anchor = None; // moved: its top stays where it was dropped
            }
            "end" => {
                let (Some(_), Some(shape)) = (self.move_from.take(), &self.shape) else { return };
                let h = self.frame.rect.h;
                if let Some(screen) = self.frame.release(comp, shape, h) {
                    let (w, h) = self.frame.fit((W, self.want));
                    self.frame.rect = self.frame.inside(screen.left as f32, screen.top as f32, w, h);
                    self.frame.land(comp, shape, PANEL_RADIUS);
                    self.page.place(self.screen_rect());
                }
                let at = self.screen_rect();
                frame::keep("clip", frame::Kept { x: at.left, y: at.top, w: W, h: None });
            }
            _ => {
                // The cursor's own screen px since the press (the page's CSS px change scale across monitors)
                let (Some((from, (cx, cy))), Some(shape)) = (self.move_from, &self.shape) else { return };
                let (nx, ny) = win::cursor();
                let (x, y) = (self.frame.origin.0 as f32 + from.x + (nx - cx) as f32, self.frame.origin.1 as f32 + from.y + (ny - cy) as f32);
                let h = self.frame.rect.h;
                self.frame.drag(comp, shape, x, y, h);
                self.page.place(self.screen_rect());
            }
        }
    }

    // Esc, ×, Alt+F4, a paste, the hotkey again: it fades where it stands and `back` gets the keyboard (give_back); a
    // click outside leaves it where the user went. The page window is hidden, not emptied, so the next open is quick.
    pub fn close(&mut self, comp: &Comp, give_back: bool) {
        core::hook::clip_opening(false);
        let Some(shape) = self.shape.take() else { return };
        self.page.take_keys();
        self.host(&json!({"op": "hide"}));
        let _ = comp.opacity(&shape, 0.0, OUT_MS, 0);
        if !store::reduced_motion() {
            let _ = comp.scale(&shape, None, 0.96, OUT_MS, 0);
        }
        self.dying = Some((shape, Instant::now() + Duration::from_millis(OUT_MS as u64)));
        self.move_from = None;
        self.pending = None;
        self.opening = false;
        self.typed = None;
        // No copy's thumbnail lingers in memory (the page empties itself on hide)
        self.thumbs.clear();
        self.sent.clear();
        if give_back && self.back != 0 {
            core::emit(UiEvent::Focus(self.back));
        }
        // WebView2 is released after a while unless it opens again
        self.idle_since = Some(Instant::now());
        Timer::single_shot(IDLE + Duration::from_secs(1), || {
            with(|a| {
                let c = a.clip_mut();
                if c.shape.is_none() && c.idle_since.is_some_and(|t| t.elapsed() >= IDLE) {
                    c.page.drop_webview();
                    (c.loaded, c.ready, c.idle_since) = (false, false, None);
                }
            })
        });
    }

    // Its WebView's process died (PAGE.failed): an open panel loads the page again, whose "ready" gets a fresh show
    fn webview_failed(&mut self) {
        self.ready = false;
        self.loaded = self.page.recover(self.shape.is_some(), None) == Recovery::Reloaded;
        if self.loaded {
            self.opening = true;
            self.pending = None;
            self.load();
        }
    }

    // Its layer owns the page window, which hosts WebView2 (its child windows)
    fn owns(&self, h: HWND) -> bool {
        let mine = [self.frame.layer.hwnd, self.page.hwnd];
        mine.contains(&h) || mine.contains(&win::root_owner(h)) || win::is_child(self.page.hwnd, h)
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

    // RustyFiles' look came, changed or went (App::relook); its glass is restyle's
    pub fn relook(&mut self, comp: &Comp) {
        self.page.relook();
        self.frame.set_zoom(comp, self.shape.as_ref(), PANEL_RADIUS);
        if self.shape.is_some() {
            self.page.place(self.screen_rect());
        }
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
                self.page.hide_keep();
                win::show(self.frame.layer.hwnd, false);
            }
        }
    }

    // When tick() next has something to do
    pub fn wake(&self) -> Option<Instant> {
        self.dying.as_ref().map(|(_, t)| *t)
    }
}

// A message from the page (window.ipc.postMessage); None: one it never sends, or an id that isn't a decimal number
#[derive(Debug, PartialEq)]
enum Op<'a> {
    Ready,
    Keys, // a key reached the page since its show: Esc is its own from now on
    Paste(u64),
    Pin(u64, bool),
    Delete(u64),
    Clear,
    Close,
    Move(&'a str), // "start", "<dx>:<dy>", "end"
    Height(f32),   // logical px, MIN_H to MAX_H
}

// The top (work-area px) of an `h` px tall panel that wants its top at `want`: there if it fits above the work area's
// bottom margin, else as low as fits (so it ends just under the cursor's line, not where a taller list would have)
fn top_at(want: f32, h: f32, work_h: f32, margin: f32) -> f32 {
    want.min(work_h - margin - h).max(margin)
}

fn page_op(text: &str) -> Option<Op<'_>> {
    Some(match text {
        "ready" => Op::Ready,
        "keys" => Op::Keys,
        "clear" => Op::Clear,
        "close" => Op::Close,
        _ => {
            let (name, rest) = text.split_once(':')?;
            match name {
                "paste" => Op::Paste(id_of(rest)?),
                "delete" => Op::Delete(id_of(rest)?),
                "pin" => {
                    let (id, on) = rest.split_once(':')?;
                    let on = match on {
                        "1" => true,
                        "0" => false,
                        _ => return None,
                    };
                    Op::Pin(id_of(id)?, on)
                }
                "move" => Op::Move(rest),
                "height" => Op::Height(rest.trim().parse::<f32>().ok().filter(|h| h.is_finite())?.clamp(MIN_H, MAX_H)),
                _ => return None,
            }
        }
    })
}

// The open's show: search cleared and the first row selected by the page; calm (reduceMotion) only when on
fn show_op(items: Vec<Value>, calm: bool) -> Value {
    let mut op = json!({"op": "show", "items": items, "focus": true});
    if calm {
        op["calm"] = true.into();
    }
    op
}

// A copy's id: decimal digits only (no sign, space or hex), within u64
fn id_of(s: &str) -> Option<u64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

// A worker's answer, run on the panel on the UI thread
fn to_clip(f: impl FnOnce(&mut ClipPanel) + Send + 'static) {
    if slint::invoke_from_event_loop(move || with(|a| f(a.clip_mut()))).is_err() {
        crate::log("clipboard panel: a worker's answer came after the event loop ended");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Opened by the cursor near the bottom edge: placed for the 540 px it had, then one copy's 112 px; it ends just under
    // the cursor's line, not 428 px up where the taller list's top was (a 1040 px high work area, a 12 px margin)
    #[test]
    fn by_the_cursor_it_is_placed_by_its_real_height() {
        let (work_h, m) = (1040.0, 12.0);
        let anchor = 1000.0 + 16.0; // the cursor 40 px above the bottom, the gap below it
        let tall = top_at(anchor, 540.0, work_h, m);
        let short = top_at(anchor, 112.0, work_h, m);
        assert_eq!((tall, short), (488.0, 916.0));
        assert_eq!(short + 112.0, work_h - m, "its bottom on the margin, under the cursor");
        // with room below the cursor its top is the anchor, whatever the height
        assert_eq!((top_at(300.0, 112.0, work_h, m), top_at(300.0, 540.0, work_h, m)), (300.0, 300.0));
        // a growing list moves it up only as far as it must, and never past the top margin
        assert_eq!(top_at(anchor, 300.0, work_h, m), 728.0);
        assert_eq!(top_at(anchor, 2000.0, work_h, m), m);
    }

    // Only the page's own messages; a copy's id only as decimal digits, a pin only 1 or 0, a height a finite number
    #[test]
    fn page_ops_take_ids_as_numbers() {
        assert_eq!((page_op("ready"), page_op("keys")), (Some(Op::Ready), Some(Op::Keys)));
        assert_eq!(page_op("paste:123"), Some(Op::Paste(123)));
        assert_eq!(page_op("pin:7:1"), Some(Op::Pin(7, true)));
        assert_eq!(page_op("pin:7:0"), Some(Op::Pin(7, false)));
        assert_eq!(page_op("delete:18446744073709551615"), Some(Op::Delete(u64::MAX)));
        assert_eq!((page_op("clear"), page_op("close")), (Some(Op::Clear), Some(Op::Close)));
        assert_eq!(
            (page_op("move:start"), page_op("move:-4:12"), page_op("move:end")),
            (Some(Op::Move("start")), Some(Op::Move("-4:12")), Some(Op::Move("end")))
        );
        assert_eq!(page_op("height:300"), Some(Op::Height(300.0)));
        assert_eq!((page_op("height:5"), page_op("height:2400")), (Some(Op::Height(MIN_H)), Some(Op::Height(MAX_H))), "about 7 rows at most");
        for bad in [
            "paste:",
            "paste:+1",
            "paste:-1",
            "paste: 1",
            "paste:0x10",
            "paste:1.0",
            "paste:1e3",
            "paste:18446744073709551616",
            "paste:12a",
            "paste:１２",
            "pin:7",
            "pin:7:2",
            "pin:7:true",
            "pin:x:1",
            "delete:",
            "delete:../1",
            "height:NaN",
            "height:inf",
            "height:",
            "open:3",
            "save:{}",
            "Ready",
            "",
            "clear:1",
            "voiceStart",
            "keys:1",
            "focused",
        ] {
            assert_eq!(page_op(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_show_says_calm_only_when_on() {
        let items = vec![json!({"id": "1", "kind": "text", "pinned": false, "text": "a"})];
        assert_eq!(show_op(items.clone(), false), json!({"op": "show", "items": items, "focus": true}));
        assert_eq!(show_op(items.clone(), true), json!({"op": "show", "items": items, "focus": true, "calm": true}));
    }

    // The page's policy is its kind's (T38-style: clip.html's meta, panel.rs every_page_file_is_in_the_exe); no web
    // load, pictures only as data:
    #[test]
    fn the_page_is_private_and_loads_nothing_from_the_web() {
        assert!(PAGE.private && !PAGE.links && PAGE.drops.is_none() && !PAGE.template);
        assert!(PAGE.csp.contains("img-src data:;") && PAGE.csp.contains("connect-src 'none'") && !PAGE.csp.contains("http"));
        assert!((PAGE.files)("clip.html") && !(PAGE.files)("index.html") && !(PAGE.files)("notes.html"));
    }
}
