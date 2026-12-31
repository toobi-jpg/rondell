// The light build's chat panel, native (ui/light/chat.slint), with the type and the methods of the full build's
// (src/answer.rs), so App and the core call either. It lives in its own composition layer, on its own monitor, independent
// of the overlay; its window, header and all, lies over the glass and exists only while the panel is open.
//
// An answer is a page in paths::answers_dir() whatever shows it: the panel reads its data on a worker (load), draws it
// (chat/turns.rs, chat/markdown.rs, chat/view.rs) and takes the pushes of a running turn from there on (stream).
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, VecModel};
use windows::Win32::Foundation::{HWND, RECT};

use crate::{
    app::{post, with, App, Msg, BAR_W, MARGIN, PANEL_RADIUS},
    comp::{Comp, Shape, R},
    core::{
        self,
        answers::{self, db, disk},
        CoreMsg, UiEvent,
    },
    frame::{self, Frame},
    paths,
    pure::{self, Surface},
    qsguard, saveas,
    shell::Shell,
    store,
    streams::Streams,
    win, ChatPast, ChatWindow,
};

#[path = "chat/markdown.rs"]
mod markdown;
#[path = "chat/page.rs"]
pub mod page;
#[path = "chat/picture.rs"]
mod picture;
#[path = "chat/turns.rs"]
mod turns;
#[path = "chat/view.rs"]
mod view;

use turns::Chat;
use view::View;

const MIN_W: f32 = 360.0;
const MIN_BODY_H: f32 = 120.0;
const HEADER_H: f32 = 56.0; // the header, where the prompt bar's text goes on
const PAINT_EVERY: Duration = Duration::from_millis(66); // a streaming answer
const TEXT: f32 = 14.5; // an answer's text at size "m", px
const PAST: usize = 100; // the history shows as many, and as many more with each "Show more"

// The panel is open (also while it waits for an answer): kept here on the UI thread for workers and showIf (the If
// step's and showIf's panel test, the Chat panel step's toggle)
static OPEN: AtomicBool = AtomicBool::new(false);

pub fn panel_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

struct Waiting {
    started: Instant,
    file: Option<PathBuf>,
    loading: bool,
    last_poll: Instant,
}

// A line of the history
struct Past {
    row: ChatPast,
    key: String, // what the search looks in, lowercase
}

pub struct AnswerPanel {
    frame: Frame, // the acrylic layer's monitor and the whole panel's rect
    shell: Option<Shell<ChatWindow>>,
    layer_shown: bool,
    shape: Option<Shape>,
    waiting: Option<Waiting>,
    shown: bool,
    dying: Vec<(Shape, Instant)>,
    width: f32,
    user_h: Option<f32>,                  // a dragged height, logical px
    content: f32,                         // the body's height for all of its content, logical px
    resize_from: Option<(R, (i32, i32))>, // the panel's rect and the cursor at the press
    streams: Streams,
    page: Option<PathBuf>, // the one shown
    loads: u32,            // counts them: only the last one asked for is shown
    chat: Chat,
    view: View,
    can_ask: bool,  // the page has its conversation
    painting: bool, // a paint is due
    past: Vec<Past>,
    past_shown: usize,
    click_outside: bool, // not panel.pinned: once engaged, the foreground leaving closes the panel
    engaged: bool,       // clicked in since it opened (pure::on_foreground)
    header_held: bool,   // the header is pressed: a click or a drag
    link_opened: Option<Instant>,
    details: bool, // panel.view "advanced"
    text: f32,     // panel.textSize, a factor
}

impl AnswerPanel {
    pub fn new(comp: &Comp) -> windows::core::Result<Self> {
        Ok(Self {
            frame: Frame::new(comp.layer()?),
            shell: None,
            layer_shown: false,
            shape: None,
            waiting: None,
            shown: false,
            dying: Vec::new(),
            width: BAR_W,
            user_h: None,
            content: 0.0,
            resize_from: None,
            streams: Streams::default(),
            page: None,
            loads: 0,
            chat: Chat::default(),
            view: View::default(),
            can_ask: false,
            painting: false,
            past: Vec::new(),
            past_shown: PAST,
            click_outside: false, // pinned until the first answer says
            engaged: false,
            header_held: false,
            link_opened: None,
            details: true,
            text: 1.0,
        })
    }

    fn active(&self) -> bool {
        self.shape.is_some() || !self.dying.is_empty()
    }

    pub fn waiting(&self) -> bool {
        self.waiting.is_some()
    }

