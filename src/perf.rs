// Wake-up counters for measuring CPU while idle. Off unless RONDELL_PERF=1 when Rondell starts; then once a second
// rondell.log gets `perf <name> n=<count>` per counter that moved, spans with `p50=<µs>us p95=<µs>us` too. Off, a call
// is one relaxed load. On, it's lock-free and allocation-free: the mouse hook counts too (N18). Names are code
// literals, never the user's text (N3).
use std::{
    sync::atomic::{
        AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicU8, AtomicUsize,
        Ordering::{Acquire, Relaxed, Release},
    },
    time::{Duration, Instant},
};

static ON: AtomicBool = AtomicBool::new(false);
static TABLE: Table = Table::new();

const SLOTS: usize = 128;
// Durations in µs on a log scale: 8 buckets an octave from 1 µs to 2^24 µs (~16.8 s), the ends clamped. A percentile
// reads as its bucket's middle, within 1/16 (6.25%) of the nearest-rank sample.
const SHIFT: u32 = 3;
const SUB: usize = 1 << SHIFT;
const OCTAVES: usize = 24;
const BUCKETS: usize = SUB * OCTAVES;

const EMPTY: u8 = 0;
const CLAIMING: u8 = 1;
const READY: u8 = 2;

pub fn init() {
    if std::env::var_os("RONDELL_PERF").is_some_and(|v| v == "1") {
        ON.store(true, Relaxed);
        crate::core::spawn_job("perf", || loop {
            std::thread::sleep(Duration::from_secs(1));
            let lines = TABLE.drain();
            if !lines.is_empty() {
                // One open of the log a second, not one per counter
                crate::log(&lines.join("\n"));
            }
        });
    }
}

#[inline]
pub fn on() -> bool {
    ON.load(Relaxed)
}

#[inline]
pub fn count(name: &'static str) {
    if on() {
        TABLE.count(name);
    }
}

#[inline]
pub fn span(name: &'static str) -> Span {
    Span(on().then(|| (name, Instant::now())))
}

// Records how long it lived when dropped; off it holds nothing and the clock is never read
#[must_use]
pub struct Span(Option<(&'static str, Instant)>);

impl Drop for Span {
    fn drop(&mut self) {
        if let Some((name, start)) = self.0 {
            TABLE.time(name, start.elapsed());
        }
    }
}

struct Slot {
    state: AtomicU8,
    // The name's &'static str, written once before state turns READY
    ptr: AtomicPtr<u8>,
    len: AtomicUsize,
    n: AtomicU64,
    hist: [AtomicU32; BUCKETS],
}

impl Slot {
    const fn new() -> Self {
        Slot {
            state: AtomicU8::new(EMPTY),
            ptr: AtomicPtr::new(std::ptr::null_mut()),
            len: AtomicUsize::new(0),
            n: AtomicU64::new(0),
            hist: [const { AtomicU32::new(0) }; BUCKETS],
        }
    }

    // Only once READY (Acquire): ptr and len are then a &'static str's
    fn name(&self) -> &'static str {
        unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(self.ptr.load(Relaxed), self.len.load(Relaxed))) }
    }

    // One literal is one pointer; the same text at two call sites may not be
    fn is(&self, name: &str) -> bool {
        (self.ptr.load(Relaxed).cast_const() == name.as_ptr() && self.len.load(Relaxed) == name.len()) || self.name() == name
    }
}

struct Table([Slot; SLOTS]);

impl Table {
    const fn new() -> Self {
        Table([const { Slot::new() }; SLOTS])
    }

    // The name's slot, claimed on first use; None once all are taken. Slots fill in order, so the first empty one ends
    // the search. Two threads claiming one name at once may each get a slot: drain merges them
    fn slot(&self, name: &'static str) -> Option<&Slot> {
        for s in &self.0 {
            let mut state = s.state.load(Acquire);
            if state == EMPTY {
                match s.state.compare_exchange(EMPTY, CLAIMING, Acquire, Acquire) {
                    Ok(_) => {
                        s.ptr.store(name.as_ptr().cast_mut(), Relaxed);
                        s.len.store(name.len(), Relaxed);
                        s.state.store(READY, Release);
                        return Some(s);
                    }
                    Err(now) => state = now,
                }
            }
            if state == READY && s.is(name) {
                return Some(s);
            }
        }
        None
    }

    fn count(&self, name: &'static str) {
        if let Some(s) = self.slot(name) {
            s.n.fetch_add(1, Relaxed);
        }
    }

    fn time(&self, name: &'static str, took: Duration) {
        if let Some(s) = self.slot(name) {
            s.n.fetch_add(1, Relaxed);
            s.hist[bucket(took.as_micros() as u64)].fetch_add(1, Relaxed);
        }
    }

