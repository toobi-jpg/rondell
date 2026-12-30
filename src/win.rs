use windows::{
    core::{s, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, GlobalFree, COLORREF, HANDLE, HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_CLOAKED, DWMWINDOWATTRIBUTE},
            Gdi::{
                CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow,
                SetWindowRgn, HDC, HGDIOBJ, HMONITOR, HRGN, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST, RGN_OR,
            },
        },
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            LibraryLoader::{GetModuleHandleA, GetProcAddress},
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Ole::CF_UNICODETEXT,
            Registry::HKEY_LOCAL_MACHINE,
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Accessibility::{SetWinEventHook, HWINEVENTHOOK},
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                CreateCursor, EnumWindows, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, IsChild, IsIconic, IsWindow, IsWindowVisible, SetCursorPos, SetForegroundWindow, SetLayeredWindowAttributes,
                SetSystemCursor, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, EVENT_SYSTEM_FOREGROUND, GA_ROOTOWNER, GWLP_HWNDPARENT,
                GWL_EXSTYLE, GW_HWNDNEXT, HWND_TOP, HWND_TOPMOST, LWA_ALPHA, MONITORINFOF_PRIMARY, SPI_SETCURSORS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SYSTEM_CURSOR_ID, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOW_EX_STYLE,
                WINEVENT_OUTOFCONTEXT, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
            },
        },
    },
};

use std::sync::{
    atomic::{AtomicBool, AtomicIsize, Ordering},
    Mutex, MutexGuard, OnceLock,
};
use windows::core::BOOL;
use windows::UI::ViewManagement::UISettings;

use crate::comp::R;
use crate::core::launcher::apps::reg_string;

pub fn cursor() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

pub fn set_cursor(x: i32, y: i32) {
    unsafe {
        let _ = SetCursorPos(x, y);
    }
}

static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);

// Hidden: every system cursor is a blank one (a window's own cursor can't hide it over other programs); shown again,
// they're reloaded from the user's scheme. Any thread, also the panic hook and the way out.
pub fn hide_cursor(hide: bool) {
    if CURSOR_HIDDEN.swap(hide, Ordering::Relaxed) == hide {
        return;
    }
    if !hide {
        return restore_cursors();
    }
    unsafe {
        // 32×32, AND mask all ones and XOR all zeros: the screen shows through
        let (and, xor) = ([0xFFu8; 128], [0u8; 128]);
        // arrow, I-beam, wait, cross, up arrow, the sizes, no, hand, app starting, help, pin, person
        for id in [32512, 32513, 32514, 32515, 32516, 32642, 32643, 32644, 32645, 32646, 32648, 32649, 32650, 32651, 32671, 32672] {
            // SetSystemCursor takes (and destroys) the handle: one each
            if let Ok(c) = CreateCursor(None, 0, 0, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast()) {
                let _ = SetSystemCursor(c, SYSTEM_CURSOR_ID(id));
            }
        }
    }
}

// Startup after a crash or a kill while the cursor was hidden: the user's scheme back
pub fn restore_cursors() {
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
}

// Work area (screen px) and scale factor of the monitor under the cursor
pub fn cursor_monitor() -> (RECT, f32) {
    let (x, y) = cursor();
    monitor_at(x, y)
}

pub fn monitor_at(x: i32, y: i32) -> (RECT, f32) {
    unsafe { monitor_info(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)).0 }
}

// Work area and scale factor of the monitor a window is (mostly) on
pub fn window_monitor(h: HWND) -> (RECT, f32) {
    unsafe { monitor_info(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)).0 }
}

// The whole rectangle (not the work area) and scale factor of the monitor at a point, or the one a window is (mostly) on
pub fn monitor_full_at(x: i32, y: i32) -> (RECT, f32) {
    unsafe { monitor_full(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)) }
}

pub fn window_monitor_full(h: HWND) -> (RECT, f32) {
    unsafe { monitor_full(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) }
}

// monitor_full_at with the monitor's device name ("\\.\DISPLAY2"): a press's `at` (rings.rs)
pub fn monitor_named_at(x: i32, y: i32) -> (String, RECT, f32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let (rect, scale) = monitor_full(mon);
        (monitor_info(mon).1, rect, scale)
    }
}

