// Selection capture and typing: a press's copy, a late copy, the paste of a result, the keys step. The copy runs on a worker: it saves the clipboard, sends Ctrl+C (Ctrl+Insert
// in terminals) with the user's held modifiers released around it, waits for the clipboard's sequence number, puts the
// user's clipboard back and reports CoreMsg::Captured. The press session itself is hook.rs's.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, WPARAM},
        Graphics::Gdi::ClientToScreen,
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_HDROP, CF_UNICODETEXT},
            Threading::{AttachThreadInput, GetCurrentThreadId},
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyboardLayout, MapVirtualKeyW, SendInput, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
                KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC_EX, MOUSEEVENTF_ABSOLUTE,
                MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
                MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
                MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
            },
            Shell::{DragQueryFileW, HDROP},
            WindowsAndMessaging::{
                BringWindowToTop, EnumWindows, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetSystemMetrics,
                GetWindowThreadProcessId, IsIconic, IsWindow, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, WindowFromPoint, GA_ROOT, GUITHREADINFO,
                HTCAPTION, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTSYSMENU, SMTO_ABORTIFHUNG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                SM_YVIRTUALSCREEN, SW_RESTORE, WM_NCHITTEST,
            },
        },
    },
};

use super::{
    engine, hook,
    keys::{self, Key, Mods, SendItem, SendSpec, Side, Wheel},
    rings, send, site, spawn_job, CancelToken, CoreMsg, Practice, Press, PressId, Under,
};
use crate::{pure, store, win};

// What a press's copy came to (CoreMsg::Captured)
pub enum Captured {
    // The copy within the first wait, with the ring the rules give it (ring presses; a ring hotkey's own ring). late:
    // nothing came yet, so this is the nothing-selected press and its ring; a Late follows once text lands or 200 ms
    // (plus copyWaitMs) more have passed.
    First { press: Press, ring: Option<String>, asked_jev: bool, late: bool },
    // The late window closed: the text that landed and its ring, or None
    Late { id: PressId, press: Option<Press>, ring: Option<String>, asked_jev: bool },
    // The clipboard couldn't be used (another program holds it), or the copy failed
    Failed { id: PressId, error: String },
}

// Our window for the clipboard (with no owner, Windows refuses the data)
static OWNER: AtomicIsize = AtomicIsize::new(0);

pub fn set_owner(host: isize) {
    OWNER.store(host, Ordering::Relaxed);
}

fn owner() -> Option<HWND> {
    let h = OWNER.load(Ordering::Relaxed);
    (h != 0).then_some(HWND(h as _))
}

// The ring a press's copy comes with: none, the one the rules give the selection (the press's settings: its welcome
// practice's, else the user's), or a ring's own where its own rules match (rings::own_ring)
enum Pick {
    No,
    Rules,
    Own(String),
}

// Starts the copy for a press; trigger "" is a pill's own hotkey (no ring: one 250 ms wait, plus copyWaitMs). `ring`: a
// ring hotkey's ring, which comes with the press instead of the rules' when its own rules match (only its Jev or model
// rule holds the copy up).
// `target`: the window in front as the core took the press, the Press's target; `practice`: the welcome practice the
// press got (Core::practice_for), on every Press it makes; `cursor`: where the press began (the Press's `at`, `under`).
// The Press comes back as CoreMsg::Captured.
pub fn begin(id: PressId, trigger: &str, ring: Option<String>, target: isize, practice: Option<Arc<Practice>>, cursor: (i32, i32)) {
    let trigger = trigger.to_string();
    let pick = match ring {
        Some(r) => Pick::Own(r),
        None if trigger.is_empty() => Pick::No,
        None => Pick::Rules,
    };
    if !spawn_job("copy", move || copy(id, target, practice, &trigger, pick, cursor)) {
        send(CoreMsg::Captured(Captured::Failed { id, error: "couldn't start the copy".into() }));
    }
}

// A mouse gesture's copy: one wait as for a pill's own hotkey; `rules`: the rules' ring for the press comes with it;
// `own`: a ring's own gesture's ring, where its own rules match
pub fn begin_gesture(id: PressId, target: isize, rules: bool, own: Option<String>, practice: Option<Arc<Practice>>, cursor: (i32, i32)) {
    let pick = match own {
        Some(r) => Pick::Own(r),
        None if rules => Pick::Rules,
        None => Pick::No,
    };
    if !spawn_job("copy", move || copy(id, target, practice, "", pick, cursor)) {
        send(CoreMsg::Captured(Captured::Failed { id, error: "couldn't start the copy".into() }));
    }
}

// Reports the copy's end once; a panic on the way still ends the press (Failed)
struct Report {
    id: PressId,
    done: bool,
}

impl Report {
    fn finish(&mut self, c: Captured) {
        self.done = true;
        send(CoreMsg::Captured(c));
    }
}

impl Drop for Report {
    fn drop(&mut self) {
        if !self.done {
            send(CoreMsg::Captured(Captured::Failed { id: self.id, error: "the copy failed".into() }));
        }
    }
}

// The user's clipboard, put back once (also when the copy panics)
struct Saved {
    formats: Option<Vec<(u32, Vec<u8>)>>,
    seq: u32,
    _copying: Copying,
}

// A press's Ctrl+C puts the selection on the clipboard, not a copy of the user's: clipboard history skips what it reads
// while one runs and for COPY_TAIL after it (a slow app's copy can land after the clipboard was put back)
static COPYING: std::sync::Mutex<(usize, Option<Instant>)> = std::sync::Mutex::new((0, None));
const COPY_TAIL: Duration = Duration::from_millis(700);

struct Copying;

impl Copying {
    fn new() -> Copying {
        COPYING.lock().unwrap_or_else(|e| e.into_inner()).0 += 1;
        Copying
    }
}

impl Drop for Copying {
    fn drop(&mut self) {
        let mut c = COPYING.lock().unwrap_or_else(|e| e.into_inner());
        *c = (c.0.saturating_sub(1), Some(Instant::now()));
    }
}

pub fn copying() -> bool {
    let c = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    c.0 > 0 || c.1.is_some_and(|t| t.elapsed() < COPY_TAIL)
}

impl Saved {
    // Only when the press changed the clipboard
    fn restore(&mut self) {
        if let Some(formats) = self.formats.take() {
            if unsafe { GetClipboardSequenceNumber() } != self.seq {
                put_back(&formats);
            }
        }
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        self.restore();
    }
}

// How long a press waits for the address bar's site (core/site.rs) once its copy landed or it's nothing selected
const SITE_WAIT: Duration = Duration::from_millis(25);

