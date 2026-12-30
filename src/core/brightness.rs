// Screen brightness: the System step's Brightness and the brightness wheel. An external monitor over DDC/CI (dxva2), a
// laptop's panel over WMI (root\wmi WmiMonitorBrightness, matched to its screen by device name). Slow (DDC/CI takes
// 50 ms to 1 s a monitor): workers only (N1), never the hook or the UI thread.
use std::{
    collections::HashMap,
    sync::{
        mpsc::{self, Receiver},
        Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::Value;
use windows::{
    core::{w, BOOL, BSTR, PCWSTR},
    Win32::{
        Devices::Display::{
            DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
            GetVCPFeatureAndVCPFeatureReply, SetMonitorBrightness, SetVCPFeature, PHYSICAL_MONITOR,
        },
        Foundation::{HANDLE, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, DISPLAY_DEVICEW, HDC, HMONITOR, MONITORINFOEXW,
            MONITOR_DEFAULTTONEAREST,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE,
                RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
            },
            Variant::{VariantClear, VARIANT, VT_BSTR, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4},
            Wmi::{
                IWbemClassObject, IWbemContext, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
                WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE,
            },
        },
        UI::WindowsAndMessaging::MONITORINFOF_PRIMARY,
    },
};

use super::{send, spawn_job, CoreMsg};
use crate::pure::{self, Bright, DdcCall};

// Which screens: every one, the one under the mouse, or by place (0: the main one, then left to right)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    All,
    Mouse,
    Nth(usize),
}

// A screen by its place (`screens`' order) as messages name it
pub fn name(place: usize) -> String {
    if place == 0 {
        "the main screen".into()
    } else {
        format!("the {} screen", pure::ordinal(&(place + 1).to_string()))
    }
}

type Changed = Result<(Vec<i32>, Vec<String>), String>;

// The System step's change on the screens picked (the run's worker, waiting for the brightness worker, which keeps each
// screen's control between changes: a dial's notches don't ask DDC/CI again): each changed screen's new percent, and
// the names of those that can't change (neither DDC/CI nor WMI). `By(0)` only reads. Err: no such screen.
pub fn change(pick: Pick, change: Bright) -> Changed {
    let (tx, rx) = mpsc::channel();
    if !send_job(Job::Change(pick, change, tx)) {
        // no worker: here, with nothing kept
        return with_com(|| change_on(&mut Kept::new(), &mut None, pick, change));
    }
    // (one that took too long may still be done: never a second time here, nor two threads on DDC/CI at once)
    rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err("the screens didn't answer".into()))
}

fn change_on(kept: &mut Kept, wmi: &mut Option<IWbemServices>, pick: Pick, change: Bright) -> Changed {
    let all = screens();
    let picked: Vec<&Screen> = match pick {
        Pick::All => all.iter().collect(),
        Pick::Mouse => {
            let (x, y) = crate::win::cursor();
            let mon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
            all.iter().filter(|s| s.mon == mon).collect()
        }
        Pick::Nth(i) => all.get(i).into_iter().collect(),
    };
    if picked.is_empty() {
        return Err(match pick {
            Pick::Nth(i) => format!("there's no {}", name(i)),
            _ => "no screen".into(),
        });
    }
    let (mut done, mut skipped) = (Vec::new(), Vec::new());
    for s in &picked {
        let set = kept_panel(kept, wmi, s, &all).map(|p| (change == Bright::By(0) || p.set(pure::bright_next(p.pct, change))).then_some(p.pct));
        match set {
            Some(Some(pct)) => done.push(pct),
            Some(None) => {
                kept.remove(&s.key());
                skipped.push(name(s.place));
            }
            None => skipped.push(name(s.place)),
        }
    }
    Ok((done, skipped))
}

// --- the wheel ---

// media.brightnessStep: points per notch (default 5)
fn step(settings: &Value) -> i32 {
    let v = &settings["media"]["brightnessStep"];
    let n = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).unwrap_or(5.0);
    n.round().clamp(0.0, 100.0) as i32
}

// A level last read or set longer ago than this is read again (the monitor's own buttons may have changed it), and a
// screen with no control is looked up again (a monitor may have been switched on)
const STALE: Duration = Duration::from_secs(3);

