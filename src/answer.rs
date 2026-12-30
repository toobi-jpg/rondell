// The answer panel lives in its own composition layer, on its own monitor, independent of the overlay.
use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde_json::Value;
use slint::{ComponentHandle, Timer};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::SetWindowRgn,
        UI::WindowsAndMessaging::{WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW},
    },
};

use crate::{
    app::{let_go_foreground, with, Msg, BAR_W, MARGIN, PANEL_RADIUS},
    comp::{Comp, Shape, R},
    core::{self, voice, UiEvent},
    frame::{self, Frame},
    look,
    panel::{Kind, Panel, Recovery},
    pure::{self, Surface},
    qsguard, saveas, store, win, PanelHeader,
};

const MIN_W: f32 = 360.0;
const MIN_BODY_H: f32 = 120.0;
const HEADER_H: f32 = 56.0; // the header, where the prompt bar's text goes on
const WEBVIEW_AFTER: Duration = Duration::from_millis(220); // the bar's 100 ms fade and the header's 200 ms one are over
                                                            // Kept ready: its WebView is made this long after start or the switch, once the start's own work (warm_glass, 3 s) is done
const PARK_AFTER: Duration = Duration::from_secs(5);
const PARK_WARM: Duration = Duration::from_secs(2); // its browser started (Panel::warm) this long before the build
const PARK_AFTER_CLOSE: Duration = Duration::from_millis(300); // the close's 280 ms fold is over

// Kept ready and no WebView to reuse: the browser starts first without waiting (Panel::warm), so the build PARK_WARM later
// blocks this thread like a warmed open (~100 ms), not a cold start (0.25-3 s)
fn park_soon(after: Duration) {
    Timer::single_shot(after, || {
        with(|a| {
            let p = a.answer_mut();
            if p.keep_ready && p.shape.is_none() {
                p.body.warm();
                Timer::single_shot(PARK_WARM, || with(|a| a.answer_mut().park()));
            }
        })
    });
}

pub const BODY: Kind = Kind {
    class: w!("Rondell.Panel"),
    title: w!("Rondell answer"),
    scheme: "qs",
    query: "?panel",
    topmost: true,
    page: Msg::Page,
    close: || Msg::ClosePanel,
    // template.html's own policy
    csp: "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; media-src blob: https:; frame-src https://player.vimeo.com; connect-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'",
    assets: "quicksearch",
    template: true,
    files: |_| true, // served through the template (qsguard::served)
    drops: None,
    links: true,
    minimized: None,
    failed: |a| a.answer_mut().webview_failed(),
    private: true,
    esc_closes: false,
};

// What a turn pushed for one page's running turn (one nonce), kept so a page that opens or reloads mid-stream can
// catch up: consecutive text deltas are joined. Dropped two minutes after the turn ended (the page file is final then),
// or a quarter of an hour after its last push when it never ended (its turn died).
struct Stream {
    nonce: Value,
    ops: Vec<Value>,
    done: Option<Instant>,
    last: Instant,
}

// The panel is open (also while it waits for an answer): kept here on the UI thread for workers and showIf (the If
// step's and showIf's panel test, the Chat panel step's toggle)
static OPEN: AtomicBool = AtomicBool::new(false);

pub fn panel_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

const STREAM_KEPT: Duration = Duration::from_secs(120);
const STREAM_IDLE: Duration = Duration::from_secs(900);

struct Waiting {
    started: Instant,
    file: Option<PathBuf>,
    loading: bool,
    last_poll: Instant,
}

pub struct AnswerPanel {
    frame: Frame, // the acrylic layer's monitor and the whole panel's rect (header + body)
    header: PanelHeader,
    header_hwnd: HWND,
    body: Panel,
    layer_shown: bool,
    shape: Option<Shape>,
    waiting: Option<Waiting>,
    shown: bool,
    min_frac: f32,
    reveal_at: Option<Instant>,
    dying: Vec<(Shape, Instant)>,
    idle_since: Option<Instant>,
    width: f32,
    user_h: Option<f32>, // a dragged height, logical px
    content: f32,        // the page's last height, CSS px
    resize_from: Option<R>,
    streams: HashMap<String, Stream>, // by page name, lowercase
    ready: Option<String>,            // the page that said "stream-ready" (it gets pushes for its file)
    click_outside: bool,              // not panel.pinned: once engaged, the foreground leaving closes the panel
    engaged: bool,                    // clicked in (page, composer, header) since it opened (pure::on_foreground)
    header_held: bool,                // the header is pressed: a click or a drag
    voice: Value,                     // the composer's voice input state ({op: "voice", on, …}; voice::Client::state)
    keep_ready: bool,                 // panel.keepReady: closed, its WebView stays parked for the next open (~90 MB)
}

