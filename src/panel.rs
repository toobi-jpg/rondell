// A see-through popup hosting WebView2 (via wry): over an acrylic shape (the answer panel body, a note, the clipboard), or
// over the desktop (Settings: an opaque page but its anti-aliased corners).
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    num::NonZeroIsize,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, ClearBrowsingDataCompletedHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller, ICoreWebView2CreateCoreWebView2ControllerCompletedHandler, ICoreWebView2Environment,
        ICoreWebView2Environment10, ICoreWebView2EnvironmentOptions, ICoreWebView2File, ICoreWebView2Profile2, ICoreWebView2Settings4,
        ICoreWebView2WebMessageReceivedEventArgs2, ICoreWebView2_13, COREWEBVIEW2_BROWSING_DATA_KINDS,
        COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_PROFILE as ALL_PROFILE, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY as BROWSING_HISTORY,
        COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE as CACHE_STORAGE, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE as DISK_CACHE,
        COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL as GENERAL_AUTOFILL, COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE as PASSWORD_AUTOSAVE,
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, COREWEBVIEW2_SCROLLBAR_STYLE_DEFAULT,
    },
    ProcessFailedEventHandler, WebMessageReceivedEventHandler,
};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME},
        System::{
            Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            Input::KeyboardAndMouse::SetFocus,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible, LoadIconW, RegisterClassW,
                SetWindowLongPtrW, GWLP_USERDATA, GW_CHILD, SIZE_MINIMIZED, SIZE_RESTORED, WM_CHAR, WM_CLOSE, WM_SETFOCUS, WM_SIZE, WNDCLASSW, WS_CLIPCHILDREN,
                WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_MINIMIZEBOX, WS_POPUP,
            },
        },
    },
};
use wry::{
    dpi::{PhysicalPosition, PhysicalSize},
    http::Response,
    MemoryUsageLevel, NewWindowResponse, Rect, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::{
    app::{post, App, Msg},
    core::hook,
    look, paths,
    qsguard::{self, Nav, Served},
    win,
};

// No GPU process: ~180 -> ~110 MB private for the WebView2 process group (measured). Edge's own calls off: its
// component updater (edge.microsoft.com) and the Windows account lookup its browser process makes through OneAuth/WAM
// at start (substrate.office.com; WebView2Feedback #5760). AutofillAiWalletPrivatePasses: runtimes 152-155 try a Windows
// logon with a wrong password at each browser start, which counts towards an account lockout (#5722, fixed in 156). One
// --disable-features: Chromium reads only the last.
const ARGS: &str = "--disable-gpu --disable-extensions --disable-background-networking --disable-component-update \
                    --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msOneAuthWAM,AutofillAiWalletPrivatePasses";
// A page whose process fails again this soon after its reload is left closed (may_recover)
const RECOVER_GAP: Duration = Duration::from_secs(30);
// warm's browser is let go this long after the last ring that asked for it, as a closed panel's WebView is
const WARM_KEPT: Duration = Duration::from_secs(60);

// One WebView2 environment (the browser process) for every panel, on the UI thread (its COM objects aren't Send)
enum Env {
    None,
    Pending(mpsc::Receiver<windows::core::Result<ICoreWebView2Environment>>),
    Ready(ICoreWebView2Environment),
}

thread_local! {
    static ENV: RefCell<Env> = const { RefCell::new(Env::None) };
    // Panels holding a WebView: at 0 the environment is let go, and WebView2's browser process exits
    static WEBVIEWS: Cell<usize> = const { Cell::new(0) };
    // The kept profile's history, form data and caches were cleared this run (what builds before InPrivate and autofill
    // off kept: answer pages in its cache too)
    static SWEPT: Cell<bool> = const { Cell::new(false) };
    // warm's invisible controller, holding the browser process for a panel's WebView to come: when a ring last asked for
    // it, and the controller once made
    static WARM: RefCell<Option<(Instant, Option<ICoreWebView2Controller>)>> = const { RefCell::new(None) };
    // Page windows holding the keyboard until their page is ready (Panel::hold_keys), with what was typed (UTF-16)
    static HELD: RefCell<Vec<(isize, Vec<u16>)>> = const { RefCell::new(Vec::new()) };
}

// Whether an Esc that reached a page's own window (not its WebView) closes it: while it holds the keys, or always for
// a kind with esc_closes
fn esc_closes(kind: &Kind, holding: bool) -> bool {
    holding || kind.esc_closes
}

// Whether `h` holds its keys; a typed character `c` goes into what it holds
fn held(h: HWND, c: Option<u16>) -> bool {
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        let Some((_, keys)) = held.iter_mut().find(|(w, _)| *w == h.0 as isize) else { return false };
        if let Some(c) = c {
            crate::pure::hold_char(keys, c);
        }
        true
    })
}

// Starts the environment; its handler runs from this thread's message loop, then `then` with it. Options as wry sets them
// when it creates one itself. It takes ~2 ms; the browser process starts with the first controller (~250 ms on a fast PC, 1-3 s
// on a slow PC), which only warm starts ahead of a panel.
fn prewarm(then: Option<Box<dyn FnOnce(&ICoreWebView2Environment)>>) {
    if !ENV.with(|e| matches!(*e.borrow(), Env::None)) {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let options = CoreWebView2EnvironmentOptions::default();
    let started = unsafe {
        // WebView2 needs COM on this (the UI) thread. winit sets it up for drag and drop once its windows exist, which is
        // after a first start's welcome window asks for one ("CoInitialize has not been called"); the same apartment, so
        // its later call is a no-op (attach.rs does the same)
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        options.set_additional_browser_arguments(ARGS.into());
        options.set_are_browser_extensions_enabled(false);
        // (WebView2's default) no sign-in with the Windows account
        options.set_allow_single_sign_on_using_os_primary_account(false);
        let mut lang = [0; MAX_LOCALE_NAME as usize];
        LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut lang), LOCALE_ALLOW_NEUTRAL_NAMES);
        options.set_language(String::from_utf16_lossy(&lang));
        options.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_DEFAULT);
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            // The profile in %LOCALAPPDATA%\Rondell, not next to the exe
            &HSTRING::from(paths::webview_data().as_path()),
            &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |code, env| {
                let env = code.and_then(|()| env.ok_or_else(|| E_POINTER.into()));
                if let (Ok(env), Some(then)) = (&env, then) {
                    then(env);
                }
                // Nobody waiting (let go before it came) just drops it
                let _ = tx.send(env);
                Ok(())
            })),
        )
    };
    match started {
        Ok(()) => ENV.with(|e| *e.borrow_mut() = Env::Pending(rx)),
        Err(e) => crate::log(&format!("webview: environment: {e}")),
    }
}

// A panel's WebView is likely wanted soon (a ring with a chat pill is up): WebView2's browser process starts now, without
// this thread waiting, held by an invisible controller on `hwnd` until a panel's own WebView is made or WARM_KEPT passes.
// That start is most of a cold WebView's creation, which build_webview otherwise blocks this thread for. None while a
// WebView runs. `private`: the panel's own Kind.private (Panel::warm), so its profile (InPrivate or the kept one) is the
// one warmed too.
fn warm(hwnd: HWND, private: bool) {
    if WEBVIEWS.get() > 0 {
        return;
    }
    let new = WARM.with(|w| {
        let mut w = w.borrow_mut();
        let new = w.is_none();
        w.get_or_insert((Instant::now(), None)).0 = Instant::now();
        new
    });
    slint::Timer::single_shot(WARM_KEPT + Duration::from_secs(1), || let_go_warm(false));
    if !new {
        return;
    }
    let make = move |env: &ICoreWebView2Environment| {
        let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(|code, c| {
            let Some(c) = c.filter(|_| code.is_ok()) else { return Ok(()) };
            let _ = unsafe { c.SetIsVisible(false) };
            // Let go meanwhile (a panel's WebView came first, or its time was up): closed at once
            let kept = WARM.with(|w| w.borrow_mut().as_mut().filter(|w| w.1.is_none()).map(|w| w.1 = Some(c.clone())).is_some());
            if !kept {
                let _ = unsafe { c.Close() };
            }
            Ok(())
        }));
        if let Err(e) = create_controller(env, hwnd, private, &made) {
            crate::log(&format!("webview: warm: {e}"));
        }
    };
    match ENV.with(|e| if let Env::Ready(env) = &*e.borrow() { Some(env.clone()) } else { None }) {
        Some(env) => make(&env),
        None => prewarm(Some(Box::new(move |env| make(env)))),
    }
}