// The wheel with the brightness key held: +1 / -1 notch on the screen under the mouse (`at`: where it was). From any
// thread; the change runs on the brightness worker, the notches that came in meanwhile summed into one (as T13's)
pub fn wheel(notches: i32, settings: &Value, at: (i32, i32)) {
    send_job(Job::Wheel(notches * step(settings), at));
}

// What the brightness worker does: the wheel's points at a place, or a System step's change (its answer goes back)
enum Job {
    Wheel(i32, (i32, i32)),
    Change(Pick, Bright, mpsc::Sender<Changed>),
}

// To the one brightness worker (started when none is running: none yet, or it ended in a panic); false: none started
fn send_job(mut job: Job) -> bool {
    static WORKER: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(w) = worker.as_ref() {
        match w.send(job) {
            Ok(()) => return true,
            Err(e) => job = e.0,
        }
    }
    let (tx, rx) = mpsc::channel();
    let started = spawn_job("brightness", move || with_com(|| worker_loop(rx)));
    if started && tx.send(job).is_ok() {
        *worker = Some(tx);
        return true;
    }
    false
}

// The wheel's first change and every wheel change queued right behind it as one: their points summed, the latest place;
// a System step's change behind them waits its turn (returned)
fn summed(rx: &Receiver<Job>, mut delta: i32, mut at: (i32, i32)) -> (i32, (i32, i32), Option<Job>) {
    for job in rx.try_iter() {
        match job {
            Job::Wheel(more, place) => (delta, at) = (delta + more, place),
            other => return (delta, at, Some(other)),
        }
    }
    (delta, at, None)
}

// Each screen's control (None: it has none) and when its level was last read or set, by Screen::key
type Kept = HashMap<ScreenKey, (Option<Panel>, Instant)>;

// The screen's control from `kept`, else looked up and kept. DDC/CI's handles are slow to get (up to a second), so a
// control is kept for as long as its screen is (`all`: the screens now; a display change makes new keys) and works (a
// failed set drops it); after STALE only its level is read again, through the kept handle
fn kept_panel<'a>(kept: &'a mut Kept, wmi: &mut Option<IWbemServices>, s: &Screen, all: &[Screen]) -> Option<&'a mut Panel> {
    kept.retain(|k, _| all.iter().any(|a| a.key() == *k));
    let key = s.key();
    let fresh = kept.get_mut(&key).is_some_and(|(p, read)| read.elapsed() < STALE || p.as_mut().is_some_and(Panel::read));
    if !fresh {
        kept.insert(key.clone(), (panel(s, wmi), Instant::now()));
    }
    let (p, read) = kept.get_mut(&key)?;
    if p.is_some() {
        *read = Instant::now();
    }
    p.as_mut()
}

fn worker_loop(rx: Receiver<Job>) {
    let mut kept = Kept::new();
    let mut wmi = None;
    let mut next = None;
    while let Some(job) = next.take().or_else(|| rx.recv().ok()) {
        let (delta, (x, y)) = match job {
            Job::Change(pick, change, reply) => {
                let _ = reply.send(change_on(&mut kept, &mut wmi, pick, change));
                continue;
            }
            Job::Wheel(delta, at) => {
                let (delta, at, after) = summed(&rx, delta, at);
                next = after;
                (delta, at)
            }
        };
        let mon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let all = screens();
        let Some(s) = all.iter().find(|s| s.mon == mon) else { continue };
        let Some(p) = kept_panel(&mut kept, &mut wmi, s, &all) else {
            send(CoreMsg::Hud { text: "Brightness · this screen can't change it".into(), ms: 1500 });
            continue;
        };
        if p.set(pure::bright_next(p.pct, Bright::By(delta))) {
            send(CoreMsg::Brightness(p.pct));
        } else {
            kept.remove(&s.key());
            send(CoreMsg::Hud { text: "Brightness · the screen didn't take it".into(), ms: 1500 });
        }
    }
}

// --- screens and their controls ---

// A screen: its monitor, its place (0: the main one, then left to right: pure::screen_order), its display device
// ("\\.\DISPLAY1") and its rectangle on the desktop
struct Screen {
    mon: HMONITOR,
    place: usize,
    device: String,
    rect: [i32; 4],
}

// What a kept control is for: a monitor handle can name another screen after a display change, its device and place
// with it can't
type ScreenKey = (isize, String, [i32; 4]);