// The device name of the monitor a window is (mostly) on
pub fn window_monitor_name(h: HWND) -> String {
    unsafe { monitor_info(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)).1 }
}

unsafe fn monitor_full(mon: HMONITOR) -> (RECT, f32) {
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let _ = GetMonitorInfoW(mon, &mut mi.monitorInfo);
    let (mut dx, mut dy) = (96u32, 96u32);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    (mi.monitorInfo.rcMonitor, dx as f32 / 96.0)
}

// The monitor with this device name ("\\.\DISPLAY2")
pub fn monitor_by_name(name: &str) -> Option<(RECT, f32)> {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let (wanted, found) = &mut *(data.0 as *mut (String, Option<(RECT, f32)>));
        let (work_scale, device) = monitor_info(mon);
        if device.eq_ignore_ascii_case(wanted) {
            *found = Some(work_scale);
            return BOOL(0);
        }
        BOOL(1)
    }
    if name.is_empty() {
        return None;
    }
    let mut state: (String, Option<(RECT, f32)>) = (name.to_string(), None);
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut state as *mut _ as isize));
    }
    state.1
}

// Every monitor: device name, full rectangle (screen px), primary
pub fn monitors() -> Vec<(String, RECT, bool)> {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<(String, RECT, bool)>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(mon, &mut mi.monitorInfo);
        let (_, device) = monitor_info(mon);
        list.push((device, mi.monitorInfo.rcMonitor, mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0));
        BOOL(1)
    }
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

// Every monitor: work area (screen px), primary
pub fn work_areas() -> Vec<(RECT, bool)> {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<(RECT, bool)>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, &mut mi.monitorInfo).as_bool() {
            list.push((mi.monitorInfo.rcWork, mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0));
        }
        BOOL(1)
    }
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

unsafe fn monitor_info(mon: HMONITOR) -> ((RECT, f32), String) {
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let _ = GetMonitorInfoW(mon, &mut mi.monitorInfo);
    let (mut dx, mut dy) = (96u32, 96u32);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
    ((mi.monitorInfo.rcWork, dx as f32 / 96.0), String::from_utf16_lossy(&mi.szDevice[..len]))
}

pub fn set_ex_style(h: HWND, add: WINDOW_EX_STYLE, remove: WINDOW_EX_STYLE) {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | add.0 as isize) & !(remove.0 as isize));
    }
}

pub fn set_click_through(h: HWND, yes: bool) {
    if yes {
        set_ex_style(h, WS_EX_LAYERED | WS_EX_TRANSPARENT, Default::default());
        unsafe {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        }
    } else {
        set_ex_style(h, Default::default(), WS_EX_LAYERED | WS_EX_TRANSPARENT);
    }
}

pub fn set_owner(h: HWND, owner: HWND) {
    unsafe {
        SetWindowLongPtrW(h, GWLP_HWNDPARENT, owner.0 as isize);
    }
}

pub fn place(h: HWND, r: &RECT) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
    }
}

// place() for a Slint (winit) window: moved onto a monitor with another DPI, winit answers WM_DPICHANGED by
// rescaling it, so it's put back where it belongs
pub fn place_slint(h: HWND, r: &RECT) {
    place(h, r);
    let mut now = RECT::default();
    if unsafe { GetWindowRect(h, &mut now) }.is_ok() && now != *r {
        place(h, r);
    }
}