    fn px(&self, logical: f32) -> f32 {
        self.frame.px(logical)
    }

    fn header_rect(&self) -> R {
        R { h: self.px(HEADER_H), ..self.frame.rect }
    }

    fn ui(&self) -> Option<&ChatWindow> {
        self.shell.as_ref().map(Shell::ui)
    }

    fn hwnd(&self) -> HWND {
        self.shell.as_ref().map_or(HWND::default(), Shell::hwnd)
    }

    fn place(&self) {
        if let Some(s) = &self.shell {
            s.place(self.frame.screen_rect(self.frame.rect));
        }
    }

    // `bar`: the prompt bar the search was sent from, in screen px; `title`: the header's (the conversation's, else "Quick Search");
    // `mode`: panel.mode, "last" (where it was left; nothing kept: as "right"), "right" or "cursor"
    pub fn open(&mut self, comp: &Comp, bar: RECT, title: &str, mode: &str, monitor: &str, light: bool) {
        self.clear(comp);
        let (bx, by) = ((bar.left + bar.right) / 2, (bar.top + bar.bottom) / 2);
        let kept = if mode == "last" { frame::kept("chat") } else { None };
        let (work, scale) = match (&kept, mode) {
            // The nearest monitor: one that's gone falls back to one there is
            (Some(k), _) => win::monitor_at(k.x, k.y),
            (None, "cursor") => win::monitor_at(bx, by),
            _ => win::monitor_by_name(monitor).unwrap_or_else(|| win::monitor_at(bx, by)),
        };
        self.frame.place(work, scale);
        if let Some(k) = &kept {
            self.width = k.w.max(MIN_W); // a hand-edited file never makes it too small to grab
        }
        if !self.layer_shown {
            win::show(self.frame.layer.hwnd, true);
            self.layer_shown = true;
        }

        let m = self.px(MARGIN);
        let (w, h) = (self.frame.fit((self.width, HEADER_H)).0, self.px(HEADER_H));
        // Where the bar was: at the cursor the header opens on its line
        let bar_local = R::new((bar.left - work.left) as f32, (bar.top - work.top) as f32, self.px(BAR_W), (bar.bottom - bar.top) as f32);
        self.frame.rect = match (&kept, mode) {
            (Some(k), _) => self.frame.inside(k.x as f32, k.y as f32, w, h),
            (None, "cursor") => R { x: bar_local.x.min(self.frame.size.0 - m - w).max(m), w, h, ..bar_local },
            _ => R::new(self.frame.size.0 - m - w, m, w, h),
        };

        // It fades in where it stays (no travel from the bar, which fades out meanwhile); a fade is all reduced motion keeps
        let ui = match ChatWindow::new() {
            Ok(ui) => ui,
            Err(e) => return crate::log(&format!("chat window: {e}")),
        };
        let Ok(shape) = comp.shape_on(&self.frame.layer, self.frame.rect, self.px(PANEL_RADIUS), Surface::Panel, self.frame.scale) else { return };
        if light {
            let _ = comp.set_kind(&shape, Surface::LightPanel, 0);
        }
        let _ = comp.opacity(&shape, 1.0, 200, 0);
        self.shape = Some(shape);
        OPEN.store(true, Ordering::Relaxed);

        wire(&ui);
        ui.set_heading(title.into());
        ui.set_pinned(!self.click_outside);
        ui.set_text_size(TEXT * self.text);
        ui.set_turns(ModelRc::from(self.view.turns.clone()));
        let shell = Shell::panel(ui, self.frame.layer.hwnd);
        shell.on_close(|| post(Msg::ClosePanel));
        shell.show(true);
        self.shell = Some(shell);
        self.place();
        later(|a| {
            if let Some(ui) = a.answer_mut().ui() {
                ui.set_shown(true);
            }
        });

        self.waiting = Some(Waiting { started: Instant::now(), file: None, loading: false, last_poll: Instant::now() - Duration::from_secs(1) });
        // A dragged height lasts until a new search, except where the panel opens as it was left
        self.user_h = kept.and_then(|k| k.h).map(|h| h.max(HEADER_H + MIN_BODY_H));
    }

    // The page to show, which the turn may still have to write (tick looks for it). The other values are the full build's page's
    #[allow(clippy::too_many_arguments)]
    pub fn set_file(&mut self, file: &str, view: &str, _theme: &str, size: &str, _font: &str, _favicons: bool, _openui: bool) {
        self.set_text(view, size);
        if let Some(w) = self.waiting.as_mut() {
            w.file = Some(PathBuf::from(file));
        }
    }