impl Screen {
    fn key(&self) -> ScreenKey {
        (self.mon.0 as isize, self.device.clone(), self.rect)
    }
}

// Every screen in place order
fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<(HMONITOR, RECT, bool, String)>);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, &mut mi.monitorInfo).as_bool() {
            let len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
            list.push((mon, mi.monitorInfo.rcMonitor, mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0, String::from_utf16_lossy(&mi.szDevice[..len])));
        }
        BOOL(1)
    }
    let mut list: Vec<(HMONITOR, RECT, bool, String)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    let order = pure::screen_order(&list.iter().map(|(_, r, main, _)| (r.left, r.top, *main)).collect::<Vec<_>>());
    order
        .into_iter()
        .enumerate()
        .map(|(place, i)| {
            let r = list[i].1;
            Screen { mon: list[i].0, place, device: list[i].3.clone(), rect: [r.left, r.top, r.right, r.bottom] }
        })
        .collect()
}

enum Way {
    // the monitor's physical monitors (destroyed with the panel), the one that answers, how it answers, its own range
    Ddc { all: Vec<PHYSICAL_MONITOR>, at: usize, call: DdcCall, min: u32, max: u32 },
    // WMI's WmiMonitorBrightnessMethods instance
    Wmi { svc: IWbemServices, path: BSTR },
}

// One screen's control and its level, a percent
struct Panel {
    way: Way,
    pct: i32,
}

impl Panel {
    fn set(&mut self, pct: i32) -> bool {
        let ok = match &self.way {
            Way::Ddc { all, at, call, min, max } => unsafe {
                let (h, raw) = (all[*at].hPhysicalMonitor, pure::bright_raw(pct, *min, *max));
                match call {
                    DdcCall::Monitor => SetMonitorBrightness(h, raw) != 0,
                    DdcCall::Vcp => SetVCPFeature(h, 0x10, raw) != 0,
                }
            },
            Way::Wmi { svc, path } => wmi_set(svc, path, pct),
        };
        if ok {
            self.pct = pct;
        }
        ok
    }

    // Its level read again through the kept handle; false: it didn't answer (WMI's is looked up again, which is quick)
    fn read(&mut self) -> bool {
        let Way::Ddc { all, at, call, min, max } = &mut self.way else { return false };
        let Some((c, lo, cur, hi)) = (unsafe { ddc_read(all[*at].hPhysicalMonitor) }) else { return false };
        (*call, *min, *max) = (c, lo, hi);
        self.pct = pure::bright_pct(cur, lo, hi);
        true
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        if let Way::Ddc { all, .. } = &self.way {
            unsafe {
                let _ = DestroyPhysicalMonitors(all);
            }
        }
    }
}

// A screen's control: DDC/CI, else WMI (connected once per caller, `wmi`; a failed connect, as early at logon, is tried
// again next time); None: it has neither
fn panel(s: &Screen, wmi: &mut Option<IWbemServices>) -> Option<Panel> {
    if let Some(p) = ddc(s.mon) {
        return Some(p);
    }
    if wmi.is_none() {
        *wmi = wmi_connect();
    }
    wmi_panel(s, wmi.as_ref()?)
}

fn ddc(mon: HMONITOR) -> Option<Panel> {
    unsafe {
        let mut n = 0u32;
        GetNumberOfPhysicalMonitorsFromHMONITOR(mon, &mut n).ok()?;
        if n == 0 {
            return None;
        }
        let mut all = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(mon, &mut all).ok()?;
        let found = all.iter().enumerate().find_map(|(i, p)| ddc_read(p.hPhysicalMonitor).map(|r| (i, r)));
        match found {
            Some((at, (call, min, cur, max))) => Some(Panel { way: Way::Ddc { all, at, call, min, max }, pct: pure::bright_pct(cur, min, max) }),
            None => {
                let _ = DestroyPhysicalMonitors(&all);
                None
            }
        }
    }
}

// A physical monitor's brightness over DDC/CI (pure::ddc_level). Not GetMonitorCapabilities first: a monitor whose
// capabilities string Windows can't parse fails it (ERROR_GRAPHICS_DDCCI_INVALID_CAPABILITIES_STRING) yet answers
// both of these, and reading that string takes up to a second
unsafe fn ddc_read(h: HANDLE) -> Option<(DdcCall, u32, u32, u32)> {
    let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
    let monitor = (GetMonitorBrightness(h, &mut min, &mut cur, &mut max) != 0).then_some((min, cur, max));
    let vcp = if monitor.is_some_and(|(lo, _, hi)| hi > lo) {
        None
    } else {
        let (mut c, mut m) = (0u32, 0u32);
        (GetVCPFeatureAndVCPFeatureReply(h, 0x10, None, &mut c, Some(&mut m)) != 0).then_some((c, m))
    };
    pure::ddc_level(monitor, vcp)
}

