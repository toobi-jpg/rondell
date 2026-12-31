// How hard reading and embedding may work now (the walk and the watchers always run): a Pace. Off while a full-screen
// app, game or presentation runs (SHQueryUserNotificationState) or Battery Saver is on; Low while the user is at the
// keyboard or mouse (GetLastInputInfo: input in the last minute), on battery (GetSystemPowerStatus: as settings
// files.battery says, by default reading only, no model servers) or while other programs keep the CPU busy
// (GetSystemTimes, less Rondell's own time, its indexing server's and its PDF helpers': over half of it, until it's under
// 30 %); High otherwise. Under 1.5 GB of free memory no model works (reading goes on). The tray's and Settings' pause is
// the user's own (Why::Paused, outside the gate).
use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::FILETIME,
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetSystemTimes, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
        },
    },
    UI::{
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
    },
};

use crate::core::builtin;

// The thread's CPU, disk and memory priority low while it lives
pub struct Background;

impl Background {
    pub fn begin() -> Background {
        // Not in a test: any busy thread on the PC starves a background one, and tests wait for its work by the clock
        if cfg!(test) {
            return Background;
        }
        Background::always()
    }

    pub(super) fn always() -> Background {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
        }
        Background
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
        }
    }
}

// Input this recent counts as working
pub const IDLE_AFTER: Duration = Duration::from_secs(60);
// Other programs' share of all CPUs that slows indexing down, and the share it waits for to speed up again
const BUSY: f64 = 0.5;
const CALM: f64 = 0.3;
// Free memory under this: no model server (they need a few hundred MB each), until it's over ENOUGH_MEMORY again (the
// server's own start mustn't flip it back and forth)
const LOW_MEMORY: u64 = 1536 << 20;
const ENOUGH_MEMORY: u64 = 2048 << 20;
// The full-screen state, power and free memory are read at most this often (the pipeline asks every 20 ms; input is
// read on every ask, so typing slows indexing at once)
const HEAVY_EVERY: Duration = Duration::from_millis(500);

// What indexing does on battery (settings files.battery): nothing, reading only (no models), or as on mains. Battery
// Saver and a full-screen app stop it whichever it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    Pause,
    Light,
    Full,
}

impl Battery {
    pub fn parse(s: &str) -> Battery {
        match s {
            "pause" => Battery::Pause,
            "full" => Battery::Full,
            _ => Battery::Light,
        }
    }
}

// The settings' choice (files::sync sets it at startup and on every save; every Gate reads it)
static BATTERY: AtomicU8 = AtomicU8::new(Battery::Light as u8);

pub fn set_battery(b: Battery) {
    BATTERY.store(b as u8, Ordering::Relaxed);
}

fn battery() -> Battery {
    match BATTERY.load(Ordering::Relaxed) {
        0 => Battery::Pause,
        2 => Battery::Full,
        _ => Battery::Light,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Paused,     // the user paused it
    Working,    // keyboard or mouse in the last minute
    FullScreen, // a game, a full-screen app or a presentation
    Saver,      // Battery Saver
    Battery,
    Busy,   // other programs use the CPU
    Memory, // little free memory: no model work
}

impl Why {
    pub fn key(self) -> &'static str {
        match self {
            Why::Paused => "paused",
            Why::Working => "working",
            Why::FullScreen => "fullscreen",
            Why::Saver => "saver",
            Why::Battery => "battery",
            Why::Busy => "busy",
            Why::Memory => "memory",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Off,  // nothing is read or embedded
    Low,  // one file at a time, one small request at a time: never felt while the PC is in use
    High, // as fast as the PC allows
}

impl Level {
    pub fn key(self) -> &'static str {
        match self {
            Level::Off => "off",
            Level::Low => "low",
            Level::High => "high",
        }
    }
}

// How hard indexing may work now, and why it isn't High (or why models don't run)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub level: Level,
    pub models: bool, // the embedding server may work
    pub why: Option<Why>,
}

pub const HIGH: Pace = Pace { level: Level::High, models: true, why: None };

// What the PC is doing now
pub struct Now {
    pub idle: Duration, // since the last input
    pub full_screen: bool,
    pub saver: bool,
    pub battery: bool,
    pub other_cpu: Option<f64>, // other programs' share of all CPUs since the last look
    pub free_mem: u64,
}