// A controller as wry's with_incognito makes a panel's: InPrivate through ICoreWebView2Environment10's options, else
// (an older runtime: wry's fallback too) the kept profile
fn create_controller(
    env: &ICoreWebView2Environment,
    hwnd: HWND,
    private: bool,
    made: &ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
) -> windows::core::Result<()> {
    unsafe {
        let Ok(env10) = env.cast::<ICoreWebView2Environment10>() else { return env.CreateCoreWebView2Controller(hwnd, made) };
        let options = env10.CreateCoreWebView2ControllerOptions()?;
        options.SetIsInPrivateModeEnabled(private)?;
        env10.CreateCoreWebView2ControllerWithOptions(hwnd, &options, made)
    }
}

// warm's controller goes: `all` once a panel's WebView holds the browser, else only WARM_KEPT after the last ask
fn let_go_warm(all: bool) {
    let Some((_, c)) = WARM.with(|w| w.borrow_mut().take_if(|(at, _)| all || at.elapsed() >= WARM_KEPT)) else { return };
    if let Some(c) = c {
        let _ = unsafe { c.Close() };
    }
    if WEBVIEWS.get() == 0 {
        ENV.with(|e| *e.borrow_mut() = Env::None);
    }
}

// Waits for the environment if it's still starting (returns at once if its result already came)
fn environment() -> Option<ICoreWebView2Environment> {
    prewarm(None);
    // Taken out for the wait, which runs this thread's messages
    let env = match ENV.with(|e| std::mem::replace(&mut *e.borrow_mut(), Env::None)) {
        Env::None => None,
        Env::Ready(env) => Some(env),
        Env::Pending(rx) => match webview2_com::wait_with_pump(rx) {
            Ok(Ok(env)) => Some(env),
            Ok(Err(e)) => {
                crate::log(&format!("webview: environment: {e}"));
                None
            }
            Err(e) => {
                crate::log(&format!("webview: environment: {e}"));
                None
            }
        },
    };
    if let Some(env) = &env {
        ENV.with(|e| *e.borrow_mut() = Env::Ready(env.clone()));
    }
    env
}

// Pages are served through a custom protocol (http://<scheme>.localhost on Windows) because wry drops IPC
// messages from file:// pages.
pub struct Kind {
    pub class: PCWSTR,
    pub title: PCWSTR,
    pub scheme: &'static str,
    pub query: &'static str, // appended to the page URL
    // Topmost like the overlay, or a normal app window (taskbar button, Alt+Tab, minimizes)
    pub topmost: bool,
    pub page: fn(String) -> Msg, // a message from the page (window.ipc.postMessage)
    pub close: fn() -> Msg,      // Alt+F4
    pub csp: &'static str,       // sent with every page as a header, on top of the page's own meta tag
    // Its folder in the exe's own files (assets.rs): the page and its files, or the template and lib/ (template)
    pub assets: &'static str,
    // Pages by plain name from the folder load() names, re-rendered through <assets>/template.html (the answer panel)
    pub template: bool,
    pub files: fn(&str) -> bool, // without a template: which plain file names of `assets` are served
    // Files dropped on the page: its "drop:<token>" posted with the drop's files (postMessageWithAdditionalObjects) and
    // their paths, in order. None: a drop of files does nothing (wry's own drop handler stays unset either way).
    pub drops: Option<fn(String, Vec<PathBuf>) -> Msg>,
    // Web and mail links the page follows or opens in a new window go to the browser / mail app; false: every way out
    // of the page's own origin is denied (the notes page has no links)
    pub links: bool,
    // A non-topmost window minimized (true) or restored (false): its WebView stops or starts drawing. The window
    // procedure can't reach the WebView, so it posts.
    pub minimized: Option<fn(bool) -> Msg>,
    // Its WebView's browser or page process exited or hung (ProcessFailed): the owner's recovery (Panel::recover), posted
    pub failed: fn(&mut App),
    // InPrivate: its history, cache and cookies stay in memory, never in the profile on disk (the chat panel: a page's
    // name is its question's first words)
    pub private: bool,
    // Esc to its own window closes it whether or not it holds the keys: between "ready" (held no more) and the page
    // having the focus an Esc there would be lost, and the panel keep the keyboard (the clipboard panel)
    pub esc_closes: bool,
}

pub struct Panel {
    pub hwnd: HWND,
    kind: &'static Kind,
    webview: Option<WebView>,
    dir: Arc<Mutex<PathBuf>>,
    view: Arc<Mutex<String>>,
    theme: Arc<Mutex<String>>,
    text_size: Arc<Mutex<String>>,
    font: Arc<Mutex<String>>,               // a family's name (fonts::valid), escaped into the page's data-font
    favicons: Arc<Mutex<String>>,           // "on" or "off" (panel.favicons), the page's data-favicons
    openui: Arc<Mutex<bool>>,               // panel.openui: the page's data-openui "on", else (unset too) "off"
    calm: Arc<Mutex<bool>>,                 // settings reduceMotion: the page's <html> gets class "calm"
    link_at: Arc<Mutex<Option<Instant>>>,   // when the page last opened a link in the browser
    loaded_at: Arc<Mutex<Option<Instant>>>, // when load() last started a page, until its first message
    url: Arc<Mutex<Option<String>>>,        // the page shown (its last navigation), for recover; None: blank
    recovered_at: Option<Instant>,          // recover's last reload
    size: (u32, u32),
}

struct Handle(HWND);