fn wmi_connect() -> Option<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc.ConnectServer(&BSTR::from(r"root\wmi"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None::<&IWbemContext>).ok()?;
        // 10, 0: RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE
        let _ = CoSetProxyBlanket(&svc, 10, 0, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE);
        Some(svc)
    }
}

// The screen's panel as WMI knows it, matched by its monitors' device names (pure::monitor_instance)
fn wmi_panel(s: &Screen, svc: &IWbemServices) -> Option<Panel> {
    let ids = monitor_ids(&s.device);
    if ids.is_empty() {
        return None;
    }
    let level = query(svc, "SELECT InstanceName, CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE")
        .iter()
        .filter_map(|o| Some((pure::wmi_instance(&text(o, w!("InstanceName"))?), int(o, w!("CurrentBrightness"))?)))
        .find(|(n, _)| ids.contains(n))?;
    let path = query(svc, "SELECT __PATH, InstanceName FROM WmiMonitorBrightnessMethods WHERE Active = TRUE")
        .iter()
        .find(|o| text(o, w!("InstanceName")).is_some_and(|n| pure::wmi_instance(&n) == level.0))
        .and_then(|o| text(o, w!("__PATH")))?;
    Some(Panel { way: Way::Wmi { svc: svc.clone(), path: BSTR::from(path) }, pct: (level.1 as i32).clamp(0, 100) })
}

fn wmi_set(svc: &IWbemServices, path: &BSTR, pct: i32) -> bool {
    unsafe {
        let mut class = None;
        if svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None::<&IWbemContext>, Some(&mut class), None).is_err() {
            return false;
        }
        let Some(class) = class else { return false };
        let (mut args, mut out) = (None, None);
        if class.GetMethod(w!("WmiSetBrightness"), 0, &mut args, &mut out).is_err() {
            return false;
        }
        let Some(Ok(args)) = args.map(|a| a.SpawnInstance(0)) else { return false };
        let (timeout, level) = (Var::int(VT_I4, 0), Var::int(VT_UI1, pct.clamp(0, 100)));
        args.Put(w!("Timeout"), 0, &timeout.0, 0).is_ok()
            && args.Put(w!("Brightness"), 0, &level.0, 0).is_ok()
            && svc.ExecMethod(path, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None::<&IWbemContext>, &args, None, None).is_ok()
    }
}

fn query(svc: &IWbemServices, q: &str) -> Vec<IWbemClassObject> {
    let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
    let Ok(rows) = (unsafe { svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), flags, None::<&IWbemContext>) }) else { return Vec::new() };
    let mut out = Vec::new();
    loop {
        let (mut row, mut n) = ([None], 0u32);
        let _ = unsafe { rows.Next(WBEM_INFINITE, &mut row, &mut n) };
        match row[0].take() {
            Some(o) if n == 1 => out.push(o),
            _ => return out,
        }
    }
}

// The display device's monitors by their interface names, as WMI names them
fn monitor_ids(device: &str) -> Vec<String> {
    let dev: Vec<u16> = device.encode_utf16().chain(Some(0)).collect();
    let mut ids = Vec::new();
    for i in 0.. {
        let mut dd = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // 1: EDD_GET_DEVICE_INTERFACE_NAME
        if !unsafe { EnumDisplayDevicesW(PCWSTR(dev.as_ptr()), i, &mut dd, 1) }.as_bool() {
            break;
        }
        let len = dd.DeviceID.iter().position(|&c| c == 0).unwrap_or(dd.DeviceID.len());
        ids.push(pure::monitor_instance(&String::from_utf16_lossy(&dd.DeviceID[..len])));
    }
    ids
}

// A VARIANT that's cleared on drop
struct Var(VARIANT);

