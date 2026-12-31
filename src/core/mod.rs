// The core: presses, rings, pills and their workers. Its state lives on the UI thread next to App and is driven by
// UiEvents (from App) and CoreMsgs (from workers, the hook thread, the store); blocking work runs on worker threads
// (spawn_job) that report back with send(). Contract for the modules below: docs/architecture.md.
pub mod actions;
pub mod answers;
pub mod antigravity;
pub mod bookmarks;
mod brightness;
pub mod builtin;
pub mod capture;
pub mod clipboard;
mod dial;
pub mod engine;
#[cfg_attr(not(feature = "full"), path = "files/light.rs")]
pub mod files;
mod gesture;
pub mod hook;
pub mod jev;
pub mod keycatch;
pub mod keys;
#[cfg_attr(not(feature = "full"), path = "launcher/light.rs")]
pub mod launcher;
pub mod media;
pub mod pattern;
#[cfg(test)]
mod pointer_probe;
pub mod provider;
mod radio;
pub mod rings;
pub mod route;
pub(crate) mod screen;
pub mod site;
mod system;
pub mod tray;
mod types;
pub mod voice;

use std::{
    cell::RefCell,
    collections::HashMap,
    panic::{catch_unwind, AssertUnwindSafe},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

pub use keys::sc_label;
#[cfg(not(feature = "full"))]
pub use keys::send_label;
pub use system::light_theme;
pub use types::{new_bar, BarId, CancelToken, Practice, Press, PressId, RunId, StepCtx, TraceEntry, Under};

use crate::{
    app::{post, App, Msg},
    icons, store,
};

// What the UI did that the core decides about (fields as data: free text can't shift them)
pub enum UiEvent {
    Choose { pill: String },      // a pill clicked in a ring left open (tap ring)
    Dials { pills: Vec<String> }, // a ring opened with these dials: each reads its level (turned by 0)
    EditPill { pill: String },    // right click on a ring pill: its editor in Settings
    ClipPin { id: String },       // right click on a pill of clipboard history's ring: its copy pinned or unpinned (Core::clip_pin)
    // A held ring's folder pill opens its sub ring (the hover rested on it, or it was dragged past), or a sub ring's centre
    // goes back to the ring it came from (back): that ring replaces it, centred at `at` (the overlay's px), still held
    SubRing { ring: String, at: (f32, f32), back: bool },
    // A sub ring's way back released on or clicked with nothing held: that ring opens again at `at`, for clicking
    RingBack { ring: String, at: (f32, f32) },
    // a ring pill opened its prompt bar (the bar keeps the ring's press); mic: it takes voice input (not Find files'
    // bar, App::mic_on)
    BarOpened { bar: BarId, mic: bool },
    Cancel { bar: BarId }, // the prompt bar closed without sending
    StopRuns,              // the busy status pill's ×: every run stops (as Esc: HookEvent::RunEsc)
    // cont: the bar's option continues that recent conversation (its page's name), for the pill's chat panel Ask AI
    Prompt { pill: String, bar: BarId, text: String, files: Vec<PathBuf>, cont: Option<String> },
    // A bar whose pill follows up recent answers: its text paused (seq 1, 2, …: the "continue" reply names it), or it
    // just opened (seq 0: the models it needs get ready)
    Draft { pill: String, bar: BarId, seq: u64, text: String },
    JevGo,                                  // Enter on Jev's answer in the bar: the rest of the pill runs
    FilesAnswer { ask: u64, send: bool },   // Send / Cancel on the status pill's "Send 3 files to Anthropic?"
    Focus(isize),                           // one of our windows (prompt bar, Settings) wants the foreground
    FollowUp { dir: PathBuf, raw: String }, // the page's followup: as it came (read on a worker: answers::follow_up_later)
    QsStop { page: PathBuf, nonce: String },
    QsDelete { dir: PathBuf, pages: Option<Vec<String>> }, // None: all of them
    PanelTitle { page: PathBuf },                          // a page in the panel listens: the header gets its conversation's title (answers::panel_title)
    AgentBuild(Value),                                     // the Settings page's request: {id, preset, system, message, schema, timeout}
    // the welcome window's Try it is on (Some: its canned answers by pill id): a press over our own windows runs the
    // stock rings, mimicked (N93). On again as each of its beats starts
    Practice(Option<Value>),
    Welcome(bool),       // the welcome window is open: no ring opens, no pill runs, but a practice press (pure::welcome_blocks)
    WelcomeRing,         // a first run's Finish closed it: the user's own ring for nothing selected opens (Core::welcome_ring)
    PillTry(Value),      // {id, pill, sample, prompt?, timeout?}
    PromptBar(Value),    // Run on a {prompt} pill: {id, hint, label}; the prompt bar asks for its text (App's "try-bar")
    LocalModels(Value),  // {id, provider}: the local server's or a compatible provider's models, for Settings
    ModelMakes(Value),   // {id, models}: what each preset makes, for the editor (engine::generate)
    Antigravity,         // Settings asks whether the Antigravity CLI is there and signed in (antigravity)
    Builtin(Value),      // Settings' built-in models: builtinStatus, builtinDownload, builtinCancel, builtinRemove
    VoiceDevices(Value), // Settings' voice input: {id}; the microphones (voiceDevices)
    Voice(voice::Ask),   // a page's or bar's mic (start, stop, cancel, its menu), or one of them opened (preload)
    Files(Value),        // Settings' file search: filesStatus, filesPause, filesDelete, filesWhy
    MediaApps(Value),    // Settings' music player picker: {id, want}; the apps with sound now, the wanted ones' icons (mediaApps)
    AudioOutputs(Value), // a media step's output picker: {id}; the active sound outputs (audioOutputs)
    Programs(Value),     // Window's App and Run's program pickers: {id}; the apps open now and the installed ones (programs)
    ProgramIcon(Value),  // an Auto-icon Run pill in Settings: {id: its program}; the program's icon (programIcon)
    Fonts(Value),        // Chat panel's font picker: {id}; the bundled and installed font families (fonts)
    Diagnostics(Value),  // About's Copy diagnostics: {id}; diag::report's text (diagnostics)
    Bookmarks(Value),    // a Show bookmarks step's pickers: {op: bookmarks, id} the browsers' folders; {op: bookmarkCopy, id, browser, folder}
    BookmarkSearch { ring: String, typed: bookmarks::ring::Typed }, // a ring of bookmarks' Search field: opened, typed in, Enter, Escape
    ClipboardClear(Value), // Clipboard history's Clear history: {id} → clipboardClear {cleared}
    ChatsImport(Value),  // Settings → Backup's Import chats: {path} → chatsImported (answers::import)
    ActionsRecord(Value), // a Record and replay step's Record: {pill, step (its path in the pill), moves, sample} → actionsRecorded
    FindFiles { bar: BarId, seq: u64, query: Option<String>, typed: bool }, // the Find files bar's text (None: it just opened, so its selection); typed: edited, not only that selection
    OpenFile { path: PathBuf, reveal: bool },                               // a Find files result picked: opened, or shown in its folder
    CopyPath { path: PathBuf },                                             // a Find files result's path to the clipboard
    Launch { id: String, reveal: bool },                                    // a Find files app or settings row picked (the launcher's id); reveal: Ctrl+Enter
    // A Find files row's actions list (Ctrl+K, right click) on the path App resolved; answered as `row-act` (rowacts.rs)
    OpenWith { path: PathBuf },                  // Windows' app picker for it (not for a program: rowacts::row_acts)
    CopyFile { path: PathBuf },                  // the file to the clipboard, as Explorer's Copy
    RenameFile { path: PathBuf, name: String },  // a new name in its folder, never over another file
    DeleteFile { path: PathBuf },                // to the Recycle Bin at once, never for good
    RestoreFile,                                 // Ctrl+Z in the bar: the last one deleted this session goes back
    FileMenu { path: PathBuf, at: (i32, i32) },  // Windows' context menu for it at a screen point (px), in a helper process
    FilesSettings,                               // the Find files bar's "Open Settings" (file search off, search by meaning not installed)
    AskGone { ask: u64 },                        // an Ask me step's ring closed without a pick (Escape, a click elsewhere, another ring)
    AskTyped { ask: u64, text: Option<String> }, // an Input step's Type it bar: what was sent, or None (closed without)
    Exit,                                        // the app is ending (App::quit)
}

// What reaches the core from other threads and from the store; Send, so workers can send() it
pub enum CoreMsg {
    SettingsChanged { by_page: bool },     // the store wrote the file (by_page: the Settings page's own save)
    ShowSettings { pill: Option<String> }, // a second launch, the tray
    Launch(crate::pure::Launch),           // rondell.exe --ring / --pill / --link (main.rs): that ring or pill by name (Core::launch)
    ShowAnswers { last: bool },            // the tray's History (false) / Last answer (true); the Chat panel step calls answers::show_* itself
    Hook(hook::HookEvent),
    Captured(capture::Captured),                                              // capture.rs: how a press's copy went
    Abbrev { pill: String, hold: u32, press: Press }, // an abbreviation passed its checks and was erased (hook.rs abbrev): its pill runs, nothing selected; the keys held since wait for its paste or end (hook::abbrev_ends)
    FolderRing { ring: String, press: Press },        // a ring step (or a Jev flow's ring end): that ring opens for clicking, with the step's press
    BookmarkRing { pill: String, press: Press, read: bookmarks::ring::Read }, // a Show bookmarks step's folder: its ring opens for clicking
    // A ring of bookmarks read for a sub ring (at: where, held) or a folder clicked (None), asked while ring `gen` was the core's
    Bookmarks { ring: String, gen: u64, at: Option<(f32, f32)>, read: Result<bookmarks::ring::Read, bookmarks::ring::Miss> },
    BookmarkHits { ring: String, n: u64, hits: Option<Vec<bookmarks::ring::Hit>> }, // what a ring's Search finds (read n; None: it failed)
    ClipChanged, // the host window's WM_CLIPBOARDUPDATE while clipboard history listens (clipboard::changed)
    ClipRing { pill: String, press: Press, read: clipboard::ring::Read }, // a Clipboard history step's copies: their ring opens for clicking
    ClipPanel { press: Press }, // a Clipboard history step with show "panel": the clipboard panel opens (clip_panel.rs)
    ClipAdded,   // the listener kept a copy, or Settings cleared them: an open clipboard panel lists the copies again
    // Clipboard history's ring read for a held ring's sub ring at `at`, asked while ring `gen` was the core's
    Clips { ring: String, gen: u64, at: (f32, f32), read: Result<clipboard::ring::Read, clipboard::ring::Miss> },
    Ask(Value),     // an Ask me step's choices: its "ring" command, opened for clicking (Core::open_ask_ring)
    Command(Value), // a worker drives the UI with a JSON command (App::command)
    Stream(Value),  // an answer turn's push op for its page (answers → AnswerPanel::stream)
    Hud { text: String, ms: u64 },
    Volume(media::Volume),                          // a volume change as done (the wheel, the media step): its level, whose and its icon
    Brightness(i32),                                // the brightness wheel's change as done: the screen's new level, a percent
    DialLevel { pill: String, level: Option<f64> }, // a dial's lane ran (core/dial.rs): the level it gave, 0-100
    // A Find files row's thumbnail or icon (files::thumbs) for the list `gen` names: premultiplied RGBA, thumb: fills the tile
    FindIcon { gen: i32, path: PathBuf, pixels: slint::SharedPixelBuffer<slint::Rgba8Pixel>, thumb: bool },
    FindPreview { bar: BarId, seq: u64, look: files::preview::Look }, // the picked row's preview (files::preview), for that bar and pick
    Reply(Value),                                                     // a reply for the Settings page (pillTried, agentBuilt, localModels, builtin…)
    RunDone { run: RunId, error: Option<String> },
    Voice { gen: u64, said: Option<voice::Said> }, // voice input's helper `gen` said a line (None: it ended)
    VoiceState(voice::Avail),                      // whether voice input may run now, its language and microphones (voice::Client::refresh)
    VoiceTick,                                     // a running helper's unload check
    JobFailed { name: String, error: String },     // a worker panicked (spawn_job)
    ReleaseStuck,                                  // a recording ended: Core::release_stuck
    Look(Arc<crate::look::Look>),                  // RustyFiles' look changed (look.rs)
}

struct Run {
    bar: Option<BarId>,
    cancel: CancelToken,
    late: bool, // it got its busy pill late (App::busy_late): that pill goes with it
    hold: u32,  // an abbreviation's: the user's keys held since its match wait for its paste or end (hook::abbrev_ends; 0: none)
}

// A pill waiting for Send on its files question (engine::files_question); a newer question replaces it
struct Asking {
    id: u64,
    pill: Value,
    press: Press,
    at: Instant,
}

// How long the status pill asks; then it's gone, which is Cancel
const ASK_WAIT: Duration = Duration::from_secs(10);
// A run still going this long gets the busy pill with its × (App::busy_late), so Esc and the × reach one started without
// a ring (its hotkey, a tap, a gesture) as they reach a pill chosen in a ring (which has had it from the start)
const BUSY_LATE: Duration = Duration::from_millis(700);
// After startup's own work: the ring pills' shadow devices are made then (App::warm_glass), not on the first ring
const WARM_GLASS: Duration = Duration::from_secs(3);

// Settings opened at its File search card (its focus; pill ids have no colon)
const SETTINGS_FILES: &str = ":files";

pub struct Core {
    settings: Arc<Value>,
    runs: HashMap<RunId, Run>,
    next_id: u64,
    ring_press: Option<Press>,         // the press the ring on screen belongs to
    bar_press: Option<(BarId, Press)>, // the prompt bar and its press
    bar_cont: Option<(BarId, String)>, // that bar's prompt continues this conversation (its page): for the run it starts
    asking: Option<Asking>,
    paused: bool,
    presses: hook::Presses, // the ring press on its way, pill hotkeys copying, the ring on screen
    voice: voice::Client,
    practice: Option<Arc<Practice>>, // UiEvent::Practice while it lasts; a press over our own windows takes it as it starts (practice_for)
    welcome: bool,                   // UiEvent::Welcome: the welcome window is open
    bookmarks: bookmarks::ring::Live, // the rings of bookmarks and pages the ring on screen holds, by id
    clips: clipboard::ring::Live,    // clipboard history's ring on screen: its copies and pages, by id
    snippet_hold: u32,               // CoreMsg::Abbrev's hold while its pill starts: the run that starts takes it (spawn_run)
    clip_wait: Option<crate::pure::ClipWait>, // a press opening the clipboard panel, till it shows (Core::clip_arm)
}

thread_local! {
    static CORE: RefCell<Option<Core>> = const { RefCell::new(None) };
}

pub fn install(core: Core) {
    CORE.with(|c| *c.borrow_mut() = Some(core));
}

// Exit, after the event loop (main.rs): taken out, so it's dropped while every thread still runs
pub fn uninstall() -> Option<Core> {
    CORE.with(|c| c.borrow_mut().take())
}

// Runs `f` on the core (UI thread). App calls it from its own handlers, so the core can act on App directly; nothing
// re-enters, because everything else arrives through the queue (app::post).
pub fn with(f: impl FnOnce(&mut Core)) {
    CORE.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            if let Some(c) = c.as_mut() {
                f(c);
            }
        }
    });
}

