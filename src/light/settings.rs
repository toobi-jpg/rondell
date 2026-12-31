// The light build's Settings window, native (ui/light/settings.slint), with the type and the methods of the full build's
// (src/settings.rs), so App and the core call either. Its pages are rows that pages/ makes and hears back from; the rings'
// page is rings.rs's. Every change is saved at once (save). All of it runs on the UI thread; the window is made at its
// first open and dropped when it closes.
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde_json::{json, Map, Value};
use slint::{
    winit_030::{winit, EventResult, WinitWindowAccessor},
    ComponentHandle, Model, ModelRc, Timer, VecModel,
};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
            FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH,
        },
    },
};

use crate::{
    app::with,
    brand,
    comp::Comp,
    core::{self, keycatch, UiEvent},
    shell::Shell,
    sound, store, win, Ask, PrefCard, PrefRow, Prefs, SettingsWindow,
};

mod pages;
pub mod rings;

use pages::{about, ai, general, keys, media, models, Act, View};

const SIZE: (f32, f32) = (900.0, 640.0);
const MIN: (f32, f32) = (720.0, 480.0);
// open()'s "pill" at a fresh install's start: the start page
pub const WELCOME: &str = ":welcome";

const PRESS: &str = "Press your keys…";

// What the window asks over its page
pub enum Question {
    Model(ai::Draft),
    DropModel { id: String, to: String },
    DropBuiltin(String),
    ClearCopies,
    Import(Value),
    Reset,
    Failed(String),
    Unreadable(String), // the settings file
}

// What a hotkey recording tells
pub enum Heard {
    Held(String),          // the modifiers held so far, "" for none
    Refused(&'static str), // that press can't be a hotkey: why; it goes on
    Key(String),           // "^Space"; it has ended
    End,                   // it ended without one
}

struct Recording {
    catch: keycatch::Catcher,
    mods: Vec<String>, // the last ones told: a pen's or mouse's button comes without them
    tell: Box<dyn FnMut(Heard)>,
}

#[derive(Default)]
pub struct Settings {
    shell: Option<Shell<SettingsWindow>>,
    page: String,
    v: View,
    cards: Rc<VecModel<PrefCard>>,
    question: Option<Question>,
    rows: Rc<VecModel<PrefRow>>,     // the question's
    typed: Option<(String, String)>, // a field's id and text, till the keyboard leaves it
    recording: Option<Recording>,
    catches: u64, // the last key catch's gen
}

// Changes the settings file and the running app with it: SettingsChanged follows, which every part takes its new settings
// from (core/mod.rs), this window too (reload). A file that can't be written is said in the window
pub fn save(f: impl FnOnce(&mut Map<String, Value>)) {
    if let Err(e) = store::update(f) {
        crate::log(&format!("settings save: {e}"));
        with(move |a| a.settings_mut().ask(Question::Failed(e)));
    }
}

// Records a hotkey: `tell` runs on the UI thread, while App may be busy, and last with Key or End. One at a time: a second
// ends the first
pub fn record_key(tell: impl FnMut(Heard) + 'static) {
    with(move |a| a.settings_mut().record(Box::new(tell)));
}

pub fn stop_recording() {
    with(|a| a.settings_mut().stop_record());
}

impl Settings {
    // Once at startup (main.rs), before the event loop runs
    pub fn new(comp: &Comp) -> windows::core::Result<Self> {
        Ok(Self { v: View { no_blur: comp.no_blur().is_some(), ..Default::default() }, ..Default::default() })
    }

    // `pill`: open that pill's editor (a right click in the ring), or WELCOME. false: the window couldn't be made
    pub fn open(&mut self, pill: Option<&str>) -> bool {
        if self.shell.is_none() && !self.make() {
            return false;
        }
        let s = store::snapshot();
        let ring = pill.and_then(|p| ring_of(&s, p));
        if pill == Some(WELCOME) {
            self.go("start");
        } else if let (Some(pill), Some(ring)) = (pill, ring) {
            self.go("rings");
            if let Some(sh) = &self.shell {
                rings::open_pill(sh.ui(), &ring, pill);
            }
        }
        if let Some(sh) = &self.shell {
            sh.raise();
        }
        true
    }

