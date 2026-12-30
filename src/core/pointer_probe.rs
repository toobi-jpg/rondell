// The pen and touch probe (docs/hotkeys-and-gestures.md): what WH_MOUSE_LL sees of a pen's barrel button, a
// touch press-and-hold and plain taps. InjectTouchInput (screen points) and a synthetic pen (Windows 10 1809+; its points
// from the virtual screen's top left) inject into a topmost window of the probe's own, so no tap lands on another app;
// every hook event and every button or pointer message the window gets is printed. Then the window takes
// WM_POINTER* itself, as winit does for Slint's windows.
//   cargo test pointer_probe -- --ignored --nocapture
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use windows::core::w;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Controls::{
            CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE, POINTER_FEEDBACK_DEFAULT, POINTER_TYPE_INFO,
            POINTER_TYPE_INFO_0,
        },
        HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::GetAsyncKeyState,
        Input::Pointer::{
            GetPointerType, InitializeTouchInjection, InjectSyntheticPointerInput, InjectTouchInput, POINTER_BUTTON_CHANGE_TYPE,
            POINTER_CHANGE_FIRSTBUTTON_DOWN, POINTER_CHANGE_FIRSTBUTTON_UP, POINTER_CHANGE_NONE, POINTER_CHANGE_SECONDBUTTON_DOWN,
            POINTER_CHANGE_SECONDBUTTON_UP, POINTER_FLAGS, POINTER_FLAG_DOWN, POINTER_FLAG_FIRSTBUTTON, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE,
            POINTER_FLAG_SECONDBUTTON, POINTER_FLAG_UP, POINTER_FLAG_UPDATE, POINTER_INFO, POINTER_PEN_INFO, POINTER_TOUCH_INFO, TOUCH_FEEDBACK_DEFAULT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageExtraInfo, GetMessageW, GetSystemMetrics,
            PostThreadMessageW, RegisterClassW, SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint, HC_ACTION, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT,
            PEN_FLAG_BARREL, PEN_FLAG_NONE, PEN_MASK_PRESSURE, POINTER_INPUT_TYPE, PT_PEN, PT_TOUCH, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, TOUCH_FLAG_NONE,
            TOUCH_MASK_CONTACTAREA, WH_MOUSE_LL, WM_CONTEXTMENU, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_POINTERDOWN,
            WM_POINTERUP, WM_POINTERUPDATE, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSW, WS_BORDER, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
        },
    },
};

use crate::pure;

const AT: (i32, i32, i32, i32) = (300, 200, 700, 420); // the window: x, y, width, height (physical px)
const FRAME: Duration = Duration::from_millis(16);
static TAKE: AtomicBool = AtomicBool::new(false); // the window answers WM_POINTER* itself (winit's way): the second part
static PEN_SEEN: AtomicBool = AtomicBool::new(false); // a pen's pointer message reached the window
static SWALLOW: AtomicBool = AtomicBool::new(false); // the hook swallows a pen's or finger's right button, as Rondell's does
static LOG: Mutex<Vec<(u128, String, u32)>> = Mutex::new(Vec::new());

fn ms() -> u128 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis()
}

// One line; a run of the same move or pointer update is one line with its count
fn note(text: String) {
    let mut log = LOG.lock().unwrap();
    let same = |t: &str| t.split(" at ").next() == text.split(" at ").next();
    match log.last_mut() {
        Some((_, t, n)) if (text.contains(" move ") || text.contains("POINTERUPDATE")) && same(t) => {
            *t = text;
            *n += 1;
        }
        _ => log.push((ms(), text, 1)),
    }
}