// A pill is running (App keeps a busy status pill meanwhile); true while the core is busy, so it's not taken for done
pub fn running() -> bool {
    CORE.with(|c| c.try_borrow().map(|c| c.as_ref().is_some_and(|c| !c.runs.is_empty())).unwrap_or(true))
}

// From App (UI thread): handled once App's current message is done
pub fn emit(ev: UiEvent) {
    post(Msg::Event(ev));
}

// From any thread
pub fn send(m: CoreMsg) {
    if slint::invoke_from_event_loop(move || post(Msg::Core(m))).is_err() {
        crate::log("core: a message arrived after the event loop ended");
    }
}

// The welcome practice's rings: the stock ones by id, in this order (those the defaults have)
const PRACTICE_RINGS: [&str; 4] = ["text", "ai", "nothing", "programs"];

// The welcome practice's settings: the user's, with copies of the stock practice rings in place of theirs (no Find files:
// it needs the built-in models) and the stock rules to those rings, so a press picks text or nothing as for real; the
// hotkeys, the gesture and the looks stay the user's, but no gesture is the stock one (the circle beat). Never saved.
fn practice_settings(base: &Value, defaults: &Value) -> Value {
    let stock = defaults["rings"].as_array().map_or(&[][..], Vec::as_slice);
    let rings: Vec<Value> = PRACTICE_RINGS
        .iter()
        .filter_map(|id| stock.iter().find(|r| r["id"] == *id))
        .map(|r| {
            let mut r = r.clone();
            if let Some(pills) = r["pills"].as_array_mut() {
                pills.retain(|p| p["id"] != "empty_files");
            }
            r
        })
        .collect();
    let rules = defaults["rules"].as_array().into_iter().flatten().filter(|r| PRACTICE_RINGS.iter().any(|id| r["ring"] == *id));
    let mut v = base.clone();
    v["rings"] = rings.into();
    v["rules"] = rules.cloned().collect::<Vec<_>>().into();
    if !gesture::is_set(&base["gesture"]) {
        v["gesture"] = defaults["gesture"].clone();
    }
    v
}