    fn make(&mut self) -> bool {
        store::reload(); // a file fixed or edited since
        let ui = match SettingsWindow::new() {
            Ok(ui) => ui,
            Err(e) => {
                crate::log(&format!("settings window: {e}"));
                return false;
            }
        };
        ui.on_go(|page| with(move |a| a.settings_mut().go(&page)));
        // (a turn later: closing drops the component, which is still calling here)
        ui.on_start_done(|| {
            Timer::single_shot(Duration::ZERO, || {
                with(|a| {
                    a.settings_mut().request_close();
                    if a.settings_mut().shell.is_none() {
                        core::emit(UiEvent::WelcomeRing); // the ring opens, to show what the app is
                    }
                })
            })
        });
        let act = |id: slint::SharedString, act: Act| with(move |a| a.settings_mut().act(&id, act));
        let prefs = ui.global::<Prefs>();
        prefs.on_toggled(move |id, on| act(id, Act::On(on)));
        prefs.on_picked(move |id, i| act(id, Act::Pick(i.max(0) as usize)));
        prefs.on_typing(|id, t| with(move |a| a.settings_mut().typing(&id, &t)));
        prefs.on_typed(move |id, t| act(id, Act::Text(t.into())));
        prefs.on_pressed(move |id, i| act(id, Act::Press(i)));
        self.cards = Rc::default();
        prefs.set_cards(self.cards.clone().into());
        let ask = ui.global::<Ask>();
        ask.on_answer(|yes| with(move |a| a.settings_mut().answer(yes)));
        self.rows = Rc::default();
        ask.set_rows(self.rows.clone().into());
        // Esc alone passes the key catch, for this
        ui.window().on_winit_window_event(|_, e| {
            use winit::{
                event::WindowEvent,
                keyboard::{Key, NamedKey},
            };
            if let WindowEvent::KeyboardInput { event, .. } = e {
                if event.state.is_pressed() && event.logical_key == Key::Named(NamedKey::Escape) {
                    stop_recording();
                }
            }
            EventResult::Propagate
        });
        rings::attach(&ui);
        let shell = Shell::window(ui, &format!("{} settings", brand::NAME), SIZE, MIN);
        shell.on_close(|| Timer::single_shot(Duration::ZERO, || with(|a| a.settings_mut().request_close())));
        self.shell = Some(shell);
        ai::variable_presets();
        self.v.provider = ai::start_provider(&store::snapshot());
        self.go("general");
        core::emit(UiEvent::Builtin(json!({"op": "builtinStatus", "id": 1})));
        if let Some(e) = store::error() {
            self.ask(Question::Unreadable(e));
        }
        true
    }

    pub fn hwnd(&self) -> HWND {
        self.shell.as_ref().map_or(HWND::default(), Shell::hwnd)
    }

    fn go(&mut self, page: &str) {
        self.keep_typed();
        self.stop_record();
        self.page = page.into();
        (self.v.changing, self.v.local_bad) = (false, false);
        // What a page's lists need from a worker
        match page {
            "general" => core::emit(UiEvent::Programs(json!({"id": 1}))),
            "voice" => core::emit(UiEvent::VoiceDevices(json!({"id": 1}))),
            "media" => core::emit(UiEvent::MediaApps(json!({"id": 1, "want": []}))),
            _ => {}
        }
        if let Some(sh) = &self.shell {
            sh.ui().set_page(page.into());
        }
        self.cards.set_vec(Vec::new());
        self.paint();
    }