    // Settings changed: the text size and the details apply to the open panel too
    pub fn set_look(&mut self, view: &str, size: &str, _font: &str, _favicons: bool, _openui: bool, _calm: bool) {
        self.set_text(view, size);
        self.paint(false);
    }

    fn set_text(&mut self, view: &str, size: &str) {
        self.details = view != "simple";
        self.text = match size {
            "s" => 0.875,
            "l" => 1.125,
            "xl" => 1.25,
            _ => 1.0,
        };
        if let Some(ui) = self.ui() {
            ui.set_text_size(TEXT * self.text);
        }
    }

    // The answer's title, once the "answer" command says it
    pub fn set_title(&mut self, title: &str) {
        if let Some(ui) = self.ui() {
            ui.set_heading(title.into());
        }
    }

    // --- The page ---

    fn is_page(&self, file: &str) -> bool {
        self.shape.is_some() && self.page.as_deref().and_then(Path::file_name).is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(file))
    }

    // Reads a page of the answers folder (it can hold megabytes of pictures) on a worker, then `loaded`
    fn load(&mut self, page: PathBuf) {
        self.loads += 1;
        let load = self.loads;
        core::spawn_job("answer page", move || {
            let history = page.file_name().is_some_and(|n| n.eq_ignore_ascii_case("index.html"));
            let data = if history { page.is_file().then_some(Value::Null) } else { disk::read_page_data(&page) };
            let can_ask = disk::sibling(&page, ".conv.json").is_file();
            let _ = slint::invoke_from_event_loop(move || with(move |a| a.answer_mut().loaded(load, page, data, can_ask)));
        });
    }

    // `data`: the page's; null: the history's own page; None: there's no page (yet)
    fn loaded(&mut self, load: u32, page: PathBuf, data: Option<Value>, can_ask: bool) {
        if load != self.loads || self.shape.is_none() {
            return;
        }
        let Some(data) = data else {
            match self.waiting.as_mut() {
                Some(w) => w.loading = false, // tick looks again
                None => core::send(CoreMsg::Hud { text: "This answer can't be opened".into(), ms: 3000 }),
            }
            return;
        };
        if data.is_null() {
            self.open_history();
            self.ready();
            return;
        }
        let first = self.page.is_none();
        self.chat = Chat::read(&data);
        self.view.pictures.clear();
        let name = page.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // What a running turn pushed so far; a page read as it was before the turn's end has that among them too
        if self.chat.busy().is_some() {
            for v in self.streams.pushed(&name).iter().filter_map(Value::as_array).flatten() {
                self.chat.push(v);
            }
        }
        // (a first answer still being written has its conversation only once it's done)
        self.can_ask = can_ask || self.chat.busy().is_some();
        self.page = Some(page.clone());
        self.paint(false);
        let title = pure::short_title(&self.chat.turns[0].question);
        if let Some(ui) = self.ui() {
            if !first || ui.get_history() {
                ui.set_heading(title.into());
            }
            ui.set_history(false);
            ui.set_draft("".into());
            if self.chat.busy().is_some() {
                ui.invoke_to_end();
            } else {
                ui.invoke_to_top();
            }
        }
        self.ready();
        // The header asks for the conversation's title, if the small model gave it one (a worker reads the history)
        core::emit(UiEvent::PanelTitle { page });
    }

    // There's something to show: the window says how tall it is (Msg::Page "height:"), which opens the panel
    fn ready(&self) {
        if let Some(ui) = self.ui() {
            ui.set_loading(false);
            ui.invoke_focus_composer();
        }
    }

    // --- A running turn ---

    // A push from an answer turn (core::CoreMsg::Stream), kept for a page opened later and passed on to the one shown
    pub fn stream(&mut self, v: Value) {
        let Some(file) = self.streams.push(&v) else { return };
        if !self.is_page(&file) {
            return;
        }
        let back = self.chat.push(&v);
        match v["op"].as_str() {
            Some("alive") => {}
            Some("done" | "error") => self.settle(back),
            _ => self.paint_soon(),
        }
    }

    // A turn is over; `back`: the question of one that was never sent
    fn settle(&mut self, back: Option<String>) {
        if let Some(page) = &self.page {
            self.can_ask = self.can_ask && (self.chat.busy().is_some() || disk::sibling(page, ".conv.json").is_file());
        }
        self.paint(false);
        let Some(s) = &self.shell else { return };
        if let Some(q) = back.filter(|_| s.ui().get_draft().is_empty()) {
            s.ui().set_draft(q.into());
        }
        if s.focused() && !s.ui().get_history() {
            s.ui().invoke_focus_composer();
        }
    }

    fn paint_soon(&mut self) {
        if !std::mem::replace(&mut self.painting, true) {
            Timer::single_shot(PAINT_EVERY, || {
                with(|a| {
                    let p = a.answer_mut();
                    if p.painting {
                        p.paint(true);
                    }
                })
            });
        }
    }

    // `live`: only the turn that runs
    fn paint(&mut self, live: bool) {
        self.painting = false;
        let Some(ui) = self.ui() else { return };
        ui.set_busy(self.chat.busy().is_some());
        ui.set_can_ask(self.can_ask);
        self.view.show(&self.chat, self.details, self.can_ask, live);
        self.read_pictures();
    }

    // Each picture is read once, on a worker of its own
    fn read_pictures(&mut self) {
        for t in &self.chat.turns {
            for (n, m) in t.parts.iter().filter_map(|p| p.media.as_ref()).enumerate() {
                let key = (t.nonce.clone(), n);
                let picture = m["mime"].as_str().is_some_and(|m| m.starts_with("image/"));
                let Some(data) = m["data"].as_str().filter(|_| picture && !self.view.pictures.contains_key(&key)) else { continue };
                self.view.pictures.insert(key.clone(), None);
                let (data, load) = (data.to_string(), self.loads);
                core::spawn_job("answer picture", move || {
                    if let Some(px) = picture::read(&data) {
                        let _ = slint::invoke_from_event_loop(move || with(move |a| a.answer_mut().picture(load, key, px)));
                    }
                });
            }
        }
    }

    fn picture(&mut self, load: u32, key: (String, usize), px: SharedPixelBuffer<Rgba8Pixel>) {
        if load == self.loads && self.shape.is_some() {
            self.view.pictures.insert(key, Some(Image::from_rgba8_premultiplied(px)));
            self.paint(false);
        }
    }

    // A turn pushed lately and hasn't said done or error yet
    pub fn turns_running(&self) -> bool {
        self.streams.running()
    }

    // nonce: the failed turn's; None: the page's running one
    pub fn followup_failed(&mut self, nonce: Option<&str>) {
        let back = self.chat.refuse(nonce.unwrap_or(""), "The follow-up couldn't be sent.");
        self.settle(back);
    }

    // The conversation's title from the history (core "panel-title"), only for the page that's shown
    pub fn panel_title(&mut self, file: &str, title: &str) {
        if !title.trim().is_empty() && self.is_page(file) {
            self.set_title(title);
        }
    }

    // --- What the user does in the window ---

    // A follow-up; `retry`: the nonce of the failed turn it asks again
    fn ask(&mut self, question: &str, retry: &str) {
        let Some((dir, name)) = self.page.as_ref().and_then(|p| Some((p.parent()?.to_path_buf(), p.file_name()?.to_string_lossy().into_owned()))) else {
            return;
        };
        if question.trim().is_empty() || self.chat.busy().is_some() {
            return;
        }
        let nonce = disk::nonce();
        self.chat.ask(question, &nonce, retry);
        let raw = json!({"file": name, "text": question, "nonce": nonce, "retry": retry, "files": []}).to_string();
        core::emit(UiEvent::FollowUp { dir, raw });
        self.paint(false);
        if let Some(ui) = self.ui() {
            if retry.is_empty() {
                ui.set_draft("".into());
            }
            ui.invoke_to_end();
        }
    }

    fn retry(&mut self, turn: usize) {
        if let Some((question, nonce)) = self.chat.turns.get(turn).map(|t| (t.question.clone(), t.nonce.clone())) {
            self.ask(&question, &nonce);
        }
    }

    fn stop(&mut self) {
        let Some(page) = self.page.clone() else { return };
        if let Some(t) = self.chat.turns.iter_mut().rfind(|t| t.pending) {
            t.stopping = true;
            core::emit(UiEvent::QsStop { page, nonce: t.nonce.clone() });
        }
        self.paint(true);
    }

    // Only http and https (the address comes from the model)
    fn open_link(&mut self, url: &str) {
        if let Some(url) = turns::web(url) {
            self.link_opened = Some(Instant::now());
            win::open_external(&url);
        }
    }

    fn copy(&self, text: String) {
        let owner = self.hwnd().0 as isize;
        core::spawn_job("copy", move || {
            if !win::set_clipboard_text(HWND(owner as _), &text, win::CLIPBOARD_WAIT, &|| false) {
                core::send(CoreMsg::Hud { text: "Couldn't copy: the clipboard is busy".into(), ms: 3000 });
            }
        });
    }

    // A generated file's Copy, Save and Open: the bytes the page holds, or the file beside it, by its plain name only
    fn file_act(&self, id: i32, what: &str) {
        let (turn, part) = view::media_at(id);
        let Some(m) = self.chat.turns.get(turn).and_then(|t| t.parts.get(part)).and_then(|p| p.media.clone()) else { return };
        let name = m["name"].as_str().unwrap_or("Generated");
        let made = m["made"].as_str().filter(|n| qsguard::made_name_ok(n));
        if let (Some(made), Some(page)) = (made, &self.page) {
            let path = disk::sibling(page, ".files").join(made);
            match what {
                "save" => saveas::save_file(self.hwnd(), name, path),
                _ => answers::made_act(path, what == "open"),
            }
        } else if let Some(data) = m["data"].as_str() {
            match what {
                "save" => saveas::save(self.hwnd(), name, data),
                "copy" => answers::copy_picture(json!({ "data": data }).to_string()),
                _ => {}
            }
        }
    }

    // --- The history ---

    // The header's History button: the list, or back to the answer
    pub fn history(&mut self) {
        if !self.shown {
            return;
        }
        self.engaged = true;
        if self.ui().is_some_and(ChatWindow::get_history) {
            if let Some(ui) = self.ui().filter(|_| self.page.is_some()) {
                ui.set_history(false);
                ui.invoke_focus_composer();
            }
        } else {
            self.open_history();
        }
    }

    fn open_history(&mut self) {
        self.past.clear();
        self.past_shown = PAST;
        if let Some(ui) = self.ui() {
            ui.set_search("".into());
            ui.set_past(ModelRc::default());
            ui.set_history(true);
        }
        core::spawn_job("answers list", || {
            let lines = db::with(|db| db.entries()).unwrap_or_else(|e| {
                crate::log(&format!("answers: the history can't be read ({e})"));
                Vec::new()
            });
            let _ = slint::invoke_from_event_loop(move || {
                with(move |a| {
                    let p = a.answer_mut();
                    p.past = lines.iter().map(past).collect();
                    p.show_past();
                })
            });
        });
    }

    fn show_past(&self) {
        let Some(ui) = self.ui() else { return };
        let q = ui.get_search().trim().to_lowercase();
        let found: Vec<&Past> = self.past.iter().filter(|p| p.key.contains(&q)).collect();
        let rows: Vec<ChatPast> = found.iter().take(self.past_shown).map(|p| p.row.clone()).collect();
        ui.set_past_more((found.len() - rows.len()) as i32);
        ui.set_past(ModelRc::new(VecModel::from(rows)));
    }

    // Some: one answer; None: all of them
    fn delete(&mut self, file: Option<String>) {
        match &file {
            Some(f) => self.past.retain(|p| p.row.file != f.as_str()),
            None => self.past.clear(),
        }
        self.show_past();
        core::emit(UiEvent::QsDelete { dir: paths::answers_dir(), pages: file.map(|f| vec![f]) });
    }

    // --- The panel's place and size, as the full build's ---

    // From the window (wire): "height:<logical px>", "resize:<start, end or the edges>"
    pub fn page_message(&mut self, comp: &Comp, text: &str) {
        if let Some(h) = text.strip_prefix("height:") {
            if let Ok(h) = h.parse::<f32>() {
                self.content = h;
                self.page_height(comp);
            }
        } else if let Some(r) = text.strip_prefix("resize:") {
            match r {
                "start" => self.resize_from = self.shown.then(|| (self.frame.rect, win::cursor())),
                "end" => {
                    self.resize_from = None;
                    self.remember();
                }
                edges => self.resize(comp, edges),
            }
        }
    }

    fn resize(&mut self, comp: &Comp, edges: &str) {
        let (Some((from, at)), Some(shape)) = (self.resize_from, &self.shape) else { return };
        let now = win::cursor();
        let (dx, dy) = ((now.0 - at.0) as f32 / self.frame.scale, (now.1 - at.1) as f32 / self.frame.scale);
        let r = self.frame.resized(from, edges, dx, dy, (MIN_W, HEADER_H + MIN_BODY_H));
        if edges.contains('b') {
            self.user_h = Some(r.h / self.frame.scale);
        }
        self.width = r.w / self.frame.scale;
        self.frame.rect = r;
        let _ = comp.rect(shape, self.frame.glass(r), 0);
        self.place();
    }

    fn target_rect(&self) -> R {
        let m = self.px(MARGIN);
        let header = self.header_rect();
        // +1: rounding must never cause a scrollbar
        let want = self.user_h.map(|h| self.px(h)).unwrap_or(header.h + self.px(self.content).ceil() + 1.0);
        let room = self.frame.size.1 - m - header.y;
        if want <= room || room >= self.px(360.0) {
            R { h: want.min(room), ..header }
        } else {
            let h = want.min(self.frame.size.1 - 2.0 * m);
            R { y: self.frame.size.1 - m - h, h, ..header }
        }
    }

    fn page_height(&mut self, comp: &Comp) {
        let first = self.waiting.as_ref().is_some_and(|w| w.loading);
        // While dragged its rect is still in the old monitor's terms: the drop sizes it from `content`
        if (!first && !self.shown) || (self.header_held && !first) {
            return;
        }
        let rect = self.target_rect();
        let Some(shape) = self.shape.as_ref().filter(|_| first || rect != self.frame.rect) else { return };
        self.frame.rect = rect;
        // The window can only jump, so the glass jumps with it, except as it first opens: the body shows once it has
        let _ = comp.grow(shape, self.frame.glass(rect), pure::panel_grow_ms(first, true, store::reduced_motion()));
        self.place();
        if first {
            self.waiting = None;
            self.shown = true;
            Timer::single_shot(Duration::from_millis(260), || {
                with(|a| {
                    if let Some(ui) = a.answer_mut().ui() {
                        ui.set_body_shown(true);
                    }
                })
            });
        }
    }

    pub fn close(&mut self, comp: &Comp) {
        let Some(shape) = self.shape.take() else { return };
        // It folds up into its header as it fades; under reduced motion it only fades
        if !store::reduced_motion() {
            let _ = comp.grow(&shape, self.frame.glass(self.header_rect()), 260);
        }
        let _ = comp.opacity(&shape, 0.0, 220, 0);
        self.dying.push((shape, Instant::now() + Duration::from_millis(280)));
        self.forget();
    }

    // No fade: a new search replaces the panel
    fn clear(&mut self, comp: &Comp) {
        for (s, _) in self.dying.drain(..) {
            comp.remove(&s);
        }
        if let Some(s) = self.shape.take() {
            comp.remove(&s);
        }
        self.forget();
    }

    // The window goes with all it showed: a closed panel costs nothing
    fn forget(&mut self) {
        OPEN.store(false, Ordering::Relaxed);
        if let Some(s) = self.shell.take() {
            s.show(false); // gives the keyboard back
        }
        self.loads += 1;
        (self.page, self.chat, self.view, self.past) = (None, Chat::default(), View::default(), Vec::new());
        (self.waiting, self.resize_from, self.link_opened) = (None, None, None);
        (self.shown, self.engaged, self.header_held, self.can_ask, self.painting) = (false, false, false, false, false);
        self.content = 0.0;
    }

    // Not panel.pinned, set with each answer and when the settings change (App::panel_restyle); the header shows the pin
    pub fn set_click_outside(&mut self, on: bool) {
        self.click_outside = on;
        if let Some(ui) = self.ui() {
            ui.set_pinned(!on);
        }
    }

    // RustyFiles' look came, changed or went; `theme`: "light" or "dark"
    pub fn relook(&mut self, comp: &Comp, theme: &str) {
        if let Some(s) = &self.shell {
            s.relook();
        }
        if let Some(s) = &self.shape {
            let _ = comp.set_kind(s, if theme == "light" { Surface::LightPanel } else { Surface::Panel }, 0);
        }
    }

    // The theme changed (App::set_theme)
    pub fn restyle(&self, comp: &Comp) {
        if let Some(s) = &self.shape {
            let _ = comp.restyle(s);
        }
    }

    // The panel's windows: the acrylic layer owns the chat window, which owns the dialogs it opens
    fn owns(&self, h: HWND) -> bool {
        let mine = [self.frame.layer.hwnd, self.hwnd()];
        mine.contains(&h) || mine.contains(&win::root_owner(h))
    }

    // A window became the foreground window (win::watch_foreground): a click outside closes an engaged panel
    pub fn foreground(&mut self, comp: &Comp, h: HWND) {
        let fg = if self.owns(h) {
            pure::Fg::Panel { click: win::mouse_down() }
        } else if win::is_own(h) {
            pure::Fg::Own
        } else {
            pure::Fg::Other
        };
        let state = pure::Outside {
            enabled: self.click_outside,
            open: self.shape.is_some(),
            engaged: self.engaged,
            moving: self.header_held || self.resize_from.is_some(),
            since_link: self.link_opened.map(|t| t.elapsed()),
        };
        match pure::on_foreground(&state, fg) {
            pure::OutsideAct::Keep => {}
            pure::OutsideAct::Engage => self.engaged = true,
            pure::OutsideAct::Disengage => {
                self.engaged = false;
                self.link_opened = None;
            }
            // A follow-up still streaming goes on: the worker writes the page, which stays in History
            pure::OutsideAct::Close => self.close(comp),
        }
    }

    // The header was pressed: a click, or a drag starting (the panel isn't closed while it moves)
    pub fn header_press(&mut self) {
        self.header_held = true;
    }

    // dx / dy: logical px of the window, which may already sit on another monitor than the layer.
    // The header stays inside the work area of the monitor the panel's centre is over.
    pub fn drag(&mut self, comp: &Comp, dx: f32, dy: f32) {
        let (Some(shape), Some(shell)) = (&self.shape, &self.shell) else { return };
        let scale = shell.ui().window().scale_factor();
        let (sx, sy) = (self.frame.origin.0 as f32 + self.frame.rect.x + dx * scale, self.frame.origin.1 as f32 + self.frame.rect.y + dy * scale);
        let hh = self.px(HEADER_H);
        self.frame.drag(comp, shape, sx, sy, hh);
        self.place();
    }

    // Dropped: the acrylic layer goes back to one monitor, the one under the panel's centre, and the panel takes the
    // size it wants there from its logical width and height (a smaller monitor's clamp is not kept for the next one)
    pub fn drag_end(&mut self, comp: &Comp) {
        self.header_released();
        let Some(shape) = &self.shape else { return };
        let Some(screen) = self.frame.release(comp, shape, self.px(HEADER_H)) else {
            if self.shown {
                self.page_height(comp); // a height that came during the drag
            }
            self.remember();
            return;
        };
        let (w, hh) = (self.frame.fit((self.width, HEADER_H)).0, self.px(HEADER_H));
        self.frame.rect = self.frame.inside(screen.left as f32, screen.top as f32, w, hh);
        if self.shown {
            self.frame.rect = self.target_rect();
        }
        if let Some(shape) = &self.shape {
            self.frame.land(comp, shape, PANEL_RADIUS);
        }
        self.place();
        self.remember();
    }

    // Where it was left, for panel.mode "last"; kept in every mode, so switching to "last" later opens it there
    fn remember(&self) {
        if self.shape.is_some() {
            let at = self.frame.screen_rect(self.frame.rect);
            frame::keep("chat", frame::Kept { x: at.left, y: at.top, w: self.width, h: self.user_h });
        }
    }

    // Letting go of the header counts as clicking in the panel. The window takes the focus, so a later click anywhere
    // else, even back in the window that had it, changes the foreground.
    fn header_released(&mut self) {
        self.header_held = false;
        if self.shape.is_none() {
            return;
        }
        self.engaged = true;
        if let Some(s) = self.shell.as_ref().filter(|s| !s.focused()) {
            s.focus();
        }
    }

    // When tick() next has something to do (app.rs runs the ticker no faster than that)
    pub fn wakes(&self, now: Instant) -> Vec<Instant> {
        let mut due: Vec<Instant> = self.dying.iter().map(|(_, t)| *t).collect();
        if !self.active() && self.layer_shown {
            due.push(now);
        }
        if let Some(w) = &self.waiting {
            due.push(pure::next_second(w.started, now));
            if w.file.is_some() && !w.loading {
                due.push(w.last_poll + Duration::from_millis(250));
            }
        }
        due
    }

    pub fn tick(&mut self, comp: &Comp) {
        let now = Instant::now();
        let mut i = 0;
        while i < self.dying.len() {
            if now >= self.dying[i].1 {
                let (s, _) = self.dying.swap_remove(i);
                comp.remove(&s);
            } else {
                i += 1;
            }
        }
        if !self.active() && self.layer_shown {
            win::show(self.frame.layer.hwnd, false);
            self.layer_shown = false;
        }

        let Some(w) = self.waiting.as_mut() else { return };
        let secs = w.started.elapsed().as_secs();
        // The worker writes the page when the turn starts (pending): the panel shows it at once, the answer streams in
        let due = !w.loading && now.duration_since(w.last_poll) >= Duration::from_millis(250);
        let page = w.file.clone().filter(|_| due);
        if page.is_some() {
            (w.loading, w.last_poll) = (true, now);
        }
        if secs >= 1 {
            if let Some(ui) = self.ui() {
                ui.set_secs(format!("{secs} s").into());
            }
        }
        if secs > 120 {
            self.close(comp); // the turn never wrote the page (the core normally says so sooner: cancel-search)
        } else if let Some(page) = page {
            self.load(page);
        }
    }

    // --- What only the full build's page has: a WebView to keep ready, and a mic in its field ---

    pub fn set_keep_ready(&mut self, _on: bool) {}

    pub fn warm(&self) {}

    pub fn voice_state(&mut self, _op: Value) {}

    pub fn voice_op(&mut self, _page: &str, _op: &Value) {}
}