fn copy(id: PressId, target: isize, practice: Option<Arc<Practice>>, trigger: &str, pick: Pick, cursor: (i32, i32)) {
    let mut report = Report { id, done: false };
    let target = HWND(target as _);
    let app = win::process_image(target).and_then(|p| p.rsplit('\\').next().map(str::to_lowercase)).unwrap_or_default();
    let clip_text = read_clipboard().map(|(t, _, _)| t).unwrap_or_default(); // {clipboard}
    let formats = match save_clipboard() {
        Ok(f) => f,
        Err(e) => return report.finish(Captured::Failed { id, error: e }),
    };
    let seq = unsafe { GetClipboardSequenceNumber() };
    let mut saved = Saved { formats: Some(formats), seq, _copying: Copying::new() };
    let _ = send_front(match terminal(target, false) {
        Term::Insert => "^{Insert}",
        Term::Shift => "^+c",
        Term::No | Term::Editor | Term::Console => "^c",
    });

    let settings = practice.as_ref().map_or_else(store::snapshot, |p| p.settings.clone());
    // The address bar's site, read meanwhile on site.rs's worker; only while a rule or condition is for sites
    let reading = rings::site_used(&settings).then(|| site::request(target.0 as isize));
    let (monitor, under) = (cursor_monitor(cursor), under_cursor(cursor, rings::titlebar_used(&settings))); // while the app copies
                                                                                                            // `site`: the address bar's host, used when the copy names no page (new_press): text typed in the bar and not sent
                                                                                                            // mustn't replace the page the text came from
    let make = |raw: &str, files: Vec<PathBuf>, source: Option<String>, site: Option<String>| {
        let mut press = Press {
            practice: practice.clone(),
            cursor,
            monitor: Some(monitor.clone()),
            under: under.clone(),
            ..new_press(id, raw, &clip_text, files, source, target.0 as isize, &app)
        };
        if let Some(site) = site.filter(|_| press.site.is_empty()) {
            press.site = site;
        }
        press
    };
    let ring_for = |press: &Press| match &pick {
        Pick::No => (None, false),
        Pick::Rules => rings::rule_ring(&settings, press),
        Pick::Own(r) => rings::own_ring(&settings, r, press),
    };
    let rings = !trigger.is_empty();
    // Slow apps' extra time (settings copyWaitMs), on the late window and a pill hotkey's wait
    let extra = Duration::from_millis(store::copy_wait_ms(&store::snapshot()["copyWaitMs"]));
    // A pill's own hotkey waits as long as the ring's two waits together
    let first = match wait_copy(seq, if rings { Duration::from_millis(50) } else { Duration::from_millis(250) + extra }) {
        Ok(c) => c,
        Err(e) => {
            saved.restore();
            return report.finish(Captured::Failed { id, error: e });
        }
    };
    // The copy landed, or it's nothing selected: the bar's site if it comes within SITE_WAIT (make: the copy's page first)
    let site = reading.and_then(|r| r.wait(Instant::now() + SITE_WAIT));
    if first.is_some() || !rings {
        saved.restore();
        let (text, files, source) = first.unwrap_or_default();
        let press = make(&text, files, source, site);
        let (ring, asked_jev) = ring_for(&press);
        return report.finish(Captured::First { press, ring, asked_jev, late: false });
    }

    // Nothing yet: browsers playing video and Electron apps can take well over 50 ms to copy, so the nothing-selected
    // ring opens now and the text's ring takes over if text lands within 200 ms (plus copyWaitMs) more
    let nothing = make("", Vec::new(), None, site.clone());
    let (ring, _) = ring_for(&nothing);
    send(CoreMsg::Captured(Captured::First { press: nothing, ring, asked_jev: false, late: true }));
    let until = Instant::now() + Duration::from_millis(200) + extra;
    let landed = loop {
        let copied = unsafe { GetClipboardSequenceNumber() } != seq && has_copy();
        if !copied && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        // A line VS Code / Visual Studio copied from an empty selection is still nothing selected
        if !copied || empty_selection_copy() {
            break None;
        }
        match read_clipboard() {
            Ok(c) => break Some(c),
            Err(e) => {
                saved.restore();
                return report.finish(Captured::Failed { id, error: e });
            }
        }
    };
    saved.restore();
    let msg = match landed {
        Some((text, files, source)) => {
            let press = make(&text, files, source, site);
            let (ring, asked_jev) = ring_for(&press);
            Captured::Late { id, press: Some(press), ring, asked_jev }
        }
        None => Captured::Late { id, press: None, ring: None, asked_jev: false },
    };
    report.finish(msg);
}