impl AnswerPanel {
    pub fn new(comp: &Comp, header: PanelHeader, body: Panel) -> windows::core::Result<Self> {
        let layer = comp.layer()?;
        win::set_owner(body.hwnd, layer.hwnd);
        Ok(Self {
            frame: Frame::new(layer),
            header,
            header_hwnd: HWND::default(),
            body,
            layer_shown: false,
            shape: None,
            waiting: None,
            shown: false,
            min_frac: 0.0,
            reveal_at: None,
            dying: Vec::new(),
            idle_since: None,
            width: BAR_W,
            user_h: None,
            content: 0.0,
            resize_from: None,
            streams: HashMap::new(),
            ready: None,
            click_outside: false, // pinned until the first answer says
            engaged: false,
            header_held: false,
            voice: Value::Null,
            keep_ready: false,
        })
    }

    // Called once the header's Slint window exists
    pub fn attach_header(&mut self, h: HWND) {
        self.header_hwnd = h;
        win::set_ex_style(h, WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, Default::default());
        win::transparent_accent(h);
        win::plain_frame(h);
        win::set_owner(h, self.frame.layer.hwnd);
        win::show(h, true);
        self.hide_header();
    }

    // Hidden, the header stays shown with an empty region: Windows sends no WM_PAINT to a hidden window, so Slint (which
    // still counts it as shown) couldn't finish a redraw and its frame throttle would wake the UI thread at the refresh
    // rate. Its busy dots (animation-tick) stop with it, and a keyboard it took (a drag) goes back.
    fn hide_header(&self) {
        win::set_region(self.header_hwnd, &[]);
        self.header.set_loading(false);
        let_go_foreground(self.header_hwnd, HWND::default());
    }

    pub fn active(&self) -> bool {
        self.shape.is_some() || !self.dying.is_empty()
    }

    pub fn waiting(&self) -> bool {
        self.waiting.is_some()
    }

    // A ring holding a pill that shows its answer here is up: WebView2's browser starts meanwhile (Panel::warm)
    pub fn warm(&self) {
        self.body.warm();
    }

    // RustyFiles' look came, changed or went (App::relook): the header, the glass and the open page take it; `theme`: "light"
    // or "dark"
    pub fn relook(&mut self, comp: &Comp, theme: &str) {
        let light = theme == "light";
        look::paint(&self.header);
        self.header.set_light(light);
        self.body.set_theme(theme);
        if let Some(s) = &self.shape {
            let _ = comp.set_kind(s, if light { Surface::LightPanel } else { Surface::Panel }, 0);
        }
        self.body.relook();
        self.body.script(&format!("window.qsTheme && window.qsTheme('{theme}')"));
    }

    // panel.keepReady (App::panel_restyle, at start too): on, the WebView is made and parked soon; off, a parked one goes
    // at once (an open panel's goes as before, a minute after its close)
    pub fn set_keep_ready(&mut self, on: bool) {
        if std::mem::replace(&mut self.keep_ready, on) == on {
            return;
        }
        if on {
            park_soon(PARK_AFTER);
        } else if self.shape.is_none() {
            self.body.drop_webview();
            self.idle_since = None;
        }
    }

    // Closed and still kept ready: the next open loads into this WebView instead of making one
    fn park(&mut self) {
        if self.keep_ready && self.shape.is_none() {
            self.body.park();
        }
    }

    fn px(&self, logical: f32) -> f32 {
        self.frame.px(logical)
    }

    fn header_rect(&self) -> R {
        R { h: self.px(HEADER_H), ..self.frame.rect }
    }

