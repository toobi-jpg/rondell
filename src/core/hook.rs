// Hotkeys (the rings' and the pills' own, the wheel and the click ones) and the press session: a ring opens, waits for
// its trigger's release, and the pill chosen runs.
//
// WH_KEYBOARD_LL + WH_MOUSE_LL run on a thread of their own with its own GetMessageW loop (a slow hook is silently
// removed by Windows). The callbacks look up the hotkey table apply() hands that thread, read and set a few atomics,
// decide swallow / pass and send(CoreMsg::Hook); our own SendInput is tagged (TAG) and ignored, other injected input is
// not (mouse software injects keys). The thread also decides when a trigger is no longer held (its key, or all its
// modifiers, physically or logically) and sends TriggerUp. The press itself runs on the UI thread, below.
//
// Windows doesn't call the keyboard hook for input to our own windows (the bar, Settings, the answer panel's WebView2):
// raw keyboard input to a message-only window of the thread stands in while one of them has the keyboard, through the
// same state code, but can't swallow.
//
// A pen's buttons reach no hook (hovering, Windows sends no mouse event for them): while a pen key is a hotkey or
// Settings records one, the same window gets every pen's raw HID reports, read by their standard digitizer usages
// (pure::pen_state), and the mouse hook swallows the clicks Windows makes from a pen key Rondell took (pure::PenClicks).
//
// Record and replay (actions.rs) adds two modes: recording hands every key, click and wheel (and the pointer's moves,
// if asked) to the recorder's channel and turns the hotkeys off; a replay watches for input that isn't ours, which stops
// it. Either way the callbacks only read and set atomics and send.
use std::{
    cell::RefCell,
    collections::HashMap,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use windows::core::{w, PCWSTR};
use windows::Win32::{
    Devices::HumanInterfaceDevice::{HidP_GetUsages, HidP_Input, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA},
    Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        SystemInformation::GetTickCount,
        Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL},
    },
    UI::{
        Accessibility::{SKF_STICKYKEYSON, STICKYKEYS},
        Input::Ime::{ImmGetDefaultIMEWnd, IME_CMODE_NATIVE},
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetLastInputInfo, MapVirtualKeyW, RegisterHotKey, SendInput, ToUnicodeEx, UnregisterHotKey,
            HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, LASTINPUTINFO, MAPVK_VSC_TO_VK_EX, MOD_ALT,
            MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
        },
        Input::{
            GetRawInputData, GetRawInputDeviceInfoW, GetRegisteredRawInputDevices, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
            RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RIDI_PREPARSEDDATA, RID_INPUT, RIM_TYPEHID, RIM_TYPEKEYBOARD,
        },
        WindowsAndMessaging::{
            CallNextHookEx, CreateWindowExW, DefWindowProcW, GetAncestor, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetSystemMetrics,
            GetWindowThreadProcessId, KillTimer, PeekMessageW, PostThreadMessageW, RegisterClassW, SendMessageTimeoutW, SetTimer, SetWindowsHookExW,
            SystemParametersInfoW, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, GA_ROOTOWNER, GUITHREADINFO, HC_ACTION, HHOOK, HWND_MESSAGE, KBDLLHOOKSTRUCT,
            LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, RI_KEY_BREAK, RI_KEY_E0, SMTO_ABORTIFHUNG,
            SM_SWAPBUTTON, SPI_GETSTICKYKEYS, WH_KEYBOARD_LL, WH_MOUSE_LL, WINDOWS_HOOK_ID, WM_APP, WM_IME_CONTROL, WM_INPUT, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER, WM_XBUTTONDOWN, WM_XBUTTONUP,
            WNDCLASSW,
        },
    },
};

use super::{
    actions::{self, Raw},
    bookmarks::{
        self,
        ring::{Go, Typed, Where},
    },
    capture::{self, Captured},
    clipboard, engine, gesture,
    keys::{self, Hotkey, Mods, Side, Trigger, Wheel},
    media, rings, send, spawn_job, tray, voice, Core, CoreMsg, Practice, Press, PressId, RunId,
};
use crate::{app::App, pure, win};
#[cfg(test)]
use tests::raw_in_charge;

// What the hook thread reports
#[derive(Clone, Debug)]
pub enum HookEvent {
    TriggerDown { trigger: String, ring: Option<String>, at: Instant }, // a ring hotkey went down (at: the hook saw it): copy the selection, open its ring (None: the rules')
    TriggerUp { trigger: String, lost: bool, at: Instant }, // … and it's no longer held (at: the hook saw it): choose the hovered pill. lost: the hold was given up (another window took the foreground, a minute passed): no choice
    PillHotkey { pill: String },                            // a pill's own hotkey
    Wheel { up: bool, bright: bool, dial: bool }, // the wheel while a press waits on its held trigger (swallowed): bright: with the brightness key, else the volume; dial: over a dial (DIAL), only that dial's
    Click { x: i32, y: i32 },                     // a left / right button went down (passed on): hides the HUD, a tap ring
    ActionsEsc,                                   // Esc (swallowed) while a Record and replay recording gets ready: called off
    RingEsc,                                      // Esc (swallowed) while a ring is on screen: it closes (a held one's hold was given up)
    RunEsc,                                       // a bare Esc (swallowed) while the busy pill shows its × and no ring is on screen: every run stops
    ClipEsc,                                      // Esc (swallowed) while the clipboard panel opens and its page hasn't the keyboard yet: it closes
    Gesture { target: gesture::Target, from: (i32, i32) }, // a mouse gesture matched (gesture.rs), drawn from `from`: its pill runs, or its ring (the rules') opens for clicking
    PlayPauseKey { at: Instant },                          // the keyboard's Play / Pause key went down then (passed on): the song card shows what it did
    Abbrev { pill: String, len: usize, window: isize, seq: u32, hold: u32 }, // a pill's abbreviation was typed (its last key passed on) in `window`, INPUT_SEQ then: erase `len` characters, run the pill; the user's keys wait till abbrev_ends(hold)
}

// dwExtraInfo of our own SendInput: the hook lets it through untouched and keeps it out of the key state
pub const TAG: usize = 0x524F_4E44;
// … of the user's keys typed again after a Send or a snippet (hold_back): the hook takes them as the user's
pub const REPLAY: usize = TAG + 1;

// Our Sends under way (capture::send_all), an abbreviation's window (its match to its pill's paste or end) and the key
// events the keyboard hook held back meanwhile (vk, scan, extended, up, the modifiers down then: capture::mods_mask).
// SendInput isn't atomic while a low-level hook runs: a key typed during a Ctrl+V would get its Ctrl; one typed after a
// match would land before the snippet's text.
pub type HeldKey = (u16, u16, bool, bool, u8);
struct HeldBack {
    sends: u32,
    window: u32, // the open abbreviation window's number (0: none)
    last: u32,
    replays: bool, // send_ends handed held keys out to be typed again: until it hands out none, no key but those passes
    keys: Vec<HeldKey>,
    downs: Vec<u16>, // keys whose down is held: their up is too (N19)
}
static HELD_BACK: Mutex<HeldBack> = Mutex::new(HeldBack { sends: 0, window: 0, last: 0, replays: false, keys: Vec::new(), downs: Vec::new() });
const ABBREV_CAP: u32 = 1500; // ms after a match its window closes anyway: a slow pill never eats the typing

const RECENT_SCROLL: u64 = 600; // ms: a wheel notch this recent still counts as scrolling
const CLIP_MS: u64 = 10_000; // ms an opening clipboard panel's Esc is the hook's at most (a page that never says it has the keyboard)
const HOLD_POLL: u32 = 15; // ms
const RESYNC_POLL: u32 = 250;
const RESYNC_GIVE_UP: u64 = 120_000;
const MISSED_GRACE: u64 = 150; // ms Windows may have a key up that the hook has down before the hook counts its up missed
const AUDIT_POLL: u32 = 250; // ms: missed ups, and whether Windows dropped the hooks
const REHOOK_GAP: i32 = 1000; // ms of input the hooks didn't see: Windows may have removed them (LowLevelHooksTimeout)
const SAME_EVENT: u32 = 250; // ms apart the hook's and raw input's copies of one key event may be (pure::key_edge)
const WM_TABLE: u32 = WM_APP + 1;
const WM_GIVE_UP: u32 = WM_APP + 2;

// Keys down as the hook saw them (any input but ours): the physical state
static PHYS: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
static HOOKED: AtomicBool = AtomicBool::new(false); // both hooks are set: PHYS is the physical state
static PAUSED: AtomicBool = AtomicBool::new(false);
// A press session waits on its held trigger: the wheel is volume only then
static SESSION: AtomicBool = AtomicBool::new(false);
// The wheel was used during the press, and when (ms since start + 1; 0 = never)
static SCROLLED: AtomicBool = AtomicBool::new(false);
static LAST_SCROLL: AtomicU64 = AtomicU64::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
static RING: AtomicBool = AtomicBool::new(false); // a ring is on screen (the App says): Esc closes it
static STOP: AtomicBool = AtomicBool::new(false); // the busy status pill shows its × (the App says): Esc stops the runs
static CLIP_UNTIL: AtomicU64 = AtomicU64::new(0); // till then (now_ms; 0: no) the clipboard panel opens (the App says): Esc closes it
static DIAL: AtomicBool = AtomicBool::new(false); // the ring's hovered pill is a dial (the App says): the wheel turns it
static MOVE_WAKE: AtomicBool = AtomicBool::new(false); // the App's ticker rests: the next move wakes it (app::moved)
static HOLD_VK: AtomicU16 = AtomicU16::new(0); // the held trigger's key (0: no hold, or the wheel's): our windows drop it
static PEN_CATCH: AtomicU64 = AtomicU64::new(0); // Settings records a hotkey: its key catch's gen (0: none); pen keys and a mouse's side buttons go to it
                                                 // GetTickCount when each hook was last called: the keyboard hook can go quiet while the mouse one is still called
static LAST_KEY: AtomicU32 = AtomicU32::new(0);
static LAST_MOUSE: AtomicU32 = AtomicU32::new(0);
static LAST_POINT: AtomicU64 = AtomicU64::new(u64::MAX); // the mouse hook's last point (RONDELL_PERF=1 only: hook.mouse.still)
static KEY_FIRST: AtomicU32 = AtomicU32::new(0); // GetTickCount of the keyboard hook's first call since it was set (0 = none yet)
                                                 // Key downs and button downs the hooks saw (not ours): an abbreviation acts only while none came after it (N111)
static INPUT_SEQ: AtomicU32 = AtomicU32::new(0);
// The table apply() built, until the hook thread takes it
static NEXT: Mutex<Option<Table>> = Mutex::new(None);
// Record and replay: PREPARE (a recording gets ready: Esc is swallowed and calls it off), RECORD (input goes to the
// recorder, the hotkeys are off, Esc is swallowed: it ends the recording) or WATCH (a replay runs: input that isn't ours stops it,
// Esc is swallowed; OUTER is the mode under it, a replay among the steps before a recording); 0 = none
const PREPARE: u8 = 1;
const RECORD: u8 = 2;
const WATCH: u8 = 3;
static ACTIONS: AtomicU8 = AtomicU8::new(0);
static OUTER: AtomicU8 = AtomicU8::new(0);
static MOVES: AtomicBool = AtomicBool::new(false); // the recording keeps the pointer's moves
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
static POINTER: AtomicU64 = AtomicU64::new(0); // where the replay last put the pointer (x, y as u32 halves)
static MOVED: AtomicBool = AtomicBool::new(false); // the replay has put it somewhere: drift counts from then
static HELD: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256]; // keys down as the replay began (their repeat isn't the user taking over)
const NUDGE: i32 = 8; // px the user's mouse may drift during a replay before it counts as taking over
const VK_ESCAPE: u16 = 0x1B;
const VK_PLAY_PAUSE: u16 = 0xB3;
const VK_CAPITAL: u16 = 0x14;

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn async_down(vk: u16) -> bool {
    // (a test never reads the real keyboard: someone may type during a run)
    !cfg!(test) && (unsafe { GetAsyncKeyState(vk as i32) }) < 0
}

// Physically or logically down (the logical state counts: mouse software injects its keys)
fn down(vk: u16) -> bool {
    vk != 0 && (PHYS[vk as usize].load(Ordering::Relaxed) || async_down(vk))
}

// Ctrl, Alt, Shift or Win is down (either side)
fn mods_down() -> bool {
    [keys::VK_LCONTROL, keys::VK_RCONTROL, keys::VK_LMENU, keys::VK_RMENU, keys::VK_LSHIFT, keys::VK_RSHIFT, keys::VK_LWIN, keys::VK_RWIN].into_iter().any(down)
}

// The user holds this key (the hook's state, our own input left out): capture.rs presses held modifiers back after a Send
pub fn phys_down(vk: u16) -> bool {
    PHYS[vk as usize & 0xFF].load(Ordering::Relaxed)
}

// capture::send_all, before its SendInput: the user's keys wait until it's over
pub fn send_begins() {
    HELD_BACK.lock().unwrap_or_else(|e| e.into_inner()).sends += 1;
}

// … and after it: the keys held back meanwhile, in order, to type (REPLAY) before asking again; none: the Send is over.
// While another Send or an abbreviation's window is under way they wait for its end. Under the hook's lock: a key either
// joins the keys before the last (empty) answer or passes after it.
pub fn send_ends() -> Vec<HeldKey> {
    let mut h = HELD_BACK.lock().unwrap_or_else(|e| e.into_inner());
    if h.sends == 1 && h.window == 0 && !h.keys.is_empty() {
        h.replays = true;
        return std::mem::take(&mut h.keys);
    }
    h.sends = h.sends.saturating_sub(1);
    if h.sends == 0 && h.window == 0 {
        h.downs.clear();
        h.replays = false;
    }
    Vec::new()
}

// typed_key, at a match: the user's keys wait from now until its pill's paste has sent its keys or its run ends
// (abbrev_ends), so none lands between the abbreviation and its text. The window's number; a newer one takes over an
// open one's keys.
fn abbrev_holds() -> u32 {
    let mut h = HELD_BACK.lock().unwrap_or_else(|e| e.into_inner());
    h.last = h.last.wrapping_add(1).max(1);
    h.window = h.last;
    h.window
}

// … and its paste sent its keys (capture::paste: the app handles the keys after it), its run ended, it was refused or
// ABBREV_CAP passed (never on the hook thread): the keys held meanwhile are typed, as the user's. An older window's end,
// or 0, changes nothing.
pub fn abbrev_ends(hold: u32) {
    if abbrev_closes(hold) {
        capture::type_held("a snippet");
    }
}

// true: it was open; typing its keys counts as a Send under way (keys typed meanwhile still wait their turn)
fn abbrev_closes(hold: u32) -> bool {
    let mut h = HELD_BACK.lock().unwrap_or_else(|e| e.into_inner());
    if hold == 0 || h.window != hold {
        return false;
    }
    h.window = 0;
    h.sends += 1;
    true
}

// The keyboard hook, for a key event not ours (TAG): held back while an abbreviation's window is open or held keys wait
// or are typed again (but those), or while a Send runs if it's the user's (not `replay`ed, not `other` programs' injected)
// (true: swallow it). A modifier never is (the hotkeys and the replay see the real state; each held key keeps the ones
// down as it came), nor a down the hook acts on (`acts`); an up is held only when its down was (N19).
fn hold_back(vk: u16, sc: u16, ext: bool, up: bool, replay: bool, other: bool, acts: impl FnOnce() -> bool) -> bool {
    if keys::is_modifier(vk) {
        return false;
    }
    let mut h = HELD_BACK.lock().unwrap_or_else(|e| e.into_inner());
    let queued = h.replays || !h.keys.is_empty();
    if h.window == 0 && (h.sends == 0 || replay || other && !queued) {
        return false;
    }
    let held = if up {
        let i = h.downs.iter().position(|&d| d == vk);
        i.map(|i| h.downs.swap_remove(i)).is_some()
    } else {
        !acts()
    };
    if held {
        if !up && !h.downs.contains(&vk) {
            h.downs.push(vk);
        }
        h.keys.push((vk, sc, ext, up, held_mods(replay)));
    }
    held
}

// The modifiers down as a key is held: the hook's state, so ours (a Ctrl+V's Ctrl) never count; a replayed key's are
// Windows', the ones its replay typed it with
fn held_mods(replay: bool) -> u8 {
    capture::mods_mask(|vk| if replay { async_down(vk) } else { PHYS[vk as usize].load(Ordering::Relaxed) })
}

// A key down the hook acts on is never held back, so Esc and the hotkeys work while a snippet runs: Esc, a hotkey, any
// key while a ring is held or shown or Record and replay works
fn acts_now(input: Input) -> bool {
    matches!(input, Input::Key { vk: VK_ESCAPE, .. })
        || RING.load(Ordering::Relaxed)
        || ACTIONS.load(Ordering::Relaxed) != 0
        || STATE.with(|s| s.try_borrow().is_ok_and(|s| s.hold.is_some() || s.bound_with(input, down)))
}

// The safety net, once nothing runs any more (Core::release_stuck) or Rondell ends: a key or button Windows holds down
// that nobody holds gets its up (pure::stuck_keys). An up swallowed whose down got through (a hook call Windows gave up
// waiting for) would leave it down for good (a held Esc cancels every drag and drop). Never on the hook thread; what the
// user or another program holds is in PHYS, and what a keys step holds on purpose (`{Shift down}`) is capture's: both
// stay down, as do modifiers while StickyKeys is on.
pub fn release_stuck() {
    if !HOOKED.load(Ordering::Acquire) {
        return;
    }
    // Windows' state first: a key pressed meanwhile is in PHYS before it's down there
    let os: [bool; 256] = std::array::from_fn(|vk| async_down(vk as u16));
    let phys: [bool; 256] = std::array::from_fn(|vk| PHYS[vk].load(Ordering::Relaxed));
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let stuck = pure::stuck_keys(&os, &phys, &capture::held_on_purpose(), swapped, sticky_on());
    if !stuck.is_empty() {
        crate::log(&format!("keys: {} left down, let go", stuck.len()));
        capture::release(&stuck);
    }
}

// StickyKeys is on: a modifier Windows has down may be one it latched
fn sticky_on() -> bool {
    let mut sk = STICKYKEYS { cbSize: std::mem::size_of::<STICKYKEYS>() as u32, ..Default::default() };
    let got = unsafe { SystemParametersInfoW(SPI_GETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut _ as _), Default::default()) }.is_ok();
    got && sk.dwFlags.0 & SKF_STICKYKEYSON.0 != 0
}

pub fn pause(on: bool) {
    PAUSED.store(on, Ordering::Relaxed);
}

// The App, whenever its ring opens or closes: while one is on screen Esc closes it (the ring never has the keyboard)
pub fn ring_open(on: bool) {
    RING.store(on, Ordering::Relaxed);
}

// The clipboard panel (clip_panel.rs), as it opens and once its page has the keyboard or it closed: an Esc meanwhile,
// wherever it goes (the app it opened over, its window, a WebView whose page isn't there yet), closes it. CLIP_MS at most.
pub fn clip_opening(on: bool) {
    CLIP_UNTIL.store(if on { now_ms() + CLIP_MS } else { 0 }, Ordering::Relaxed);
}

// The App, after every message and tick: while the busy status pill shows its × Esc stops the runs (pure::esc_stops_runs);
// a run with nothing on screen leaves Esc to the app
pub fn stop_shown(on: bool) {
    STOP.store(on, Ordering::Relaxed);
}

// The App, after each reschedule: while its ticker rests (a settled ring, the busy pill's × under a still cursor) only a
// move tells it the cursor moved
pub fn wake_on_move(on: bool) {
    MOVE_WAKE.store(on, Ordering::Relaxed);
}

// The App, whenever the ring's hover moves: on a dial the wheel is the dial's, held trigger or not
pub fn dial_hover(on: bool) {
    DIAL.store(on, Ordering::Relaxed);
}

// A key of the hotkey being held reaches our own windows (raw input can't swallow it, T35), where it would type: they
// drop it. By its virtual key (WebView2's accelerators) or by the text it typed (the prompt bar)
pub fn chord_vk(vk: u16) -> bool {
    pure::chord_key(HOLD_VK.load(Ordering::Relaxed), vk)
}

pub fn chord_text(text: &str) -> bool {
    let held = HOLD_VK.load(Ordering::Relaxed);
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if held != 0 => keys::char_vk(c).is_some_and(|(vk, _)| pure::chord_key(held, vk)),
        _ => false,
    }
}

// The ring was closed another way (a click outside, a pill clicked): a hold still on is given up, so its release chooses
// nothing and a hold whose key-up the hook never sees doesn't stay on
pub fn give_up() {
    let thread = THREAD.load(Ordering::Acquire);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_GIVE_UP, WPARAM(0), LPARAM(0));
        }
    }
}

// Record and replay's recording gets ready (the steps before it run): Esc calls it off (HookEvent::ActionsEsc)
pub fn prepare() {
    set_actions(PREPARE);
}

// … and records: the input goes to actions::feed (the pointer's moves only with `moves`)
pub fn record(moves: bool) {
    MOVES.store(moves, Ordering::Relaxed);
    set_actions(RECORD);
}

// … and is over
pub fn record_off() {
    MOVES.store(false, Ordering::Relaxed);
    set_actions(0);
}

// A replay under way keeps its mode; the new one is what it goes back to
fn set_actions(mode: u8) {
    if ACTIONS.load(Ordering::Acquire) == WATCH {
        OUTER.store(mode, Ordering::Release);
    } else {
        ACTIONS.store(mode, Ordering::Release);
    }
}

// A replay runs (one at a time: actions.rs): from now on, input that isn't ours (and Esc) interrupts it
pub fn watch(on: bool) {
    if on {
        INTERRUPTED.store(false, Ordering::Relaxed);
        MOVED.store(false, Ordering::Relaxed);
        for (held, phys) in HELD.iter().zip(&PHYS) {
            held.store(phys.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        OUTER.store(ACTIONS.swap(WATCH, Ordering::AcqRel), Ordering::Release);
    } else if ACTIONS.load(Ordering::Acquire) == WATCH {
        ACTIONS.store(OUTER.swap(0, Ordering::AcqRel), Ordering::Release);
    }
}

pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::Relaxed)
}

fn pack(x: i32, y: i32) -> u64 {
    ((x as u32 as u64) << 32) | y as u32 as u64
}

fn unpack(v: u64) -> (i32, i32) {
    ((v >> 32) as u32 as i32, v as u32 as i32)
}

fn scrolled_recently() -> bool {
    let last = LAST_SCROLL.load(Ordering::Relaxed);
    SCROLLED.load(Ordering::Relaxed) || (last != 0 && now_ms() + 1 - last < RECENT_SCROLL)
}

// The media step's play / pause asks this: a tap that ends a scroll must not toggle playback (clears the flag)
pub fn take_scrolled() -> bool {
    let recent = scrolled_recently();
    SCROLLED.store(false, Ordering::Relaxed);
    recent
}

#[derive(Default)]
struct Table {
    triggers: Vec<(String, Option<String>, Hotkey)>, // ring hotkeys as written (without "$"), the ring they open (None: the rules')
    pills: Vec<(String, Hotkey)>,                    // pill id, its hotkey
    abbrevs: Vec<(String, String)>,                  // pill id, its abbreviation (pure::abbrev_ok), in table order
    excluded: Option<Value>,                         // excludedApps, when it names an app: every hotkey passes to them
    not_in: HashMap<String, Value>,                  // ring id → its notApps, for rings that name one: its own hotkeys pass to them
    own_apps: HashMap<String, Vec<Value>>,           // ring id → its rules' apps when each names some (rings::own_apps): elsewhere its own hotkeys pass
    bright: Vec<u16>,                                // media.brightnessWheel's key, left and right (none: off)
    full_screen_aside: bool,                         // fullScreenAside: every hotkey passes to a full-screen window
}

// media.brightnessWheel ("shift", "ctrl", "alt", "off", the default) as the keys the hook sees
fn bright_keys(settings: &Value) -> Vec<u16> {
    match settings["media"]["brightnessWheel"].as_str().unwrap_or("off") {
        "shift" => vec![keys::VK_LSHIFT, keys::VK_RSHIFT],
        "ctrl" => vec![keys::VK_LCONTROL, keys::VK_RCONTROL],
        "alt" => vec![keys::VK_LMENU, keys::VK_RMENU],
        _ => Vec::new(),
    }
}