    // The page and the question as the settings and what the workers told have them now
    fn paint(&self) {
        let Some(sh) = &self.shell else { return };
        let s = store::snapshot();
        if self.page != "rings" {
            sh.ui().set_title_text(pages::title(&self.page, &s).into());
            show_cards(&self.cards, pages::cards(&self.page, &self.v, &s));
        }
        self.paint_question(&s);
    }

    fn act(&mut self, id: &str, act: Act) {
        match &act {
            Act::Text(_) => self.typed = None,
            // A button of the field's own row (Cancel) is instead of what was typed
            Act::Press(_) if self.typed.as_ref().is_some_and(|t| t.0 == id) => self.typed = None,
            _ => self.keep_typed(),
        }
        let s = store::snapshot();
        if id.starts_with('/') {
            if let Some(value) = pages::value_of(&self.v, id, &act) {
                let at = id.to_string();
                if let Some(event) = at.strip_prefix("/sounds/").filter(|_| value == true) {
                    if let Some(p) = sound::pick(event, None) {
                        sound::play(p);
                    }
                }
                if let Some(p) =
                    value.as_str().filter(|_| at == "/media/volumeSound/sound").and_then(|n| sound::pick(n, s["media"]["volumeSound"]["volume"].as_f64()))
                {
                    sound::play(p);
                }
                save(move |s| pages::set(s, &at, value));
            }
        } else if id.starts_with("m:") {
            if let Some(Question::Model(d)) = &mut self.question {
                d.act(&mut self.v, &s, id, &act);
            }
        } else if id == "to" {
            if let (Some(Question::DropModel { id, to }), Act::Pick(i)) = (&mut self.question, &act) {
                *to = others(&s, id).get(*i).map(|m| m.0.clone()).unwrap_or_default();
            }
        } else if id == "key" {
            self.press_record();
        } else if id == "gesture" {
            save(move |s| media::set_gesture(s, &act));
        } else if id == "clips" {
            self.ask(Question::ClearCopies);
        } else if id == "languages" {
            return self.go("general");
        } else {
            match general::act(&self.v, &s, id, &act) {
                general::Do::Save(f) => save(f),
                general::Do::Browse => browse(self.hwnd(), What::Program, |path| {
                    let path = path.to_string_lossy().into_owned();
                    let _ = slint::invoke_from_event_loop(move || save(|s| general::add_app(s, &path)));
                    None
                }),
                general::Do::Nothing if matches!(self.page.as_str(), "about") => about::act(self, id, &act),
                general::Do::Nothing => ai::act(self, id, &act),
            }
        }
        self.paint();
    }

    // A field as it's typed in: the dialog's take it at once, a page's when the keyboard leaves
    fn typing(&mut self, id: &str, text: &str) {
        if id.starts_with("m:") {
            self.act(id, Act::Text(text.into()));
        } else {
            self.typed = Some((id.into(), text.into()));
        }
    }

    fn keep_typed(&mut self) {
        if let Some((id, text)) = self.typed.take() {
            self.act(&id, Act::Text(text));
        }
    }

    // The app ends: what was typed on a page or in the ring editor just before is saved
    pub fn keep_all_typed(&mut self) {
        self.keep_typed();
        rings::commit();
    }

    // --- Questions ---

    fn ask(&mut self, q: Question) {
        self.question = Some(q);
        self.rows.set_vec(Vec::new());
        self.paint();
    }