    // The counts since the last drain, zeroed as they're read: one line per name that moved, its slots merged
    fn drain(&self) -> Vec<String> {
        let mut seen: Vec<(&'static str, u64, [u64; BUCKETS])> = Vec::new();
        for s in &self.0 {
            if s.state.load(Acquire) != READY {
                continue;
            }
            let name = s.name();
            let i = match seen.iter().position(|e| e.0 == name) {
                Some(i) => i,
                None => {
                    seen.push((name, 0, [0; BUCKETS]));
                    seen.len() - 1
                }
            };
            seen[i].1 += s.n.swap(0, Relaxed);
            for (sum, b) in seen[i].2.iter_mut().zip(&s.hist) {
                // Untouched buckets aren't written: no cache line taken from the threads that count
                if b.load(Relaxed) != 0 {
                    *sum += b.swap(0, Relaxed) as u64;
                }
            }
        }
        seen.into_iter()
            .filter(|e| e.1 > 0)
            .map(|(name, n, hist)| {
                if hist.iter().any(|&h| h > 0) {
                    format!("perf {name} n={n} p50={}us p95={}us", percentile(&hist, 0.5), percentile(&hist, 0.95))
                } else {
                    format!("perf {name} n={n}")
                }
            })
            .collect()
    }
}

fn bucket(us: u64) -> usize {
    let us = us.clamp(1, (1 << OCTAVES) - 1);
    let octave = 63 - us.leading_zeros() as usize;
    octave * SUB + ((us << SHIFT >> octave) as usize - SUB)
}

fn middle(bucket: usize) -> f64 {
    let (octave, sub) = (bucket / SUB, bucket % SUB);
    ((SUB + sub) as f64 + 0.5) * (1u64 << octave) as f64 / SUB as f64
}

// Nearest rank, read as its bucket's middle
fn percentile(hist: &[u64], p: f64) -> u64 {
    let rank = ((hist.iter().sum::<u64>() as f64 * p).ceil() as u64).max(1);
    let mut seen = 0;
    for (b, &n) in hist.iter().enumerate() {
        seen += n;
        if seen >= rank {
            return middle(b).round() as u64;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: u64, want: u64) -> bool {
        (got as f64 - want as f64).abs() <= want as f64 / 16.0 + 0.5
    }

    fn number(line: &str, key: &str) -> u64 {
        let v = line.split(' ').find_map(|w| w.strip_prefix(key)).unwrap();
        v.trim_end_matches("us").parse().unwrap()
    }

    // Every duration lands in a bucket whose middle is within a sixteenth of it; the ends clamp
    #[test]
    fn a_bucket_holds_its_durations_within_a_sixteenth() {
        let mut us = 1u64;
        while us < 1 << OCTAVES {
            let b = bucket(us);
            assert!(b < BUCKETS);
            assert!((middle(b) - us as f64).abs() <= us as f64 / 16.0, "{us} µs reads as {}", middle(b));
            us += 1 + us / 37;
        }
        assert_eq!(bucket(0), bucket(1));
        assert_eq!(bucket(u64::MAX), BUCKETS - 1);
        assert!(bucket(1000) < bucket(1200));
    }

    // 100 spans of 0.1 ms .. 10 ms: the 50th and 95th, within the stated precision
    #[test]
    fn spans_give_median_and_95th_percentile() {
        let t = Table::new();
        for i in (1..=100u64).rev() {
            t.time("perf.test.span", Duration::from_micros(i * 100));
        }
        let lines = t.drain();
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert!(line.starts_with("perf perf.test.span n=100 p50="), "{line}");
        assert!(near(number(line, "p50="), 5000), "{line}");
        assert!(near(number(line, "p95="), 9500), "{line}");
        assert!(t.drain().is_empty(), "a drain zeroes what it read");
    }

    // One name keeps one slot, also as the same text at another address; two slots of one name (a lost claim race)
    // report as one line
    #[test]
    fn a_name_reuses_its_slot_and_duplicates_merge() {
        let t = Table::new();
        let copy: &'static str = String::from("perf.test.name").leak();
        t.count("perf.test.name");
        t.count("perf.test.name");
        t.count(copy);
        assert_eq!(t.0[1].state.load(Relaxed), EMPTY);
        assert_eq!(t.0[0].n.load(Relaxed), 3);
        t.count("perf.test.other");
        let dup = &t.0[2];
        dup.ptr.store(copy.as_ptr().cast_mut(), Relaxed);
        dup.len.store(copy.len(), Relaxed);
        dup.state.store(READY, Release);
        dup.n.store(2, Relaxed);
        assert_eq!(t.drain(), ["perf perf.test.name n=5", "perf perf.test.other n=1"]);
    }

    // A full table drops new names and keeps counting the ones it has
    #[test]
    fn a_full_table_drops_new_names() {
        let t = Table::new();
        for i in 0..SLOTS {
            t.count(format!("perf.test.full{i}").leak());
        }
        t.count("perf.test.late");
        t.count("perf.test.full0");
        let lines = t.drain();
        assert_eq!(lines.len(), SLOTS);
        assert_eq!(lines[0], "perf perf.test.full0 n=2");
        assert!(!lines.iter().any(|l| l.contains("late")));
    }

    // Off (no test turns it on): no slot, no clock
    #[test]
    fn off_records_nothing() {
        assert!(!on());
        count("perf.test.off");
        let s = span("perf.test.off");
        assert!(s.0.is_none());
        drop(s);
        assert!(!TABLE.0.iter().any(|s| s.state.load(Acquire) == READY && s.name() == "perf.test.off"));
    }
}