fn mouse_name(msg: u32) -> &'static str {
    match msg {
        WM_MOUSEMOVE => "move",
        WM_LBUTTONDOWN => "LBUTTONDOWN",
        WM_LBUTTONUP => "LBUTTONUP",
        WM_RBUTTONDOWN => "RBUTTONDOWN",
        WM_RBUTTONUP => "RBUTTONUP",
        WM_MBUTTONDOWN => "MBUTTONDOWN",
        WM_MBUTTONUP => "MBUTTONUP",
        _ => "other",
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
        note(format!(
            "hook {:<11} flags={:#x} injected={} extra={:#x} {:?} at {},{}",
            mouse_name(wp.0 as u32),
            m.flags,
            m.flags & LLMHF_INJECTED != 0,
            m.dwExtraInfo,
            pure::pointer_source(m.dwExtraInfo),
            m.pt.x,
            m.pt.y
        ));
        let right = matches!(wp.0 as u32, WM_RBUTTONDOWN | WM_RBUTTONUP);
        if right && SWALLOW.load(Ordering::Relaxed) && pure::pointer_source(m.dwExtraInfo) != pure::Pointer::Mouse {
            note("hook swallowed it".into());
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pointer = matches!(msg, WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP);
    if pointer {
        let mut kind = POINTER_INPUT_TYPE(0);
        let _ = unsafe { GetPointerType((wp.0 & 0xFFFF) as u32, &mut kind) };
        let name = match msg {
            WM_POINTERDOWN => "POINTERDOWN",
            WM_POINTERUP => "POINTERUP",
            _ => "POINTERUPDATE",
        };
        PEN_SEEN.fetch_or(kind == PT_PEN, Ordering::Relaxed);
        let kind = match kind {
            PT_PEN => "pen",
            PT_TOUCH => "touch",
            _ => "other",
        };
        note(format!("win  {name} {kind} taken={} at -", TAKE.load(Ordering::Relaxed)));
        if TAKE.load(Ordering::Relaxed) {
            return LRESULT(0);
        }
    } else if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_CONTEXTMENU) {
        let name = if msg == WM_CONTEXTMENU { "CONTEXTMENU" } else { mouse_name(msg) };
        note(format!("win  {name} extra={:#x}", unsafe { GetMessageExtraInfo() }.0));
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

// The hook on a thread of its own, as Rondell's: the window's thread stalls in DefWindowProc while Windows decides on a
// press-and-hold, longer than Windows waits on a hook
fn hook_thread(ready: mpsc::Sender<u32>) {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(instance), 0).unwrap();
        ready.send(GetCurrentThreadId()).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    }
}

// The probe's window, on a thread with a message loop; sends (window, thread id)
fn window_thread(ready: mpsc::Sender<(isize, u32)>) {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: w!("Rondell.PointerProbe"),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&class);
        let (x, y, cx, cy) = AT;
        let h = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("Rondell.PointerProbe"),
            w!("Rondell pointer probe"),
            WS_POPUP | WS_VISIBLE | WS_BORDER,
            x,
            y,
            cx,
            cy,
            None,
            None,
            Some(instance),
            None,
        )
        .unwrap();
        ready.send((h.0 as isize, GetCurrentThreadId())).unwrap();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(h);
    }
}

fn inject(dev: HSYNTHETICPOINTERDEVICE, info: POINTER_TYPE_INFO) {
    if let Err(e) = unsafe { InjectSyntheticPointerInput(dev, &[info]) } {
        note(format!("inject failed: {e}"));
    }
    std::thread::sleep(FRAME);
}

fn info(kind: POINTER_INPUT_TYPE, flags: POINTER_FLAGS, change: POINTER_BUTTON_CHANGE_TYPE, (x, y): (i32, i32)) -> POINTER_INFO {
    POINTER_INFO { pointerType: kind, pointerFlags: flags, ptPixelLocation: POINT { x, y }, ButtonChangeType: change, ..Default::default() }
}