    fn body_rect(&self) -> R {
        let hh = self.px(HEADER_H);
        R { y: self.frame.rect.y + hh, h: (self.frame.rect.h - hh).max(1.0), ..self.frame.rect }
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
        self.ready = None; // a title still coming for the last page mustn't land on this one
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
        let Ok(shape) = comp.shape_on(&self.frame.layer, self.frame.rect, self.px(PANEL_RADIUS), Surface::Panel, self.frame.scale) else { return };
        if light {
            let _ = comp.set_kind(&shape, Surface::LightPanel, 0);
        }
        let _ = comp.opacity(&shape, 1.0, 200, 0);
        self.shape = Some(shape);
        OPEN.store(true, Ordering::Relaxed);

        self.header.set_light(light);
        self.header.set_text(title.into());
        self.header.set_secs("".into());
        self.header.set_loading(true);
        self.header.set_shown(false);
        win::place_slint(self.header_hwnd, &self.frame.screen_rect(self.frame.rect));
        unsafe {
            SetWindowRgn(self.header_hwnd, None, true);
        }
        win::show(self.header_hwnd, true);
        win::raise(self.header_hwnd);
        Timer::single_shot(Duration::ZERO, || with(|a| a.answer_mut().header.set_shown(true)));

        // Start WebView2 while the search runs, already at the panel's width on this monitor. Not at once: creating it
        // blocks this thread ~180 ms, which would freeze the prompt bar's fade and the header's (Slint animates them on
        // this thread). A page that comes sooner creates it then (Panel::load).
        self.body.place(self.frame.screen_rect(R { y: self.frame.rect.y + h, h: self.px(400.0), ..self.frame.rect }));
        Timer::single_shot(WEBVIEW_AFTER, || {
            with(|a| {
                let p = a.answer_mut();
                if p.shape.is_some() {
                    p.body.ensure_webview();
                }
            })
        });
        self.waiting = Some(Waiting { started: Instant::now(), file: None, loading: false, last_poll: Instant::now() });
        self.shown = false;
        self.min_frac = 0.0;
        self.idle_since = None;
        // A dragged height lasts until a new search, except where the panel opens as it was left
        self.user_h = kept.and_then(|k| k.h).map(|h| h.max(HEADER_H + MIN_BODY_H));
        self.resize_from = None;
        self.body.forget_link();
        // With Listen when chat opens on, voice input's model loads meanwhile
        core::emit(UiEvent::Voice(voice::Ask::Opened(Some("chat"))));
    }

    // font: a bundled or installed family's name (fonts::valid); favicons: panel.favicons; openui: panel.openui
    #[allow(clippy::too_many_arguments)]
    pub fn set_file(&mut self, file: &str, view: &str, theme: &str, size: &str, font: &str, favicons: bool, openui: bool) {
        // Filled into the template's attributes: only plain words get there (the font name escaped)
        self.body.set_view(if plain(view) { view } else { "advanced" });
        self.body.set_theme(if plain(theme) { theme } else { "dark" });
        self.body.set_text_size(if plain(size) { size } else { "m" });
        self.body.set_font(font);
        self.body.set_favicons(favicons);
        self.body.set_openui(openui);
        if let Some(w) = self.waiting.as_mut() {
            w.file = Some(PathBuf::from(file));
        }
    }

    // Settings changed: the text size, details, font, source icons and reduced motion (`calm`: settings reduceMotion, the
    // page's html.calm) apply to the open page too (the theme and Intelligent UI, `openui`, wait for the next page)
    pub fn set_look(&mut self, view: &str, size: &str, font: &str, favicons: bool, openui: bool, calm: bool) {
        self.body.set_calm(calm);
        if !plain(view) || !plain(size) {
            return;
        }
        self.body.set_view(view);
        self.body.set_text_size(size);
        self.body.set_font(font);
        self.body.set_favicons(favicons);
        self.body.set_openui(openui);
        if self.shape.is_some() {
            let font = serde_json::to_string(font).unwrap_or_default();
            self.body.script(&format!("window.qsLook && window.qsLook('{view}', '{size}', {font}, {favicons}, {calm})"));
        }
    }

    // The answer's title, once the "answer" command says it
    pub fn set_title(&mut self, title: &str) {
        self.header.set_text(title.into());
    }

    // The header's History button: the history page in the panel, like the page's own History link
    pub fn history(&mut self) {
        if self.shown {
            self.engaged = true;
            self.body.script("location.href = '/index.html?shown'");
        }
    }

