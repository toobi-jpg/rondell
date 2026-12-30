// The System step's PC settings: Keep awake (one keeper thread holds the power request: the flag belongs to the thread
// that sets it, so a pill's worker that ends would drop it) and the light or dark theme.
use std::{
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::{
            Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE},
            Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD},
        },
        UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE},
    },
};

// --- Keep awake ---

// The PC (and the screen with `display`) kept awake until `until`, or until turned off (None); `ends` is that time as
// the tray shows it ("15:40", "" without an end)
#[derive(Clone, Debug, PartialEq)]
pub struct Awake {
    pub display: bool,
    pub until: Option<Instant>,
    pub ends: String,
}

// What the keeper tells Windows: nothing kept (ES_CONTINUOUS alone clears it), the PC, or the PC and the screen
fn flags(a: Option<&Awake>) -> EXECUTION_STATE {
    match a {
        None => ES_CONTINUOUS,
        Some(a) if a.display => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
        Some(_) => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
    }
}

// Still on at `now`: one whose end has come is off
fn live(a: Option<Awake>, now: Instant) -> Option<Awake> {
    a.filter(|a| a.until.is_none_or(|u| now < u))
}

// How long the keeper waits for a change: until the end, or (no end, or off) until the next run's
fn wait(a: Option<&Awake>, now: Instant) -> Option<Duration> {
    a?.until.map(|u| u.saturating_duration_since(now))
}

// What's kept now (the tray, Try it); the newest run's, cleared by the keeper when its end comes
static STATE: Mutex<Option<Awake>> = Mutex::new(None);
static KEEPER: OnceLock<Option<Mutex<Sender<Option<Awake>>>>> = OnceLock::new();

pub fn awake() -> Option<Awake> {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// Keeps the PC awake as `a` says (None: stops), in place of what an earlier run asked; false: the keeper couldn't start
pub fn keep_awake(a: Option<Awake>) -> bool {
    let keeper = KEEPER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        super::spawn_job("keep awake", move || keeper(rx, |f| unsafe { SetThreadExecutionState(f) }.0 != 0)).then(|| Mutex::new(tx))
    });
    let Some(tx) = keeper else { return false };
    // sent under STATE's lock, so two callers (a run, the tray's Stop) can't leave the tray and the keeper apart; the
    // channel never blocks and the keeper takes only STATE
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let sent = tx.lock().unwrap_or_else(|e| e.into_inner()).send(a.clone()).is_ok();
    if sent {
        *state = a;
    }
    sent
}

// The keeper thread: sets the flags for each change and clears them when the end comes; lives as long as Rondell (its
// flags go with the process)
fn keeper(rx: Receiver<Option<Awake>>, set: impl Fn(EXECUTION_STATE) -> bool) {
    let mut on: Option<Awake> = None;
    loop {
        let got = match wait(on.as_ref(), Instant::now()) {
            Some(d) => rx.recv_timeout(d),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match got {
            Ok(a) => on = a,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let was = on.clone();
        on = live(on, Instant::now());
        if on.is_none() && was.is_some() {
            // its end came: the tray stops showing it, unless a newer run has asked meanwhile
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            if *state == was {
                *state = None;
            }
        }
        if !set(flags(on.as_ref())) {
            crate::log("keep awake: Windows refused");
        }
    }
}

// The tray's line while the PC is kept awake: "Keeping awake until 15:40"
pub fn tray() -> Option<String> {
    let a = awake()?;
    Some(if a.ends.is_empty() { "Keeping awake".into() } else { format!("Keeping awake until {}", a.ends) })
}

// --- Theme ---

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

// The apps' theme: light (also when Windows has never set it)
pub fn light_theme() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    let read = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PERSONALIZE, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut u32 as _), Some(&mut size))
    };
    !read.is_ok() || light != 0
}

// Light or dark for the apps (and Windows: the taskbar, Start), then tells every window, as Settings does
pub fn set_theme(light: bool, windows_too: bool) -> Result<(), String> {
    let v = light as u32;
    let names: &[PCWSTR] = if windows_too { &[w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] } else { &[w!("AppsUseLightTheme")] };
    for name in names {
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, *name, REG_DWORD.0, Some(&v as *const u32 as _), 4) };
        if r.is_err() {
            return Err(format!("{r:?}"));
        }
    }
    announce(HWND_BROADCAST);
    Ok(())
}