// After the window's callback is over: what it does may close the window
fn later(f: impl FnOnce(&mut App) + 'static) {
    post(Msg::Call(Box::new(f)));
}

fn wire(ui: &ChatWindow) {
    ui.on_close_panel(|| post(Msg::ClosePanel));
    ui.on_toggle_history(|| post(Msg::PanelHistory));
    ui.on_pin(|on| post(Msg::PanelPin(on)));
    ui.on_press(|| post(Msg::HeaderPress));
    ui.on_drag(|dx, dy| post(Msg::HeaderDrag(dx, dy)));
    ui.on_drag_end(|| post(Msg::HeaderDragEnd));
    ui.on_resize(|r| post(Msg::Page(format!("resize:{r}"))));
    ui.on_want(|h| post(Msg::Page(format!("height:{h}"))));
    ui.on_engaged(|| {
        later(|a| {
            let p = a.answer_mut();
            p.engaged = p.shape.is_some();
        })
    });
    ui.on_send(|q| later(move |a| a.answer_mut().ask(&q, "")));
    ui.on_stop(|| later(|a| a.answer_mut().stop()));
    ui.on_retry(|i| later(move |a| a.answer_mut().retry(i as usize)));
    ui.on_link(|url| later(move |a| a.answer_mut().open_link(&url)));
    ui.on_copy(|t| later(move |a| a.answer_mut().copy(t.into())));
    ui.on_copy_answer(|i| {
        later(move |a| {
            let p = a.answer_mut();
            if let Some(t) = p.chat.turns.get(i as usize) {
                p.copy(t.markdown());
            }
        })
    });
    ui.on_act(|id, what| later(move |a| a.answer_mut().file_act(id, &what)));
    ui.on_filter(|_| {
        later(|a| {
            let p = a.answer_mut();
            p.past_shown = PAST;
            p.show_past();
        })
    });
    ui.on_more(|| {
        later(|a| {
            let p = a.answer_mut();
            p.past_shown += PAST;
            p.show_past();
        })
    });
    ui.on_open_past(|file| {
        later(move |a| {
            if qsguard::page_name_ok(&file) {
                a.answer_mut().load(paths::answers_dir().join(file.as_str()));
            }
        })
    });
    ui.on_delete_past(|file| later(move |a| a.answer_mut().delete(Some(file.into()))));
    ui.on_clear_past(|| later(|a| a.answer_mut().delete(None)));
}