    fn paint_question(&self, s: &Value) {
        let Some(sh) = &self.shell else { return };
        let ask = sh.ui().global::<Ask>();
        let Some(q) = &self.question else { return ask.set_title("".into()) };
        let (mut ready, mut rows) = (true, Vec::new());
        // title, text, yes, no, whether it takes something away
        let (title, body, yes, no, danger) = match q {
            Question::Model(d) => {
                (ready, rows) = (d.ready(), d.rows(&self.v, s));
                let (title, yes) = if d.is_new() { ("Add a model", "Add") } else { ("Edit model", "Save") };
                (title.to_string(), String::new(), yes, "Cancel", false)
            }
            Question::DropModel { id, to } => {
                let (uses, rest) = (models::uses(s, id), others(s, id));
                let body = match (uses, rest.is_empty()) {
                    (0, _) => "Nothing uses it.",
                    (_, true) => "Your AI pills need another model then.",
                    _ => "",
                };
                if uses > 0 && !rest.is_empty() {
                    let at = rest.iter().position(|m| m.0 == *to);
                    rows.push(pages::list("to", "Its pills use", rest.into_iter().map(|m| m.1).collect(), at, "Choose…"));
                }
                (format!("Remove {}?", model_name(s, id)), body.to_string(), "Remove", "Cancel", true)
            }
            Question::DropBuiltin(id) => {
                let (name, size) = ai::freed(&self.v, id);
                (format!("Remove {name}?"), format!("It frees {size}. You can download it again."), "Remove", "Cancel", true)
            }
            Question::ClearCopies => ("Clear the clipboard history?".into(), "Pinned copies stay.".into(), "Clear", "Cancel", true),
            Question::Import(_) => (
                "Replace all your settings with this file?".into(),
                "Your rings, pills and models are replaced. Pills can run programs, change files and send text to other places, so only use a file you made \
                 yourself: one from someone else can harm this PC. Your keys stay."
                    .into(),
                "Replace everything",
                "Cancel",
                true,
            ),
            Question::Reset => {
                ("Put everything back to how it came?".into(), "Your rings, pills and models go. Your keys stay.".into(), "Reset", "Cancel", true)
            }
            Question::Failed(why) => ("That didn't work".into(), why.clone(), "OK", "", false),
            Question::Unreadable(why) => (
                "Your settings file can't be read".into(),
                format!("{why}\n\nUntil it's fixed, the stock settings run and nothing is saved."),
                "Try again",
                "Close",
                false,
            ),
        };
        ask.set_body(body.into());
        ask.set_yes(yes.into());
        ask.set_no(no.into());
        ask.set_danger(danger);
        ask.set_ready(ready);
        show_rows(&self.rows, rows);
        ask.set_title(title.into());
    }

    fn answer(&mut self, yes: bool) {
        self.typed = None;
        let q = self.question.take();
        if let Some(q) = q.filter(|_| yes) {
            match q {
                Question::Model(d) => save(move |s| models::save(s, d.value())),
                Question::DropModel { id, to } => save(move |s| models::remove(s, &id, &to)),
                Question::DropBuiltin(id) => core::emit(UiEvent::Builtin(json!({"op": "builtinRemove", "id": 1, "model": id}))),
                Question::ClearCopies => core::emit(UiEvent::ClipboardClear(json!({"id": 1}))),
                Question::Import(file) => {
                    if let Err(e) = store::import(about::merged(&store::snapshot(), &file)) {
                        crate::log(&format!("settings import: {e}"));
                        self.question = Some(Question::Failed(e));
                    }
                }
                Question::Reset => save(about::reset),
                Question::Failed(_) => {}
                Question::Unreadable(_) => {
                    store::reload();
                    self.question = store::error().map(Question::Unreadable);
                }
            }
        }
        self.paint();
    }

    // --- Hotkeys ---

    // The hotkey row's button: records one, or ends the recording
    fn press_record(&mut self) {
        if self.recording.is_some() {
            return self.stop_record();
        }
        self.v.recording = Some(PRESS.into());
        self.record(Box::new(|h| with(|a| a.settings_mut().heard(h))));
    }

    fn heard(&mut self, h: Heard) {
        self.v.recording = match h {
            Heard::Held(mods) if mods.is_empty() => Some(PRESS.into()),
            Heard::Held(mods) => Some(mods),
            Heard::Refused(why) => Some(why.into()),
            Heard::Key(k) => {
                let first = self.page == "start";
                save(move |s| general::add_key(s, &k, first));
                None
            }
            Heard::End => None,
        };
        self.paint();
    }