// Tells `to` (every window) that the theme changed. The windows get it one after the other, each with up to 500 ms to
// redraw itself before the next (a hung one is skipped), which adds up to seconds: a worker waits for them, not the step.
fn announce(to: HWND) {
    let to = to.0 as isize;
    super::spawn_job("theme", move || unsafe {
        let what = LPARAM(w!("ImmersiveColorSet").as_ptr() as isize);
        let _ = SendMessageTimeoutW(HWND(to as _), WM_SETTINGCHANGE, WPARAM(0), what, SMTO_ABORTIFHUNG, 500, None);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(display: bool, until: Option<Instant>) -> Option<Awake> {
        Some(Awake { display, until, ends: String::new() })
    }

    #[test]
    fn awake_states() {
        let now = Instant::now();
        let hour = Duration::from_secs(3600);
        // off, the PC, the PC and the screen
        assert_eq!(flags(None), ES_CONTINUOUS);
        assert_eq!(flags(kept(false, None).as_ref()), ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        assert_eq!(flags(kept(true, None).as_ref()), ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        // until turned off: no end, no timer
        assert_eq!(live(kept(false, None), now + hour * 100), kept(false, None));
        assert_eq!(wait(kept(false, None).as_ref(), now), None);
        assert_eq!(wait(None, now), None);
        // for a while: on before its end, off at it; the timer waits for what's left (never below zero)
        let a = kept(true, Some(now + hour));
        assert_eq!(live(a.clone(), now + hour / 2), a);
        assert_eq!(live(a.clone(), now + hour), None);
        assert_eq!(wait(a.as_ref(), now + hour / 4), Some(hour * 3 / 4));
        assert_eq!(wait(a.as_ref(), now + hour * 2), Some(Duration::ZERO));
    }

    // The step goes on before a window has answered, and the window still gets the message. The window is this thread's:
    // sent from here the message would be in before announce returns, from the worker it comes once this thread pumps.
    #[test]
    fn the_theme_waits_for_no_window() {
        use std::cell::Cell;
        use windows::Win32::{
            Foundation::LRESULT,
            UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, PeekMessageW, RegisterClassW, HWND_MESSAGE, MSG, PM_REMOVE, WNDCLASSW},
        };
        thread_local!(static TOLD: Cell<bool> = const { Cell::new(false) });
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_SETTINGCHANGE && l.0 != 0 && PCWSTR(l.0 as _).to_string().is_ok_and(|s| s == "ImmersiveColorSet") {
                TOLD.set(true);
            }
            DefWindowProcW(h, m, w, l)
        }
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("RondellThemeTest"), ..Default::default() };
            RegisterClassW(&class);
            let h = CreateWindowExW(
                Default::default(),
                w!("RondellThemeTest"),
                PCWSTR::null(),
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
            .unwrap();
            announce(h);
            assert!(!TOLD.get(), "the step waited for the window");
            let end = Instant::now() + Duration::from_secs(10);
            let mut msg = MSG::default();
            while !TOLD.get() && Instant::now() < end {
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(TOLD.get(), "the window never heard of the theme");
            let _ = DestroyWindow(h);
        }
    }

    // The keeper with a short end in place of minutes: it sets the flags, a later run replaces them, the end clears them
    #[test]
    fn awake_keeper() {
        let (tx, rx) = mpsc::channel();
        let (seen_tx, seen) = mpsc::channel();
        let keeper = std::thread::spawn(move || keeper(rx, move |f| seen_tx.send(f).is_ok()));
        let next = || seen.recv_timeout(Duration::from_secs(5)).unwrap();
        tx.send(kept(false, None)).unwrap();
        assert_eq!(next(), ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        tx.send(kept(true, Some(Instant::now() + Duration::from_millis(30)))).unwrap();
        assert_eq!(next(), ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        assert_eq!(next(), ES_CONTINUOUS, "its end turned it off");
        tx.send(kept(false, None)).unwrap();
        assert_eq!(next(), ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        tx.send(None).unwrap();
        assert_eq!(next(), ES_CONTINUOUS);
        drop(tx);
        keeper.join().unwrap();
    }
}
