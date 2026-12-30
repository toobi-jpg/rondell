// Dial pills (docs/rings-and-pills.md): a wheel notch over a pill with an On scroll lane runs that lane on the
// dial's own worker, the notches that came in meanwhile summed into one run (as T13); the ring opening turns each dial
// by 0 notches, only to read its level. Each run's level goes back to the ring (CoreMsg::DialLevel). Never on the UI or
// hook thread: a lane may call Core Audio or DDC/CI (N1, P1).
use std::{
    collections::HashMap,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc, Mutex,
    },
    time::Duration,
};

use serde_json::Value;

use super::{engine, send, spawn_job, CancelToken, CoreMsg, Press, StepCtx};

// A dial's worker ends after this long without a notch (the next notch starts another)
const IDLE: Duration = Duration::from_secs(30);

struct Turn {
    notches: i32,
    pill: Value,
    settings: Arc<Value>,
    mimic: Option<Arc<Value>>, // a welcome practice press's ring: its steps are mimicked (StepCtx.mimic, N93)
}

// The running workers by pill id; a notch is sent under this lock, so a worker letting go can't drop one
static WORKERS: Mutex<Option<HashMap<String, mpsc::Sender<Turn>>>> = Mutex::new(None);

// Turns the dial `pill` by `notches` (+ up, - down; 0: only read its level). From any thread.
pub fn turn(pill: &Value, notches: i32, settings: &Arc<Value>, mimic: Option<Arc<Value>>) {
    let id = pill["id"].as_str().unwrap_or("").to_string();
    let mut t = Turn { notches, pill: pill.clone(), settings: settings.clone(), mimic };
    let mut guard = WORKERS.lock().unwrap_or_else(|e| e.into_inner());
    let all = guard.get_or_insert_with(HashMap::new);
    if let Some(w) = all.get(&id) {
        match w.send(t) {
            Ok(()) => return,
            Err(e) => t = e.0,
        }
    }
    // none yet, or it ended (idle, a panic): a new one
    let (tx, rx) = mpsc::channel();
    let key = id.clone();
    if spawn_job("dial", move || worker(key, rx)) && tx.send(t).is_ok() {
        all.insert(id, tx);
    }
}

// The first turn and every one queued behind it as one: the notches summed, the newest pill and settings
fn summed(rx: &Receiver<Turn>, first: Turn) -> Turn {
    rx.try_iter().fold(first, |t, more| Turn { notches: t.notches + more.notches, ..more })
}

fn worker(id: String, rx: Receiver<Turn>) {
    loop {
        let first = match rx.recv_timeout(IDLE) {
            Ok(t) => t,
            Err(RecvTimeoutError::Timeout) => {
                let mut guard = WORKERS.lock().unwrap_or_else(|e| e.into_inner());
                match rx.try_recv() {
                    Ok(t) => t,
                    Err(_) => {
                        if let Some(all) = guard.as_mut() {
                            all.remove(&id);
                        }
                        return;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let t = summed(&rx, first);
        let scroll = f64::from(t.notches) * engine::dial_notch(&t.pill).unwrap_or(5.0);
        let mut ctx = StepCtx::new(t.pill, t.settings, Press::empty(0), CancelToken::new());
        ctx.mimic = t.mimic;
        let level = engine::run_dial(ctx, scroll);
        send(CoreMsg::DialLevel { pill: id.clone(), level });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // How long a volume dial's lane takes on this PC, notch to level (Core Audio's lookups: the part a notch waits for; the
    // ring then draws the level in the next frame). Reads only ({scroll} = 0), changes nothing:
    //   cargo test dial_latency -- --ignored --nocapture
    #[test]
    #[ignore]
    fn dial_latency() {
        use std::time::Instant;
        for player in ["system", "now-playing", "spotify.exe"] {
            let pill =
                json!({"id": "d", "dial": {"notch": 5}, "steps": [{"id": "s1", "type": "media", "action": "volume", "player": player, "amount": "{scroll}"}]});
            let settings = Arc::new(json!({"media": {"volumeSound": {"sound": "off"}}}));
            let mut ms: Vec<f64> = (0..21)
                .map(|_| {
                    let t = Instant::now();
                    let _ = engine::run_dial(StepCtx::new(pill.clone(), settings.clone(), Press::empty(0), CancelToken::new()), 0.0);
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            let level = engine::run_dial(StepCtx::new(pill.clone(), settings.clone(), Press::empty(0), CancelToken::new()), 0.0);
            ms.sort_by(f64::total_cmp);
            println!("{player}: median {:.1} ms, worst {:.1} ms, best {:.1}; level {level:?}", ms[10], ms[20], ms[0]);
        }
    }

    // Notches queued while the dial's lane ran become one run: summed, the newest pill
    #[test]
    fn notches_summed() {
        let (tx, rx) = mpsc::channel();
        let s = Arc::new(json!({}));
        for (n, label) in [(1, "a"), (1, "b"), (-1, "c"), (1, "d")] {
            tx.send(Turn { notches: n, pill: json!({"label": label}), settings: s.clone(), mimic: None }).unwrap();
        }
        let first = rx.recv().unwrap();
        let t = summed(&rx, first);
        assert_eq!((t.notches, t.pill["label"].as_str()), (2, Some("d")));
        assert!(rx.try_recv().is_err(), "all taken");
        let t = summed(&rx, Turn { notches: 0, pill: json!({}), settings: s, mimic: None });
        assert_eq!(t.notches, 0, "the ring's read: nothing queued, 0 notches");
    }
}