    // A process of its own catches the keys, so that Windows acts on none of them (core::keycatch)
    fn record(&mut self, mut tell: Box<dyn FnMut(Heard)>) {
        self.stop_record();
        self.catches += 1;
        match keycatch::start(self.hwnd().0 as isize, self.catches) {
            Some(catch) => {
                core::hook::pen_catch(catch.gen);
                self.recording = Some(Recording { catch, mods: Vec::new(), tell });
            }
            None => tell(Heard::End),
        }
    }

    fn end_catch(&mut self) -> Option<Box<dyn FnMut(Heard)>> {
        let r = self.recording.take()?;
        core::hook::pen_catch(0);
        r.catch.stop();
        Some(r.tell)
    }

    fn stop_record(&mut self) {
        if let Some(mut tell) = self.end_catch() {
            tell(Heard::End);
        }
    }

    // A line of the key catch, unless a later start or a stop came since
    pub fn key_catch(&mut self, v: &Value) {
        let Some(r) = self.recording.as_mut().filter(|r| v["gen"] == r.catch.gen) else { return };
        if v.get("end").is_some() {
            return self.stop_record();
        }
        if let Some(mods) = v["mods"].as_array() {
            r.mods = mods.iter().filter_map(|m| m.as_str().map(str::to_string)).collect();
        }
        let mods: Vec<&str> = r.mods.iter().map(String::as_str).collect();
        let key = v["pen"].as_str().or(v["key"].as_str()).or((v["bad"] == true).then_some(""));
        match key.map(|k| keys::hotkey(&mods, k)) {
            None if mods.is_empty() => (r.tell)(Heard::Held(String::new())),
            None => (r.tell)(Heard::Held(format!("{} + …", mods.join(" + ")))),
            Some(Err(why)) => (r.tell)(Heard::Refused(why)),
            Some(Ok(k)) => {
                if let Some(mut tell) = self.end_catch() {
                    tell(Heard::Key(k));
                }
            }
        }
    }

    // --- The window ---

    // The core's hook asks whether a click's root window is this one, only during the welcome's practice, which the light
    // build hasn't got
    pub fn is_window(&self, h: HWND) -> bool {
        !h.is_invalid() && h == self.hwnd()
    }

    // Windows raises a framed window itself
    pub fn foreground(&self, _h: HWND) {}

    // Its × or Alt+F4: what was typed is saved first; a save that failed says so, and the window stays for it
    pub fn request_close(&mut self) {
        self.keep_typed();
        if !matches!(self.question, Some(Question::Failed(_))) {
            self.close();
        }
    }

    fn close(&mut self) {
        self.keep_typed();
        self.stop_record();
        self.question = None;
        self.shell = None;
        self.cards = Rc::default();
        self.rows = Rc::default();
        self.v = View { no_blur: self.v.no_blur, ..Default::default() };
    }

    pub fn tick(&mut self) {}

    pub fn wake(&self) -> Option<Instant> {
        None
    }

    pub fn set_mode(&mut self, _settings: &Value) {
        self.relook();
    }

    pub fn relook(&mut self) {
        if let Some(sh) = &self.shell {
            sh.relook();
            self.paint();
        }
    }

    pub fn set_no_blur(&mut self, no_blur: Option<&'static str>) {
        self.v.no_blur = no_blur.is_some();
        self.paint();
    }

    // The settings were saved: here, by the rings' page, the chat panel's pin or the tray
    pub fn reload(&self) {
        if let Some(sh) = &self.shell {
            rings::refresh(sh.ui());
            self.paint();
        }
    }

    // --- The core's answers ---

    // A provider's models (ai::ask_models), or why they can't be had
    pub fn local_models(&mut self, v: &Value) {
        ai::got_models(&mut self.v, v);
        self.paint();
    }