impl HasWindowHandle for Handle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(NonZeroIsize::new(self.0 .0 as isize).ok_or(HandleError::Unavailable)?));
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl Panel {
    pub fn new(kind: &'static Kind) -> windows::core::Result<Self> {
        unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            let kind = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Kind;
            if let Some(kind) = kind.as_ref() {
                // Alt+F4 closes the window like its close button; the window itself is kept for next time
                if msg == WM_CLOSE {
                    post((kind.close)());
                    return LRESULT(0);
                }
                // Typed while its page loads (hold_keys): kept for the page; Esc closes it, as on the page (a kind that
                // says so: also once it holds no more and its page hasn't the focus yet)
                if msg == WM_CHAR && wp.0 == 0x1b && esc_closes(kind, held(h, None)) {
                    post((kind.close)());
                    return LRESULT(0);
                }
                if msg == WM_CHAR && held(h, Some(wp.0 as u16)) {
                    return LRESULT(0);
                }
                // Keyboard focus goes on to the page (wry's container window passes it to WebView2), unless it holds
                // the keys: a document still loading drops them
                if msg == WM_SETFOCUS && !held(h, None) {
                    if let Ok(child) = GetWindow(h, GW_CHILD) {
                        let _ = SetFocus(Some(child));
                    }
                }
                // Minimized (its taskbar button, Win+Down) or restored
                if msg == WM_SIZE && !kind.topmost {
                    if let Some(m) = kind.minimized {
                        if wp.0 as u32 == SIZE_MINIMIZED {
                            post(m(true));
                        } else if wp.0 as u32 == SIZE_RESTORED {
                            post(m(false));
                        }
                    }
                }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        let hwnd = unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            // The exe's own icon (rondell.rc, id 1): the taskbar button's and Alt+Tab's
            let icon = LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default();
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, hIcon: icon, lpszClassName: kind.class, ..Default::default() };
            RegisterClassW(&class);
            let (ex, style) = if kind.topmost { (WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP) } else { (WS_EX_APPWINDOW, WS_POPUP | WS_MINIMIZEBOX) };
            let hwnd = CreateWindowExW(ex, kind.class, kind.title, style | WS_CLIPCHILDREN, 0, 0, 640, 400, None, None, Some(instance), None)?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, kind as *const Kind as isize);
            hwnd
        };
        win::transparent_accent(hwnd);
        win::plain_frame(hwnd);
        Ok(Self {
            hwnd,
            kind,
            webview: None,
            dir: Arc::default(),
            view: Arc::default(),
            theme: Arc::default(),
            text_size: Arc::default(),
            font: Arc::default(),
            favicons: Arc::default(),
            openui: Arc::default(),
            calm: Arc::default(),
            link_at: Arc::default(),
            loaded_at: Arc::default(),
            url: Arc::default(),
            recovered_at: None,
            size: (640, 400),
        })
    }

    fn origin(&self) -> String {
        format!("http://{}.localhost", self.kind.scheme)
    }

    pub fn ensure_webview(&mut self) {
        if self.webview.is_none() {
            self.build_webview(true, !held(self.hwnd, None));
        }
    }

    // Kept ready (panel.keepReady): its WebView made now if it has none, without the focus, and parked hidden at Low, so
    // the next load() makes none
    pub fn park(&mut self) {
        if self.webview.is_none() {
            self.build_webview(true, false);
        }
        self.hide_keep();
    }

    // `focus`: wry focuses a new WebView (not one whose window holds the keys till its page is ready, or a parked one)
    fn build_webview(&mut self, retry: bool, focus: bool) {
        // Open timings: durations and the scheme only, never a page name (N3)
        let started = Instant::now();
        let Some(env) = environment() else { return };
        let env_ms = started.elapsed().as_millis();
        let (dir, view, theme, text_size, font, favicons, openui, calm) = (
            self.dir.clone(),
            self.view.clone(),
            self.theme.clone(),
            self.text_size.clone(),
            self.font.clone(),
            self.favicons.clone(),
            self.openui.clone(),
            self.calm.clone(),
        );
        let (scheme, page, csp, files, links) = (self.kind.scheme, self.kind.page, self.kind.csp, self.kind.files, self.kind.links);
        let (assets, template) = (self.kind.assets, self.kind.template);
        let (link_nav, link_new) = (self.link_at.clone(), self.link_at.clone());
        let loaded_at = self.loaded_at.clone();
        let shown = self.url.clone();
        // Only its address, for on_failed: a strong reference there would keep a dead browser's environment
        let env_id = env.as_raw() as usize;
        let started = Instant::now();
        let built = WebViewBuilder::new()
            .with_environment(env)
            .with_custom_protocol(self.kind.scheme.into(), move |_, req| {
                let marks = [
                    ("__QS_VIEW__", view.lock().unwrap().clone()),
                    ("__QS_THEME__", theme.lock().unwrap().clone()),
                    ("__QS_SIZE__", text_size.lock().unwrap().clone()),
                    ("__QS_FONT__", crate::pure::attr_escape(&font.lock().unwrap())),
                    ("__QS_FAVICONS__", favicons.lock().unwrap().clone()),
                    ("__QS_OPENUI__", if *openui.lock().unwrap() { "on" } else { "off" }.to_string()),
                    ("__QS_CALM__", if *calm.lock().unwrap() { "calm" } else { "" }.to_string()),
                ];
                serve(&dir.lock().unwrap(), assets, template, &marks, csp, files, req.uri().path())
            })
            .with_incognito(self.kind.private)
            .with_focused(focus)
            // Nothing typed goes into the profile's autofill table (it kept each sent follow-up word for word)
            .with_general_autofill_enabled(false)
            .with_transparent(true)
            .with_background_color((0, 0, 0, 0))
            .with_bounds(Rect { position: PhysicalPosition::new(0, 0).into(), size: PhysicalSize::new(self.size.0, self.size.1).into() })
            // Only the page's own origin may talk to the app (a frame or a page it navigated to can't)
            .with_ipc_handler(move |req| {
                if qsguard::is_origin(&req.uri().to_string(), scheme) {
                    if let Some(at) = loaded_at.lock().unwrap().take() {
                        crate::log(&format!("webview {scheme}: first message {} ms after load", at.elapsed().as_millis()));
                    }
                    post(page(req.body().clone()));
                }
            })
            // The page's own origin stays here, web and mail links open outside, anything else (file:, other
            // schemes, look-alike hosts such as qs.localhost.evil.com) goes nowhere
            .with_navigation_handler(move |url| match outside(qsguard::navigation(&url, scheme), links) {
                // (NavigationStarting: load_url's too)
                Nav::Allow => {
                    *shown.lock().unwrap() = (url != "about:blank").then_some(url);
                    true
                }
                Nav::External => {
                    *link_nav.lock().unwrap() = Some(Instant::now());
                    win::open_external(&url);
                    false
                }
                Nav::Deny => false,
            })
            .with_new_window_req_handler(move |url, _| {
                if outside(qsguard::external(&url), links) == Nav::External {
                    *link_new.lock().unwrap() = Some(Instant::now());
                    win::open_external(&url);
                }
                NewWindowResponse::Deny
            })
            .build_as_child(&Handle(self.hwnd));
        match built {
            Ok(wv) => {
                WEBVIEWS.set(WEBVIEWS.get() + 1);
                let_go_warm(true);
                crate::log(&format!("webview {scheme}: environment {env_ms} ms, webview {} ms", started.elapsed().as_millis()));
                drop_chord_keys(&wv);
                no_password_saving(&wv);
                if !SWEPT.replace(true) {
                    clear_kept(&wv.environment(), BROWSING_HISTORY | GENERAL_AUTOFILL | PASSWORD_AUTOSAVE | DISK_CACHE | CACHE_STORAGE);
                }
                on_failed(&wv, scheme, env_id, self.kind.failed);
                if let Some(drops) = self.kind.drops {
                    take_drops(&wv, scheme, drops);
                }
                self.webview = Some(wv);
                if look::zoom() != 1.0 {
                    self.zoom();
                }
            }
            Err(e) => {
                crate::log(&format!("webview: {e}"));
                // The shared environment may be dead (its browser process exited while another panel held a
                // WebView): one more try on a new one
                if retry {
                    ENV.with(|v| *v.borrow_mut() = Env::None);
                    self.build_webview(false, focus);
                }
            }
        }
    }

    pub fn set_view(&self, view: &str) {
        *self.view.lock().unwrap() = view.to_string();
    }

    pub fn set_theme(&self, theme: &str) {
        *self.theme.lock().unwrap() = theme.to_string();
    }

    pub fn set_text_size(&self, size: &str) {
        *self.text_size.lock().unwrap() = size.to_string();
    }

    pub fn set_font(&self, font: &str) {
        *self.font.lock().unwrap() = font.to_string();
    }

    pub fn set_favicons(&self, on: bool) {
        *self.favicons.lock().unwrap() = if on { "on" } else { "off" }.to_string();
    }

    pub fn set_openui(&self, on: bool) {
        *self.openui.lock().unwrap() = on;
    }

    pub fn set_calm(&self, on: bool) {
        *self.calm.lock().unwrap() = on;
    }

    pub fn dir(&self) -> PathBuf {
        self.dir.lock().unwrap().clone()
    }

    // `page`: an answer page's path, or a page of the kind's own files by its name. Returns false when there's no WebView
    // to show it in.
    pub fn load(&mut self, page: &Path) -> bool {
        self.ensure_webview();
        let (Some(dir), Some(name), Some(wv)) = (page.parent(), page.file_name(), &self.webview) else { return false };
        *self.dir.lock().unwrap() = dir.to_path_buf();
        let url = format!("{}/{}{}", self.origin(), percent_encode(&name.to_string_lossy()), self.kind.query);
        // Never the page's name in the log: an answer's starts with its question
        if let Err(e) = wv.load_url(&url) {
            crate::log(&format!("load {}: {e}", self.origin()));
            return false;
        }
        // A page loading into a hidden panel still lays out and posts its height: the chat panel shows its window only
        // after the page's first height, which comes from ResizeObserver / requestAnimationFrame, and neither runs in an
        // invisible WebView
        self.wake();
        *self.loaded_at.lock().unwrap() = Some(Instant::now());
        true
    }

    // A kept page shown again: its next first message is timed from now, as after load()
    pub fn mark_load(&self) {
        *self.loaded_at.lock().unwrap() = Some(Instant::now());
    }

    // A page in the folder being shown, by its plain name (qsguard::page_name_ok)
    pub fn page_path(&self, name: &str) -> Option<PathBuf> {
        qsguard::page_name_ok(name).then(|| self.dir.lock().unwrap().join(name))
    }

    // Lets the page fade its content in (template.html, panel mode)
    pub fn reveal(&self) {
        self.script("window.qsPanelShow && window.qsPanelShow()");
    }

    // RustyFiles' look changed: the loaded page takes the new look.css, its old one gone once that is there, and its zoom
    pub fn relook(&self) {
        self.script(RELOOK);
        self.zoom();
    }

    // look::zoom, for the pages in px whose windows grow with them; the answer page's text is look.css's
    fn zoom(&self) {
        if let Some(wv) = self.webview.as_ref().filter(|_| !self.kind.template) {
            let _ = wv.zoom(look::zoom() as f64);
        }
    }

    pub fn script(&self, js: &str) {
        if let Some(wv) = &self.webview {
            let _ = wv.evaluate_script(js);
        }
    }

    // When the page last opened a link in the browser (the browser coming up isn't a click outside, answer.rs)
    pub fn link_opened(&self) -> Option<Instant> {
        *self.link_at.lock().unwrap()
    }

    pub fn forget_link(&self) {
        *self.link_at.lock().unwrap() = None;
    }

    pub fn focus(&self) {
        if let Some(wv) = &self.webview {
            let _ = wv.focus();
        }
    }

    // A page that takes seconds to come (a cold WebView on a slow PC): this window keeps the keyboard focus meanwhile
    // and holds what's typed (WM_CHAR, pure::hold_char) for take_keys, instead of an unready WebView dropping it
    pub fn hold_keys(&self) {
        if !held(self.hwnd, None) {
            HELD.with(|h| h.borrow_mut().push((self.hwnd.0 as isize, Vec::new())));
        }
    }

    pub fn holds_keys(&self) -> bool {
        held(self.hwnd, None)
    }

    // What was typed since hold_keys (None: it wasn't holding); the focus may go on to the page from now on
    pub fn take_keys(&self) -> Option<String> {
        HELD.with(|h| {
            let mut h = h.borrow_mut();
            let at = h.iter().position(|(w, _)| *w == self.hwnd.0 as isize)?;
            Some(String::from_utf16_lossy(&h.remove(at).1))
        })
    }

    pub fn place(&mut self, r: RECT) {
        // Topmost when it comes up; once shown, a resize (each streamed height) keeps its place, so a ring opened over
        // it stays above
        if self.kind.topmost && !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            win::place(self.hwnd, &r);
        } else {
            win::move_to(self.hwnd, &r);
        }
        self.size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        if let Some(wv) = &self.webview {
            let _ = wv.set_bounds(Rect { position: PhysicalPosition::new(0, 0).into(), size: PhysicalSize::new(self.size.0, self.size.1).into() });
        }
    }

    pub fn show(&self, visible: bool) {
        if visible {
            self.wake();
        }
        win::show(self.hwnd, visible);
        if !visible {
            *self.url.lock().unwrap() = None; // a closed panel never gets its old page back (recover)
            if let Some(wv) = &self.webview {
                let _ = wv.set_visible(false);
                let _ = wv.load_url("about:blank");
            }
        }
    }

    // Hidden with the page as it is: it keeps its state and its scripts keep running, but it stops drawing (Low is
    // best-effort; never TrySuspend as well: Microsoft says use one or the other)
    pub fn hide_keep(&self) {
        win::show(self.hwnd, false);
        if let Some(wv) = &self.webview {
            let _ = wv.set_visible(false);
            let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
        }
    }

    // Minimized or restored (Kind.minimized): the page stops or starts drawing, its memory level as it was
    pub fn set_drawn(&self, on: bool) {
        if let Some(wv) = &self.webview {
            let _ = wv.set_visible(on);
        }
    }

    // Back to Normal before it's shown
    fn wake(&self) {
        if let Some(wv) = &self.webview {
            let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
            let _ = wv.set_visible(true);
        }
    }

    // Its WebView is likely wanted soon: the browser starts ahead, in the same environment and profile (warm)
    pub fn warm(&self) {
        warm(self.hwnd, self.kind.private);
    }

    // History's Clear all: everything WebView2 holds, in this panel's profile and (an InPrivate panel) the kept one
    pub fn forget(&self) {
        let Some(wv) = &self.webview else { return };
        if let Err(e) = wv.clear_all_browsing_data() {
            crate::log(&format!("webview: clear: {e}"));
        }
        if self.kind.private {
            clear_kept(&wv.environment(), ALL_PROFILE);
        }
    }

    // Even without a WebView of its own: an environment whose WebView failed goes with the panel's idle drop
    pub fn drop_webview(&mut self) {
        if self.webview.take().is_some() {
            WEBVIEWS.set(WEBVIEWS.get() - 1);
        }
        *self.url.lock().unwrap() = None;
        if WEBVIEWS.get() == 0 {
            ENV.with(|e| *e.borrow_mut() = Env::None);
        }
    }

    // Its WebView's process died (Kind.failed): it's let go, and an `open` window loads the page it showed in a new one
    // (`query` in place of the page's own). One that can't (it failed again within RECOVER_GAP, or no WebView) is closed
    // as by Alt+F4 rather than left as empty glass.
    pub fn recover(&mut self, open: bool, query: Option<&str>) -> Recovery {
        let url = self.url.lock().unwrap().take();
        // The dead one goes after its successor is made: at 0 WebViews the environment would be let go, and a page's
        // crash would restart a healthy browser process too (an exited browser's was let go already: on_failed)
        let dead = self.webview.take();
        let done = match url.filter(|_| open) {
            Some(url) => self.reload(&url, query),
            None => Recovery::Dropped,
        };
        if dead.is_some() {
            WEBVIEWS.set(WEBVIEWS.get() - 1);
        }
        drop(dead);
        if WEBVIEWS.get() == 0 {
            ENV.with(|e| *e.borrow_mut() = Env::None);
        }
        if done == Recovery::Closed {
            post((self.kind.close)());
        }
        done
    }

    fn reload(&mut self, url: &str, query: Option<&str>) -> Recovery {
        let now = Instant::now();
        if !may_recover(self.recovered_at, now) {
            crate::log(&format!("webview {}: failed again, closed", self.kind.scheme));
            return Recovery::Closed;
        }
        self.recovered_at = Some(now);
        self.ensure_webview();
        let Some(wv) = &self.webview else { return Recovery::Closed };
        let url = match query {
            Some(q) => format!("{}{q}", url.split(['?', '#']).next().unwrap_or_default()),
            None => url.to_string(),
        };
        if let Err(e) = wv.load_url(&url) {
            crate::log(&format!("load {}: {e}", self.origin()));
            return Recovery::Closed;
        }
        self.wake();
        // Minimized, it stays undrawn until it's restored (Kind.minimized)
        if unsafe { IsIconic(self.hwnd) }.as_bool() {
            self.set_drawn(false);
        }
        *self.loaded_at.lock().unwrap() = Some(Instant::now());
        Recovery::Reloaded
    }
}

