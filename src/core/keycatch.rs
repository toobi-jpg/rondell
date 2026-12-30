// The hotkey recorder's key catch (Settings → + Key). Windows acts on its own combos (Win+V, Alt+Space) before the page
// sees them, and our keyboard hook isn't called while Settings has the keyboard (T35), so while a recorder is open
// Rondell runs `rondell.exe --catch-keys <Settings hwnd>`: a process whose own WH_KEYBOARD_LL hook is called, swallows the
// keys (pure::KeyCatch decides) and tells Rondell on stdout, a JSON line each; the Settings host forwards them to the
// page (op keyCatch). It quits on stdin's end (Rondell stopped it or is gone: Rondell holds the only write end) or a
// "stop" line, when another window has the foreground, or after IDLE without a key.
use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, ChildStdin, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, CREATE_NO_WINDOW, THREAD_PRIORITY_TIME_CRITICAL},
    },
    UI::{
        Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::{
            CallNextHookEx, GetAncestor, GetForegroundWindow, GetMessageW, PeekMessageW, PostQuitMessage, PostThreadMessageW, SetTimer, SetWindowsHookExW,
            UnhookWindowsHookEx, GA_ROOT, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_UP, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_QUIT, WM_TIMER,
        },
    },
};

use super::{hook::TAG, send, spawn_job, CoreMsg};
use crate::pure::{self, KeyCatch, Say};

// The helper quits this long after the last key
const IDLE: Duration = Duration::from_secs(60);
// A stopped helper still there after this is ended
const STOP_WAIT: Duration = Duration::from_millis(300);

// --- In Rondell (settings.rs) ---

pub struct Catcher {
    pub gen: u64,
    child: Child,
    stdin: ChildStdin,
}

// Starts the helper for the Settings window `hwnd`. Its lines reach Settings::key_catch as {op: "keyCatch", gen, …}
// (gen: which helper, so a stopped one's late lines are dropped), then {end: "gone"} if it ended without saying why.
pub fn start(hwnd: isize, gen: u64) -> Option<Catcher> {
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe)
        .arg("--catch-keys")
        .arg(hwnd.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|e| crate::log(&format!("key catch: the helper didn't start: {e}")))
        .ok()?;
    let (stdin, stdout) = (child.stdin.take()?, child.stdout.take()?);
    spawn_job("key catch", move || {
        let mut ended = false;
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let Ok(Value::Object(mut m)) = serde_json::from_str(&line) else { continue };
            ended |= m.contains_key("end");
            m.insert("op".into(), "keyCatch".into());
            m.insert("gen".into(), gen.into());
            send(CoreMsg::Reply(Value::Object(m)));
        }
        if !ended {
            send(CoreMsg::Reply(json!({"op": "keyCatch", "gen": gen, "end": "gone"})));
        }
    });
    Some(Catcher { gen, child, stdin })
}

impl Catcher {
    // Its stdin closes, so it quits; one still there after STOP_WAIT is ended (on a worker: never a wait on the UI thread)
    pub fn stop(self) {
        let Catcher { mut child, stdin, .. } = self;
        drop(stdin);
        spawn_job("key catch stop", move || {
            let until = Instant::now() + STOP_WAIT;
            while Instant::now() < until {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

// --- The helper (`rondell.exe --catch-keys <hwnd>`) ---

struct Catch {
    keys: KeyCatch,
    root: HWND, // the Settings window: keys are caught only while it has the foreground
    last: Instant,
    done: bool,
}

thread_local! {
    static CATCH: RefCell<Option<Catch>> = const { RefCell::new(None) };
}

pub fn catch_keys_helper(hwnd: isize) {
    unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // the thread's queue, for the stdin thread's WM_QUIT
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL); // a late hook is removed (T12)
        let thread = GetCurrentThreadId();
        let root = GetAncestor(HWND(hwnd as _), GA_ROOT);
        CATCH.with(|c| *c.borrow_mut() = Some(Catch { keys: KeyCatch::default(), root, last: Instant::now(), done: false }));
        std::thread::spawn(move || {
            let _ = std::io::stdin().lock().lines().find(|l| l.as_ref().map_or(true, |l| l.trim() == "stop"));
            let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        });
        let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) else { return };
        let _ = SetTimer(None, 0, 1000, None);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_TIMER {
                CATCH.with(|c| {
                    if let Some(c) = c.borrow_mut().as_mut().filter(|c| !c.done && c.last.elapsed() >= IDLE) {
                        c.end(Some("timeout"));
                    }
                });
            }
        }
        let _ = UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        // Our own SendInput is never the user's (N20)
        if k.dwExtraInfo != TAG && CATCH.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.as_mut().map(|c| c.key(k))).unwrap_or(false)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

impl Catch {
    // true: swallow it
    fn key(&mut self, k: &KBDLLHOOKSTRUCT) -> bool {
        if self.done {
            return false;
        }
        self.last = Instant::now();
        if unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) } != self.root {
            self.end(Some("focus"));
            return false;
        }
        let vk = (k.vkCode & 0xFF) as u16;
        let (down, ext) = (k.flags.0 & LLKHF_UP.0 == 0, k.flags.0 & LLKHF_EXTENDED.0 != 0);
        // Called before Windows updates its key state: this key as it was, and the modifiers it has down
        let os = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } < 0;
        let outside = [0xA2, 0xA3, 0xA4, 0xA5, 0xA0, 0xA1, 0x5B, 0x5C].into_iter().filter(|&m| os(m)).fold(0, |m, vk| m | pure::catch_mod(vk));
        let out = self.keys.feed(vk, (k.scanCode & 0xFF) as u16, ext, down, os(vk), outside);
        if let Some(s) = out.say {
            let names = |m| pure::catch_mod_names(m);
            let line = match s {
                Say::Mods(m) => json!({"mods": names(m)}),
                Say::Key(m, key) => json!({"mods": names(m), "key": key}),
                Say::Bad(m) => json!({"mods": names(m), "bad": true}),
            };
            if !say(&line) {
                self.end(None); // Rondell is gone
            }
        }
        out.swallow
    }

    // Quits, saying why (none: there's no one to tell)
    fn end(&mut self, why: Option<&str>) {
        self.done = true;
        if let Some(why) = why {
            say(&json!({"end": why}));
        }
        unsafe { PostQuitMessage(0) };
    }
}

fn say(line: &Value) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").and_then(|_| out.flush()).is_ok()
}