// The practice's settings over the user's: on the defaults as a fresh install loads them
fn practice_over(base: &Value) -> Arc<Value> {
    let d = store::defaults();
    Arc::new(practice_settings(base, &store::prepare((*d).clone(), &d)))
}

// The practice a press gets as it starts: only one whose target is our own window (`own`: the welcome window, its bar);
// a press in another app gets none (while the welcome is open it then starts nothing: pure::welcome_blocks)
fn practice_if(practice: Option<&Arc<Practice>>, own: bool) -> Option<Arc<Practice>> {
    practice.filter(|_| own).cloned()
}

// The settings a press runs on: those of the practice it got as it started, else the user's (`user`). Every read for a
// press, its ring, sub rings, choice, bar, runs and dials, goes through here (Core::settings_of), so one press uses one
// set for its whole life, also when the practice ends mid-press.
fn press_settings(press: Option<&Press>, user: &Arc<Value>) -> Arc<Value> {
    press.and_then(|p| p.practice.as_ref()).map_or(user, |p| &p.settings).clone()
}

// A practice press's runs are mimicked (StepCtx.mimic: its canned answers)
fn press_mimic(press: Option<&Press>) -> Option<Arc<Value>> {
    press.and_then(|p| p.practice.as_ref()).map(|p| p.canned.clone())
}

#[cfg(test)]
mod practice_tests {
    use super::*;

    // The stock rings and rules
    fn stock() -> Value {
        serde_json::from_str(include_str!("../../Rondell.defaults.json")).unwrap()
    }

    fn ids(v: &Value, key: &str, of: &str) -> Vec<String> {
        v[key].as_array().unwrap().iter().map(|r| r[of].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn practice_settings_are_the_stock_rings_on_the_users_settings() {
        let base = json!({"rings": [{"id": "text", "pills": []}, {"id": "mine"}], "rules": [{"id": "rule_mine", "when": "text", "ring": "mine"}],
            "hotkeys": ["!0"], "gesture": {"points": [[0, 0], [9, 9]]}, "holdMs": 450});
        let before = base.clone();
        let v = practice_settings(&base, &stock());
        assert_eq!(ids(&v, "rings", "id"), ["text", "ai", "nothing", "programs"], "the stock practice rings, in order");
        let nothing = &v["rings"][2];
        let pills = ids(nothing, "pills", "id");
        assert!(!pills.contains(&"empty_files".to_string()) && pills.contains(&"empty_ask".to_string()), "no Find files: {pills:?}");
        assert_eq!(nothing["tap"], "ring", "a tap leaves the ring open");
        let pill = |ring: &Value, id: &str| ring["pills"].as_array().unwrap().iter().find(|p| p["id"] == id).cloned().unwrap();
        assert_eq!(
            ids(&pill(&v["rings"][0], "sel_clean"), "steps", "type"),
            ["transform", "transform", "transform", "paste"],
            "the stock text ring, not the user's"
        );
        let programs = pill(nothing, "empty_programs");
        assert_eq!((&programs["steps"][0]["type"], &programs["steps"][0]["ring"]), (&json!("ring"), &json!("programs")));
        assert_eq!(ids(&v, "rules", "ring"), ["text", "nothing"], "only the stock rules to those rings");
        assert_eq!((&v["hotkeys"], &v["gesture"], &v["holdMs"]), (&base["hotkeys"], &base["gesture"], &base["holdMs"]), "the rest stays the user's");
        assert_eq!(base, before, "the store's snapshot is left as it was");
        // Defaults without a Programs ring: the ones there are
        let mut d = stock();
        d["rings"].as_array_mut().unwrap().retain(|r| r["id"] != "programs");
        assert_eq!(ids(&practice_settings(&base, &d), "rings", "id"), ["text", "ai", "nothing"]);
    }

    // No gesture of the user's (no points, or fewer than 2: off): the practice's copy has the stock circle for its beat;
    // the user's own settings keep none
    #[test]
    fn the_practice_has_the_stock_gesture_in_place_of_none() {
        for none in [json!({"points": [], "ms": 0, "margin": 20}), json!({"points": [[5, 5]]}), Value::Null] {
            let base = json!({"rings": [], "gesture": none});
            let v = practice_settings(&base, &stock());
            assert_eq!(v["gesture"], stock()["gesture"], "{none}");
            assert_eq!(v["gesture"]["points"].as_array().map(Vec::len), Some(64));
            assert_eq!(base["gesture"], none, "the user's untouched");
        }
    }

    // Only a press over our own windows gets the practice while it's on; one in another app (or with it off) none
    #[test]
    fn the_practice_is_only_for_our_own_windows() {
        let p = Arc::new(Practice { canned: Arc::new(json!({"*": "Said."})), settings: Arc::new(json!({"rings": []})) });
        assert!(practice_if(Some(&p), true).is_some_and(|q| Arc::ptr_eq(&q, &p)));
        assert!(practice_if(Some(&p), false).is_none(), "another app: the user's settings, unmimicked");
        assert!(practice_if(None, true).is_none(), "off");
    }

    // A press keeps the practice it got as it started: turned off mid-press (Finish with the gesture's ring still open),
    // that press still runs on the practice's settings, mimicked; one that started without it never gets it
    #[test]
    fn a_press_keeps_its_practice_for_its_whole_life() {
        let user = Arc::new(json!({"rings": [{"id": "mine"}]}));
        let p = Arc::new(Practice { canned: Arc::new(json!({"*": "Said."})), settings: Arc::new(json!({"rings": []})) });
        let mut on = Some(p.clone());
        let ours = Press { practice: practice_if(on.as_ref(), true), ..Press::empty(1) };
        let elsewhere = Press { practice: practice_if(on.as_ref(), false), ..Press::empty(2) };
        on = None; // UiEvent::Practice(None)
        let after = Press { practice: practice_if(on.as_ref(), true), ..Press::empty(3) };
        assert!(Arc::ptr_eq(&press_settings(Some(&ours), &user), &p.settings), "the practice's, after it ended");
        assert!(press_mimic(Some(&ours)).is_some_and(|m| Arc::ptr_eq(&m, &p.canned)));
        for q in [Some(&elsewhere), Some(&after), None] {
            assert!(Arc::ptr_eq(&press_settings(q, &user), &user), "the user's");
            assert!(press_mimic(q).is_none(), "unmimicked");
        }
    }
}

// A worker thread whose panic is caught: logged (the panic hook has the details) and reported as JobFailed, so it
// never takes the hooks or the UI down. false: the thread couldn't start.
pub fn spawn_job(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    let job = name.to_string();
    let spawned = std::thread::Builder::new().name(job.clone()).spawn(move || {
        if let Err(p) = catch_unwind(AssertUnwindSafe(f)) {
            // Never the panic's text (N3): the hook logged where it happened
            crate::log(&format!("{job}: failed ({})", crate::panic_kind(&*p)));
            send(CoreMsg::JobFailed { name: job, error: "something went wrong (rondell.log)".into() });
        }
    });
    if let Err(e) = &spawned {
        crate::log(&format!("{name}: couldn't start: {e}"));
    }
    spawned.is_ok()
}

impl Core {
    pub fn new() -> Self {
        Core {
            settings: store::snapshot(),
            runs: HashMap::new(),
            next_id: 0,
            ring_press: None,
            bar_press: None,
            bar_cont: None,
            asking: None,
            paused: false,
            presses: Default::default(),
            voice: voice::Client::new(),
            practice: None,
            welcome: false,
            bookmarks: Default::default(),
            clips: Default::default(),
            snippet_hold: 0,
            clip_wait: None,
        }
    }

    // The practice a press starting at this window (its target, the window in front now) gets: its Press's practice
    fn practice_for(&self, target: isize) -> Option<Arc<Practice>> {
        practice_if(self.practice.as_ref(), crate::win::is_own(windows::Win32::Foundation::HWND(target as _)))
    }

    // The practice a press got as it started (never the one on now)
    fn practice_of<'a>(&self, press: Option<&'a Press>) -> Option<&'a Practice> {
        press.and_then(|p| p.practice.as_deref())
    }