    // Messages from the page: "height:<css px>", "minheight:<% of the screen>", "openui:<ms>", "title:<text>", "close"
    pub fn page_message(&mut self, comp: &Comp, text: &str) {
        if let Some(h) = text.strip_prefix("height:") {
            if let Ok(h) = h.trim().parse::<f32>() {
                self.content = h;
                self.page_height(comp, self.content_px());
            }
        } else if let Some(p) = text.strip_prefix("minheight:") {
            self.min_frac = p.trim().parse::<f32>().unwrap_or(0.0) / 100.0;
        } else if let Some(ms) = text.strip_prefix("openui:") {
            // The OpenUI bundle's load time, once per page that renders one
            if let Ok(ms) = ms.trim().parse::<u32>() {
                crate::log(&format!("webview qs: openui bundle {ms} ms"));
            }
        } else if let Some(t) = text.strip_prefix("title:") {
            // Posted once as a page loads, before its "stream-ready": until then no page listens, so the conversation's
            // title (panel_title) lands only after this and a late one for the page before can't
            self.voice_gone();
            self.ready = None;
            self.header.set_text(t.into());
            if self.user_h.is_some() {
                self.body.script("document.documentElement.classList.add('sized')");
            }
        } else if let Some(r) = text.strip_prefix("resize:") {
            self.resize_message(comp, r);
        } else if let Some(q) = text.strip_prefix("followup:") {
            // {"file", "text", "nonce", "retry", "files": [{name, data (base64)}]}, up to 50 MB: read on a worker
            // (answers::follow_up_later), the files written on the turn's
            core::emit(UiEvent::FollowUp { dir: self.body.dir(), raw: q.to_string() });
        } else if let Some(q) = text.strip_prefix("stop:") {
            // The page's Stop: {"file", "nonce"}; the core stops that turn
            let v: Value = serde_json::from_str(q).unwrap_or_default();
            let (Some(name), Some(nonce)) = (v["file"].as_str(), v["nonce"].as_str().filter(|n| nonce_ok(n))) else { return };
            if let Some(page) = self.body.page_path(name) {
                core::emit(UiEvent::QsStop { page, nonce: nonce.to_string() });
            }
        } else if let Some(name) = text.strip_prefix("stream-ready:") {
            // The page is listening: it gets what its running turn pushed so far, then each push as it comes
            self.ready = qsguard::page_name_ok(name).then(|| name.to_string());
            if let Some(s) = self.streams.get(&name.to_lowercase()).filter(|s| !s.ops.is_empty()) {
                let all = Value::Array(s.ops.clone());
                self.body.script(&format!("window.qsStream && window.qsStream({all})"));
            }
            // Whether its composer may listen (never kept or replayed: the state as it is now)
            if self.voice.is_object() {
                self.body.script(&format!("window.qsVoice && window.qsVoice({})", self.voice));
            }
            // The header asks for the conversation's title, if the small model gave it one (a worker reads the history)
            if let Some(page) = self.ready.as_deref().and_then(|n| self.body.page_path(n)) {
                core::emit(UiEvent::PanelTitle { page });
            }
        } else if let Some(d) = text.strip_prefix("delete:") {
            // History page: {"files": [page names]} or {"all": true}; the core checks the folder is the answers folder
            let v: Value = serde_json::from_str(d).unwrap_or_default();
            let names: Vec<&str> = v["files"].as_array().map(|a| a.iter().filter_map(|f| f.as_str()).collect()).unwrap_or_default();
            let names: Vec<String> = names.into_iter().filter(|n| *n != "index.html" && self.body.page_path(n).is_some()).map(String::from).collect();
            let pages = if v["all"].as_bool() == Some(true) { None } else { Some(names) };
            if pages.is_none() {
                // Clear all: what WebView2 holds goes too (history, form data, cache, cookies)
                self.body.forget();
            }
            if pages.as_ref().is_none_or(|n| !n.is_empty()) {
                core::emit(UiEvent::QsDelete { dir: self.body.dir(), pages });
            }
        } else if let Some(f) = text.strip_prefix("save:") {
            // {"name", "data": base64}: a code block, file or image from an answer, saved where the user picks (saveas.rs)
            let v: Value = serde_json::from_str(f).unwrap_or_default();
            if let (Some(name), Some(data)) = (v["name"].as_str(), v["data"].as_str()) {
                saveas::save(self.body.hwnd, name, data);
            }
        } else if let Some(p) = text.strip_prefix("copypic:") {
            core::answers::copy_picture(p.to_string());
        } else if let Some(m) = text.strip_prefix("made:") {
            // {file, name, act}: a generated file beside a page, by plain names only (its folder is never served, N43)
            let v: Value = serde_json::from_str(m).unwrap_or_default();
            let (file, name) = (v["file"].as_str().unwrap_or(""), v["name"].as_str().unwrap_or(""));
            if let Some(page) = self.body.page_path(file).filter(|_| qsguard::made_name_ok(name)) {
                let path = core::answers::disk::sibling(&page, ".files").join(name);
                match v["act"].as_str() {
                    Some("copy") => core::answers::made_act(path, false),
                    Some("open") => core::answers::made_act(path, true),
                    Some("save") => {
                        let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                        saveas::save_file(self.body.hwnd, &format!("Generated.{ext}"), path);
                    }
                    _ => {}
                }
            }
        } else if text.starts_with("voice") {
            // The composer's mic: voiceStart, voiceStop, voiceCancel (for the page listening), voiceDevice:, voiceHold:,
            // voicePrivacy
            if let Some(ask) = voice::ask_of(text, self.ready.clone().map(voice::Owner::Chat)) {
                core::emit(UiEvent::Voice(ask));
            }
        } else if text == "engaged" {
            // A pointer went down in the page: clicked in, even if Windows had activated the panel before
            self.engaged = self.shape.is_some();
        } else if text == "close" {
            self.close(comp);
        }
    }

