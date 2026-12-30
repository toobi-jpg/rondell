// Types the core and its workers share (docs/architecture.md). Everything here is Send: it crosses from worker threads
// to the UI thread inside CoreMsg. Windows are kept as isize (HWND isn't Send).

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::Value;

pub type PressId = u64;
pub type RunId = u64;
pub type BarId = u64; // one opening of the prompt bar (new_bar numbers them): its Escape stops only its own runs

// The next bar's number (from 1). App's open_bar takes one; a Find files step takes one for the bar it will open, so its
// list's rerank is tagged with that bar before the bar exists.
pub fn new_bar() -> BarId {
    static BARS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    BARS.fetch_add(1, Ordering::Relaxed) + 1
}

// What one press captured: built by capture.rs on a worker, then owned by the core. A ring and the
// prompt bar it opens keep their own Press (the bar's id goes with it), never a shared "last press".
#[derive(Clone)]
pub struct Press {
    pub id: PressId,
    pub target: isize,     // the active window at the press: where paste steps type
    pub app: String,       // the target's exe, lowercase ("outlook.exe"), for rules' and pills' `apps`
    pub selection: String, // the copied text, trimmed (space, tab, CR, LF)
    pub lead: String,      // whitespace the copied text started and ended with, put back around a pasted result
    pub trail: String,
    pub clipboard: String,      // the clipboard's text before the press ({clipboard})
    pub files: Vec<PathBuf>,    // a copied file list (Explorer)
    pub folders: Vec<PathBuf>,  // its folders, kept out of `files`: a files rule still matches them (steps take files only)
    pub link: String,           // the selection when it's one web address ({link}), else ""
    pub source: Option<String>, // the host of the page the copy came from (a browser's HTML Format SourceURL), for a note's quote
    // Rules' `sites` and the site condition: the page's site (pure::site_host: lowercase, no "www."; "" = not known). It
    // only ever decides a match: never logged, saved, sent or a variable
    pub site: String,
    pub practice: Option<Arc<Practice>>, // the welcome practice it got as it started (Core::practice_for), kept to its end
    // Rules' and pills' `at` and `under`: the cursor where the press began (trigger_down, a gesture's start; physical px),
    // its monitor (None: not known) and what was under it, read on the copy's worker so the matchers only compare (N25)
    pub cursor: (i32, i32),
    pub monitor: Option<crate::pure::Monitor>,
    pub under: Under,
    pub snippet: u32, // run by its abbreviation (hook.rs abbrev), its window (0: not): its paste is temporary, whatever keepPasted says, and ends the window (capture::paste)
}

// What the cursor was over as a press began (capture.rs under_cursor): the root window of the point
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Under {
    pub taskbar: bool,  // Shell_TrayWnd / Shell_SecondaryTrayWnd
    pub desktop: bool,  // Progman / WorkerW
    pub titlebar: bool, // its WM_NCHITTEST: the caption, the system menu or a caption button
    pub app: String,    // its exe, lowercase ("" = unknown)
}

// The welcome practice (N93) as a press over our own windows got it: its canned answers (StepCtx.mimic) and the settings
// it runs on (practice_settings over the user's). The press keeps its copy, so turning the practice off mid-press changes
// nothing for it.
pub struct Practice {
    pub canned: Arc<Value>,
    pub settings: Arc<Value>,
}

// Never the settings: they hold keys (N38)
impl std::fmt::Debug for Practice {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Practice")
    }
}

impl Press {
    pub fn empty(id: PressId) -> Self {
        Press {
            id,
            target: 0,
            app: String::new(),
            selection: String::new(),
            lead: String::new(),
            trail: String::new(),
            clipboard: String::new(),
            files: Vec::new(),
            folders: Vec::new(),
            link: String::new(),
            source: None,
            site: String::new(),
            practice: None,
            cursor: (0, 0),
            monitor: None,
            under: Under::default(),
            snippet: 0,
        }
    }
}

// Never the site or source: where a press was stays in it
impl std::fmt::Debug for Press {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Press")
            .field("id", &self.id)
            .field("target", &self.target)
            .field("app", &self.app)
            .field("selection", &self.selection)
            .field("lead", &self.lead)
            .field("trail", &self.trail)
            .field("clipboard", &self.clipboard)
            .field("files", &self.files)
            .field("folders", &self.folders)
            .field("link", &self.link)
            .field("practice", &self.practice)
            .field("cursor", &self.cursor)
            .field("monitor", &self.monitor)
            .field("under", &self.under)
            .field("snippet", &self.snippet)
            .finish_non_exhaustive()
    }
}