    fn settings_of(&self, press: Option<&Press>) -> Arc<Value> {
        press_settings(press, &self.settings)
    }

    fn mimic_of(&self, press: Option<&Press>) -> Option<Arc<Value>> {
        press_mimic(press)
    }

    fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    // Once the UI runs: the hooks and the tray come up, a settings file that couldn't be read is said; this process's own
    // launch goes once the event loop runs
    pub fn started(&mut self, app: &mut App, problem: Option<String>, launch: Option<crate::pure::Launch>) {
        // The installed fonts, listed on a worker: fonts::valid never waits for them (N1) and passes only bundled names until then
        spawn_job("fonts", || {
            crate::fonts::list();
        });
        spawn_job("bookmark copies", bookmarks::sweep);
        spawn_job("antigravity sweep", antigravity::sweep);
        crate::update::register_link();
        capture::set_owner(app.host());
        hook::start(&self.settings);
        tray::add(app.host());
        clipboard::sync(&self.settings, windows::Win32::Foundation::HWND(app.host() as _));
        site::sync(&self.settings);
        answers::abandon_pending();
        files::sync(&self.settings);
        builtin::fetch_missing(&self.settings);
        launcher::start(&self.settings);
        launcher::icon::sync(&self.settings);
        icons::sync(&self.settings);
        app.panel_restyle(&self.settings);
        app.set_theme(&self.settings);
        // The first ring's cold work, done once while nothing is on screen
        slint::Timer::single_shot(WARM_GLASS, || crate::app::with(|a| a.warm_glass()));
        self.voice.refresh(&self.settings, true);
        if let Some(p) = problem {
            app.hud(&p, 3000);
        }
        // live.ps1 start -Welcome; never after a launch flag (pure::is_launch_flag)
        let asked = !std::env::args().nth(1).is_some_and(|a| crate::pure::is_launch_flag(&a)) && std::env::args().any(|a| a == "--welcome");
        // once the event loop runs (started comes before it): its page waits on WebView2, which runs on the loop's
        // messages (panel::prewarm sets up the COM it needs)
        if crate::pure::welcome_opens(asked, crate::paths::is_install(), store::error().is_some(), self.settings["onboarded"] != false) {
            #[cfg(feature = "full")]
            slint::Timer::single_shot(Duration::ZERO, || crate::app::with(|a| a.open_settings(Some(crate::settings::WELCOME))));
            #[cfg(not(feature = "full"))]
            self.first_run();
        } else if crate::rustyfiles::opened() {
            slint::Timer::single_shot(Duration::ZERO, || crate::app::with(|a| a.open_settings(None)));
        }
        // Not on a first run: its welcome comes (N93)
        if let Some(l) = launch.filter(|_| self.settings["onboarded"] == true) {
            slint::Timer::single_shot(Duration::ZERO, move || with(|c| c.launch(l)));
        }
    }

    // The light build has no welcome window: Settings opens instead, and the user counts as set up from now on, so a launch
    // (started's, the next one's) isn't skipped
    #[cfg(not(feature = "full"))]
    fn first_run(&mut self) {
        match store::set_onboarded() {
            Ok(()) => self.settings = store::snapshot(),
            Err(e) => crate::log(&format!("first run: {e}")),
        }
        slint::Timer::single_shot(Duration::ZERO, || crate::app::with(|a| a.open_settings(Some(crate::settings::WELCOME))));
    }

