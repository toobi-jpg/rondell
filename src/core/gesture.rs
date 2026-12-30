// Mouse gestures (docs/hotkeys-and-gestures.md): move the mouse in a recorded shape and a ring opens or a pill
// runs. The mouse hook keeps each move as the latest point (LATEST), and only while a gesture is set (ON: the user's, or
// the welcome practice's) and nothing else has the mouse (hook.rs decides); this module's worker (`gesture`) reads it
// every 10 ms while the mouse moves, keeps the last moves and checks the stretches that end now against each drawing
// (pure::gesture_match). Idle, it's blocked on the channel until the hook wakes it; it checks at most every 30 ms.
use std::{
    collections::VecDeque,
    sync::{
        atomic::{fence, AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use serde_json::Value;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use super::{hook::HookEvent, rings, send, spawn_job, CoreMsg};
use crate::{pure, store, win};

const GAP: u64 = 250; // ms without a move: the moves start over
const EVERY: Duration = Duration::from_millis(30); // at most one check per this much moving
const SAMPLE: Duration = Duration::from_millis(10); // while the mouse moves, the latest point is read this often
const COOLDOWN: u64 = 800; // ms after a match: its moves are dropped and nothing matches
const MS: (f64, f64) = (150.0, 4000.0);
const MARGIN: (f64, f64) = (5.0, 40.0); // % of the drawing's larger side
const MARGIN_DEFAULT: f64 = 20.0;

// Whose gesture matched (HookEvent::Gesture)
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Pill(String), // runs, as for its own hotkey
    Ring(String), // opens for clicking
    Any,          // the global one: the ring the rules pick opens for clicking
}

// A gesture as the worker checks it: its drawing (pure::gesture_shape) and whose it is
struct Gesture {
    target: Target,
    shape: Vec<(f32, f32)>,
    closed: bool,
    ms: u64,
    margin: f32,              // in parts of the larger side
    time: (f32, f32),         // how long a stroke may take, ms (pure::gesture_time_window)
    spans: Vec<f32>,          // the stretches checked, in parts of ms (pure::gesture_spans)
    size: Option<(f32, f32)>, // with Size on: the recorded size (pure::gesture_size_ok) and its margin in %
}

// The monitor a point is on: its whole height in px (not the work area) and its scale (DPI / 96). The process is per-monitor
// DPI aware (rondell.exe.manifest, main.rs), so the hook's points and the monitor's rectangle are both physical pixels.
struct Screen(fn(f32, f32) -> (f32, f32));

impl Default for Screen {
    fn default() -> Self {
        Screen(|x, y| {
            let (r, scale) = win::monitor_full_at(x as i32, y as i32);
            ((r.bottom - r.top) as f32, scale)
        })
    }
}

enum Feed {
    Wake,                           // the mouse moved while the worker wasn't sampling
    Set(Vec<Gesture>),              // the settings changed
    Practice(Option<Vec<Gesture>>), // the welcome practice's, while it's on
}

static ON: AtomicBool = AtomicBool::new(false); // a gesture is set: the hook hands the moves over
static RUNNING: AtomicBool = AtomicBool::new(false);
static USER: AtomicBool = AtomicBool::new(false); // the user's settings have a gesture
static OWN: AtomicBool = AtomicBool::new(false); // the welcome practice's settings have one
static FEED: OnceLock<(Sender<Feed>, Mutex<Receiver<Feed>>)> = OnceLock::new();
static LATEST: Latest = Latest::new();
static SAMPLING: AtomicBool = AtomicBool::new(false); // the worker reads LATEST on its own: no wake needed

// The hook's latest move. (x, y, time) is 12 bytes, more than one atomic holds, so it's a seqlock with one writer (the
// hook thread): the sequence is odd while a write is under way, and a read that saw it odd or changed reads again. The
// sequence also tells the worker whether the point is new.
struct Latest {
    seq: AtomicU64,
    xy: AtomicU64, // x, y as u32 halves
    time: AtomicU32,
}

impl Latest {
    const fn new() -> Self {
        Latest { seq: AtomicU64::new(0), xy: AtomicU64::new(0), time: AtomicU32::new(0) }
    }

    // One writer only: no lock, no wait, no allocation (N18)
    fn put(&self, x: i32, y: i32, time: u32) {
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        self.xy.store(((x as u32 as u64) << 32) | y as u32 as u64, Ordering::Relaxed);
        self.time.store(time, Ordering::Relaxed);
        self.seq.store(s + 2, Ordering::Release);
    }

    // (sequence, x, y, time); spins only while a write of a few stores is under way
    fn get(&self) -> (u64, i32, i32, u32) {
        loop {
            let s = self.seq.load(Ordering::Acquire);
            let xy = self.xy.load(Ordering::Relaxed);
            let time = self.time.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            if s & 1 == 0 && self.seq.load(Ordering::Relaxed) == s {
                return (s, (xy >> 32) as u32 as i32, xy as u32 as i32, time);
            }
            std::hint::spin_loop();
        }
    }
}

fn feed_channel() -> &'static (Sender<Feed>, Mutex<Receiver<Feed>>) {
    FEED.get_or_init(|| {
        let (tx, rx) = channel();
        (tx, Mutex::new(rx))
    })
}

pub(super) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

// The welcome practice's settings (UiEvent::Practice, a settings change while it's on; None: it's off): their gestures
// count over our own windows only, in place of the user's there; another app still gets only the user's
pub(super) fn practice(settings: Option<&Value>) {
    let set = settings.map(gestures);
    OWN.store(set.as_ref().is_some_and(|g| !g.is_empty()), Ordering::Release);
    hand(Feed::Practice(set));
}

// A drawing that counts as a gesture (the practice takes the stock one in place of none)
pub(super) fn is_set(g: &Value) -> bool {
    gesture(Target::Any, g).is_some()
}

// The hook thread, for a move (MSLLHOOKSTRUCT's time): never blocks. The point is stored; the worker is woken only when
// it isn't sampling already
pub(super) fn feed(x: i32, y: i32, time: u32) {
    if let Some((tx, _)) = FEED.get() {
        crate::perf::count("gesture.move");
        LATEST.put(x, y, time);
        // Paired with the worker's before it sleeps: either it reads this point or this sees SAMPLING cleared
        fence(Ordering::SeqCst);
        if !SAMPLING.load(Ordering::Relaxed) && !SAMPLING.swap(true, Ordering::Relaxed) {
            let _ = tx.send(Feed::Wake);
        }
    }
}

// The settings changed (hook::apply): the gestures are rebuilt, and the worker starts with the first one
pub(super) fn apply(settings: &Value) {
    let gestures = gestures(settings);
    USER.store(!gestures.is_empty(), Ordering::Release);
    hand(Feed::Set(gestures));
}

// Hands the worker a set (UI thread); the hook feeds it while either set has a gesture
fn hand(set: Feed) {
    let any = USER.load(Ordering::Acquire) || OWN.load(Ordering::Acquire);
    let _ = feed_channel().0.send(set);
    if any && !RUNNING.swap(true, Ordering::AcqRel) && !spawn_job("gesture", work) {
        RUNNING.store(false, Ordering::Release);
        return;
    }
    ON.store(any, Ordering::Release);
}

// Pills' gestures first, then rings' (each in their order), then the global one; a drawing of fewer than 2 points (or
// no length) is none
fn gestures(settings: &Value) -> Vec<Gesture> {
    let rings = settings["rings"].as_array().into_iter().flatten().filter(|r| !rings::is_off(r)); // (an off ring's and its pills' are none)
    let id = |v: &Value| v["id"].as_str().map(str::to_string);
    let pills = rings.clone().filter_map(|r| r["pills"].as_array()).flatten().filter_map(|p| Some((Target::Pill(id(p)?), &p["gesture"])));
    let own = rings.filter_map(|r| Some((Target::Ring(id(r)?), &r["gesture"])));
    pills.chain(own).chain([(Target::Any, &settings["gesture"])]).filter_map(|(target, g)| gesture(target, g)).collect()
}

fn gesture(target: Target, g: &Value) -> Option<Gesture> {
    let points: Vec<(f32, f32)> = g["points"].as_array()?.iter().filter_map(|p| Some((p.get(0)?.as_f64()? as f32, p.get(1)?.as_f64()? as f32))).collect();
    let shape = pure::gesture_shape(&points)?;
    let ms = g["ms"].as_f64().unwrap_or(0.0).clamp(MS.0, MS.1) as u64;
    let margin = (g["margin"].as_f64().unwrap_or(MARGIN_DEFAULT).clamp(MARGIN.0, MARGIN.1) / 100.0) as f32;
    // an older gesture has neither: the time margin its fixed stretches came to, size off
    let pct = |k: &str, (lo, hi, def): (f32, f32, f32)| g[k].as_f64().map_or(def, |v| (v as f32).clamp(lo, hi));
    let t = pct("timeMargin", pure::GESTURE_TIME);
    let size = g["size"].as_f64().map(|s| s.clamp(0.0, 1.0) as f32).filter(|s| g["useSize"] == true && *s > 0.0);
    Some(Gesture {
        target,
        closed: pure::gesture_closed(&shape),
        shape,
        ms,
        margin,
        time: pure::gesture_time_window(ms as f32, t),
        spans: pure::gesture_spans(t),
        size: size.map(|s| (s, pct("sizeMargin", pure::GESTURE_SIZE))),
    })
}

fn work() {
    // A panic ends the worker: the hook stops sending until the next settings change starts it again
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            // RUNNING first: an apply meanwhile then starts a new worker, never leaves ON set with none reading
            RUNNING.store(false, Ordering::Release);
            ON.store(false, Ordering::Release);
        }
    }
    let _running = Running;
    let rx = feed_channel().1.lock().unwrap_or_else(|e| e.into_inner());
    let mut watch = Watch::default();
    let mut clock = Clock::default();
    let mut due: Option<Instant> = None; // moves not checked yet: when the check runs
    let mut checked = Instant::now();
    // Sampling from the start, whatever SAMPLING a worker before this one left: its first stop clears it safely
    let mut sampling = true;
    let mut tick = Instant::now(); // the next read of LATEST
    let mut seen = 0; // the sequence of the last point read
    let mut fresh = Instant::now(); // when the last new point was read
    loop {
        let got = if sampling {
            let at = due.map_or(tick, |d| d.min(tick));
            rx.recv_timeout(at.saturating_duration_since(Instant::now()))
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        crate::perf::count("gesture.wake");
        match got {
            Ok(Feed::Set(g)) => {
                watch.set(g);
                due = None;
            }
            Ok(Feed::Practice(p)) => {
                watch.set_practice(p);
                due = None;
            }
            Ok(Feed::Wake) if !sampling => {
                sampling = true;
                tick = Instant::now();
            }
            Ok(Feed::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if sampling && Instant::now() >= tick {
            tick = Instant::now() + SAMPLE;
            let (seq, x, y, time) = LATEST.get();
            if seq != seen {
                seen = seq;
                fresh = Instant::now();
                if watch.moved(x, y, clock.at(time)) && due.is_none() {
                    due = Some(checked + EVERY);
                }
            }
        }
        if due.is_some_and(|at| Instant::now() >= at) {
            due = None;
            checked = Instant::now();
            // Not while Rondell's own window is in front (Settings while a gesture is recorded), nor in an app Rondell stays
            // out of (a full-screen one with fullScreenAside; excludedApps; for a ring's own gesture its notApps, or an app
            // none of its rules is for: rings::own_out): no copy
            // is sent there. The welcome practice's gestures are drawn over its own window (set_for).
            let fg = unsafe { GetForegroundWindow() };
            if let Some((target, from)) = watch.check(win::is_own(fg)) {
                let app = win::process_image(fg).and_then(|p| pure::exe_name(&p)).unwrap_or_default();
                let ring = match &target {
                    Target::Ring(r) => Some(r.as_str()),
                    _ => None,
                };
                let settings = store::snapshot();
                let aside = settings["fullScreenAside"] != false && win::fg_full_screen();
                if !aside && !rings::stays_out(&settings, ring, &app) && !ring.is_some_and(|r| rings::own_out(&settings, r, &app)) {
                    send(CoreMsg::Hook(HookEvent::Gesture { target, from }));
                }
            }
        }
        // No new point for GAP: the moves would start over anyway, and the last check (due, at most EVERY after the last
        // point) has run. SAMPLING is cleared before the sequence is read again (the hook's fence pairs with this one),
        // so a move in between is either read here or wakes the worker.
        if sampling && due.is_none() && fresh.elapsed() >= Duration::from_millis(GAP) {
            SAMPLING.store(false, Ordering::Relaxed);
            fence(Ordering::SeqCst);
            if LATEST.seq.load(Ordering::Relaxed) == seen {
                sampling = false;
            } else {
                SAMPLING.store(true, Ordering::Relaxed);
            }
        }
    }
}

// The moves' tick counts (ms, wrapping after 49 days) as a clock that only goes forward
#[derive(Default)]
struct Clock {
    last: Option<u32>,
    now: u64,
}

impl Clock {
    fn at(&mut self, time: u32) -> u64 {
        match self.last {
            Some(last) if (time.wrapping_sub(last) as i32) <= 0 => {}
            Some(last) => {
                self.now += time.wrapping_sub(last) as u64;
                self.last = Some(time);
            }
            None => self.last = Some(time),
        }
        self.now
    }
}

// The set a check uses: over our own windows only the welcome practice's while it's on (none else: Settings while a
// gesture is recorded), over another app only the user's, so the practice's stock circle never opens a ring there
fn set_for<'a>(own: bool, practice: Option<&'a [Gesture]>, user: &'a [Gesture]) -> &'a [Gesture] {
    if own {
        practice.unwrap_or_default()
    } else {
        user
    }
}

// The gestures and the last moves (x, y, ms)
#[derive(Default)]
struct Watch {
    gestures: Vec<Gesture>,
    practice: Option<Vec<Gesture>>, // the welcome practice's (set_for)
    moves: VecDeque<(f32, f32, u64)>,
    keep: u64,        // ms of moves kept: the longest stretch any gesture checks
    quiet_until: u64, // the cooldown after a match
    screen: Screen,
}

impl Watch {
    fn new(gestures: Vec<Gesture>, practice: Option<Vec<Gesture>>) -> Self {
        let keep = gestures.iter().chain(practice.iter().flatten()).map(|g| g.time.1.ceil() as u64).max().unwrap_or(0);
        Watch { gestures, practice, keep, ..Default::default() }
    }

    // The user's set changed (Feed::Set): the practice's stays, so a settings change during it keeps its circle
    fn set(&mut self, gestures: Vec<Gesture>) {
        *self = Watch::new(gestures, self.practice.take());
    }

    // The practice's set changed or it ended (Feed::Practice): the user's stays
    fn set_practice(&mut self, practice: Option<Vec<Gesture>>) {
        *self = Watch::new(std::mem::take(&mut self.gestures), practice);
    }

    // A move at `t`; false when there's nothing to check (no gesture, the cooldown)
    fn moved(&mut self, x: i32, y: i32, t: u64) -> bool {
        if self.keep == 0 || t < self.quiet_until {
            return false;
        }
        if self.moves.back().is_some_and(|m| t - m.2 >= GAP) {
            self.moves.clear();
        }
        self.moves.push_back((x as f32, y as f32, t));
        while self.moves.front().is_some_and(|m| t - m.2 > self.keep) {
            self.moves.pop_front();
        }
        true
    }

    // The first gesture of the set for the window in front (`own`: ours, set_for) a stretch of moves ending now matches:
    // whose it is; its moves are dropped and the cooldown starts. Each gesture checks its spans × its ms (no further back
    // than the moves go); a stretch must take as long as its time window allows, be at least GESTURE_MIN_PX at its start
    // monitor's DPI, and with Size on be the recorded size. With it, the matched stretch's first point (the press's `at`).
    fn check(&mut self, own: bool) -> Option<(Target, (i32, i32))> {
        let now = self.moves.back()?.2;
        let mut began = (0, 0);
        let found = set_for(own, self.practice.as_deref(), &self.gestures).iter().find(|g| {
            let mut tried = usize::MAX;
            g.spans.iter().any(|f| {
                let from = now.saturating_sub((g.ms as f32 * f).ceil() as u64);
                let start = self.moves.partition_point(|m| m.2 < from);
                if start == tried {
                    return false;
                }
                tried = start;
                let took = (now - self.moves[start].2) as f32;
                // whole ms either way: the shortest span reaches back to ceil(ms / k)
                if took < g.time.0.floor() || took > g.time.1.ceil() {
                    return false;
                }
                let points: Vec<(f32, f32)> = self.moves.range(start..).map(|m| (m.0, m.1)).collect();
                let (height, scale) = (self.screen.0)(points[0].0, points[0].1);
                let px = pure::gesture_size(&points);
                began = (points[0].0 as i32, points[0].1 as i32);
                px >= pure::GESTURE_MIN_PX * scale
                    && g.size.is_none_or(|(s, m)| pure::gesture_size_ok(s, px / height, m))
                    && pure::gesture_shape(&points).is_some_and(|s| pure::gesture_match(&g.shape, &s, g.margin, g.closed))
            })
        })?;
        let target = found.target.clone();
        self.moves.clear();
        self.quiet_until = now + COOLDOWN;
        Some((target, began))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // A circle of radius r around (cx, cy) as `n` moves from `t0`, `ms` long
    fn circle(cx: f32, cy: f32, r: f32, n: usize, t0: u64, ms: u64) -> Vec<(i32, i32, u64)> {
        (0..=n)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                ((cx + r * a.cos()) as i32, (cy + r * a.sin()) as i32, t0 + ms * i as u64 / n as u64)
            })
            .collect()
    }

    fn drawing() -> Value {
        let points: Vec<Value> = circle(500.0, 500.0, 500.0, 63, 0, 0).iter().map(|&(x, y, _)| json!([x, y])).collect();
        json!({"points": points, "ms": 900, "margin": 20})
    }

    #[test]
    fn gestures_from_settings() {
        let s = json!({
            "rings": [{"id": "a", "gesture": drawing()}, {"id": "b"}, {"id": "c", "gesture": {"points": [[1, 2]], "ms": 900}}],
            "gesture": {"points": [[0, 0], [1000, 0], "x"], "ms": 99999, "margin": 1},
        });
        let g = gestures(&s);
        assert_eq!(g.iter().map(|g| g.target.clone()).collect::<Vec<_>>(), [Target::Ring("a".into()), Target::Any]);
        assert_eq!((g[0].ms, g[0].margin, g[0].closed), (900, 0.2, true));
        assert_eq!((g[1].ms, g[1].margin, g[1].closed), (4000, 0.05, false));
        assert!(gestures(&json!({"gesture": {"points": [], "ms": 0, "margin": 20}})).is_empty());
        assert_eq!(gesture(Target::Any, &json!({"points": [[0, 0], [9, 9]]})).map(|g| (g.ms, g.margin)), Some((150, 0.2)));
    }

    #[test]
    fn an_off_ring_and_its_pills_have_no_gesture() {
        let s = json!({"rings": [
            {"id": "a", "off": true, "gesture": drawing(), "pills": [{"id": "p1", "gesture": drawing()}]},
            {"id": "b", "off": false, "gesture": drawing(), "pills": [{"id": "p2", "gesture": drawing()}]},
        ]});
        let targets: Vec<Target> = gestures(&s).into_iter().map(|g| g.target).collect();
        assert_eq!(targets, [Target::Pill("p2".into()), Target::Ring("b".into())]);
    }

    #[test]
    fn pills_then_rings_then_the_global_one() {
        let s = json!({
            "rings": [
                {"id": "a", "gesture": drawing(), "pills": [{"id": "p1"}, {"id": "p2", "gesture": drawing()}]},
                {"id": "b", "gesture": drawing(), "pills": [{"id": "p3", "gesture": drawing()}, {"gesture": drawing()}]},
            ],
            "gesture": drawing(),
        });
        let order: Vec<Target> = gestures(&s).into_iter().map(|g| g.target).collect();
        let (pill, ring) = (|p: &str| Target::Pill(p.into()), |r: &str| Target::Ring(r.into()));
        assert_eq!(order, [pill("p2"), pill("p3"), ring("a"), ring("b"), Target::Any]);
        // The same drawing for all: the first pill's wins
        let mut w = watch(&s);
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 90, 4000, 900)), Some(pill("p2")));
    }

    // A watch on a 1080 px monitor at 100 %, and from x = 3000 on, a 2160 px one at 200 % (a 4K screen of the same size)
    fn watch(settings: &Value) -> Watch {
        Watch { screen: Screen(|x, _| if x < 3000.0 { (1080.0, 1.0) } else { (2160.0, 2.0) }), ..Watch::new(gestures(settings), None) }
    }

    fn with(extra: Value) -> Value {
        let mut d = drawing();
        d.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        json!({"gesture": d})
    }

    #[test]
    fn an_older_gesture_matches_as_before() {
        let g = gesture(Target::Any, &drawing()).unwrap();
        assert_eq!((g.time, g.size), ((562.5, 1440.0), None));
        let spans: Vec<f32> = g.spans.iter().map(|s| (s * 1000.0).round() / 1000.0).collect();
        assert_eq!(spans, [0.625, 0.791, 1.0, 1.265, 1.6]);
        // Size on without a recorded size, or a size with Size off: no size check
        assert_eq!(gesture(Target::Any, &with(json!({"useSize": true}))["gesture"]).unwrap().size, None);
        assert_eq!(gesture(Target::Any, &with(json!({"size": 0.3}))["gesture"]).unwrap().size, None);
        assert_eq!(gesture(Target::Any, &with(json!({"useSize": true, "size": 0.3, "sizeMargin": 500}))["gesture"]).unwrap().size, Some((0.3, 100.0)));
        // every span step is at most 27 % at the widest margin
        let wide = pure::gesture_spans(100.0);
        assert!((wide[0] - 0.5).abs() < 1e-4 && (wide[wide.len() - 1] - 2.0).abs() < 1e-4 && wide.windows(2).all(|p| p[1] / p[0] <= 1.27 + 1e-4));
    }

    #[test]
    fn a_stroke_must_take_as_long_as_the_time_margin_allows() {
        // 900 ms at 60 %: 563-1440 ms. Each stroke starts after a pause, so only its own moves are checked
        let mut w = watch(&with(json!({"timeMargin": 60})));
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 40, 1000, 400)), None); // too fast
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 90, 3000, 1400)), Some(Target::Any));
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 90, 7000, 1700)), None); // too slow
                                                                                    // At 100 %: 450-1800 ms
        let mut w = watch(&with(json!({"timeMargin": 100})));
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 90, 1000, 1700)), Some(Target::Any));
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 50, 5000, 500)), Some(Target::Any));
    }

    #[test]
    fn size_is_a_share_of_the_start_monitors_height() {
        // Recorded at 0.3 of the monitor's height, ±50 %: 0.2-0.45
        let mut w = watch(&with(json!({"useSize": true, "size": 0.3, "sizeMargin": 50})));
        assert_eq!(run(&mut w, &circle(600.0, 500.0, 162.0, 90, 1000, 900)), Some(Target::Any)); // 324 of 1080 px
        assert_eq!(run(&mut w, &circle(3600.0, 900.0, 324.0, 90, 4000, 900)), Some(Target::Any)); // 648 of 2160 px: as big
        assert_eq!(run(&mut w, &circle(3600.0, 900.0, 162.0, 90, 7000, 900)), None); // 324 of 2160 px: half as big
        assert_eq!(run(&mut w, &circle(600.0, 500.0, 300.0, 90, 10000, 900)), None); // 0.56 of 1080
                                                                                     // Size off: any size from the least on, and the least scales with the start monitor's DPI (60 px at 100 %)
        let mut w = watch(&with(json!({})));
        assert_eq!(run(&mut w, &circle(600.0, 500.0, 40.0, 90, 1000, 900)), Some(Target::Any)); // 80 px ≥ 60
        assert_eq!(run(&mut w, &circle(3600.0, 900.0, 40.0, 90, 4000, 900)), None); // 80 px < 120 at 200 %
        assert_eq!(run(&mut w, &circle(3600.0, 900.0, 300.0, 90, 7000, 900)), Some(Target::Any));
    }

    // The hook's points and GetMonitorInfo's rectangles are in one unit (physical pixels) only in a per-monitor DPI aware
    // process: the size share relies on it
    #[test]
    fn the_exe_is_per_monitor_dpi_aware() {
        let manifest = include_str!("../../assets/rondell.exe.manifest");
        assert!(manifest.contains(">PerMonitorV2<") && manifest.contains(">true/pm<"));
        assert!(include_str!("../main.rs").contains("SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)"));
    }

    // The moves (10 ms apart) with a check every third one and after the last, as the worker's throttle does: the first
    // match (over another app; `run_on` with `own` over ours)
    fn run(w: &mut Watch, moves: &[(i32, i32, u64)]) -> Option<Target> {
        run_on(w, false, moves)
    }

    fn run_on(w: &mut Watch, own: bool, moves: &[(i32, i32, u64)]) -> Option<Target> {
        moves
            .iter()
            .enumerate()
            .find_map(|(i, &(x, y, t))| (w.moved(x, y, t) && (i % 3 == 2 || i == moves.len() - 1)).then(|| w.check(own)).flatten().map(|(t, _)| t))
    }

    // Over our own windows only the practice's set, while it's on; over another app only the user's
    #[test]
    fn the_practice_set_is_only_for_our_own_windows() {
        let (user, practice) = (gestures(&json!({"rings": [{"id": "mine", "gesture": drawing()}]})), gestures(&json!({"gesture": drawing()})));
        let targets = |s: &[Gesture]| s.iter().map(|g| g.target.clone()).collect::<Vec<_>>();
        assert_eq!(targets(set_for(true, Some(&practice[..]), &user)), [Target::Any], "ours, practice on: the practice's");
        assert_eq!(targets(set_for(false, Some(&practice[..]), &user)), [Target::Ring("mine".into())], "another app: the user's");
        assert_eq!(targets(set_for(false, None, &user)), [Target::Ring("mine".into())], "practice off: the user's");
        assert!(set_for(true, None, &user).is_empty(), "ours, practice off: none (Settings while recording)");
    }

    // A user without a gesture: the welcome practice's copy has the stock circle, so its beat's clockwise circle opens a
    // ring over the welcome window, and the same circle over another app opens nothing
    #[test]
    fn the_practice_circle_opens_only_over_our_own_windows() {
        let d: Value = serde_json::from_str(include_str!("../../Rondell.defaults.json")).unwrap();
        let user = json!({"rings": [], "gesture": {"points": [], "ms": 0, "margin": 20}});
        let practice = gestures(&super::super::practice_settings(&user, &d));
        let mut w = Watch { screen: Screen(|_, _| (1080.0, 1.0)), ..Watch::new(gestures(&user), Some(practice)) };
        assert_eq!(run_on(&mut w, true, &circle(800.0, 500.0, 140.0, 90, 1000, 900)), Some(Target::Any));
        assert_eq!(run_on(&mut w, false, &circle(800.0, 500.0, 140.0, 90, 4000, 900)), None);
        // practice off: nothing anywhere
        let mut w = Watch { screen: Screen(|_, _| (1080.0, 1.0)), ..Watch::new(gestures(&user), None) };
        assert!(!w.moved(800, 500, 1000));
        assert_eq!(run_on(&mut w, true, &circle(800.0, 500.0, 140.0, 90, 1000, 900)), None);
    }

    // The user's set (a ring "mine") and the practice's stock circle, as the worker gets them
    fn feeds() -> (Vec<Gesture>, Vec<Gesture>) {
        let d: Value = serde_json::from_str(include_str!("../../Rondell.defaults.json")).unwrap();
        let user = json!({"rings": [{"id": "mine", "gesture": drawing()}], "gesture": {"points": [], "ms": 0, "margin": 20}});
        (gestures(&user), gestures(&super::super::practice_settings(&json!({"rings": [], "gesture": {}}), &d)))
    }

    // What a circle opens over our own window and over another app, after the worker took its feeds
    fn opens(w: &mut Watch) -> (Option<Target>, Option<Target>) {
        w.screen = Screen(|_, _| (1080.0, 1.0));
        let own = run_on(w, true, &circle(800.0, 500.0, 140.0, 90, 1000, 900));
        (own, run_on(w, false, &circle(800.0, 500.0, 140.0, 90, 4000, 900)))
    }

    // A settings change during the welcome practice keeps its circle, in either order
    #[test]
    fn a_settings_change_keeps_the_practice_set_and_the_practice_keeps_the_users() {
        let mine = Some(Target::Ring("mine".into()));
        let (user, practice) = feeds();
        let mut w = Watch::default();
        w.set(user);
        w.set_practice(Some(practice));
        assert_eq!(opens(&mut w), (Some(Target::Any), mine.clone()), "Set, then Practice");
        let (user, practice) = feeds();
        let mut w = Watch::default();
        w.set_practice(Some(practice));
        w.set(user);
        assert_eq!(opens(&mut w), (Some(Target::Any), mine), "Practice, then Set");
    }

    // The practice ending drops only its set: the user's still opens over another app, nothing over ours
    #[test]
    fn the_practice_ending_keeps_the_users_set() {
        let (user, practice) = feeds();
        let mut w = Watch::default();
        w.set_practice(Some(practice));
        w.set(user);
        w.set_practice(None);
        assert_eq!(opens(&mut w), (None, Some(Target::Ring("mine".into()))));
    }

    #[test]
    fn a_circle_drawn_after_other_moves_matches_once() {
        let mut w = watch(&json!({"rings": [{"id": "x"}], "gesture": drawing()}));
        // Moving to where the circle starts, then the circle, a little faster than recorded
        let wander: Vec<_> = (0..50).map(|i| (100 + i * 4, 800, 1000 + i as u64 * 10)).collect();
        assert_eq!(run(&mut w, &wander), None);
        assert_eq!(run(&mut w, &circle(206.0, 800.0, 90.0, 75, 1500, 750)), Some(Target::Any));
        // The cooldown drops the moves; then a circle drawn after a pause matches again
        assert!(!w.moved(400, 400, 2300) && w.moves.is_empty());
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 90, 4000, 900)), Some(Target::Any));
        // Too small, or a line: no
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 20.0, 90, 8000, 900)), None);
        assert_eq!(run(&mut w, &wander.iter().map(|&(x, y, t)| (x, y, t + 9000)).collect::<Vec<_>>()), None);
        // A ring's gesture is checked first
        let mut w = watch(&json!({"rings": [{"id": "x", "gesture": drawing()}], "gesture": drawing()}));
        assert_eq!(run(&mut w, &circle(600.0, 400.0, 90.0, 90, 4000, 900)), Some(Target::Ring("x".into())));
    }

    // The stock global gesture (Rondell.defaults.json) is a clockwise circle: one of another size, start and pace matches;
    // an anticlockwise one or a straight swipe doesn't
    #[test]
    fn the_stock_gesture_is_a_clockwise_circle() {
        let d: Value = serde_json::from_str(include_str!("../../Rondell.defaults.json")).unwrap();
        let g = gesture(Target::Any, &d["gesture"]).unwrap();
        assert_eq!((g.ms, g.margin, g.closed, g.size, g.time), (700, 0.25, true, None, (350.0, 1400.0)));
        // A turn of radius r from angle `from` (+1 clockwise on screen, -1 anticlockwise), `ms` long, moves 10 ms apart
        let turn = |r: f32, from: f32, dir: f32, t0: u64, ms: u64| -> Vec<(i32, i32, u64)> {
            let n = ms / 10;
            (0..=n)
                .map(|i| {
                    let a = from + dir * std::f32::consts::TAU * i as f32 / n as f32;
                    ((800.0 + r * a.cos()) as i32, (500.0 + r * a.sin()) as i32, t0 + i * 10)
                })
                .collect()
        };
        let fits = |moves: &[(i32, i32, u64)]| {
            let points: Vec<(f32, f32)> = moves.iter().map(|&(x, y, _)| (x as f32, y as f32)).collect();
            pure::gesture_shape(&points).is_some_and(|s| pure::gesture_match(&g.shape, &s, g.margin, g.closed))
        };
        assert!(fits(&turn(140.0, 2.0, 1.0, 0, 900)));
        assert!(!fits(&turn(140.0, 2.0, -1.0, 0, 900)));
        let swipe: Vec<_> = (0..60).map(|i| (300 + i * 8, 400 + i * 2, i as u64 * 10)).collect();
        assert!(!fits(&swipe));
        // and as the worker sees it, each stroke after a pause
        let mut w = watch(&json!({"gesture": d["gesture"]}));
        assert_eq!(run(&mut w, &turn(140.0, 2.0, 1.0, 1000, 900)), Some(Target::Any));
        assert_eq!(run(&mut w, &turn(220.0, 4.5, 1.0, 4000, 500)), Some(Target::Any));
        assert_eq!(run(&mut w, &turn(140.0, 2.0, -1.0, 7000, 900)), None);
        assert_eq!(run(&mut w, &swipe.iter().map(|&(x, y, t)| (x, y, t + 10000)).collect::<Vec<_>>()), None);
    }

    // What the worker reads of a stream of moves: the latest one at each tick `step` ms apart (the first `phase` ms in),
    // and the last
    fn sampled(moves: &[(i32, i32, u64)], step: u64, phase: u64) -> Vec<(i32, i32, u64)> {
        let (t0, end) = (moves[0].2, moves[moves.len() - 1].2);
        let mut read: Vec<_> = (0..).map(|k| t0 + phase + k * step).take_while(|&t| t <= end).map(|t| moves[moves.partition_point(|m| m.2 <= t) - 1]).collect();
        if read.last() != moves.last() {
            read.push(moves[moves.len() - 1]);
        }
        read
    }

    // The hook keeps only the latest move: the stock circle from a 1 kHz mouse, at its pace and 30 % faster or slower,
    // matches as the worker samples it, whatever the ticks' phase; a straight swipe doesn't
    #[test]
    fn the_stock_circle_matches_as_sampled_from_a_1khz_stream() {
        let d: Value = serde_json::from_str(include_str!("../../Rondell.defaults.json")).unwrap();
        // A clockwise turn of radius 140 from angle 2, one move a ms
        let turn = |t0: u64, ms: u64| -> Vec<(i32, i32, u64)> {
            (0..=ms)
                .map(|i| {
                    let a = 2.0 + std::f32::consts::TAU * i as f32 / ms as f32;
                    ((800.0 + 140.0 * a.cos()) as i32, (500.0 + 140.0 * a.sin()) as i32, t0 + i)
                })
                .collect()
        };
        let mut w = watch(&json!({"gesture": d["gesture"]}));
        let mut t0 = 1000;
        // 10 ms as asked, 16 ms as Windows' default timer tick stretches the wait
        for step in [10, 16] {
            for ms in [700, 490, 910] {
                for phase in [0, 3, 9] {
                    assert_eq!(run(&mut w, &sampled(&turn(t0, ms), step, phase)), Some(Target::Any), "{ms} ms, every {step} ms, phase {phase}");
                    t0 += 3000;
                }
            }
        }
        let swipe: Vec<_> = (0..=700).map(|i| (300 + i * 4 / 5, 400 + i / 5, t0 + i as u64)).collect();
        assert_eq!(run(&mut w, &sampled(&swipe, 10, 0)), None);
    }

    // One writer, one reader: every read is a point the writer stored whole, and the sequence only goes up
    #[test]
    fn the_latest_point_is_never_torn() {
        const N: i32 = 200_000;
        let latest = Latest::new();
        std::thread::scope(|s| {
            s.spawn(|| {
                for i in 1..=N {
                    latest.put(i, -i, i as u32 * 3);
                }
            });
            let mut last = 0;
            loop {
                let (seq, x, y, time) = latest.get();
                assert!(seq >= last && seq == x as u64 * 2, "seq {seq} after {last}, x {x}");
                assert_eq!((y, time), (-x, x as u32 * 3));
                last = seq;
                if x == N {
                    break;
                }
            }
        });
    }

    // The cases the Settings page's port of the match (settings/shortcuts.js gestureMatch, tests/shortcuts.test.js) judges too
    #[test]
    fn shared_gesture_cases() {
        let file: Value = serde_json::from_str(include_str!("../../tests/fixtures/gesture-cases.json")).unwrap();
        for c in file["cases"].as_array().unwrap() {
            let g = gesture(Target::Any, &c["drawing"]).unwrap();
            let stroke: Vec<(f32, f32)> =
                c["stroke"].as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap() as f32, p[1].as_f64().unwrap() as f32)).collect();
            let s = pure::gesture_shape(&stroke).unwrap();
            assert_eq!(pure::gesture_match(&g.shape, &s, g.margin, g.closed), c["match"] == true, "{}", c["name"]);
        }
        // the time window and the size check (settings/shortcuts.js gestureTimeWindow, gestureSizeOk)
        for c in file["times"].as_array().unwrap() {
            let (lo, hi) = pure::gesture_time_window(c["ms"].as_f64().unwrap() as f32, c["timeMargin"].as_f64().unwrap() as f32);
            let took = c["took"].as_f64().unwrap() as f32;
            assert_eq!(took >= lo && took <= hi, c["match"] == true, "time {c}");
        }
        for c in file["sizes"].as_array().unwrap() {
            let f = |k: &str| c[k].as_f64().unwrap() as f32;
            assert_eq!(pure::gesture_size_ok(f("size"), f("got"), f("sizeMargin")), c["match"] == true, "size {c}");
        }
    }

    #[test]
    fn the_clock_goes_forward() {
        let mut c = Clock::default();
        assert_eq!((c.at(u32::MAX - 5), c.at(4), c.at(2), c.at(14)), (0, 10, 10, 20));
    }
}