// The pace for now. battery: what runs on battery; busy: whether the CPU counted as busy last time (it stays so until
// it's calm); short: whether memory counted as short (until there's enough).
pub fn decide(now: &Now, idle_after: Duration, battery: Battery, busy: &mut bool, short: &mut bool) -> Pace {
    if let Some(c) = now.other_cpu {
        *busy = if *busy { c >= CALM } else { c > BUSY };
    }
    *short = if *short { now.free_mem < ENOUGH_MEMORY } else { now.free_mem < LOW_MEMORY };
    let low = |why| Pace { level: Level::Low, models: true, why: Some(why) };
    let mut p = if now.full_screen {
        Pace { level: Level::Off, models: false, why: Some(Why::FullScreen) }
    } else if now.saver {
        Pace { level: Level::Off, models: false, why: Some(Why::Saver) }
    } else if now.battery && battery == Battery::Pause {
        Pace { level: Level::Off, models: false, why: Some(Why::Battery) }
    } else if now.battery && battery == Battery::Light {
        Pace { models: false, ..low(Why::Battery) }
    } else if now.idle < idle_after {
        low(Why::Working)
    } else if *busy {
        low(Why::Busy)
    } else {
        HIGH
    };
    if p.models && *short {
        p.models = false;
        p.why = p.why.or(Some(Why::Memory));
    }
    p
}

fn ticks(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

// The parts of Now that each cost a call into the shell or the kernel: read at most every HEAVY_EVERY
#[derive(Clone, Copy)]
struct Heavy {
    full_screen: bool,
    saver: bool,
    battery: bool,
    free_mem: u64,
}

impl Heavy {
    fn read() -> Heavy {
        let full_screen =
            unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s));
        let power = power();
        let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let free_mem = if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() { mem.ullAvailPhys } else { u64::MAX };
        Heavy { full_screen, saver: power.is_some_and(|p| p.SystemStatusFlag == 1), battery: power.is_some_and(|p| p.ACLineStatus == 0), free_mem }
    }
}

#[derive(Default)]
pub struct Gate {
    pub idle_after: Option<Duration>, // None: IDLE_AFTER
    pub pace: Option<Pace>,           // this pace, whatever the PC does (tests); None: decide's
    pub away: Option<Duration>,       // this long since the last input (tests); None: GetLastInputInfo's
    last: Option<(u64, u64, u64)>,    // the system's idle and total time and ours, at the last look (100 ns)
    looked: Option<std::time::Instant>,
    heavy: Option<(Instant, Heavy)>, // the last read of the heavy parts, and when
    busy: bool,
    short: bool, // memory
}

impl Gate {
    // The heavy parts at `now`: the last read's until HEAVY_EVERY has passed
    fn heavy(&mut self, now: Instant) -> Heavy {
        match self.heavy {
            Some((t, h)) if now.saturating_duration_since(t) < HEAVY_EVERY => h,
            _ => {
                let h = Heavy::read();
                self.heavy = Some((now, h));
                h
            }
        }
    }

    // None: no new sample (the last look was under a second ago: asked between files, a shorter one would be noise)
    fn other_cpu(&mut self) -> Option<f64> {
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return None;
        }
        // Not asked for a while (an idle index doesn't ask): an average over that long says nothing about now
        let stale = self.looked.is_some_and(|t| t.elapsed() > Duration::from_secs(2));
        self.looked = Some(std::time::Instant::now());
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe {
            GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
            GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).ok()?;
        }
        // The kernel's time includes the idle time
        let total = ticks(kernel) + ticks(user);
        let ours = ticks(k) + ticks(u) + builtin::index_cpu().unwrap_or(0) + super::text::helpers_cpu();
        let now = (ticks(idle), total, ours);
        let share = self.last.filter(|_| !stale).and_then(|(i0, t0, o0)| {
            let dt = now.1.checked_sub(t0).filter(|&d| d > 0)?;
            let busy = dt.saturating_sub(now.0.saturating_sub(i0));
            Some(busy.saturating_sub(now.2.saturating_sub(o0)) as f64 / dt as f64)
        });
        self.last = Some(now);
        share
    }

    // How long since the last keyboard or mouse input
    pub fn idle(&self) -> Duration {
        if let Some(d) = self.away {
            return d;
        }
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if unsafe { GetLastInputInfo(&mut last) }.as_bool() {
            Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(last.dwTime) as u64)
        } else {
            Duration::MAX
        }
    }

    pub fn check(&mut self) -> Pace {
        if let Some(p) = self.pace {
            return p;
        }
        let idle = self.idle();
        let h = self.heavy(Instant::now());
        let now = Now { idle, full_screen: h.full_screen, saver: h.saver, battery: h.battery, other_cpu: self.other_cpu(), free_mem: h.free_mem };
        decide(&now, self.idle_after.unwrap_or(IDLE_AFTER), battery(), &mut self.busy, &mut self.short)
    }
}

fn power() -> Option<SYSTEM_POWER_STATUS> {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok().then_some(power)
}