    pub fn ui_event(&mut self, app: &mut App, ev: UiEvent) {
        match ev {
            // (an Ask me ring's choice, a bookmark and a copy have no editor: the right click only closed its ring)
            UiEvent::EditPill { pill } => {
                self.presses.tap_ring = None;
                if engine::ask_pick(&pill).is_none() && !bookmarks::ring::is_bm(&pill) && !clipboard::ring::is_clip(&pill) {
                    app.open_settings(Some(&pill))
                }
            }
            UiEvent::ClipPin { id } => self.clip_pin(app, &id),
            // The bar keeps the press of the ring it came from, whatever opens next
            UiEvent::BarOpened { bar, mic } => {
                if let Some(press) = self.ring_press.clone() {
                    self.bar_press = Some((bar, press));
                }
                // a practice bar's mic warms no built-in model (the onboarding loads none); a bar without a mic none
                if mic && self.practice_of(self.ring_press.as_ref()).is_none() {
                    self.voice.watch(voice::Owner::Bar(bar)); // a helper that fails while it waits idle tells it
                    self.voice.ask(app, &self.settings, voice::Ask::Opened(None));
                }
            }
            UiEvent::Choose { pill } => {
                self.ring_clicked();
                self.ui_choice(app, &pill)
            }
            UiEvent::SubRing { ring, at, back } => self.sub_ring(app, &ring, at, back),
            UiEvent::RingBack { ring, at } => self.ring_back(app, &ring, at),
            UiEvent::Dials { pills } => {
                let (settings, mimic) = (self.settings_of(self.ring_press.as_ref()), self.mimic_of(self.ring_press.as_ref()));
                for pill in pills.iter().filter_map(|id| engine::find_pill(&settings, id)) {
                    dial::turn(&pill, 0, &settings, mimic.clone());
                }
            }
            UiEvent::Prompt { pill, bar, text, files, cont } => {
                self.bar_cont = cont.map(|page| (bar, page));
                self.run_pill(app, pill, Some(bar), text.trim_matches([' ', '\t']).to_string(), files);
                self.bar_cont = None;
            }
            // Only a pill that follows up recent answers routes its bar's text (the checks run on workers), and only into
            // conversations on its chat panel Ask AI's provider. A practice bar's (N93) neither: no model warms, none of the
            // user's conversations is matched.
            UiEvent::Draft { pill, bar, seq, text } => {
                let practice = self.practice_of(self.bar_press.as_ref().filter(|(b, _)| *b == bar).map(|(_, p)| p)).is_some();
                let pill = engine::find_pill(&self.settings, &pill).filter(engine::pill_continues).filter(|_| !practice);
                if let Some(provider) = pill.and_then(|p| answers::session::provider(&self.settings, &p)) {
                    match seq {
                        0 => answers::session::warm(&self.settings, provider),
                        _ => answers::session::route_later(bar, seq, text, provider),
                    }
                }
            }
            // Escape (or any close) on the bar stops what this bar started, not what an earlier bar of the same pill sent,
            // and Enter on Jev's answer no longer counts
            UiEvent::Cancel { bar } => {
                for run in self.runs.values().filter(|r| r.bar == Some(bar)) {
                    run.cancel.cancel();
                }
                if self.bar_press.as_ref().is_some_and(|(b, _)| *b == bar) {
                    self.bar_press = None;
                }
                engine::drop_pending();
                #[cfg(feature = "full")]
                engine::shellmenu::cancel();
                self.voice.ask(app, &self.settings, voice::Ask::Cancel(voice::Owner::Bar(bar)));
            }
            UiEvent::StopRuns => self.stop_runs(),
            UiEvent::JevGo => engine::jev_go(),
            // Cancel, or a Send that came too late, ends the pill quietly
            UiEvent::FilesAnswer { ask, send } => {
                if let Some(a) = self.asking.take_if(|a| a.id == ask) {
                    if send && a.at.elapsed() < ASK_WAIT + Duration::from_secs(1) {
                        self.spawn_run(app, a.pill, a.press, None, String::new(), Vec::new());
                    }
                }
            }
            UiEvent::Focus(h) => capture::force_foreground(h),
            UiEvent::FollowUp { dir, raw } => answers::follow_up_later(dir, raw),
            UiEvent::QsStop { page, nonce } => answers::stop(&page, &nonce),
            UiEvent::QsDelete { dir, pages } => answers::delete(&dir, pages.as_deref()),
            UiEvent::PanelTitle { page } => answers::panel_title(page),
            // These wait on the network: a worker answers them (CoreMsg::Reply)
            UiEvent::Practice(canned) => {
                // A press keeps the practice it started with; off or on again (the next beat), a practice ring left open
                // for clicking closes (as on Esc), and so does a practice bar still open: off, nothing of it stays to
                // click or type in; on, an open ring would keep the beat's circle from the gestures (the hook's RING)
                if self.presses.tap_ring.is_some() && self.practice_of(self.ring_press.as_ref()).is_some() {
                    self.presses.tap_ring = None;
                    app.command(json!({"cmd": "dismiss"}));
                }
                if let Some(bar) = self.bar_press.as_ref().filter(|(_, p)| p.practice.is_some()).map(|(b, _)| *b) {
                    app.cancel_bar(bar);
                }
                self.practice = canned.map(|c| Arc::new(Practice { canned: Arc::new(c), settings: practice_over(&self.settings) }));
                gesture::practice(self.practice.as_ref().map(|p| &*p.settings));
                if let Some(p) = &self.practice {
                    launcher::icon::sync(&p.settings); // its stock Programs ring's icons, before its first press
                    icons::sync(&p.settings);
                }
            }
            UiEvent::Welcome(on) => self.welcome = on,
            UiEvent::WelcomeRing => self.welcome_ring(hook::WELCOME_TRIES),
            UiEvent::AgentBuild(req) => {
                let settings = self.settings.clone();
                reply_later("agent build", "agentBuilt", req["id"].clone(), move || engine::agent_build(&req, &settings));
            }
            UiEvent::PillTry(req) => {
                let settings = self.settings.clone();
                reply_later("try it", "pillTried", req["id"].clone(), move || engine::pill_try(&req, &settings, Some(crate::paths::kept_file())));
            }
            // No hint: the ring's own fallback ("Ask anything")
            UiEvent::PromptBar(req) => {
                let hint = rings::pill_hint(&json!({"input": "prompt", "hint": req["hint"], "label": req["label"]}));
                app.command(json!({"cmd": "try-bar", "id": req["id"], "hint": hint}));
            }
            // The settings as just saved: the page saves its address before it asks
            UiEvent::LocalModels(req) => {
                reply_later("local models", "localModels", req["id"].clone(), move || engine::model::local_models(&req, &store::snapshot()))
            }
            UiEvent::ModelMakes(req) => reply_later("model makes", "modelMakes", req["id"].clone(), move || engine::generate::models_reply(&req)),
            UiEvent::Antigravity => {
                reply_later("antigravity state", "antigravity", Value::Null, || json!({"op": "antigravity", "state": antigravity::state()}))
            }
            UiEvent::Builtin(req) => builtin::page_op(req),
            UiEvent::VoiceDevices(req) => {
                let id = req["id"].clone();
                reply_later("voice devices", "voiceDevices", id.clone(), move || voice::devices(id))
            }
            UiEvent::Voice(ask) => self.voice.ask(app, &self.settings, ask),
            UiEvent::Files(req) => files::page_op(req),
            UiEvent::MediaApps(req) => {
                let want: Vec<String> = req["want"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).map(str::to_lowercase).collect();
                reply_later("media apps", "mediaApps", req["id"].clone(), move || media::apps(&want))
            }
            UiEvent::AudioOutputs(req) => {
                let id = req["id"].clone();
                reply_later("audio outputs", "audioOutputs", id.clone(), move || media::outputs(id))
            }
            UiEvent::Programs(req) => reply_later("programs", "programs", req["id"].clone(), launcher::programs),
            UiEvent::ProgramIcon(req) => {
                let id = req["id"].clone();
                reply_later("program icon", "programIcon", id.clone(), move || launcher::icon::page_url(id))
            }
            UiEvent::Fonts(req) => {
                let id = req["id"].clone();
                reply_later(
                    "fonts",
                    "fonts",
                    id.clone(),
                    move || json!({"op": "fonts", "id": id, "ok": true, "bundled": crate::fonts::BUNDLED, "system": crate::fonts::list()}),
                )
            }
            UiEvent::Diagnostics(req) => {
                let id = req["id"].clone();
                reply_later("diagnostics", "diagnostics", id.clone(), move || json!({"op": "diagnostics", "id": id, "text": crate::diag::report()}))
            }
            UiEvent::Bookmarks(req) => {
                let id = req["id"].clone();
                match req["op"].as_str() {
                    Some("bookmarkCopy") => reply_later("bookmark copy", "bookmarkCopy", id, move || bookmarks::page_copy(&req)),
                    _ => reply_later("bookmarks", "bookmarks", id.clone(), move || bookmarks::page_sources(id)),
                }
            }
            // (clipboard history's ring has the same Search field: App knows it by the ring's id only)
            UiEvent::BookmarkSearch { ring, typed } if clipboard::ring::is_clip(&ring) => self.clips_search(app, &ring, typed),
            UiEvent::BookmarkSearch { ring, typed } => self.bookmarks_search(app, &ring, typed),
            UiEvent::ClipboardClear(req) => {
                let id = req["id"].clone();
                reply_later("clipboard clear", "clipboardClear", id.clone(), move || {
                    let cleared = clipboard::clear();
                    send(CoreMsg::ClipAdded); // an open clipboard panel lists what's left
                    json!({"op": "clipboardClear", "id": id, "cleared": cleared})
                })
            }
            UiEvent::ChatsImport(req) => reply_later("chats import", "chatsImported", req["id"].clone(), move || answers::import::page_op(&req)),
            UiEvent::ActionsRecord(req) => {
                engine::set_host(app.host()); // a copy step before the recorded one puts its text on the clipboard
                actions::record(req, self.settings.clone());
            }
            UiEvent::FindFiles { .. }
            | UiEvent::CopyPath { .. }
            | UiEvent::OpenFile { .. }
            | UiEvent::Launch { .. }
            | UiEvent::OpenWith { .. }
            | UiEvent::CopyFile { .. }
            | UiEvent::RenameFile { .. }
            | UiEvent::DeleteFile { .. }
            | UiEvent::RestoreFile
            | UiEvent::FileMenu { .. } => self.find_event(app, ev),
            UiEvent::FilesSettings => app.open_settings(Some(SETTINGS_FILES)),
            UiEvent::AskGone { ask } => engine::ask_answer(ask, None),
            UiEvent::AskTyped { ask, text } => engine::ask_typed(ask, text),
            UiEvent::Exit => self.stop_all(),
        }
    }