// Stops one piece of work: a pill run, a search. Cancel is instant for whatever registered a hook (an HTTP
// request closes its handle) and for sleep(); everything else checks is_cancelled() between steps. Cheap to clone.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<Inner>);

#[derive(Default)]
struct Inner {
    cancelled: AtomicBool,
    hooks: Mutex<Hooks>,
    wake: Condvar,
}

#[derive(Default)]
struct Hooks {
    next: u64,
    list: Vec<(u64, Box<dyn FnOnce() + Send>)>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    // Idempotent; the hooks run on the calling thread
    pub fn cancel(&self) {
        let hooks = {
            let mut h = self.0.hooks.lock().unwrap_or_else(|e| e.into_inner());
            if self.0.cancelled.swap(true, Ordering::AcqRel) {
                return;
            }
            std::mem::take(&mut h.list)
        };
        self.0.wake.notify_all();
        for (_, f) in hooks {
            f();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    // false: cancelled before the time was up
    pub fn sleep(&self, d: Duration) -> bool {
        let until = Instant::now() + d;
        let mut h = self.0.hooks.lock().unwrap_or_else(|e| e.into_inner());
        while !self.is_cancelled() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            h = self.0.wake.wait_timeout(h, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        false
    }

    // `f` runs once if the token is cancelled while registered; None: it's cancelled already (f doesn't run)
    pub fn on_cancel(&self, f: impl FnOnce() + Send + 'static) -> Option<u64> {
        let mut h = self.0.hooks.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_cancelled() {
            return None;
        }
        h.next += 1;
        let id = h.next;
        h.list.push((id, Box::new(f)));
        Some(id)
    }

    pub fn remove(&self, id: u64) {
        self.0.hooks.lock().unwrap_or_else(|e| e.into_inner()).list.retain(|(i, _)| *i != id);
    }
}

// One line of Try it's trace: what a step did (or would do) with the sample
#[derive(Clone, Debug, Default)]
pub struct TraceEntry {
    pub step: String, // the step's type
    pub text: String,
    pub ok: bool,
    pub ms: u64,
    pub path: Vec<Value>,   // the step's place in pill.steps ([i], [i, "yesSteps", j], …), so Settings puts it on its card
    pub out: Option<Value>, // what the step gave: {id, of, fields} (docs/data-flow.md)
}

// Everything one pill run's steps share. Lives on the run's worker thread; whatever needs the screen
// goes back as a CoreMsg (core::send).
pub struct StepCtx {
    pub pill: Value,          // the pill as saved (Try it: as being edited)
    pub settings: Arc<Value>, // the settings when the run started (store::snapshot)
    pub press: Press,
    pub vars: HashMap<String, String>, // selection, prompt, clipboard, result, link, date, …, and "s2.x", what step s2 gave: what {name} expands to
    pub files: Vec<PathBuf>,           // attached in the prompt bar
    pub shot: Option<super::screen::Shot>, // the latest Screenshot step's image and where it was taken (in memory only)
    pub bar: Option<BarId>,            // the prompt bar that started the run, if one did (its Escape cancels it)
    pub cont: Option<String>,          // the bar's option continues this recent conversation (its page's name): the answer step's follow-up
    pub dry: bool,                     // Try it: ai, jev, if, screenshot and box really run; every other step only says what it would do
    pub dial: bool,                    // a dial's On scroll lane: its pill shows the level, so no status pill or volume overlay
    pub mimic: Option<Arc<Value>>, // the welcome practice (N93): its canned answers by pill id ('*': any other); side effects are mimicked (Exec::mimic_step)
    pub cancel: CancelToken,
    pub deadline: Option<Instant>,
    pub trace: Vec<TraceEntry>,
    pub error: String,
}

impl StepCtx {
    pub fn new(pill: Value, settings: Arc<Value>, press: Press, cancel: CancelToken) -> Self {
        let vars = [
            ("selection", press.selection.clone()),
            ("prompt", String::new()),
            ("clipboard", press.clipboard.clone()),
            ("result", String::new()),
            ("link", press.link.clone()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        StepCtx {
            pill,
            settings,
            press,
            vars,
            files: Vec::new(),
            shot: None,
            bar: None,
            cont: None,
            dry: false,
            dial: false,
            mimic: None,
            cancel,
            deadline: None,
            trace: Vec::new(),
            error: String::new(),
        }
    }
}