impl Var {
    fn int(vt: windows::Win32::System::Variant::VARENUM, n: i32) -> Self {
        let mut v = VARIANT::default();
        unsafe {
            let inner = &mut *v.Anonymous.Anonymous;
            inner.vt = vt;
            if vt == VT_UI1 {
                inner.Anonymous.bVal = n as u8;
            } else {
                inner.Anonymous.lVal = n;
            }
        }
        Var(v)
    }
}

impl Drop for Var {
    fn drop(&mut self) {
        unsafe {
            let _ = VariantClear(&mut self.0);
        }
    }
}

fn got(o: &IWbemClassObject, name: PCWSTR) -> Option<Var> {
    let mut v = Var(VARIANT::default());
    unsafe { o.Get(name, 0, &mut v.0, None, None) }.ok()?;
    Some(v)
}

fn text(o: &IWbemClassObject, name: PCWSTR) -> Option<String> {
    let v = got(o, name)?;
    unsafe {
        let inner = &v.0.Anonymous.Anonymous;
        (inner.vt == VT_BSTR).then(|| (*inner.Anonymous.bstrVal).to_string())
    }
}

fn int(o: &IWbemClassObject, name: PCWSTR) -> Option<i64> {
    let v = got(o, name)?;
    unsafe {
        let inner = &v.0.Anonymous.Anonymous;
        Some(match inner.vt {
            VT_UI1 => inner.Anonymous.bVal as i64,
            VT_I2 => inner.Anonymous.iVal as i64,
            VT_UI2 => inner.Anonymous.uiVal as i64,
            VT_I4 => inner.Anonymous.lVal as i64,
            VT_UI4 => inner.Anonymous.ulVal as i64,
            _ => return None,
        })
    }
}

fn with_com<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        // A thread that's already in another apartment keeps it (and COM works there)
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let r = f();
        if com {
            CoUninitialize();
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Notches queued while the worker set the last one become one change: their points summed, the newest place; a step's
    // change behind them stops the sum and waits its turn
    #[test]
    fn notches_summed() {
        let (tx, rx) = mpsc::channel();
        for n in [5, -5, 5] {
            tx.send(Job::Wheel(n, (n, 0))).unwrap();
        }
        let (reply, _) = mpsc::channel();
        tx.send(Job::Change(Pick::All, Bright::By(0), reply)).unwrap();
        tx.send(Job::Wheel(5, (9, 9))).unwrap();
        let (d, at, after) = summed(&rx, 5, (0, 0));
        assert_eq!((d, at), (10, (5, 0)));
        assert!(matches!(after, Some(Job::Change(Pick::All, Bright::By(0), _))), "the step's change is next");
        assert!(matches!(rx.try_recv(), Ok(Job::Wheel(5, (9, 9)))), "the wheel after it stays queued");
        let (d, at, after) = summed(&rx, -5, (1, 2));
        assert_eq!((d, at, after.is_none()), (-5, (1, 2), true), "nothing queued: the first alone");
    }

    #[test]
    fn wheel_settings() {
        use serde_json::json;
        assert_eq!((step(&json!({})), step(&json!({"media": {"brightnessStep": "8"}})), step(&json!({"media": {"brightnessStep": 400}}))), (5, 8, 100));
        assert_eq!((name(0), name(1), name(2)), ("the main screen".to_string(), "the 2nd screen".to_string(), "the 3rd screen".to_string()));
    }

    // What this PC's screens say and how long each takes (reads only, changes nothing):
    //   cargo test brightness_probe -- --ignored --nocapture
    #[test]
    #[ignore]
    fn brightness_probe() {
        with_com(|| {
            let mut wmi = None;
            for s in screens() {
                let t = Instant::now();
                let mut p = panel(&s, &mut wmi);
                let looked = t.elapsed();
                let way = p.as_ref().map(|p| match p.way {
                    Way::Ddc { call, .. } => format!("DDC/CI {call:?}"),
                    Way::Wmi { .. } => "WMI".into(),
                });
                let t = Instant::now();
                let again = p.as_mut().map(Panel::read);
                let read = t.elapsed();
                // set to the level it has: the set works, nothing changes
                let set = p.as_mut().map(|p| p.set(p.pct));
                println!(
                    "{} ({}): {way:?} {:?}; looked up in {looked:?}, read again ({again:?}) in {read:?}, set to it: {set:?}",
                    name(s.place),
                    s.device,
                    p.map(|p| p.pct)
                );
            }
        });
    }
}