// Waits up to `wait` for the copy: Some((text, files, source)) once the clipboard's sequence number changed and it holds
// text or files (text "" for VS Code's / Visual Studio's empty-selection line copy), None when nothing came
fn wait_copy(seq: u32, wait: Duration) -> Result<Option<Copied>, String> {
    let until = Instant::now() + wait;
    loop {
        if unsafe { GetClipboardSequenceNumber() } != seq && has_copy() {
            return if empty_selection_copy() { Ok(Some(Default::default())) } else { read_clipboard().map(Some) };
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

// The trimmed selection, the whitespace around it (put back around a pasted result), {link}
pub fn new_press(id: PressId, raw: &str, clipboard: &str, paths: Vec<PathBuf>, source: Option<String>, target: isize, app: &str) -> Press {
    let (folders, files): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| p.is_dir());
    let selection = raw.trim_matches([' ', '\t', '\r', '\n']).to_string();
    // PCRE's \s: the lead and trail are what ^\s* and \s*\z matched
    let space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\u{B}' | '\u{C}' | '\r');
    let (lead, trail) = if selection.is_empty() {
        (String::new(), String::new())
    } else {
        (raw[..raw.len() - raw.trim_start_matches(space).len()].to_string(), raw[raw.trim_end_matches(space).len()..].to_string())
    };
    Press {
        id,
        target,
        app: app.to_string(),
        link: engine::text::selection_link(&selection),
        selection,
        lead,
        trail,
        clipboard: clipboard.to_string(),
        files,
        folders,
        // a site rule works on text copied from a page even without the address bar
        site: source.as_deref().map(pure::site_host).unwrap_or_default(),
        source,
        ..Press::empty(id)
    }
}

// The monitor the press began on (a rule's or pill's `at`); it never waits on another window, so any thread may ask
pub fn cursor_monitor((x, y): (i32, i32)) -> pure::Monitor {
    let (device, r, scale) = win::monitor_named_at(x, y);
    pure::Monitor { device, rect: (r.left, r.top, r.right, r.bottom), scale }
}

// What the press began over (a rule's or pill's `under`): the root window at the point, its class and exe, and whether the
// point is its title bar. The hit test asks the window, so it's here on the copy's worker, never the hook or UI thread
// (N18, N25), and at most 50 ms (a hung window: no title bar); never our own windows (their thread is the UI thread), and
// only when a rule or pill is for a title bar (`titlebar`, rings::titlebar_used)
fn under_cursor((x, y): (i32, i32), titlebar: bool) -> Under {
    let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
    if root.is_invalid() {
        return Under::default();
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(root, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    let taskbar = matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
    let desktop = matches!(class.as_str(), "Progman" | "WorkerW");
    let titlebar = titlebar && !taskbar && !desktop && !win::is_own(root) && {
        let point = LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as i32 as isize); // MAKELPARAM: signed 16-bit halves
        let mut hit = 0usize;
        let sent = unsafe { SendMessageTimeoutW(root, WM_NCHITTEST, WPARAM(0), point, SMTO_ABORTIFHUNG, 50, Some(&mut hit)) };
        sent.0 != 0 && matches!(hit as u32, HTCAPTION | HTSYSMENU | HTMINBUTTON | HTMAXBUTTON | HTCLOSE)
    };
    let app = win::process_image(root).and_then(|p| pure::exe_name(&p)).unwrap_or_default();
    Under { taskbar, desktop, titlebar, app }
}

// Terminals: Ctrl+C with nothing selected interrupts the running program, so they copy and paste with other keys,
// and a paste is kept from running; the recorder keeps no typing they get (window_terminal)
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Term {
    No,
    Insert, // conhost, Windows Terminal, mintty, ConEmu, PuTTY: Ctrl+Insert, Shift+Insert
    Shift,  // WezTerm, Alacritty: Ctrl+Shift+C, Ctrl+Shift+V
    // An editor that also holds terminals (VS Code, JetBrains IDEs): which has the focus can't be told from outside, so
    // it keeps Ctrl+C / Ctrl+V and a result loses only its own trailing line breaks (the selection's stay, as in an editor)
    Editor,
    // A terminal whose keys are unknown (Tabby, Hyper, Warp, Wave; for paste also any window hosting a pseudoconsole), so
    // Ctrl+C / Ctrl+V, but a paste gets the terminal's rule
    Console,
}

fn term_of(class: &str, exe: &str) -> Term {
    match (class, exe) {
        ("ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" | "mintty" | "VirtualConsoleClass" | "PuTTY", _) => Term::Insert,
        ("org.wezfurlong.wezterm", _) | (_, "wezterm-gui.exe" | "alacritty.exe") => Term::Shift,
        (_, "tabby.exe" | "hyper.exe" | "warp.exe" | "waveterm.exe") => Term::Console,
        ("Chrome_WidgetWin_1", "code.exe" | "code - insiders.exe" | "vscodium.exe" | "cursor.exe") => Term::Editor,
        (
            "SunAwtFrame",
            "idea64.exe" | "pycharm64.exe" | "webstorm64.exe" | "phpstorm64.exe" | "goland64.exe" | "clion64.exe" | "rider64.exe" | "rubymine64.exe"
            | "datagrip64.exe" | "rustrover64.exe" | "studio64.exe",
        ) => Term::Editor,
        _ => Term::No,
    }
}

// term_of, or Console for a window it calls No that is a pseudoconsole's or whose process hosts one (`conpty`)
pub(crate) fn term_hosting(class: &str, exe: &str, conpty: bool) -> Term {
    match term_of(class, exe) {
        Term::No if conpty || class == PSEUDO_CONSOLE => Term::Console,
        t => t,
    }
}

const PSEUDO_CONSOLE: &str = "PseudoConsoleWindow";

// A window class only a terminal has (term_hosting's class rules), whatever process owns it: a PuTTY reparented into
// mRemoteNG, a console embedded in another app
pub(crate) fn terminal_class(class: &str) -> bool {
    term_hosting(class, "", false) != Term::No
}

// hosts (paste only: the copy can't spare a process snapshot): also look for a pseudoconsole the window's process hosts
fn terminal(h: HWND, hosts: bool) -> Term {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n]);
    let exe = win::process_image(h).and_then(|p| p.rsplit('\\').next().map(str::to_lowercase)).unwrap_or_default();
    let conpty = hosts && term_of(&class, &exe) == Term::No && hosts_conpty(h);
    term_hosting(&class, &exe, conpty)
}

// What terminal a window is, the pseudoconsole check included (a process snapshot: not on the hook or UI thread)
pub(crate) fn window_terminal(h: HWND) -> Term {
    terminal(h, true)
}

// The window's process hosts a ConPTY: a direct child conhost / OpenConsole owns a PseudoConsoleWindow (hidden; made only
// in pseudoconsole mode). A conhost child alone isn't one: any app that runs a console tool gets one.
fn hosts_conpty(h: HWND) -> bool {
    let mut pid = 0;
    let mut hosts = Vec::new();
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                if e.th32ParentProcessID == pid {
                    let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    let exe = String::from_utf16_lossy(&e.szExeFile[..n]);
                    if exe.eq_ignore_ascii_case("conhost.exe") || exe.eq_ignore_ascii_case("openconsole.exe") {
                        hosts.push(e.th32ProcessID);
                    }
                }
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        if hosts.is_empty() {
            return false;
        }
        // EnumWindows lists hidden top-level windows too
        unsafe extern "system" fn each(w: HWND, data: LPARAM) -> BOOL {
            let (hosts, found) = &mut *(data.0 as *mut (Vec<u32>, bool));
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            if hosts.contains(&pid) {
                let mut buf = [0u16; 32];
                let n = GetClassNameW(w, &mut buf).max(0) as usize;
                if String::from_utf16_lossy(&buf[..n]) == PSEUDO_CONSOLE {
                    *found = true;
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
        let mut state = (hosts, false);
        let _ = EnumWindows(Some(each), LPARAM(&mut state as *mut _ as isize));
        state.1
    }
}

// ---------- the clipboard

// Opened with retries while another program holds it
fn open_clipboard(tries: u32) -> bool {
    for n in 0..tries {
        if unsafe { OpenClipboard(owner()) }.is_ok() {
            return true;
        }
        if n + 1 < tries {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    false
}

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn available(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

// A copy is text or a file list; an image or HTML alone isn't
fn has_copy() -> bool {
    available(CF_UNICODETEXT.0 as u32) || available(CF_HDROP.0 as u32)
}

// A format's bytes (64 KB at most when `limit`); the clipboard is open
unsafe fn format_bytes(format: u32, limit: bool) -> Option<Vec<u8>> {
    let h = GetClipboardData(format).ok()?;
    let mem = HGLOBAL(h.0);
    let p = GlobalLock(mem) as *const u8;
    if p.is_null() {
        return None;
    }
    let size = GlobalSize(mem);
    let size = if limit { size.min(65536) } else { size };
    let bytes = std::slice::from_raw_parts(p, size).to_vec();
    let _ = GlobalUnlock(mem);
    Some(bytes)
}

// A copy: its text, its files, the host of the page it came from
type Copied = (String, Vec<PathBuf>, Option<String>);

// The clipboard as text: a file list's paths one per line, else its text; and the paths of a file
// list (new_press tells files from folders, with the clipboard closed); and with text, the page's host a browser names
// in its HTML Format
fn read_clipboard() -> Result<Copied, String> {
    let _one = win::clipboard_lock();
    if !open_clipboard(100) {
        return Err("Can't open the clipboard".into());
    }
    let _open = Open;
    unsafe {
        if available(CF_HDROP.0 as u32) {
            if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
                let drop = HDROP(h.0);
                let mut paths = Vec::new();
                for i in 0..DragQueryFileW(drop, u32::MAX, None) {
                    let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                    let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                    paths.push(String::from_utf16_lossy(&buf[..n]));
                }
                let files = paths.iter().filter(|p| !p.is_empty()).map(PathBuf::from).collect();
                return Ok((paths.join("\r\n"), files, None));
            }
        }
        let text = format_bytes(CF_UNICODETEXT.0 as u32, false).map(|b| {
            let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
            String::from_utf16_lossy(&units)
        });
        let html = RegisterClipboardFormatW(w!("HTML Format"));
        let source = if available(html) { format_bytes(html, true).and_then(|b| source_host(&b)) } else { None };
        Ok((text.unwrap_or_default(), Vec::new(), source))
    }
}

// CF_HTML's header ("Version:0.9\r\nStartHTML:…\r\nSourceURL:https://…\r\n", before the HTML) names the page a browser
// copied from: its host when it's a web page
fn source_host(html: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&html[..html.iter().position(|&b| b == b'<').unwrap_or(html.len())]).into_owned();
    let url = head.lines().find_map(|l| l.strip_prefix("SourceURL:"))?.trim();
    crate::qsguard::scheme_host(url).filter(|(s, h)| (s == "http" || s == "https") && !h.is_empty()).map(|(_, h)| h)
}

// VS Code and Visual Studio copy the whole line when nothing is selected: that copy counts as nothing selected. Visual
// Studio marks it with its own formats; VS Code puts {"isFromEmptySelection":true} in vscode-editor-data, which Chromium
// keeps in its custom data format (UTF-16).
fn empty_selection_copy() -> bool {
    let format = |name: PCWSTR| unsafe { RegisterClipboardFormatW(name) };
    if [format(w!("MSDEVLineSelect")), format(w!("VisualStudioEditorOperationsLineCutCopyClipboardTag"))].into_iter().any(available) {
        return true;
    }
    let marker = "\"isFromEmptySelection\":true";
    let utf16: Vec<u8> = marker.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let code = [format(w!("vscode-editor-data")), format(w!("Chromium Web Custom MIME Data Format"))];
    code.into_iter().filter(|f| available(*f)).any(|f| {
        let _one = win::clipboard_lock();
        if !open_clipboard(3) {
            return false;
        }
        let _open = Open;
        let bytes = unsafe { format_bytes(f, true) }.unwrap_or_default();
        let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
        has(marker.as_bytes()) || has(&utf16)
    })
}

// Handles that aren't plain memory (bitmaps, metafiles, palettes, private and GDI-object formats) can't be kept
fn keepable(format: u32) -> bool {
    !matches!(format, 2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x83 | 0x8E | 0x200..=0x3FF)
}

// Every format on the clipboard; delayed formats are rendered now
fn save_clipboard() -> Result<Vec<(u32, Vec<u8>)>, String> {
    let _one = win::clipboard_lock();
    if !open_clipboard(100) {
        return Err("Can't open the clipboard".into());
    }
    let _open = Open;
    let mut formats = Vec::new();
    let mut f = 0;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            break;
        }
        if keepable(f) {
            if let Some(bytes) = unsafe { format_bytes(f, false) } {
                formats.push((f, bytes));
            }
        }
    }
    Ok(formats)
}

// The formats that keep a clipboard out of Windows' clipboard history, its cloud sync and clipboard managers
fn unlisted() -> [(u32, Vec<u8>); 3] {
    let zero = || 0u32.to_le_bytes().to_vec();
    unsafe {
        [
            (RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")), zero()),
            (RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")), zero()),
            (RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), zero()),
        ]
    }
}

// Puts formats on the clipboard as they were. Not into Windows' clipboard history (nor Rondell's): it's the user's own
// clipboard again.
fn put_back(formats: &[(u32, Vec<u8>)]) {
    if !set_formats(&put_back_formats(formats)) {
        crate::log("clipboard: couldn't put the user's clipboard back");
    }
}

fn put_back_formats(formats: &[(u32, Vec<u8>)]) -> Vec<(u32, Vec<u8>)> {
    let mut entries: Vec<(u32, Vec<u8>)> = formats.to_vec();
    entries.push((unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) }, 0u32.to_le_bytes().to_vec()));
    entries
}

fn set_formats(entries: &[(u32, Vec<u8>)]) -> bool {
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(30));
        }
        let _one = win::clipboard_lock();
        if !open_clipboard(100) {
            continue;
        }
        let _open = Open;
        if unsafe { EmptyClipboard() }.is_err() {
            continue;
        }
        for (format, bytes) in entries {
            unsafe {
                let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { continue };
                let p = GlobalLock(mem) as *mut u8;
                if p.is_null() {
                    let _ = GlobalFree(Some(mem));
                    continue;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                let _ = GlobalUnlock(mem);
                // Once set, the clipboard owns the memory
                if SetClipboardData(*format, Some(HANDLE(mem.0))).is_err() {
                    let _ = GlobalFree(Some(mem));
                }
            }
        }
        return true;
    }
    false
}

// `unlisted_too`: only passing through (the user's clipboard comes back), so kept out of the history: a snippet's address
// or IBAN doesn't stay there
fn set_text(text: &str, unlisted_too: bool) -> bool {
    set_formats(&text_formats(text, unlisted_too))
}

fn text_formats(text: &str, unlisted_too: bool) -> Vec<(u32, Vec<u8>)> {
    let bytes: Vec<u8> = text.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
    let mut entries = vec![(CF_UNICODETEXT.0 as u32, bytes)];
    if unlisted_too {
        entries.extend(unlisted());
    }
    entries
}

