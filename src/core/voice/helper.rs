// `rondell.exe --voice <runtime dir> <model dir> <language>`: voice input's helper, a child of the running Rondell, so
// sherpa-onnx, onnxruntime and ~1 GB of model stay out of the hooks process and a crash ends only the helper (N88). It
// loads the model at once and opens the mic only on `listen`; audio recorded before the model is ready waits in the
// queue. JSON lines out on stdout (pure::Event), commands in on stdin (pure::command). It never logs or writes audio or
// text anywhere, prints nothing but the protocol and makes no network call (N89).
use std::{
    collections::VecDeque,
    io::{BufRead, Write},
    path::PathBuf,
    sync::mpsc::{self, TryRecvError},
    time::Instant,
};

use windows::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, NORMAL_PRIORITY_CLASS};

use super::{
    capture::{self, Heard, Mic},
    ffi::Engine,
    pure::{self, Command, Event, Feed, Level, LOAD_FAILED},
};

enum Msg {
    Cmd(Command),
    Loaded(Result<Engine, &'static str>),
    // A capture's audio, by its number
    Heard(u64, Heard),
}

pub fn voice_helper() {
    let mut args = std::env::args().skip(2);
    let (runtime, model) = (PathBuf::from(args.next().unwrap_or_default()), PathBuf::from(args.next().unwrap_or_default()));
    let lang = args.next().unwrap_or_default();
    // Normal, whatever started it: below normal, a busy PC leaves it behind the speech
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
    }
    let (tx, rx) = mpsc::channel();
    // Plain threads, not core::spawn_job: this process has no core to report to
    let loaded = tx.clone();
    std::thread::spawn(move || {
        let _ = loaded.send(Msg::Loaded(Engine::load(&runtime, &model, &lang)));
    });
    let commands = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Some(c) = pure::command(&line) {
                if commands.send(Msg::Cmd(c)).is_err() {
                    return;
                }
            }
        }
        // stdin closed: Rondell is gone
        let _ = commands.send(Msg::Cmd(Command::Quit));
    });
    let mut h = Helper::new(std::io::stdout(), tx);
    let code = loop {
        // Every message waiting is handled before the next block is decoded, so a stop or cancel never waits long
        let msg = if h.busy() {
            match rx.try_recv() {
                Ok(m) => Some(m),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break 0,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => break 0,
            }
        };
        match msg {
            Some(m) => {
                if let Some(code) = h.on(m) {
                    break code;
                }
            }
            None => {
                if let Some(code) = h.step() {
                    break code;
                }
            }
        }
    };
    std::process::exit(code);
}

// One listen's audio, from `listen` to its `done`, in a queue of its own: a listen while the last stop is still being
// decoded records at once, never into that utterance
struct Take {
    gen: u64,
    feed: Feed,
    // Its stop came (or its mic went away): once its queue is decoded, the last final and done
    stopped: bool,
}

struct Helper<W: Write> {
    out: W,
    tx: mpsc::Sender<Msg>,
    engine: Option<Engine>,
    // The newest take's, while it listens
    mic: Option<Mic>,
    // The last capture's number: audio comes tagged with it, so a cancelled take's late audio finds no take
    gen: u64,
    // Oldest first: the recognizer works on the front one, the mic records into the back one
    takes: VecDeque<Take>,
    level: Level,
    // The last partial sent
    said: String,
}

impl<W: Write> Helper<W> {
    fn new(out: W, tx: mpsc::Sender<Msg>) -> Helper<W> {
        Helper { out, tx, engine: None, mic: None, gen: 0, takes: VecDeque::new(), level: Level::default(), said: String::new() }
    }

    // A line out, flushed. Rondell no longer reading: it's gone, so is the helper
    fn say(&mut self, e: Event) {
        if writeln!(self.out, "{}", e.line()).and_then(|_| self.out.flush()).is_err() {
            std::process::exit(0);
        }
    }