    // What the Find files bar asks for: its search, and what its rows' keys, clicks and actions do
    #[cfg(feature = "full")]
    fn find_event(&mut self, app: &mut App, ev: UiEvent) {
        match ev {
            // A bar that just opened looks for the selection of its press, if any (its first line: a whole page of text is
            // no query); the reply says so and the bar takes it as its text
            UiEvent::FindFiles { bar, seq, query, typed } => {
                let query = query.unwrap_or_else(|| {
                    let press = self.bar_press.as_ref().filter(|(b, _)| *b == bar).map(|(_, p)| p.selection.as_str()).unwrap_or("");
                    crate::pure::cut_chars(press.lines().next().unwrap_or("").trim(), 200).to_string()
                });
                files::find_later(bar, seq, query, typed);
            }
            UiEvent::CopyPath { path } => {
                let host = app.host();
                spawn_job("copy path", move || {
                    if let Err(e) = engine::launch::set_clipboard(host, &path.to_string_lossy(), &|| false) {
                        send(CoreMsg::Hud { text: e, ms: 2000 });
                    }
                });
            }
            // The shell can take a while (a share, a slow handler): a worker's. A program or script is shown in its folder,
            // never started by a click or Enter on a result; a folder opens in Explorer either way.
            UiEvent::OpenFile { path, reveal } => {
                let reveal = reveal || path.file_name().is_some_and(|n| files::rules::name_runs(&n.to_string_lossy()));
                spawn_job("open file", move || {
                    let p = path.to_string_lossy();
                    // From its folder entry: opening it to ask could fetch a cloud placeholder
                    let reveal = reveal && !files::thumbs::stat(&p).is_some_and(|s| s.0 & files::rules::DIRECTORY != 0);
                    let done = if reveal { engine::launch::reveal(&p) } else { engine::launch::shell_open(&p, "") };
                    match done {
                        Ok(()) => files::opened(&path),
                        Err(e) => send(CoreMsg::Hud { text: format!("Open: {e}"), ms: 2500 }),
                    }
                });
            }
            // Only what's in the launcher's own catalog opens (the row names it by id); its launch count goes up. Ctrl+Enter
            // on an app shows its file instead (launcher::act, N54).
            UiEvent::Launch { id, reveal } => {
                if let Some(e) = launcher::get(&id) {
                    let act = launcher::act(e.kind, reveal);
                    if act == launcher::Act::Open {
                        launcher::launched(&id);
                    }
                    spawn_job("launch", move || {
                        let done = match act {
                            launcher::Act::Show => engine::launch::reveal(e.location()),
                            launcher::Act::Open => engine::launch::shell_open(&e.file, &e.params),
                        };
                        if let Err(err) = done {
                            send(CoreMsg::Hud { text: format!("Open: {err}"), ms: 2500 });
                        }
                    });
                }
            }
            UiEvent::OpenWith { path } => engine::rowacts::later("open-with", path, engine::rowacts::open_with),
            UiEvent::CopyFile { path } => {
                let host = app.host();
                engine::rowacts::later("copy-file", path, move |p| engine::rowacts::copy_file(host, p));
            }
            UiEvent::RenameFile { path, name } => engine::rowacts::later("rename", path, move |p| engine::rowacts::rename(p, &name)),
            UiEvent::DeleteFile { path } => {
                let (host, seq) = (app.host(), engine::rowacts::ticket());
                engine::rowacts::later("delete", path, move |p| engine::rowacts::recycle(host, seq, p));
            }
            UiEvent::RestoreFile => engine::rowacts::restore_later(app.host()),
            UiEvent::FileMenu { path, at } => engine::rowacts::later("menu", path, move |p| engine::shellmenu::show(p, at)),
            _ => {}
        }
    }

    // The light build has no such bar
    #[cfg(not(feature = "full"))]
    fn find_event(&mut self, _app: &mut App, _ev: UiEvent) {}

    // The app is ending: what runs stops (the pills' requests close) and a parked Jev answer goes
    pub fn stop_all(&mut self) {
        for run in self.runs.values() {
            run.cancel.cancel();
        }
        self.asking = None;
        engine::drop_pending();
        files::stop();
        actions::stop();
        antigravity::stop();
    }

    // Esc or the busy status pill's ×: every pill running stops (its steps end, a request closes; engine finish clears the
    // busy pill)
    fn stop_runs(&self) {
        for run in self.runs.values() {
            run.cancel.cancel();
        }
    }

    // The runs went from none to some or back: the busy status pill has its × (and Esc stops them while it shows: hook.rs)
    fn runs_changed(&self, app: &mut App) {
        app.set_running(!self.runs.is_empty());
    }