// Moves / resizes without changing the z-order
pub fn move_to(h: HWND, r: &RECT) {
    unsafe {
        let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn raise(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

// To the top of its band (never topmost): unlike SetForegroundWindow, z-order isn't locked to the foreground process
pub fn to_top(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn show(h: HWND, visible: bool) {
    unsafe {
        let _ = ShowWindow(h, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

// No DWM corners, border or shadow
pub fn plain_frame(h: HWND) {
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(33), &1u32 as *const u32 as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(34), &0xFFFF_FFFEu32 as *const u32 as _, 4);
    }
}

// Undocumented ACCENT_ENABLE_TRANSPARENTGRADIENT with a clear colour: the window becomes see-through
// except for what it draws, so the composition shapes underneath show
pub fn transparent_accent(h: HWND) {
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        gradient_abgr: u32,
        animation: u32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut AccentPolicy,
        size: usize,
    }
    type SetWca = unsafe extern "system" fn(HWND, *mut CompositionData) -> i32;
    unsafe {
        let Ok(user32) = GetModuleHandleA(s!("user32.dll")) else { return };
        if let Some(f) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) {
            let set_wca: SetWca = std::mem::transmute(f);
            let mut accent = AccentPolicy { state: 2, flags: 2, gradient_abgr: 0, animation: 0 };
            let mut data = CompositionData { attribute: 19, data: &mut accent, size: std::mem::size_of::<AccentPolicy>() };
            set_wca(h, &mut data);
        }
    }
}

// Limits where a window can be clicked (and drawn) to the given rectangles, in window coordinates
pub fn set_region(h: HWND, rects: &[R]) {
    unsafe {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        for r in rects {
            let part = CreateRectRgn(r.x.floor() as i32, r.y.floor() as i32, (r.x + r.w).ceil() as i32, (r.y + r.h).ceil() as i32);
            CombineRgn(Some(rgn), Some(rgn), Some(part), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(part.0));
        }
        SetWindowRgn(h, Some(rgn), true); // the system owns the region now
    }
}

// Limits where a window of `size` can be clicked (and drawn) to a rectangle with `radius` corners; None: all of it.
pub fn set_round_region(h: HWND, size: (i32, i32), radius: Option<f32>) {
    unsafe {
        let Some(r) = radius else {
            SetWindowRgn(h, None, true);
            return;
        };
        SetWindowRgn(h, Some(round_region(size, r)), true); // the system owns the region now
    }
}

// GDI's region isn't anti-aliased and its curve runs further in than its radius says: half the radius leaves whole every
// soft pixel of a corner the page draws anti-aliased at `radius`, at any scale (cut, they'd make the corner jagged)
fn round_region(size: (i32, i32), radius: f32) -> HRGN {
    let d = radius.round() as i32; // the ellipse's width: twice radius / 2
                                   // Right and bottom are exclusive
    unsafe { CreateRoundRectRgn(0, 0, size.0 + 1, size.1 + 1, d, d) }
}

pub fn open_external(url: &str) {
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(url));
    unsafe {
        ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(target.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

// The full path of the program that owns a window (None: no such window, or the process can't be asked)
pub fn process_image(h: HWND) -> Option<String> {
    let mut pid = 0u32;
    if h.is_invalid() || unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) } == 0 || pid == 0 {
        return None;
    }
    pid_image(pid)
}

// The full path of a process's program (None: it can't be asked)
pub fn pid_image(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

// Other programs' visible, titled top-level windows, front to back: (image path, title). Tool windows and cloaked
// ones (another virtual desktop, a suspended Store app) aren't on the taskbar, so they're left out.
pub fn top_windows() -> Vec<(String, String)> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<(String, String)>);
        if list.len() >= 2000 {
            return BOOL(0);
        }
        if !IsWindowVisible(h).as_bool() || is_own(h) || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4).is_ok() && cloaked != 0 {
            return BOOL(1);
        }
        let mut buf = [0u16; 512];
        let n = (GetWindowTextW(h, &mut buf).max(0) as usize).min(buf.len());
        let title = String::from_utf16_lossy(&buf[..n]).trim().to_string();
        if !title.is_empty() {
            if let Some(path) = process_image(h) {
                list.push((path, title));
            }
        }
        BOOL(1)
    }
    let mut list: Vec<(String, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

// Calls `f` whenever a window becomes the foreground window, any program's. Out of context: Windows posts the event to
// this thread's message loop, so `f` runs here, between messages, never inside another process. Kept for the app's life.
pub fn watch_foreground(f: fn(HWND)) {
    use std::sync::OnceLock;
    static ON_FOREGROUND: OnceLock<fn(HWND)> = OnceLock::new();
    unsafe extern "system" fn event(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
        refresh_quns();
        if !h.is_invalid() && !is_own(h) {
            LAST_OTHER.store(h.0 as isize, Ordering::Relaxed);
        }
        if let (Some(f), false) = (ON_FOREGROUND.get(), h.is_invalid()) {
            f(h);
        }
    }
    if ON_FOREGROUND.set(f).is_ok() {
        refresh_quns();
        let hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT) };
        if hook.is_invalid() {
            crate::log("foreground hook: not set (a click outside won't close the answer panel)");
        }
    }
}