    // The take being decoded crossed a backlog line
    fn behind(&mut self) {
        if let Some(b) = self.takes.front_mut().and_then(|t| t.feed.behind()) {
            self.say(Event::Behind(b));
        }
    }

    // Some(exit code): the helper ends
    fn on(&mut self, m: Msg) -> Option<i32> {
        match m {
            Msg::Loaded(Ok(e)) => {
                self.engine = Some(e);
                self.say(Event::Ready);
            }
            Msg::Loaded(Err(code)) => {
                self.say(Event::Error(code));
                return Some(1);
            }
            Msg::Heard(gen, Heard::Audio(mono)) => {
                // A stopped take still gets what its mic had captured; a cancelled one is gone
                {
                    let t = self.takes.iter_mut().rev().find(|t| t.gen == gen)?;
                    t.feed.push(&mono)
                }
                if self.mic.is_some() && gen == self.gen {
                    if let Some(v) = self.level.add(&mono, Instant::now()) {
                        self.say(Event::Level(v));
                    }
                }
                self.behind();
            }
            // The mic went away mid-take: the error, then the take ends as on a stop (its last final, done)
            Msg::Heard(gen, Heard::Lost(code)) => {
                if self.mic.is_some() && gen == self.gen {
                    self.say(Event::Error(code));
                    self.stop();
                }
            }
            Msg::Cmd(Command::Listen(device)) => self.listen(device),
            Msg::Cmd(Command::Stop) => self.stop(),
            Msg::Cmd(Command::Cancel) => {
                self.mic = None;
                // The newest take goes, unheard; when the recognizer was on it, a fresh stream
                if let Some(mut t) = self.takes.pop_back() {
                    if self.takes.is_empty() {
                        t.feed.clear();
                        if let Some(b) = t.feed.behind() {
                            self.say(Event::Behind(b));
                        }
                        self.said.clear();
                        if self.engine.as_mut().is_some_and(|e| !e.restart()) {
                            self.say(Event::Error(LOAD_FAILED));
                            return Some(1);
                        }
                    }
                }
            }
            Msg::Cmd(Command::Quit) => return Some(0),
        }
        None
    }

    // The mic closes at once (its thread is joined, so all it captured is on its way); step decodes the take's queue
    fn stop(&mut self) {
        self.mic = None;
        match self.takes.back_mut() {
            Some(t) => t.stopped = true,
            None => self.say(Event::Done),
        }
    }

    fn listen(&mut self, device: String) {
        if self.mic.is_none() {
            let (tx, gen) = (self.tx.clone(), self.gen + 1);
            match capture::open(&device, move |heard| tx.send(Msg::Heard(gen, heard)).is_ok()) {
                Ok(mic) => {
                    self.add_take(gen, mic.rate);
                    self.mic = Some(mic);
                }
                Err(code) => return self.say(Event::Error(code)),
            }
        }
        self.say(Event::Listening);
    }

    // A take recording from a mic at this rate
    fn add_take(&mut self, gen: u64, rate: u32) {
        let mut feed = Feed::default();
        feed.open(rate);
        self.gen = gen;
        self.takes.push_back(Take { gen, feed, stopped: false });
    }

    // There's a block to decode, or a stop to finish
    fn busy(&self) -> bool {
        self.engine.is_some() && self.takes.front().is_some_and(|t| t.stopped || t.feed.has_block())
    }