// The global ring hotkeys, then each ring's own (docs/hotkeys-and-gestures.md), then pills' own; one that an
// earlier owner already has is skipped and named "(taken)" (the same key and modifiers however written; one its own
// list has twice is just skipped; rings whose rules' apps are apart share it). Err list: what can't be a hotkey.
fn build(settings: &Value) -> (Table, String) {
    let as_text = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    let mut table = Table { bright: bright_keys(settings), full_screen_aside: settings["fullScreenAside"] != false, ..Table::default() };
    let mut bad: Vec<String> = Vec::new();
    for hk in settings["hotkeys"].as_array().into_iter().flatten().filter_map(as_text) {
        let hk = hk.trim_start_matches('$').to_string();
        match keys::parse_hotkey(&hk) {
            Ok(parsed) if !table.triggers.iter().any(|(_, _, t)| t.same(&parsed)) => table.triggers.push((hk, None, parsed)),
            Ok(_) => {}
            Err(()) => bad.push(hk),
        }
    }
    // an off ring's keys and its pills' are free: it never opens, nor do they run
    let rings = settings["rings"].as_array().into_iter().flatten().filter(|r| !rings::is_off(r));
    for (ring, list) in rings.clone().filter_map(|r| Some((as_text(&r["id"]).filter(|id| !id.is_empty())?, r["hotkeys"].as_array()?))) {
        for hk in list.iter().filter_map(as_text).map(|h| h.trim_start_matches('$').to_string()).filter(|h| !h.is_empty()) {
            match keys::parse_hotkey(&hk) {
                // another ring's key is free for this one when their rules' apps are apart (rings::apps_apart): the
                // app in front picks which opens (trigger_hit)
                Ok(parsed) => match table
                    .triggers
                    .iter()
                    .find(|(_, owner, t)| t.same(&parsed) && !owner.as_ref().is_some_and(|o| *o != ring && rings::apps_apart(settings, o, &ring)))
                {
                    Some((_, owner, _)) if owner.as_ref() == Some(&ring) => {}
                    Some(_) => bad.push(format!("{hk} (taken)")),
                    None => table.triggers.push((hk, Some(ring.clone()), parsed)),
                },
                Err(()) => bad.push(hk),
            }
        }
    }
    let ring_pills = rings.filter_map(|r| r["pills"].as_array()).flatten();
    for pill in ring_pills.clone() {
        if let Some(a) = pill["abbrev"].as_str().and_then(pure::abbrev_ok) {
            table.abbrevs.push((as_text(&pill["id"]).unwrap_or_default(), a));
        }
    }
    // a library pill's key runs it too, after the rings' pills' (no ring to be off; only the key: N110 keeps to rings)
    for pill in ring_pills.chain(rings::keyed_library(settings)) {
        let Some(hk) = as_text(&pill["hotkey"]).map(|h| h.trim_start_matches('$').to_string()).filter(|h| !h.is_empty()) else { continue };
        match keys::parse_hotkey(&hk) {
            Ok(parsed) if table.triggers.iter().map(|(_, _, t)| t).chain(table.pills.iter().map(|(_, t)| t)).any(|t| t.same(&parsed)) => {
                bad.push(format!("{hk} (taken)"))
            }
            Ok(parsed) => table.pills.push((as_text(&pill["id"]).unwrap_or_default(), parsed)),
            Err(()) => bad.push(hk),
        }
    }
    table.excluded = Some(settings["excludedApps"].clone()).filter(rings::names_apps);
    for r in settings["rings"].as_array().into_iter().flatten().filter(|r| rings::names_apps(&r["notApps"])) {
        if let Some(id) = as_text(&r["id"]).filter(|id| !id.is_empty()) {
            table.not_in.insert(id, r["notApps"].clone());
        }
    }
    for (_, ring, _) in &table.triggers {
        if let Some((id, apps)) = ring.as_ref().and_then(|id| Some((id.clone(), rings::own_apps(settings, id)?))) {
            table.own_apps.insert(id, apps);
        }
    }
    (table, bad.join(", "))
}

// At startup: the hook thread, with the settings' hotkeys
pub fn start(settings: &Value) {
    apply(settings);
    let spawned = std::thread::Builder::new().name("hooks".into()).spawn(|| unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // the thread's message queue, for apply()'s post
                                                                 // A hook that answers late is removed for good (LowLevelHooksTimeout): this thread runs ahead of a busy PC
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        THREAD.store(GetCurrentThreadId(), Ordering::Release);
        take_table();
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.hook();
            s.raw_window = raw_input_window();
            s.sync_pen();
            s.audit_timer = SetTimer(None, 0, AUDIT_POLL, None);
        });
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            // What wakes this thread (RONDELL_PERF=1): a timer by id (timer.other: one already killed), raw input to our
            // window or (raw.other) another, a posted table or give-up. The hook callbacks run inside GetMessageW and
            // count themselves, as do sent messages (hook.raw.sent)
            if crate::perf::on() {
                crate::perf::count(match msg.message {
                    WM_TIMER => {
                        let ids = STATE.with(|s| s.try_borrow().map_or((0, 0, 0), |s| (s.audit_timer, s.hold_timer, s.resync_timer)));
                        match msg.wParam.0 {
                            id if id == ids.0 => "hook.wake.audit",
                            id if id == ids.1 => "hook.wake.timer.hold",
                            id if id == ids.2 => "hook.wake.timer.resync",
                            _ => "hook.wake.timer.other",
                        }
                    }
                    WM_INPUT if STATE.with(|s| s.try_borrow().is_ok_and(|s| s.raw_window == Some(msg.hwnd))) => "hook.wake.raw",
                    WM_INPUT => "hook.wake.raw.other",
                    WM_TABLE => "hook.wake.table",
                    WM_GIVE_UP => "hook.wake.give_up",
                    _ => "hook.wake.other",
                });
            }
            match msg.message {
                WM_TIMER => on_timer(msg.wParam.0),
                WM_TABLE => take_table(),
                WM_INPUT => {
                    on_raw_input(HRAWINPUT(msg.lParam.0 as _), msg.time);
                    DefWindowProcW(msg.hwnd, msg.message, msg.wParam, msg.lParam);
                    // frees the input
                }
                WM_GIVE_UP => {
                    guarded(|| {
                        with_state(|s| {
                            let mut out = Outcome::default();
                            s.give_up(&mut out, None);
                            out
                        })
                    });
                }
                _ => {}
            }
        }
    });
    if let Err(e) = spawned {
        crate::log(&format!("hotkeys: couldn't start: {e}"));
    }
}

// The settings changed: the hotkey table is rebuilt and handed to the hook thread, the mouse gestures to their worker
pub fn apply(settings: &Value) {
    static LAST_BAD: Mutex<String> = Mutex::new(String::new());
    gesture::apply(settings);
    let (table, bad) = build(settings);
    {
        let mut last = LAST_BAD.lock().unwrap_or_else(|e| e.into_inner());
        if !bad.is_empty() && *last != bad {
            send(CoreMsg::Hud { text: format!("Invalid hotkey: {bad}"), ms: 3000 });
        }
        *last = bad;
    }
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(table);
    let thread = THREAD.load(Ordering::Acquire);
    if thread != 0 {
        crate::perf::count("hook.post.table");
        unsafe {
            let _ = PostThreadMessageW(thread, WM_TABLE, WPARAM(0), LPARAM(0));
        }
    }
}

// (also after pen_catch: the pen's raw input follows)
fn take_table() {
    let next = NEXT.lock().unwrap_or_else(|e| e.into_inner()).take();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(t) = next {
            // one more than the longest: the character before an abbreviation tells whether it starts a word
            let cap = t.abbrevs.iter().map(|(_, a)| a.chars().count()).max().map_or(0, |n| n + 1);
            s.table = t;
            s.typed = pure::Typed::new(cap);
        }
        s.sync_pen();
    });
}

// Settings records a hotkey (op keyCatch; gen: its key catch's, 0: it stopped): pen keys are reported to it, wherever the
// pen is, instead of acting as hotkeys; a mouse's side buttons while Settings is in front (side_catch)
pub fn pen_catch(gen: u64) {
    PEN_CATCH.store(gen, Ordering::Release);
    let thread = THREAD.load(Ordering::Acquire);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_TABLE, WPARAM(0), LPARAM(0));
        }
    }
}

// ---------- the hook thread

type HookProc = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

#[derive(Clone, Copy)]
enum Input {
    Key { vk: u16, sc: u16, ext: bool },
    Wheel(Wheel),
}

struct Hold {
    trigger: String,
    vk: u16, // the key as it went down (0: the wheel, never held)
    mods: Mods,
    since: u64,
    window: isize,        // the foreground window's root owner at the press
    os_since: u64,        // since when Windows alone holds it (0: it doesn't)
    no_window_since: u64, // since when no window has the foreground (0: one has)
}

#[derive(Default)]
struct State {
    table: Table,
    hold: Option<Hold>,
    swallowed: Vec<u16>, // keys whose down we swallowed: their up is swallowed too (pure::swallow_down, after each down)
    hold_timer: usize,
    resync_timer: usize,
    resync_wait: isize,
    resync_until: u64,
    resync_blind: bool,     // the resync also resets keys we swallowed (Windows never has them down)
    missed_since: Vec<u64>, // pure::missed_ups' clock per key
    down_since: Vec<u64>,   // pure::missed_downs' clock per key
    kbd: Option<HHOOK>,
    mouse: Option<HHOOK>,
    hooked_at: u32,            // GetTickCount when both hooks were set
    kbd_reset: bool,           // the keyboard hook was set again for missed downs: not again before it's called (KEY_FIRST)
    raw_window: Option<HWND>,  // raw keyboard input's message-only window
    raw_at: u32,               // time of the last key event raw input applied, or input while ours had the keyboard: input the hooks didn't need to see
    edges: Vec<pure::KeyEdge>, // per key: the last event the hook or raw input applied (pure::key_edge)
    audit_timer: usize,
    fg: FgApp,
    bright_down: bool,   // the brightness key went down (swallowed) while a ring trigger was held
    typed: pure::Typed,  // what was typed last, for the abbreviations (N110; capped at the longest + 1)
    typed_in: isize,     // the foreground window it was typed in: another one clears it
    typed_seq: u32,      // INPUT_SEQ at the last key typed_key saw: a gap is input it missed (the state was busy)
    dead: bool,          // the last key was a dead key: the next character is the app's composed one, not kept
    abbrev_timer: usize, // ABBREV_CAP after the last match: its window closes (abbrev_ends) if still open
    abbrev_hold: u32,
    pen_on: bool,                       // pens' raw input is registered (a pen key is a hotkey, or Settings records one)
    pens: Vec<(isize, pure::PenState)>, // each pen device's buttons, by raw input's device handle (pure::pen_edges)
    pen_data: HashMap<isize, Vec<u64>>, // each device's preparsed HID data (u64s: aligned; empty: not readable)
    pen_clicks: pure::PenClicks,        // the clicks Windows makes from a pen key Rondell took
}

// The foreground window, its process and that program's exe (lowercase, "" = unknown), as last looked up
#[derive(Default)]
struct FgApp {
    window: isize,
    pid: u32,
    exe: String,
}

impl FgApp {
    // The exe is looked up again only when another window or process has the foreground (two cheap reads otherwise);
    // asked only for a hotkey that has apps to stay out of
    fn exe(&mut self) -> String {
        let fg = unsafe { GetForegroundWindow() };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
        if (fg.0 as isize, pid) != (self.window, self.pid) {
            self.exe = win::process_image(fg).and_then(|p| pure::exe_name(&p)).unwrap_or_default();
            (self.window, self.pid) = (fg.0 as isize, pid);
        }
        self.exe.clone()
    }
}

// Rondell stays out of the foreground app (rings::stays_out): it's full screen (fullScreenAside), one of excludedApps, or
// for a ring's own hotkey of its notApps or in none of its rules' apps (rings::own_out). The app is only asked for when
// there's a list to check it against.
fn stays_out(table: &Table, ring: Option<&str>, app: impl FnOnce() -> String) -> bool {
    if table.full_screen_aside && win::fg_full_screen() {
        return true;
    }
    let not_in = ring.and_then(|r| table.not_in.get(r));
    let own = ring.and_then(|r| table.own_apps.get(r));
    if table.excluded.is_none() && not_in.is_none() && own.is_none() {
        return false;
    }
    let app = app();
    table.excluded.as_ref().is_some_and(|l| rings::app_out(l, &app))
        || not_in.is_some_and(|l| rings::app_out(l, &app))
        || own.is_some_and(|l| !l.iter().any(|a| rings::app_in(a, &app)))
}

// The ring hotkey a key down is: of the triggers it matches (rings may share an own key for apps apart: build), the first
// Rondell doesn't stay out of; a press already held goes on as it began. (whether any matched, that one): one matched
// and none left, the key passes untouched
fn trigger_hit<'a>(
    table: &'a Table,
    hit: impl Fn(&Hotkey) -> bool,
    held: Option<&str>,
    mut app: impl FnMut() -> String,
) -> (bool, Option<&'a (String, Option<String>, Hotkey)>) {
    let mut bound = false;
    for t in table.triggers.iter().filter(|t| hit(&t.2)) {
        bound = true;
        if held == Some(t.0.as_str()) || !stays_out(table, t.1.as_deref(), &mut app) {
            return (true, Some(t));
        }
    }
    (bound, None)
}

// What a callback decided; done once the state isn't borrowed (SendInput and send never run inside the borrow)
#[derive(Default)]
struct Outcome {
    swallow: bool,
    mask: bool,
    events: Vec<HookEvent>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn key_ok(k: &keys::Key, vk: u16, sc: u16, ext: bool) -> bool {
    if k.vk == 0 {
        return k.sc == sc;
    }
    if k.sc != 0 && k.sc != sc {
        return false;
    }
    let vk_ok = k.vk == vk
        || match k.vk {
            keys::VK_CONTROL => matches!(vk, keys::VK_LCONTROL | keys::VK_RCONTROL),
            keys::VK_MENU => matches!(vk, keys::VK_LMENU | keys::VK_RMENU),
            keys::VK_SHIFT => matches!(vk, keys::VK_LSHIFT | keys::VK_RSHIFT),
            _ => false,
        };
    vk_ok && k.ext.is_none_or(|e| e == ext)
}

// The hotkey's modifiers are down (the logical state, which also heals what the hook missed) and,
// without "*", no others
fn mods_ok(m: &Mods, wildcard: bool, key_vk: u16, down: impl Fn(u16) -> bool) -> bool {
    m.each().into_iter().all(|(side, l, r)| {
        if key_vk == l || key_vk == r {
            return true; // the key itself is this modifier
        }
        let (ld, rd) = (down(l), down(r));
        match side {
            Side::No => wildcard || !(ld || rd),
            Side::Any => ld || rd,
            Side::Left => ld && (wildcard || !rd),
            Side::Right => rd && (wildcard || !ld),
        }
    })
}

// `down`: whether a modifier is down (async_down, or with the keys held back too: acts_now)
fn matches(hk: &Hotkey, input: Input, down: impl Fn(u16) -> bool) -> bool {
    match (hk.trigger, input) {
        (Trigger::Key(k), Input::Key { vk, sc, ext }) => key_ok(&k, vk, sc, ext) && mods_ok(&hk.mods, hk.wildcard, vk, down),
        (Trigger::Wheel(w), Input::Wheel(d)) => w == d && mods_ok(&hk.mods, hk.wildcard, 0, down),
        (Trigger::PenButton, Input::Key { vk: pure::PEN_BUTTON, .. })
        | (Trigger::PenButton2, Input::Key { vk: pure::PEN_BUTTON2, .. })
        | (Trigger::PenEraser, Input::Key { vk: pure::PEN_ERASER, .. })
        | (Trigger::TouchHold, Input::Key { vk: pure::TOUCH_HOLD, .. }) => mods_ok(&hk.mods, hk.wildcard, 0, down),
        _ => false,
    }
}

// The characters a key down types in `fg` (its thread's layout), from the modifiers the hook knows and Caps Lock; "" for
// none (Win, or Ctrl or Alt alone, makes a shortcut; Ctrl + Alt is AltGr), None for a dead key. ToUnicodeEx's flag 4
// leaves the keyboard's own dead-key state alone, as actions.rs chars does.
fn key_text(vk: u16, sc: u16, fg: HWND) -> Option<String> {
    let (ctrl, alt) = (down(keys::VK_LCONTROL) || down(keys::VK_RCONTROL), down(keys::VK_LMENU) || down(keys::VK_RMENU));
    if down(keys::VK_LWIN) || down(keys::VK_RWIN) || ctrl != alt {
        return Some(String::new());
    }
    let mut state = [0u8; 256];
    for (any, l, r) in [
        (keys::VK_SHIFT, keys::VK_LSHIFT, keys::VK_RSHIFT),
        (keys::VK_CONTROL, keys::VK_LCONTROL, keys::VK_RCONTROL),
        (keys::VK_MENU, keys::VK_LMENU, keys::VK_RMENU),
    ] {
        for vk in [l, r].into_iter().filter(|vk| down(*vk)) {
            state[vk as usize] = 0x80;
            state[any as usize] = 0x80;
        }
    }
    state[VK_CAPITAL as usize] = (!cfg!(test) && unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0) as u8;
    let hkl = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(fg, None)) };
    let mut buf = [0u16; 8];
    let n = unsafe { ToUnicodeEx(vk as u32, sc as u32, &state, &mut buf, 4, Some(hkl)) };
    if n < 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]).chars().filter(|c| !c.is_control()).collect())
}

fn foreground_root() -> isize {
    unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER).0 as isize }
}

// One hook set, or set again (the old one goes first)
fn set_hook(old: Option<HHOOK>, kind: WINDOWS_HOOK_ID, proc: HookProc) -> Option<HHOOK> {
    if let Some(h) = old {
        unsafe {
            let _ = UnhookWindowsHookEx(h);
        }
    }
    let module = unsafe { GetModuleHandleW(None) }.ok().map(|m| HINSTANCE(m.0));
    match unsafe { SetWindowsHookExW(kind, Some(proc), module, 0) } {
        Ok(h) => Some(h),
        Err(e) => {
            crate::log(&format!("hotkeys: hook not set: {e}"));
            None
        }
    }
}

// Raw keyboard input for the hook thread: a message-only window of its own, sent every key whichever window has the
// keyboard (RIDEV_INPUTSINK); the thread's loop reads WM_INPUT
fn raw_input_window() -> Option<HWND> {
    // Only sent messages get here (the loop hands WM_INPUT to DefWindowProcW): each woke the thread inside GetMessageW
    unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        crate::perf::count("hook.raw.sent");
        unsafe { DefWindowProcW(h, msg, wp, lp) }
    }
    let instance = HINSTANCE(unsafe { GetModuleHandleW(None) }.ok()?.0);
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: w!("Rondell.RawKeys"), ..Default::default() };
    let made = unsafe {
        RegisterClassW(&class);
        CreateWindowExW(
            Default::default(),
            w!("Rondell.RawKeys"),
            PCWSTR::null(),
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )
    };
    match made {
        Ok(h) => {
            register_raw(h);
            Some(h)
        }
        Err(e) => {
            crate::log(&format!("hotkeys: no raw keyboard input: {e}"));
            None
        }
    }
}

// The keyboard's raw input goes to `h` (one window per process gets it: the last to register, winit's included)
fn register_raw(h: HWND) {
    let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: h };
    if let Err(e) = unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32) } {
        crate::log(&format!("hotkeys: no raw keyboard input: {e}"));
    }
}

// Another window has the keyboard's raw input (false when that can't be told)
fn raw_taken(h: HWND) -> bool {
    let mut devices = [RAWINPUTDEVICE::default(); 16];
    let mut n = devices.len() as u32;
    let got = unsafe { GetRegisteredRawInputDevices(Some(devices.as_mut_ptr()), &mut n, std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
    got != u32::MAX && !devices[..got as usize].iter().any(|d| d.usUsagePage == 1 && d.usUsage == 6 && d.hwndTarget == h)
}

// Raw input stands in for the keyboard hook while the keyboard focus (else the active or foreground window) is in one
// of our windows, a WebView2 child window of another process in it included: Windows doesn't call the hook then
// (a test never reads the real focus: tests::raw_in_charge)
#[cfg(not(test))]
fn raw_in_charge() -> bool {
    let mut gui = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let got = unsafe { GetGUIThreadInfo(0, &mut gui) }.is_ok();
    let fg = unsafe { GetForegroundWindow() };
    let w = [gui.hwndFocus, gui.hwndActive].into_iter().filter(|_| got).chain([fg]).find(|w| !w.is_invalid());
    w.is_some_and(|w| win::is_own(unsafe { GetAncestor(w, GA_ROOT) }))
}

// Pens' raw input goes to `h` (on), or nowhere (off): pens (0x0D 0x02) and external tablets' digitizers (0x0D 0x01)
// (false: it failed, so the next sync tries again)
fn register_pen(h: HWND, on: bool) -> bool {
    let (flags, target) = if on { (RIDEV_INPUTSINK, h) } else { (RIDEV_REMOVE, HWND::default()) };
    let devices = [0x02, 0x01].map(|usage| RAWINPUTDEVICE { usUsagePage: pure::HID_DIGITIZER, usUsage: usage, dwFlags: flags, hwndTarget: target });
    let done = unsafe { RegisterRawInputDevices(&devices, std::mem::size_of::<RAWINPUTDEVICE>() as u32) };
    if let Err(e) = &done {
        crate::log(&format!("hotkeys: pen input not {}: {e}", if on { "registered" } else { "removed" }));
    }
    done.is_ok()
}

// A device's preparsed HID data, which HidP_GetUsages reads its reports with (empty: none to be had)
fn preparsed(device: HANDLE) -> Vec<u64> {
    let mut size = 0u32;
    unsafe { GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, None, &mut size) };
    let mut data = vec![0u64; (size as usize).div_ceil(8)];
    let got = unsafe { GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, Some(data.as_mut_ptr() as _), &mut size) };
    if size == 0 || got == u32::MAX {
        Vec::new()
    } else {
        data
    }
}

// WM_INPUT: a key event (named as the hook names it; our own Send, TAG in ExtraInformation (N20), and fake keys left
// out), or a pen's report
fn on_raw_input(h: HRAWINPUT, time: u32) {
    let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    // u64s: RAWINPUT's alignment. A keyboard's and a pen's fit the stack; a longer HID report is asked its size
    let mut stack = [0u64; 32];
    let mut heap = Vec::new();
    let mut size = std::mem::size_of_val(&stack) as u32;
    let mut read = unsafe { GetRawInputData(h, RID_INPUT, Some(stack.as_mut_ptr() as _), &mut size, header) };
    let buf: &mut [u64] = if read != u32::MAX {
        &mut stack
    } else {
        unsafe { GetRawInputData(h, RID_INPUT, None, &mut size, header) };
        heap.resize((size as usize).div_ceil(8).max(std::mem::size_of::<RAWINPUT>().div_ceil(8)), 0);
        read = unsafe { GetRawInputData(h, RID_INPUT, Some(heap.as_mut_ptr() as _), &mut size, header) };
        &mut heap
    };
    if read == u32::MAX || (read as usize) < std::mem::size_of::<RAWINPUTHEADER>() {
        return;
    }
    let raw = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
    if raw.header.dwType == RIM_TYPEHID.0 {
        let hid = unsafe { raw.data.hid };
        let start = std::mem::offset_of!(RAWINPUT, data) + std::mem::size_of::<u32>() * 2; // RAWHID's bRawData
        let (each, len) = (hid.dwSizeHid as usize, hid.dwSizeHid as usize * hid.dwCount as usize);
        if each == 0 || start + len > read as usize {
            return;
        }
        let device = raw.header.hDevice;
        let bytes = unsafe { std::slice::from_raw_parts_mut((buf.as_mut_ptr() as *mut u8).add(start), len) };
        return on_pen_input(device, bytes, each);
    }
    if raw.header.dwType != RIM_TYPEKEYBOARD.0 {
        return;
    }
    let k = unsafe { raw.data.keyboard };
    if k.ExtraInformation as usize == TAG || k.VKey == 0 || k.VKey >= 0xFF {
        return;
    }
    let ext = k.Flags as u32 & RI_KEY_E0 != 0;
    let up = k.Flags as u32 & RI_KEY_BREAK != 0;
    let vk = pure::raw_vk(k.VKey, k.MakeCode, ext);
    let sc = (k.MakeCode & 0xFF) | if ext { 0x100 } else { 0 };
    key_event(vk, sc, ext, up, time, true);
}

