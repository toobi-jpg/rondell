// A press's site from a Chromium browser's address bar (rules' `sites`, the site condition; N126). One long-lived `site`
// worker (MTA), started on first need while rings::site_used, holds one UI Automation client and, per browser window,
// the bar's element, found by a walk down the browser's own views by class name: never a page's node (asking one turns
// the page's accessibility on in every tab). The bar's value is cut to its host on the worker and dropped there: only
// the host leaves it. Without site rules there's no worker and UIAutomationCore.dll never loads; once they go, it idles.
use std::{
    mem::ManuallyDrop,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, Sender},
        Mutex,
    },
    time::Instant,
};

use serde_json::Value;
use windows::{
    core::{Interface, BSTR},
    Win32::{
        Foundation::HWND,
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
            Variant::{VariantClear, VARIANT, VT_BSTR},
        },
        UI::{
            Accessibility::{
                CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement, TreeScope_Children,
                UIA_ClassNamePropertyId, UIA_ValueValuePropertyId,
            },
            WindowsAndMessaging::{GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, IsWindow, GA_ROOT, GW_OWNER},
        },
    },
};

use super::{rings, spawn_job};
use crate::{pure, win};

// The bar's class path from the browser's top-level window down to OmniboxViewViews, whose Value is the address
type Path = &'static [&'static str];

const CHROME: Path =
    &["BrowserRootView", "NonClientView", "BrowserFrameViewWin", "BrowserView", "TopContainerView", "ToolbarView", "LocationBarView", "OmniboxViewViews"];

// The browsers read, by exe. Chrome's path is proven (Chrome 156); Edge, Brave and Opera are Chromium with its views but
// untested, so they get Chrome's (a window where it fails is kept as one with no bar). Vivaldi (its own UI), Firefox and
// any other: no reader, the copy's page alone names the site.
const BROWSERS: [(&str, Path); 4] = [("chrome.exe", CHROME), ("msedge.exe", CHROME), ("brave.exe", CHROME), ("opera.exe", CHROME)];

// A browser window's class (Electron apps have it too: the exe tells them apart)
const CHROMIUM: &str = "Chrome_WidgetWin_1";

// How many windows' bars are kept
const KEPT: usize = 4;

// Each UI Automation call's limit: a hung browser costs a press this, not UIA's 20 s
const TIMEOUT_MS: u32 = 150;

enum Ask {
    Warm(isize),                               // a window came to the front: its bar is found, nothing read
    Read(isize, Path, Sender<Option<String>>), // a press's browser window (pick): its site
}

static ON: AtomicBool = AtomicBool::new(false);
static READER: Mutex<Option<Sender<Ask>>> = Mutex::new(None);

// The settings changed (and at start): windows coming to the front are warmed while a rule or condition is for sites
pub fn sync(settings: &Value) {
    let on = rings::site_used(settings);
    // just turned on: the window already in front gets its bar found before its first press
    if !ON.swap(on, Ordering::Relaxed) && on {
        warm(unsafe { GetForegroundWindow() }.0 as isize);
    }
}

// A window came to the front (App's Foreground, UI thread): its bar is found now, so a press there reads it at once
pub fn warm(h: isize) {
    if ON.load(Ordering::Relaxed) {
        ask(Ask::Warm(h));
    }
}

// The site of the page in a press's window (`target`: the window in front at the press), asked right after its Ctrl+C
pub fn request(target: isize) -> Pending {
    let Some((h, path)) = pick(target) else { return Pending(None) };
    let (tx, rx) = channel();
    Pending(ask(Ask::Read(h, path, tx)).then_some(rx))
}

// A press's host on its way from the reader
pub struct Pending(Option<Receiver<Option<String>>>);

impl Pending {
    // The host if it came by `deadline`; None: not a browser's window, no bar or no site in it, or too late
    pub fn wait(self, deadline: Instant) -> Option<String> {
        self.0?.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok().flatten()
    }
}

// To the reader, started on first need; one that ended (a panic, logged by spawn_job) is started again next time
fn ask(a: Ask) -> bool {
    let mut reader = READER.lock().unwrap_or_else(|e| e.into_inner());
    if reader.is_none() {
        let (tx, rx) = channel();
        if !spawn_job("site", move || run(rx)) {
            return false;
        }
        *reader = Some(tx);
    }
    let sent = reader.as_ref().is_some_and(|tx| tx.send(a).is_ok());
    if !sent {
        *reader = None;
    }
    sent
}