    // builtinStatus: the whole list; builtinProgress: one model's download; voiceDevices: the microphones
    pub fn builtin(&mut self, v: &Value) {
        if self.shell.is_none() {
            return;
        }
        match v["op"].as_str() {
            Some("builtinProgress") => {
                let state = v["phase"].as_str().filter(|p| ["checking", "unpacking"].contains(p)).unwrap_or("downloading");
                if let Some(m) = self.v.builtin["models"].as_array_mut().into_iter().flatten().find(|m| m["id"] == v["model"]) {
                    (m["state"], m["got"], m["total"], m["error"]) = (state.into(), v["got"].clone(), v["total"].clone(), "".into());
                }
            }
            Some("voiceDevices") => self.v.devices = pairs(&v["devices"], "name", "id"),
            _ => {
                if let Some(e) = v["removeError"]["error"].as_str() {
                    self.question = Some(Question::Failed(e.into()));
                }
                self.v.builtin = v.clone();
            }
        }
        self.paint();
    }

    pub fn forward(&mut self, v: &Value) {
        match v["op"].as_str() {
            Some("programs") => self.v.programs = pairs(&v["open"], "name", "exe"),
            Some("mediaApps") => self.v.sounding = pairs(&v["apps"], "name", "exe"),
            _ => return,
        }
        self.paint();
    }

    // The work area and scale of the window's monitor, where place_open's ring opens; without a window the cursor's
    pub fn monitor(&self) -> (RECT, f32) {
        match self.hwnd() {
            h if h.is_invalid() => win::cursor_monitor(),
            h => win::window_monitor(h),
        }
    }

    // Out of the way of a copy of the screen (Try it's Screenshot)
    pub fn cloak(&self, on: bool) {
        if !self.hwnd().is_invalid() {
            win::cloak(self.hwnd(), on);
        }
    }