// A pen device's reports (`each` bytes apiece): the buttons on by its digitizer usages, whatever the brand or layout; a
// report HidP can't read (another report id) changes nothing. Each pen key's edge goes on to pen_key, each tip down to
// PenClicks.
fn on_pen_input(device: HANDLE, reports: &mut [u8], each: usize) {
    let edges = STATE.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return Vec::new() };
        let s = &mut *s;
        if !s.pen_on {
            return Vec::new();
        }
        let data = s.pen_data.entry(device.0 as isize).or_insert_with(|| preparsed(device));
        if data.is_empty() {
            return Vec::new();
        }
        let mut edges = Vec::new();
        for report in reports.chunks_exact_mut(each) {
            let mut usages = [0u16; 32];
            let mut n = usages.len() as u32;
            let status = unsafe {
                HidP_GetUsages(HidP_Input, pure::HID_DIGITIZER, None, usages.as_mut_ptr(), &mut n, PHIDP_PREPARSED_DATA(data.as_ptr() as isize), report)
            };
            if status != HIDP_STATUS_SUCCESS {
                continue;
            }
            let (keys, tip) = pure::pen_edges(&mut s.pens, device.0 as isize, pure::pen_state(&usages[..(n as usize).min(usages.len())]));
            // in report order, a tip after its report's keys: a release then a tip down leaves no late click to take
            edges.extend(keys.into_iter().map(Some));
            edges.extend(tip.then_some(None));
        }
        edges
    });
    for edge in edges {
        match edge {
            Some((vk, down)) => pen_key(vk, down),
            None => STATE.with(|s| s.try_borrow_mut().map(|mut s| s.pen_clicks.tip_down()).unwrap_or_default()),
        }
    }
}

// A pen key went down or up: to Settings while it records a hotkey (pen_catch), else through the hotkeys as a key is
// (raw input can't swallow; whether the press was Rondell's decides Windows' clicks from it: PenClicks)
fn pen_key(vk: u16, down: bool) {
    let repeat = PHYS[vk as usize].swap(down, Ordering::Relaxed) && down;
    let gen = PEN_CATCH.load(Ordering::Acquire);
    if gen != 0 && down {
        if let Some(name) = pure::pen_name(vk) {
            send(CoreMsg::Reply(json!({"op": "keyCatch", "gen": gen, "pen": name})));
        }
    }
    let mode = ACTIONS.load(Ordering::Relaxed);
    if mode == WATCH && down {
        INTERRUPTED.store(true, Ordering::Relaxed);
    }
    guarded(|| with_state(|s| s.pen_key(vk, down, repeat, gen != 0, mode, now_ms())));
}

// A mouse button went down: a side button while Settings records a hotkey (pen_catch) goes to it as a pen key does,
// whichever hotkey has it (true: the press is the recorder's, State::caught). With another program in front the recording
// ends, as it does at a key there (keycatch.rs), and the press isn't the recorder's.
fn side_catch(button: u16) -> bool {
    let Some(name) = pure::side_name(button) else { return false };
    let gen = PEN_CATCH.load(Ordering::Acquire);
    if gen == 0 {
        return false;
    }
    let ours = raw_in_charge();
    let (what, value) = if ours { ("pen", name) } else { ("end", "focus") };
    send(CoreMsg::Reply(json!({"op": "keyCatch", "gen": gen, what: value})));
    ours
}

impl State {
    // Sets both hooks, or sets them again: Windows removes a hook that answered too late without a word
    fn hook(&mut self) {
        self.mouse = set_hook(self.mouse.take(), WH_MOUSE_LL, mouse_proc);
        self.hook_kbd();
        self.hooked_at = unsafe { GetTickCount() };
        LAST_KEY.store(self.hooked_at, Ordering::Relaxed);
        LAST_MOUSE.store(self.hooked_at, Ordering::Relaxed);
        self.raw_at = self.hooked_at;
        self.kbd_reset = false;
    }

    // Pens' raw input is registered only while it's wanted: a pen key is a hotkey, or Settings records one (a hovering
    // pen reports ~200 times a second). It stays till no pen key is down (pen_key asks again at each up): a key just
    // recorded, still held as the new hotkey is saved, would go down afresh and fire, and its release's click pass
    fn sync_pen(&mut self) {
        let hotkeys = self.table.triggers.iter().map(|t| &t.2).chain(self.table.pills.iter().map(|p| &p.1));
        let want = PEN_CATCH.load(Ordering::Acquire) != 0
            || hotkeys.into_iter().any(|hk| matches!(hk.trigger, Trigger::PenButton | Trigger::PenButton2 | Trigger::PenEraser));
        let held = pure::PEN_KEYS.iter().any(|&vk| PHYS[vk as usize].load(Ordering::Relaxed));
        let Some(h) = self.raw_window.filter(|_| want != self.pen_on && (want || !held)) else { return };
        if register_pen(h, want) {
            self.pen_on = want;
        }
        if !self.pen_on {
            self.pens.clear();
            self.pen_data.clear();
        }
    }

    // A pen key's edge (pen_key). Recording a hotkey (`catching`) it's the recorder's, in Record and replay's recording
    // nobody's, else a hotkey's as any key is; Rondell's (swallowed, or the recorder's) has Windows' clicks from it swallowed
    fn pen_key(&mut self, vk: u16, down: bool, repeat: bool, catching: bool, mode: u8, now: u64) -> Outcome {
        let out = if !down {
            self.key_up(vk)
        } else if catching || mode == RECORD {
            Outcome { swallow: catching, ..Default::default() }
        } else {
            self.key_down(Input::Key { vk, sc: 0, ext: false }, repeat)
        };
        if down {
            pure::swallow_down(&mut self.swallowed, vk, out.swallow, repeat);
        }
        self.pen_clicks.key(vk, down, out.swallow, now);
        if !down {
            self.sync_pen();
        }
        out
    }

    // Sets the keyboard hook alone again (the mouse hook is still called)
    fn hook_kbd(&mut self) {
        self.kbd = set_hook(self.kbd.take(), WH_KEYBOARD_LL, keyboard_proc);
        KEY_FIRST.store(0, Ordering::Relaxed);
        // keys may have gone by unseen (N110)
        self.typed.clear();
        HOOKED.store(self.kbd.is_some() && self.mouse.is_some(), Ordering::Release);
    }

    // Keys Windows has down that the keyboard hook never saw go down (pure::missed_downs); each told once a press
    fn missed_downs(&mut self) -> Vec<u16> {
        // Windows' state first: a key pressed meanwhile is in PHYS before it's down there
        let os: [bool; 256] = std::array::from_fn(|vk| async_down(vk as u16));
        let phys: [bool; 256] = std::array::from_fn(|vk| PHYS[vk].load(Ordering::Relaxed));
        self.down_since.resize(256, 0);
        pure::missed_downs(&mut self.down_since, &phys, &os, &capture::held_on_purpose(), sticky_on(), now_ms(), MISSED_GRACE)
    }

    // Keys whose up the hook missed (pure::missed_ups) are up from now on; returns them
    fn missed_ups(&mut self) -> Vec<u16> {
        let phys: [bool; 256] = std::array::from_fn(|vk| PHYS[vk].load(Ordering::Relaxed));
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let os: [bool; 256] = std::array::from_fn(|vk| phys[vk] && async_down(pure::os_button(vk as u16, swapped)));
        self.missed_since.resize(256, 0);
        let missed = pure::missed_ups(&mut self.missed_since, &phys, &os, &self.swallowed, now_ms(), MISSED_GRACE);
        for vk in &missed {
            PHYS[*vk as usize].store(false, Ordering::Relaxed);
        }
        missed
    }

    // The hold is given up (no choice); `resync`: the hook may have missed input, so the key state is read afresh once
    // it's safe (the window to wait out, or 0; blind: keys we swallowed too)
    fn give_up(&mut self, out: &mut Outcome, resync: Option<(isize, bool)>) {
        let Some(e) = self.end_hold(true) else { return };
        out.events.push(e);
        if let Some((wait, blind)) = resync {
            self.resync_wait = wait;
            self.resync_blind = blind;
            self.resync_until = now_ms() + RESYNC_GIVE_UP;
            if self.resync_timer == 0 {
                self.resync_timer = unsafe { SetTimer(None, 0, RESYNC_POLL, None) };
            }
        }
    }

    fn end_hold(&mut self, lost: bool) -> Option<HookEvent> {
        let h = self.hold.take()?;
        HOLD_VK.store(0, Ordering::Relaxed);
        if self.hold_timer != 0 {
            unsafe {
                let _ = KillTimer(None, self.hold_timer);
            }
            self.hold_timer = 0;
        }
        Some(HookEvent::TriggerUp { trigger: h.trigger, lost, at: Instant::now() })
    }

    // Either the key or all its modifiers (either side) count: the key can come up before its modifiers. `down`: the
    // hook's key state or Windows'
    fn held(h: &Hold, down: impl Fn(u16) -> bool) -> bool {
        h.vk != 0 && down(h.vk) || Self::mods_held(h, down)
    }

    fn mods_held(h: &Hold, down: impl Fn(u16) -> bool) -> bool {
        !h.mods.is_empty() && h.mods.each().into_iter().all(|(side, l, r)| side == Side::No || down(l) || down(r))
    }

    // The keys a hold rests on: its key and its modifiers
    fn hold_keys(h: &Hold) -> Vec<u16> {
        let mut keys = vec![h.vk];
        keys.extend(h.mods.each().into_iter().filter(|(side, ..)| *side != Side::No).flat_map(|(_, l, r)| [l, r]));
        keys
    }

    // repeat: the key was down already (a key-repeat, or the up went unseen)
    fn key_down(&mut self, input: Input, repeat: bool) -> Outcome {
        let mut out = Outcome::default();
        // Esc closes a ring on screen, which never has the keyboard; a held ring's release then chooses nothing
        if matches!(input, Input::Key { vk: VK_ESCAPE, .. }) && RING.load(Ordering::Relaxed) {
            self.give_up(&mut out, None);
            out.swallow = true;
            out.events.push(HookEvent::RingEsc);
            return out;
        }
        // (a bare Esc: Ctrl+Shift+Esc, Alt+Esc, Win+Esc stay Windows'; the busy pill's × showing, Esc stops the runs)
        if matches!(input, Input::Key { vk: VK_ESCAPE, .. })
            && pure::clip_opening(CLIP_UNTIL.load(Ordering::Relaxed), now_ms())
            && !mods_down()
            && !STOP.load(Ordering::Relaxed)
        {
            out.swallow = true;
            out.events.push(HookEvent::ClipEsc);
            return out;
        }
        // A hold kept by its modifiers alone ends when another key goes down (Ctrl+V right after a ^F8 ring)
        if let (Some(h), Input::Key { vk, .. }) = (&self.hold, input) {
            if !keys::is_modifier(vk) && !keys::is_mouse(vk) && !pure::pointer_key(vk) && vk != h.vk && !down(h.vk) {
                out.events.extend(self.end_hold(false));
            }
        }
        if PAUSED.load(Ordering::Relaxed) {
            return out;
        }
        // The brightness key while a ring trigger is held (one not part of the trigger): swallowed, so Windows never sees
        // it beside the trigger's Alt or Ctrl (Alt + Shift switches the keyboard language); its up goes with it (N19)
        if let (Some(h), Input::Key { vk, .. }) = (&self.hold, input) {
            if pure::bright_swallows(SESSION.load(Ordering::Relaxed), vk, &self.table.bright, &Self::hold_keys(h)) {
                self.bright_down = true;
                out.swallow = true;
                out.mask = [keys::VK_LMENU, keys::VK_RMENU, keys::VK_LWIN, keys::VK_RWIN].into_iter().any(async_down);
                return out;
            }
        }
        let vk = match input {
            Input::Key { vk, .. } => vk,
            Input::Wheel(_) => 0,
        };
        let pass;
        let held = self.hold.as_ref().map(|h| h.trigger.as_str());
        let (bound, hit) = trigger_hit(&self.table, |hk| matches(hk, input, async_down), held, || self.fg.exe());
        // An app Rondell stays out of gets the key untouched
        if bound && hit.is_none() {
            return out;
        }
        if let Some((name, ring, hk)) = hit {
            pass = hk.pass;
            // A key repeating, or pressed again while its modifiers still hold the trigger, is the same press; a key
            // still held after its hold was given up (Esc, a click outside, another window in front) only repeats
            if self.hold.as_ref().is_none_or(|h| h.trigger != *name) && !repeat {
                let (trigger, ring, mods) = (name.clone(), ring.clone(), hk.mods);
                out.events.extend(self.end_hold(true));
                let hold = Hold { trigger: trigger.clone(), vk, mods, since: now_ms(), window: foreground_root(), os_since: 0, no_window_since: 0 };
                self.hold = Some(hold);
                HOLD_VK.store(vk, Ordering::Relaxed);
                self.hold_timer = unsafe { SetTimer(None, 0, HOLD_POLL, None) };
                out.events.push(HookEvent::TriggerDown { trigger, ring, at: Instant::now() });
            }
        } else if let Some((pill, hk)) = self.table.pills.iter().find(|(_, hk)| matches(hk, input, async_down)) {
            if stays_out(&self.table, None, || self.fg.exe()) {
                return out;
            }
            pass = hk.pass;
            // A key repeating is the same press (still swallowed): held, it would open and close the pill's bar
            if !repeat {
                out.events.push(HookEvent::PillHotkey { pill: pill.clone() });
            }
        } else {
            // The keyboard's Play / Pause key, passed on: the song card shows what it did (media::key_played)
            if vk == VK_PLAY_PAUSE && !repeat && !stays_out(&self.table, None, || self.fg.exe()) {
                out.events.push(HookEvent::PlayPauseKey { at: Instant::now() });
            }
            return out;
        }
        if !pass {
            out.swallow = true;
            // Alt / Win held while their key was swallowed: the mask key keeps the menu / Start from opening
            out.mask = [keys::VK_LMENU, keys::VK_RMENU, keys::VK_LWIN, keys::VK_RWIN].into_iter().any(async_down);
        }
        out
    }

    fn key_up(&mut self, vk: u16) -> Outcome {
        if self.table.bright.contains(&vk) {
            self.bright_down = false;
        }
        Outcome { swallow: pure::swallow_up(&mut self.swallowed, vk), ..Default::default() }
    }

    // A key down the keyboard hook saw, for the pills' abbreviations (N110), only while one is set: the characters it types
    // in the window in front join the typed text; a key that types none (or was swallowed, or came while paused or Do
    // actions works) clears it, as another window in front does. A match is sent and clears it; its key still reaches the
    // app, and the erase follows (Core::on_hook); the keys after it wait (abbrev_holds), ABBREV_CAP at most. Modifiers and
    // Caps Lock alone change nothing; a key or click this never saw (the state was borrowed, with_state) clears it.
    fn typed_key(&mut self, vk: u16, sc: u16, mode: u8, out: &mut Outcome) {
        if self.table.abbrevs.is_empty() {
            return;
        }
        let seq = INPUT_SEQ.load(Ordering::Relaxed);
        if seq.wrapping_sub(std::mem::replace(&mut self.typed_seq, seq)) > 1 {
            self.typed.clear();
        }
        if keys::is_modifier(vk) || vk == VK_CAPITAL {
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        if fg.0 as isize != self.typed_in {
            self.typed.clear();
            self.typed_in = fg.0 as isize;
        }
        let after_dead = std::mem::take(&mut self.dead);
        let text = if out.swallow || mode != 0 || PAUSED.load(Ordering::Relaxed) { Some(String::new()) } else { key_text(vk, sc, fg) };
        match text {
            Some(t) if !t.is_empty() && !after_dead => {
                t.chars().for_each(|c| self.typed.push(c));
                if let Some((pill, len)) = self.typed.ends_with(&self.table.abbrevs) {
                    let hold = abbrev_holds();
                    out.events.push(HookEvent::Abbrev { pill: pill.to_string(), len, window: self.typed_in, seq, hold });
                    self.typed.clear();
                    unsafe {
                        if self.abbrev_timer != 0 {
                            let _ = KillTimer(None, self.abbrev_timer);
                        }
                        self.abbrev_timer = SetTimer(None, 0, ABBREV_CAP, None);
                    }
                    self.abbrev_hold = hold;
                }
            }
            None => {
                self.typed.clear();
                self.dead = true;
            }
            Some(_) => self.typed.clear(),
        }
    }

    // The wheel goes to the brightness: its key went down while the trigger was held (swallowed, so Windows doesn't
    // know it's down), or was down before (one the trigger has never counts)
    fn bright_held(&self) -> bool {
        self.bright_down || self.hold.as_ref().is_some_and(|h| self.table.bright.iter().any(|&k| async_down(k) && !Self::hold_keys(h).contains(&k)))
    }

    // A key down swallowed, and its up with it
    fn swallow(&mut self) -> Outcome {
        Outcome { swallow: true, ..Default::default() }
    }

    // A side button's down the hotkey recorder took (side_catch): its up is swallowed too, whatever comes between (N19). A
    // button doesn't repeat: one down already is an up that went unseen, and an up alone is still Back to a browser.
    fn caught(&mut self, button: u16) -> Outcome {
        pure::swallow_down(&mut self.swallowed, button, true, false);
        self.swallow()
    }

    // Esc while a recording gets ready: it's called off (on the UI thread: actions::stop)
    fn call_off(&mut self) -> Outcome {
        let mut out = self.swallow();
        out.events.push(HookEvent::ActionsEsc);
        out
    }

    // A ring trigger or a pill's hotkey is set to this input
    fn bound(&self, input: Input) -> bool {
        self.bound_with(input, async_down)
    }

    fn bound_with(&self, input: Input, down: impl Fn(u16) -> bool) -> bool {
        self.table.triggers.iter().any(|(_, _, hk)| matches(hk, input, &down)) || self.table.pills.iter().any(|(_, hk)| matches(hk, input, &down))
    }

    // Esc while the busy pill's × shows: every run stops (on the UI thread), and the app never gets it
    fn stop_runs(&mut self) -> Outcome {
        let mut out = self.swallow();
        out.events.push(HookEvent::RunEsc);
        out
    }

    // Recording: every key goes to the recorder with the window in front as it was pressed, none is a hotkey; Esc ends
    // it and never reaches the app
    fn record_key(&mut self, vk: u16, sc: u16, up: bool, time: u32) -> Outcome {
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        if up {
            let out = self.key_up(vk);
            if !out.swallow {
                actions::feed(Raw::Key { vk, sc, up, time, fg });
            }
            return out;
        }
        if vk == VK_ESCAPE {
            actions::feed(Raw::Esc);
            return self.swallow();
        }
        actions::feed(Raw::Key { vk, sc, up, time, fg });
        Outcome::default()
    }

    // Recording: clicks (left, right, middle) and the wheel go to the recorder; a left or right click still hides the
    // status pill's message (or stops the recording, on the pill: Core::on_hook)
    fn record_mouse(&mut self, button: u16, up: bool, wheel: Option<(i32, bool)>, x: i32, y: i32, time: u32) -> Outcome {
        if let Some((delta, horizontal)) = wheel {
            actions::feed(Raw::Wheel { delta, horizontal, x, y, time });
            return Outcome::default();
        }
        if up {
            return self.key_up(button);
        }
        pure::swallow_down(&mut self.swallowed, button, false, false); // it reaches the app
        let mut out = Outcome::default();
        if matches!(button, 1 | 2 | 4) {
            actions::feed(Raw::Button { button: button as u8, x, y, time });
        }
        if matches!(button, 1 | 2) {
            out.events.push(HookEvent::Click { x, y });
        }
        out
    }

    fn timer(&mut self, id: usize) -> Outcome {
        let mut out = Outcome::default();
        if id == self.hold_timer {
            let missed = self.missed_ups();
            let Some(h) = self.hold.as_mut() else { return out };
            // Win+Shift+S's overlay (or any window above our integrity level, the secure desktop) keeps the key-ups
            // from the hook, so the trigger would look held for good. The hold is given up (pure::hold_state) when
            // Windows let one of its keys go that the hook still has down, when another program's window takes the
            // foreground or none has it, or after a minute; the key state is read afresh once that window is gone
            let now = now_ms();
            let user = Self::held(h, |vk| PHYS[vk as usize & 0xFF].load(Ordering::Relaxed));
            let os = !user && Self::held(h, async_down);
            h.os_since = if os {
                if h.os_since == 0 {
                    now
                } else {
                    h.os_since
                }
            } else {
                0
            };
            let fg = foreground_root();
            h.no_window_since = if fg == 0 && h.window != 0 {
                if h.no_window_since == 0 {
                    now
                } else {
                    h.no_window_since
                }
            } else {
                0
            };
            let seen = pure::HoldSeen {
                user,
                os_ms: os.then(|| now - h.os_since),
                // Not when the hold still rests on its modifiers (the other Alt): a missed up then changes nothing
                missed: Self::hold_keys(h).iter().any(|vk| missed.contains(vk)) && !Self::mods_held(h, |vk| PHYS[vk as usize & 0xFF].load(Ordering::Relaxed)),
                away: fg != 0 && h.window != 0 && fg != h.window && !win::is_own(HWND(fg as _)),
                no_window_ms: if h.no_window_since == 0 { 0 } else { now - h.no_window_since },
                ms: now - h.since,
            };
            match pure::hold_state(&seen) {
                pure::Hold::Held => {}
                pure::Hold::Up => out.events.extend(self.end_hold(false)),
                // Only a hook that missed input (behind another window, a missed up, a minute) has its swallowed trigger
                // key's state reset too: with no window in front it may still be held, and would open the ring again
                pure::Hold::Lost => {
                    let blind = seen.away || seen.missed || seen.no_window_ms < pure::NO_FOREGROUND_GRACE;
                    self.give_up(&mut out, Some((if seen.away { fg } else { 0 }, blind)))
                }
            }
        } else if id == self.audit_timer {
            let _p = crate::perf::span("hook.audit");
            // Between holds (a hold's poll does it then): keys the hook missed going up aren't left down in its state,
            // where a Send would press them back and the next hold would count them
            if self.hold.is_none() {
                self.missed_ups();
            }
            let (key, mouse) = (LAST_KEY.load(Ordering::Relaxed), LAST_MOUSE.load(Ordering::Relaxed));
            let missed = self.missed_downs();
            let mut last = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            let input = unsafe { GetLastInputInfo(&mut last) }.as_bool().then_some(last.dwTime);
            // Our window has the keyboard (raw_in_charge, T35): Windows doesn't call the keyboard hook there and setting
            // it again changes nothing, so neither its silence nor keys it didn't see mean a dead hook; the input counts
            // as seen, so focus moving elsewhere doesn't find an old silence either
            let later = |a: u32, b: u32| if b.wrapping_sub(a) as i32 > 0 { b } else { a };
            let ours = raw_in_charge();
            if let Some(t) = input.filter(|_| ours) {
                self.raw_at = later(self.raw_at, t);
            }
            // Keys Windows has down that the keyboard hook never saw: it's no longer called, though the mouse hook may
            // be (the silence below misses it then). Set again once a press, and not again before it's called: behind
            // an elevated window it never is, and setting it again changes nothing there.
            if !ours && !missed.is_empty() && (!self.kbd_reset || KEY_FIRST.load(Ordering::Relaxed) != 0) {
                self.hook_kbd();
                self.kbd_reset = true;
            }
            // Input neither hook saw: Windows may have removed them. Set again once per silence, as above. Keys raw input
            // applied, and input while our window has the keyboard (above), were seen.
            let seen = later(later(key, mouse), self.raw_at);
            if input.is_some_and(|t| t.wrapping_sub(seen) as i32 > REHOOK_GAP) && seen.wrapping_sub(self.hooked_at) as i32 > 0 {
                crate::log("hotkeys: the hooks missed input, set again");
                self.hook();
            }
            // Raw keyboard input goes to one window per process, the last to register: winit's event loop registers too
            if let Some(h) = self.raw_window.filter(|h| raw_taken(*h)) {
                crate::log("hotkeys: raw keyboard input registered again");
                register_raw(h);
            }
        } else if id == self.resync_timer {
            // Not during a new hold: it would forget its trigger is down
            if self.hold.is_some() || (self.resync_wait != 0 && foreground_root() == self.resync_wait && now_ms() < self.resync_until) {
                return out;
            }
            unsafe {
                let _ = KillTimer(None, self.resync_timer);
            }
            self.resync_timer = 0;
            // Only the ups the hook missed: a key down in Windows (ours, say) isn't made the user's. Windows never has a
            // pen button or touch hold down, so they count as up here (a lost up's would last for good)
            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            for vk in 1..256u16 {
                if !async_down(pure::os_button(vk, swapped)) && (self.resync_blind || !self.swallowed.contains(&vk)) {
                    PHYS[vk as usize].store(false, Ordering::Relaxed);
                }
            }
        } else if id == self.abbrev_timer {
            unsafe {
                let _ = KillTimer(None, self.abbrev_timer);
            }
            self.abbrev_timer = 0;
            // its keys are typed off this thread (SendInput here would call our own hook back)
            let hold = self.abbrev_hold;
            spawn_job("abbrev cap", move || abbrev_ends(hold));
        }
        out
    }
}

fn finish(out: Outcome) -> bool {
    if out.mask {
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(keys::VK_MASK), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: TAG } },
        };
        unsafe {
            SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
        }
    }
    for e in out.events {
        send(CoreMsg::Hook(e));
    }
    out.swallow
}