// The window's top-level window (GA_ROOT) when it's a browser's, with its class path
fn pick(h: isize) -> Option<(isize, Path)> {
    let root = unsafe { GetAncestor(HWND(h as _), GA_ROOT) };
    if root.is_invalid() {
        return None;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(root, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    let owned = unsafe { GetWindow(root, GW_OWNER) }.is_ok_and(|o| !o.is_invalid());
    let exe = win::process_image(root).and_then(|p| pure::exe_name(&p)).unwrap_or_default();
    path_for(&class, owned, &exe).map(|path| (root.0 as isize, path))
}

// A browser's own window: Chromium's class, no owner (bubbles and popups have one), an exe of BROWSERS
fn path_for(class: &str, owned: bool, exe: &str) -> Option<Path> {
    if class != CHROMIUM || owned {
        return None;
    }
    BROWSERS.iter().find(|(e, _)| *e == exe).map(|(_, path)| *path)
}

// The reader's client, made on the first browser window (UIAutomationCore.dll loads only then)
struct Uia {
    uia: IUIAutomation,
    raw: IUIAutomationCacheRequest, // the raw view: the browser's views aren't all in the control view
}

fn automation() -> Option<Uia> {
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        if let Ok(u2) = uia.cast::<IUIAutomation2>() {
            let _ = u2.SetConnectionTimeout(TIMEOUT_MS);
            let _ = u2.SetTransactionTimeout(TIMEOUT_MS);
        }
        let raw = uia.CreateCacheRequest().ok()?;
        raw.SetTreeFilter(&uia.RawViewCondition().ok()?).ok()?;
        Some(Uia { uia, raw })
    }
}

fn run(asks: Receiver<Ask>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    crate::log("site: reading address bars");
    let mut client: Option<Option<Uia>> = None; // Some(None): UI Automation couldn't start
    let mut bars: Bars<IUIAutomationElement> = Bars::new();
    for a in asks {
        bars.keep(|h| unsafe { IsWindow(Some(HWND(h as _))) }.as_bool());
        let (h, path, reply) = match a {
            Ask::Warm(fg) => match pick(fg) {
                Some((h, path)) => (h, path, None),
                None => continue,
            },
            Ask::Read(h, path, reply) => (h, path, Some(reply)),
        };
        if client.is_none() {
            let u = automation();
            if u.is_none() {
                crate::log("site: UI Automation couldn't start");
            }
            client = Some(u);
        }
        // (a reply dropped unsent is a None at once)
        let Some(Some(u)) = &client else { continue };
        match reply {
            Some(reply) => {
                let _ = reply.send(site_of(u, &mut bars, h, path));
            }
            None => {
                bar_of(u, &mut bars, h, path);
            }
        }
    }
}

// The site in the window's bar. A kept "no bar" spares the foreground's walks, not a press's: a bar hidden for a while
// (full screen) is found again. A bar that can't be read is gone (its toolbar was rebuilt): found again, once.
fn site_of(u: &Uia, bars: &mut Bars<IUIAutomationElement>, h: isize, path: Path) -> Option<String> {
    if bars.get(h).is_some_and(|bar| bar.is_none()) {
        bars.forget(h);
    }
    for _ in 0..2 {
        let bar = bar_of(u, bars, h, path)?;
        match value(&bar) {
            Ok(v) => return host_of(&v),
            Err(_) => bars.forget(h),
        }
    }
    None
}

// The window's bar, kept or found now and kept (a bar, or none); None too when the browser didn't answer (nothing kept:
// asked again next time)
fn bar_of(u: &Uia, bars: &mut Bars<IUIAutomationElement>, h: isize, path: Path) -> Option<IUIAutomationElement> {
    if let Some(bar) = bars.get(h) {
        return bar;
    }
    let found = find(u, HWND(h as _), path).ok()?;
    bars.put(h, found.clone());
    found
}

// Down the class path from the window, each level's children asked their class name only: Chromium's own views, never a
// page's node. Ok(None): no such bar (a window without BrowserRootView, an owned popup); Err: no answer. An installed web
// app's window has one, hidden, so its site counts too.
fn find(u: &Uia, h: HWND, path: Path) -> windows::core::Result<Option<IUIAutomationElement>> {
    let mut cur = unsafe { u.uia.ElementFromHandle(h) }?;
    for class in path {
        let cond = class_is(&u.uia, class)?;
        cur = match unsafe { cur.FindFirstBuildCache(TreeScope_Children, &cond, &u.raw) } {
            Ok(next) => next,
            Err(e) if e.code().is_ok() => return Ok(None), // a null element, not a failure: no such child
            Err(e) => return Err(e),
        };
    }
    Ok(Some(cur))
}

// A class-name condition; the VARIANT's BSTR is freed once the condition holds its own copy
fn class_is(uia: &IUIAutomation, class: &str) -> windows::core::Result<IUIAutomationCondition> {
    let mut v = VARIANT::default();
    unsafe {
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_BSTR;
        inner.Anonymous.bstrVal = ManuallyDrop::new(BSTR::from(class));
        let cond = uia.CreatePropertyCondition(UIA_ClassNamePropertyId, &v);
        let _ = VariantClear(&mut v);
        cond
    }
}

// The bar's Value (Err: its element is gone): read on OmniboxViewViews alone, and only host_of sees it
fn value(bar: &IUIAutomationElement) -> windows::core::Result<String> {
    let mut v = unsafe { bar.GetCurrentPropertyValue(UIA_ValueValuePropertyId) }?;
    let text = unsafe {
        let inner = &*v.Anonymous.Anonymous;
        if inner.vt == VT_BSTR {
            (*inner.Anonymous.bstrVal).to_string()
        } else {
            String::new()
        }
    };
    unsafe {
        let _ = VariantClear(&mut v);
    }
    Ok(text)
}

// The bar shows the address without its scheme or "www.", which pure::site_host reads; None for no site (about:blank,
// chrome:// pages, words typed into the bar)
fn host_of(value: &str) -> Option<String> {
    Some(pure::site_host(value)).filter(|h| !h.is_empty())
}

// The bars of the last KEPT windows asked about, the latest last: (window, its bar; None: it has none)
struct Bars<E> {
    list: Vec<(isize, Option<E>)>,
}

impl<E: Clone> Bars<E> {
    fn new() -> Self {
        Bars { list: Vec::new() }
    }

    // None: not kept; Some(None): kept as having no bar. It becomes the latest.
    fn get(&mut self, h: isize) -> Option<Option<E>> {
        let i = self.list.iter().position(|e| e.0 == h)?;
        let entry = self.list.remove(i);
        let bar = entry.1.clone();
        self.list.push(entry);
        Some(bar)
    }

    // Kept as the latest; the oldest goes past KEPT
    fn put(&mut self, h: isize, bar: Option<E>) {
        self.forget(h);
        if self.list.len() >= KEPT {
            self.list.remove(0);
        }
        self.list.push((h, bar));
    }

    fn forget(&mut self, h: isize) {
        self.list.retain(|e| e.0 != h);
    }

    // Only the windows still there
    fn keep(&mut self, alive: impl Fn(isize) -> bool) {
        self.list.retain(|e| alive(e.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Only a browser's own top-level window is read: Chromium's class, no owner (a bubble or popup), an allowlisted exe;
    // Electron apps share the class
    #[test]
    fn only_allowlisted_browser_windows() {
        for exe in ["chrome.exe", "msedge.exe", "brave.exe", "opera.exe"] {
            assert_eq!(path_for("Chrome_WidgetWin_1", false, exe), Some(CHROME), "{exe}");
        }
        assert_eq!(path_for("Chrome_WidgetWin_1", true, "chrome.exe"), None, "an owned bubble or popup");
        assert_eq!(path_for("Chrome_RenderWidgetHostHWND", false, "chrome.exe"), None);
        for exe in ["vivaldi.exe", "firefox.exe", "code.exe", "slack.exe", ""] {
            assert_eq!(path_for("Chrome_WidgetWin_1", false, exe), None, "{exe}");
        }
        assert_eq!(path_for("MozillaWindowClass", false, "firefox.exe"), None);
        assert_eq!(CHROME.last(), Some(&"OmniboxViewViews"), "Value is read on the bar alone");
    }

    // Only a host leaves the reader: the bar shows no scheme or "www."
    #[test]
    fn a_bar_value_gives_its_host() {
        assert_eq!(host_of("youtube.com/watch?v=1").as_deref(), Some("youtube.com"));
        assert_eq!(host_of("www.youtube.com").as_deref(), Some("youtube.com"));
        assert_eq!(host_of("https://www.YouTube.com/feed").as_deref(), Some("youtube.com"), "full addresses shown");
        for none in ["", "about:blank", "chrome://settings", "cats and dogs"] {
            assert_eq!(host_of(none), None, "{none}");
        }
    }

    // Four windows' bars at most, the least recently asked going first; a window with no bar is kept as such; a dead
    // window's or a failed read's entry goes
    #[test]
    fn the_bar_cache() {
        let mut bars: Bars<&str> = Bars::new();
        assert_eq!(bars.get(1), None, "not asked yet");
        bars.put(1, Some("a"));
        bars.put(2, None);
        assert_eq!((bars.get(1), bars.get(2)), (Some(Some("a")), Some(None)), "a bar, and none (a window without one)");
        bars.put(3, Some("c"));
        bars.put(4, Some("d"));
        assert_eq!(bars.get(1), Some(Some("a")), "a hit makes it the latest");
        bars.put(5, Some("e"));
        assert_eq!(bars.get(2), None, "the oldest went past four");
        assert_eq!([1, 3, 4, 5].map(|h: isize| bars.get(h).is_some()), [true; 4]);
        bars.put(3, Some("c2"));
        assert_eq!(bars.get(3), Some(Some("c2")), "found again: replaced");
        bars.forget(4);
        assert_eq!(bars.get(4), None, "its read failed");
        bars.keep(|h| h != 5);
        assert_eq!(bars.get(5), None, "its window is gone");
        assert_eq!(bars.get(1), Some(Some("a")));
    }
}