    fn resize_message(&mut self, comp: &Comp, msg: &str) {
        match msg {
            "start" => self.resize_from = self.shown.then_some(self.frame.rect),
            "end" => {
                self.resize_from = None;
                self.remember();
            }
            _ => {
                let Some((edges, dx, dy)) = frame::edges_of(msg) else { return };
                self.resize(comp, edges, dx, dy);
            }
        }
    }

    // dx / dy: CSS px
    fn resize(&mut self, comp: &Comp, edges: &str, dx: f32, dy: f32) {
        let (Some(from), Some(shape)) = (self.resize_from, &self.shape) else { return };
        let r = self.frame.resized(from, edges, dx, dy, (MIN_W, HEADER_H + MIN_BODY_H));
        if edges.contains('b') {
            if self.user_h.is_none() {
                self.body.script("document.documentElement.classList.add('sized')");
            }
            self.user_h = Some(r.h / self.frame.scale);
        }
        self.width = r.w / self.frame.scale;
        self.frame.rect = r;
        let _ = comp.rect(shape, self.frame.glass(r), 0);
        win::place_slint(self.header_hwnd, &self.frame.screen_rect(self.header_rect()));
        self.body.place(self.frame.screen_rect(self.body_rect()));
    }

    // A push from an answer turn (core::CoreMsg::Stream): {"cmd": "qs-stream", file, nonce, turn, op, ...}. Kept for its
    // page and passed on when that page is the one shown (template's window.qsStream).
    pub fn stream(&mut self, v: Value) {
        if v["cmd"] != "qs-stream" {
            return;
        }
        let Some(file) = v["file"].as_str().filter(|f| qsguard::page_name_ok(f)).map(str::to_string) else { return };
        let now = Instant::now();
        self.streams.retain(|_, s| match s.done {
            Some(t) => now.duration_since(t) < STREAM_KEPT,
            None => now.duration_since(s.last) < STREAM_IDLE,
        });
        let op = v["op"].as_str().unwrap_or("");
        // A follow-up refused because a turn is running (busy) is only for the page: the running turn's ops stay kept
        let refusal = op == "error" && v["busy"].as_bool() == Some(true);
        let key = file.to_lowercase();
        if !(refusal && self.streams.get(&key).is_some_and(|s| s.nonce != v["nonce"])) {
            let s = self.streams.entry(key).or_insert_with(|| Stream { nonce: v["nonce"].clone(), ops: Vec::new(), done: None, last: now });
            if s.nonce != v["nonce"] {
                *s = Stream { nonce: v["nonce"].clone(), ops: Vec::new(), done: None, last: now };
            }
            s.last = now;
            let joined = match s.ops.last_mut() {
                Some(last) if qsguard::joins(last["op"].as_str().unwrap_or(""), last.get("c").is_some(), op, v.get("t").is_some(), v.get("c").is_some()) => {
                    let t = last["t"].as_str().unwrap_or("").to_string() + v["t"].as_str().unwrap_or("");
                    last["t"] = Value::String(t);
                    true
                }
                _ => false,
            };
            // A sources push has every source so far: it takes the place of the one kept before. "alive" only says
            // the turn still runs; a page that opens later needn't hear it.
            let kept = if op == "sources" { s.ops.iter().position(|o| o["op"] == "sources") } else { None };
            if let Some(i) = kept {
                s.ops[i] = v.clone();
            } else if !joined && op != "alive" {
                s.ops.push(v.clone());
            }
            if op == "done" || op == "error" {
                s.done = Some(now);
            }
        }
        if self.shape.is_some() && self.ready.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(&file)) {
            self.body.script(&format!("window.qsStream && window.qsStream({v})"));
        }
    }

    // A turn pushed lately and hasn't said done or error yet
    pub fn turns_running(&self) -> bool {
        self.streams.values().any(|s| s.done.is_none() && s.last.elapsed() < STREAM_IDLE)
    }

    // nonce: the failed turn's; None: the page's running one
    pub fn followup_failed(&mut self, nonce: Option<&str>) {
        let nonce = nonce.filter(|n| nonce_ok(n)).unwrap_or("");
        self.body.script(&format!("window.qsFollowFailed && window.qsFollowFailed('{nonce}')"));
    }

    // The conversation's title from the history (core "panel-title"), only for the page that's listening
    pub fn panel_title(&mut self, file: &str, title: &str) {
        if self.shape.is_some() && !title.trim().is_empty() && self.ready.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(file)) {
            self.header.set_text(title.into());
        }
    }

    // Voice input's state for the composer ({op: "voice", on, hold, listen, device, devices}): the page listening gets it
    // now, a page that opens later at its stream-ready
    pub fn voice_state(&mut self, op: Value) {
        if self.shape.is_some() && self.ready.is_some() {
            self.body.script(&format!("window.qsVoice && window.qsVoice({op})"));
        }
        self.voice = op;
    }

    // What voice input heard for this page (voiceReady, voicePartial, …): only while it's the one shown
    pub fn voice_op(&mut self, page: &str, op: &Value) {
        if self.shape.is_some() && self.ready.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(page)) {
            self.body.script(&format!("window.qsVoice && window.qsVoice({op})"));
        }
    }

    // The page shown is going (closed, replaced, another page): its mic shuts
    fn voice_gone(&self) {
        if let Some(page) = self.ready.clone() {
            core::emit(UiEvent::Voice(voice::Ask::Cancel(voice::Owner::Chat(page))));
        }
    }

    // The page's height in screen px; +1: rounding must never cause a scrollbar
    fn content_px(&self) -> f32 {
        (self.content * self.frame.scale).ceil() + 1.0
    }

    fn target_rect(&self, content: f32) -> R {
        let m = self.px(MARGIN);
        let header = self.header_rect();
        let want = self.user_h.map(|h| self.px(h)).unwrap_or((header.h + content).max(self.frame.size.1 * self.min_frac));
        let room = self.frame.size.1 - m - header.y;
        if want <= room || room >= self.px(360.0) {
            R { h: want.min(room), ..header }
        } else {
            let h = want.min(self.frame.size.1 - 2.0 * m);
            R { y: self.frame.size.1 - m - h, h, ..header }
        }
    }

    fn page_height(&mut self, comp: &Comp, content: f32) {
        let first = self.waiting.as_ref().is_some_and(|w| w.loading);
        // While dragged its rect is still in the old monitor's terms: the drop sizes it from `content`
        if (!first && !self.shown) || (self.header_held && !first) {
            return;
        }
        let Some(shape) = &self.shape else { return };
        let old = self.frame.rect;
        let rect = self.target_rect(content);
        if rect == old && !first {
            return;
        }
        self.frame.rect = rect;
        let resizing = self.resize_from.is_some();
        // Moving (it grows upward when there's no room below): the header and the page window can only jump, so the
        // glass jumps with them instead of gliding apart from them; under reduced motion it never glides
        let moved = rect.y != old.y;
        let _ = comp.grow(shape, self.frame.glass(rect), pure::panel_grow_ms(first, resizing || moved, store::reduced_motion()));
        if moved {
            win::place_slint(self.header_hwnd, &self.frame.screen_rect(self.header_rect()));
        }
        if first {
            // The page fades in once the shape has mostly opened (it's transparent until then)
            self.waiting = None;
            self.shown = true;
            self.header.set_loading(false);
            self.body.place(self.frame.screen_rect(self.body_rect()));
            self.body.show(true);
            win::raise(self.body.hwnd);
            self.reveal_at = Some(Instant::now() + Duration::from_millis(260));
        } else {
            // The page window takes its new size at once, growing too: one that followed the glass later (and later
            // again with each push of a stream) showed the page scrolled inside a window still to grow, then jumping
            // back. While the glass grows, the page uncovers its new bottom on the same 420 ms curve (qs-page.js).
            self.body.place(self.frame.screen_rect(self.body_rect()));
            self.body.reveal(); // a page opened inside the panel (history, another answer)
        }
    }

    pub fn close(&mut self, comp: &Comp) {
        let Some(shape) = self.shape.take() else { return };
        self.voice_gone();
        OPEN.store(false, Ordering::Relaxed);
        self.body.show(false);
        self.hide_header();
        self.header.set_shown(false);
        // It folds up into its header as it fades; under reduced motion it only fades
        if !store::reduced_motion() {
            let _ = comp.grow(&shape, self.frame.glass(self.header_rect()), 260);
        }
        let _ = comp.opacity(&shape, 0.0, 220, 0);
        self.dying.push((shape, Instant::now() + Duration::from_millis(280)));
        self.waiting = None;
        self.shown = false;
        self.reveal_at = None;
        self.resize_from = None;
        self.engaged = false;
        self.header_held = false;
        // WebView2 (~110 MB) is released a minute later unless another answer needs it, or parked when kept ready
        if self.keep_ready {
            Timer::single_shot(PARK_AFTER_CLOSE, || with(|a| a.answer_mut().park()));
        }
        self.idle_since = Some(Instant::now());
        Timer::single_shot(Duration::from_secs(61), || {
            with(|a| {
                let p = a.answer_mut();
                if !p.keep_ready && p.shape.is_none() && p.idle_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(60)) {
                    p.body.drop_webview();
                    p.idle_since = None;
                }
            })
        });
    }

    // Its WebView's process died (BODY.failed): an open panel loads its page again, read from disk, and "?shown" shows it
    // at once when the panel already was (no qsPanelShow comes). The page posts title: and stream-ready: again, which
    // replays a running turn's ops (T28).
    fn webview_failed(&mut self) {
        self.voice_gone();
        self.ready = None;
        let done = self.body.recover(self.shape.is_some(), self.shown.then_some("?shown"));
        // A parked one died: kept ready again
        if self.shape.is_none() {
            park_soon(PARK_AFTER);
        }
        // A page still to come: tick loads it (not after Closed: one failing again would rebuild on every poll)
        if let Some(w) = self.waiting.as_mut().filter(|_| done == Recovery::Dropped) {
            w.loading = false;
        }
    }

    // No fade: a new search replaces the panel
    fn clear(&mut self, comp: &Comp) {
        self.voice_gone();
        for (s, _) in self.dying.drain(..) {
            comp.remove(&s);
        }
        if let Some(s) = self.shape.take() {
            comp.remove(&s);
        }
        OPEN.store(false, Ordering::Relaxed);
        self.body.show(false);
        self.hide_header();
        self.waiting = None;
        self.shown = false;
        self.reveal_at = None;
        self.engaged = false;
        self.header_held = false;
    }

    // Not panel.pinned, set with each answer and when the settings change (App::panel_restyle); the header shows the pin
    pub fn set_click_outside(&mut self, on: bool) {
        self.click_outside = on;
        self.header.set_pinned(!on);
    }

    // The theme changed (App::set_theme)
    pub fn restyle(&self, comp: &Comp) {
        if let Some(s) = &self.shape {
            let _ = comp.restyle(s);
        }
    }

    // The panel's windows: the acrylic layer owns the header and the page window, which hosts WebView2 (its child
    // windows) and owns the dialogs the page opens
    fn owns(&self, h: HWND) -> bool {
        let mine = [self.frame.layer.hwnd, self.header_hwnd, self.body.hwnd];
        mine.contains(&h) || mine.contains(&win::root_owner(h)) || win::is_child(self.body.hwnd, h)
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
            since_link: self.body.link_opened().map(|t| t.elapsed()),
        };
        match pure::on_foreground(&state, fg) {
            pure::OutsideAct::Keep => {}
            pure::OutsideAct::Engage => self.engaged = true,
            pure::OutsideAct::Disengage => {
                self.engaged = false;
                self.body.forget_link();
            }
            // A follow-up still streaming goes on: the worker writes the page, which stays in History
            pure::OutsideAct::Close => self.close(comp),
        }
    }

    // The header was pressed: a click, or a drag starting (the panel isn't closed while it moves)
    pub fn header_press(&mut self) {
        self.header_held = true;
    }

    // dx / dy: logical px of the header window, which may already sit on another monitor than the layer.
    // The header stays inside the work area of the monitor the panel's centre is over.
    pub fn drag(&mut self, comp: &Comp, dx: f32, dy: f32) {
        let Some(shape) = &self.shape else { return };
        let header_scale = self.header.window().scale_factor();
        let (sx, sy) = (self.frame.origin.0 as f32 + self.frame.rect.x + dx * header_scale, self.frame.origin.1 as f32 + self.frame.rect.y + dy * header_scale);
        let hh = self.px(HEADER_H);
        self.frame.drag(comp, shape, sx, sy, hh);
        win::place_slint(self.header_hwnd, &self.frame.screen_rect(self.header_rect()));
        if self.shown {
            self.body.place(self.frame.screen_rect(self.body_rect()));
        }
    }

    // Dropped: the acrylic layer goes back to one monitor, the one under the panel's centre, and the panel takes the
    // size it wants there from its logical width and height (a smaller monitor's clamp is not kept for the next one)
    pub fn drag_end(&mut self, comp: &Comp) {
        self.header_released();
        let Some(shape) = &self.shape else { return };
        let Some(screen) = self.frame.release(comp, shape, self.px(HEADER_H)) else {
            if self.shown {
                self.page_height(comp, self.content_px()); // a height that came during the drag
            }
            self.remember();
            return;
        };
        let (w, hh) = (self.frame.fit((self.width, HEADER_H)).0, self.px(HEADER_H));
        self.frame.rect = self.frame.inside(screen.left as f32, screen.top as f32, w, hh);
        if self.shown {
            self.frame.rect = self.target_rect(self.content_px());
        }
        self.frame.land(comp, shape, PANEL_RADIUS);
        win::place_slint(self.header_hwnd, &self.frame.screen_rect(self.header_rect()));
        if self.shown {
            self.body.place(self.frame.screen_rect(self.body_rect()));
        } else {
            self.body.place(self.frame.screen_rect(R { y: self.frame.rect.y + self.px(HEADER_H), h: self.px(400.0), ..self.frame.rect }));
        }
        self.remember();
    }

    // Where it was left, for panel.mode "last"; kept in every mode, so switching to "last" later opens it there
    fn remember(&self) {
        if self.shape.is_some() {
            let at = self.frame.screen_rect(self.frame.rect);
            frame::keep("chat", frame::Kept { x: at.left, y: at.top, w: self.width, h: self.user_h });
        }
    }

    // Letting go of the header counts as clicking in the panel. The page window takes the focus (the header never does:
    // WS_EX_NOACTIVATE), so a later click anywhere else, even back in the window that had it, changes the foreground.
    fn header_released(&mut self) {
        self.header_held = false;
        if self.shape.is_none() {
            return;
        }
        self.engaged = true;
        if self.shown {
            win::activate(self.body.hwnd);
        }
    }

    // When tick() next has something to do (app.rs runs the ticker no faster than that)
    pub fn wakes(&self, now: Instant) -> Vec<Instant> {
        let mut due: Vec<Instant> = self.dying.iter().map(|(_, t)| *t).collect();
        due.extend(self.reveal_at);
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
        if self.reveal_at.is_some_and(|t| now >= t) {
            self.reveal_at = None;
            self.body.reveal();
        }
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
        if secs >= 1 {
            self.header.set_secs(format!("{secs} s").into());
        }
        if secs > 120 {
            self.close(comp); // the turn never wrote the page (the core normally says so sooner: cancel-search)
            return;
        }
        let Some(w) = self.waiting.as_mut() else { return };
        if w.loading || now.duration_since(w.last_poll) < Duration::from_millis(250) {
            return;
        }
        w.last_poll = now;
        let Some(file) = w.file.clone() else { return };
        // The worker writes the page when the turn starts (pending): the panel shows it at once, the answer streams in.
        // Its data tag sits at the template's end (~34 KB in); what follows it (an answer's images) isn't read here.
        let mut head = Vec::new();
        let read = std::fs::File::open(&file).and_then(|f| f.take(128 * 1024).read_to_end(&mut head));
        if read.is_ok() && String::from_utf8_lossy(&head).contains("id=\"qs-data\"") {
            self.ready = None;
            w.loading = true;
            if !self.body.load(&file) {
                win::open_external(&file.to_string_lossy()); // no WebView2: the browser shows it
                self.close(comp);
            }
        }
    }
}

// The page's nonces: 16 hex digits (template's newNonce); old pages' made-up ones are longer
fn nonce_ok(n: &str) -> bool {
    !n.is_empty() && n.len() <= 40 && n.bytes().all(|b| b.is_ascii_alphanumeric())
}

// A view, theme or text size: a short lowercase word
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_lowercase())
}