    // What only the full build's page asks for: its practice, its previews and tries, the builder, file search, the chats'
    // import, a recording
    pub fn practiced(&self, _pill: &Value, _prompt: bool) {}
    pub fn practice_ring(&self, _ring: &str, _gesture: bool) {}
    pub fn practice_tap(&self, _pill: &Value) {}
    pub fn practice_nav(&self, _ring: &str, _back: bool) {}
    pub fn pill_tried(&self, _v: &Value) {}
    pub fn prompt_bar(&self, _id: &str, _sent: Option<&str>, _back: bool) {}
    pub fn ring_placed(&self, _id: &str, _spot: Option<(f64, f64)>) {}
    pub fn agent_built(&self, _v: &Value) {}
    pub fn files(&self, _v: &Value) {}
    pub fn chats(&self, _v: &Value) {}
    pub fn actions_recorded(&mut self, _v: &Value) {}
    pub fn minimized(&self, _on: bool) {}
    pub fn page_message(&mut self, _text: &str) {}
}

// The ring a pill is in
fn ring_of(s: &Value, pill: &str) -> Option<String> {
    let has = |r: &&Value| r["pills"].as_array().into_iter().flatten().any(|p| p["id"] == pill);
    s["rings"].as_array()?.iter().find(has)?["id"].as_str().map(str::to_string)
}

fn model_name(s: &Value, id: &str) -> String {
    s["models"].as_array().into_iter().flatten().find(|m| m["id"] == id).and_then(|m| m["name"].as_str()).unwrap_or("this model").into()
}

// The models but one: (id, name)
fn others(s: &Value, id: &str) -> Vec<(String, String)> {
    pairs(&s["models"], "id", "name").into_iter().filter(|m| m.0 != id).collect()
}

fn pairs(list: &Value, a: &str, b: &str) -> Vec<(String, String)> {
    list.as_array().into_iter().flatten().filter_map(|v| Some((v[a].as_str()?.to_string(), v[b].as_str()?.to_string()))).collect()
}

// --- Rows on screen. Only what changed is set, so a field that's typed in, an open dropdown and a switch's slide stay ---

fn same_list(a: &ModelRc<slint::SharedString>, b: &ModelRc<slint::SharedString>) -> bool {
    a.row_count() == b.row_count() && a.iter().eq(b.iter())
}

fn show_rows(shown: &dyn Model<Data = PrefRow>, new: Vec<PrefRow>) -> bool {
    let alike = shown.row_count() == new.len() && new.iter().enumerate().all(|(i, b)| shown.row_data(i).is_some_and(|a| a.id == b.id && a.kind == b.kind));
    if !alike {
        match shown.as_any().downcast_ref::<VecModel<PrefRow>>() {
            Some(m) => m.set_vec(new),
            None => return false,
        }
        return true;
    }
    for (i, mut row) in new.into_iter().enumerate() {
        let Some(old) = shown.row_data(i) else { continue };
        if same_list(&old.options, &row.options) {
            row.options = old.options.clone();
        }
        if same_list(&old.buttons, &row.buttons) {
            row.buttons = old.buttons.clone();
        }
        if old != row {
            shown.set_row_data(i, row);
        }
    }
    true
}

fn show_cards(shown: &VecModel<PrefCard>, new: Vec<PrefCard>) {
    if shown.row_count() != new.len() {
        return shown.set_vec(new);
    }
    for (i, card) in new.into_iter().enumerate() {
        let old = shown.row_data(i).filter(|o| o.title == card.title);
        if !old.is_some_and(|o| show_rows(&o.rows, card.rows.iter().collect())) {
            shown.set_row_data(i, card);
        }
    }
}

// --- Windows' file dialogs ---

#[derive(Clone, Copy, PartialEq)]
pub enum What {
    Program,
    Settings,
    SaveSettings,
}

// The dialog and then `then` on a thread of its own; what `then` returns is asked in the window. One at a time: a second
// does nothing
pub fn browse(owner: HWND, what: What, then: impl FnOnce(&Path) -> Option<Question> + Send + 'static) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let owner = owner.0 as isize;
    let started = core::spawn_job("settings dialog", move || {
        let path = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let path = dialog(HWND(owner as _), what);
            if com {
                CoUninitialize();
            }
            path
        };
        OPEN.store(false, Ordering::Release);
        if let Some(q) = path.and_then(|p| then(&p)) {
            let _ = slint::invoke_from_event_loop(move || with(|a| a.settings_mut().ask(q)));
        }
    });
    if !started {
        OPEN.store(false, Ordering::Release);
    }
}

unsafe fn dialog(owner: HWND, what: What) -> Option<PathBuf> {
    let d: IFileDialog = if what == What::SaveSettings {
        let s: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        s.cast().ok()?
    } else {
        let o: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        o.cast().ok()?
    };
    let types = |name: PCWSTR, spec: PCWSTR| unsafe { d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: name, pszSpec: spec }]) };
    let mut options = d.GetOptions().ok()? | FOS_FORCEFILESYSTEM;
    match what {
        What::Program => {
            types(w!("Programs (*.exe)"), w!("*.exe")).ok()?;
            options |= FOS_FILEMUSTEXIST;
        }
        What::Settings => {
            types(w!("Settings (*.json)"), w!("*.json")).ok()?;
            options |= FOS_FILEMUSTEXIST;
        }
        What::SaveSettings => {
            types(w!("Settings (*.json)"), w!("*.json")).ok()?;
            d.SetDefaultExtension(w!("json")).ok()?;
            d.SetFileName(&HSTRING::from(format!("{} settings.json", brand::NAME))).ok()?;
            options |= FOS_OVERWRITEPROMPT;
        }
    }
    d.SetOptions(options).ok()?;
    d.Show(Some(owner)).ok()?;
    let name = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let path = name.to_string().ok();
    CoTaskMemFree(Some(name.0 as _));
    path.map(PathBuf::from)
}