// ---------- typing

// The modifiers a Send releases around itself when the user holds them (unless {Blind})
const MODIFIERS: [u16; 8] =
    [keys::VK_LCONTROL, keys::VK_RCONTROL, keys::VK_LMENU, keys::VK_RMENU, keys::VK_LSHIFT, keys::VK_RSHIFT, keys::VK_LWIN, keys::VK_RWIN];

fn async_down(vk: u16) -> bool {
    // (a test never reads the real keyboard: someone may type during a run)
    !cfg!(test) && (unsafe { GetAsyncKeyState(vk as i32) }) < 0
}

// The modifiers `down` has down, as bits in MODIFIERS' order (a held key's, hook::HeldKey)
pub(super) fn mods_mask(down: impl Fn(u16) -> bool) -> u8 {
    MODIFIERS.into_iter().enumerate().filter(|&(_, vk)| down(vk)).fold(0, |m, (i, _)| m | 1 << i)
}

// The neutral modifiers are typed as their left keys
fn sent_vk(vk: u16) -> u16 {
    match vk {
        keys::VK_CONTROL => keys::VK_LCONTROL,
        keys::VK_MENU => keys::VK_LMENU,
        keys::VK_SHIFT => keys::VK_LSHIFT,
        vk => vk,
    }
}

// Keys and buttons (1 left … 6 X2, as SendInput presses them) a Send's `{X down}` / `{Click Down}` holds until a later
// `{X up}`: on purpose, so hook::release_stuck leaves them down
static ON_PURPOSE: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];

pub fn held_on_purpose() -> [bool; 256] {
    std::array::from_fn(|vk| ON_PURPOSE[vk].load(Ordering::Relaxed))
}

// What a Send's down-only and up-only items hold and let go: (vk, held)
fn holds(spec: &SendSpec) -> Vec<(u16, bool)> {
    spec.items
        .iter()
        .filter_map(|item| match *item {
            SendItem::Key { key, down, up, .. } if down != up && key.vk != 0 => Some((sent_vk(key.vk), down)),
            SendItem::StepKey { vk, down, up, .. } if down != up => Some((vk, down)),
            SendItem::Click { button, down, up, .. } if down != up => Some((
                match button {
                    1 => 2,
                    2 => 4,
                    3 => 5,
                    4 => 6,
                    _ => 1,
                },
                down,
            )),
            _ => None,
        })
        .collect()
}

fn alt_or_win(vk: u16) -> bool {
    matches!(vk, keys::VK_LMENU | keys::VK_RMENU | keys::VK_LWIN | keys::VK_RWIN)
}

// A Send item's repeat count at most: its events go in one Vec before one SendInput, so a pill's {Tab 4000000000} can't
// exhaust memory
const MAX_REPEAT: u32 = 1000;

// SendInput events for one Send, tagged so the hook ignores them, with the modifiers they hold down
struct Inputs {
    events: Vec<INPUT>,
    down: [bool; 256],
}

impl Inputs {
    fn keyboard(&mut self, vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) {
        let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: hook::TAG };
        self.events.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    }

    fn mouse(&mut self, dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) {
        let mi = MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: hook::TAG };
        self.events.push(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
    }

    // The menu mask: a key between an Alt / Win press and its release, so no menu opens
    fn mask(&mut self) {
        self.keyboard(keys::VK_MASK, 0, KEYBD_EVENT_FLAGS(0));
        self.keyboard(keys::VK_MASK, 0, KEYEVENTF_KEYUP);
    }

    fn key(&mut self, key: Key, up: bool) {
        self.key_scan(key, up, unsafe { MapVirtualKeyW(sent_vk(key.vk) as u32, MAPVK_VK_TO_VSC_EX) });
    }

    // `scan`: the vk's on the layout it goes to, with its extended prefix
    fn key_scan(&mut self, key: Key, up: bool, scan: u32) {
        let up_flag = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        if key.vk == 0 {
            let ext = if key.sc & 0x100 != 0 { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            return self.keyboard(0, key.sc & 0xFF, KEYEVENTF_SCANCODE | ext | up_flag);
        }
        let vk = sent_vk(key.vk);
        let ext = key.ext.unwrap_or(scan & 0xFF00 == 0xE000 || scan & 0xFF00 == 0xE100);
        self.keyboard(vk, (scan & 0xFF) as u16, up_flag | if ext { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) });
        if keys::is_modifier(vk) {
            self.down[vk as usize] = !up;
        }
    }

    // The modifiers `mods` asks for that aren't down yet; returns them for mods_up
    fn mods_down(&mut self, mods: Mods) -> Vec<u16> {
        let mut pressed = Vec::new();
        for (side, l, r) in mods.each() {
            if side == Side::No || self.down[l as usize] || self.down[r as usize] {
                continue;
            }
            let vk = if side == Side::Right { r } else { l };
            self.key(Key { vk, sc: 0, ext: None }, false);
            pressed.push(vk);
        }
        pressed
    }

    fn mods_up(&mut self, pressed: Vec<u16>) {
        for vk in pressed.into_iter().rev() {
            self.key(Key { vk, sc: 0, ext: None }, true);
        }
    }

    // From the modifiers down in `mods` to those in `to` (mods_mask): ups first, the mask key before an Alt or Win's
    fn mods_to(&mut self, mods: &mut u8, to: u8) {
        let (ups, downs) = (*mods & !to, to & !*mods);
        let each = |bits: u8| MODIFIERS.into_iter().enumerate().filter(move |&(i, _)| bits & (1 << i) != 0).map(|(_, vk)| vk);
        if each(ups).any(alt_or_win) {
            self.mask();
        }
        for (vk, up) in each(ups).map(|vk| (vk, true)).chain(each(downs).map(|vk| (vk, false))) {
            self.key(Key { vk, sc: 0, ext: None }, up);
        }
        *mods = to;
    }

    fn unicode(&mut self, c: char) {
        let mut units = [0u16; 2];
        for u in c.encode_utf16(&mut units).iter() {
            self.keyboard(0, *u, KEYEVENTF_UNICODE);
            self.keyboard(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
        }
    }

    // `hkl`: the layout a character (SendItem::Char) is typed on
    fn item(&mut self, item: &SendItem, hkl: HKL) {
        match item {
            SendItem::Key { key, mods, count, down, up } => {
                for _ in 0..(*count).min(MAX_REPEAT) {
                    let pressed = self.mods_down(*mods);
                    if *down {
                        self.key(*key, false);
                    }
                    if *up {
                        self.key(*key, true);
                    }
                    self.mods_up(pressed);
                }
            }
            SendItem::StepKey { vk, scan, mods, count, down, up } => {
                for _ in 0..(*count).min(MAX_REPEAT) {
                    let pressed = self.mods_down(*mods);
                    if *down {
                        self.keyboard(*vk, *scan, KEYBD_EVENT_FLAGS(0));
                    }
                    if *up {
                        self.keyboard(*vk, *scan, KEYEVENTF_KEYUP);
                    }
                    self.mods_up(pressed);
                }
            }
            SendItem::Char { c, mods, count } => {
                for _ in 0..(*count).min(MAX_REPEAT) {
                    // The layout's key for it, with the Shift / Ctrl / Alt the layout needs; Unicode without one
                    let Some((vk, state)) = keys::char_vk_on(*c, hkl) else {
                        self.unicode(*c);
                        continue;
                    };
                    let mut mods = *mods;
                    for (bit, slot) in [(1, &mut mods.shift), (2, &mut mods.ctrl), (4, &mut mods.alt)] {
                        if state & bit != 0 && *slot == Side::No {
                            *slot = Side::Any;
                        }
                    }
                    let scan = keys::scan_on(vk, hkl);
                    let pressed = self.mods_down(mods);
                    self.key_scan(Key { vk, sc: 0, ext: None }, false, scan);
                    self.key_scan(Key { vk, sc: 0, ext: None }, true, scan);
                    self.mods_up(pressed);
                }
            }
            SendItem::Unicode(c) => self.unicode(*c),
            SendItem::Click { button, at, rel, count, down, up } => {
                if let Some((x, y)) = at {
                    move_to(self, *x, *y, *rel);
                }
                let (d, u, data) = match button {
                    1 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                    2 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                    3 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
                    4 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
                    _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                };
                for _ in 0..(*count).min(MAX_REPEAT) {
                    if *down {
                        self.mouse(0, 0, data, d);
                    }
                    if *up {
                        self.mouse(0, 0, data, u);
                    }
                }
            }
            SendItem::Wheel { dir, count, mods } => {
                let pressed = self.mods_down(*mods);
                let n = 120 * (*count).min(MAX_REPEAT) as i32;
                match dir {
                    Wheel::Up => self.mouse(0, 0, n, MOUSEEVENTF_WHEEL),
                    Wheel::Down => self.mouse(0, 0, -n, MOUSEEVENTF_WHEEL),
                    Wheel::Right => self.mouse(0, 0, n, MOUSEEVENTF_HWHEEL),
                    Wheel::Left => self.mouse(0, 0, -n, MOUSEEVENTF_HWHEEL),
                }
                self.mods_up(pressed);
            }
            SendItem::Asc(digits) => {
                let pressed = self.mods_down(Mods { alt: Side::Any, ..Default::default() });
                for d in digits.bytes() {
                    let numpad = Key { vk: 0x60 + (d - b'0') as u16, sc: 0, ext: None };
                    self.key(numpad, false);
                    self.key(numpad, true);
                }
                self.mods_up(pressed);
            }
        }
    }
}