// What Panel::recover did. Dropped: there was no page to load again (a closed window, or one still waiting for its
// page); Closed: it couldn't load it, and the window's close is posted.
#[derive(PartialEq)]
pub enum Recovery {
    Reloaded,
    Dropped,
    Closed,
}

// A page that kills its process on every load would otherwise be rebuilt forever
fn may_recover(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.duration_since(t) >= RECOVER_GAP)
}

// The failures that leave the page dead, as the log's words; None: a process WebView2 restarts itself (a frame's
// renderer, GPU, utility, sandbox helper)
fn failed_word(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Option<&'static str> {
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Some("browser process exited"),
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Some("page process exited"),
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => Some("page not responding"),
        _ => None,
    }
}

// A dead or hung page goes to its owner (Kind.failed), posted: the WebView is never dropped inside its own event (which
// comes on this, the UI, thread). An exited browser's environment is let go only while it is still this WebView's, so a
// later panel's handler can't clear one made since.
fn on_failed(wv: &WebView, scheme: &'static str, env: usize, failed: fn(&mut App)) {
    let mut posted = false;
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe { args.ProcessFailedKind(&mut kind)? };
        let Some(word) = failed_word(kind) else { return Ok(()) };
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            ENV.with(|e| {
                let mut e = e.borrow_mut();
                if matches!(&*e, Env::Ready(r) if r.as_raw() as usize == env) {
                    *e = Env::None;
                }
            });
        }
        // Once per WebView: a hung page may be reported again before its owner lets it go
        if !std::mem::replace(&mut posted, true) {
            crate::log(&format!("webview {scheme}: {word}"));
            post(Msg::Call(Box::new(failed)));
        }
        Ok(())
    }));
    let mut token = 0i64;
    if let Err(e) = unsafe { wv.webview().add_ProcessFailed(&handler, &mut token) } {
        crate::log(&format!("webview: no process failed handler: {e}"));
    }
}