    // One block of the front take decoded: a partial when the text changed (not while behind), a final at an endpoint.
    // Or, a stopped take down to its last part: the rest, the last final, done, and a fresh stream for the next take.
    // Some(exit code): the helper ends
    fn step(&mut self) -> Option<i32> {
        let (t, e) = (self.takes.front_mut()?, self.engine.as_mut()?);
        if let Some(block) = t.feed.block() {
            e.accept(&block);
            let (text, end, behind) = (e.text(), e.endpoint(), t.feed.is_behind());
            if end {
                e.reset();
                self.said.clear();
                if !text.is_empty() {
                    self.say(Event::Final(&text));
                }
            } else if text != self.said && !behind {
                self.say(Event::Partial(&text));
                self.said = text;
            }
            self.behind();
        } else if t.stopped {
            let blocks = t.feed.finish();
            let caught_up = t.feed.behind();
            e.finish(&blocks);
            let (text, fresh) = (e.text(), e.restart());
            self.takes.pop_front();
            self.said.clear();
            if !text.is_empty() {
                self.say(Event::Final(&text));
            }
            if let Some(b) = caught_up {
                self.say(Event::Behind(b));
            }
            self.say(Event::Done);
            if !fresh {
                self.say(Event::Error(LOAD_FAILED));
                return Some(1);
            }
            self.behind();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::voice::pure::RATE;
    use serde_json::{json, Value};
    use std::path::Path;

    fn lines(h: &Helper<Vec<u8>>) -> Vec<Value> {
        String::from_utf8_lossy(&h.out).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    // What a listen does once its mic is open
    fn opened(h: &mut Helper<Vec<u8>>, rate: u32) -> u64 {
        let gen = h.gen + 1;
        h.add_take(gen, rate);
        gen
    }

    // The queue without a model: record-first, behind, a listen while a stop waits, a mic lost, cancel
    #[test]
    fn takes_wait_for_the_model() {
        let (tx, _rx) = mpsc::channel();
        let mut h = Helper::new(Vec::new(), tx);
        h.on(Msg::Cmd(Command::Stop));
        assert_eq!(lines(&h), [json!({"t": "done"})], "nothing recorded: done at once");
        h.out.clear();
        let first = opened(&mut h, 48000);
        for _ in 0..350 {
            h.on(Msg::Heard(first, Heard::Audio(vec![0.0; 480])));
        }
        h.on(Msg::Heard(first + 7, Heard::Audio(vec![0.0; 480])));
        assert!(!h.busy(), "no model: nothing decodes");
        assert_eq!(lines(&h), [json!({"t": "behind", "v": true})], "3.5 s queued");
        h.on(Msg::Cmd(Command::Stop));
        assert!(h.takes[0].stopped && lines(&h).len() == 1, "the stop waits for the model");
        // The next listen records at once, into its own take; the stopped one still gets its mic's last audio
        let second = opened(&mut h, 16000);
        h.on(Msg::Heard(second, Heard::Audio(vec![0.5; 1000])));
        h.on(Msg::Heard(first, Heard::Audio(vec![0.0; 480])));
        assert_eq!(h.takes.len(), 2);
        assert!(!h.takes[1].feed.is_empty());
        // A cancel drops only the newest take
        h.on(Msg::Cmd(Command::Cancel));
        h.on(Msg::Heard(second, Heard::Audio(vec![0.5; 1000])));
        assert!(h.takes.len() == 1 && h.takes[0].stopped);
        assert_eq!(lines(&h).len(), 1);
        // Cancelling the only take: caught up, nothing else said
        h.on(Msg::Cmd(Command::Cancel));
        assert!(h.takes.is_empty());
        assert_eq!(lines(&h)[1..], [json!({"t": "behind", "v": false})]);
        assert_eq!(h.on(Msg::Cmd(Command::Quit)), Some(0));
    }

    #[test]
    fn a_lost_mic_ends_the_take() {
        let (tx, _rx) = mpsc::channel();
        let mut h = Helper::new(Vec::new(), tx);
        let gen = opened(&mut h, 16000);
        h.mic = None;
        h.on(Msg::Heard(gen, Heard::Lost(pure::NO_MIC)));
        assert!(lines(&h).is_empty() && !h.takes[0].stopped, "only the open mic's loss counts");
        // An open mic's loss: the error, and the take is stopped (its final and done come once it's decoded)
        h.mic = Some(Mic::idle());
        h.on(Msg::Heard(gen, Heard::Lost(pure::NO_MIC)));
        assert_eq!(lines(&h), [json!({"t": "error", "code": "no-mic"})]);
        assert!(h.takes[0].stopped && h.mic.is_none());
    }

    fn wav16(b: &[u8]) -> Vec<f32> {
        assert!(&b[0..4] == b"RIFF" && &b[8..12] == b"WAVE");
        let mut i = 12;
        while i + 8 <= b.len() {
            let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
            let body = &b[i + 8..i + 8 + n];
            if &b[i..i + 4] == b"fmt " {
                assert_eq!((u16::from_le_bytes([body[0], body[1]]), u16::from_le_bytes([body[2], body[3]])), (1, 1), "PCM mono");
                assert_eq!(u32::from_le_bytes(body[4..8].try_into().unwrap()), RATE);
            } else if &b[i..i + 4] == b"data" {
                return body.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect();
            }
            i += 8 + n + (n & 1);
        }
        panic!("no data chunk")
    }

    // The recognizer on tests/fixtures/voice/en.wav (FLEURS), through the helper's own loop, in-process (no mic): two
    // takes, the second recorded while the first one's stop is still being decoded.
    // RONDELL_VOICE_RUNTIME: the sherpa-onnx DLLs' folder; RONDELL_VOICE_MODEL: the unpacked model's
    #[test]
    #[ignore]
    fn hears_a_clip() {
        let (Some(runtime), Some(model)) = (std::env::var_os("RONDELL_VOICE_RUNTIME"), std::env::var_os("RONDELL_VOICE_MODEL")) else {
            eprintln!("skipped: set RONDELL_VOICE_RUNTIME and RONDELL_VOICE_MODEL");
            return;
        };
        let t = Instant::now();
        let engine = Engine::load(Path::new(&runtime), Path::new(&model), "en-US").unwrap_or_else(|code| panic!("{code}"));
        eprintln!("loaded in {} ms", t.elapsed().as_millis());
        // Its onnxruntime.dll is the runtime folder's, not System32's
        let ort = unsafe {
            let m = windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::w!("onnxruntime.dll")).unwrap();
            let mut buf = [0u16; 1024];
            let n = windows::Win32::System::LibraryLoader::GetModuleFileNameW(Some(m), &mut buf);
            PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]))
        };
        assert_eq!(ort.parent().map(|p| p.canonicalize().unwrap()), Some(PathBuf::from(&runtime).canonicalize().unwrap()));