// The last other program's window that came to the front (watch_foreground)
static LAST_OTHER: AtomicIsize = AtomicIsize::new(0);

// The shell says a full-screen app runs (a D3D game, presentation mode, busy): a call into the shell, too slow for the
// hook thread, so read where the foreground changes (watch_foreground) and kept here
static QUNS_FULL: AtomicBool = AtomicBool::new(false);

pub fn refresh_quns() {
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
    let full = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s));
    QUNS_FULL.store(full, Ordering::Relaxed);
}

// The foreground window is full screen (pure::full_screen; fullScreenAside): a few user32 reads, so asked only on a
// hotkey or gesture match, never per key; the shell's part as last read (refresh_quns)
pub fn fg_full_screen() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetShellWindow, GA_ROOT, GWL_STYLE, WS_CAPTION};
    unsafe {
        let h = GetAncestor(GetForegroundWindow(), GA_ROOT);
        if h.is_invalid() {
            return false;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        let shell = h == GetShellWindow() || matches!(String::from_utf16_lossy(&class[..n.min(class.len())]).as_str(), "Progman" | "WorkerW");
        let caption = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let (m, _) = window_monitor_full(h);
        let quns = QUNS_FULL.load(Ordering::Relaxed);
        crate::pure::full_screen(is_own(h), shell, quns, caption, (r.left, r.top, r.right, r.bottom), (m.left, m.top, m.right, m.bottom))
    }
}

// The window that was active before Rondell's (Settings, for Try it's Active window Screenshot): the last other program's
// window that came to the front while it's still up; else the first other program's window below the foreground one
pub fn last_other_foreground() -> isize {
    unsafe fn up(h: HWND) -> bool {
        let mut cloaked = 0u32;
        let cloaked = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4).is_ok() && cloaked != 0;
        IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !cloaked
    }
    unsafe {
        let last = HWND(LAST_OTHER.load(Ordering::Relaxed) as _);
        if !last.is_invalid() && up(last) {
            return last.0 as isize;
        }
        let mut h = GetForegroundWindow();
        while let Ok(next) = GetWindow(h, GW_HWNDNEXT) {
            if up(next) && !is_own(next) && GetWindowLongPtrW(next, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 {
                return next.0 as isize;
            }
            h = next;
        }
    }
    0
}

// Off the screen and back without losing the focus, its place or its taskbar button (DWM cloaks it)
pub fn cloak(h: HWND, on: bool) {
    let v = on as u32;
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &v as *const u32 as _, 4);
    }
}

// The window at the end of a window's parent and owner chain (a dialog's: the window it belongs to)
pub fn root_owner(h: HWND) -> HWND {
    unsafe { GetAncestor(h, GA_ROOTOWNER) }
}

pub fn is_child(parent: HWND, h: HWND) -> bool {
    unsafe { IsChild(parent, h).as_bool() }
}

// The window belongs to this process (Rondell's own: the prompt bar, Settings, their dialogs)
pub fn is_own(h: HWND) -> bool {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) != 0 && pid == std::process::id() }
}

// A mouse button is held (physical buttons: checking both covers swapped ones)
pub fn mouse_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
}

pub fn activate(h: HWND) {
    unsafe {
        let _ = SetForegroundWindow(h);
    }
}

// Held from every OpenClipboard to its CloseClipboard: Windows lets a second thread of this process open the clipboard
// while the first has it open, and one thread's close frees the data handles the other is still reading (the heap
// corruption Try it's tests hit, two of them reading the clipboard at once)
pub fn clipboard_lock() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

// How long a worker waits for a clipboard another app holds (a clipboard manager, a remote desktop client)
pub const CLIPBOARD_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