// A line of answers.db for the list
fn past(e: &Value) -> Past {
    let s = |k: &str| e[k].as_str().unwrap_or("");
    let title = [s("title"), s("question"), "Explain the selected text"].into_iter().find(|t| !t.is_empty()).unwrap_or("");
    let date = date(s("created"));
    let key = [s("title"), s("summary"), s("question"), s("label"), &date].join(" ").to_lowercase();
    Past { row: ChatPast { file: s("file").into(), title: title.replace(['\r', '\n'], " ").into(), date: date.into() }, key }
}

// "2026-12-31T09:12:00" as "31 Dec 2026"; "" when it isn't one
fn date(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = iso.get(..10).unwrap_or("").split('-');
    let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next().and_then(|m| m.parse::<usize>().ok()), parts.next().and_then(|d| d.parse::<u8>().ok()))
    else {
        return String::new();
    };
    MONTHS.get(m.wrapping_sub(1)).map_or(String::new(), |m| format!("{d} {m} {y}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_history() {
        let p = past(&json!({"file": "a.html", "title": "", "question": "Vad är\nklockan?", "created": "2026-12-03T10:00:00", "label": "Quick Search · Opus"}));
        assert_eq!((p.row.title.as_str(), p.row.date.as_str()), ("Vad är klockan?", "3 Dec 2026"));
        assert!(p.key.contains("opus") && p.key.contains("dec"));
        assert_eq!((date(""), date("2026-13-01")), (String::new(), String::new()));
    }
}