// A link out of the page, for a kind without links (Kind.links): nowhere
fn outside(nav: Nav, links: bool) -> Nav {
    if nav == Nav::External && !links {
        Nav::Deny
    } else {
        nav
    }
}

// A hotkey held over the page (Alt+0 in the composer) reaches it too, as raw input can't swallow it: its trigger key's
// downs and ups are marked handled so the page never sees them (Alt+key and F-keys arrive as accelerators)
fn drop_chord_keys(wv: &WebView) {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut vk = 0u32;
        unsafe { args.VirtualKey(&mut vk)? };
        if hook::chord_vk(vk as u16) {
            unsafe { args.SetHandled(true)? };
        }
        Ok(())
    }));
    let mut token = 0i64;
    if let Err(e) = unsafe { wv.controller().add_AcceleratorKeyPressed(&handler, &mut token) } {
        crate::log(&format!("webview: no accelerator handler: {e}"));
    }
}

// wry turns off only general autofill; nothing typed is offered for saving as a password either
fn no_password_saving(wv: &WebView) {
    let off = unsafe { wv.webview().Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()).and_then(|s| s.SetIsPasswordAutosaveEnabled(false)) };
    if let Err(e) = off {
        crate::log(&format!("webview: password autosave: {e}"));
    }
}

// Clears `kinds` from the kept profile (%LOCALAPPDATA%\Rondell\WebView2) through a WebView of its own, closed once
// done: it needs no other panel open (the chat panel is InPrivate) and reloads none. Its window is a top-level one never
// shown: in a panel it would be that panel's first child, which the panel's WM_SETFOCUS hands focus to.
fn clear_kept(env: &ICoreWebView2Environment, kinds: COREWEBVIEW2_BROWSING_DATA_KINDS) {
    let host = match unsafe { CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, None, None) }
    {
        Ok(h) => h,
        Err(e) => {
            crate::log(&format!("webview: clear: {e}"));
            return;
        }
    };
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |code, controller| {
        let Some(controller) = controller else {
            if let Err(e) = code {
                crate::log(&format!("webview: clear: {e}"));
            }
            unsafe { DestroyWindow(host)? };
            return Ok(());
        };
        let close = controller.clone();
        let cleared = unsafe {
            code.and_then(|()| controller.SetIsVisible(false))
                .and_then(|()| controller.CoreWebView2())
                .and_then(|w| w.cast::<ICoreWebView2_13>())
                .and_then(|w| w.Profile())
                .and_then(|p| p.cast::<ICoreWebView2Profile2>())
                .and_then(|p| {
                    p.ClearBrowsingData(
                        kinds,
                        &ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                            let _ = close.Close();
                            DestroyWindow(host)
                        })),
                    )
                })
        };
        if let Err(e) = cleared {
            crate::log(&format!("webview: clear: {e}"));
            unsafe {
                let _ = controller.Close();
                DestroyWindow(host)?;
            }
        }
        Ok(())
    }));
    if let Err(e) = unsafe { env.CreateCoreWebView2Controller(host, &handler) } {
        crate::log(&format!("webview: clear: {e}"));
        let _ = unsafe { DestroyWindow(host) };
    }
}

// The page's drop handler posts "drop:<token>" with the drop's files (chrome.webview.postMessageWithAdditionalObjects,
// synchronously in the handler: after an await the list is empty); each arrives as an ICoreWebView2File whose Path is
// the file's (a folder's, a .lnk's own). Only the page's own origin counts, as for wry's ipc handler, which gets the same
// message too and ignores it.
fn take_drops(wv: &WebView, scheme: &'static str, drops: fn(String, Vec<PathBuf>) -> Msg) {
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut source, mut text) = (PWSTR::null(), PWSTR::null());
        unsafe {
            args.Source(&mut source)?;
            args.TryGetWebMessageAsString(&mut text)?;
        }
        let (source, text) = (take_pwstr(source), take_pwstr(text));
        if !text.starts_with("drop:") || !qsguard::is_origin(&source, scheme) {
            return Ok(());
        }
        let objects = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>().and_then(|a| unsafe { a.AdditionalObjects() })?;
        let mut n = 0u32;
        unsafe { objects.Count(&mut n)? };
        let mut paths = Vec::new();
        for i in 0..n {
            let Ok(file) = unsafe { objects.GetValueAtIndex(i) }.and_then(|o| o.cast::<ICoreWebView2File>()) else { continue };
            let mut p = PWSTR::null();
            if unsafe { file.Path(&mut p) }.is_ok() {
                let p = take_pwstr(p);
                if !p.is_empty() {
                    paths.push(PathBuf::from(p));
                }
            }
        }
        post(drops(text, paths));
        Ok(())
    }));
    let mut token = 0i64;
    if let Err(e) = unsafe { wv.webview().add_WebMessageReceived(&handler, &mut token) } {
        crate::log(&format!("webview: no drop handler: {e}"));
    }
}

// Quick Search (template): pages by plain name from the answers folder, re-rendered with the template so pages saved by
// older versions still work (a page without its qs-data is never served as it is), and lib/ (scripts, fonts) beside the
// template. Settings and notes: plain file names that `files` allows. Everything but the answer pages comes from the
// exe's own files (assets.rs, `assets` their folder). Nothing else is reachable (qsguard).
fn serve(
    dir: &Path,
    assets: &str,
    template: bool,
    marks: &[(&str, String)],
    csp: &str,
    files: fn(&str) -> bool,
    url_path: &str,
) -> Response<Cow<'static, [u8]>> {
    let name = percent_decode(url_path);
    let own = |path: String| crate::assets::get(&path).map(|b| (path, Cow::Borrowed(b)));
    // The file's name (for its type) and its bytes
    let found = if name == if template { "/lib/look.css" } else { "/look.css" } {
        Some(("look.css".into(), Cow::Owned(look::css().into_bytes())))
    } else if template {
        match qsguard::served(&name) {
            Served::Page(n) => std::fs::read(dir.join(&n))
                .ok()
                .and_then(|b| with_template(&b, crate::assets::text(&format!("{assets}/template.html"))?, marks))
                .map(|b| (n, Cow::Owned(b))),
            Served::Lib(parts) => own(format!("{assets}/lib/{}", parts.join("/"))),
            Served::Shared(n) => own(format!("settings/{n}")),
            Served::Missing => None,
        }
    } else {
        let n = name.trim_start_matches('/');
        (qsguard::plain_name(n) && files(n)).then(|| format!("{assets}/{n}")).and_then(own)
    };
    match found {
        Some((f, bytes)) => {
            let mime = qsguard::mime(&f);
            let mut r = Response::builder().header("Content-Type", mime).header("Cache-Control", "no-store").header("X-Content-Type-Options", "nosniff");
            if mime.starts_with("text/html") {
                r = r.header("Content-Security-Policy", csp);
            }
            r.body(bytes).unwrap()
        }
        None => Response::builder().status(404).body(Cow::Borrowed(&b"not found"[..])).unwrap(),
    }
}