// Opens the clipboard, retrying every 10 ms while another app holds it, for at most `wait`. Our lock is taken per try,
// never held through the wait, so the UI thread's own short tries never queue behind a worker's long one. `stop`: given
// up between tries (a run's Stop)
pub(crate) fn open_clipboard_within(owner: Option<HWND>, wait: std::time::Duration, stop: &dyn Fn() -> bool) -> Option<MutexGuard<'static, ()>> {
    let until = std::time::Instant::now() + wait;
    retry_until(until, stop, || {
        let one = clipboard_lock();
        unsafe { OpenClipboard(owner) }.is_ok().then_some(one)
    })
}

// `f` until it gives something, every 10 ms, the last try at or after `until`; none once `stop` says so
fn retry_until<T>(until: std::time::Instant, stop: &dyn Fn() -> bool, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    loop {
        if let Some(t) = f() {
            return Some(t);
        }
        if std::time::Instant::now() >= until || stop() {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

// Another app may read what was just put on the clipboard (listeners do, at once): a paste's keys wait until it's free,
// so the target can open it (for at most `wait`)
pub fn clipboard_free(owner: Option<HWND>, wait: std::time::Duration) -> bool {
    open_clipboard_within(owner, wait, &|| false).map(|_one| unsafe { CloseClipboard() }).is_some()
}

// Puts text on the clipboard. owner: one of ours (with no owner window, Windows refuses the data). wait: how long
// another app may hold it (the UI thread: 100 ms at most, N1; a worker: CLIPBOARD_WAIT), unless `stop` says to give up
pub fn set_clipboard_text(owner: HWND, text: &str, wait: std::time::Duration, stop: &dyn Fn() -> bool) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let Some(_one) = open_clipboard_within(Some(owner), wait, stop) else { return false };
    unsafe {
        let set = EmptyClipboard().is_ok()
            && GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).is_ok_and(|mem| {
                let p = GlobalLock(mem) as *mut u16;
                if p.is_null() {
                    let _ = GlobalFree(Some(mem));
                    return false;
                }
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(mem);
                // Once set, the clipboard owns the memory
                let ok = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(mem.0))).is_ok();
                if !ok {
                    let _ = GlobalFree(Some(mem));
                }
                ok
            });
        let _ = CloseClipboard();
        set
    }
}

// Windows' build number (0: unknown), read once
pub fn windows_build() -> u32 {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| {
        reg_string(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", Some("CurrentBuildNumber"))
            .and_then(|b| b.trim().parse().ok())
            .unwrap_or(0)
    })
}

// Why the glass can't blur the desktop now, if it can't (comp.rs draws it in the Flat theme then), as rondell.log and the
// Settings page's noBlur name it: "windows10" (Windows 10 has no host backdrop) or "effects" (with Windows' transparency
// effects off, battery saver too, it comes black). RONDELL_NOBLUR=1 or =windows10 forces one in a test build. None too
// when Windows can't be asked: it blurs.
pub fn blur_off() -> Option<&'static str> {
    if let Some(v) = std::env::var_os("RONDELL_NOBLUR").filter(|_| !crate::paths::is_install()) {
        match v.to_str() {
            Some("1") => return Some("effects"),
            Some("windows10") => return Some("windows10"),
            _ => {}
        }
    }
    if (1..22000).contains(&windows_build()) {
        return Some("windows10");
    }
    matches!(UISettings::new().and_then(|s| s.AdvancedEffectsEnabled()), Ok(false)).then_some("effects")
}

// winit's event window ("Winit Thread Event Target", hidden only by being layered) counts as a visible top-level window,
// so taskkill's WM_CLOSE reaches it and its DefWindowProc destroyed it: the event loop then lost its wake-ups, so no
// post, timer or Exit ran again. Subclassed once the loop runs: a close from outside calls `on_close` instead
pub fn keep_event_window(on_close: fn()) {
    use windows::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{EnumThreadWindows, GetClassNameW},
    };
    unsafe extern "system" fn find(h: HWND, found: LPARAM) -> BOOL {
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut buf) }.max(0) as usize;
        if String::from_utf16_lossy(&buf[..n]) != "Winit Thread Event Target" {
            return true.into();
        }
        unsafe { *(found.0 as *mut Option<HWND>) = Some(h) };
        false.into()
    }
    let mut found: Option<HWND> = None;
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(find), LPARAM(&mut found as *mut _ as isize));
    }
    match found {
        Some(h) => close_calls(h, on_close),
        None => crate::log("exit: winit's event window not found"),
    }
}