// {Click x y}: in the active window's client area, or from the cursor (Rel)
fn move_to(inputs: &mut Inputs, x: i32, y: i32, rel: bool) {
    let mut pt = POINT { x, y };
    unsafe {
        if rel {
            let mut cur = POINT::default();
            let _ = GetCursorPos(&mut cur);
            pt = POINT { x: cur.x + x, y: cur.y + y };
        } else {
            let _ = ClientToScreen(GetForegroundWindow(), &mut pt);
        }
    }
    abs_move(inputs, pt.x, pt.y);
}

// The pointer to a point on screen, in the virtual desktop's absolute coordinates
fn abs_move(inputs: &mut Inputs, x: i32, y: i32) {
    unsafe {
        let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2));
        let nx = ((x - vx) as i64 * 65535 / (vw - 1) as i64) as i32;
        let ny = ((y - vy) as i64 * 65535 / (vh - 1) as i64) as i32;
        inputs.mouse(nx, ny, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
    }
}

// Types a parsed Send in one SendInput. Unless {Blind}, the modifiers the user holds (e.g. the Alt of Alt+0) are
// released first and pressed again after if they're still held, so the app gets Ctrl+C, not Ctrl+Alt+C; a released or
// re-pressed Alt / Win gets the mask key, so no menu opens.
fn send_spec(spec: &SendSpec, hkl: HKL) -> Result<(), String> {
    let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
    let held: Vec<u16> = MODIFIERS.into_iter().filter(|vk| async_down(*vk)).collect();
    if spec.blind {
        for vk in &held {
            inputs.down[*vk as usize] = true;
        }
    } else {
        if held.iter().any(|vk| alt_or_win(*vk)) {
            inputs.mask();
        }
        for vk in &held {
            inputs.key(Key { vk: *vk, sc: 0, ext: None }, true);
        }
    }
    for item in &spec.items {
        inputs.item(item, hkl);
    }
    let mut back = Vec::new();
    if !spec.blind {
        back = held.into_iter().filter(|vk| hook::phys_down(*vk) && !inputs.down[*vk as usize]).collect();
        for vk in &back {
            inputs.key(Key { vk: *vk, sc: 0, ext: None }, false);
        }
        if back.iter().any(|vk| alt_or_win(*vk)) {
            inputs.mask();
        }
    }
    if inputs.events.is_empty() {
        return Ok(());
    }
    let sent = send_all(&inputs, "Windows didn't take the keys");
    if sent.is_ok() {
        for (vk, held) in holds(spec) {
            ON_PURPOSE[vk as usize & 0xFF].store(held, Ordering::Relaxed);
        }
    }
    // A modifier let go while this was built is pressed back after its up: let go again, or Windows holds it down
    let gone: Vec<u16> = back.into_iter().filter(|vk| !hook::phys_down(*vk)).collect();
    if !gone.is_empty() {
        release(&gone);
    }
    sent
}

// Ups for keys and mouse buttons left down (hook::release_stuck; 1, 2: the physical left and right buttons, as
// SendInput takes them), tagged; a modifier let go gets the mask key first, so no menu opens and a lone Ctrl / Shift
// up isn't a tap
pub fn release(vks: &[u16]) {
    let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
    if vks.iter().any(|vk| keys::is_modifier(*vk)) {
        inputs.mask();
    }
    for &vk in vks {
        match vk {
            1 => inputs.mouse(0, 0, 0, MOUSEEVENTF_LEFTUP),
            2 => inputs.mouse(0, 0, 0, MOUSEEVENTF_RIGHTUP),
            4 => inputs.mouse(0, 0, 0, MOUSEEVENTF_MIDDLEUP),
            5 | 6 => inputs.mouse(0, 0, vk as i32 - 4, MOUSEEVENTF_XUP),
            _ => inputs.key(Key { vk, sc: 0, ext: None }, true),
        }
    }
    let _ = send_all(&inputs, "");
}

// The keys the user typed meanwhile go after them (type_held): a key typed during a Ctrl+V never gets its Ctrl
fn send_all(inputs: &Inputs, refused: &str) -> Result<(), String> {
    hook::send_begins();
    let sent = unsafe { SendInput(&inputs.events, std::mem::size_of::<INPUT>() as i32) };
    type_held("a Send");
    if sent as usize == inputs.events.len() {
        Ok(())
    } else {
        Err(refused.into())
    }
}

// After a Send or a snippet's window (hook::abbrev_ends): the keys held back meanwhile (hook::send_ends) are typed as the
// user's (REPLAY), those typed during that too, until none is left; one line says how many, never which
pub fn type_held(during: &str) {
    let mut typed = 0;
    loop {
        let keys = hook::send_ends();
        if keys.is_empty() {
            break;
        }
        typed += keys.len();
        let (again, back) = replay_inputs(&keys, mods_mask(async_down));
        unsafe { SendInput(&again, std::mem::size_of::<INPUT>() as i32) };
        // A modifier let go while these went is pressed back after its up: let go again, as send_spec does
        let gone: Vec<u16> = back.into_iter().filter(|vk| !hook::phys_down(*vk) && !ON_PURPOSE[*vk as usize].load(Ordering::Relaxed)).collect();
        if !gone.is_empty() {
            release(&gone);
        }
    }
    if typed > 0 {
        crate::log(&format!("keys: {typed} typed during {during}, typed after it"));
    }
}

// Held keys typed again (REPLAY), each with the modifiers down as it was held: tagged modifier ups and downs go around it,
// from those down `now` (mods_mask), and back to them after. The events, and the modifiers pressed back at the end.
pub(super) fn replay_inputs(keys: &[hook::HeldKey], now: u8) -> (Vec<INPUT>, Vec<u16>) {
    let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
    let mut mods = now;
    for &(vk, sc, ext, up, with) in keys {
        inputs.mods_to(&mut mods, with);
        let flags = (if ext { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) }) | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: sc, dwFlags: flags, time: 0, dwExtraInfo: hook::REPLAY };
        inputs.events.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    }
    let back: Vec<u16> = MODIFIERS.into_iter().enumerate().filter(|&(i, _)| now & !mods & (1 << i) != 0).map(|(_, vk)| vk).collect();
    inputs.mods_to(&mut mods, now);
    if back.iter().any(|vk| alt_or_win(*vk)) {
        inputs.mask();
    }
    (inputs.events, back)
}

// Record and replay (core/actions.rs): the pointer to a point on screen; with a click there (button 0 left, 1 right, 2
// middle, `count` times, `mods` held around it); or the wheel turned there (120 a notch, + up or right)
pub fn pointer_to(x: i32, y: i32) -> Result<(), String> {
    let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
    abs_move(&mut inputs, x, y);
    send_all(&inputs, "Windows didn't take the input")
}

pub fn click_at(x: i32, y: i32, button: u8, count: u32, mods: Mods) -> Result<(), String> {
    let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
    abs_move(&mut inputs, x, y);
    let pressed = inputs.mods_down(mods);
    inputs.item(&SendItem::Click { button, at: None, rel: false, count, down: true, up: true }, HKL::default());
    // Alt or Win let go right after the click would open a menu / Start: the mask key goes between
    if pressed.iter().any(|vk| alt_or_win(*vk)) {
        inputs.mask();
    }
    inputs.mods_up(pressed);
    send_all(&inputs, "Windows didn't take the input")
}

pub fn wheel_at(x: i32, y: i32, delta: i32, horizontal: bool) -> Result<(), String> {
    let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
    abs_move(&mut inputs, x, y);
    inputs.mouse(0, 0, delta, if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL });
    send_all(&inputs, "Windows didn't take the input")
}

// The keys step: AutoHotkey v2's Send syntax ("^c", "{Enter}", "{Tab 3}", "+{F10}", "{Text}…", "{Raw}…", "{Blind}", …) typed
// into the focused window with SendInput, the user's held modifiers released around it
pub fn send_keys(spec: &str, cancel: &CancelToken) -> Result<(), String> {
    if cancel.is_cancelled() {
        return Err("Stopped".into());
    }
    send_front(spec)
}