        let audio = wav16(&std::fs::read(format!("{}/tests/fixtures/voice/en.wav", env!("CARGO_MANIFEST_DIR"))).unwrap());
        let (tx, _rx) = mpsc::channel();
        let mut h = Helper::new(Vec::new(), tx);
        h.on(Msg::Loaded(Ok(engine)));
        // In odd packets, as a mic hands them over; `decode` false: the next take records before the last one's done
        let record = |h: &mut Helper<Vec<u8>>, decode: bool| {
            let gen = opened(h, RATE);
            for packet in audio.chunks(441) {
                h.on(Msg::Heard(gen, Heard::Audio(packet.to_vec())));
                while decode && h.busy() {
                    h.step();
                }
            }
            h.on(Msg::Cmd(Command::Stop));
        };
        record(&mut h, true);
        record(&mut h, false);
        while h.busy() {
            h.step();
        }
        let out = lines(&h);
        assert_eq!(out.first(), Some(&json!({"t": "ready"})));
        let takes: Vec<&[Value]> = out[1..].split_inclusive(|l| l["t"] == "done").collect();
        assert_eq!(takes.len(), 2, "a done per take: {out:?}");
        for (i, take) in takes.iter().enumerate() {
            assert!(take.iter().any(|l| l["t"] == "partial"), "take {i}: partials while it listens");
            let heard: Vec<&str> = take.iter().filter(|l| l["t"] == "final").filter_map(|l| l["text"].as_str()).collect();
            let heard = heard.join(" ");
            eprintln!("take {i} heard: {heard}");
            let lower = heard.to_lowercase();
            for word in ["internet", "combines", "elements", "interpersonal", "communication"] {
                assert!(lower.contains(word), "take {i}: {word} missing from: {heard}");
            }
        }
    }
}