// Is the PC on battery? (ACLineStatus 0; 1 is on AC, 255 unknown: a desktop.) Answer titles skip their model then.
pub fn on_battery() -> bool {
    power().is_some_and(|p| p.ACLineStatus == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paces_itself_to_the_user_and_the_pc() {
        let away =
            |cpu: Option<f64>| Now { idle: Duration::from_secs(300), full_screen: false, saver: false, battery: false, other_cpu: cpu, free_mem: 8 << 30 };
        let low = |why| Pace { level: Level::Low, models: true, why: Some(why) };
        let (mut busy, mut short) = (false, false);
        let mut d = |now: &Now| decide(now, IDLE_AFTER, Battery::Light, &mut busy, &mut short);
        assert_eq!(d(&away(Some(0.1))), HIGH);
        assert_eq!(d(&Now { idle: Duration::from_secs(5), ..away(None) }), low(Why::Working), "working: slowly, never stopped");
        assert_eq!(d(&Now { full_screen: true, ..away(None) }).level, Level::Off);
        assert_eq!(d(&Now { saver: true, battery: true, ..away(None) }).why, Some(Why::Saver));
        assert_eq!(d(&Now { battery: true, ..away(None) }), Pace { models: false, ..low(Why::Battery) }, "battery: reading only");
        // Busy over half, and it stays busy until it's under 30 %
        assert_eq!(d(&away(Some(0.6))), low(Why::Busy));
        assert_eq!(d(&away(Some(0.4))), low(Why::Busy));
        assert_eq!(d(&away(None)), low(Why::Busy), "no new sample: as it was");
        assert_eq!(d(&away(Some(0.2))), HIGH);
        assert_eq!(d(&away(Some(0.45))), HIGH, "and calm until it's over half again");
        // Little memory: no models, the pace stays; until there's enough again
        assert_eq!(d(&Now { free_mem: 1 << 30, ..away(None) }), Pace { level: Level::High, models: false, why: Some(Why::Memory) });
        assert!(!d(&Now { free_mem: 1800 << 20, ..away(None) }).models, "just over the line: still short");
        assert_eq!(d(&Now { free_mem: 2100 << 20, ..away(None) }), HIGH);
        let p = d(&Now { free_mem: 1 << 30, idle: Duration::ZERO, ..away(None) });
        assert_eq!((p.level, p.models, p.why), (Level::Low, false, Some(Why::Working)), "the pace's own reason comes first");
    }

    #[test]
    fn on_battery_as_the_settings_say() {
        let away = Now { idle: Duration::from_secs(300), full_screen: false, saver: false, battery: true, other_cpu: Some(0.1), free_mem: 8 << 30 };
        let d = |now: &Now, b| decide(now, IDLE_AFTER, b, &mut false, &mut false);
        assert_eq!(d(&away, Battery::Pause), Pace { level: Level::Off, models: false, why: Some(Why::Battery) }, "pause: nothing runs");
        assert_eq!(d(&away, Battery::Light), Pace { level: Level::Low, models: false, why: Some(Why::Battery) }, "light: reading only");
        assert_eq!(d(&away, Battery::Full), HIGH, "full: as on mains");
        assert_eq!(d(&Now { idle: Duration::ZERO, ..away }, Battery::Full).why, Some(Why::Working), "full: the user's work still slows it");
        for b in [Battery::Pause, Battery::Light, Battery::Full] {
            assert_eq!(d(&Now { saver: true, ..away }, b).why, Some(Why::Saver), "Battery Saver stops it in {b:?}");
            assert_eq!(d(&Now { full_screen: true, ..away }, b).level, Level::Off, "a full-screen app stops it in {b:?}");
        }
        assert_eq!(
            (Battery::parse("pause"), Battery::parse("full"), Battery::parse("light"), Battery::parse("x")),
            (Battery::Pause, Battery::Full, Battery::Light, Battery::Light)
        );
    }

    #[test]
    fn looks_at_this_pc() {
        let mut g = Gate { idle_after: Some(Duration::ZERO), away: Some(Duration::ZERO), ..Default::default() };
        let _ = g.check();
        std::thread::sleep(Duration::from_millis(50));
        let _ = g.check();
        assert!(g.last.is_some(), "the CPU times are read");
    }

    // Full screen, power and memory are read again only once HEAVY_EVERY has passed
    #[test]
    fn reads_the_heavy_parts_at_most_every_half_second() {
        let t = Instant::now();
        let mut g = Gate { heavy: Some((t, Heavy { full_screen: false, saver: false, battery: false, free_mem: 7 })), ..Default::default() };
        assert_eq!(g.heavy(t + HEAVY_EVERY - Duration::from_millis(1)).free_mem, 7, "the last read's");
        assert_ne!(g.heavy(t + HEAVY_EVERY).free_mem, 7, "read again");
        assert_eq!(g.heavy.map(|(at, _)| at), Some(t + HEAVY_EVERY));
    }
}