// A synthetic device's points are from the virtual screen's top left, not the primary monitor's
fn pen(dev: HSYNTHETICPOINTERDEVICE, flags: POINTER_FLAGS, change: POINTER_BUTTON_CHANGE_TYPE, (x, y): (i32, i32), barrel: bool) {
    let contact = flags.0 & POINTER_FLAG_INCONTACT.0 != 0;
    let origin = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
    let pen = POINTER_PEN_INFO {
        pointerInfo: info(PT_PEN, flags, change, (x - origin.0, y - origin.1)),
        penFlags: if barrel { PEN_FLAG_BARREL } else { PEN_FLAG_NONE },
        penMask: PEN_MASK_PRESSURE,
        pressure: if contact { 512 } else { 0 },
        ..Default::default()
    };
    inject(dev, POINTER_TYPE_INFO { r#type: PT_PEN, Anonymous: POINTER_TYPE_INFO_0 { penInfo: pen } });
}

// Touch through InjectTouchInput (screen points, as the hook reports them)
fn touch(flags: POINTER_FLAGS, at: (i32, i32)) {
    let touch = POINTER_TOUCH_INFO {
        pointerInfo: info(PT_TOUCH, flags, POINTER_CHANGE_NONE, at),
        touchFlags: TOUCH_FLAG_NONE,
        touchMask: TOUCH_MASK_CONTACTAREA,
        rcContact: RECT { left: at.0 - 2, top: at.1 - 2, right: at.0 + 2, bottom: at.1 + 2 },
        ..Default::default()
    };
    if let Err(e) = unsafe { InjectTouchInput(&[touch]) } {
        note(format!("InjectTouchInput failed: {e}"));
    }
    std::thread::sleep(FRAME);
}

fn state(when: &str) {
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    let down = |vk: i32| (unsafe { GetAsyncKeyState(vk) }) < 0;
    note(format!("     {when}: cursor {},{} async L={} R={}", pt.x, pt.y, down(1), down(2)));
}

// A pen stroke: hover in, the tip down (with the barrel button: the second button), `still` frames, a drag of `drag`
// px, the tip up, hover, out of range
fn pen_stroke(dev: HSYNTHETICPOINTERDEVICE, at: (i32, i32), barrel: bool, still: u32, drag: i32) {
    let hover = POINTER_FLAG_INRANGE | POINTER_FLAG_UPDATE;
    let (button, down, up) = if barrel {
        (POINTER_FLAG_SECONDBUTTON, POINTER_CHANGE_SECONDBUTTON_DOWN, POINTER_CHANGE_SECONDBUTTON_UP)
    } else {
        (POINTER_FLAG_FIRSTBUTTON, POINTER_CHANGE_FIRSTBUTTON_DOWN, POINTER_CHANGE_FIRSTBUTTON_UP)
    };
    let contact = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | button;
    for _ in 0..5 {
        pen(dev, hover, POINTER_CHANGE_NONE, at, barrel);
    }
    pen(dev, contact | POINTER_FLAG_DOWN, down, at, barrel);
    for i in 0..still {
        pen(dev, contact | POINTER_FLAG_UPDATE, POINTER_CHANGE_NONE, at, barrel);
        if i == still / 2 {
            state("held");
        }
    }
    let steps = (drag / 4).max(0);
    for i in 1..=steps {
        pen(dev, contact | POINTER_FLAG_UPDATE, POINTER_CHANGE_NONE, (at.0 + i * 4, at.1), barrel);
    }
    let end = (at.0 + steps * 4, at.1);
    pen(dev, POINTER_FLAG_INRANGE | POINTER_FLAG_UP, up, end, barrel);
    for _ in 0..3 {
        pen(dev, hover, POINTER_CHANGE_NONE, end, barrel);
    }
    pen(dev, POINTER_FLAG_UPDATE, POINTER_CHANGE_NONE, end, barrel);
}

fn touch_stroke(at: (i32, i32), still: u32, drag: i32) {
    let contact = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
    touch(contact | POINTER_FLAG_DOWN, at);
    for i in 0..still {
        touch(contact | POINTER_FLAG_UPDATE, at);
        if i == still / 2 {
            state("held");
        }
    }
    let steps = (drag / 4).max(0);
    for i in 1..=steps {
        touch(contact | POINTER_FLAG_UPDATE, (at.0 + i * 4, at.1));
    }
    touch(POINTER_FLAG_UP, (at.0 + steps * 4, at.1));
}

#[test]
#[ignore]
fn pointer_probe() {
    let dpi = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    ms();
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::spawn(move || window_thread(tx));
    let (window, tid) = rx.recv().unwrap();
    let (tx, rx) = mpsc::channel();
    let hooks = std::thread::spawn(move || hook_thread(tx));
    let hook_tid = rx.recv().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let pen_dev = unsafe { CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_DEFAULT) }.expect("no synthetic pen");
    unsafe { InitializeTouchInjection(1, TOUCH_FEEDBACK_DEFAULT) }.expect("no touch injection");
    let p = (AT.0 + 200, AT.1 + 150);
    let under = unsafe { WindowFromPoint(POINT { x: p.0, y: p.1 }) }.0 as isize;
    note(format!("dpi aware: {}, the probe's window under {},{}: {}", dpi.is_ok(), p.0, p.1, under == window));
    assert_eq!(under, window, "the probe's window must be under its point: nothing is injected");
    // The pen only once one hover frame (no contact: at most a cursor move) reached the probe's own window
    pen(pen_dev, POINTER_FLAG_INRANGE | POINTER_FLAG_UPDATE, POINTER_CHANGE_NONE, p, false);
    std::thread::sleep(Duration::from_millis(150));
    let pen_ok = PEN_SEEN.load(Ordering::Relaxed);
    note(format!("pen hover reached the probe's window: {pen_ok}"));
    let hold = (1200 / FRAME.as_millis()) as u32;
    let case = |name: &str, f: &dyn Fn()| {
        note(format!("---- {name}"));
        f();
        std::thread::sleep(Duration::from_millis(700));
        state("after");
    };
    let pen_case = |name: &str, f: &dyn Fn()| if pen_ok { case(name, f) } else { note(format!("---- {name}: skipped")) };
    pen_case("(a) pen tip down with barrel, 0.5 s, drag 60 px, up", &|| pen_stroke(pen_dev, p, true, 30, 60));
    case("(b) touch hold 1.2 s still, lift", &|| touch_stroke(p, hold, 0));
    case("(c) touch hold 1.2 s, drag 100 px, lift", &|| touch_stroke(p, hold, 100));
    case("(d) touch tap", &|| touch_stroke(p, 3, 0));
    pen_case("(e) pen tap", &|| pen_stroke(pen_dev, p, false, 3, 0));
    pen_case("(f) pen hold 1.2 s, no barrel, lift", &|| pen_stroke(pen_dev, p, false, hold, 0));
    SWALLOW.store(true, Ordering::Relaxed);
    case("(b3) touch hold, the hook swallows the right button", &|| touch_stroke(p, hold, 0));
    case("(c3) touch hold and drag, the hook swallows the right button", &|| touch_stroke(p, hold, 100));
    SWALLOW.store(false, Ordering::Relaxed);
    TAKE.store(true, Ordering::Relaxed);
    case("(d2) touch tap, the window takes WM_POINTER", &|| touch_stroke(p, 3, 0));
    case("(b2) touch hold, the window takes WM_POINTER", &|| touch_stroke(p, hold, 0));
    pen_case("(e2) pen tap, the window takes WM_POINTER", &|| pen_stroke(pen_dev, p, false, 3, 0));
    pen_case("(a2) pen barrel, the window takes WM_POINTER", &|| pen_stroke(pen_dev, p, true, 30, 0));
    unsafe {
        DestroySyntheticPointerDevice(pen_dev);
        let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        let _ = PostThreadMessageW(hook_tid, WM_QUIT, WPARAM(0), LPARAM(0));
    }
    thread.join().unwrap();
    hooks.join().unwrap();
    for (t, text, n) in LOG.lock().unwrap().iter() {
        let times = if *n > 1 { format!(" (x{n})") } else { String::new() };
        println!("{t:>6} {text}{times}");
    }
}
