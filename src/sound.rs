// Ring hover sounds (settings rings[].sound), the event sounds (a ring's open and choose, an action's done and error)
// and the volume's tick (media.volumeSound, core::media): the WAVs in sounds, built into the exe and played with
// PlaySound from memory, asynchronously, on the sound worker (a thread's first PlaySound blocks it for milliseconds, so
// never the UI thread's). A new sound cuts off the one playing and the worker plays only the latest asked for, so quick
// hovers never queue up.
use std::{
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;
use windows::{
    core::PCWSTR,
    Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NODEFAULT},
};

use crate::{
    core::spawn_job,
    pure::{self, SoundAsk, SoundDo},
};

// pure::RING_SOUNDS, then EVENTS, in their order
const WAVS: [&[u8]; pure::RING_SOUNDS.len() + EVENTS.len()] = [
    include_bytes!("../assets/sounds/Tock.wav"),
    include_bytes!("../assets/sounds/Click.wav"),
    include_bytes!("../assets/sounds/Klonk.wav"),
    include_bytes!("../assets/sounds/Clink.wav"),
    include_bytes!("../assets/sounds/Tick.wav"),
    include_bytes!("../assets/sounds/Deep.wav"),
    include_bytes!("../assets/sounds/Open.wav"),
    include_bytes!("../assets/sounds/Choose.wav"),
    include_bytes!("../assets/sounds/Done.wav"),
    include_bytes!("../assets/sounds/Error.wav"),
];
// The event sounds (made by tools/sounds.js) by their switch's key: a ring's open and choose (settings rings[].sound),
// an action's done and error (settings sounds)
const EVENTS: [&str; 4] = ["open", "choose", "done", "error"];
const LONGEST: Duration = Duration::from_millis(400); // the longest of them is 375 ms
const WARM_MS: u32 = 2000; // the silence that loops while a ring keeps the device running

// A sound by its name (pure::RING_SOUNDS or EVENTS) at its volume (0–100 %)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sound {
    index: usize,
    volume: u32,
}

// settings rings[].sound {sound, volume: %}: the chosen sound at the volume; None when off or silent
pub fn of(v: &Value) -> Option<Sound> {
    pick(v["sound"].as_str()?, v["volume"].as_f64())
}

// An event's sound (EVENTS) when its switch in `on` is true, at `volume` % (missing: 50 %, a ring sound's default): a
// ring's open or choose at the ring's volume, an action's done or error at 50 %
pub fn event(on: &Value, name: &str, volume: Option<f64>) -> Option<Sound> {
    if on[name] != true {
        return None;
    }
    pick(name, volume)
}

// A name (pure::RING_SOUNDS or EVENTS) and a volume (missing: 50 %), as the page's preview sends them
pub fn pick(name: &str, volume: Option<f64>) -> Option<Sound> {
    let index = pure::RING_SOUNDS.iter().chain(&EVENTS).position(|s| *s == name)?;
    let volume = volume.filter(|v| v.is_finite()).map_or(50, |v| v.clamp(0.0, 100.0).round() as u32);
    (volume > 0).then_some(Sound { index, volume })
}

// From any thread; returns at once
pub fn play(sound: Sound) {
    send(SoundAsk::Play(sound));
}

// A ring with a sound is up: the audio device runs, silence playing whenever no sound does, until cool() (pure::SoundPlan:
// an idle device swallows the start of the next sound, so a hover that came slowly went unheard). Also starts the worker
// before the first hover.
pub fn warm() {
    send(SoundAsk::Warm);
}

// The ring is gone: the silence stops (a sound playing plays out)
pub fn cool() {
    send(SoundAsk::Cool);
}