    pub fn on_msg(&mut self, app: &mut App, m: CoreMsg) {
        match m {
            CoreMsg::SettingsChanged { by_page } => {
                self.settings = store::snapshot();
                // (presses under way keep the copy they took)
                self.practice = self.practice.take().map(|p| Arc::new(Practice { canned: p.canned.clone(), settings: practice_over(&self.settings) }));
                if let Some(p) = &self.practice {
                    gesture::practice(Some(&p.settings));
                    launcher::icon::sync(&p.settings);
                    icons::sync(&p.settings);
                }
                hook::apply(&self.settings);
                files::sync(&self.settings);
                builtin::sync(&self.settings);
                builtin::fetch_missing(&self.settings);
                launcher::icon::sync(&self.settings);
                icons::sync(&self.settings);
                tray::sync(&self.settings, self.paused);
                clipboard::sync(&self.settings, windows::Win32::Foundation::HWND(app.host() as _));
                site::sync(&self.settings);
                app.panel_restyle(&self.settings);
                app.set_theme(&self.settings);
                self.voice.refresh(&self.settings, true);
                // An open Settings page shows what changed elsewhere (the pin, the tray); its own save it knows
                if !by_page {
                    app.settings_mut().reload();
                }
            }
            CoreMsg::Look(look) => {
                if crate::look::arrived(look) {
                    app.relook(&self.settings);
                }
            }
            CoreMsg::ShowSettings { pill } => app.open_settings(pill.as_deref()),
            CoreMsg::Launch(l) => self.launch(l),
            // They read files: on a worker; the panel opens through CoreMsg::Command
            CoreMsg::ShowAnswers { last } => {
                let settings = self.settings.clone();
                spawn_job("answers", move || {
                    let shown = if last { answers::show_last(&settings) } else { answers::show_history(&settings) };
                    if !shown {
                        send(CoreMsg::Hud { text: "No answers yet".into(), ms: 2000 });
                    }
                });
            }
            CoreMsg::Hook(e) => self.on_hook(app, e),
            CoreMsg::Captured(c) => self.on_captured(app, c),
            // Erased: its pill runs whatever came since (every check came before the erase, N111; the keys typed since
            // wait). No run started (a prompt pill's bar, the pill gone): they're typed now.
            CoreMsg::Abbrev { pill, hold, press } => {
                crate::log("abbrev: erased, running its pill");
                self.snippet_hold = hold;
                self.pill_direct(app, &pill, press);
                hook::abbrev_ends(std::mem::take(&mut self.snippet_hold));
            }
            CoreMsg::FolderRing { ring, press } => self.open_folder_ring(app, &ring, press, false),
            CoreMsg::BookmarkRing { pill, press, read } => self.bookmarks_opened(app, &pill, press, read),
            CoreMsg::Bookmarks { ring, gen, at, read } => self.bookmarks_read(app, ring, gen, at, read),
            CoreMsg::BookmarkHits { ring, n, hits } => self.bookmarks_hits(app, &ring, n, hits),
            CoreMsg::ClipChanged => clipboard::changed(),
            CoreMsg::ClipRing { pill, press, read } => self.clips_opened(app, &pill, press, read),
            CoreMsg::ClipPanel { press } => self.clip_panel_opened(app, press),
            CoreMsg::ClipAdded => app.clip_mut().copied(),
            CoreMsg::Clips { ring, gen, at, read } => self.clips_read(app, ring, gen, at, read),
            CoreMsg::Ask(ring) => self.open_ask_ring(app, ring),
            CoreMsg::Command(v) => app.command(v),
            CoreMsg::Stream(op) => app.answer_mut().stream(op),
            CoreMsg::Hud { text, ms } => app.hud(&text, ms),
            CoreMsg::Volume(v) => {
                let m = &self.settings["media"];
                let (bar, song) = crate::pure::media_look(m["volumeLook"].as_str(), m["showSong"].as_bool(), m["songLook"].as_str());
                app.volume(&v, bar, song.unwrap_or(crate::pure::SongLook::Pill))
            }
            CoreMsg::Brightness(level) => app.brightness(level, self.settings["media"]["volumeLook"] == "bar"),
            CoreMsg::DialLevel { pill, level } => app.dial_level(&pill, level),
            CoreMsg::FindIcon { gen, path, pixels, thumb } => app.find_icon(gen, &path, pixels, thumb),
            CoreMsg::FindPreview { bar, seq, look } => app.find_preview(bar, seq, look),
            CoreMsg::Reply(v) => match v["op"].as_str().unwrap_or("") {
                "pillTried" => app.settings_mut().pill_tried(&v),
                "agentBuilt" => app.settings_mut().agent_built(&v),
                "localModels" => app.settings_mut().local_models(&v),
                // A download or removal may have made voice input ready or gone
                "builtinStatus" => {
                    self.voice.refresh(&self.settings, true);
                    app.settings_mut().builtin(&v)
                }
                "builtinProgress" | "voiceDevices" => app.settings_mut().builtin(&v),
                "filesStatus" => app.settings_mut().files(&v),
                "mediaApps" | "audioOutputs" | "programs" | "programIcon" | "filesWhy" | "fonts" | "bookmarks" | "bookmarkCopy" | "clipboardClear"
                | "diagnostics" | "modelMakes" | "antigravity" => app.settings_mut().forward(&v),
                "chatsImported" | "chatsProgress" => app.settings_mut().chats(&v),
                "actionsRecorded" => app.settings_mut().actions_recorded(&v),
                "keyCatch" => app.settings_mut().key_catch(&v),
                _ => {}
            },
            CoreMsg::RunDone { run, error } => {
                let (bar, late, hold) = self.runs.remove(&run).map_or((None, false, 0), |r| (r.bar, r.late, r.hold));
                // Its panel never asked for (the step failed, the run stopped): an Esc is the app's again
                if self.clip_wait.as_ref().is_some_and(|w| w.run == Some(run)) {
                    self.clip_wait = None;
                    hook::clip_opening(false);
                }
                self.runs_changed(app);
                self.release_stuck();
                hook::abbrev_ends(hold); // done, stopped or failed: the keys typed since its abbreviation follow it
                if let Some(e) = error {
                    // An answer panel waiting for this run's page won't get one
                    app.command(json!({"cmd": "cancel-search"}));
                    app.hud(&format!("Error: {}", e.chars().take(80).collect::<String>()), 3000);
                    // with the error sound (settings sounds): it never got to its own end's (engine end_sound)
                    if let Some(s) = crate::sound::event(&self.settings["sounds"], "error", None) {
                        crate::sound::play(s);
                    }
                }
                // After the error's message, which then takes the busy pill's place (the pill isn't retired first)
                if late {
                    app.late_done(self.runs.values().any(|r| r.late), !self.runs.is_empty());
                }
                // Its bar, if still waiting on Jev, gets no answer now; unless the bar asked again meanwhile
                if let Some(bar) = bar.filter(|b| !self.runs.values().any(|r| r.bar == Some(*b))) {
                    app.command(json!({"cmd": "jev-close", "bar": bar}));
                }
            }
            CoreMsg::JobFailed { name, error } => {
                crate::log(&format!("job {name} failed: {error}"));
                app.hud(&format!("Error: {}", error.chars().take(80).collect::<String>()), 3000);
            }
            CoreMsg::ReleaseStuck => self.release_stuck(),
            CoreMsg::Voice { gen, said } => self.voice.heard(app, &self.settings, gen, said),
            CoreMsg::VoiceState(a) => self.voice.state(app, &self.settings, a),
            CoreMsg::VoiceTick => self.voice.tick(app, &self.settings),
        }
    }

    // The last pill or the recording done: a key the hook (or our input) left down goes up; not while another run or a
    // recording may still be in the middle of its input
    fn release_stuck(&self) {
        if self.runs.is_empty() && !actions::recording_on() {
            hook::release_stuck();
        }
    }

    // A prompt bar's pill by id, with the bar's press (else the ring's)
    fn run_pill(&mut self, app: &mut App, pill: String, bar: Option<BarId>, prompt: String, files: Vec<PathBuf>) {
        let press = match &bar {
            // kept: the same bar may ask again (a new question for Jev)
            Some(b) => self.bar_press.clone().filter(|(p, _)| p == b).map(|(_, press)| press),
            None => self.ring_press.clone(),
        };
        let Some(spec) = engine::find_pill(&self.settings_of(press.as_ref()), &pill) else {
            if let Some(bar) = bar {
                app.command(json!({"cmd": "jev-close", "bar": bar}));
                app.command(json!({"cmd": "cancel-search"}));
            }
            app.hud("That pill is gone", 2000);
            return;
        };
        self.start_run(app, spec, press, bar, prompt, files);
    }

    // A pill runs with this press (None: an empty one): a ring's or bar's, a tap pill's, a pill hotkey's
    fn start_run(&mut self, app: &mut App, spec: Value, press: Option<Press>, bar: Option<BarId>, prompt: String, files: Vec<PathBuf>) {
        // a dial runs only as the wheel turns it (core/dial.rs), never as a pill is chosen (its hotkey, a tap)
        if spec["dial"].is_object() {
            if let Some(p) = &press {
                self.clip_disarm(p.id);
            }
            return;
        }
        let press = press.unwrap_or_else(|| Press::empty(self.next_id()));
        // Enter in a bar with nothing typed, selected or attached: nothing to work on (a selection alone is enough,
        // also for a pill without a chat panel Ask AI)
        if bar.is_some() && prompt.is_empty() && press.selection.is_empty() && files.is_empty() {
            if engine::pill_shows_answer(&spec) {
                app.command(json!({"cmd": "cancel-search"}));
            } else {
                app.hud("", 1100);
            }
            return;
        }
        // Copied files the user hasn't seen go to a cloud model only after Send (a prompt bar shows them as chips, and
        // its pill sends those instead)
        if bar.is_none() {
            if let Some(q) = engine::files_question(&self.settings_of(Some(&press)), &spec, press.files.len()) {
                let id = self.next_id();
                self.clip_disarm(press.id); // (Esc is the question's)
                app.ask(&q, id, ASK_WAIT, spec["id"].as_str().unwrap_or(""));
                self.asking = Some(Asking { id, pill: spec, press, at: Instant::now() });
                return;
            }
        }
        // the welcome practice's page hears which pill ran (mimicked), and whether from the bar with text (never the text)
        if self.practice_of(Some(&press)).is_some() {
            app.settings_mut().practiced(&spec, bar.is_some() && !prompt.is_empty());
        }
        // (a bar's run: the bar in front closes as it runs)
        if bar.is_none() {
            self.clip_arm(&spec, press.id);
        }
        self.spawn_run(app, spec, press, bar, prompt, files);
    }