// A panic must never unwind into Windows (or leave a key swallowed): the event passes
fn guarded(f: impl FnOnce() -> Outcome) -> bool {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(out) => finish(out),
        Err(_) => false,
    }
}

fn with_state(f: impl FnOnce(&mut State) -> Outcome) -> Outcome {
    STATE.with(|s| s.try_borrow_mut().map(|mut s| f(&mut s)).unwrap_or_default())
}

fn on_timer(id: usize) {
    guarded(|| with_state(|s| s.timer(id)));
}

unsafe extern "system" fn keyboard_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        crate::perf::count("hook.kbd");
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if crate::perf::on() && k.flags.0 & LLKHF_INJECTED.0 != 0 {
            crate::perf::count("hook.kbd.injected");
        }
        let tick = GetTickCount();
        LAST_KEY.store(tick, Ordering::Relaxed);
        if KEY_FIRST.load(Ordering::Relaxed) == 0 {
            KEY_FIRST.store(tick.max(1), Ordering::Relaxed);
        }
        if k.dwExtraInfo != TAG {
            let vk = (k.vkCode & 0xFF) as u16;
            let up = k.flags.0 & LLKHF_UP.0 != 0;
            let ext = k.flags.0 & LLKHF_EXTENDED.0 != 0;
            let sc = (k.scanCode as u16 & 0xFF) | if ext { 0x100 } else { 0 };
            // A key the user types while our Send runs, or any but ours while a snippet's window is open or held keys
            // are typed again (another program's remap or on-screen keyboard too), comes after it; held, it's no input
            // yet (INPUT_SEQ): it counts when typed again
            let replay = k.dwExtraInfo == REPLAY;
            let other = !replay && k.flags.0 & LLKHF_INJECTED.0 != 0;
            if hold_back(vk, k.scanCode as u16 & 0xFF, ext, up, replay, other, || acts_now(Input::Key { vk, sc, ext })) {
                return LRESULT(1);
            }
            if !up {
                INPUT_SEQ.fetch_add(1, Ordering::Relaxed);
            }
            if key_event(vk, sc, ext, up, k.time, false) {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// A key event from the keyboard hook or (`raw`) from raw keyboard input, through the same state; true: swallow it. A
// copy of an event the other source already applied is skipped (pure::key_edge); raw input applies only while it's in
// charge (raw_in_charge) and the hook hasn't been called since (pure::raw_applies), and can't swallow: its key reaches our window anyway, so it puts nothing in `swallowed` and
// there's no up to pair (N19).
fn key_event(vk: u16, sc: u16, ext: bool, up: bool, time: u32, raw: bool) -> bool {
    // vk 0x0E / 0x0F are mouse_proc's pen button and touch hold: a keyboard sending them (injected) isn't them
    if pure::pointer_key(vk) {
        return false;
    }
    let applies = !raw || pure::raw_applies(raw_in_charge(), LAST_KEY.load(Ordering::Relaxed), time);
    let fresh = STATE.with(|s| {
        s.try_borrow_mut().map_or(applies, |mut s| {
            s.edges.resize(256, pure::KeyEdge::default());
            pure::key_edge(&mut s.edges[vk as usize], up, raw, time, SAME_EVENT, applies)
        })
    });
    if !fresh {
        return false;
    }
    let repeat = PHYS[vk as usize].swap(!up, Ordering::Relaxed); // a down while down: the key repeats
    let mode = ACTIONS.load(Ordering::Relaxed);
    guarded(|| {
        with_state(|s| {
            let mut out = match mode {
                RECORD => s.record_key(vk, sc, up, time),
                PREPARE if !up && vk == VK_ESCAPE => s.call_off(),
                _ if up => {
                    HELD[vk as usize].store(false, Ordering::Relaxed);
                    s.key_up(vk)
                }
                // A key held since before the replay only repeats
                WATCH if !HELD[vk as usize].load(Ordering::Relaxed) => {
                    INTERRUPTED.store(true, Ordering::Relaxed);
                    match vk {
                        VK_ESCAPE if OUTER.load(Ordering::Relaxed) == PREPARE => s.call_off(),
                        VK_ESCAPE => s.swallow(),
                        _ => s.key_down(Input::Key { vk, sc, ext }, repeat),
                    }
                }
                // (a full-screen game's Esc is its own: fullScreenAside)
                _ if vk == VK_ESCAPE
                    && pure::esc_stops_runs(
                        STOP.load(Ordering::Relaxed),
                        RING.load(Ordering::Relaxed),
                        repeat,
                        raw,
                        mods_down(),
                        s.bound(Input::Key { vk, sc, ext }),
                    )
                    && !(s.table.full_screen_aside && win::fg_full_screen()) =>
                {
                    s.stop_runs()
                }
                _ => s.key_down(Input::Key { vk, sc, ext }, repeat),
            };
            // (raw input only reaches our own windows, where no abbreviation acts)
            if !raw && !up {
                s.typed_key(vk, sc, mode, &mut out);
            }
            if raw {
                (out.swallow, out.mask) = (false, false);
                s.raw_at = time;
            }
            // A first down Windows already has down came through before the hook saw it (the keyboard hook set
            // again while the key is held): that press reached the app, so its up must too
            if !up {
                let reached = repeat || (out.swallow && async_down(vk));
                pure::swallow_down(&mut s.swallowed, vk, out.swallow, reached);
            }
            out
        })
    })
}

unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        crate::perf::count("hook.mouse");
        let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
        LAST_MOUSE.store(GetTickCount(), Ordering::Relaxed);
        let msg = wp.0 as u32;
        // Injected input, and moves: still ones (the same point as the last call) are a device reporting while still
        if crate::perf::on() {
            if m.flags & LLMHF_INJECTED != 0 {
                crate::perf::count("hook.mouse.injected");
            }
            let point = pack(m.pt.x, m.pt.y);
            let still = LAST_POINT.swap(point, Ordering::Relaxed) == point;
            if msg == WM_MOUSEMOVE {
                crate::perf::count("hook.mouse.move");
                if still {
                    crate::perf::count("hook.mouse.still");
                }
            }
        }
        // One post per rest: the App arms it again only when it rests again
        if msg == WM_MOUSEMOVE && MOVE_WAKE.load(Ordering::Relaxed) && MOVE_WAKE.swap(false, Ordering::Relaxed) {
            crate::perf::count("hook.wake.move");
            let _ = slint::invoke_from_event_loop(crate::app::moved);
        }
        let button = match msg {
            WM_LBUTTONDOWN | WM_LBUTTONUP => 1,
            WM_RBUTTONDOWN | WM_RBUTTONUP => 2,
            WM_MBUTTONDOWN | WM_MBUTTONUP => 4,
            WM_XBUTTONDOWN | WM_XBUTTONUP => 4 + (m.mouseData >> 16) as u16,
            _ => 0,
        };
        let wheel = matches!(msg, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
        let mode = ACTIONS.load(Ordering::Relaxed);
        if mode != 0 && msg == WM_MOUSEMOVE {
            let (x, y) = (m.pt.x, m.pt.y);
            if mode == RECORD && m.dwExtraInfo != TAG && MOVES.load(Ordering::Relaxed) {
                actions::feed(Raw::Move { x, y, time: m.time });
            } else if mode == WATCH && m.dwExtraInfo == TAG {
                POINTER.store(pack(x, y), Ordering::Relaxed);
                MOVED.store(true, Ordering::Relaxed);
            } else if mode == WATCH && MOVED.load(Ordering::Relaxed) {
                let (px, py) = unpack(POINTER.load(Ordering::Relaxed));
                if (x - px).abs() > NUDGE || (y - py).abs() > NUDGE {
                    INTERRUPTED.store(true, Ordering::Relaxed);
                }
            }
        }
        // A mouse gesture is set and nothing else has the mouse (no ring, no press, no Record and replay, no drag or
        // selection under a held button): the move goes to its worker, and that's all the hook does for it
        if msg == WM_MOUSEMOVE
            && mode == 0
            && m.dwExtraInfo != TAG
            && gesture::on()
            && !PHYS[1..=6].iter().any(|b| b.load(Ordering::Relaxed))
            && !PAUSED.load(Ordering::Relaxed)
            && !RING.load(Ordering::Relaxed)
            && !SESSION.load(Ordering::Relaxed)
            && STATE.with(|s| s.try_borrow().is_ok_and(|s| s.hold.is_none()))
        {
            gesture::feed(m.pt.x, m.pt.y, m.time);
        }
        if m.dwExtraInfo != TAG && (button != 0 || wheel) {
            let (x, y) = (m.pt.x, m.pt.y);
            let up = matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP);
            if !up && button != 0 {
                INPUT_SEQ.fetch_add(1, Ordering::Relaxed);
            }
            // A finger's right button is its own key (TouchHold) when a hotkey has it, its up when its down was; else it's
            // the right button (pure::pointer_button). A pen's buttons come from raw input (on_pen_input)
            let source = pure::pointer_source(m.dwExtraInfo);
            let pointer = (button == 2 && mode != RECORD && source == pure::Pointer::Touch).then_some(pure::TOUCH_HOLD);
            let key = pointer.map_or(button, |vk| {
                let bound = !up && STATE.with(|s| s.try_borrow().is_ok_and(|s| s.bound(Input::Key { vk, sc: 0, ext: false })));
                pure::pointer_button(vk, up, bound, PHYS[vk as usize].load(Ordering::Relaxed))
            });
            let repeat = button != 0 && PHYS[key as usize & 0xFF].swap(!up, Ordering::Relaxed); // down already: an up went unseen
            let caught = !up && side_catch(button);
            let swallow = guarded(|| {
                with_state(|s| {
                    // a click may move the caret: what was typed before it is no abbreviation's (N110)
                    if !up && button != 0 {
                        s.typed.clear();
                    }
                    if mode == RECORD {
                        let turned = wheel.then_some(((m.mouseData >> 16) as i16 as i32, msg == WM_MOUSEHWHEEL));
                        return s.record_mouse(button, up, turned, x, y, m.time);
                    }
                    if mode == WATCH && !up {
                        INTERRUPTED.store(true, Ordering::Relaxed);
                    }
                    if wheel {
                        let delta = (m.mouseData >> 16) as i16;
                        let paused = PAUSED.load(Ordering::Relaxed);
                        // over a dial in an open ring, held or left open (a tap): only the dial's, never the volume or
                        // the window underneath's
                        if msg == WM_MOUSEWHEEL && !paused && RING.load(Ordering::Relaxed) && DIAL.load(Ordering::Relaxed) {
                            return Outcome { swallow: true, mask: false, events: vec![HookEvent::Wheel { up: delta > 0, bright: false, dial: true }] };
                        }
                        // The wheel while a press waits on its held trigger is the volume
                        if msg == WM_MOUSEWHEEL && !paused && s.hold.is_some() && SESSION.load(Ordering::Relaxed) {
                            SCROLLED.store(true, Ordering::Relaxed);
                            LAST_SCROLL.store(now_ms() + 1, Ordering::Relaxed);
                            return Outcome {
                                swallow: true,
                                mask: false,
                                events: vec![HookEvent::Wheel { up: delta > 0, bright: s.bright_held(), dial: false }],
                            };
                        }
                        let dir = match (msg == WM_MOUSEWHEEL, delta > 0) {
                            (true, true) => Wheel::Up,
                            (true, false) => Wheel::Down,
                            (false, true) => Wheel::Right,
                            (false, false) => Wheel::Left,
                        };
                        return s.key_down(Input::Wheel(dir), false);
                    }
                    if up {
                        return s.key_up(key);
                    }
                    if caught {
                        return s.caught(button);
                    }
                    // A click Windows made from a pen key Rondell took (the barrel's right click, pen button 2's or the
                    // eraser's late left one) never reaches the app; a tip's tap does (pure::PenClicks)
                    if source == pure::Pointer::Pen && matches!(button, 1 | 2) && s.pen_clicks.click(now_ms()) {
                        pure::swallow_down(&mut s.swallowed, key, true, repeat);
                        return s.swallow();
                    }
                    let mut out = s.key_down(Input::Key { vk: key, sc: 0, ext: false }, repeat);
                    pure::swallow_down(&mut s.swallowed, key, out.swallow, repeat);
                    if !out.swallow && matches!(button, 1 | 2) && !PAUSED.load(Ordering::Relaxed) {
                        out.events.push(HookEvent::Click { x, y });
                    }
                    out
                })
            });
            if key != button {
                if let Some(down) = pure::pointer_right(up, swallow) {
                    PHYS[button as usize].store(down, Ordering::Relaxed);
                }
            }
            if swallow {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// ---------- the press session (UI thread)

// Where a ring press is
enum Stage {
    Copying,                                   // the copy's first wait
    WaitLate,                                  // nothing copied, no nothing-selected ring: waiting for late text
    WaitScroll,                                // no ring (the wheel was used, or no rule's ring matched): held for the wheel, the press ends with the release
    Holding { tap: Option<Value>, ring: u64 }, // the ring is open while the trigger is held
    AfterRelease(Pending),                     // released with a choice that waits for the late copy (text may still land)
    Done,                                      // the ring part is over; a late copy may still open the text's ring
}

enum Pending {
    Choice(String),
    Tap(Value),
}

struct Session {
    id: PressId,
    trigger: String,
    practice: bool,       // it got the welcome practice as it started (its Presses': Core::practice_for)
    hold: Option<String>, // a practice ring whose hold or tap the page hasn't heard of yet (say_hold)
    said: bool,           // the page heard of this press's ring: a late text's ring doesn't arm it again (arm_hold)
    started: Instant,     // when a release counts as a tap from: the key went down (a late text's ring restarts it)
    up: Option<Instant>,  // when the hook saw the trigger come up: the UI thread handling it late never makes a tap a hold
    held: bool,
    lost: bool,
    late: Option<Option<String>>, // Some while late text may still land: the nothing-selected ring that's open
    stage: Stage,
    press: Option<Press>,
    dismissed: bool, // the wheel closed the ring
    opened: bool,    // a ring was shown: the ring's On open plays once a press (run_ring)
}

impl Session {
    // Still held on ring `gen`, not given up or scrolled away (practice_held asks once the hold time is up: no tap)
    fn holds(&self, gen: u64) -> bool {
        self.held && !self.lost && !self.dismissed && matches!(self.stage, Stage::Holding { ring, .. } if ring == gen)
    }

    // It waits on its held trigger (the hook's SESSION: the wheel is the volume's, or the brightness')
    fn waits(&self) -> bool {
        self.held && matches!(self.stage, Stage::Copying | Stage::WaitLate | Stage::WaitScroll | Stage::Holding { .. })
    }

    // No ring for the press (no rule's ring matched, e.g. every match left out of the shared keys): still held, it keeps
    // the wheel until the release, as a ring's press does; released or given up, it's over
    fn no_ring(&mut self) {
        self.stage = if self.held && !self.lost { Stage::WaitScroll } else { Stage::Done };
    }

    // The page hears of a practice ring once a press (practiceRing): `now` from the timer as the hold time is up (holds),
    // or from a release: past the hold time and first, or a tap's that leaves the ring open (released)
    fn say_hold(&mut self, now: bool) -> Option<String> {
        let said = self.hold.take_if(|_| now);
        self.said |= said.is_some();
        said
    }

    // A practice ring opened (run_ring; `ring` None: not a practice press): its hold is the one to say, also when late
    // text's ring takes the first one's place, unless this press's hold was said already
    fn arm_hold(&mut self, ring: Option<&str>) {
        if !self.said {
            self.hold = ring.map(str::to_string);
        }
    }

    // The trigger came up over ring `ours` or another (release): a tap when sooner than the hold time, and the practice
    // ring it says, if the timer hasn't: a hold's, or a tap's where the ring has no tap pill (`opens`: it stays open)
    fn released(&mut self, ours: bool, opens: bool, hold_time: Duration) -> (bool, Option<String>) {
        let tapped = self.down_for() < hold_time;
        (tapped, self.say_hold(ours && (opens || !tapped)))
    }

    // How long the trigger was down, by the hook's clock (`started` as a tap counts it)
    fn down_for(&self) -> Duration {
        self.up.unwrap_or_else(Instant::now).saturating_duration_since(self.started)
    }

    // No quick tap from here on: a release counts as a hold. Dated back from the hook's up time when the key came up
    // before the UI thread got here, the clock `released` compares with
    fn no_tap(&mut self, hold_time: Duration) {
        let base = self.up.unwrap_or_else(Instant::now);
        self.started = base.checked_sub(hold_time).unwrap_or(self.started);
    }
}

// A release this close to the hold time, either side, is logged when it runs no tap pill (Core::release)
const NEAR_HOLD: Duration = Duration::from_millis(250);

fn near_hold(down: Duration, hold_time: Duration) -> bool {
    down.abs_diff(hold_time) < NEAR_HOLD
}

// Core::welcome_ring looks this often, at most this many times, for the foreground to have left the closed window
const WELCOME_WAIT: Duration = Duration::from_millis(50);
pub(super) const WELCOME_TRIES: u32 = 10;

// The window in front as a press starts: its copy's target (capture::begin), so the press and the core judge one window
fn press_target() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

// A launch's ring by `name` over the rings that aren't off, or its pill by `label` over those rings' pills: exactly one
// match (pure::one_named), else None
fn launch_target(settings: &Value, l: &pure::Launch) -> Option<gesture::Target> {
    let on = settings["rings"].as_array().into_iter().flatten().filter(|r| !rings::is_off(r));
    let (items, key, name): (Vec<&Value>, _, _) = match l {
        pure::Launch::Ring(name) | pure::Launch::Link(name) => (on.collect(), "name", name),
        pure::Launch::Pill(name) => (on.filter_map(|r| r["pills"].as_array()).flatten().collect(), "label", name),
    };
    let id = items[pure::one_named(items.iter().map(|v| v[key].as_str().unwrap_or("")), name)?]["id"].as_str()?.to_string();
    Some(match l {
        pure::Launch::Ring(_) | pure::Launch::Link(_) => gesture::Target::Ring(id),
        pure::Launch::Pill(_) => gesture::Target::Pill(id),
    })
}

// A link's ring stays out where its gesture would (gesture.rs), as does an abbreviation (no ring): a full-screen window
// in front with fullScreenAside, excludedApps or the ring's own notApps
fn link_stays_out(settings: &Value, ring: Option<&str>) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    let app = || win::process_image(fg).and_then(|p| pure::exe_name(&p)).unwrap_or_default();
    settings["fullScreenAside"] != false && win::fg_full_screen() || rings::stays_out(settings, ring, &app())
}

// Remote desktop and virtual machine clients: UI Automation sees no password field in whatever runs inside (N111)
const REMOTE_CLIENTS: [&str; 6] = ["mstsc.exe", "msrdc.exe", "vmconnect.exe", "vmware.exe", "vmplayer.exe", "virtualboxvm.exe"];
const IMC_GETCONVERSIONMODE: usize = 1;
const IMC_GETOPENSTATUS: usize = 5;

// An abbreviation still stands: no key or button went down after its last key and its window is still in front (N111)
fn abbrev_stands(seq: u32, window: isize) -> bool {
    INPUT_SEQ.load(Ordering::Relaxed) == seq && unsafe { GetForegroundWindow() }.0 as isize == window
}

// The IME of `h`'s keyboard focus is open in a native mode (kana, Chinese, Hangul): the keys the hook saw were romaji or
// pinyin, not the text the app got (the low-level hook never sees VK_PROCESSKEY). Asked of its default IME window, on a
// worker; no answer in 100 ms, or no IME window, counts as no IME, the common case.
fn ime_composes(h: HWND) -> bool {
    let mut gui = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let got = unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(h, None), &mut gui) }.is_ok();
    let ime = unsafe { ImmGetDefaultIMEWnd(if got && !gui.hwndFocus.is_invalid() { gui.hwndFocus } else { h }) };
    if ime.is_invalid() {
        return false;
    }
    let ask = |what: usize| {
        let mut r = 0usize;
        let sent = unsafe { SendMessageTimeoutW(ime, WM_IME_CONTROL, WPARAM(what), LPARAM(0), SMTO_ABORTIFHUNG, 100, Some(&mut r)) };
        (sent.0 != 0).then_some(r)
    };
    ask(IMC_GETOPENSTATUS).is_some_and(|open| open != 0) && ask(IMC_GETCONVERSIONMODE).is_some_and(|m| m as u32 & IME_CMODE_NATIVE.0 != 0)
}

// An abbreviation typed in `window` (HookEvent::Abbrev), on a worker: UI Automation asks the app. Nothing acts once
// another window is in front, where Rondell stays out, in a remote desktop or VM client, in a window above our level,
// while an IME composes or in a password field (a terminal counts as none; one UI Automation can't tell counts as one),
// N111; a refusal is one line without the text (N110) and types the keys held since (abbrev_ends). Else, if no key or
// click came meanwhile (abbrev_stands; held keys don't count), the abbreviation's `len` characters go with tagged
// Backspaces (N20) and the pill runs with nothing selected in that window: no copy, the clipboard untouched
// (CoreMsg::Abbrev → pill_direct), whatever comes after the erase.
fn abbrev(id: PressId, pill: String, len: usize, window: isize, seq: u32, hold: u32, settings: Arc<Value>) {
    let started = spawn_job("abbrev", move || {
        let refused = |why: &str| {
            crate::log(&format!("abbrev: {why}"));
            abbrev_ends(hold);
        };
        let h = HWND(window as _);
        if unsafe { GetForegroundWindow() } != h {
            return refused("another window is in front");
        }
        if link_stays_out(&settings, None) {
            return refused("in an app Rondell stays out of");
        }
        let app = win::process_image(h).and_then(|p| pure::exe_name(&p)).unwrap_or_default();
        if REMOTE_CLIENTS.contains(&app.as_str()) {
            return refused("in a remote desktop or virtual machine");
        }
        if actions::above_us(h) != Some(false) {
            return refused("in a window above Rondell's level");
        }
        if ime_composes(h) {
            return refused("while an IME composes");
        }
        if matches!(capture::window_terminal(h), capture::Term::No | capture::Term::Editor) && actions::focus_password() != Some(false) {
            return refused("in a password field, or one that can't be told");
        }
        if !abbrev_stands(seq, window) {
            return refused("input came before the erase");
        }
        if capture::send_front(&format!("{{Backspace {len}}}")).is_err() {
            return refused("the erase didn't go");
        }
        send(CoreMsg::Abbrev { pill, hold, press: Press { target: window, app, snippet: hold, ..Press::empty(id) } });
    });
    if !started {
        abbrev_ends(hold);
    }
}

#[derive(Default)]
pub struct Presses {
    session: Option<Session>,
    direct: HashMap<PressId, String>, // pill hotkeys whose copy runs: press → pill id
    // a mouse gesture (or a launch: true) whose copy runs: its press, whose it is, its practice, where it began
    gesture: Option<(PressId, gesture::Target, Option<Arc<Practice>>, bool, (i32, i32))>,
    ring: u64,                        // counts the rings the core opened: a release chooses only in its own
    pub(super) tap_ring: Option<u64>, // the ring left open for clicking
}

impl Core {
    pub(super) fn on_hook(&mut self, app: &mut App, e: HookEvent) {
        match e {
            HookEvent::TriggerDown { trigger, ring, at } => self.trigger_down(app, trigger, ring, at),
            HookEvent::TriggerUp { trigger, lost, at } => self.trigger_up(app, &trigger, lost, at),
            HookEvent::PillHotkey { pill } => {
                // Pressed again while its bar is open: the bar closes. A second press while its copy runs is dropped
                if app.close_bar_of(&pill) {
                    return;
                }
                if !self.presses.direct.values().any(|p| *p == pill) {
                    let target = press_target();
                    let practice = self.practice_for(target);
                    if pure::welcome_blocks(self.welcome, practice.is_some()) {
                        return;
                    }
                    let id = self.next_id();
                    // Its copy takes a while (up to seconds with nothing selected): an Esc meanwhile is the panel's (not a
                    // prompt pill's: its bar's)
                    if let Some(spec) = engine::find_pill(&self.settings, &pill).filter(|p| p["input"].as_str() != Some("prompt")) {
                        self.clip_arm(&spec, id);
                    }
                    self.presses.direct.insert(id, pill);
                    capture::begin(id, "", None, target, practice, win::cursor());
                }
            }
            HookEvent::Gesture { target, from } => self.gesture_press(target, false, from),
            // The welcome stops it as it stops the pill's hotkey; the rest is checked on its worker
            HookEvent::Abbrev { pill, len, window, seq, hold } => {
                if pure::welcome_blocks(self.welcome, false) {
                    abbrev_ends(hold);
                } else {
                    let id = self.next_id();
                    abbrev(id, pill, len, window, seq, hold, self.settings.clone());
                }
            }
            HookEvent::Wheel { up, bright, dial } => {
                let notch = if up { 1 } else { -1 };
                // over a dial: it turns, and the ring stays (docs/rings-and-pills.md). A notch the hook
                // took as a dial's is never the volume, even when the hover moved off it since
                let settings = self.settings_of(self.ring_press.as_ref());
                let pill = app.hovered_dial().and_then(|id| engine::find_pill(&settings, &id));
                if let Some(pill) = &pill {
                    super::dial::turn(pill, notch, &settings, self.mimic_of(self.ring_press.as_ref()));
                    app.dial_notched();
                }
                if pill.is_some() || dial {
                    // a held ring's release still chooses (a scroll's would close it: release, scrolled_recently)
                    SCROLLED.store(false, Ordering::Relaxed);
                    LAST_SCROLL.store(0, Ordering::Relaxed);
                    return;
                }
                // with the brightness key (media.brightnessWheel) held too: the screen under the mouse's brightness. A
                // welcome practice press's wheel changes neither (N93); the ring still closes.
                let practice = self.presses.session.as_ref().is_some_and(|s| s.practice);
                match (practice, bright) {
                    (true, _) => {}
                    (false, true) => super::brightness::wheel(notch, &self.settings, win::cursor()),
                    (false, false) => media::volume(notch, &self.settings),
                }
                // The ring closes at the first notch; the release then chooses nothing
                let ring = self.presses.ring;
                if let Some(s) = self.presses.session.as_mut().filter(|s| !s.dismissed) {
                    if let Stage::Holding { ring: r, .. } = s.stage {
                        s.dismissed = true;
                        if r == ring {
                            app.command(json!({"cmd": "dismiss"}));
                        }
                    }
                }
            }
            HookEvent::ActionsEsc => actions::stop(),
            HookEvent::PlayPauseKey { at } => media::key_played(&self.settings, at),
            HookEvent::RingEsc => {
                self.presses.tap_ring = None;
                self.bookmarks.clear();
                self.clips.clear();
                app.command(json!({"cmd": "dismiss"}));
                self.practice_gone(app, self.ring_press.as_ref());
            }
            HookEvent::RunEsc => self.stop_runs(),
            HookEvent::ClipEsc => {
                // Before the panel shows: it never does (clip_opens); shown: it closes
                if let Some(w) = &mut self.clip_wait {
                    w.cancelled = true;
                    clip_opening(false);
                    crate::log("clipboard panel: Esc before it showed, called off");
                } else {
                    crate::log("clipboard panel: Esc before its page had the keys, closed");
                }
                crate::app::post(crate::app::Msg::CloseClip);
            }
            HookEvent::Click { x, y } => {
                // Recording (or getting ready): a click on its status pill stops it
                if app.recording_hit(x, y) {
                    actions::stop();
                }
                let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
                // (the welcome practice's ring is over our own page: a click on that is one anywhere else)
                let own = win::is_own(root) && !(self.practice.is_some() && app.settings_mut().is_window(root));
                // A status pill that asks keeps clicks on our windows for its Send / Cancel, a busy one for its ×; any
                // other click hides it (a question: Cancel)
                if !own || !(app.asking() || app.stop_shown()) {
                    app.hud("", 0);
                }
                // A ring closes on a click anywhere else, a held one too (its hold is given up: no choice)
                if !own {
                    // a clipboard panel on its way never shows
                    if let Some(w) = &mut self.clip_wait {
                        w.cancelled = true;
                        clip_opening(false);
                    }
                    self.presses.tap_ring = None;
                    self.bookmarks.clear();
                    self.clips.clear();
                    if self.presses.session.as_ref().is_some_and(|s| matches!(s.stage, Stage::Holding { .. })) {
                        crate::perf::count("hook.post.give_up.click");
                        give_up();
                    }
                    app.click_outside();
                    self.practice_gone(app, self.ring_press.as_ref());
                }
            }
        }
        self.sync_session();
    }

    // The welcome practice's ring (`press`'s) went with nothing chosen (Esc, a click elsewhere, a release on nothing): the
    // page's "move back" hint goes with it (practiceNav with no ring)
    fn practice_gone(&self, app: &mut App, press: Option<&Press>) {
        if self.practice_of(press).is_some() {
            app.settings_mut().practice_nav("", false);
        }
    }

    // A ring's tap pill runs on a quick tap (a practice press's page hears it: practiceTap)
    fn run_tap(&mut self, app: &mut App, pill: Value, press: Option<Press>) {
        if self.practice_of(press.as_ref()).is_some() {
            app.settings_mut().practice_tap(&pill);
        }
        self.start_run(app, pill, press, None, String::new(), Vec::new());
    }

    // A practice ring's hold time is up (run_ring): still held on it, the page hears of the hold (practiceRing); a release
    // handled first said it (release)
    fn practice_held(&mut self, app: &mut App, gen: u64) {
        let current = self.presses.ring;
        let Some(s) = self.presses.session.as_mut().filter(|_| current == gen) else { return };
        let holds = s.holds(gen);
        if let Some(ring) = s.say_hold(holds) {
            app.settings_mut().practice_ring(&ring, false);
        }
    }

    // The tray's Pause hotkeys: every hotkey (pill hotkeys too), the wheel and the clicks stop until it's turned off; the
    // icon and tip follow
    pub fn set_paused(&mut self, on: bool) {
        self.paused = on;
        pause(on);
        tray::sync(&self.settings, on);
    }

    // A release sooner than this is a tap (settings holdMs, its limits in store::hold_ms)
    fn hold_time(&self) -> Duration {
        Duration::from_millis(crate::store::hold_ms(&self.settings["holdMs"]))
    }

    // A press of the same trigger while its press runs is dropped; another trigger's
    // press replaces the old one (its hold has been ended as lost). A ring's own hotkey (`ring`) comes back from the copy
    // with that ring, as the global ones with the rules'; the rest of the press is the same. While the welcome window is
    // open (pure::welcome_blocks) the press starts no session: the hook's hold goes on, and its release finds none.
    fn trigger_down(&mut self, app: &mut App, trigger: String, ring: Option<String>, at: Instant) {
        if self.presses.session.as_ref().is_some_and(|s| s.trigger == trigger) {
            return;
        }
        let target = press_target();
        let practice = self.practice_for(target);
        if pure::welcome_blocks(self.welcome, practice.is_some()) {
            return;
        }
        let id = self.next_id();
        SCROLLED.store(false, Ordering::Relaxed);
        let practiced = practice.is_some();
        capture::begin(id, &trigger, ring, target, practice, win::cursor()); // (here, never on the hook thread)
        app.prepare(); // while the copy runs
        self.presses.session = Some(Session {
            id,
            trigger,
            practice: practiced,
            hold: None,
            said: false,
            started: at,
            up: None,
            held: true,
            lost: false,
            late: None,
            stage: Stage::Copying,
            press: None,
            dismissed: false,
            opened: false,
        });
    }

    fn trigger_up(&mut self, app: &mut App, trigger: &str, lost: bool, at: Instant) {
        let Some(s) = self.presses.session.as_mut().filter(|s| s.trigger == trigger && s.held) else { return };
        (s.held, s.up) = (false, Some(at));
        s.lost |= lost;
        match s.stage {
            Stage::WaitScroll => {
                SCROLLED.store(false, Ordering::Relaxed);
                s.stage = Stage::Done;
            }
            Stage::Holding { .. } => {
                // The copy is done: a key Windows holds that nobody does (a modifier pressed back after a Send while the
                // hook had missed its up) goes up now, not after the next run
                self.release_stuck();
                self.release(app, true);
            }
            _ => {}
        }
    }

    // A pill clicked (or right-clicked) in a ring the trigger still holds: the press is over, and a hold the hook may
    // never see end (its key-up kept from the hook) is given up
    pub(super) fn ring_clicked(&mut self) {
        if let Some(s) = self.presses.session.as_mut().filter(|s| matches!(s.stage, Stage::Holding { .. })) {
            s.stage = Stage::Done;
            s.lost = true; // late text opens no ring now
            crate::perf::count("hook.post.give_up.pill");
            give_up();
        }
        self.sync_session();
    }

    // SESSION for the hook, and a finished press is dropped
    fn sync_session(&mut self) {
        SESSION.store(self.presses.session.as_ref().is_some_and(Session::waits), Ordering::Relaxed);
        if self.presses.session.as_ref().is_some_and(|s| matches!(s.stage, Stage::Done) && s.late.is_none()) {
            self.presses.session = None;
        }
    }

    // The copy is in (capture.rs)
    pub(super) fn on_captured(&mut self, app: &mut App, c: Captured) {
        let is_gesture = |id: PressId, g: &Option<(PressId, gesture::Target, _, bool, _)>| g.as_ref().is_some_and(|(p, ..)| *p == id);
        match c {
            // A mouse gesture: its pill runs as for its own hotkey; its ring, or the rules' for the selection, opens (a
            // launch's ring with its own look)
            Captured::First { press, ring, .. } if is_gesture(press.id, &self.presses.gesture) => {
                match self.presses.gesture.take().map(|(_, t, _, l, _)| (t, l)) {
                    Some((gesture::Target::Pill(pill), _)) => self.pill_direct(app, &pill, press),
                    Some((gesture::Target::Ring(own), true)) => self.gesture_ring(app, Some(own), None, press, false),
                    // a ring's own gesture: the copy's ring is its own where its own rules match (rings::own_ring)
                    _ => self.gesture_ring(app, None, ring, press, true),
                }
            }
            // The copy failed: a launch's ring, or a ring's own gesture's with no rules, still opens, with nothing selected
            // (rules need the copy), keeping the practice it started with, where it began and that point's monitor (its
            // pills' `at`; what was under it is the copy's worker's to read: unknown here)
            Captured::Failed { id, error } if is_gesture(id, &self.presses.gesture) => match self.presses.gesture.take() {
                Some((_, gesture::Target::Ring(own), practice, launched, from)) if launched || !rings::has_rules(&self.settings, &own) => {
                    let press = Press { practice, cursor: from, monitor: Some(capture::cursor_monitor(from)), ..Press::empty(id) };
                    self.gesture_ring(app, Some(own), None, press, !launched)
                }
                _ => app.hud(&format!("Error: {}", error.chars().take(80).collect::<String>()), 3000),
            },
            Captured::First { press, ring, asked_jev, late } => {
                if let Some(pill) = self.presses.direct.remove(&press.id) {
                    self.pill_direct(app, &pill, press);
                } else if self.presses.session.as_ref().is_some_and(|s| s.id == press.id) {
                    if late {
                        let Some(s) = self.presses.session.as_mut() else { return };
                        s.late = Some(ring.clone());
                        match ring {
                            Some(r) => self.run_ring(app, &r, press),
                            None => s.stage = Stage::WaitLate,
                        }
                    } else {
                        self.after_copy(app, press, ring, asked_jev);
                    }
                }
            }
            Captured::Late { id, press, ring, asked_jev } => self.late_copy(app, id, press, ring, asked_jev),
            Captured::Failed { id, error } => {
                self.clip_disarm(id);
                let direct = self.presses.direct.remove(&id).is_some();
                if direct || self.presses.session.as_ref().is_some_and(|s| s.id == id) {
                    // The press failed: nothing left waiting, the error said
                    if !direct {
                        self.presses.session = None;
                        app.command(json!({"cmd": "dismiss"}));
                    }
                    app.hud(&format!("Error: {}", error.chars().take(80).collect::<String>()), 3000);
                }
            }
        }
        self.sync_session();
    }

    // The selection is known: its ring opens
    fn after_copy(&mut self, app: &mut App, press: Press, ring: Option<String>, asked_jev: bool) {
        let Some(s) = self.presses.session.as_mut() else { return };
        // Text selected and the wheel used meanwhile: the press was for the volume
        if !press.selection.is_empty() && SCROLLED.load(Ordering::Relaxed) {
            s.stage = if s.held { Stage::WaitScroll } else { Stage::Done };
            if !s.held {
                SCROLLED.store(false, Ordering::Relaxed);
            }
            return;
        }
        let Some(ring) = ring.filter(|_| !s.lost) else {
            s.no_ring();
            return;
        };
        // Released while Jev answered: a tap
        if asked_jev && !s.held {
            s.started = Instant::now();
        }
        self.run_ring(app, &ring, press);
    }

    // A press's ring opens; trigger_up goes on
    fn run_ring(&mut self, app: &mut App, ring_id: &str, press: Press) {
        let settings = self.settings_of(Some(&press));
        let practice = self.practice_of(Some(&press)).is_some();
        let hold_time = self.hold_time();
        let Some(s) = self.presses.session.as_mut() else { return };
        s.press = Some(press.clone());
        let ring = rings::find_ring(&settings, ring_id).filter(|_| !s.lost);
        let Some(ring) = ring else {
            s.stage = Stage::Done;
            return;
        };
        let tap = rings::tap_pill(&settings, ring);
        // Released already (during the copy or Jev): the tap pill runs without the ring
        if let Some(t) = tap.clone().filter(|_| !s.held) {
            if s.late.is_some() {
                s.stage = Stage::AfterRelease(Pending::Tap(t));
            } else {
                s.stage = Stage::Done;
                self.run_tap(app, t, Some(press));
            }
            return;
        }
        let held = s.held;
        // A release before then is a tap: a ring moved into the screen leaves the cursor where it is (App show_ring)
        let hold = hold_time.saturating_sub(s.started.elapsed());
        let items = rings::ring_items(&settings, ring, &press);
        Self::bookmarks_warm(&settings, &items, &press);
        let listens = voice::ring_listens(&settings, &items);
        let chats = !practice && items.iter().filter_map(|it| engine::find_pill(&settings, it["id"].as_str()?)).any(|p| engine::pill_shows_answer(&p));
        let mut cmd = rings::ring_command(&settings, ring, items);
        rings::with_spot(&mut cmd);
        cmd["holdMs"] = (hold.as_millis() as u64).into();
        // late text's ring taking the first one's place opens without its On open: one a press
        if std::mem::replace(&mut s.opened, true) {
            if let Some(sound) = cmd["sound"].as_object_mut() {
                sound.insert("open".into(), false.into());
            }
        }
        app.command(cmd);
        // A pill on it shows its answer in the chat panel: WebView2's browser starts while the ring is up, after its first
        // frames (starting the environment loads a DLL on this thread)
        if chats {
            slint::Timer::single_shot(Duration::from_millis(150), || crate::app::with(|a| a.answer_mut().warm()));
        }
        let gen = self.ring_shown(press);
        // The ring shows at once; it's a hold once the hold time is up with the trigger still down (a tap is the tap pill's)
        if practice {
            slint::Timer::single_shot(hold, move || crate::app::with(move |a| super::with(|c| c.practice_held(a, gen))));
        }
        self.ring_voice(app, listens);
        if let Some(s) = self.presses.session.as_mut() {
            s.stage = Stage::Holding { tap, ring: gen };
            s.arm_hold(practice.then_some(ring_id));
            // The wheel was used while the copy came: the ring goes at once (the release then chooses nothing)
            if held && scrolled_recently() {
                s.dismissed = true;
                app.command(json!({"cmd": "dismiss"}));
            }
        }
        if !held {
            self.release(app, false);
        }
    }

    // A ring the core opened is on screen, for this press (the rings of bookmarks and copies the last one held go)
    fn ring_shown(&mut self, press: Press) -> u64 {
        self.ring_press = Some(press);
        self.presses.ring += 1;
        self.presses.tap_ring = None;
        self.bookmarks.clear();
        self.clips.clear();
        self.presses.ring
    }

    // The ring on screen holds a pill whose Input step listens as its bar opens (voice::ring_listens): voice input's model
    // loads, the mic stays shut. Not for a practice press's (ring_press): the onboarding loads no built-in model.
    fn ring_voice(&mut self, app: &mut App, listens: bool) {
        if listens && self.practice_of(self.ring_press.as_ref()).is_none() {
            self.voice.preload(app, &self.settings);
        }
    }

    // The trigger came up over the ring. scroll: the hold was waited
    // on, so a lost hold or the wheel means no choice
    fn release(&mut self, app: &mut App, scroll: bool) {
        let current = self.presses.ring;
        let hold_time = self.hold_time();
        let Some(s) = self.presses.session.as_mut() else { return };
        let Stage::Holding { tap, ring } = std::mem::replace(&mut s.stage, Stage::Done) else { return };
        let ours = ring == current;
        // A release near the hold time that runs no tap pill says how long the trigger was down and what it did
        // instead (never the text): the log has no other line for a press
        let down = s.down_for();
        let note = |what: &str| {
            if near_hold(down, hold_time) {
                crate::log(&format!("press: released {} ms after the key-down (hold time {} ms): {what}", down.as_millis(), hold_time.as_millis()));
            }
        };
        if scroll && (s.lost || s.dismissed || scrolled_recently()) {
            note(if s.lost {
                "the hold was given up"
            } else if s.dismissed {
                "the wheel closed the ring"
            } else {
                "the wheel turned"
            });
            SCROLLED.store(false, Ordering::Relaxed);
            if ours {
                app.command(json!({"cmd": "dismiss"}));
            }
            let press = s.press.clone();
            self.practice_gone(app, press.as_ref());
            return;
        }
        // A tap that leaves its ring open, or a hold released before practice_held's timer ran: the page hears of it
        let (tapped, said) = s.released(ours, tap.is_none(), hold_time);
        let keep = pure::release_keeps(tapped, tap.is_some(), app.ring_fixed());
        let late = s.late.is_some();
        let press = s.press.clone();
        if let Some(r) = said {
            app.settings_mut().practice_ring(&r, false);
        }
        // Released on a sub ring's way back: back to the ring it came from, left open for clicking
        if let Some((id, at)) = app.release_back().filter(|_| ours) {
            note("on a sub ring's way back");
            self.ring_back(app, &id, at);
            return;
        }
        // Only the ring this press opened chooses (a folder ring may have replaced it)
        let chosen = if ours { app.release_hovered(keep) } else { None };
        if chosen.is_some() {
            note("the pill under the cursor chosen");
        } else if (keep || app.ring_field()) && ours {
            note("the ring left open for clicking");
        } else if !ours {
            note("another ring on screen");
        } else if tap.is_none() {
            note("its ring has no tap pill");
        } else if !tapped {
            note("a hold over no pill");
        }
        // A choice waits for text that may still land: then the text's ring opens instead
        let wait = |s: &mut Self, p: Pending| {
            if let Some(session) = s.presses.session.as_mut() {
                session.stage = Stage::AfterRelease(p);
            }
        };
        if let Some(id) = chosen {
            if late {
                wait(self, Pending::Choice(id));
            } else {
                self.ui_choice(app, &id);
            }
        } else if (keep || app.ring_field()) && ours {
            self.presses.tap_ring = Some(ring);
        } else if let Some(t) = tap.filter(|_| tapped) {
            if late {
                wait(self, Pending::Tap(t));
            } else {
                self.run_tap(app, t, press);
            }
        } else {
            self.practice_gone(app, press.as_ref());
        }
    }

    // A pill chosen in a ring: a prompt pill has become the prompt bar (BarOpened keeps the press);
    // the others run with the ring's press
    pub(super) fn ui_choice(&mut self, app: &mut App, id: &str) {
        self.presses.tap_ring = None;
        // An Ask me ring's choice: its step goes on with it (the chosen pill is its run's status pill now)
        if let Some((ask, pick)) = engine::ask_pick(id) {
            engine::ask_answer(ask, Some(pick));
            return;
        }
        // A bookmark: its page opens, or its folder's ring for clicking, or the page of bookmarks a Previous or Next pill
        // released on shows (the status pill it turned into goes)
        if bookmarks::ring::is_bm(id) {
            app.hud("", 0);
            if let Some(cmd) = self.bookmarks.turn(id) {
                self.open_ask_ring(app, cmd);
            } else if let Some((src, url)) = self.bookmarks.link(id).cloned() {
                bookmark_open(src, url);
            } else if self.bookmarks.is_ring(id) {
                self.bookmarks_ask(app, id, None);
            }
            return;
        }
        // A copy in clipboard history's ring: pasted into the window the press was over, or the page a Previous or Next
        // pill released on shows
        if clipboard::ring::is_clip(id) {
            app.hud("", 0);
            if let Some(cmd) = self.clips.turn(id) {
                self.open_ask_ring(app, cmd);
            } else if let Some(copy) = self.clips.copy(id) {
                self.clips.clear();
                clip_paste(copy, self.ring_press.as_ref().map_or(0, |p| p.target));
            }
            return;
        }
        let Some(pill) = engine::find_pill(&self.settings_of(self.ring_press.as_ref()), id) else {
            app.hud("", 0); // gone from the settings: the status pill it turned into goes
            return;
        };
        if pill["input"].as_str() != Some("prompt") {
            let press = self.ring_press.clone();
            self.start_run(app, pill, press, None, String::new(), Vec::new());
        }
    }

    // The late window closed
    fn late_copy(&mut self, app: &mut App, id: PressId, text: Option<Press>, ring: Option<String>, asked_jev: bool) {
        let current = self.presses.ring;
        let hold_time = self.hold_time();
        let settings = self.settings_of(text.as_ref());
        let Some(s) = self.presses.session.as_mut().filter(|s| s.id == id) else { return };
        let Some(nothing) = s.late.take() else { return };
        match text {
            // The text's ring isn't the one open: it takes over
            Some(press) if nothing.is_none() || ring != nothing => {
                match std::mem::replace(&mut s.stage, Stage::Copying) {
                    Stage::Holding { ring: r, .. } if r == current => app.command(json!({"cmd": "dismiss"})),
                    Stage::AfterRelease(Pending::Choice(_)) => app.command(json!({"cmd": "dismiss"})),
                    // Text landed after the ring was done (a tap left it open): a tap on the text's ring
                    Stage::Done => {
                        if self.presses.tap_ring.take() == Some(current) {
                            app.command(json!({"cmd": "dismiss"}));
                        }
                        s.started = Instant::now();
                    }
                    _ => {}
                }
                if s.lost {
                    s.stage = Stage::Done;
                } else {
                    self.after_copy(app, press, ring, asked_jev);
                }
            }
            text => {
                // The same ring: it stays open and works with the text (the bar it opened too). Still on screen for this
                // press (held, or left open by a tap), it shows the text's pills (a showIf, a pill's files) in place.
                if let Some(p) = text {
                    let shown = match s.stage {
                        Stage::Holding { ring: r, .. } => r == current,
                        Stage::Done => self.presses.tap_ring == Some(current),
                        _ => false,
                    };
                    if let Some(mut cmd) = ring.as_deref().filter(|_| shown).and_then(|r| late_swap(&settings, r, s.press.as_ref()?, &p)) {
                        cmd["holdMs"] = (hold_time.saturating_sub(s.started.elapsed()).as_millis() as u64).into(); // as run_ring
                        app.command(cmd);
                    }
                    s.press = Some(p.clone());
                    if self.ring_press.as_ref().is_some_and(|r| r.id == id) {
                        self.ring_press = Some(p.clone());
                    }
                    if let Some((_, bar)) = self.bar_press.as_mut().filter(|(_, b)| b.id == id) {
                        *bar = p;
                    }
                }
                let press = s.press.clone();
                match std::mem::replace(&mut s.stage, Stage::Done) {
                    Stage::AfterRelease(Pending::Choice(c)) => self.ui_choice(app, &c),
                    Stage::AfterRelease(Pending::Tap(t)) => self.run_tap(app, t, press),
                    Stage::WaitLate => s.no_ring(),
                    other => s.stage = other,
                }
            }
        }
    }

    // A pill's own hotkey, its copy done: it runs, or a prompt pill opens its bar from a ring of just
    // that pill, chosen at once
    pub(super) fn pill_direct(&mut self, app: &mut App, id: &str, press: Press) {
        let settings = self.settings_of(Some(&press));
        let Some(pill) = engine::find_pill(&settings, id) else { return self.clip_disarm(press.id) };
        if pill["input"].as_str() != Some("prompt") {
            self.start_run(app, pill, Some(press), None, String::new(), Vec::new());
            return;
        }
        let item = rings::pill_item(&settings, &pill, &press, "right", false);
        // It looks as the ring it's in does
        let ring = rings::ring_of_pill(&settings, id).unwrap_or(&Value::Null);
        let mut cmd = rings::ring_command(&settings, ring, vec![item]);
        cmd["holdMs"] = (self.hold_time().as_millis() as u64).into(); // chosen at once: the cursor never moves
        cmd["sound"] = Value::Null; // and no ring is heard: no open, choose or hover sound
        app.command(cmd);
        self.ring_shown(press);
        app.command(json!({"cmd": "release", "code": 1, "keep": false}));
    }

    // The ring step (a folder): its pills at the cursor, open for clicking, for the press that chose
    // the folder (showIf and apps judge it); the ring's own tap pill is ignored. A gesture's ring opens with Orbit
    // (rings::gesture_open).
    pub(super) fn open_folder_ring(&mut self, app: &mut App, ring_id: &str, press: Press, gesture: bool) {
        let settings = self.settings_of(Some(&press));
        let practice = self.practice_of(Some(&press)).is_some();
        let Some(ring) = rings::find_ring(&settings, ring_id) else {
            app.hud("Open a ring: that ring is gone", 2500);
            return;
        };
        let items = rings::ring_items(&settings, ring, &press);
        if items.is_empty() {
            app.hud("Open a ring: no pills here", 2000);
            return;
        }
        Self::bookmarks_warm(&settings, &items, &press);
        let listens = voice::ring_listens(&settings, &items);
        let mut cmd = rings::ring_command(&settings, ring, items);
        rings::with_spot(&mut cmd);
        if gesture {
            rings::gesture_open(&mut cmd);
        }
        app.command(cmd);
        let gen = self.ring_shown(press);
        self.ring_voice(app, listens);
        // code 0: nothing chosen, whatever the cursor points at; keep: open for clicking
        app.command(json!({"cmd": "release", "code": 0, "keep": true}));
        self.presses.tap_ring = Some(gen);
        if practice {
            if gesture {
                app.settings_mut().practice_ring(ring_id, true);
            } else {
                app.settings_mut().practice_nav(ring_id, false); // (a folder's ring step: its ring open for clicking)
            }
        }
    }

    // An Ask me step's choices (engine ask_ring): at the cursor, open for clicking, as a folder ring; a press still held
    // never chooses in it (its ring number is gone). The ring press stays the pill's: the choice runs no pill.
    pub(super) fn open_ask_ring(&mut self, app: &mut App, cmd: Value) {
        app.command(cmd);
        self.presses.ring += 1;
        self.presses.tap_ring = Some(self.presses.ring);
        app.command(json!({"cmd": "release", "code": 0, "keep": true}));
    }

    // A mouse gesture's copy is in: its ring (a ring's own gesture, if that ring is still there; else the ring the rules
    // picked) opens at the cursor for clicking, as a folder ring does; with Orbit unless `gesture` is false (a launch's)
    fn gesture_ring(&mut self, app: &mut App, own: Option<String>, rules: Option<String>, press: Press, gesture: bool) {
        let ring = match own {
            Some(r) => Some(r).filter(|r| rings::find_ring(&self.settings_of(Some(&press)), r).is_some()),
            None => rules,
        };
        if let Some(r) = ring {
            self.open_folder_ring(app, &r, press, gesture);
        }
    }

    // A gesture's press, or a launch's (launched: rondell.exe --ring / --pill, Core::launch), copied as for a pill's hotkey.
    // One at a time: one while the last one's copy runs is dropped. The global gesture's ring is the rules', picked on the
    // copy's worker. A launch is never a practice press (its name is the user's ring or pill), so the welcome blocks it.
    // `from`: where the press began (a gesture's first point, a launch's cursor)
    fn gesture_press(&mut self, target: gesture::Target, launched: bool, from: (i32, i32)) {
        if self.presses.gesture.is_some() {
            return;
        }
        let at = press_target();
        let practice = self.practice_for(at).filter(|_| !launched);
        if pure::welcome_blocks(self.welcome, practice.is_some()) {
            return;
        }
        let id = self.next_id();
        // a ring's own gesture opens it where its own rules match; a launch's anywhere
        let own = match &target {
            gesture::Target::Ring(r) if !launched => Some(r.clone()),
            _ => None,
        };
        capture::begin_gesture(id, at, target == gesture::Target::Any, own, practice.clone(), from);
        self.presses.gesture = Some((id, target, practice, launched, from));
    }

    // rondell.exe --ring / --pill / --link (CoreMsg::Launch): the one ring by that name that isn't off, or the one pill of
    // those rings, is pressed as its gesture would be (launch_target); none or several do nothing, logged without the name
    // (N3). Apps Rondell stays out of and full screen stop only a link's (a web page can fire one, link_stays_out);
    // --ring and --pill the user started.
    pub(super) fn launch(&mut self, l: pure::Launch) {
        match launch_target(&self.settings, &l) {
            Some(gesture::Target::Ring(r)) if matches!(l, pure::Launch::Link(_)) && link_stays_out(&self.settings, Some(&r)) => {
                crate::log("launch: a link in an app Rondell stays out of")
            }
            Some(target) => self.gesture_press(target, true, win::cursor()),
            None => crate::log(match l {
                pure::Launch::Ring(_) | pure::Launch::Link(_) => "launch: no single ring by that name",
                pure::Launch::Pill(_) => "launch: no single pill by that name",
            }),
        }
    }

    // The welcome's Finish on a first run closed its window (UiEvent::WelcomeRing): the ring for nothing selected opens at
    // the mouse as a launch's does. Hiding hands the foreground on a moment later, so the press waits until it isn't ours:
    // its copy and its pills are for the window behind (or the desktop; none in front is as good), never for the closed one
    pub(super) fn welcome_ring(&mut self, tries: u32) {
        let front = unsafe { GetForegroundWindow() };
        if !front.is_invalid() && !win::is_own(front) || tries == 0 && front.is_invalid() {
            return self.gesture_press(gesture::Target::Ring("nothing".into()), true, win::cursor());
        }
        if tries == 0 {
            return crate::log("welcome: a window of ours stayed in front, its ring not opened");
        }
        slint::Timer::single_shot(WELCOME_WAIT, move || super::with(|c| c.welcome_ring(tries - 1)));
    }

    // A held ring's folder pill opened its sub ring, or a sub ring went back (UiEvent::SubRing): that ring replaces it at
    // `at`, for the same press and still held, so the release chooses in it (the press's ring number stays). The
    // folder pill doesn't run: opening the ring is all it does (rings::folder_of).
    pub(super) fn sub_ring(&mut self, app: &mut App, ring_id: &str, at: (f32, f32), back: bool) {
        if bookmarks::ring::is_bm(ring_id) {
            return self.bookmarks_sub(app, ring_id, at, back);
        }
        if clipboard::ring::is_clip(ring_id) {
            return self.clips_sub(app, ring_id, at, back);
        }
        let settings = self.settings_of(self.ring_press.as_ref());
        let practice = self.practice_of(self.ring_press.as_ref()).is_some();
        let current = self.presses.ring;
        let hold_time = self.hold_time();
        let Some(s) = self.presses.session.as_mut().filter(|s| s.held && matches!(s.stage, Stage::Holding { ring, .. } if ring == current)) else { return };
        self.bookmarks.asked = None; // (a ring of bookmarks or copies still being read opens nothing now)
        self.clips.asked = None;
        let Some(ring) = rings::find_ring(&settings, ring_id) else {
            app.hud("Open a ring: that ring is gone", 2500);
            return;
        };
        let press = self.ring_press.clone().unwrap_or_else(|| Press::empty(s.id));
        let items = rings::ring_items(&settings, ring, &press);
        if items.is_empty() {
            app.hud("Open a ring: no pills here", 2000);
            return;
        }
        Self::bookmarks_warm(&settings, &items, &press);
        // Moving through rings is no quick tap: a release in the centre now closes, it doesn't run the tap pill
        s.no_tap(hold_time);
        let listens = voice::ring_listens(&settings, &items);
        let mut cmd = rings::ring_command(&settings, ring, items);
        cmd["at"] = json!([at.0, at.1]);
        cmd["nav"] = (if back { "back" } else { "in" }).into();
        app.command(cmd);
        self.ring_voice(app, listens);
        if practice {
            app.settings_mut().practice_nav(ring_id, back);
        }
    }

    // A sub ring's way back taken with nothing held: released on it, or clicked in a ring left open for clicking. The
    // ring it came from opens again where it was (nav "back", the trail as when held), left open for clicking, with the
    // same press.
    pub(super) fn ring_back(&mut self, app: &mut App, ring_id: &str, at: (f32, f32)) {
        // (a ring of bookmarks or copies: as it was built)
        if bookmarks::ring::is_bm(ring_id) || clipboard::ring::is_clip(ring_id) {
            let built = if bookmarks::ring::is_bm(ring_id) { self.bookmarks.cmd(ring_id) } else { self.clips.cmd(ring_id) };
            if let Some(mut cmd) = built {
                cmd["at"] = json!([at.0, at.1]);
                cmd["nav"] = "back".into();
                app.command(cmd);
                app.command(json!({"cmd": "release", "code": 0, "keep": true}));
                self.presses.tap_ring = Some(self.presses.ring);
            }
            return;
        }
        self.bookmarks.asked = None;
        self.clips.asked = None;
        let settings = self.settings_of(self.ring_press.as_ref());
        let practice = self.practice_of(self.ring_press.as_ref()).is_some();
        let (Some(ring), Some(press)) = (rings::find_ring(&settings, ring_id), self.ring_press.clone()) else { return };
        let items = rings::ring_items(&settings, ring, &press);
        if items.is_empty() {
            return;
        }
        let listens = voice::ring_listens(&settings, &items);
        let mut cmd = rings::ring_command(&settings, ring, items);
        cmd["at"] = json!([at.0, at.1]);
        cmd["nav"] = "back".into();
        app.command(cmd);
        self.ring_voice(app, listens);
        app.command(json!({"cmd": "release", "code": 0, "keep": true}));
        self.presses.tap_ring = Some(self.presses.ring);
        if practice {
            app.settings_mut().practice_nav(ring_id, true);
        }
    }

    // The press still holds the ring the core has on screen (sub_ring's test)
    fn holds_ring(&self) -> bool {
        let current = self.presses.ring;
        self.presses.session.as_ref().is_some_and(|s| s.held && matches!(s.stage, Stage::Holding { ring, .. } if ring == current))
    }

    // A held ring's way into or back to a ring of bookmarks (bookmarks::ring), as sub_ring's: in, read first unless it has
    // been; back, only to one built. A Previous or Next pill (held, or clicked in the ring open for clicking) turns the
    // ring on screen to its page in place (App show_ring's nav "page"). Never for a practice press (N93: nothing of the
    // user's is read).
    fn bookmarks_sub(&mut self, app: &mut App, id: &str, at: (f32, f32), back: bool) {
        if self.practice_of(self.ring_press.as_ref()).is_some() {
            return;
        }
        let shown = self.holds_ring() || self.presses.tap_ring == Some(self.presses.ring);
        if let Some(mut cmd) = shown.then(|| self.bookmarks.turn(id)).flatten() {
            self.bookmarks.asked = None; // (a sub folder or copies still being read open nothing now)
            self.clips.asked = None;
            cmd["nav"] = "page".into();
            app.command(cmd);
            return;
        }
        if !self.holds_ring() {
            return;
        }
        match self.bookmarks.cmd(id) {
            Some(cmd) => self.bookmarks_show(app, cmd, Some(at), back),
            None if !back => self.bookmarks_ask(app, id, Some(at)),
            None => {}
        }
    }

    // A ring of bookmarks wanted (`at`: a held sub ring's place; None: for clicking): as built, else its folder read on a
    // worker (N1), where only the newest ask opens (bookmarks_read)
    fn bookmarks_ask(&mut self, app: &mut App, id: &str, at: Option<(f32, f32)>) {
        if let Some(cmd) = self.bookmarks.cmd(id) {
            return self.bookmarks_show(app, cmd, at, false);
        }
        let settings = self.settings_of(self.ring_press.as_ref());
        let Some(what) = self.bookmarks.where_of(&settings, id) else { return };
        let favicons = settings["panel"]["favicons"] != false;
        let front = self.ring_press.as_ref().map_or(String::new(), |p| p.app.clone());
        let (ring, gen) = (id.to_string(), self.presses.ring);
        self.bookmarks.asked = Some(ring.clone());
        self.clips.asked = None; // (copies still being read can't replace it)
        spawn_job("bookmarks", move || {
            let read = what.read(&front, favicons);
            send(CoreMsg::Bookmarks { ring, gen, at, read });
        });
    }

    // A ring of bookmarks read: shown if it's still the one asked for and no ring opened since (a sub ring's: still held
    // there), else dropped
    pub(super) fn bookmarks_read(
        &mut self,
        app: &mut App,
        ring: String,
        gen: u64,
        at: Option<(f32, f32)>,
        read: Result<bookmarks::ring::Read, bookmarks::ring::Miss>,
    ) {
        if self.bookmarks.asked.as_deref() != Some(ring.as_str()) || self.presses.ring != gen || (at.is_some() && !self.holds_ring()) {
            return;
        }
        self.bookmarks.asked = None;
        match read {
            Ok(read) => {
                let settings = self.settings_of(self.ring_press.as_ref());
                let cmd = self.bookmarks.build(&settings, &ring, read);
                self.bookmarks_show(app, cmd, at, false);
            }
            Err(miss) => app.hud(miss.text(), 2500),
        }
    }

    // A ring of bookmarks on screen: held, in place of the ring at `at` (nav "in", or "back" to it), as sub_ring's; else at
    // the cursor for clicking, the press staying the pill's (open_ask_ring)
    fn bookmarks_show(&mut self, app: &mut App, mut cmd: Value, at: Option<(f32, f32)>, back: bool) {
        self.bookmarks.asked = None; // (a slower read asked before this one opens nothing now, copies' too)
        self.clips.asked = None;
        let Some(at) = at else { return self.open_ask_ring(app, cmd) };
        let hold_time = self.hold_time();
        if let Some(s) = self.presses.session.as_mut() {
            s.no_tap(hold_time); // (as sub_ring)
        }
        cmd["at"] = json!([at.0, at.1]);
        cmd["nav"] = (if back { "back" } else { "in" }).into();
        app.command(cmd);
    }

    // A Show bookmarks step's folder (CoreMsg::BookmarkRing): its ring at the cursor for clicking with the step's press, as
    // open_folder_ring's
    pub(super) fn bookmarks_opened(&mut self, app: &mut App, pill: &str, press: Press, read: bookmarks::ring::Read) {
        // A slow read lands after a newer press began: that press's ring stays
        if self.presses.session.as_ref().is_some_and(|s| s.id > press.id) {
            return;
        }
        let gen = self.ring_shown(press);
        let settings = self.settings_of(self.ring_press.as_ref());
        let cmd = self.bookmarks.build(&settings, &bookmarks::ring::pill_ring(pill), read);
        app.command(cmd);
        app.command(json!({"cmd": "release", "code": 0, "keep": true}));
        self.presses.tap_ring = Some(gen);
    }

    // A ring holding a Bookmarks pill opened: its folder is read ahead on a worker, so the caches (the tree, the icons)
    // have it when the hover opens it; never for a practice press (N93)
    fn bookmarks_warm(settings: &Value, items: &[Value], press: &Press) {
        let wanted: Vec<Where> = items.iter().filter_map(|it| bookmarks::ring::pill_where(settings, it["folder"].as_str()?)).collect();
        if wanted.is_empty() || press.practice.is_some() {
            return;
        }
        let (front, favicons) = (press.app.clone(), settings["panel"]["favicons"] != false);
        spawn_job("bookmarks warm", move || {
            for w in wanted {
                let _ = w.read(&front, favicons);
            }
        });
    }

    // A ring of bookmarks' Search field (App::field_open; the ring stays open for clicking). Opened: the bookmarks in its
    // folder and the folders in it are read on a worker (N1), once a ring. Typed in: the field and the matches in place
    // (nav "swap"; bookmarks::ring::Live::typed). Enter: the first match opens and the ring goes. Escape: the ring goes.
    pub(super) fn bookmarks_search(&mut self, app: &mut App, ring: &str, typed: Typed) {
        if matches!(typed, Typed::Open) {
            self.bookmarks.search_open(ring);
        }
        // (once a ring, and again after a read that failed)
        if let Some((src, path, n)) = self.bookmarks.search_wants(ring) {
            let favicons = self.settings_of(self.ring_press.as_ref())["panel"]["favicons"] != false;
            let ring = ring.to_string();
            spawn_job("bookmark search", move || {
                // (sent whatever happens, so the ring doesn't wait on a read that's gone)
                let hits = std::panic::catch_unwind(|| bookmarks::ring::read_all(&src, &path, favicons)).ok();
                send(CoreMsg::BookmarkHits { ring, n, hits });
            });
        }
        match typed {
            Typed::Open => {}
            Typed::Text(text) => self.bookmarks_typed(app, ring, &text),
            Typed::Enter(text) => {
                if let Go::Open(src, url) = self.bookmarks.enter(ring, &text) {
                    self.bookmarks_go(app, src, url);
                }
            }
            Typed::Esc => self.bookmarks_go_away(app),
        }
    }

    // What Search finds, read: for what the field holds now (an Enter that waited for it, done), if it's that ring's read
    // (Live keeps it by ring and read; a ring gone or read again drops it)
    pub(super) fn bookmarks_hits(&mut self, app: &mut App, ring: &str, n: u64, hits: Option<Vec<bookmarks::ring::Hit>>) {
        let Some((text, enter)) = self.bookmarks.search_read(ring, n, hits) else { return };
        if let Go::Open(src, url) = if enter { self.bookmarks.enter(ring, &text) } else { Go::Wait } {
            return self.bookmarks_go(app, src, url);
        }
        self.bookmarks_typed(app, ring, &text);
    }

    fn bookmarks_typed(&mut self, app: &mut App, ring: &str, text: &str) {
        let settings = self.settings_of(self.ring_press.as_ref());
        if let Some(mut cmd) = self.bookmarks.typed(&settings, ring, text) {
            cmd["nav"] = "swap".into();
            app.command(cmd);
        }
    }

    // A match opened from the Search field: the ring goes
    fn bookmarks_go(&mut self, app: &mut App, src: bookmarks::Source, url: String) {
        bookmark_open(src, url);
        self.bookmarks_go_away(app);
    }

    // As the hook's Escape on a ring (HookEvent::RingEsc), which the bar's keyboard focus keeps from the hook (T35)
    fn bookmarks_go_away(&mut self, app: &mut App) {
        self.presses.tap_ring = None;
        self.bookmarks.clear();
        self.clips.clear();
        app.command(json!({"cmd": "dismiss"}));
    }

    // A held ring's way into or back to clipboard history's ring (clipboard::ring), as bookmarks_sub's: in, read first
    // unless it has been; back, only to one built; a Previous or Next pill turns its page in place. Never for a practice
    // press (N93: nothing of the user's is shown).
    fn clips_sub(&mut self, app: &mut App, id: &str, at: (f32, f32), back: bool) {
        if self.practice_of(self.ring_press.as_ref()).is_some() {
            return;
        }
        let shown = self.holds_ring() || self.presses.tap_ring == Some(self.presses.ring);
        if let Some(mut cmd) = shown.then(|| self.clips.turn(id)).flatten() {
            self.bookmarks.asked = None; // (as bookmarks_sub's)
            self.clips.asked = None;
            cmd["nav"] = "page".into();
            app.command(cmd);
            return;
        }
        if !self.holds_ring() {
            return;
        }
        match self.clips.cmd(id) {
            Some(cmd) => self.bookmarks_show(app, cmd, Some(at), back),
            None if !back => {
                // read on a worker (the pinned file, the thumbnails: N1), where only the newest ask opens (clips_read)
                let (ring, gen) = (id.to_string(), self.presses.ring);
                self.clips.asked = Some(ring.clone());
                self.bookmarks.asked = None; // (a sub folder still being read can't replace it)
                spawn_job("clipboard ring", move || {
                    let read = clipboard::ring::read();
                    send(CoreMsg::Clips { ring, gen, at, read });
                });
            }
            None => {}
        }
    }

    // Clipboard history's ring read: shown in place of the ring at `at` if it's still the one asked for and the press
    // still holds the ring it was asked in, else dropped
    pub(super) fn clips_read(&mut self, app: &mut App, ring: String, gen: u64, at: (f32, f32), read: Result<clipboard::ring::Read, clipboard::ring::Miss>) {
        if self.clips.asked.as_deref() != Some(ring.as_str()) || self.presses.ring != gen || !self.holds_ring() {
            return;
        }
        self.clips.asked = None;
        match read {
            Ok(read) => {
                let settings = self.settings_of(self.ring_press.as_ref());
                let cmd = self.clips.build(&settings, &ring, read);
                self.bookmarks_show(app, cmd, Some(at), false);
            }
            Err(miss) => app.hud(miss.text(), 2500),
        }
    }

    // A Clipboard history step's copies (CoreMsg::ClipRing): their ring at the cursor for clicking with the step's press,
    // as bookmarks_opened's
    pub(super) fn clips_opened(&mut self, app: &mut App, pill: &str, press: Press, read: clipboard::ring::Read) {
        if self.presses.session.as_ref().is_some_and(|s| s.id > press.id) {
            return;
        }
        let gen = self.ring_shown(press);
        let settings = self.settings_of(self.ring_press.as_ref());
        let cmd = self.clips.build(&settings, &clipboard::ring::pill_ring(pill), read);
        app.command(cmd);
        app.command(json!({"cmd": "release", "code": 0, "keep": true}));
        self.presses.tap_ring = Some(gen);
    }

    // A press whose pill shows the clipboard panel, from its start (its hotkey; start_run: a tap, a ring's pick): till the
    // panel shows, an Esc (ClipEsc), a click outside or another window in front calls the open off (clip_panel_opened)
    pub(super) fn clip_arm(&mut self, spec: &Value, press: PressId) {
        if !clipboard::ring::opens_panel(spec) || self.clip_wait.as_ref().is_some_and(|w| w.press == press) {
            return;
        }
        self.clip_wait = Some(pure::ClipWait { press, front: press_target(), cancelled: false, run: None });
        clip_opening(true);
    }

    // Its pill's run starts (spawn_run): a window the user brought to the front while it copied calls it off
    pub(super) fn clip_run(&mut self, press: PressId, run: RunId) {
        let Some(w) = self.clip_wait.as_mut().filter(|w| w.press == press) else { return };
        pure::clip_run_started(w, run, press_target());
        if w.cancelled {
            clip_opening(false);
        }
    }

    // The press's panel won't be asked for (its copy failed, its run didn't start): an Esc is the app's again
    pub(super) fn clip_disarm(&mut self, press: PressId) {
        if self.clip_wait.take_if(|w| w.press == press).is_some() {
            clip_opening(false);
        }
    }

    // A Clipboard history step showing the panel (CoreMsg::ClipPanel): it opens, the press's window the one to go back to,
    // unless a newer press began or it was called off before it showed (clip_arm)
    pub(super) fn clip_panel_opened(&mut self, app: &mut App, press: Press) {
        let wait = self.clip_wait.take_if(|w| w.press == press.id);
        if !pure::clip_opens(wait.as_ref()) || self.presses.session.as_ref().is_some_and(|s| s.id > press.id) {
            if wait.is_some() {
                clip_opening(false);
            }
            return;
        }
        app.open_clip(press.target);
    }

    // Clipboard history's Search field (UiEvent::BookmarkSearch by its ring's id): the copies are in memory, so nothing
    // is read. Typed in: the field and the matches in place (nav "swap"); Enter: the first match is pasted and the ring
    // goes; Escape: the ring goes.
    pub(super) fn clips_search(&mut self, app: &mut App, ring: &str, typed: Typed) {
        match typed {
            Typed::Open => self.clips.search_open(ring),
            Typed::Text(text) => {
                let settings = self.settings_of(self.ring_press.as_ref());
                if let Some(mut cmd) = self.clips.typed(&settings, ring, &text) {
                    cmd["nav"] = "swap".into();
                    app.command(cmd);
                }
            }
            Typed::Enter(text) => {
                if let Some(copy) = self.clips.enter(ring, &text) {
                    clip_paste(copy, self.ring_press.as_ref().map_or(0, |p| p.target));
                    self.bookmarks_go_away(app);
                }
            }
            Typed::Esc => self.bookmarks_go_away(app),
        }
    }

    // A right click on a pill of clipboard history's ring (UiEvent::ClipPin): its copy pinned or unpinned, the ring
    // redrawn in place (nav "swap"); a 26th pin or a copy gone: the status pill says so
    pub(super) fn clip_pin(&mut self, app: &mut App, id: &str) {
        let settings = self.settings_of(self.ring_press.as_ref());
        match self.clips.pin(&settings, id) {
            Ok(Some(mut cmd)) => {
                cmd["nav"] = "swap".into();
                app.command(cmd);
            }
            Ok(None) => {}
            Err(why) => app.hud(why, 2000),
        }
    }
}

// A copy goes on the clipboard and into the press's window on a worker (clipboard::ring::paste); never logged (N3). The
// clipboard panel's pick too (clip_panel.rs)
pub(crate) fn clip_paste(copy: u64, target: isize) {
    spawn_job("clipboard paste", move || {
        if let Err(e) = clipboard::ring::paste(copy, target) {
            send(CoreMsg::Hud { text: e, ms: 2500 });
        }
    });
}

// A bookmark opens on a worker in the browser and profile it came from (bookmarks::ring::open); never logged (N3)
fn bookmark_open(src: bookmarks::Source, url: String) {
    spawn_job("bookmark", move || {
        if let Err(e) = bookmarks::ring::open(&src, &url) {
            send(CoreMsg::Hud { text: format!("Open: {e}"), ms: 2500 });
        }
    });
}

// Late text whose ring is the one on screen: that ring's pills for the text, drawn in place of those for the press it
// opened with (App show_ring's "swap"), when they differ
fn late_swap(settings: &Value, ring_id: &str, shown: &Press, text: &Press) -> Option<Value> {
    let ring = rings::find_ring(settings, ring_id)?;
    let items = rings::ring_items(settings, ring, text);
    if items == rings::ring_items(settings, ring, shown) {
        return None;
    }
    let mut cmd = rings::ring_command(settings, ring, items);
    cmd["nav"] = "swap".into();
    Some(cmd)
}

// Settings' keyProbe: whether another program holds this hotkey (RegisterHotKey refuses it: an app's global shortcut,
// Explorer's Win + E). Ours is let go at once; Rondell registers none of its own (its hotkeys live in the hook). A key by
// scan code alone (the recorder's symbol keys) is probed as the vk it has on this layout. A key RegisterHotKey can't name
// (a wheel, a vk with a scan code, a numpad key sharing its vk with another) or refuses for another reason counts as free.
pub fn key_held(hk: &str) -> bool {
    const PROBE: i32 = 0xBFF0;
    key_taken(hk, |mods, vk| unsafe {
        let asked = RegisterHotKey(None, PROBE, mods, vk);
        if asked.is_ok() {
            let _ = UnregisterHotKey(None, PROBE);
        }
        asked
    })
}

// key_held's answer from `register` (a test's stands in: a real hotkey is machine-wide while it's held)
fn key_taken(hk: &str, register: impl Fn(HOT_KEY_MODIFIERS, u32) -> windows::core::Result<()>) -> bool {
    let Ok(h) = keys::parse_hotkey(hk) else { return false };
    let Trigger::Key(k) = h.trigger else { return false };
    let vk = match (k.vk, k.sc) {
        (0, sc) => unsafe { MapVirtualKeyW(sc as u32, MAPVK_VSC_TO_VK_EX) },
        (vk, 0) => vk as u32,
        _ => return false,
    };
    if vk == 0 || (k.ext.is_some() && hk.to_ascii_lowercase().contains("numpad")) {
        return false;
    }
    let mut mods = MOD_NOREPEAT;
    for (side, m) in [(h.mods.ctrl, MOD_CONTROL), (h.mods.alt, MOD_ALT), (h.mods.shift, MOD_SHIFT), (h.mods.win, MOD_WIN)] {
        if side != Side::No {
            mods |= m;
        }
    }
    register(mods, vk).is_err_and(|e| e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The welcome practice hears of a hold (practice_held, once the hold time is up) only while the press still holds its
    // ring: a quick tap (released), a lost hold, a scroll or another ring is none
    #[test]
    fn a_hold_is_a_held_ring_past_the_hold_time() {
        let held = || Session {
            id: 1,
            trigger: "!0".into(),
            practice: true,
            hold: Some("nothing".into()),
            said: false,
            started: Instant::now(),
            up: None,
            held: true,
            lost: false,
            late: None,
            stage: Stage::Holding { tap: None, ring: 3 },
            press: None,
            dismissed: false,
            opened: true,
        };
        assert!(held().holds(3));
        assert!(!held().holds(4), "another ring");
        let tapped = Session { held: false, stage: Stage::Done, ..held() };
        assert!(!tapped.holds(3), "released before the hold time: a tap");
        assert!(!Session { lost: true, ..held() }.holds(3));
        assert!(!Session { dismissed: true, ..held() }.holds(3), "the wheel closed it");
    }

    // A held Global key whose rules give no ring (every match left out of the shared keys) keeps the wheel until the
    // release, as a ring's press does; a released or given-up one is over
    #[test]
    fn a_press_with_no_ring_keeps_the_wheel() {
        let copying = Session {
            id: 1,
            trigger: "!0".into(),
            practice: false,
            hold: None,
            said: false,
            started: Instant::now(),
            up: None,
            held: true,
            lost: false,
            late: None,
            stage: Stage::Copying,
            press: None,
            dismissed: false,
            opened: false,
        };
        let mut s = Session { ..copying };
        s.no_ring();
        assert!(matches!(s.stage, Stage::WaitScroll) && s.waits(), "held: the wheel is the volume's");
        assert!(!s.holds(0), "no ring of its own");
        let mut s = Session { stage: Stage::WaitLate, ..s };
        s.no_ring();
        assert!(s.waits(), "no late text either: still held for the wheel");
        let mut released = Session { held: false, stage: Stage::Copying, ..s };
        released.no_ring();
        assert!(matches!(released.stage, Stage::Done) && !released.waits(), "released: done");
        let mut lost = Session { lost: true, stage: Stage::Copying, held: true, ..released };
        lost.no_ring();
        assert!(matches!(lost.stage, Stage::Done), "given up: done");
    }

    // A practice press's hold is said once (practiceRing): by the timer (practice_held) or by a release past the hold time
    // that came first (release), never both
    #[test]
    fn a_practice_hold_is_said_once() {
        let mut s = Session {
            id: 1,
            trigger: "!0".into(),
            practice: true,
            hold: Some("nothing".into()),
            said: false,
            started: Instant::now(),
            up: None,
            held: true,
            lost: false,
            late: None,
            stage: Stage::Holding { tap: None, ring: 3 },
            press: None,
            dismissed: false,
            opened: true,
        };
        // the timer first, then the release
        let holds = s.holds(3);
        assert_eq!(s.say_hold(holds).as_deref(), Some("nothing"));
        assert_eq!(s.say_hold(true), None, "the release after it: said already");
        // the release first (held gone, stage Done), then the timer
        s.hold = Some("nothing".into());
        (s.held, s.stage) = (false, Stage::Done);
        assert_eq!(s.say_hold(true).as_deref(), Some("nothing"));
        let holds = s.holds(3);
        assert_eq!(s.say_hold(holds), None, "the timer after it");
        // a tap: the release says none, and the timer finds no hold
        s.hold = Some("nothing".into());
        assert_eq!(s.say_hold(false), None);
        let holds = s.holds(3);
        assert_eq!(s.say_hold(holds), None);
        // not a practice press: nothing to say
        s.hold = None;
        assert_eq!(s.say_hold(true), None);
    }

    // The release (released) says a hold on its own ring past the hold time, and a tap only where it leaves the ring open
    // (no tap pill), once a press; late text's ring (arm_hold) is the one said while unsaid, and arms nothing once said
    #[test]
    fn a_release_says_a_hold_and_a_tap_that_opens_the_ring() {
        let released = |ago: u64| Session {
            id: 1,
            trigger: "!0".into(),
            practice: true,
            hold: Some("nothing".into()),
            said: false,
            started: Instant::now() - Duration::from_millis(ago),
            up: None,
            held: false,
            lost: false,
            late: None,
            stage: Stage::Done,
            press: None,
            dismissed: false,
            opened: true,
        };
        let hold = Duration::from_millis(450);
        assert_eq!(released(0).released(true, false, hold), (true, None), "a tap that runs a tap pill");
        assert_eq!(released(0).released(false, true, hold), (true, None), "a tap, another ring on screen");
        let mut s = released(0);
        assert_eq!(s.released(true, true, hold), (true, Some("nothing".into())), "a tap that leaves the ring open");
        let holds = s.holds(3);
        assert_eq!((holds, s.say_hold(holds)), (false, None), "the hold's timer after it says nothing more");
        assert_eq!(released(1000).released(false, true, hold), (false, None), "another ring");
        let mut s = released(1000);
        assert_eq!(s.released(true, false, hold), (false, Some("nothing".into())));
        s.arm_hold(Some("text"));
        assert_eq!(s.say_hold(true), None, "said: late text's ring isn't said again");
        let mut s = released(1000);
        s.arm_hold(Some("text"));
        assert_eq!(s.released(true, false, hold), (false, Some("text".into())), "unsaid: the ring on screen now");
        // The hook's up time decides, not when the UI thread got to it: up 900 ms after the down at a 1000 ms hold
        // time is a tap though it's handled 1100 ms after
        let mut s = released(1100);
        s.up = Some(s.started + Duration::from_millis(900));
        assert!(s.released(true, false, Duration::from_millis(1000)).0);
        s.up = Some(s.started + Duration::from_millis(1000));
        assert!(!s.released(true, false, Duration::from_millis(1000)).0, "at the hold time: a hold");
        // A sub ring opened after the hook saw the key come up (UI lag) still makes the release a hold
        let mut s = released(100);
        s.up = Some(Instant::now() - Duration::from_millis(15));
        s.no_tap(Duration::from_millis(1000));
        assert!(!s.released(true, false, Duration::from_millis(1000)).0);
    }

    // Only a release near the hold time is logged when it runs no tap pill (a quick tap or a long hold is plain)
    #[test]
    fn near_the_hold_time_is_logged() {
        let ms = Duration::from_millis;
        assert!(near_hold(ms(880), ms(1000)) && near_hold(ms(1100), ms(1000)) && near_hold(ms(1000), ms(1000)));
        assert!(!near_hold(ms(40), ms(1000)) && !near_hold(ms(1500), ms(1000)) && !near_hold(ms(700), ms(1000)));
    }

    #[test]
    fn table_from_settings() {
        let settings = json!({
            "hotkeys": ["!0", "$!0", "^F8", "a & b", 5],
            "rings": [{"pills": [
                {"id": "p1", "hotkey": "$!O"},
                {"id": "p2", "hotkey": "!o"},
                {"id": "p3", "hotkey": "~^f8"},
                {"id": "p4", "hotkey": ""},
                {"id": "p5", "hotkey": "F8 up"},
            ]}],
        });
        let (t, bad) = build(&settings);
        assert_eq!(t.triggers.iter().map(|(n, _, _)| n.as_str()).collect::<Vec<_>>(), ["!0", "^F8", "5"]);
        assert_eq!(t.pills.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["p1"]);
        // "!o" is p1's "$!O", "~^f8" a ring hotkey's
        assert_eq!(bad, "a & b, !o (taken), ~^f8 (taken), F8 up");
        // the brightness key: none unless set (off, the default)
        assert!(t.bright.is_empty());
        assert_eq!(build(&json!({"media": {"brightnessWheel": "shift"}})).0.bright, [keys::VK_LSHIFT, keys::VK_RSHIFT]);
        assert_eq!(build(&json!({"media": {"brightnessWheel": "alt"}})).0.bright, [keys::VK_LMENU, keys::VK_RMENU]);
        assert!(build(&json!({"media": {"brightnessWheel": "off"}})).0.bright.is_empty());
    }

    // A library pill's key is in the table, after the rings' pills' (a key one of them has is taken), and needs no ring on;
    // its abbreviation isn't (N110: only an on ring's pills')
    #[test]
    fn a_library_pills_key_works_with_no_ring() {
        let settings = json!({
            "hotkeys": ["!0"],
            "rings": [{"id": "off", "off": true, "pills": [{"id": "gone", "hotkey": "F9"}]}, {"id": "on", "pills": [{"id": "p1", "hotkey": "F7"}]}],
            "library": {"pills": [
                {"id": "l1", "hotkey": "F8", "abbrev": ";lib"},
                {"id": "l2", "hotkey": "F7"},
                {"id": "l3", "hotkey": "!0"},
                {"id": "l4", "hotkey": "F9"},
                {"id": "l5", "gesture": {"points": [[0, 0], [9, 9]]}},
            ], "rings": [{"id": "lr", "pills": [{"id": "l6", "hotkey": "F10"}]}]},
        });
        let (t, bad) = build(&settings);
        assert_eq!(t.pills.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["p1", "l1", "l4"]);
        assert_eq!(bad, "F7 (taken), !0 (taken)");
        assert!(t.abbrevs.is_empty());
    }

    #[test]
    fn rings_own_hotkeys_come_after_the_global_ones_and_before_pills() {
        let settings = json!({
            "hotkeys": ["!0"],
            "rings": [
                {"id": "text", "hotkeys": ["$^F9", "!0", "^f9", "", "a & b"], "pills": [{"id": "p1", "hotkey": "^F9"}, {"id": "p2", "hotkey": "F7"}]},
                {"id": "links", "hotkeys": ["^F9", "F7", 6]},
                {"hotkeys": ["F6"]},
                {"id": "old"},
            ],
        });
        let (t, bad) = build(&settings);
        let triggers: Vec<(&str, Option<&str>)> = t.triggers.iter().map(|(n, r, _)| (n.as_str(), r.as_deref())).collect();
        assert_eq!(triggers, [("!0", None), ("^F9", Some("text")), ("F7", Some("links")), ("6", Some("links"))]);
        // Its own list's second ^f9 is just skipped; a key the global list, another ring or a ring before a pill has is
        // taken; a ring without an id has none
        assert!(t.pills.is_empty());
        assert_eq!(bad, "!0 (taken), a & b, ^F9 (taken), ^F9 (taken), F7 (taken)");
    }

    #[test]
    fn an_off_rings_keys_and_its_pills_are_free() {
        let settings = json!({"rings": [
            {"id": "a", "off": true, "hotkeys": ["^F9"], "pills": [{"id": "p1", "hotkey": "F7"}]},
            {"id": "b", "hotkeys": ["^F9"], "pills": [{"id": "p2", "hotkey": "F7"}]},
        ]});
        let (t, bad) = build(&settings);
        let triggers: Vec<(&str, Option<&str>)> = t.triggers.iter().map(|(n, r, _)| (n.as_str(), r.as_deref())).collect();
        assert_eq!(triggers, [("^F9", Some("b"))]);
        assert_eq!(t.pills.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["p2"]);
        assert_eq!(bad, "", "nothing taken by the off ring");
    }

    // Abbreviations come from rings that are on, valid and trimmed (pure::abbrev_ok), in table order. What was typed stays
    // through a modifier alone and goes with a swallowed key (N110)
    #[test]
    fn abbreviations_of_rings_that_are_on_and_what_clears_the_typed_text() {
        let settings = json!({"rings": [
            {"id": "a", "off": true, "pills": [{"id": "p0", "abbrev": ";off"}]},
            {"id": "b", "pills": [{"id": "p1", "abbrev": " ;addr "}, {"id": "p2", "abbrev": "x"}, {"id": "p3", "abbrev": ";a b"}, {"id": "p4", "abbrev": ";sig"}]},
        ]});
        let t = build(&settings).0;
        assert_eq!(t.abbrevs, [("p1".to_string(), ";addr".to_string()), ("p4".to_string(), ";sig".to_string())]);
        assert!(build(&json!({"rings": [{"pills": [{"id": "p", "hotkey": "F7"}]}]})).0.abbrevs.is_empty());
        let mut s = State { table: t, typed: pure::Typed::new(5), ..State::default() };
        let addr = |s: &State| s.typed.ends_with(&s.table.abbrevs).map(|(p, n)| (p.to_string(), n));
        ";add".chars().for_each(|c| s.typed.push(c));
        s.typed_key(keys::VK_LSHIFT, 0, 0, &mut Outcome::default());
        s.typed.push('r');
        assert_eq!(addr(&s), Some(("p1".to_string(), 5)), "a modifier alone keeps it");
        s.typed.push('x');
        let mut swallowed = Outcome { swallow: true, ..Outcome::default() };
        s.typed_key(0x41, 0, 0, &mut swallowed);
        "dr".chars().for_each(|c| s.typed.push(c));
        assert_eq!(addr(&s), None, "a swallowed key cleared it");
        assert!(swallowed.events.is_empty());
        s.typed.clear();
        ";ad".chars().for_each(|c| s.typed.push(c));
        s.typed_seq = INPUT_SEQ.load(Ordering::Relaxed).wrapping_sub(2);
        s.typed_key(keys::VK_LSHIFT, 0, 0, &mut Outcome::default());
        "dr".chars().for_each(|c| s.typed.push(c));
        assert_eq!(addr(&s), None, "a key it never saw (the state was busy) cleared it");
    }

    // A launch names one ring that isn't off, or one pill of those rings by its label; none or several is nothing
    #[test]
    fn a_launch_names_exactly_one_ring_or_pill_of_rings_that_are_on() {
        let s = json!({"rings": [
            {"id": "text", "name": "Writing", "pills": [{"id": "fix", "label": "Fix"}, {"id": "tr", "label": "Translate"}]},
            {"id": "old", "name": "Old", "off": true, "pills": [{"id": "fix2", "label": "Fix"}, {"id": "gone", "label": "Gone"}]},
            {"id": "w2", "name": " writing ", "pills": [{"id": "sum", "label": "Sum"}, {"id": "sum2", "label": "sum"}, {"id": "nolabel"}]},
            {"id": "files", "name": "Files", "pills": []},
        ]});
        let t = |l: pure::Launch| launch_target(&s, &l);
        let (ring, pill) = (|n: &str| pure::Launch::Ring(n.into()), |n: &str| pure::Launch::Pill(n.into()));
        assert!(t(ring(" FILES")) == Some(gesture::Target::Ring("files".into())));
        assert!(t(pure::Launch::Link("files".into())) == Some(gesture::Target::Ring("files".into())), "a link names a ring");
        assert!(t(pill("translate")) == Some(gesture::Target::Pill("tr".into())));
        assert!(t(pill("Fix")) == Some(gesture::Target::Pill("fix".into())), "an off ring's pill doesn't count");
        for l in [ring("Writing"), ring("Old"), ring("Nope"), pill("Sum"), pill("Gone"), pill("")] {
            assert!(t(l.clone()).is_none(), "{l:?}");
        }
    }

    // excludedApps: every hotkey passes to those apps; a ring's notApps: only that ring's own. No list, no lookup.
    // fullScreenAside is on unless false (off here: the test can't pick what's in front)
    #[test]
    fn hotkeys_pass_to_apps_rondell_stays_out_of() {
        assert!(build(&json!({})).0.full_screen_aside && build(&json!({"fullScreenAside": "no"})).0.full_screen_aside);
        let settings = json!({
            "fullScreenAside": false,
            "excludedApps": ["Steam", ""],
            "rings": [{"id": "text", "notApps": ["game.exe"]}, {"id": "files", "notApps": [" "]}, {"notApps": ["x"]}],
        });
        let (t, _) = build(&settings);
        assert_eq!(t.not_in.keys().collect::<Vec<_>>(), ["text"]);
        let app = |exe: &'static str| move || exe.to_string();
        assert!(stays_out(&t, None, app("steam.exe")) && stays_out(&t, Some("files"), app("steam.exe")));
        assert!(stays_out(&t, Some("text"), app("game.exe")) && !stays_out(&t, None, app("game.exe")) && !stays_out(&t, Some("files"), app("game.exe")));
        assert!(!stays_out(&t, None, app("")), "an unknown app is in no list");
        let (t, _) = build(&json!({"fullScreenAside": false, "excludedApps": [" "], "rings": [{"id": "text"}]}));
        assert!(t.excluded.is_none() && t.not_in.is_empty());
        assert!(!stays_out(&t, Some("text"), || unreachable!("nothing to check against")));
    }

    // A ring's own hotkey passes (isn't swallowed) in an app none of its rules is for; the global keys and a ring without
    // rules, or with a rule for any app, are unaffected
    #[test]
    fn an_own_hotkey_passes_where_its_rules_cant_match() {
        let settings = json!({
            "fullScreenAside": false, "hotkeys": ["!0"],
            "rules": [{"when": "nothing", "apps": ["krita"], "ring": "krita"}, {"when": "text", "ring": "text"}, {"when": "nothing", "ring": "nothing"}],
            "rings": [{"id": "krita", "hotkeys": ["PenButton"], "shared": false}, {"id": "text", "hotkeys": ["!1"]}, {"id": "loose", "hotkeys": ["!2"]}],
        });
        let (t, _) = build(&settings);
        assert_eq!(t.own_apps.keys().collect::<Vec<_>>(), ["krita"]);
        let app = |exe: &'static str| move || exe.to_string();
        assert!(!stays_out(&t, Some("krita"), app("krita.exe")), "in krita its key works");
        assert!(stays_out(&t, Some("krita"), app("notepad.exe")) && stays_out(&t, Some("krita"), app("")), "elsewhere it passes to the app");
        assert!(!stays_out(&t, None, app("notepad.exe")), "the global keys don't care");
        assert!(!stays_out(&t, Some("text"), || unreachable!("a rule for any app")) && !stays_out(&t, Some("loose"), || unreachable!("no rules")));
    }

    // One own key on two rings whose rules' apps are apart: both are registered and the app in front picks the ring; in
    // neither app the key passes. Overlapping apps, or a ring for any app: the later one's is "(taken)"
    #[test]
    fn rings_share_an_own_key_for_apps_apart() {
        let settings = json!({
            "fullScreenAside": false,
            "rules": [{"when": "nothing", "apps": ["krita"], "ring": "a"}, {"when": "nothing", "apps": ["photoshop"], "ring": "b"},
                      {"when": "text", "apps": ["krita"], "ring": "c"}],
            "rings": [{"id": "a", "hotkeys": ["!1"]}, {"id": "b", "hotkeys": ["!1"]}, {"id": "c", "hotkeys": ["!1"]}],
        });
        let (t, bad) = build(&settings);
        assert_eq!(t.triggers.iter().map(|(_, r, _)| r.as_deref().unwrap_or("")).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(bad, "!1 (taken)", "c's krita is a's too");
        let alt1 = keys::parse_hotkey("!1").unwrap();
        let hit = |exe: &'static str, held: Option<&str>| {
            let (bound, t) = trigger_hit(&t, |hk| hk.same(&alt1), held, || exe.to_string());
            (bound, t.and_then(|(_, r, _)| r.clone()))
        };
        assert_eq!(hit("krita.exe", None), (true, Some("a".into())));
        assert_eq!(hit("photoshop.exe", None), (true, Some("b".into())));
        assert_eq!(hit("notepad.exe", None), (true, None), "in neither app: the key passes");
        assert_eq!(hit("notepad.exe", Some("!1")), (true, Some("a".into())), "a press already held goes on");
        assert!(!trigger_hit(&t, |_| false, None, || unreachable!()).0, "not this key");
    }

    #[test]
    fn late_text_redraws_the_same_ring_when_its_pills_change() {
        let settings = json!({"rings": [{"id": "text", "pills": [
            {"id": "a", "slot": "left", "steps": [{"type": "ai", "files": true}]},
            {"id": "link", "slot": "right", "showIf": {"test": "link"}, "steps": []},
        ]}]});
        let press = |sel: &str, files: &[&str]| {
            let mut p = Press::empty(1);
            p.selection = sel.into();
            p.files = files.iter().map(Into::into).collect();
            p
        };
        let nothing = press("", &[]);
        // A link shows the link pill: the ring is drawn again in place, its pills for the text
        let cmd = late_swap(&settings, "text", &nothing, &press("https://example.com", &[])).unwrap();
        assert_eq!((cmd["cmd"].as_str(), cmd["nav"].as_str(), cmd["ring"].as_str()), (Some("ring"), Some("swap"), Some("text")));
        assert_eq!(cmd["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect::<Vec<_>>(), ["link", "a"]);
        // Text that shows the same pills: nothing to redraw; files change the pills' items
        assert!(late_swap(&settings, "text", &nothing, &press("hello", &[])).is_none());
        assert!(late_swap(&settings, "text", &nothing, &press("", &["C:\\f.png"])).is_some());
        // The ring gone meanwhile: nothing
        assert!(late_swap(&settings, "gone", &nothing, &press("https://example.com", &[])).is_none());
    }

    // A pill's hotkey held down: one PillHotkey for the press, none for its repeats (a press again closes its bar), all
    // of them swallowed
    #[test]
    fn pill_hotkey_repeats_are_the_same_press() {
        let settings = json!({"fullScreenAside": false, "rings": [{"pills": [{"id": "p1", "hotkey": "F19"}]}]}); // whatever is in front
        let mut s = State { table: build(&settings).0, ..State::default() };
        let f19 = Input::Key { vk: 0x82, sc: 0, ext: false };
        let pressed = |o: &Outcome| o.events.iter().filter(|e| matches!(e, HookEvent::PillHotkey { pill } if pill == "p1")).count();
        let first = s.key_down(f19, false);
        assert_eq!((pressed(&first), first.swallow), (1, true));
        let again = s.key_down(f19, true);
        assert_eq!((pressed(&again), again.swallow), (0, true));
    }

    // Pen keys from raw input (pen_key): pen button 2 is a trigger, held as its own key, with Windows' clicks from it
    // swallowed (while held, then the late one) but never a tip's tap; a passed one (~PenEraser) takes no click; while
    // Settings records a hotkey a pen key opens nothing but its clicks are still taken
    #[test]
    fn pen_keys_from_raw_input_are_triggers_and_take_their_clicks() {
        let settings = json!({"fullScreenAside": false, "hotkeys": ["PenButton2"], "rings": [{"pills": [{"id": "p1", "hotkey": "~PenEraser"}]}]});
        let mut s = State { table: build(&settings).0, ..State::default() };
        let down = s.pen_key(pure::PEN_BUTTON2, true, false, false, 0, 1000);
        assert!(down.swallow && matches!(down.events.as_slice(), [HookEvent::TriggerDown { trigger, .. }] if trigger == "PenButton2"));
        assert_eq!(s.hold.as_ref().map(|h| h.vk), Some(pure::PEN_BUTTON2));
        assert!(s.pen_clicks.click(1100), "Windows' contact click while it's held");
        assert!(s.pen_key(pure::PEN_BUTTON2, false, false, false, 0, 1200).swallow, "its up pairs with its down (N19)");
        assert!(s.pen_clicks.click(1450) && !s.pen_clicks.click(1460), "the late click, once");
        s.pen_key(pure::PEN_BUTTON2, true, false, false, 0, 2000);
        s.pen_key(pure::PEN_BUTTON2, false, false, false, 0, 2100);
        s.pen_clicks.tip_down();
        assert!(!s.pen_clicks.click(2200), "a tip down first: the click is its tap");
        let passed = s.pen_key(pure::PEN_ERASER, true, false, false, 0, 3000);
        assert!(!passed.swallow && matches!(passed.events.as_slice(), [HookEvent::PillHotkey { pill }] if pill == "p1"));
        assert!(!s.pen_clicks.click(3100), "a passed press keeps Windows' click");
        s.pen_key(pure::PEN_ERASER, false, false, false, 0, 3200);
        let caught = s.pen_key(pure::PEN_BUTTON2, true, false, true, 0, 4000);
        assert!(caught.events.is_empty() && s.pen_clicks.click(4100), "recording: no trigger, the click still taken");
        let recording = s.pen_key(pure::PEN_BUTTON, true, false, false, RECORD, 5000);
        assert!(!recording.swallow && recording.events.is_empty(), "Record and replay records: no hotkeys");
    }

    // In raw_in_charge's place: whether one of our windows has the keyboard
    thread_local! {
        static OURS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    }

    pub fn raw_in_charge() -> bool {
        OURS.get()
    }

    // A button event through the mouse hook (4: the middle one, 5 and 6: the side ones); true: swallowed
    fn hook_button(button: u16, up: bool) -> bool {
        let msg = match (button, up) {
            (4, false) => WM_MBUTTONDOWN,
            (4, true) => WM_MBUTTONUP,
            (_, false) => WM_XBUTTONDOWN,
            (_, true) => WM_XBUTTONUP,
        };
        let m = MSLLHOOKSTRUCT { mouseData: (button as u32 - 4) << 16, ..Default::default() };
        unsafe { mouse_proc(HC_ACTION as i32, WPARAM(msg as usize), LPARAM(&m as *const _ as isize)) }.0 == 1
    }

    // Settings records a hotkey: a side button is the recorder's, a hotkey or not, and its up goes with its down even when
    // the recording ended, the window closed or another program came to the front in between. An up whose down passed
    // passes, also when a recording began in between. Nobody records, another program is in front, or it's the middle
    // button: the press is what it always was.
    #[test]
    fn side_buttons_are_the_recorders_only_while_it_records() {
        let _one = held_tests(); // (a down counts in INPUT_SEQ)
        let (down, up) = (|b| hook_button(b, false), |b| hook_button(b, true));
        let held = || STATE.with(|s| s.borrow().hold.as_ref().map(|h| h.trigger.clone()));
        let table = |hotkeys: Value| {
            let t = build(&json!({"fullScreenAside": false, "hotkeys": hotkeys})).0;
            STATE.with(|s| s.borrow_mut().table = t);
        };
        for b in [5, 6] {
            assert!(!down(b) && !up(b), "nobody records: Back and Forward stay the app's");
            PEN_CATCH.store(7, Ordering::Release);
            assert!(down(b) && up(b), "recording: neither the page nor the app gets it");
            assert!(!up(b), "one up for one down");
            assert!(down(b));
            PEN_CATCH.store(0, Ordering::Release);
            assert!(up(b), "the recording ended, or its window closed, while it was held");
            assert!(!down(b) && !up(b), "and the next press is the app's");

            assert!(!down(b));
            PEN_CATCH.store(7, Ordering::Release);
            assert!(!up(b), "held as the recording began: the app has its down, so it gets its up");
            assert!(down(b));
            OURS.set(false);
            assert!(up(b), "another program came to the front while it was held");
            assert!(!down(b) && !up(b), "a press there is that program's");
            OURS.set(true);

            PHYS[b as usize].store(true, Ordering::Relaxed);
            assert!(down(b) && up(b), "an up that went unseen before it: this one's still goes with its down");
            PEN_CATCH.store(0, Ordering::Release);
        }
        PEN_CATCH.store(7, Ordering::Release);
        assert!(!down(4) && !up(4), "the middle button isn't offered");
        table(json!(["XButton1"]));
        assert!(down(5) && held().is_none() && up(5), "a hotkey already: recorded again, and it opens no ring");
        PEN_CATCH.store(0, Ordering::Release);
        assert!(down(5) && held().as_deref() == Some("XButton1"), "else it's the hotkey");
        PEN_CATCH.store(7, Ordering::Release);
        assert!(up(5), "held as a recording began: its up is swallowed as its down was");
        PEN_CATCH.store(0, Ordering::Release);
        table(json!([]));
        assert!(!down(5) && !up(5));
    }

    // A touch hold hotkey holds its own key (mouse_proc names a finger's right button so only while one is bound), as a
    // pen button does from raw input: swallowed, a TriggerDown, its up swallowed with it (N19); the right button stays
    // the right button's
    #[test]
    fn pen_button_and_touch_hold_are_triggers() {
        let settings = json!({"fullScreenAside": false, "hotkeys": ["PenButton"], "rings": [{"pills": [{"id": "p1", "hotkey": "TouchHold"}]}]});
        let mut s = State { table: build(&settings).0, ..State::default() };
        let (pen, touch) = (Input::Key { vk: pure::PEN_BUTTON, sc: 0, ext: false }, Input::Key { vk: pure::TOUCH_HOLD, sc: 0, ext: false });
        assert!(s.bound(pen) && s.bound(touch) && !s.bound(Input::Key { vk: 2, sc: 0, ext: false }));
        let down = s.key_down(pen, false);
        pure::swallow_down(&mut s.swallowed, pure::PEN_BUTTON, down.swallow, false);
        assert!(down.swallow && matches!(down.events.as_slice(), [HookEvent::TriggerDown { trigger, .. }] if trigger == "PenButton"));
        assert_eq!(s.hold.as_ref().map(|h| h.vk), Some(pure::PEN_BUTTON));
        assert!(s.key_up(pure::PEN_BUTTON).swallow);
        let tap = s.key_down(touch, false);
        assert!(tap.swallow && matches!(tap.events.as_slice(), [HookEvent::PillHotkey { pill }] if pill == "p1"));
        let (none, _) = build(&json!({"hotkeys": ["RButton"]}));
        assert!(!State { table: none, ..State::default() }.bound(pen), "unbound: mouse_proc keeps it the right button");
    }

    // A keyboard's vk 0x0E / 0x0F (injected) is no pen button or touch hold; a swallowed pen button whose up was lost
    // goes up at the blind resync after its hold was given up, else its next press would only repeat
    #[test]
    fn pointer_keys_are_only_the_pointers() {
        assert!(!key_event(pure::TOUCH_HOLD, 0, false, false, 0, false) && !PHYS[pure::TOUCH_HOLD as usize].load(Ordering::Relaxed));
        let pen = pure::PEN_BUTTON as usize;
        let mut s = State { resync_timer: 1, swallowed: vec![pure::PEN_BUTTON], ..State::default() };
        PHYS[pen].store(true, Ordering::Relaxed);
        s.timer(1);
        assert!(PHYS[pen].load(Ordering::Relaxed), "not blind: a swallowed key stays down");
        (s.resync_timer, s.resync_blind) = (1, true);
        s.timer(1);
        assert!(!PHYS[pen].load(Ordering::Relaxed));
    }

    #[test]
    fn keys_match() {
        let k = keys::Key { vk: keys::VK_MENU, sc: 0, ext: None };
        assert!(key_ok(&k, keys::VK_LMENU, 0x38, false) && key_ok(&k, keys::VK_RMENU, 0x138, true));
        let numpad_ins = keys::Key { vk: 0x2D, sc: 0, ext: Some(false) };
        assert!(key_ok(&numpad_ins, 0x2D, 0x52, false) && !key_ok(&numpad_ins, 0x2D, 0x152, true));
        let by_sc = keys::Key { vk: 0, sc: 0x29, ext: None };
        assert!(key_ok(&by_sc, 0xC0, 0x29, false) && !key_ok(&by_sc, 0xC0, 0x28, false));
    }

    #[test]
    fn key_probe() {
        // (vk: the one another program holds, in a stand-in for RegisterHotKey)
        let held = |hk: &str, vk: u32| {
            key_taken(hk, |mods, asked| {
                assert_eq!(mods, MOD_NOREPEAT | MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN, "{hk}");
                if asked == vk {
                    Err(ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult().into())
                } else {
                    Ok(())
                }
            })
        };
        let unasked = |hk: &str| key_taken(hk, |_, _| panic!("{hk} can't be named"));
        // a key someone registered is held, another is free; one RegisterHotKey can't name is free
        assert!(held("^!+#F23", 0x86) && !held("^!+#F24", 0x86));
        assert!(!unasked("^WheelUp") && !unasked("^!+#vk41sc01E") && !unasked("a & b"));
        // a symbol key by its scan code is probed as its vk on this layout
        let vk = unsafe { MapVirtualKeyW(0x27, MAPVK_VSC_TO_VK_EX) };
        assert!(held("^!+#sc027", vk) && !held("^!+#sc027", vk + 1));
        assert!(!unasked("PenButton") && !unasked("^!+#TouchHold"), "no RegisterHotKey for a pen button or touch hold");
        // Numpad Enter would be probed as Enter: free
        assert!(!unasked("^!+#NumpadEnter"));
        // Refused for another reason: free
        assert!(!key_taken("^!+#F23", |_, _| Err(windows::Win32::Foundation::E_FAIL.into())));
    }

    // A snippet's Ctrl+V was down when the user's next key went by (SendInput isn't atomic while a low-level hook runs):
    // Notepad got Ctrl+N. A key of the user's during one of our Sends is held back and comes after it, in order, as theirs
    // (REPLAY); our own keys, another program's and a replayed one pass, and nothing is held once the Sends are over.
    #[test]
    fn keys_typed_during_a_send_come_after_it() {
        let _one = held_tests();
        let hook = hook_key;
        let f24 = 0x87;
        send_begins();
        assert!(!hook(keys::VK_LCONTROL as u32, false, TAG, true), "the Send's Ctrl down passes");
        for extra in [0, REPLAY] {
            assert!(!hook(f24, false, extra, true) && !hook(f24, true, extra, true), "another program's or a replayed key passes");
        }
        assert!(hook(0x4E, false, 0, false) && hook(0x4E, true, 0, false), "the user's N waits");
        assert!(!hook(f24, false, REPLAY, true) && !hook(f24, true, REPLAY, true), "a replayed key still passes");
        send_begins();
        assert!(send_ends().is_empty(), "another Send is still under way");
        assert_eq!(send_ends(), [(0x4E, 0x31, false, false, 0), (0x4E, 0x31, false, true, 0)]);
        assert!(hook(0x45, false, 0, false), "typed while those are typed again: held too");
        assert_eq!(send_ends(), [(0x45, 0x31, false, false, 0)]);
        assert!(send_ends().is_empty());
        assert!(!hook(f24, false, 0, false) && !hook(f24, true, 0, false), "no Send: it passes");
        assert!(!PHYS[f24 as usize].load(Ordering::Relaxed));
    }

    // HELD_BACK is the process's: one test of it at a time, from nothing held (a failed one leaves it as it was)
    static HELD_TESTS: Mutex<()> = Mutex::new(());

    fn held_tests() -> std::sync::MutexGuard<'static, ()> {
        let one = HELD_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        *HELD_BACK.lock().unwrap_or_else(|e| e.into_inner()) = HeldBack { sends: 0, window: 0, last: 0, replays: false, keys: Vec::new(), downs: Vec::new() };
        one
    }

    // A key event through the keyboard hook; true: swallowed (F24 for the ones that pass: key_event sees them, and they
    // go down and up again)
    fn hook_key(vk: u32, up: bool, extra: usize, injected: bool) -> bool {
        let mut k = KBDLLHOOKSTRUCT { vkCode: vk, scanCode: 0x31, dwExtraInfo: extra, ..Default::default() };
        k.flags.0 |= if up { LLKHF_UP.0 } else { 0 } | if injected { LLKHF_INJECTED.0 } else { 0 };
        unsafe { keyboard_proc(HC_ACTION as i32, WPARAM(0), LPARAM(&k as *const _ as isize)) }.0 == 1
    }

    // `;sign` typed fast gave "nSIGTEXT": keys after a match landed before the snippet's text. From the match to its pill's
    // paste or end the user's keys wait (no input yet for the check before the erase) and are typed after it in order,
    // replayed and other programs' ones too, also one that comes as the window closes; Esc goes on at once; a key down
    // before has its up pass (N19); another window's end changes nothing.
    #[test]
    fn keys_typed_after_an_abbreviation_come_after_its_pill() {
        let _one = held_tests();
        let (n, e, s, f22, f24) = (0x4E, 0x45, 0x53, 0x85, 0x87);
        assert!(!hook_key(f22, false, 0, false), "down before the match: it passes");
        let hold = abbrev_holds();
        let seq = INPUT_SEQ.load(Ordering::Relaxed);
        assert!(hook_key(n, false, 0, false) && hook_key(n, true, 0, false), "the user's N waits");
        assert_eq!(INPUT_SEQ.load(Ordering::Relaxed), seq, "held: no input yet, so the erase still goes");
        assert!(!hook_key(f22, true, 0, false), "its up passes: its down did");
        assert!(!hook_key(VK_ESCAPE as u32, false, 0, false) && !hook_key(VK_ESCAPE as u32, true, 0, false), "Esc isn't held");
        assert!(hook_key(e, false, REPLAY, true) && hook_key(e, true, REPLAY, true), "a key typed again waits too");
        assert!(hook_key(s, false, 0, true) && hook_key(s, true, 0, true), "another program's untagged key (a remap, SendInput) waits too");
        assert!(!hook_key(VK_ESCAPE as u32, false, 0, true) && !hook_key(VK_ESCAPE as u32, true, 0, true), "its Esc isn't held");
        assert!(!hook_key(f24, false, TAG, true), "our own input (the erase, the paste) passes");
        assert!(!abbrev_closes(hold.wrapping_add(1)) && !abbrev_closes(0));
        assert!(send_ends().is_empty(), "still open");
        assert!(abbrev_closes(hold), "the paste went");
        assert!(hook_key(f24, false, 0, true) && hook_key(f24, true, 0, true), "another program's key before the replay begins: behind the held ones");
        let (down, up) = (|vk: u32| (vk as u16, 0x31, false, false, 0), |vk: u32| (vk as u16, 0x31, false, true, 0));
        assert_eq!(send_ends(), [down(n), up(n), down(e), up(e), down(s), up(s), down(f24), up(f24)]);
        assert!(send_ends().is_empty());
        assert!(!hook_key(f24, false, 0, false) && !hook_key(f24, true, 0, false), "closed: it passes");
    }

    // A sentence typed past ` ;sig ` came back scrambled: while the held keys were typed again, another program's keys
    // went ahead of them. Until the replay hands out none, every key but its own waits behind it; then all pass.
    #[test]
    fn keys_typed_while_held_ones_are_typed_again_wait_behind_them() {
        let _one = held_tests();
        let (n, e, s, f24) = (0x4E, 0x45, 0x53, 0x87);
        let hold = abbrev_holds();
        assert!(hook_key(n, false, 0, true) && hook_key(n, true, 0, true));
        assert!(abbrev_closes(hold));
        let (down, up) = (|vk: u32| (vk as u16, 0x31, false, false, 0), |vk: u32| (vk as u16, 0x31, false, true, 0));
        assert_eq!(send_ends(), [down(n), up(n)]);
        assert!(!hook_key(n, false, REPLAY, true) && !hook_key(n, true, REPLAY, true), "the replay itself passes");
        assert!(hook_key(e, false, 0, true) && hook_key(e, true, 0, true), "another program's key waits behind it");
        assert!(hook_key(s, false, 0, false), "the user's too");
        assert_eq!(send_ends(), [down(e), up(e), down(s)]);
        assert!(hook_key(s, true, 0, false), "its up: its down was held");
        assert_eq!(send_ends(), [up(s)]);
        assert!(send_ends().is_empty());
        assert!(!hook_key(f24, false, 0, true) && !hook_key(f24, true, 0, true), "none left: it passes");
    }

    // Ctrl+Space 120 ms after a snippet was caught: its Space typed after the text, the held Ctrl then made the next Esc
    // Ctrl+Esc. A modifier is never held, so a hotkey works in a snippet's window and nothing of it waits; a capital typed
    // meanwhile keeps its Shift: its replay presses it around the key and leaves the modifiers as they are now.
    #[test]
    fn modifiers_pass_and_held_keys_keep_theirs() {
        let _one = held_tests();
        let settings = json!({"fullScreenAside": false, "rings": [{"pills": [{"id": "p", "hotkey": "F23"}, {"id": "q", "hotkey": "^F21"}]}]});
        STATE.with(|s| s.borrow_mut().table = build(&settings).0);
        let (h, e, ctrl, shift) = (0x48, 0x45, keys::VK_LCONTROL, keys::VK_LSHIFT);
        let acts = |vk: u16| !hold_back(vk, 0, false, false, false, false, || acts_now(Input::Key { vk, sc: 0, ext: false }));
        let hold = abbrev_holds();
        assert!(acts(0x86), "a pill's hotkey isn't held");
        assert!(!hook_key(ctrl as u32, false, 0, false), "Ctrl passes");
        assert!(acts(0x84), "Ctrl + F21 is a hotkey");
        assert!(!hook_key(ctrl as u32, true, 0, false));
        assert!(!hook_key(shift as u32, false, 0, false), "Shift passes");
        assert!(hook_key(h, false, 0, false) && hook_key(h, true, 0, false), "H waits");
        assert!(!hook_key(shift as u32, true, 0, false));
        assert!(abbrev_closes(hold));
        let held = send_ends();
        let with_shift = capture::mods_mask(|vk| vk == shift);
        assert_eq!(held, [(h as u16, 0x31, false, false, with_shift), (h as u16, 0x31, false, true, with_shift)], "only H, with its Shift");
        assert!(send_ends().is_empty());
        let events = |inputs: &[INPUT]| {
            inputs
                .iter()
                .map(|i| unsafe { (i.Anonymous.ki.wVk.0, i.Anonymous.ki.dwFlags.0 & KEYEVENTF_KEYUP.0 != 0, i.Anonymous.ki.dwExtraInfo) })
                .collect::<Vec<_>>()
        };
        let (inputs, back) = capture::replay_inputs(&held, 0);
        assert_eq!(
            events(&inputs),
            [(shift, false, TAG), (h as u16, false, REPLAY), (h as u16, true, REPLAY), (shift, true, TAG)],
            "Shift + H, then Shift up as now"
        );
        assert!(back.is_empty());
        let (inputs, back) = capture::replay_inputs(&[(e, 0x12, false, false, 0)], with_shift);
        assert_eq!(events(&inputs), [(shift, true, TAG), (e, false, REPLAY), (shift, false, TAG)], "held without Shift, Shift down now");
        assert_eq!(back, [shift]);
    }

    // A slow pill never eats the typing: ABBREV_CAP after the match the hook thread's timer closes the window, off that
    // thread, without waiting for another key; its keys go (here to the Send the test keeps open, so nothing is typed)
    #[test]
    fn an_abbreviations_window_closes_at_its_cap() {
        let _one = held_tests();
        let mut s = State::default();
        (s.abbrev_hold, s.abbrev_timer) = (abbrev_holds(), 0x7A11);
        send_begins();
        assert!(hook_key(0x4E, false, 0, false));
        s.timer(0x7A11);
        assert_eq!(s.abbrev_timer, 0);
        let until = Instant::now() + Duration::from_secs(2);
        let done = || HELD_BACK.lock().is_ok_and(|h| h.window == 0 && h.sends == 1);
        while !done() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(done(), "closed by the cap");
        assert_eq!(send_ends(), [(0x4E, 0x31, false, false, 0)]);
        assert!(send_ends().is_empty());
    }

    // Once erased, a snippet runs whatever came after: every check is the
    // abbrev worker's, before the erase; the keys typed since wait instead
    #[test]
    fn an_erased_abbreviation_always_runs_its_pill() {
        assert!(!include_str!("mod.rs").contains("abbrev_stands"));
    }
}