// One window only: WM_CLOSE calls `on_close` and the window stays; everything else goes to its own procedure
fn close_calls(h: HWND, on_close: fn()) {
    use windows::Win32::{
        Foundation::{LRESULT, WPARAM},
        UI::WindowsAndMessaging::{CallWindowProcW, GWLP_WNDPROC, WM_CLOSE, WNDPROC},
    };
    static OLD: AtomicIsize = AtomicIsize::new(0);
    static ON_CLOSE: OnceLock<fn()> = OnceLock::new();
    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_CLOSE {
            if let Some(f) = ON_CLOSE.get() {
                f();
            }
            return LRESULT(0);
        }
        let old: WNDPROC = unsafe { std::mem::transmute(OLD.load(Ordering::Relaxed)) };
        unsafe { CallWindowProcW(old, h, msg, wp, lp) }
    }
    if ON_CLOSE.set(on_close).is_ok() {
        OLD.store(unsafe { SetWindowLongPtrW(h, GWLP_WNDPROC, proc as *const () as isize) }, Ordering::Relaxed);
    }
}

// The CPU time this thread has used, for a test's limit on its own work: wall-clock time also counts the wait for a core,
// so a busy PC would fail it. Windows charges it by the tick (~16 ms).
#[cfg(test)]
pub fn thread_cpu() -> std::time::Duration {
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentThread, GetThreadTimes},
    };
    let (mut start, mut end, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetThreadTimes(GetCurrentThread(), &mut start, &mut end, &mut kernel, &mut user) }.unwrap();
    let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    std::time::Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::Foundation::{HINSTANCE, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetTopWindow, RegisterClassW, WINDOW_STYLE, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_TOPMOST, WS_MINIMIZEBOX,
        WS_OVERLAPPEDWINDOW, WS_POPUP,
    };

    // Destroys the test's windows even when an assertion fails
    struct Windows(Vec<HWND>);
    impl Drop for Windows {
        fn drop(&mut self) {
            for &h in self.0.iter().rev() {
                unsafe {
                    let _ = DestroyWindow(h);
                }
            }
        }
    }

    // a comes before b in a z-order listing (top first); None: neither is in it
    fn above_in(order: impl IntoIterator<Item = HWND>, a: HWND, b: HWND) -> Option<bool> {
        order.into_iter().find(|&w| w == a || w == b).map(|w| w == a)
    }

    // a is above b on the desktop now, in one walk
    fn above(a: HWND, b: HWND) -> bool {
        let walk = std::iter::successors(unsafe { GetTopWindow(None) }.ok(), |&w| unsafe { GetWindow(w, GW_HWNDNEXT) }.ok());
        above_in(walk, a, b).expect("window not in the z-order")
    }

    #[test]
    fn above_in_finds_the_first_of_the_two() {
        let h = |n: isize| HWND(n as _);
        let order = [h(5), h(1), h(9), h(2)];
        assert_eq!(above_in(order, h(1), h(2)), Some(true), "1 is listed before 2");
        assert_eq!(above_in(order, h(2), h(1)), Some(false), "2 is listed after 1");
        assert_eq!(above_in(order, h(7), h(2)), Some(false), "only b listed: a isn't above it");
        assert_eq!(above_in(order, h(7), h(8)), None, "neither listed");
    }

    // Settings' corners at any scale: a pixel the page's rounded clip (settings.css) touches at all stays in the region,
    // or the corner goes jagged
    #[test]
    fn the_round_region_leaves_every_soft_corner_pixel() {
        use windows::Win32::Graphics::Gdi::PtInRegion;
        let (w, h) = (600, 400);
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let r = 14.0 * scale;
            let rgn = round_region((w, h), r);
            for y in 0..r.ceil() as i32 {
                for x in 0..r.ceil() as i32 {
                    // Its corner nearest the curve's centre
                    let (dx, dy) = ((r - (x + 1) as f32).max(0.0), (r - (y + 1) as f32).max(0.0));
                    if dx * dx + dy * dy < r * r {
                        for (px, py) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)] {
                            assert!(unsafe { PtInRegion(rgn, px, py) }.as_bool(), "scale {scale}: ({px}, {py})");
                        }
                    }
                }
            }
            unsafe {
                let _ = DeleteObject(HGDIOBJ(rgn.0));
            }
        }
    }

    // A clipboard another app holds for longer than 100 ms is waited for, within the bound
    #[test]
    fn a_busy_clipboard_is_waited_for_within_the_bound() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut tries = 0;
        let got = retry_until(start + Duration::from_secs(5), &|| false, || {
            tries += 1;
            // By tries, not tries in 300 ms: a busy PC stretches the sleeps between them, and the 5 s bound still ends a slow pace
            (start.elapsed() >= Duration::from_millis(300) && tries > 10).then_some(tries)
        });
        assert!(got.is_some(), "still trying after 100 ms: {tries}");
        // By tries, 10 ms apart: a busy PC only makes them fewer, and one that ignored the bound would reach the 50th
        let mut tries = 0;
        let got = retry_until(Instant::now() + Duration::from_millis(50), &|| false, || {
            tries += 1;
            (tries >= 50).then_some(())
        });
        assert_eq!(got, None, "gives up at the bound");
    }

    // A run's Stop ends the wait at the next try, long before the 5 s bound
    #[test]
    fn a_stop_ends_the_clipboard_wait() {
        use std::time::{Duration, Instant};
        let cancel = crate::core::CancelToken::new();
        let start = Instant::now();
        let stopper = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            stopper.cancel();
        });
        assert_eq!(retry_until(start + Duration::from_secs(5), &|| cancel.is_cancelled(), || None::<()>), None);
        assert!(start.elapsed() < Duration::from_secs(1), "stopped, not timed out: {:?}", start.elapsed());
    }

    // taskkill's WM_CLOSE to winit's event window asks to exit and leaves the window; other messages still reach
    // its own procedure. A hidden window of the test's own stands in for it
    #[test]
    fn a_close_from_outside_keeps_the_event_window() {
        use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_CLOSE, WM_SETTEXT};
        static CLOSED: AtomicBool = AtomicBool::new(false);
        unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, msg, wp, lp) }
        }
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: w!("Rondell.Test.EventWindow"), ..Default::default() };
            RegisterClassW(&class);
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Rondell.Test.EventWindow"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).unwrap();
            let _ws = Windows(vec![h]);
            close_calls(h, || CLOSED.store(true, Ordering::Relaxed));
            SendMessageW(h, WM_CLOSE, None, None);
            assert!(IsWindow(Some(h)).as_bool() && CLOSED.load(Ordering::Relaxed));
            SendMessageW(h, WM_SETTEXT, None, Some(LPARAM(w!("still here").as_ptr() as isize)));
            let mut buf = [0u16; 32];
            let n = GetWindowTextW(h, &mut buf) as usize;
            assert_eq!(String::from_utf16_lossy(&buf[..n]), "still here");
        }
    }

    // Settings' page window goes above a window opened after it: a refused SetForegroundWindow never raises it, so to_top
    // must. Hidden windows only: nothing shows or takes focus.
    // Ignored: real windows share the desktop's z-order with every other test and the user, so it flakes in a full run
    //   cargo test to_top_raises -- --ignored
    #[test]
    #[ignore]
    fn to_top_raises_the_page_above_a_later_window() {
        unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, msg, wp, lp) }
        }
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: w!("Rondell.Test.ToTop"), ..Default::default() };
            RegisterClassW(&class);
            let make = |ex: WINDOW_EX_STYLE, style: WINDOW_STYLE| {
                CreateWindowExW(ex, w!("Rondell.Test.ToTop"), w!(""), style, 0, 0, 100, 100, None, None, Some(instance), None).unwrap()
            };
            let mut ws = Windows(Vec::new());
            let page = make(WS_EX_APPWINDOW, WS_POPUP | WS_MINIMIZEBOX);
            ws.0.push(page);
            let other = make(Default::default(), WS_OVERLAPPEDWINDOW);
            ws.0.push(other);
            assert!(above(other, page), "setup: the later window starts above the page");

            to_top(page);

            assert!(above(page, other), "page above the other window");
            assert_eq!(GetWindowLongPtrW(page, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0, 0, "page isn't made topmost");
        }
    }
}