    // On its own worker with its own CancelToken (the bar's Escape stops it); RunDone comes back either way
    fn spawn_run(&mut self, app: &mut App, spec: Value, press: Press, bar: Option<BarId>, prompt: String, files: Vec<PathBuf>) {
        let run = self.next_id();
        crate::mark::hide(); // Find on screen's box is for the pill that drew it
        engine::set_host(app.host());
        let cancel = CancelToken::new();
        let mimic = self.mimic_of(Some(&press));
        let late = late_label(&spec, bar.is_some(), mimic.is_some());
        let mut ctx = StepCtx::new(spec, self.settings_of(Some(&press)), press, cancel.clone());
        ctx.vars.insert("prompt".into(), prompt);
        ctx.files = files;
        ctx.bar = bar;
        ctx.cont = self.bar_cont.take().filter(|(b, _)| Some(*b) == bar).map(|(_, page)| page);
        ctx.mimic = mimic;
        let press_id = ctx.press.id;
        self.clip_run(press_id, run);
        self.runs.insert(run, Run { bar, cancel, late: false, hold: 0 });
        self.runs_changed(app);
        if let Some(label) = late {
            slint::Timer::single_shot(BUSY_LATE, move || {
                crate::app::with(move |a| {
                    with(|c| {
                        if let Some(r) = c.runs.get_mut(&run) {
                            r.late = true;
                            a.busy_late(&label);
                        }
                    })
                })
            });
        }
        // RunDone goes out when the run ends, also when it panics: then with an error, so a waiting bar or answer panel
        // closes, and JobFailed says why
        struct Done(RunId, Option<String>);
        impl Drop for Done {
            fn drop(&mut self) {
                send(CoreMsg::RunDone { run: self.0, error: self.1.take() });
            }
        }
        let started = spawn_job("pill", move || {
            let mut done = Done(run, Some("the pill stopped unexpectedly".into()));
            done.1 = engine::run_pill(ctx).err();
        });
        if !started {
            if let Some(bar) = self.runs.remove(&run).and_then(|r| r.bar) {
                app.command(json!({"cmd": "jev-close", "bar": bar}));
            }
            self.runs_changed(app);
            self.clip_disarm(press_id);
            app.hud("Error: couldn't start the pill", 3000);
        } else if let Some(r) = self.runs.get_mut(&run) {
            r.hold = std::mem::take(&mut self.snippet_hold);
        }
    }
}

// The label a run's late busy pill shows (BUSY_LATE), or None: a bar's run (the bar, or its answer, shows it), a chat
// panel's (the panel does; Esc stays the panel's), a media pill's (its card or overlay) or the practice's get none
fn late_label(pill: &Value, bar: bool, practice: bool) -> Option<String> {
    (!bar && !practice && !engine::pill_shows_answer(pill) && !engine::pill_only_media(pill)).then(|| pill["label"].as_str().unwrap_or("").to_string())
}

// A Settings page request answered from a worker; a panic still answers (never a spinner left waiting)
fn reply_later(name: &str, op: &'static str, id: Value, f: impl FnOnce() -> Value + Send + 'static) {
    let unstarted = page_error(op, &id, "Couldn't start it (rondell.log)");
    let started = spawn_job(name, move || {
        let reply = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| page_error(op, &id, "Something went wrong (rondell.log)"));
        send(CoreMsg::Reply(reply));
    });
    if !started {
        crate::log(&format!("{name}: no worker for it"));
        send(CoreMsg::Reply(unstarted));
    }
}

// Requests the core answers from the Settings page with a reply the page understands (never a spinner left waiting)
pub fn page_error(op: &str, id: &Value, error: &str) -> Value {
    match op {
        "agentBuilt" => json!({"op": op, "id": id, "text": "", "error": error, "status": 0, "detail": error, "retry": 0, "quota": ""}),
        // its id: the step's path in the pill (actions::record)
        "actionsRecorded" => json!({"op": op, "step": id, "error": error}),
        "localModels" | "builtinStatus" | "voiceDevices" | "filesStatus" | "mediaApps" | "audioOutputs" | "programs" | "programIcon" | "chatsImported"
        | "fonts" | "diagnostics" => json!({"op": op, "id": id, "ok": false, "error": error}),
        "bookmarks" | "bookmarkCopy" | "clipboardClear" | "modelMakes" => json!({"op": op, "id": id, "error": error}),
        "antigravity" => json!({"op": op, "state": "out"}),
        _ => json!({"op": op, "id": id, "trace": [], "result": "", "error": error}),
    }
}

#[cfg(test)]
mod tests {
    fn between<'a>(s: &'a str, from: &str, to: &str) -> &'a str {
        let rest = &s[s.find(from).expect(from) + from.len()..];
        &rest[..rest.find(to).expect(to)]
    }

    fn literals(s: &str) -> Vec<&str> {
        s.split('"').skip(1).step_by(2).collect()
    }

    // A Copy / Wait / Copy pill run by its hotkey gets the late busy pill (so Esc and its × stop it); a bar's run, a
    // chat panel's, a media pill's and the practice's don't
    #[test]
    fn which_runs_get_a_late_busy_pill() {
        let pill = |steps: serde_json::Value| serde_json::json!({"label": "Copy twice", "steps": steps});
        let copy_wait = pill(serde_json::json!([{"type": "copy"}, {"type": "wait", "ms": 10000}, {"type": "copy"}]));
        assert_eq!(super::late_label(&copy_wait, false, false).as_deref(), Some("Copy twice"));
        assert_eq!(super::late_label(&copy_wait, true, false), None, "a bar's");
        assert_eq!(super::late_label(&copy_wait, false, true), None, "the practice's");
        assert_eq!(super::late_label(&pill(serde_json::json!([{"type": "ai", "panel": true}])), false, false), None, "the chat panel's");
        assert_eq!(super::late_label(&pill(serde_json::json!([{"type": "media", "action": "playpause"}])), false, false), None, "a media pill's");
        assert_eq!(super::late_label(&pill(serde_json::json!([{"type": "ai"}])), false, false).as_deref(), Some("Copy twice"), "an Ask AI without the panel");
    }

    // A worker's reply with no arm in on_msg's Reply match falls into `_ => {}`: the page waits on it for nothing
    #[test]
    fn every_reply_op_reaches_the_page() {
        // The code only: a file's tests may build requests with ops of their own
        let code = |s: &'static str| -> &'static str { s.split("\nmod tests {").next().unwrap() };
        let this = code(include_str!("mod.rs"));
        let senders = [
            this,
            code(include_str!("files/mod.rs")),
            code(include_str!("builtin/mod.rs")),
            code(include_str!("actions.rs")),
            code(include_str!("keycatch.rs")),
            code(include_str!("answers/import.rs")),
        ];
        let mut sent = Vec::new();
        for src in senders {
            // reply_later's first argument is the job's name, its op the next string
            sent.extend(src.split("reply_later(\"").skip(1).map(|p| p.split('"').nth(2).unwrap()));
            sent.extend(src.split("\"op\": \"").skip(1).map(|p| p.split('"').next().unwrap()));
        }
        assert!(sent.contains(&"programIcon") && sent.contains(&"builtinProgress"), "the scan found {sent:?}");
        let errs = between(this, "pub fn page_error", "\"ok\": false").lines().last().unwrap();
        sent.extend(literals(errs.split("=>").next().unwrap()));

        let arms = literals(between(this, "CoreMsg::Reply(v) => match", "_ => {}"));
        for op in sent {
            assert!(arms.contains(&op), "on_msg's CoreMsg::Reply match has no arm for \"{op}\"");
        }
    }
}