fn send(job: SoundAsk<Sound>) {
    static WORKER: Mutex<Option<mpsc::Sender<SoundAsk<Sound>>>> = Mutex::new(None);
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if worker.as_ref().is_some_and(|w| w.send(job).is_ok()) {
        return;
    }
    // None yet, or it ended (a panic): a new one
    let (tx, rx) = mpsc::channel::<SoundAsk<Sound>>();
    let started = spawn_job("sound", move || {
        // The WAV PlaySound plays from: it must stay put until the sound ends or another PlaySound replaces it
        let mut playing: Option<(Sound, Vec<u8>)> = None;
        let silence = pure::silence_wav(WARM_MS);
        let mut plan = pure::SoundPlan::default();
        loop {
            // The next ask, or none once the sound playing is over and the silence is due
            let first = match plan.due() {
                Some(due) => match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                    Ok(a) => Some(a),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(a) => Some(a),
                    Err(_) => break,
                },
            };
            let asks: Vec<SoundAsk<Sound>> = first.into_iter().chain(rx.try_iter()).collect();
            // Of the sounds asked for, only the latest plays
            let latest = asks.iter().rposition(|a| matches!(a, SoundAsk::Play(_)));
            let now = Instant::now();
            let mut todo: Vec<SoundDo<Sound>> = asks
                .into_iter()
                .enumerate()
                .filter(|(i, a)| !matches!(a, SoundAsk::Play(_)) || Some(*i) == latest)
                .filter_map(|(_, a)| plan.ask(a, now, LONGEST))
                .collect();
            if first.is_none() {
                todo.extend(plan.idle(now));
            }
            for d in todo {
                let wav = match d {
                    SoundDo::Play(sound) => {
                        if playing.as_ref().is_none_or(|(s, _)| *s != sound) {
                            let Some(wav) = pure::wav_at(WAVS[sound.index], sound.volume) else { continue };
                            // Stop the old buffer's sound before it is freed
                            unsafe {
                                let _ = PlaySoundW(PCWSTR::null(), None, Default::default());
                            }
                            playing = Some((sound, wav));
                        }
                        playing.as_ref().map_or(&silence, |(_, w)| w)
                    }
                    SoundDo::Silence => &silence,
                    SoundDo::Stop => {
                        unsafe {
                            let _ = PlaySoundW(PCWSTR::null(), None, Default::default());
                        }
                        continue;
                    }
                };
                let flags = if d == SoundDo::Silence { SND_LOOP } else { Default::default() };
                unsafe {
                    let _ = PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | flags);
                }
            }
        }
    });
    if started && tx.send(job).is_ok() {
        *worker = Some(tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn event_sounds_play_only_when_switched_on() {
        // A ring's open and choose at its volume, whatever its hover sound; done and error at 50 %
        let ring = json!({"sound": "off", "volume": 30, "open": true, "choose": false});
        assert_eq!(event(&ring, "open", ring["volume"].as_f64()), Some(Sound { index: 6, volume: 30 }));
        assert_eq!(event(&ring, "choose", ring["volume"].as_f64()), None);
        assert_eq!(event(&json!({"open": true, "volume": 0}), "open", Some(0.0)), None, "silent");
        let sounds = json!({"done": true, "error": 1});
        assert_eq!(event(&sounds, "done", None), Some(Sound { index: 8, volume: 50 }));
        assert_eq!(event(&sounds, "error", None), None, "on only when true");
        assert_eq!(event(&Value::Null, "done", None), None);
        // The page's preview names them as it names the hover sounds
        assert_eq!((pick("choose", Some(70.0)), pick("error", None)), (Some(Sound { index: 7, volume: 70 }), Some(Sound { index: 9, volume: 50 })));
        assert_eq!(pick("clink", None), Some(Sound { index: 3, volume: 50 }));
        assert_eq!(pick("gong", None), None);
    }

    #[test]
    fn every_sound_plays_and_ends_within_the_longest() {
        for (i, wav) in WAVS.iter().enumerate() {
            let w = pure::wav_at(wav, 100).unwrap_or_else(|| panic!("WAV {i} isn't PCM wav_at reads"));
            let (channels, rate) = (u16::from_le_bytes([w[22], w[23]]) as u64, u32::from_le_bytes(w[24..28].try_into().unwrap()) as u64);
            let ms = (w.len() as u64 - 44) / 2 / channels * 1000 / rate;
            assert!(ms > 0 && ms <= LONGEST.as_millis() as u64, "WAV {i}: {ms} ms");
        }
    }
}