// (tests/rustyfiles-look.test.js runs it too)
const RELOOK: &str = r#"(() => {
  const old = [...document.querySelectorAll('link[href*="look.css"]')], last = old.at(-1);
  if (!last) return;
  const next = last.cloneNode();
  next.href = last.href.split('?')[0] + '?' + Date.now();
  next.onload = () => { old.forEach((l) => l.remove()); dispatchEvent(new Event('look')); };
  last.after(next);
})()"#;

fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // bytes, not &s[..]: a '%' before a multi-byte character must not split it (a panic)
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// None: not a page this app wrote (no qs-data), or a template without its slot
fn with_template(page: &[u8], tpl: &str, marks: &[(&str, String)]) -> Option<Vec<u8>> {
    const OPEN: &str = r#"<script type="application/json" id="qs-data">"#;
    let text = std::str::from_utf8(page).ok()?;
    let start = text.find(OPEN)? + OPEN.len();
    let len = text[start..].find("</script>")?;
    if !tpl.contains("__QS_DATA__") {
        return None;
    }
    let tpl = marks.iter().fold(tpl.to_string(), |t, (mark, value)| t.replacen(mark, value, 1));
    Some(tpl.replacen("__QS_DATA__", &text[start..start + len], 1).into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(kind: &Kind, dir: &Path, marks: &[(&str, String)], path: &str) -> Response<Cow<'static, [u8]>> {
        serve(dir, kind.assets, kind.template, marks, kind.csp, kind.files, path)
    }

    fn csp_of<'a>(r: &'a Response<Cow<'static, [u8]>>) -> Option<&'a str> {
        r.headers().get("Content-Security-Policy").and_then(|v| v.to_str().ok())
    }

    // The page's own meta tag policy
    fn meta_csp(html: &str) -> &str {
        const OPEN: &str = r#"http-equiv="Content-Security-Policy" content=""#;
        let at = html.find(OPEN).unwrap() + OPEN.len();
        &html[at..at + html[at..].find('"').unwrap()]
    }

    // The files a page or style sheet names: src="…", href="…", url(…), never data: or web addresses
    fn named(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for open in ["src=\"", "href=\"", "url("] {
            for (at, _) in text.match_indices(open) {
                let rest = text[at + open.len()..].trim_start_matches(['"', '\'']);
                let name = &rest[..rest.find(['"', '\'', ')']).unwrap()];
                if !name.is_empty() && !name.contains(':') && !name.starts_with('#') {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    #[test]
    fn pages_are_served_through_the_template_with_a_csp() {
        let dir = std::env::temp_dir().join(format!("rondell-serve-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("lib")).unwrap();
        std::fs::write(dir.join("a.html"), r#"<p>old</p><script type="application/json" id="qs-data">{"q":1}</script>"#).unwrap();
        std::fs::write(dir.join("raw.html"), "<script>window.ipc.postMessage('x')</script>").unwrap();
        std::fs::write(dir.join("lib").join("qs-page.js"), "copy").unwrap();
        let body = &crate::answer::BODY;
        let marks = [("__QS_VIEW__", "simple".to_string())];
        let qs = |path: &str| get(body, &dir, &marks, path);
        let r = qs("/a.html");
        assert_eq!(r.status(), 200);
        let tpl = crate::assets::text(crate::assets::TEMPLATE).unwrap();
        let page = String::from_utf8(r.body().to_vec()).unwrap();
        assert!(page.starts_with(&tpl[..tpl.find("__QS_VIEW__").unwrap()]) && page.contains(r#"data-view="simple""#));
        assert!(page.contains(r#"<script type="application/json" id="qs-data">{"q":1}</script>"#) && !page.contains("<p>old</p>"));
        assert_eq!(csp_of(&r), Some(body.csp));
        // An .html in the answers folder that this app didn't write (no qs-data) is never served as it is
        assert_eq!(qs("/raw.html").status(), 404);
        // lib/ is the exe's own, never a copy in the answers folder
        let js = qs("/lib/qs-page.js");
        assert_eq!((js.status().as_u16(), &js.body()[..]), (200, crate::assets::get("quicksearch/lib/qs-page.js").unwrap()));
        assert_eq!(csp_of(&js), None);
        // The shared menu comes from the Settings page's files; other Settings files stay out
        assert_eq!(&qs("/lib/menu.js").body()[..], crate::assets::get("settings/menu.js").unwrap());
        for out in ["/lib/settings.css", "/lib/controls.js", "/lib/../template.html", "/template.html", "/lib/licenses/katex.LICENSE", "/lib/README.md"] {
            assert_eq!(qs(out).status(), 404, "{out}");
        }
        // Settings: plain files from its own, its policy on the page; nothing from the folder load() named
        let settings = |path: &str| get(&crate::settings::PAGE, &dir, &[], path);
        let s = settings("/index.html");
        assert_eq!((s.status().as_u16(), csp_of(&s)), (200, Some(crate::settings::PAGE.csp)));
        assert_eq!(&s.body()[..], crate::assets::get("settings/index.html").unwrap());
        assert_eq!(settings("/mock.js").status(), 404, "the mock host isn't in the exe");
        for out in
            ["/a.html", "/raw.html", "/icons-LICENSE.txt", "/../QuickSearch/template.html", "/..%5Cindex.html", "/lib/menu.js", "/sub/index.html", "/index.htm"]
        {
            assert_eq!(settings(out).status(), 404, "{out}");
        }
        // Notes: only the files its kind allows
        let notes = |path: &str| get(&crate::notes::PAGE, &dir, &[], path).status().as_u16();
        assert_eq!((notes("/notes.html"), notes("/menu.css"), notes("/index.html"), notes("/raw.html"), notes("/lib/qs-page.js")), (200, 200, 404, 404, 404));
        assert_eq!(csp_of(&get(&crate::notes::PAGE, &dir, &[], "/notes.html")), Some(crate::notes::PAGE.csp));
        // The clipboard panel: only its own files and the shared styles
        let clip = |path: &str| get(&crate::clip_panel::PAGE, &dir, &[], path).status().as_u16();
        assert_eq!(
            (clip("/clip.html"), clip("/settings.css"), clip("/notes.html"), clip("/index.html"), clip("/raw.html"), clip("/menu.js")),
            (200, 200, 404, 404, 404, 404)
        );
        assert_eq!(csp_of(&get(&crate::clip_panel::PAGE, &dir, &[], "/clip.html")), Some(crate::clip_panel::PAGE.csp));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The exe runs with no page files beside it: each page, every file it names and every one its scripts load later is
    // served from the exe's own files; each page's header policy is its meta tag's (T8, T38, N44)
    #[test]
    fn every_page_file_is_in_the_exe() {
        let none = Path::new(r"\\?\no-such-folder");
        let (settings, notes, clip) = (&crate::settings::PAGE, &crate::notes::PAGE, &crate::clip_panel::PAGE);
        let text = |p: &str| crate::assets::text(p).unwrap_or_else(|| panic!("{p}"));
        let css = named(text("settings/settings.css"));
        assert!(css.iter().filter(|n| n.ends_with(".woff2")).count() >= 4 && css.contains(&"menu.css".to_string()));
        // base.js's icon libraries (ICON_LIBS), loaded when a pill wears one
        let base = text("settings/base.js");
        let libs: Vec<String> =
            base.match_indices("file: '").map(|(at, _)| base[at + 7..].split('\'').next().unwrap().to_string()).filter(|f| f.ends_with(".js")).collect();
        assert_eq!(libs.len(), 3);
        for (kind, page) in [(settings, "index.html"), (notes, "notes.html"), (clip, "clip.html")] {
            let html = text(&format!("settings/{page}"));
            assert_eq!(meta_csp(html), kind.csp, "{page}");
            let mut files = named(html);
            files.extend(css.iter().filter(|n| *n == "menu.css" || n.ends_with(".woff2")).cloned());
            if page == "index.html" {
                files.extend(css.iter().cloned().chain(libs.iter().cloned()));
            }
            assert!(files.len() > 3, "{page}");
            for f in [page.to_string()].iter().chain(&files) {
                let r = get(kind, none, &[], &format!("/{f}"));
                assert_eq!(r.status(), 200, "{page}: {f}");
                assert_eq!(csp_of(&r).is_some(), f.ends_with(".html"), "{f}");
            }
        }
        // The answer page: the template's files and what qs-page.js loads later (KaTeX, Mermaid, OpenUI), all "../lib/…"
        let tpl = text(crate::assets::TEMPLATE);
        assert_eq!(meta_csp(tpl), crate::answer::BODY.csp);
        let qs_page = text("quicksearch/lib/qs-page.js");
        let later = qs_page.match_indices("\"../lib/").map(|(at, _)| qs_page[at + 1..].split('"').next().unwrap().to_string());
        let files: Vec<String> = named(tpl).into_iter().chain(later).collect();
        assert!(files.len() > 15 && files.iter().all(|f| f.starts_with("../lib/")), "{files:?}");
        for f in files {
            let r = get(&crate::answer::BODY, none, &[], &f[2..]);
            assert_eq!((r.status().as_u16(), csp_of(&r)), (200, None), "{f}");
        }
        // katex.min.css's fonts: the woff2 ones (its .woff and .ttf fallbacks are never fetched)
        for f in named(text("quicksearch/lib/katex.min.css")).iter().filter(|f| f.ends_with(".woff2")) {
            assert_eq!(get(&crate::answer::BODY, none, &[], &format!("/lib/{f}")).status(), 200, "{f}");
        }
    }

    // A font name made to break out (a quote, a tag, the data's mark) stays inside data-font; the data goes in its slot
    #[test]
    fn a_font_name_cannot_leave_its_attribute() {
        let tpl = r#"<html data-font="__QS_FONT__"><script type="application/json" id="qs-data">__QS_DATA__</script></html>"#;
        let page = br#"<script type="application/json" id="qs-data">{"q":1}</script>"#;
        let marks = [("__QS_FONT__", crate::pure::attr_escape(r#"x" onload="a"><b>__QS_DATA__"#))];
        let body = String::from_utf8(with_template(page, tpl, &marks).unwrap()).unwrap();
        assert_eq!(
            body,
            r#"<html data-font="x&#x22; onload&#x3D;&#x22;a&#x22;&#x3E;&#x3C;b&#x3E;&#x5F;&#x5F;QS&#x5F;DATA&#x5F;&#x5F;"><script type="application/json" id="qs-data">{"q":1}</script></html>"#
        );
        // and the real template has the slot
        assert!(crate::assets::text(crate::assets::TEMPLATE).unwrap().contains(r#"data-font="__QS_FONT__""#));
    }

    // The notes page opens no link: web and mail go nowhere, as a navigation and as a new window; the answer panel and
    // Settings still open them outside
    #[test]
    fn only_kinds_with_links_open_them() {
        const { assert!(!crate::notes::PAGE.links && crate::answer::BODY.links && crate::settings::PAGE.links) };
        for url in ["https://example.com/", "http://a.b/", "mailto:a@b.c"] {
            assert_eq!(outside(qsguard::navigation(url, "notes"), false), Nav::Deny, "{url}");
            assert_eq!(outside(qsguard::external(url), false), Nav::Deny, "{url}");
            assert_eq!(outside(qsguard::external(url), true), Nav::External, "{url}");
        }
        assert_eq!(outside(qsguard::navigation("http://notes.localhost/notes.html", "notes"), false), Nav::Allow);
        assert_eq!(outside(qsguard::navigation("file:///C:/x.html", "qs"), true), Nav::Deny);
    }

    // Only a browser that exited and a page process that exited or hung leave the page dead; WebView2 restarts the rest
    #[test]
    fn only_dead_or_hung_pages_are_recovered() {
        assert!(failed_word(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED).is_some());
        assert!(failed_word(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED).is_some());
        assert!(failed_word(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE).is_some());
        // frame renderer, utility, sandbox helper, GPU, PPAPI plugin and broker, unknown
        for k in [3, 4, 5, 6, 7, 8, 9] {
            assert_eq!(failed_word(COREWEBVIEW2_PROCESS_FAILED_KIND(k)), None, "{k}");
        }
    }

    // A page failing again within 30 s of its reload is left closed: a crash on every load never rebuilds forever
    #[test]
    fn a_second_failure_within_30_s_is_left_closed() {
        let now = Instant::now();
        assert!(may_recover(None, now));
        assert!(!may_recover(Some(now), now + Duration::from_secs(29)));
        assert!(may_recover(Some(now), now + RECOVER_GAP));
        assert!(may_recover(Some(now), now + Duration::from_secs(120)));
    }

    // Edge's component updater, Windows account lookup and wrong-password logon (#5722) stay off in every WebView2
    #[test]
    fn edge_services_are_off() {
        let args: Vec<&str> = ARGS.split_whitespace().collect();
        assert!(args.contains(&"--disable-component-update"), "{ARGS}");
        let features: Vec<&str> = args.iter().filter_map(|a| a.strip_prefix("--disable-features=")).collect();
        assert_eq!(features.len(), 1, "Chromium reads only the last --disable-features: {ARGS}");
        let off: Vec<&str> = features[0].split(',').collect();
        for f in ["msOneAuthWAM", "msSmartScreenProtection", "AutofillAiWalletPrivatePasses"] {
            assert!(off.contains(&f), "{f} in {ARGS}");
        }
    }

    // The chat panel's pages (named from the question) and the clipboard panel's copies (N116) never reach the kept
    // profile; Settings and the notes keep it
    #[test]
    fn only_the_chat_and_clipboard_panels_are_in_private() {
        const { assert!(crate::answer::BODY.private && crate::clip_panel::PAGE.private) };
        const { assert!(!crate::settings::PAGE.private && !crate::notes::PAGE.private) };
    }

    // A cold clipboard panel: its page said "ready" (the keys held no more) but hasn't the focus yet; an Esc then still
    // closes it and gives the keyboard back, as on a warm one. Other panels only while they hold the keys.
    #[test]
    fn a_clipboard_panels_window_closes_on_esc_held_or_not() {
        assert!(esc_closes(&crate::clip_panel::PAGE, false) && esc_closes(&crate::clip_panel::PAGE, true));
        for kind in [&crate::notes::PAGE, &crate::answer::BODY, &crate::settings::PAGE] {
            assert!(!esc_closes(kind, false) && esc_closes(kind, true));
        }
    }

    // A note window whose page is still coming keeps what's typed into it (its WM_CHARs), until take_keys
    #[test]
    fn a_window_holds_keys_till_its_page_is_ready() {
        use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
        let page = Panel::new(&crate::notes::PAGE).unwrap();
        let typing = |text: &str| {
            for c in text.encode_utf16() {
                unsafe { SendMessageW(page.hwnd, WM_CHAR, Some(WPARAM(c as usize)), None) };
            }
        };
        typing("lost");
        assert_eq!(page.take_keys(), None, "not holding: nothing kept");
        page.hold_keys();
        page.hold_keys();
        typing("Hi\u{8}i\rПри 😀");
        assert_eq!(page.take_keys().as_deref(), Some("Hi\nПри 😀"));
        typing("after");
        assert_eq!(page.take_keys(), None, "taken: it holds no more");
        unsafe { DestroyWindow(page.hwnd).unwrap() };
    }

    // Runs this thread's messages (WebView2's callbacks come through them) until `done` or `max`
    fn pump_until(max: Duration, done: impl Fn() -> bool) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE};
        let until = Instant::now() + max;
        loop {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            if done() || Instant::now() >= until {
                return done();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // The test's WebView2 processes (its own data folder): their types and private MB
    fn procs(when: &str) {
        let dir = crate::paths::local_dir().to_string_lossy().to_string();
        let ps = format!(
            "Get-CimInstance Win32_Process -Filter \"name='msedgewebview2.exe'\" | Where-Object {{ $_.CommandLine -like '*{dir}*' }} | \
             ForEach-Object {{ $t = if ($_.CommandLine -match '--type=([a-z-]+)') {{ $Matches[1] }} else {{ 'browser' }}; '{{0}}:{{1:N0}}' -f $t, ($_.PrivatePageCount / 1MB) }}"
        );
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).output().unwrap();
        let list = String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>().join(" ");
        println!("  {when}: {list}");
    }

    // What the first chat panel after idle still pays, part by part, against a panel opened again within the minute
    // (cargo test chat_panel_open_times -- --ignored --nocapture; WebView2 runs in the test's own data folder)
    #[test]
    #[ignore]
    fn chat_panel_open_times() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("rondell-open-times-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = dir.join("a.html");
        std::fs::write(&page, r#"<script type="application/json" id="qs-data">{"kind":"answer","question":"hello","answer":"Hello **there**: a short answer with `code`."}</script>"#).unwrap();
        let first = |p: &mut Panel| {
            let t = Instant::now();
            assert!(p.load(&page));
            assert!(pump_until(Duration::from_secs(20), || p.loaded_at.lock().unwrap().is_none()), "no first message");
            t.elapsed().as_millis()
        };
        let made = |p: &mut Panel| {
            let t = Instant::now();
            p.ensure_webview();
            assert!(p.webview.is_some());
            t.elapsed().as_millis()
        };
        let r = RECT { left: 0, top: 0, right: 600, bottom: 400 };
        for round in 1..=3 {
            let (mut a, mut b) = (Panel::new(&crate::answer::BODY).unwrap(), Panel::new(&crate::answer::BODY).unwrap());
            a.place(r);
            b.place(r);
            // Without panel.keepReady: the ring's warm controller holds the browser; the panel's WebView is made and its page loads
            let t = Instant::now();
            warm(a.hwnd, true);
            assert!(pump_until(Duration::from_secs(30), || WARM.with(|w| w.borrow().as_ref().is_some_and(|w| w.1.is_some()))));
            let browser = t.elapsed().as_millis();
            pump_until(Duration::from_secs(2), || false);
            procs("warm controller held");
            let (a_made, a_first) = (made(&mut a), first(&mut a));
            procs("one chat page");
            // A second fresh WebView while a chat page runs in the same InPrivate session
            let (b_made, b_first) = (made(&mut b), first(&mut b));
            // Opened again within the minute: its WebView kept, blanked at the close
            a.show(false);
            b.show(false);
            pump_until(Duration::from_secs(1), || false);
            let kept = first(&mut a);
            println!(
                "round {round}: warm browser {browser} ms | first panel: webview {a_made} + first message {a_first} ms | \
                 fresh webview beside a live page: {b_made} + {b_first} ms | kept webview: first message {kept} ms"
            );
            a.drop_webview();
            b.drop_webview();
            unsafe {
                DestroyWindow(a.hwnd).unwrap();
                DestroyWindow(b.hwnd).unwrap();
            }
            // The browser exits once nothing holds it: the next round starts cold
            pump_until(Duration::from_secs(6), || false);
            // Kept ready (panel.keepReady): parked cold as at start, then idle; the open makes no WebView
            let mut c = Panel::new(&crate::answer::BODY).unwrap();
            c.place(r);
            let t = Instant::now();
            c.park();
            let parked = t.elapsed().as_millis();
            pump_until(Duration::from_secs(3), || false);
            procs("parked");
            let (c_made, c_first) = (made(&mut c), first(&mut c));
            // Closed and parked again: the next open
            c.show(false);
            c.park();
            pump_until(Duration::from_secs(3), || false);
            procs("parked after a close");
            let again = first(&mut c);
            println!("round {round}: kept ready: park {parked} ms | open: webview {c_made} + first message {c_first} ms | after a close: {again} ms");
            c.drop_webview();
            unsafe { DestroyWindow(c.hwnd).unwrap() };
            pump_until(Duration::from_secs(6), || false);
        }
    }

    // Kept ready: park makes the WebView once, hidden; a load and a close reuse it; warm (the ring's) starts nothing
    // meanwhile; dropping it lets the browser go
    #[test]
    fn a_parked_webview_is_reused_till_dropped() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("rondell-park-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = dir.join("a.html");
        std::fs::write(&page, r#"<script type="application/json" id="qs-data">{"kind":"answer","question":"hi","answer":"Hi"}</script>"#).unwrap();
        let mut p = Panel::new(&crate::answer::BODY).unwrap();
        // Off every screen: it's really shown, and no one sees it
        p.place(RECT { left: -32000, top: -32000, right: -31600, bottom: -31700 });
        let raw = |p: &Panel| p.webview.as_ref().map(|w| w.controller().as_raw() as usize);
        // The WebView's own visibility and memory level
        let state = |p: &Panel| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW};
            let wv = p.webview.as_ref().unwrap();
            let (mut shown, mut level) = (Default::default(), Default::default());
            unsafe {
                wv.controller().IsVisible(&mut shown).unwrap();
                wv.webview().cast::<ICoreWebView2_19>().unwrap().MemoryUsageTargetLevel(&mut level).unwrap();
            }
            (shown.as_bool(), level == COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)
        };
        win::show(p.hwnd, true);
        p.park();
        let Some(made) = raw(&p) else {
            // No WebView2 runtime on this PC: nothing to park
            unsafe { DestroyWindow(p.hwnd).unwrap() };
            return;
        };
        assert_eq!(WEBVIEWS.get(), 1);
        assert!(!unsafe { IsWindowVisible(p.hwnd) }.as_bool(), "parked: its window hidden");
        assert_eq!(state(&p), (false, true), "parked: the WebView invisible, at Low");
        p.park();
        assert_eq!((WEBVIEWS.get(), raw(&p)), (1, Some(made)), "parked again: no second WebView");
        warm(p.hwnd, true);
        assert!(WARM.with(|w| w.borrow().is_none()), "a parked WebView holds the browser: no warm controller");
        assert!(p.load(&page));
        assert!(pump_until(Duration::from_secs(20), || p.loaded_at.lock().unwrap().is_none()), "no first message");
        assert_eq!(raw(&p), Some(made), "the open loads into the parked WebView");
        assert_eq!(state(&p), (true, false), "loaded: visible, Normal (P4)");
        p.show(false);
        p.park();
        assert_eq!((WEBVIEWS.get(), raw(&p)), (1, Some(made)), "closed: parked again, the same one");
        assert_eq!(state(&p), (false, true), "parked again: invisible, at Low");
        p.drop_webview();
        assert_eq!(WEBVIEWS.get(), 0);
        assert!(ENV.with(|e| matches!(*e.borrow(), Env::None)), "dropped: the browser is let go");
        unsafe { DestroyWindow(p.hwnd).unwrap() };
        let _ = std::fs::remove_dir_all(&dir);
    }
}