// A Send string to the window in front, by its layout. All our own keys go this way or send_typing, never parse_send.
pub(super) fn send_front(spec: &str) -> Result<(), String> {
    let hkl = front_layout();
    send_spec(&keys::parse_keys(spec, hkl), hkl)
}

// Record and replay's recorded typing to the window in front
pub(super) fn send_typing(text: &str) -> Result<(), String> {
    let hkl = front_layout();
    send_spec(&keys::parse_typing(text, hkl), hkl)
}

// The window in front gets the keys; this thread's layout can be another (a language set per app)
fn front_layout() -> HKL {
    let front = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), None) };
    let mut gui = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let focus = pure::focus_thread(front)
        .and_then(|t| unsafe { GetGUIThreadInfo(t, &mut gui) }.ok())
        .map_or(0, |_| unsafe { GetWindowThreadProcessId(gui.hwndFocus, None) });
    layout_of_threads([focus, front], |thread| unsafe { GetKeyboardLayout(thread) })
}

// The first of these threads with a layout: the focused one (a Store app's frame window belongs to another process), then
// the foreground window's. A classic console's thread has none, and on a null layout Windows reads another layout's table
// (a PC with another layout read @ as Shift+2, the US one), so null is unknown: this thread's, `layout_of(0)`, is the last resort.
fn layout_of_threads(threads: [u32; 2], layout_of: impl Fn(u32) -> HKL) -> HKL {
    threads.into_iter().filter(|t| *t != 0).map(&layout_of).find(|hkl| !hkl.is_invalid()).unwrap_or_else(|| layout_of(0))
}

// The (vk, scan code)s a Send string builds on layout `hkl`, with nothing sent (for keys.rs's test, on its table's layouts)
#[cfg(test)]
pub(super) fn keys_built(spec: &str, hkl: HKL) -> Vec<(u16, u16)> {
    let mut i = Inputs { events: Vec::new(), down: [false; 256] };
    keys::parse_keys(spec, hkl).items.iter().for_each(|item| i.item(item, hkl));
    i.events.iter().map(|e| unsafe { (e.Anonymous.ki.wVk.0, e.Anonymous.ki.wScan) }).collect()
}

// ---------- paste and the foreground

// paste's Err when the text didn't reach the clipboard either (nothing was copied)
pub const BUSY: &str = "The clipboard is busy";

// Puts text (with the selection's own surrounding whitespace) into the window the selection came from, then gives the
// user's clipboard back unless `keep` (settings keepPasted: the text stays on it). Err: not pasted, and the text is
// left on the clipboard (the window is gone or can't be activated, or it's several lines for a terminal: a terminal
// would run each line), except BUSY. A snippet's (`snippet`: its abbreviation's window) ends its window once the keys
// are sent: the app handles the user's keys held since after them.
pub fn paste(text: &str, target: isize, lead: &str, trail: &str, keep: bool, snippet: u32, cancel: &CancelToken) -> Result<(), String> {
    let h = HWND(target as _);
    let alive = target != 0 && unsafe { IsWindow(Some(h)) }.as_bool();
    let term = if alive { window_terminal(h) } else { Term::No };
    let (full, lines) = paste_text(term, text, lead, trail);
    let full = full.as_str();
    #[cfg(test)]
    if TEXTS.with(|t| t.borrow_mut().as_mut().map(|l| l.push(full.to_string())).is_some()) {
        return Ok(());
    }
    let saved = if keep { None } else { save_clipboard().ok() };
    if !set_text(full, !keep) {
        return Err(BUSY.into());
    }
    let ours = unsafe { GetClipboardSequenceNumber() };
    if lines {
        return Err(SEVERAL_LINES.into());
    }
    paste_keys(h, alive, term, cancel)?;
    hook::abbrev_ends(snippet);
    // The app reads the clipboard as it handles the keys; the user's clipboard comes back after that, unless something
    // else has been copied meanwhile
    std::thread::sleep(Duration::from_millis(500));
    if let Some(formats) = saved {
        if unsafe { GetClipboardSequenceNumber() } == ours {
            put_back(&formats);
        }
    }
    Ok(())
}

// While a test sets it, a Paste's and a Copy's text is only recorded (so no test touches the real clipboard)
#[cfg(test)]
thread_local! {
    pub static TEXTS: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

const SEVERAL_LINES: &str = "Several lines aren't pasted into a terminal";

// How long what a model made stays on the clipboard after the keys: a large image reads slowly
const MADE_HOLD: Duration = Duration::from_secs(2);

// A test's paste_made only records what it would write (so no test touches the real clipboard)
#[cfg(test)]
thread_local! {
    pub static MADE_PASTES: std::cell::RefCell<Option<Vec<Vec<(u32, Vec<u8>)>>>> = const { std::cell::RefCell::new(None) };
}

// What paste_made writes: kept out of the histories unless it stays on the clipboard (N113)
fn made_formats(mut formats: Vec<(u32, Vec<u8>)>, keep: bool) -> Vec<(u32, Vec<u8>)> {
    if !keep {
        formats.extend(unlisted());
    }
    formats
}

// Whether the keys go to `target`, with `front` in front. A call can take minutes and the user types elsewhere meanwhile:
// the focus is never taken back from another app for it. `ours`: nothing, or our own window, holds the focus (the overlay
// keeps it from the prompt bar while the status pill shows), so paste_keys brings `target` back. Keys never go to a terminal.
fn made_goes_in(target: isize, front: isize, ours: bool, term: Term) -> Result<(), String> {
    if target == 0 || (front != target && !ours) {
        return Err("Another window came to the front".into());
    }
    if matches!(term, Term::Insert | Term::Shift | Term::Console) {
        return Err("What a model made isn't pasted into a terminal".into());
    }
    Ok(())
}

// As paste, for what a model made (`formats`: a picture's, clipboard::image_formats), and only into the window still in
// front (made_goes_in). Err: not pasted, and it stays on the clipboard, except BUSY.
pub fn paste_made(formats: Vec<(u32, Vec<u8>)>, target: isize, keep: bool, snippet: u32, cancel: &CancelToken) -> Result<(), String> {
    let entries = made_formats(formats, keep);
    #[cfg(test)]
    if MADE_PASTES.with(|p| p.borrow().is_some()) {
        MADE_PASTES.with(|p| p.borrow_mut().as_mut().map(|l| l.push(entries)));
        return Ok(());
    }
    let h = HWND(target as _);
    let alive = target != 0 && unsafe { IsWindow(Some(h)) }.as_bool();
    let term = if alive { window_terminal(h) } else { Term::No };
    let saved = if keep { None } else { save_clipboard().ok() };
    if !set_formats(&entries) {
        return Err(BUSY.into());
    }
    let ours = unsafe { GetClipboardSequenceNumber() };
    let front = unsafe { GetForegroundWindow() };
    made_goes_in(target, front.0 as isize, front.is_invalid() || win::is_own(front), term)?;
    paste_keys(h, alive, term, cancel)?;
    hook::abbrev_ends(snippet);
    std::thread::sleep(MADE_HOLD);
    if let Some(formats) = saved {
        if unsafe { GetClipboardSequenceNumber() } == ours {
            put_back(&formats);
        }
    }
    Ok(())
}

// Clipboard history's pick (core/clipboard::ring): what Rondell just put on the clipboard goes into `target` as paste's
// text does, and stays there. A text with a line break is never pasted into a terminal (it would run).
pub(crate) fn paste_clipboard(target: isize, breaks: bool) -> Result<(), String> {
    let h = HWND(target as _);
    let alive = target != 0 && unsafe { IsWindow(Some(h)) }.as_bool();
    let term = if alive { window_terminal(h) } else { Term::No };
    if breaks && matches!(term, Term::Insert | Term::Shift | Term::Console) {
        return Err(SEVERAL_LINES.into());
    }
    paste_keys(h, alive, term, &CancelToken::new())
}

// The clipboard holds what's to go in: `h` is brought to the front and gets Ctrl+V (a terminal its own keys)
fn paste_keys(h: HWND, alive: bool, term: Term, cancel: &CancelToken) -> Result<(), String> {
    if !alive {
        return Err("The window is gone".into());
    }
    if unsafe { GetForegroundWindow() } != h {
        force_foreground(h.0 as isize);
        let until = Instant::now() + Duration::from_secs(1);
        while unsafe { GetForegroundWindow() } != h {
            if Instant::now() >= until {
                return Err("The window didn't come back".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    if !cancel.sleep(Duration::from_millis(50)) {
        return Err("Stopped".into());
    }
    // Apps that watch the clipboard open it to read the new text; Ctrl+V while one has it open pastes nothing. Waited
    // for a second at most, then the keys go anyway
    let _ = win::clipboard_free(owner(), Duration::from_secs(1));
    // A window that came to the front meanwhile never gets the keys: the text stays on the clipboard, as for a gone one
    if unsafe { GetForegroundWindow() } != h {
        return Err("Another window came to the front".into());
    }
    send_front(match term {
        Term::Insert => "+{Insert}",
        Term::Shift => "^+v",
        Term::No | Term::Editor | Term::Console => "^v",
    })
}

// The text paste puts on the clipboard for `term`, and true when it's several lines for a terminal (not pasted)
fn paste_text(term: Term, text: &str, lead: &str, trail: &str) -> (String, bool) {
    match term {
        Term::No => (format!("{lead}{text}{trail}"), false),
        Term::Editor => (format!("{lead}{}{trail}", text.trim_end_matches(['\r', '\n'])), false),
        Term::Insert | Term::Shift | Term::Console => {
            let full = format!("{lead}{text}{trail}");
            let (t, lines) = for_terminal(&full);
            (t.to_string(), lines)
        }
    }
}

// A terminal runs each line it's given (a lone CR is an Enter too), so trailing line breaks go; true: lines are
// left, the text is only copied
fn for_terminal(full: &str) -> (&str, bool) {
    let text = full.trim_end_matches(['\r', '\n']);
    (text, text.contains(['\r', '\n']))
}

// A window (ours: the prompt bar, Settings; or a paste target) takes the foreground even when Windows would refuse it:
// input attached to the foreground thread, then two Alt taps (a lone one opens menus)
pub fn force_foreground(hwnd: isize) {
    let h = HWND(hwnd as _);
    unsafe {
        if hwnd == 0 || !IsWindow(Some(h)).as_bool() {
            return;
        }
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        if GetForegroundWindow() == h || (SetForegroundWindow(h).as_bool() && GetForegroundWindow() == h) {
            return;
        }
        let me = GetCurrentThreadId();
        let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = SetForegroundWindow(h);
        let _ = BringWindowToTop(h);
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        if GetForegroundWindow() != h {
            let mut inputs = Inputs { events: Vec::new(), down: [false; 256] };
            for _ in 0..2 {
                inputs.key(Key { vk: keys::VK_LMENU, sc: 0, ext: None }, false);
                inputs.key(Key { vk: keys::VK_LMENU, sc: 0, ext: None }, true);
            }
            SendInput(&inputs.events, std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every temporary write is marked, so clipboard history skips it: paste's text (a snippet's too) when the user's
    // clipboard comes back, and the put back after it or a press's Ctrl+C. Kept on the clipboard (keepPasted), the text
    // is the user's, so it's kept.
    #[test]
    fn temporary_writes_are_marked() {
        let skipped = |f: &[(u32, Vec<u8>)]| crate::core::clipboard::write_skipped(&f.iter().map(|(f, b)| (*f, &b[..])).collect::<Vec<_>>());
        assert!(skipped(&text_formats("IBAN Привет 你好", true)));
        assert!(!skipped(&text_formats("IBAN Привет 你好", false)), "keepPasted");
        let users = text_formats("the user's copy", false);
        assert!(!skipped(&users) && skipped(&put_back_formats(&users)));
        assert!(skipped(&made_formats(users.clone(), false)) && !skipped(&made_formats(users, true)), "a made picture's paste alike");
    }

    #[test]
    fn made_paste_only_into_the_window_in_front() {
        assert_eq!(made_goes_in(7, 7, false, Term::No), Ok(()));
        assert_eq!(made_goes_in(7, 7, false, Term::Editor), Ok(()));
        assert!(made_goes_in(7, 9, false, Term::No).is_err(), "the user went elsewhere: it stays on the clipboard");
        assert_eq!(made_goes_in(7, 9, true, Term::No), Ok(()), "the overlay holds it from the prompt bar: the user went nowhere");
        assert!(made_goes_in(0, 0, true, Term::No).is_err(), "no window");
        for term in [Term::Insert, Term::Shift, Term::Console] {
            assert!(made_goes_in(7, 7, false, term).is_err(), "no keys into a terminal");
            assert!(made_goes_in(7, 9, true, term).is_err(), "no keys into a terminal");
        }
    }

    // A snippet's window must not last through paste's clipboard wait and the run's end, or the user's keys are held
    // back for over a second. It ends once the Ctrl+V is sent: the app handles the keys held since after it.
    #[test]
    fn a_snippets_paste_ends_its_window() {
        let src = include_str!("capture.rs");
        let paste = &src[src.find("pub fn paste(").unwrap()..];
        let at = |s: &str| paste.find(s).unwrap();
        assert!(at("paste_keys(h, alive, term, cancel)?;") < at("hook::abbrev_ends(snippet);"));
        assert!(at("hook::abbrev_ends(snippet);") < at("Duration::from_millis(500)"));
        assert!(include_str!("engine/mod.rs").contains("keep, p.snippet, &self.ctx.cancel)"));
    }

    #[test]
    fn press_whitespace_and_link() {
        let p = new_press(1, " \tsee https://x.y/a(b), ok\r\n", "clip", Vec::new(), None, 0, "a.exe");
        assert_eq!((p.selection.as_str(), p.lead.as_str(), p.trail.as_str()), ("see https://x.y/a(b), ok", " \t", "\r\n"));
        assert_eq!(p.link, "https://x.y/a");
        let p = new_press(1, "plain.", "", Vec::new(), None, 0, "");
        assert_eq!(p.link, "plain.");
        let blank = new_press(1, " \n ", "", Vec::new(), None, 0, "");
        assert!(blank.selection.is_empty() && blank.lead.is_empty() && blank.trail.is_empty());
        // \v isn't trimmed from the selection but belongs to the lead
        let v = new_press(1, "\u{B} a", "", Vec::new(), None, 0, "");
        assert_eq!((v.selection.as_str(), v.lead.as_str()), ("\u{B} a", "\u{B} "));
    }

    #[test]
    fn a_copy_names_its_page_host() {
        let html = |url: &str| {
            format!("Version:0.9\r\nStartHTML:0000000105\r\nEndHTML:0000000200\r\nSourceURL:{url}\r\n<html><body>SourceURL:https://evil.test/</body></html>")
                .into_bytes()
        };
        assert_eq!(source_host(&html("https://en.wikipedia.org/wiki/Tea?x=1#a")).as_deref(), Some("en.wikipedia.org"));
        assert_eq!(source_host(&html("http://User@Example.COM:8080/p")).as_deref(), Some("example.com"));
        assert_eq!(source_host(&html("file:///C:/notes.html")), None, "only web pages");
        assert_eq!(source_host(&html("about:blank")), None);
        assert_eq!(source_host(b"Version:0.9\r\nStartHTML:0000000040\r\n<html>SourceURL:https://evil.test/</html>"), None, "only the header counts");
    }

    #[test]
    fn terminals_get_one_line_without_its_enter() {
        assert_eq!(for_terminal("git status\r\n\n"), ("git status", false));
        assert_eq!(for_terminal("  ls -la  "), ("  ls -la  ", false));
        assert_eq!(for_terminal("echo a\nrm -rf x\n"), ("echo a\nrm -rf x", true));
        assert_eq!(for_terminal("echo a\rrm x"), ("echo a\rrm x", true));
        assert_eq!(for_terminal("\r\n"), ("", false));
    }

    #[test]
    fn terminals_are_told_by_class_and_program() {
        assert_eq!(term_of("ConsoleWindowClass", "cmd.exe"), Term::Insert);
        assert_eq!(term_of("CASCADIA_HOSTING_WINDOW_CLASS", "windowsterminal.exe"), Term::Insert);
        assert_eq!(term_of("org.wezfurlong.wezterm", "wezterm-gui.exe"), Term::Shift);
        assert_eq!(term_of("Window Class", "alacritty.exe"), Term::Shift);
        assert_eq!(term_of("Chrome_WidgetWin_1", "code.exe"), Term::Editor);
        assert_eq!(term_of("SunAwtFrame", "idea64.exe"), Term::Editor);
        assert_eq!(term_of("Chrome_WidgetWin_1", "chrome.exe"), Term::No);
        assert_eq!(term_of("Notepad", "notepad.exe"), Term::No);
        let both = keys::Mods { ctrl: keys::Side::Any, shift: keys::Side::Any, ..Default::default() };
        assert_eq!(keys::parse_send("^+v").items, vec![keys::SendItem::Char { c: 'v', mods: both, count: 1 }]);
    }

    #[test]
    fn a_window_hosting_a_console_is_a_terminal() {
        assert_eq!(term_hosting("VirtualConsoleClass", "conemu64.exe", false), Term::Insert);
        assert_eq!(term_hosting("PuTTY", "putty.exe", false), Term::Insert);
        assert_eq!(term_hosting("Chrome_WidgetWin_1", "tabby.exe", false), Term::Console);
        assert_eq!(term_hosting("Chrome_WidgetWin_1", "hyper.exe", false), Term::Console);
        assert_eq!(term_hosting("Window", "warp.exe", false), Term::Console);
        assert_eq!(term_hosting("Chrome_WidgetWin_1", "waveterm.exe", false), Term::Console);
        assert_eq!(term_hosting("PseudoConsoleWindow", "conhost.exe", false), Term::Console);
        // A conhost child alone is any app that ran a console tool (git from an Electron app, NppExec): no ConPTY window, no terminal
        assert_eq!(term_hosting("Notepad++", "notepad++.exe", false), Term::No);
        assert_eq!(term_hosting("Chrome_WidgetWin_1", "someterm.exe", true), Term::Console);
        assert_eq!(term_hosting("Chrome_WidgetWin_1", "chrome.exe", false), Term::No);
        assert_eq!(term_hosting("Chrome_WidgetWin_1", "code.exe", true), Term::Editor);
        assert_eq!(term_hosting("Notepad", "notepad.exe", false), Term::No);
        assert_eq!(paste_text(Term::Console, "a\nb", "", ""), ("a\nb".to_string(), true));
        assert_eq!(paste_text(Term::Console, "ls", " ", "\r\n"), (" ls".to_string(), false));
        assert_eq!(paste_text(Term::No, "a\nb", "", "\r\n"), ("a\nb\r\n".to_string(), false));
    }

    #[test]
    fn holds_on_purpose() {
        assert_eq!(
            holds(&keys::parse_send("{Ctrl down}x{w down}{Click Right Down}{XButton1 down}")),
            [(keys::VK_LCONTROL, true), (0x57, true), (2, true), (5, true)]
        );
        assert_eq!(holds(&keys::parse_send("{Ctrl up}{Click Up}^c{Click}")), [(keys::VK_LCONTROL, false), (1, false)]);
    }

    #[test]
    fn send_events() {
        let mut i = Inputs { events: Vec::new(), down: [false; 256] };
        i.item(
            &SendItem::Key {
                key: Key { vk: 0x2D, sc: 0, ext: Some(true) },
                mods: Mods { ctrl: Side::Any, ..Default::default() },
                count: 2,
                down: true,
                up: true,
            },
            HKL::default(),
        );
        assert_eq!(i.events.len(), 8);
        let ki = |n: usize| unsafe { i.events[n].Anonymous.ki };
        assert_eq!((ki(0).wVk.0, ki(1).wVk.0, ki(2).wVk.0, ki(3).wVk.0), (keys::VK_LCONTROL, 0x2D, 0x2D, keys::VK_LCONTROL));
        assert!(ki(1).dwFlags.contains(KEYEVENTF_EXTENDEDKEY) && ki(3).dwFlags.contains(KEYEVENTF_KEYUP));
        assert!(i.events.iter().all(|e| unsafe { e.Anonymous.ki.dwExtraInfo } == hook::TAG));
        let mut u = Inputs { events: Vec::new(), down: [false; 256] };
        u.item(&SendItem::Unicode('😀'), HKL::default());
        assert_eq!(u.events.len(), 4);
    }

    // A Press keys letter or digit goes as a key with the modifiers asked for, never as typed text
    #[test]
    fn step_keys_go_as_keys() {
        let both = Mods { ctrl: Side::Any, shift: Side::Any, ..Default::default() };
        let mut i = Inputs { events: Vec::new(), down: [false; 256] };
        i.item(&SendItem::StepKey { vk: 0x50, scan: 0x19, mods: both, count: 1, down: true, up: true }, HKL::default());
        let events: Vec<KEYBDINPUT> = i.events.iter().map(|e| unsafe { e.Anonymous.ki }).collect();
        let vks: Vec<u16> = events.iter().map(|ki| ki.wVk.0).collect();
        assert_eq!(vks, [keys::VK_LCONTROL, keys::VK_LSHIFT, 0x50, 0x50, keys::VK_LSHIFT, keys::VK_LCONTROL]);
        assert_eq!((events[2].wScan, events[3].wScan), (0x19, 0x19), "the scan code of the layout it goes to");
        assert!(!events[2].dwFlags.contains(KEYEVENTF_KEYUP) && events[3].dwFlags.contains(KEYEVENTF_KEYUP));
        assert!(events.iter().all(|ki| ki.dwExtraInfo == hook::TAG && !ki.dwFlags.contains(KEYEVENTF_UNICODE)));

        let item = |count, down, up| SendItem::StepKey { vk: 0x57, scan: 0x11, mods: Mods::default(), count, down, up };
        let mut capped = Inputs { events: Vec::new(), down: [false; 256] };
        capped.item(&item(4000000000, true, true), HKL::default());
        assert_eq!(capped.events.len(), 2000);
        assert_eq!(
            holds(&SendSpec { blind: false, items: vec![item(1, true, false), item(1, false, true), item(1, true, true)] }),
            [(0x57, true), (0x57, false)]
        );

        let src = include_str!("capture.rs");
        let send_keys = &src[src.find("pub fn send_keys(").unwrap()..];
        assert!(send_keys[..send_keys.find("\n}").unwrap()].contains("send_front(spec)"));
    }

    // Our own keys go by the layout of the window in front: on a thread with no Latin letters, parse_send's ^c is the text
    // "c", typed over the selection. keys.rs's step_keys_on_layouts reads what these strings send.
    #[test]
    fn own_keys_go_by_the_window_in_front() {
        let code = |src: &'static str| src.split("mod tests {").next().unwrap();
        for (file, src) in [("capture.rs", include_str!("capture.rs")), ("hook.rs", include_str!("hook.rs")), ("actions.rs", include_str!("actions.rs"))] {
            assert!(!code(src).contains("send_spec(&keys::parse_send("), "{file}");
        }
        let src = code(include_str!("capture.rs"));
        let keys_of = |f: &str| {
            let body = &src[src.find(f).unwrap()..];
            body[..body.find("\n}").unwrap()].to_string()
        };
        assert!(keys_of("fn copy(").contains(r#"send_front(match terminal(target, false) {"#));
        assert!(keys_of("fn paste_keys(").contains("send_front(match term {"));
        for f in ["fn send_front(", "fn send_typing("] {
            assert!(keys_of(f).contains("let hkl = front_layout();"), "{f}");
        }
    }

    #[test]
    fn keys_go_by_the_first_thread_with_a_layout() {
        let hkl = |n: usize| HKL(n as *mut _);
        let of = |thread: u32| match thread {
            0 => hkl(1),
            7 | 8 => hkl(thread as usize),
            _ => HKL::default(),
        };
        assert_eq!(layout_of_threads([7, 8], of), hkl(7), "the focused thread's");
        assert_eq!(layout_of_threads([0, 8], of), hkl(8), "no focus: the foreground thread's");
        assert_eq!(layout_of_threads([9, 8], of), hkl(8), "the focused thread has none");
        assert_eq!(layout_of_threads([9, 9], of), hkl(1), "neither has one: this thread's");
        assert_eq!(layout_of_threads([0, 0], of), hkl(1), "no window in front: this thread's");

        // Windows' own answers: a thread that never touched a window has no layout, as a classic console's
        let (id, wait) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let bare = std::thread::spawn(move || {
            id.0.send(unsafe { GetCurrentThreadId() }).unwrap();
            let _ = wait.1.recv();
        });
        let thread = id.1.recv().unwrap();
        let real = |t: u32| unsafe { GetKeyboardLayout(t) };
        assert!(real(thread).is_invalid(), "no layout");
        assert!(!real(0).is_invalid());
        assert_eq!(layout_of_threads([thread, thread], real), real(0));
        assert_eq!(layout_of_threads([0, thread], real), real(0));
        drop(wait.0);
        bare.join().unwrap();
        assert!(!front_layout().is_invalid());
    }

    #[test]
    fn send_repeats_are_capped() {
        let built = |spec: &str| {
            let mut i = Inputs { events: Vec::new(), down: [false; 256] };
            keys::parse_send(spec).items.iter().for_each(|item| i.item(item, keys::tests::layout("00000409")));
            i.events
        };
        // The wheel first: uncapped, its delta overflows before the others could allocate
        let wheel = built("{WheelDown 4000000000}");
        assert_eq!((wheel.len(), unsafe { wheel[0].Anonymous.mi.mouseData } as i32), (1, -120000));
        assert_eq!(built("{Tab 4000000000}").len(), 2000);
        assert_eq!(built("{Click 2000000000}").len(), 2000);
        assert_eq!(built("{LButton 4000000000}").len(), 2000);
        assert_eq!(built("{a 4000000000}").len(), 2000);
    }
}
