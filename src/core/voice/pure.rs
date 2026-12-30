// Voice input's helper logic without Windows calls, so it can be unit tested: the mic's sample format, the resampler to
// 16 kHz, the 560 ms blocks and the record-first queue, the level meter, and the helper's protocol (helper.rs). The
// core's side (client.rs): the languages it hears, the helper's lines read back, and who hears them (Router).
use std::{
    collections::VecDeque,
    f64::consts::PI,
    time::{Duration, Instant},
};

// The model's rate and its export's chunk, 560 ms: blocks of any other size lowered accuracy (sherpa-onnx #3782)
pub const RATE: u32 = 16_000;
pub const BLOCK: usize = 8960;
// A backlog over ~3 s pauses partials until it's down to 1 s (the gap keeps the catching-up dot from flickering)
const BEHIND_ON: usize = 3 * RATE as usize;
const BEHIND_OFF: usize = RATE as usize;
// Silence after the last word on stop (0.3 s), so the model hears the utterance end; sent in whole blocks
const TAIL: usize = 4800;
// The level meter: at most 15 a second
const LEVEL_EVERY: Duration = Duration::from_millis(67);

// --- The microphone's format ---

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sample {
    F32,
    I16,
    I24,
    I32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub rate: u32,
    pub channels: usize,
    pub sample: Sample,
}

// A WAVEFORMATEX or WAVEFORMATEXTENSIBLE as bytes (the mic's mix format). None: one we don't read
pub fn format_of(b: &[u8]) -> Option<Format> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let (tag, channels, bits) = (u16_at(0)?, u16_at(2)? as usize, u16_at(14)?);
    let rate = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
    // WAVE_FORMAT_EXTENSIBLE: the kind is its SubFormat GUID's first field (KSDATAFORMAT_SUBTYPE_PCM 1, _IEEE_FLOAT 3)
    let kind = if tag == 0xFFFE { u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) } else { tag as u32 };
    let sample = match (kind, bits) {
        (3, 32) => Sample::F32,
        (1, 16) => Sample::I16,
        (1, 24) => Sample::I24,
        (1, 32) => Sample::I32,
        _ => return None,
    };
    (channels > 0 && (8000..=192_000).contains(&rate)).then_some(Format { rate, channels, sample })
}

impl Format {
    pub fn frame_bytes(&self) -> usize {
        self.channels
            * match self.sample {
                Sample::I16 => 2,
                Sample::I24 => 3,
                Sample::F32 | Sample::I32 => 4,
            }
    }

    // A packet's frames as mono: the channels' mean
    pub fn mono(&self, data: &[u8]) -> Vec<f32> {
        let width = self.frame_bytes() / self.channels;
        let one = |s: &[u8]| match self.sample {
            Sample::F32 => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            Sample::I16 => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
            Sample::I24 => (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0,
            Sample::I32 => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
        };
        data.chunks_exact(self.frame_bytes()).map(|f| f.chunks_exact(width).map(one).sum::<f32>() / self.channels as f32).collect()
    }
}

// --- Resampler ---

// Taps on each side of an output sample at 16 kHz or below; a higher input rate gets more, so its cut stays as sharp
const HALF_TAPS: f64 = 16.0;
// Filter rows: one per phase of the rates' ratio, at most this many (an odd rate's phase is rounded to 1/1024 sample)
const MAX_ROWS: usize = 1024;

// Any device rate, 8 to 192 kHz, to 16 kHz: a windowed sinc (Blackman), cut below the lower rate's Nyquist so a 48 kHz
// mic's highs don't fold down into speech. Streams: each push gives what its input completes (`half` samples late).
pub struct Resampler {
    up: usize,
    down: usize,
    rows: usize,
    half: usize,
    taps: Vec<f32>,
    buf: Vec<f32>,
    at: usize,
    phase: usize,
}

impl Resampler {
    pub fn new(rate: u32) -> Resampler {
        let (rate, out) = (rate.max(1) as usize, RATE as usize);
        let g = gcd(rate, out);
        let (up, down) = (out / g, rate / g);
        let rows = up.min(MAX_ROWS);
        // The cut as a share of the input's Nyquist: all of it upsampling, a little under the output's downsampling
        let cut = if rate > out { 0.92 * out as f64 / rate as f64 } else { 1.0 };
        let half = (HALF_TAPS / cut).ceil() as usize;
        let mut taps = Vec::with_capacity(rows * 2 * half);
        for r in 0..rows {
            // Tap j weighs input sample at + 1 - half + j; the output sits r / rows of a sample after `at`
            let row: Vec<f64> = (0..2 * half)
                .map(|j| {
                    let x = j as f64 + 1.0 - half as f64 - r as f64 / rows as f64;
                    let w = 0.42 + 0.5 * (PI * x / half as f64).cos() + 0.08 * (2.0 * PI * x / half as f64).cos();
                    cut * sinc(cut * x) * w
                })
                .collect();
            let sum: f64 = row.iter().sum();
            taps.extend(row.iter().map(|v| (v / sum) as f32));
        }
        Resampler { up, down, rows, half, taps, buf: vec![0.0; half - 1], at: half - 1, phase: 0 }
    }

    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.buf.extend_from_slice(input);
        let n = 2 * self.half;
        let mut out = Vec::with_capacity(input.len() * self.up / self.down + 1);
        while self.at + self.half < self.buf.len() {
            let row = &self.taps[self.phase * self.rows / self.up * n..][..n];
            let x = &self.buf[self.at + 1 - self.half..][..n];
            out.push(row.iter().zip(x).map(|(a, b)| a * b).sum());
            self.phase += self.down;
            self.at += self.phase / self.up;
            self.phase %= self.up;
        }
        let gone = self.at + 1 - self.half;
        self.buf.drain(..gone);
        self.at -= gone;
        out
    }

    // What the last input still owes (each output waits for `half` samples after it)
    pub fn flush(&mut self) -> Vec<f32> {
        self.push(&vec![0.0; self.half])
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

// --- The record-first queue ---

// The mic's audio at 16 kHz, waiting for the model: it records while the model loads and is never dropped, only fed
// in exact BLOCKs. `behind` says when partials pause.
#[derive(Default)]
pub struct Feed {
    resampler: Option<Resampler>,
    queue: VecDeque<f32>,
    behind: bool,
}

impl Feed {
    // A mic opened at this rate
    pub fn open(&mut self, rate: u32) {
        self.resampler = Some(Resampler::new(rate));
    }

    pub fn push(&mut self, mono: &[f32]) {
        if let Some(r) = &mut self.resampler {
            self.queue.extend(r.push(mono));
        }
    }

    pub fn has_block(&self) -> bool {
        self.queue.len() >= BLOCK
    }

    pub fn block(&mut self) -> Option<Vec<f32>> {
        self.has_block().then(|| self.queue.drain(..BLOCK).collect())
    }

    // Nothing recorded since the last finish or clear
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.resampler.is_none() && self.queue.is_empty()
    }

    // Stop: the rest (the resampler's last samples too) and at least TAIL of silence, in whole blocks
    pub fn finish(&mut self) -> Vec<Vec<f32>> {
        if let Some(mut r) = self.resampler.take() {
            self.queue.extend(r.flush());
        }
        let n = (self.queue.len() + TAIL).div_ceil(BLOCK) * BLOCK;
        self.queue.resize(n, 0.0);
        let all: Vec<f32> = self.queue.drain(..).collect();
        all.chunks(BLOCK).map(<[f32]>::to_vec).collect()
    }

    pub fn clear(&mut self) {
        self.resampler = None;
        self.queue.clear();
    }

    pub fn is_behind(&self) -> bool {
        self.behind
    }

    // Some(new state) when the backlog crossed a line since the last call
    pub fn behind(&mut self) -> Option<bool> {
        let n = self.queue.len();
        let now = if self.behind { n > BEHIND_OFF } else { n > BEHIND_ON };
        (now != self.behind).then(|| {
            self.behind = now;
            now
        })
    }
}

// --- Level meter ---

// The mic's loudness for the meter: RMS (0..1) of what came since the last one, at most 15 a second
#[derive(Default)]
pub struct Level {
    sum: f64,
    n: usize,
    last: Option<Instant>,
}

impl Level {
    pub fn add(&mut self, mono: &[f32], now: Instant) -> Option<f32> {
        self.sum += mono.iter().map(|&s| s as f64 * s as f64).sum::<f64>();
        self.n += mono.len();
        if self.n == 0 || self.last.is_some_and(|t| now.duration_since(t) < LEVEL_EVERY) {
            return None;
        }
        let rms = (self.sum / self.n as f64).sqrt() as f32;
        (self.sum, self.n, self.last) = (0.0, 0, Some(now));
        Some(rms)
    }
}

// --- Protocol ---

pub const NO_MIC: &str = "no-mic";
pub const MIC_BLOCKED: &str = "mic-blocked";
pub const MODEL_MISSING: &str = "model-missing";
pub const LOAD_FAILED: &str = "load-failed";

// What the helper says, one JSON object per line on stdout
pub enum Event<'a> {
    Ready,
    Listening,
    Level(f32),
    Behind(bool),
    Partial(&'a str),
    Final(&'a str),
    Done,
    Error(&'a str),
}

impl Event<'_> {
    pub fn line(&self) -> String {
        let s = |t: &str| serde_json::Value::from(t).to_string();
        match self {
            Event::Ready => r#"{"t":"ready"}"#.into(),
            Event::Listening => r#"{"t":"listening"}"#.into(),
            Event::Level(v) => {
                // Three places: speech's RMS is mostly 0.01 to 0.1, a quiet room's 0.001
                let v = if v.is_finite() { (v.clamp(0.0, 1.0) * 1000.0).round() / 1000.0 } else { 0.0 };
                format!(r#"{{"t":"level","v":{v}}}"#)
            }
            Event::Behind(b) => format!(r#"{{"t":"behind","v":{b}}}"#),
            Event::Partial(text) => format!(r#"{{"t":"partial","text":{}}}"#, s(text)),
            Event::Final(text) => format!(r#"{{"t":"final","text":{}}}"#, s(text)),
            Event::Done => r#"{"t":"done"}"#.into(),
            Event::Error(code) => format!(r#"{{"t":"error","code":{}}}"#, s(code)),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Command {
    // `default`, `communications` or a device id (ids hold braces, dots and maybe spaces: the rest of the line)
    Listen(String),
    Stop,
    Cancel,
    Quit,
}

// A stdin line; None: not a command
pub fn command(line: &str) -> Option<Command> {
    let line = line.trim();
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    match word {
        "listen" => Some(Command::Listen(if rest.is_empty() { "default" } else { rest }.to_string())),
        "stop" => Some(Command::Stop),
        "cancel" => Some(Command::Cancel),
        "quit" => Some(Command::Quit),
        _ => None,
    }
}

// --- The core's side (client.rs) ---

// Rondell's languages (route::LANGUAGES) the model hears well; not nn, lv, lt or is (its card: adaptation only, or none)
pub const HEARD: [&str; 17] = ["en", "cs", "da", "nl", "et", "fi", "fr", "de", "it", "nb", "pl", "pt", "ro", "ru", "es", "sv", "uk"];

// The user's languages the model hears, and those it doesn't
pub fn heard(langs: &[String]) -> (Vec<String>, Vec<String>) {
    langs.iter().cloned().partition(|l| HEARD.contains(&l.as_str()))
}

// The helper's language: one heard language is its code, several `auto` (the one detected can't be read back). None: no
// voice input for this user, never a wrong transcript. The languages are Rondell's own (Settings' Your languages, else
// Windows' language), chosen or not.
pub fn language(langs: &[String]) -> Option<String> {
    match heard(langs).0.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        _ => Some("auto".into()),
    }
}

// A helper line as the core reads it (Event's other half)
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Ready,
    Listening,
    Level(f64),
    Behind(bool),
    Partial(String),
    Final(String),
    Done,
    Error(String),
}

pub fn said(line: &str) -> Option<Said> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let text = || v["text"].as_str().unwrap_or("").to_string();
    Some(match v["t"].as_str()? {
        "ready" => Said::Ready,
        "listening" => Said::Listening,
        "level" => Said::Level(v["v"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0)),
        "behind" => Said::Behind(v["v"] == true),
        "partial" => Said::Partial(text()),
        "final" => Said::Final(text()),
        "done" => Said::Done,
        "error" => Said::Error(v["code"].as_str().unwrap_or("").to_string()),
        _ => return None,
    })
}

impl Said {
    // Its op for the page or bar that listens
    fn op(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Said::Ready => json!({"op": "voiceReady"}),
            Said::Listening => json!({"op": "voiceListening"}),
            Said::Level(v) => json!({"op": "voiceLevel", "v": v}),
            Said::Behind(b) => json!({"op": "voiceBehind", "v": b}),
            Said::Partial(t) => json!({"op": "voicePartial", "text": t}),
            Said::Final(t) => json!({"op": "voiceFinal", "text": t}),
            Said::Done => json!({"op": "voiceDone"}),
            Said::Error(code) => json!({"op": "voiceError", "code": code}),
        }
    }
}

// Who a listening session is for: a prompt bar (its number), the chat panel's page (its name) or the note window
#[derive(Clone, Debug, PartialEq)]
pub enum Owner {
    Bar(u64),
    Chat(String),
    Note,
}

// What a page, a bar or the core asks of voice input (UiEvent::Voice)
#[derive(Debug, PartialEq)]
pub enum Ask {
    Start(Owner),
    Stop(Owner),
    Cancel(Owner),
    Device(String),
    Hold(bool),
    Privacy,
    // A bar (None), the chat panel (Some("chat")) or a note (Some("notes")) opened: the model loads when that one's
    // Listen switch is on (a bar: always)
    Opened(Option<&'static str>),
}

// A page's voice op (answer.rs, notes.rs): voiceStart, voiceStop, voiceCancel for `owner` (None: no page listens),
// voiceDevice:<id>, voiceHold:<0|1>, voicePrivacy
pub fn ask_of(text: &str, owner: Option<Owner>) -> Option<Ask> {
    if let Some(id) = text.strip_prefix("voiceDevice:") {
        let id = id.trim();
        return (!id.is_empty() && !id.chars().any(char::is_control)).then(|| Ask::Device(id.to_string()));
    }
    if let Some(h) = text.strip_prefix("voiceHold:") {
        return Some(Ask::Hold(h == "1"));
    }
    match text {
        "voiceStart" => owner.map(Ask::Start),
        "voiceStop" => owner.map(Ask::Stop),
        "voiceCancel" => owner.map(Ask::Cancel),
        "voicePrivacy" => Some(Ask::Privacy),
        _ => None,
    }
}

// The helper's listen line for the microphone setting: one line, whatever the settings file holds
pub fn listen_line(device: &str) -> String {
    let d = device.trim();
    format!("listen {}", if d.is_empty() || d.chars().any(char::is_control) { "default" } else { d })
}

// The helper quits this long after the last sign of use (a preload, a start or stop, anything heard while listening)
pub const UNLOAD: Duration = Duration::from_secs(300);

#[derive(Debug, PartialEq)]
pub enum Out {
    Page(Owner, serde_json::Value), // an op for that page or bar
    Line(String),                   // a line to the helper's stdin
    Spawn,
    Quit,
}

// A take as the helper keeps it (helper.rs Take): whose (None: cancelled while it still decodes behind a newer one), the
// number of its listen, and whether its stop was sent
struct Take {
    owner: Option<Owner>,
    listen: u64,
    stopped: bool,
}

// One helper and who hears what it says: its takes mirrored in order, the front one decoding (partials, finals, behind,
// done), the back one recording (level). Each `listen` gets one answer (`listening`, or a mic error that leaves no take)
// and the helper handles its stdin in order, so a take hears nothing before its own listen's answer: what comes before
// is a cancelled take's. A start cancels a take still listening (its owner, if another, gets voiceDone); a stopped one
// goes on to its finals and done for its owner.
pub struct Router {
    up: bool,     // a helper runs or is starting
    loaded: bool, // it said ready
    takes: VecDeque<Take>,
    sent: u64,     // listens sent
    answered: u64, // listens answered
    last: Instant,
    bar: Option<Owner>, // the last bar that opened with its mic: it hears the helper fail though no take of its is on
}

impl Router {
    pub fn new(now: Instant) -> Self {
        Router { up: false, loaded: false, takes: VecDeque::new(), sent: 0, answered: 0, last: now, bar: None }
    }

    // A bar opened with its mic (Core, BarOpened): it shows the mic's state, so a helper that fails while the bar waits
    // idle must reach it too (a stale bar's ops are dropped by App::mic_heard)
    pub fn watch(&mut self, bar: Owner) {
        self.bar = Some(bar);
    }

    // A take is on: recording or still decoding
    pub fn busy(&self) -> bool {
        !self.takes.is_empty()
    }

    // Every take's owner, once each
    fn owners(&self) -> Vec<Owner> {
        let mut out: Vec<Owner> = Vec::new();
        for o in self.takes.iter().filter_map(|t| t.owner.clone()) {
            if !out.contains(&o) {
                out.push(o);
            }
        }
        out
    }

    // The helper is gone: what each owner hears
    fn down(&mut self, said: Said) -> Vec<Out> {
        let mut owners = self.owners();
        if let Some(bar) = self.bar.clone().filter(|b| matches!(said, Said::Error(_)) && !owners.contains(b)) {
            owners.push(bar);
        }
        let out = owners.into_iter().map(|o| Out::Page(o, said.op())).collect();
        (self.up, self.loaded, self.sent, self.answered) = (false, false, 0, 0);
        self.takes.clear();
        out
    }

    pub fn up(&self) -> bool {
        self.up
    }

    // Load, never listen: the mic stays shut. room: ~1 GB of memory is free
    pub fn preload(&mut self, room: bool, now: Instant) -> Vec<Out> {
        self.last = now;
        if self.up || !room {
            return Vec::new();
        }
        self.up = true;
        vec![Out::Spawn]
    }

    pub fn start(&mut self, owner: Owner, listen: String, room: bool, now: Instant) -> Vec<Out> {
        if !self.up && !room {
            return vec![Out::Page(owner, Said::Error("no-memory".into()).op())];
        }
        let mut out = self.preload(true, now);
        // A take whose listen isn't answered is stopped and orphaned, not cancelled (as in cancel)
        let answered = self.answered;
        if let Some(t) = self.takes.back_mut().filter(|t| !t.stopped && t.listen > answered) {
            t.stopped = true;
            out.push(Out::Line("stop".into()));
            out.extend(t.owner.take().filter(|o| *o != owner).map(|o| Out::Page(o, Said::Done.op())));
        } else if let Some(t) = self.takes.pop_back_if(|t| !t.stopped) {
            out.push(Out::Line("cancel".into()));
            out.extend(t.owner.filter(|o| *o != owner).map(|o| Out::Page(o, Said::Done.op())));
        }
        self.sent += 1;
        self.takes.push_back(Take { owner: Some(owner.clone()), listen: self.sent, stopped: false });
        out.push(Out::Line(listen));
        if self.loaded {
            out.push(Out::Page(owner, Said::Ready.op()));
        }
        out
    }

    // Stop and finish what was heard (its finals, then done): only the owner of the take recording
    pub fn stop(&mut self, owner: &Owner, now: Instant) -> Vec<Out> {
        match self.takes.back_mut() {
            Some(t) if !t.stopped && t.owner.as_ref() == Some(owner) => {
                t.stopped = true;
                self.last = now;
                vec![Out::Line("stop".into())]
            }
            _ => Vec::new(),
        }
    }

    // Stop and drop the rest: nothing more reaches that owner. The helper's cancel drops its newest take; an older one
    // still decoding ends on its own, heard by no one. A take whose listen isn't answered is stopped instead: if its mic
    // fails the helper has no take for it, and a cancel would drop an older one.
    pub fn cancel(&mut self, owner: &Owner, now: Instant) -> Vec<Out> {
        let Some(i) = self.takes.iter().rposition(|t| t.owner.as_ref() == Some(owner)) else { return Vec::new() };
        self.last = now;
        // Its older takes still decoding: their words reach no one either
        for t in self.takes.iter_mut().take(i).filter(|t| t.owner.as_ref() == Some(owner)) {
            t.owner = None;
        }
        if i + 1 < self.takes.len() {
            self.takes[i].owner = None;
            return Vec::new();
        }
        let t = &mut self.takes[i];
        if t.listen > self.answered {
            t.owner = None;
            let line = (!t.stopped).then(|| Out::Line("stop".into()));
            t.stopped = true;
            return line.into_iter().collect();
        }
        self.takes.pop_back();
        vec![Out::Line("cancel".into())]
    }

    pub fn heard(&mut self, said: Said, now: Instant) -> Vec<Out> {
        let to = |o: Option<Owner>, s: &Said| -> Vec<Out> { o.map(|o| Out::Page(o, s.op())).into_iter().collect() };
        // Only a page hears voiceListening and the voiceDone after a mic that didn't open: a bar counts its takes by
        // level and error (BarMic)
        let page = |o: Option<Owner>, s: &Said| to(o.filter(|o| !matches!(o, Owner::Bar(_))), s);
        match said {
            Said::Ready => {
                self.loaded = true;
                self.owners().into_iter().map(|o| Out::Page(o, said.op())).collect()
            }
            // The mic opened for that listen's take, if it's still on and recording
            Said::Listening if self.answered < self.sent => {
                self.answered += 1;
                let n = self.answered;
                page(self.takes.iter().find(|t| t.listen == n && !t.stopped).and_then(|t| t.owner.clone()), &said)
            }
            // Never a mic open for no one
            Said::Listening if self.takes.back().is_none_or(|t| t.stopped || t.owner.is_none()) => vec![Out::Line("cancel".into())],
            Said::Listening => Vec::new(),
            Said::Error(ref code) if code == NO_MIC || code == MIC_BLOCKED => {
                // A listen's answer: its mic didn't open, so the helper made no take for it (and sends no done)
                if self.answered < self.sent {
                    self.answered += 1;
                    let n = self.answered;
                    let Some(i) = self.takes.iter().position(|t| t.listen == n) else { return Vec::new() };
                    let owner = self.takes.remove(i).and_then(|t| t.owner);
                    let mut out = to(owner.clone(), &said);
                    out.extend(page(owner, &Said::Done));
                    return out;
                }
                // The open mic went away: the helper stops its take (its last words and done still come)
                self.last = now;
                match self.takes.back_mut() {
                    Some(t) if !t.stopped => {
                        t.stopped = true;
                        to(t.owner.clone(), &said)
                    }
                    _ => Vec::new(),
                }
            }
            // model-missing, load-failed: the helper ends
            Said::Error(_) => self.down(said),
            Said::Level(_) => match self.takes.back() {
                Some(t) if !t.stopped && t.listen <= self.answered => {
                    self.last = now;
                    to(t.owner.clone(), &said)
                }
                _ => Vec::new(),
            },
            // Partial, final, behind, done: the front take's, once its listen was answered
            _ => {
                let Some(t) = self.takes.front().filter(|t| t.listen <= self.answered) else { return Vec::new() };
                let owner = t.owner.clone();
                self.last = now;
                if said == Said::Done {
                    self.takes.pop_front();
                }
                to(owner, &said)
            }
        }
    }

    // The helper's stdout closed (it ended, or never started): a take still on hears it failed
    pub fn exited(&mut self) -> Vec<Out> {
        self.down(Said::Error("exited".into()))
    }

    // Unloaded, switched off or removed: the helper quits, a take still on is done
    pub fn quit(&mut self) -> Vec<Out> {
        if !self.up {
            return Vec::new();
        }
        let mut out = vec![Out::Quit];
        out.extend(self.down(Said::Done));
        out
    }

    // Time to unload
    pub fn due(&self, now: Instant) -> bool {
        self.up && now.duration_since(self.last) >= UNLOAD
    }
}

// --- The prompt bar's mic (app.rs) ---

// The wave's bars, newest at the right; a level under QUIET (RMS) is silence and lies flat
pub const WAVE_BARS: usize = 30;
const QUIET: f32 = 0.01;
// Reduced motion: the wave holds this shape while speech is heard (N12)
const STILL: [f32; WAVE_BARS] =
    [0.3, 0.5, 0.4, 0.7, 0.5, 0.3, 0.6, 0.8, 0.5, 0.4, 0.6, 0.9, 0.6, 0.4, 0.5, 0.7, 0.5, 0.3, 0.6, 0.8, 0.6, 0.4, 0.5, 0.7, 0.4, 0.3, 0.6, 0.8, 0.5, 0.3];

// What the user did at the bar
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MicIn {
    Click,
    Down, // the mouse button went down on the mic (Hold to record)
    Up,
    Enter, // the bar sends, or goes
    Typed,
    Listen, // the bar opened for an Input step with Listen right away
}

// What voice input is then asked for the bar
#[derive(Debug, PartialEq)]
pub enum MicAct {
    Start,
    Stop,
    Cancel,
    Privacy, // Windows' microphone privacy page
}

// What the bar shows (overlay.slint): the main button ("send", "mic", "stop", "warn": not enough memory, "blocked": the
// mic is blocked in Windows), the quiet mic beside the paperclip ("" or one of the mic's), the wave, what follows the
// text (MARK_*), the words not final yet, and a hint for an error ("": the bar's own)
#[derive(Debug, PartialEq)]
pub struct MicLook {
    pub main: &'static str,
    pub quiet: &'static str,
    pub wave: bool,
    pub mark: i32,
    pub partial: String,
    pub hint: &'static str,
}

pub const MARK_LOADING: i32 = 1; // three dots: recording while the model loads
pub const MARK_BEHIND: i32 = 2; // one pulsing dot: catching up

// Helpers that ended unannounced (crashed, or ended from outside) since one last loaded the model: after the first, the
// next use starts a new one; a second in a row means it can't run here, so none starts until a retry (Client::failed)
#[derive(Default)]
pub struct Exits(u32);

impl Exits {
    pub fn ready(&mut self) {
        self.0 = 0;
    }

    // true: give up until a retry
    pub fn exited(&mut self) -> bool {
        self.0 += 1;
        self.0 >= 2
    }
}

// The bar's mic: what voice input said to it (voiceReady, voicePartial, …) and what the user did turned into what it
// shows and what it asks. Partials show after the text until their final commits them; typing or Escape stops
// listening, Enter drops what isn't final.
#[derive(Default)]
pub struct BarMic {
    listening: bool, // the mic records
    held: bool,      // since the mouse button went down on it (Hold to record): its release stops it
    opened: bool,    // the mic opened for this take (a level came): a mic error then ends a take that still finishes
    muted: bool,     // cancelled: nothing more of those takes counts until the next start
    takes: u32,      // takes whose words may still come (each until its voiceDone): the one recording, one decoding
    ready: bool,     // the model is loaded
    behind: bool,
    partial: String,
    error: Option<String>,
    wave: VecDeque<f32>,
}

impl BarMic {
    // A take is on or still decoding: closing the bar cancels it
    pub fn busy(&self) -> bool {
        self.listening || self.takes > 0
    }

    // Listening while the mouse button is down (Hold to record): app.rs stops it once the button is up anywhere
    pub fn held(&self) -> bool {
        self.held
    }

    // hold: Hold to record (the mic listens while the button is down; a click does nothing more)
    pub fn act(&mut self, input: MicIn, hold: bool) -> Option<MicAct> {
        let blocked = self.error.as_deref() == Some(MIC_BLOCKED);
        match input {
            MicIn::Click | MicIn::Down if (input == MicIn::Down) == hold && blocked => {
                self.error = None;
                Some(MicAct::Privacy)
            }
            // A click on Stop stops, Hold to record or not
            MicIn::Click if self.listening => self.stop(),
            MicIn::Click | MicIn::Down | MicIn::Listen if !self.listening && (input == MicIn::Listen || (input == MicIn::Down) == hold) => {
                // An earlier take still decoding goes on to its words and done
                (self.listening, self.ready, self.error) = (true, false, None);
                (self.held, self.opened, self.muted) = (input == MicIn::Down, false, false);
                self.takes += 1;
                self.wave.clear();
                Some(MicAct::Start)
            }
            MicIn::Up if hold && self.listening => self.stop(),
            MicIn::Typed if self.listening => self.stop(),
            MicIn::Enter if self.busy() => {
                *self = BarMic { error: self.error.take(), muted: true, ..BarMic::default() };
                Some(MicAct::Cancel)
            }
            _ => None,
        }
    }

    fn stop(&mut self) -> Option<MicAct> {
        (self.listening, self.held) = (false, false);
        self.wave.clear();
        Some(MicAct::Stop)
    }

    // A voice op for this bar; Some: a final's words, for the caret
    pub fn heard(&mut self, op: &serde_json::Value) -> Option<String> {
        match op["op"].as_str()? {
            "voiceReady" => self.ready = true,
            "voiceLevel" if self.listening => {
                self.opened = true;
                let v = op["v"].as_f64().unwrap_or(0.0) as f32;
                self.wave.push_back(if v < QUIET { 0.0 } else { ((20.0 * v.log10() + 40.0) / 34.0).clamp(0.1, 1.0) });
                while self.wave.len() > WAVE_BARS {
                    self.wave.pop_front();
                }
            }
            "voiceBehind" => self.behind = op["v"] == true,
            "voicePartial" if self.muted => {}
            "voiceFinal" if self.muted => {}
            "voicePartial" if !self.behind => self.partial = op["text"].as_str().unwrap_or("").to_string(),
            "voiceFinal" => {
                self.partial.clear();
                return op["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
            }
            "voiceDone" if self.takes > 1 => self.takes -= 1,
            "voiceDone" => *self = BarMic { error: self.error.take(), ..BarMic::default() },
            "voiceError" => {
                let code = op["code"].as_str().unwrap_or("").to_string();
                let mic = code == NO_MIC || code == MIC_BLOCKED;
                if mic && self.opened {
                    // A lost mic: its take still sends its last words and done
                } else if mic {
                    // The listen's answer: its mic didn't open, so there's no take (an older one may still decode)
                    self.takes = self.takes.saturating_sub(1);
                } else {
                    // The helper is gone, and every take with it
                    self.partial.clear();
                    self.takes = 0;
                }
                (self.listening, self.held, self.error) = (false, false, Some(code));
                self.wave.clear();
            }
            _ => {}
        }
        None
    }

    // on: voice input may run for this bar; empty: nothing typed or attached
    pub fn look(&self, on: bool, empty: bool) -> MicLook {
        let partial = self.partial.clone();
        if !on {
            return MicLook { main: "send", quiet: "", wave: false, mark: 0, partial, hint: "" };
        }
        let (mic, hint) = match self.error.as_deref() {
            None => ("mic", ""),
            Some("no-memory") => ("warn", "Not enough memory"),
            Some(MIC_BLOCKED) => ("blocked", "Microphone blocked in Windows"),
            Some(NO_MIC) => ("mic", "No microphone"),
            Some(_) => ("mic", "Voice input couldn't start"),
        };
        let (main, quiet) = if self.listening {
            ("stop", "")
        } else if empty {
            (mic, "")
        } else {
            ("send", mic)
        };
        let mark = if self.listening && !self.ready {
            MARK_LOADING
        } else if self.takes > 0 && self.behind {
            MARK_BEHIND
        } else {
            0
        };
        MicLook { main, quiet, wave: self.listening, mark, partial, hint }
    }

    // The wave's bars, 0-1 (0: silence); still: reduced motion, the wave doesn't run
    pub fn wave(&self, still: bool) -> Vec<f32> {
        let mut out = vec![0.0; WAVE_BARS];
        if still {
            if self.wave.back().is_some_and(|&v| v > 0.0) {
                out = STILL.to_vec();
            }
        } else {
            out[WAVE_BARS - self.wave.len()..].iter_mut().zip(&self.wave).for_each(|(o, v)| *o = *v);
        }
        out
    }
}

// Words joined to the text before them: a space unless it's empty or ends in one
fn joined(before: &str, words: &str) -> String {
    let gap = if before.is_empty() || before.ends_with(char::is_whitespace) { "" } else { " " };
    format!("{before}{gap}{words}")
}

// A final's words at the caret (a byte offset), spaced from the text around them: the new text and caret
pub fn insert_at(text: &str, caret: usize, words: &str) -> (String, usize) {
    let mut at = caret.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let (before, after) = text.split_at(at);
    let mut out = joined(before, words);
    let caret = out.len();
    if !after.is_empty() && !after.starts_with(char::is_whitespace) {
        out.push(' ');
    }
    out.push_str(after);
    (out, caret)
}

// The text with the words not final yet after it, as the bar draws them under the text ("": none)
pub fn ghost(text: &str, partial: &str) -> String {
    if partial.is_empty() {
        String::new()
    } else {
        joined(text, partial)
    }
}

// The mic menu's rows from voice input's state ({device, devices}): Default, Communications, then each microphone, as
// (id, name, picked). A chosen one that's gone is Default (the helper falls back to it).
pub fn mic_rows(state: &serde_json::Value) -> Vec<(String, String, bool)> {
    let mut rows: Vec<(String, String, bool)> = vec![("default".into(), "Default".into(), false), ("communications".into(), "Communications".into(), false)];
    for d in state["devices"].as_array().into_iter().flatten() {
        if let (Some(id), Some(name)) = (d["id"].as_str(), d["name"].as_str()) {
            rows.push((id.into(), name.into(), false));
        }
    }
    let device = state["device"].as_str().unwrap_or("default");
    let picked = rows.iter().position(|r| r.0 == device).unwrap_or(0);
    rows[picked].2 = true;
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    // One helper ended from outside doesn't stop the next use starting another; two in a row without a load do
    #[test]
    fn one_exit_lets_the_next_use_start_a_helper() {
        let mut e = Exits::default();
        assert!(!e.exited(), "the first: the next bar starts one");
        e.ready();
        assert!(!e.exited(), "it had loaded again: still the first");
        assert!(e.exited(), "the second without a load: give up until a retry");
    }

    fn sine(rate: u32, hz: f64, secs: f64) -> Vec<f32> {
        (0..(rate as f64 * secs) as usize).map(|i| (0.5 * (2.0 * PI * hz * i as f64 / rate as f64).sin()) as f32).collect()
    }

    // Upward zero crossings a second
    fn frequency(s: &[f32]) -> f64 {
        let ups = s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        ups as f64 * RATE as f64 / s.len() as f64
    }

    fn rms(s: &[f32]) -> f64 {
        (s.iter().map(|&x| x as f64 * x as f64).sum::<f64>() / s.len() as f64).sqrt()
    }

    #[test]
    fn resampler_keeps_length_and_pitch() {
        for rate in [8000, 11025, 16000, 22050, 44100, 48000, 96000, 192_000, 22_051] {
            let input = sine(rate, 1000.0, 2.0);
            let mut r = Resampler::new(rate);
            let mut out = r.push(&input);
            out.extend(r.flush());
            let want = input.len() as f64 * RATE as f64 / rate as f64;
            assert!((out.len() as f64 - want).abs() <= 2.0, "{rate}: {} samples, want {want}", out.len());
            // Away from the edges: the same 1 kHz tone at the same loudness
            let mid = &out[2000..out.len() - 2000];
            assert!((frequency(mid) - 1000.0).abs() < 10.0, "{rate}: {} Hz", frequency(mid));
            assert!((rms(mid) - 0.5 / 2f64.sqrt()).abs() < 0.01, "{rate}: rms {}", rms(mid));
        }
    }

    #[test]
    fn resampler_is_identity_at_16k_and_cuts_highs() {
        let input = sine(16000, 440.0, 0.5);
        let mut r = Resampler::new(16000);
        let mut out = r.push(&input);
        out.extend(r.flush());
        assert_eq!(out.len(), input.len());
        assert!(out.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-6));
        // 12 kHz from a 48 kHz mic would fold to 4 kHz: filtered out instead
        let mut r = Resampler::new(48000);
        let out = r.push(&sine(48000, 12000.0, 1.0));
        assert!(rms(&out[1000..]) < 0.01, "rms {}", rms(&out[1000..]));
    }

    #[test]
    fn odd_device_chunks_make_exact_blocks() {
        let input = sine(44100, 300.0, 3.0);
        let mut whole = Resampler::new(44100);
        let want = whole.push(&input);
        let mut feed = Feed::default();
        feed.open(44100);
        let (mut blocks, mut at, mut i) = (Vec::new(), 0, 0);
        let sizes = [1, 441, 7, 1000, 480, 4410, 13, 448];
        while at < input.len() {
            let n = sizes[i % sizes.len()].min(input.len() - at);
            feed.push(&input[at..at + n]);
            while let Some(b) = feed.block() {
                assert_eq!(b.len(), BLOCK);
                blocks.push(b);
            }
            (at, i) = (at + n, i + 1);
        }
        assert_eq!(blocks.len(), want.len() / BLOCK);
        // Streamed in odd chunks, the same samples as in one go
        assert_eq!(blocks.concat(), want[..blocks.len() * BLOCK]);
    }

    #[test]
    fn stop_sends_the_rest_and_silence_in_whole_blocks() {
        let mut feed = Feed::default();
        assert!(feed.is_empty());
        feed.open(16000);
        let input = sine(16000, 200.0, 0.1);
        feed.push(&input);
        assert!(!feed.is_empty() && feed.block().is_none());
        let blocks = feed.finish();
        assert!(blocks.iter().all(|b| b.len() == BLOCK));
        let all = blocks.concat();
        assert!(all[..input.len()].iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-6), "nothing lost");
        assert!(all[all.len() - TAIL..].iter().all(|&s| s == 0.0), "0.3 s of silence at the end");
        assert!(feed.is_empty());
        // Nothing recorded: one block of silence
        assert_eq!(feed.finish(), vec![vec![0.0; BLOCK]]);
    }

    #[test]
    fn behind_past_3_s_until_down_to_1_s() {
        let mut feed = Feed::default();
        feed.open(16000);
        feed.push(&vec![0.1; 2 * RATE as usize]);
        assert_eq!(feed.behind(), None);
        feed.push(&vec![0.1; RATE as usize + 100]);
        assert_eq!(feed.behind(), Some(true));
        assert!(feed.is_behind());
        // Fed down to ~2.4 s, then ~1.3 s: still behind; under 1 s it's caught up
        feed.block();
        assert_eq!(feed.behind(), None);
        feed.block();
        feed.block();
        assert_eq!(feed.behind(), None);
        feed.block();
        assert_eq!(feed.behind(), Some(false));
        assert_eq!(feed.behind(), None);
        feed.push(&vec![0.1; 3 * RATE as usize]);
        assert_eq!(feed.behind(), Some(true));
        feed.clear();
        assert_eq!(feed.behind(), Some(false));
    }

    #[test]
    fn mix_formats_to_mono() {
        // 48 kHz stereo float, WAVEFORMATEXTENSIBLE
        let mut ext = vec![0xFE, 0xFF, 2, 0, 0x80, 0xBB, 0, 0, 0, 0, 0, 0, 8, 0, 32, 0, 22, 0, 32, 0, 3, 0, 0, 0];
        ext.extend([3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
        let f = format_of(&ext).unwrap();
        assert_eq!(f, Format { rate: 48000, channels: 2, sample: Sample::F32 });
        let frames: Vec<u8> = [0.5f32, -0.25, 1.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(f.mono(&frames), vec![0.125, 0.5]);
        // 44.1 kHz mono PCM16 and PCM24
        let pcm = |bits: u16| [&[1u8, 0, 1, 0][..], &44100u32.to_le_bytes(), &[0; 6], &bits.to_le_bytes()].concat();
        let f16 = format_of(&pcm(16)).unwrap();
        assert_eq!((f16.rate, f16.sample), (44100, Sample::I16));
        assert_eq!(f16.mono(&[0x00, 0x40, 0x00, 0xC0]), vec![0.5, -0.5]);
        let f24 = format_of(&pcm(24)).unwrap();
        assert_eq!(f24.mono(&[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0]), vec![0.5, -0.5]);
        // 8-bit, a rate out of range, too short: not read
        assert_eq!(format_of(&pcm(8)), None);
        assert_eq!(format_of(&[&[1u8, 0, 1, 0][..], &4000u32.to_le_bytes(), &[0; 6], &16u16.to_le_bytes()].concat()), None);
        assert_eq!(format_of(&[1, 0, 1]), None);
    }

    #[test]
    fn level_at_most_15_a_second() {
        let mut level = Level::default();
        let t = Instant::now();
        assert_eq!(level.add(&[0.5, -0.5], t), Some(0.5));
        assert_eq!(level.add(&[1.0; 10], t + Duration::from_millis(30)), None);
        let v = level.add(&[0.0; 10], t + Duration::from_millis(70)).unwrap();
        assert!((v - 0.5f32.sqrt()).abs() < 1e-6, "both packets since the last: {v}");
    }

    #[test]
    fn protocol_lines() {
        let lines: Vec<String> = [
            Event::Ready,
            Event::Listening,
            Event::Level(0.1234),
            Event::Level(3.0),
            Event::Level(f32::NAN),
            Event::Behind(true),
            Event::Partial("say \"hi\"\n"),
            Event::Final("Мадагаскар 日本"),
            Event::Done,
            Event::Error(MIC_BLOCKED),
        ]
        .iter()
        .map(Event::line)
        .collect();
        assert_eq!(
            lines,
            [
                r#"{"t":"ready"}"#,
                r#"{"t":"listening"}"#,
                r#"{"t":"level","v":0.123}"#,
                r#"{"t":"level","v":1}"#,
                r#"{"t":"level","v":0}"#,
                r#"{"t":"behind","v":true}"#,
                r#"{"t":"partial","text":"say \"hi\"\n"}"#,
                r#"{"t":"final","text":"Мадагаскар 日本"}"#,
                r#"{"t":"done"}"#,
                r#"{"t":"error","code":"mic-blocked"}"#,
            ]
        );
        assert!(lines.iter().all(|l| serde_json::from_str::<serde_json::Value>(l).is_ok() && !l.contains('\n')));
    }

    #[test]
    fn stdin_commands() {
        assert_eq!(command("listen default"), Some(Command::Listen("default".into())));
        assert_eq!(command("listen\r"), Some(Command::Listen("default".into())));
        assert_eq!(command("listen communications\r\n"), Some(Command::Listen("communications".into())));
        let id = "{0.0.1.00000000}.{a3c7 e5f0-1b2c}";
        assert_eq!(command(&format!("listen {id}")), Some(Command::Listen(id.into())));
        assert_eq!(command("stop"), Some(Command::Stop));
        assert_eq!(command(" cancel "), Some(Command::Cancel));
        assert_eq!(command("quit"), Some(Command::Quit));
        assert_eq!(command("listening"), None);
        assert_eq!(command(""), None);
    }

    #[test]
    fn languages_it_hears() {
        let l = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(language(&l(&["de"])).as_deref(), Some("de"));
        assert_eq!(language(&l(&["nn", "uk"])).as_deref(), Some("uk"), "one heard: its code");
        assert_eq!(language(&l(&["en", "de"])).as_deref(), Some("auto"));
        assert_eq!(language(&l(&["lv", "lt", "is", "nn"])), None, "none heard: no voice input");
        assert_eq!(language(&[]), None);
        // Windows' language when none is chosen (route::user_languages) is used the same way: one is forced
        assert_eq!(language(&l(&["en"])).as_deref(), Some("en"));
        assert_eq!(language(&l(&["is"])), None);
        assert_eq!(heard(&l(&["de", "lv", "en", "is"])), (l(&["de", "en"]), l(&["lv", "is"])));
        assert_eq!(HEARD.len() + ["nn", "lv", "lt", "is"].len(), 21, "Rondell's 21 languages");
    }

    #[test]
    fn helper_lines_read_back() {
        for (e, s) in [
            (Event::Ready, Said::Ready),
            (Event::Level(0.25), Said::Level(0.25)),
            (Event::Behind(true), Said::Behind(true)),
            (Event::Partial("say \"hi\""), Said::Partial("say \"hi\"".into())),
            (Event::Final("Мадагаскар"), Said::Final("Мадагаскар".into())),
            (Event::Done, Said::Done),
            (Event::Error(NO_MIC), Said::Error(NO_MIC.into())),
        ] {
            assert_eq!(said(&e.line()), Some(s));
        }
        assert_eq!(said("not json"), None);
        assert_eq!(said(r#"{"t":"other"}"#), None);
    }

    #[test]
    fn page_ops_and_the_listen_line() {
        let chat = || Some(Owner::Chat("a.html".into()));
        assert_eq!(ask_of("voiceStart", chat()), Some(Ask::Start(Owner::Chat("a.html".into()))));
        assert_eq!(ask_of("voiceCancel", Some(Owner::Note)), Some(Ask::Cancel(Owner::Note)));
        assert_eq!(ask_of("voiceStop", None), None, "no page listens");
        assert_eq!(ask_of("voiceHold:1", None), Some(Ask::Hold(true)));
        assert_eq!(ask_of("voiceHold:0", chat()), Some(Ask::Hold(false)));
        assert_eq!(ask_of("voiceDevice: {0.0.1}.{ab c} ", None), Some(Ask::Device("{0.0.1}.{ab c}".into())));
        assert_eq!(ask_of("voiceDevice:x\nquit", None), None, "one line to the helper");
        assert_eq!(ask_of("voicePrivacy", None), Some(Ask::Privacy));
        assert_eq!(ask_of("voiceOther", chat()), None);
        assert_eq!(listen_line("communications"), "listen communications");
        assert_eq!(listen_line("x\r\nquit"), "listen default");
        assert_eq!(listen_line(" "), "listen default");
    }

    fn lines(out: &[Out]) -> Vec<&str> {
        out.iter().filter_map(|o| if let Out::Line(l) = o { Some(l.as_str()) } else { None }).collect()
    }

    fn pages(out: &[Out]) -> Vec<(Owner, String)> {
        out.iter().filter_map(|o| if let Out::Page(w, op) = o { Some((w.clone(), op["op"].as_str().unwrap_or("").to_string())) } else { None }).collect()
    }

    // A helper that ends while a bar is open but not listening: the bar hears it and says so, once (it owns no
    // take); a click tries again. Unloading is no failure, and a model that fails to load reaches it too.
    #[test]
    fn an_open_bar_hears_the_helper_end() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let bar = Owner::Bar(7);
        r.watch(bar.clone());
        assert_eq!(r.preload(true, t), [Out::Spawn]);
        assert!(pages(&r.heard(Said::Ready, t)).is_empty(), "an idle bar shows no loading state");
        assert_eq!(pages(&r.exited()), [(bar.clone(), "voiceError".into())]);
        r.preload(true, t);
        assert!(pages(&r.quit()).is_empty(), "unloading isn't a failure");
        r.preload(true, t);
        assert_eq!(pages(&r.heard(Said::Error("load-failed".into()), t)), [(bar.clone(), "voiceError".into())]);
        // listening: it hears the end once, as its take's owner
        r.start(bar.clone(), listen_line("default"), true, t);
        assert_eq!(pages(&r.exited()), [(bar.clone(), "voiceError".into())]);
        let mut m = BarMic::default();
        m.heard(&serde_json::json!({"op": "voiceError", "code": "exited"}));
        let look = m.look(true, true);
        assert_eq!((look.main, look.hint), ("mic", "Voice input couldn't start"));
        assert_eq!(m.act(MicIn::Click, false), Some(MicAct::Start));
    }

    #[test]
    fn a_second_owner_cancels_the_first() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let (chat, note) = (Owner::Chat("a.html".into()), Owner::Note);
        let out = r.start(chat.clone(), listen_line("default"), true, t);
        assert_eq!(out[0], Out::Spawn);
        assert_eq!(lines(&out), ["listen default"]);
        assert!(pages(&out).is_empty(), "not loaded: no voiceReady yet");
        assert_eq!(pages(&r.heard(Said::Ready, t)), [(chat.clone(), "voiceReady".into())]);
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Partial("hey".into()), t)), [(chat.clone(), "voicePartial".into())]);
        // The note starts: the chat's take is cancelled and the chat page told it's done
        let out = r.start(note.clone(), listen_line("default"), true, t);
        assert_eq!(lines(&out), ["cancel", "listen default"]);
        assert_eq!(pages(&out), [(chat.clone(), "voiceDone".into()), (note.clone(), "voiceReady".into())]);
        // The chat take's words still in the pipe reach no one; the note's after its listening
        assert!(r.heard(Said::Final("goodbye".into()), t).is_empty());
        assert!(r.heard(Said::Level(0.2), t).is_empty());
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Level(0.2), t)), [(note.clone(), "voiceLevel".into())]);
        // Only the session's owner stops it; done ends it
        assert!(r.stop(&chat, t).is_empty());
        assert_eq!(lines(&r.stop(&note, t)), ["stop"]);
        assert_eq!(pages(&r.heard(Said::Final("ready".into()), t)), [(note.clone(), "voiceFinal".into())]);
        assert_eq!(pages(&r.heard(Said::Done, t)), [(note.clone(), "voiceDone".into())]);
        assert!(r.heard(Said::Partial("x".into()), t).is_empty(), "after done: no one");
    }

    #[test]
    fn a_stopped_take_finishes_for_its_owner() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let (chat, note) = (Owner::Chat("a.html".into()), Owner::Note);
        r.start(chat.clone(), listen_line("default"), true, t);
        r.heard(Said::Ready, t);
        r.heard(Said::Listening, t);
        assert_eq!(lines(&r.stop(&chat, t)), ["stop"]);
        // The note starts while the chat's stop still decodes: nothing is cancelled
        let out = r.start(note.clone(), listen_line("default"), true, t);
        assert_eq!(lines(&out), ["listen default"]);
        assert_eq!(pages(&out), [(note.clone(), "voiceReady".into())]);
        assert!(r.heard(Said::Level(0.3), t).is_empty(), "the note's mic isn't open yet");
        assert_eq!(pages(&r.heard(Said::Final("one two".into()), t)), [(chat.clone(), "voiceFinal".into())]);
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Level(0.3), t)), [(note.clone(), "voiceLevel".into())]);
        assert_eq!(pages(&r.heard(Said::Done, t)), [(chat.clone(), "voiceDone".into())]);
        assert_eq!(pages(&r.heard(Said::Partial("hi".into()), t)), [(note.clone(), "voicePartial".into())]);
        assert!(r.cancel(&chat, t).is_empty(), "the chat's take is done");
        // A take cancelled while it still decodes behind a newer one ends heard by no one, the newer one untouched
        assert_eq!(lines(&r.stop(&note, t)), ["stop"]);
        r.start(chat.clone(), listen_line("default"), true, t);
        assert!(lines(&r.cancel(&note, t)).is_empty());
        assert!(r.heard(Said::Final("bye".into()), t).is_empty());
        assert!(r.heard(Said::Done, t).is_empty());
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Partial("hey".into()), t)), [(chat.clone(), "voicePartial".into())]);
        assert!(r.busy());
    }

    #[test]
    fn nothing_reaches_anyone_after_a_cancel() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let bar = Owner::Bar(3);
        r.start(bar.clone(), listen_line("default"), true, t);
        r.heard(Said::Listening, t);
        assert!(r.cancel(&Owner::Note, t).is_empty(), "not the note's");
        assert_eq!(lines(&r.cancel(&bar, t)), ["cancel"]);
        for s in [Said::Partial("a".into()), Said::Final("a".into()), Said::Behind(false), Said::Level(0.1), Said::Done, Said::Ready] {
            assert!(pages(&r.heard(s, t)).is_empty());
        }
        // A mic answering a listen no one waits for is shut
        assert_eq!(lines(&r.heard(Said::Listening, t)), ["cancel"]);
        // Its mic didn't open: the session is over
        r.start(bar.clone(), listen_line("default"), true, t);
        assert_eq!(pages(&r.heard(Said::Error(MIC_BLOCKED.into()), t)), [(bar.clone(), "voiceError".into())]);
        assert!(r.heard(Said::Partial("a".into()), t).is_empty());
        // The model is missing: the helper ends, the next start spawns again
        r.start(bar.clone(), listen_line("default"), true, t);
        assert_eq!(pages(&r.heard(Said::Error(MODEL_MISSING.into()), t)), [(bar.clone(), "voiceError".into())]);
        assert!(!r.up() && r.exited().is_empty());
        assert_eq!(r.start(bar, listen_line("default"), true, t)[0], Out::Spawn);
    }

    #[test]
    fn a_page_hears_when_its_mic_opens() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let (chat, note, bar) = (Owner::Chat("a.html".into()), Owner::Note, Owner::Bar(2));
        // The chat's take is stopped before its mic opened: that listening is no one's, the note's is the note's
        r.start(chat.clone(), listen_line("default"), true, t);
        r.start(note.clone(), listen_line("default"), true, t);
        assert!(r.heard(Said::Listening, t).is_empty());
        assert_eq!(pages(&r.heard(Said::Listening, t)), [(note.clone(), "voiceListening".into())]);
        assert!(r.heard(Said::Listening, t).is_empty(), "a listening no one asked for");
        assert!(r.heard(Said::Done, t).is_empty(), "the chat's stopped take ends heard by no one");
        // A mic that didn't open: the error, then done (no take); the note's stopped take still finishes
        r.stop(&note, t);
        r.start(chat.clone(), listen_line("default"), true, t);
        assert_eq!(pages(&r.heard(Said::Error(MIC_BLOCKED.into()), t)), [(chat.clone(), "voiceError".into()), (chat.clone(), "voiceDone".into())]);
        assert_eq!(pages(&r.heard(Said::Final("x".into()), t)), [(note.clone(), "voiceFinal".into())]);
        assert_eq!(pages(&r.heard(Said::Done, t)), [(note.clone(), "voiceDone".into())]);
        // A mic lost after it opened: the error alone, the helper's done follows
        r.start(chat.clone(), listen_line("default"), true, t);
        assert_eq!(pages(&r.heard(Said::Listening, t)), [(chat.clone(), "voiceListening".into())]);
        assert_eq!(pages(&r.heard(Said::Error(NO_MIC.into()), t)), [(chat.clone(), "voiceError".into())]);
        assert_eq!(pages(&r.heard(Said::Done, t)), [(chat.clone(), "voiceDone".into())]);
        // Stopped before its mic opened: no listening
        r.start(note.clone(), listen_line("default"), true, t);
        r.stop(&note, t);
        assert!(r.heard(Said::Listening, t).is_empty());
        r.heard(Said::Done, t);
        // A bar hears neither (BarMic counts its takes by level and error)
        r.start(bar.clone(), listen_line("default"), true, t);
        assert!(r.heard(Said::Listening, t).is_empty());
        r.stop(&bar, t);
        r.start(bar.clone(), listen_line("default"), true, t);
        assert_eq!(pages(&r.heard(Said::Error(NO_MIC.into()), t)), [(bar, "voiceError".into())]);
    }

    #[test]
    fn a_cancel_before_the_mic_answers_leaves_the_older_take() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let (note, chat, bar) = (Owner::Note, Owner::Chat("a.html".into()), Owner::Bar(4));
        r.start(note.clone(), listen_line("default"), true, t);
        r.heard(Said::Ready, t);
        r.heard(Said::Listening, t);
        r.stop(&note, t);
        // The chat listens while the note's take still decodes and cancels before its mic answers: a cancel would drop
        // the note's take in the helper if that mic doesn't open
        r.start(chat.clone(), listen_line("default"), true, t);
        assert!(!lines(&r.cancel(&chat, t)).contains(&"cancel"));
        assert!(r.heard(Said::Error(MIC_BLOCKED.into()), t).is_empty());
        assert_eq!(pages(&r.heard(Said::Final("one".into()), t)), [(note.clone(), "voiceFinal".into())]);
        assert_eq!(pages(&r.heard(Said::Done, t)), [(note.clone(), "voiceDone".into())]);
        r.start(bar.clone(), listen_line("default"), true, t);
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Level(0.2), t)), [(bar.clone(), "voiceLevel".into())]);
        assert_eq!(pages(&r.heard(Said::Partial("hi".into()), t)), [(bar.clone(), "voicePartial".into())]);
        // A mic that did open: its take ends heard by no one, the next take's words are its owner's
        r.stop(&bar, t);
        r.start(chat.clone(), listen_line("default"), true, t);
        assert!(!lines(&r.cancel(&chat, t)).contains(&"cancel"));
        assert!(r.heard(Said::Listening, t).is_empty());
        assert_eq!(pages(&r.heard(Said::Done, t)), [(bar.clone(), "voiceDone".into())]);
        assert!(r.heard(Said::Final("gone".into()), t).is_empty());
        assert!(r.heard(Said::Done, t).is_empty());
        r.start(note.clone(), listen_line("default"), true, t);
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Partial("hey".into()), t)), [(note, "voicePartial".into())]);
    }

    #[test]
    fn a_start_before_the_mic_answers_leaves_the_older_take() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let (note, chat, bar) = (Owner::Note, Owner::Chat("a.html".into()), Owner::Bar(5));
        r.start(note.clone(), listen_line("default"), true, t);
        r.heard(Said::Ready, t);
        r.heard(Said::Listening, t);
        r.stop(&note, t);
        // The chat listens while the note's take still decodes; the bar starts before the chat's mic answers
        r.start(chat.clone(), listen_line("default"), true, t);
        let out = r.start(bar.clone(), listen_line("default"), true, t);
        assert_eq!(lines(&out), ["stop", "listen default"]);
        assert_eq!(pages(&out), [(chat.clone(), "voiceDone".into()), (bar.clone(), "voiceReady".into())]);
        assert!(r.heard(Said::Error(MIC_BLOCKED.into()), t).is_empty());
        assert_eq!(pages(&r.heard(Said::Final("one".into()), t)), [(note.clone(), "voiceFinal".into())]);
        assert_eq!(pages(&r.heard(Said::Done, t)), [(note, "voiceDone".into())]);
        r.heard(Said::Listening, t);
        assert_eq!(pages(&r.heard(Said::Level(0.2), t)), [(bar.clone(), "voiceLevel".into())]);
        assert_eq!(pages(&r.heard(Said::Partial("hi".into()), t)), [(bar, "voicePartial".into())]);
    }

    #[test]
    fn no_memory_starts_nothing() {
        let t = Instant::now();
        let mut r = Router::new(t);
        let out = r.start(Owner::Note, listen_line("default"), false, t);
        assert_eq!(out.len(), 1);
        assert!(matches!(&out[0], Out::Page(Owner::Note, op) if op["op"] == "voiceError" && op["code"] == "no-memory"));
        assert!(r.preload(false, t).is_empty() && !r.up());
        // A helper already up needs no more room
        assert_eq!(r.preload(true, t), [Out::Spawn]);
        assert_eq!(lines(&r.start(Owner::Note, listen_line("default"), false, t)), ["listen default"]);
    }

    #[test]
    fn it_unloads_five_minutes_after_the_last_use() {
        let t = Instant::now();
        let mut r = Router::new(t);
        assert!(!r.due(t + UNLOAD), "nothing to unload");
        r.preload(true, t);
        assert!(!r.due(t + UNLOAD - Duration::from_secs(1)) && r.due(t + UNLOAD));
        // Each sign of use restarts the five minutes: a preload, a start, what's heard while listening
        let t2 = t + Duration::from_secs(200);
        r.preload(true, t2);
        assert!(!r.due(t + UNLOAD) && r.due(t2 + UNLOAD));
        r.start(Owner::Note, listen_line("default"), true, t2);
        r.heard(Said::Listening, t2);
        let t3 = t2 + Duration::from_secs(280);
        r.heard(Said::Level(0.1), t3);
        assert!(!r.due(t2 + UNLOAD) && r.due(t3 + UNLOAD));
        // Quitting ends the session still on
        assert_eq!(r.quit(), [Out::Quit, Out::Page(Owner::Note, Said::Done.op())]);
        assert!(!r.due(t3 + UNLOAD) && r.quit().is_empty());
    }

    fn op(name: &str) -> serde_json::Value {
        serde_json::json!({"op": name})
    }

    #[test]
    fn the_bar_mic_shows_each_state() {
        let mut m = BarMic::default();
        let look = |m: &BarMic, empty: bool| {
            let l = m.look(true, empty);
            (l.main, l.quiet, l.wave, l.mark)
        };
        // Off: Send, as without voice input
        assert_eq!(m.look(false, true), MicLook { main: "send", quiet: "", wave: false, mark: 0, partial: String::new(), hint: "" });
        // Idle: the mic is the main button in an empty bar, beside the paperclip once there's text
        assert_eq!(look(&m, true), ("mic", "", false, 0));
        assert_eq!(look(&m, false), ("send", "mic", false, 0));
        // Listening while the model loads: Stop, the wave and three dots; then partials, frozen while behind
        assert_eq!(m.act(MicIn::Click, false), Some(MicAct::Start));
        assert_eq!(look(&m, false), ("stop", "", true, MARK_LOADING));
        m.heard(&op("voiceReady"));
        assert_eq!(look(&m, true), ("stop", "", true, 0));
        m.heard(&serde_json::json!({"op": "voicePartial", "text": "в Казани"}));
        m.heard(&serde_json::json!({"op": "voiceBehind", "v": true}));
        m.heard(&serde_json::json!({"op": "voicePartial", "text": "в Казани в"}));
        let l = m.look(true, false);
        assert_eq!((l.partial.as_str(), l.mark), ("в Казани", MARK_BEHIND));
        m.heard(&serde_json::json!({"op": "voiceBehind", "v": false}));
        // A final commits its words (trimmed) and the partial goes
        assert_eq!(m.heard(&serde_json::json!({"op": "voiceFinal", "text": " в Казани в субботу? "})).as_deref(), Some("в Казани в субботу?"));
        assert_eq!(m.heard(&serde_json::json!({"op": "voiceFinal", "text": " "})), None);
        assert!(m.look(true, false).partial.is_empty());
        // Stopped: Send and the quiet mic again; the take's done ends it
        assert_eq!(m.act(MicIn::Click, false), Some(MicAct::Stop));
        assert_eq!(look(&m, false), ("send", "mic", false, 0));
        assert!(m.busy());
        m.heard(&op("voiceDone"));
        assert!(!m.busy());
    }

    #[test]
    fn the_bar_mic_errors() {
        let error = |code: &str| serde_json::json!({"op": "voiceError", "code": code});
        let mut m = BarMic::default();
        m.act(MicIn::Click, false);
        m.heard(&error("no-memory"));
        let l = m.look(true, true);
        assert_eq!((l.main, l.hint, l.wave), ("warn", "Not enough memory", false));
        assert_eq!(m.look(true, false).quiet, "warn");
        // A click tries again
        assert_eq!(m.act(MicIn::Click, false), Some(MicAct::Start));
        m.heard(&error(MIC_BLOCKED));
        assert_eq!((m.look(true, true).main, m.look(true, true).hint), ("blocked", "Microphone blocked in Windows"));
        // Blocked: a click opens Windows' privacy page, the next one tries again
        assert_eq!(m.act(MicIn::Click, false), Some(MicAct::Privacy));
        assert_eq!(m.look(true, true).main, "mic");
        assert_eq!(m.act(MicIn::Click, false), Some(MicAct::Start));
        // A lost mic: its last words still come
        m.heard(&serde_json::json!({"op": "voicePartial", "text": "hello"}));
        m.heard(&error(NO_MIC));
        assert_eq!((m.look(true, true).hint, m.look(true, false).partial.as_str()), ("No microphone", "hello"));
        // Any other: the helper is gone, so is the partial
        m.act(MicIn::Click, false);
        m.heard(&serde_json::json!({"op": "voicePartial", "text": "hello"}));
        m.heard(&error("load-failed"));
        let l = m.look(true, true);
        assert_eq!((l.main, l.hint, l.partial.as_str(), m.busy()), ("mic", "Voice input couldn't start", "", false));
    }

    #[test]
    fn the_bar_mic_keys() {
        let mut m = BarMic::default();
        // Nothing to stop: Enter belongs to the bar (Escape always closes the bar and cancels its take: app.rs)
        assert_eq!(m.act(MicIn::Enter, false), None);
        // Typing stops listening (the words still come); Enter drops what isn't final
        m.act(MicIn::Click, false);
        assert_eq!(m.act(MicIn::Typed, false), Some(MicAct::Stop));
        assert_eq!(m.act(MicIn::Typed, false), None, "already stopped");
        m.heard(&serde_json::json!({"op": "voicePartial", "text": "not yet"}));
        assert_eq!(m.act(MicIn::Enter, false), Some(MicAct::Cancel));
        assert!(!m.busy() && m.look(true, false).partial.is_empty());
        // Hold to record: listening while the button is down; the click after it does nothing
        assert_eq!(m.act(MicIn::Click, true), None);
        assert_eq!(m.act(MicIn::Down, true), Some(MicAct::Start));
        assert_eq!(m.act(MicIn::Up, true), Some(MicAct::Stop));
        assert_eq!(m.act(MicIn::Click, true), None);
        assert_eq!((m.act(MicIn::Down, false), m.act(MicIn::Up, false)), (None, None));
        // Listen right away listens as the bar opens, Hold to record or not; a press and release stops it
        assert_eq!(m.act(MicIn::Listen, true), Some(MicAct::Start));
        assert_eq!((m.act(MicIn::Down, true), m.act(MicIn::Up, true)), (None, Some(MicAct::Stop)));
    }

    #[test]
    fn a_new_take_outlives_the_last_ones_done() {
        let mut m = BarMic::default();
        m.act(MicIn::Click, false);
        m.act(MicIn::Click, false);
        // Listening again while the first take still decodes: its done doesn't end the second
        m.act(MicIn::Click, false);
        m.heard(&op("voiceDone"));
        assert_eq!(m.look(true, true).main, "stop");
        m.act(MicIn::Click, false);
        m.heard(&op("voiceDone"));
        assert!(!m.busy());
    }

    #[test]
    fn hold_to_record_ends_on_any_release_or_a_click() {
        let mut m = BarMic::default();
        // Held from the press (app.rs stops it when the button is up anywhere: the mic pressed is gone, Stop is there)
        m.act(MicIn::Down, true);
        assert!(m.held());
        assert_eq!(m.act(MicIn::Up, true), Some(MicAct::Stop));
        assert!(!m.held());
        // Listening without a hold (Listen right away): a click on Stop stops it, Hold to record or not
        assert_eq!(m.act(MicIn::Listen, true), Some(MicAct::Start));
        assert!(!m.held());
        assert_eq!(m.act(MicIn::Click, true), Some(MicAct::Stop));
    }

    #[test]
    fn a_mic_error_ends_only_its_own_take() {
        let level = serde_json::json!({"op": "voiceLevel", "v": 0.1});
        let error = serde_json::json!({"op": "voiceError", "code": NO_MIC});
        let mut m = BarMic::default();
        // The mic went away mid-take: that take still finishes (its done comes)
        m.act(MicIn::Click, false);
        m.heard(&level);
        m.heard(&error);
        assert!(m.busy() && m.look(true, true).main == "mic");
        // Listening again: the lost take's done doesn't end the new one
        m.act(MicIn::Click, false);
        m.heard(&op("voiceDone"));
        assert_eq!(m.look(true, true).main, "stop");
        m.act(MicIn::Click, false);
        m.heard(&op("voiceDone"));
        assert!(!m.busy());
        // The mic didn't open at all: no take, no done to wait for
        m.act(MicIn::Click, false);
        m.heard(&error);
        assert!(!m.busy());
    }

    #[test]
    fn nothing_counts_after_enter_cancels() {
        let mut m = BarMic::default();
        m.act(MicIn::Click, false);
        m.act(MicIn::Click, false);
        m.act(MicIn::Click, false);
        assert_eq!(m.act(MicIn::Enter, false), Some(MicAct::Cancel));
        // A late word of a cancelled take goes nowhere
        assert_eq!(m.heard(&serde_json::json!({"op": "voiceFinal", "text": "late"})), None);
        m.heard(&serde_json::json!({"op": "voicePartial", "text": "late"}));
        assert!(m.look(true, true).partial.is_empty());
        // Until the next start
        m.act(MicIn::Click, false);
        assert_eq!(m.heard(&serde_json::json!({"op": "voiceFinal", "text": "new"})).as_deref(), Some("new"));
        // The router drops every take of that owner too: the older one still decoding reaches no one
        let t = Instant::now();
        let mut r = Router::new(t);
        let bar = Owner::Bar(1);
        r.start(bar.clone(), listen_line("default"), true, t);
        r.heard(Said::Listening, t);
        r.stop(&bar, t);
        r.start(bar.clone(), listen_line("default"), true, t);
        r.heard(Said::Listening, t);
        assert_eq!(lines(&r.cancel(&bar, t)), ["cancel"]);
        for s in [Said::Final("late".into()), Said::Done] {
            assert!(pages(&r.heard(s, t)).is_empty());
        }
    }

    #[test]
    fn the_wave_runs_from_the_right() {
        let mut m = BarMic::default();
        let level = |m: &mut BarMic, v: f64| m.heard(&serde_json::json!({"op": "voiceLevel", "v": v}));
        level(&mut m, 0.5);
        assert!(m.wave(false).iter().all(|&v| v == 0.0), "not listening");
        m.act(MicIn::Click, false);
        for v in [0.001, 0.02, 0.2, 1.0] {
            level(&mut m, v);
        }
        let w = m.wave(false);
        assert_eq!(w.len(), WAVE_BARS);
        // Silence lies flat; louder is taller, never past the top
        assert_eq!(w[WAVE_BARS - 4], 0.0);
        assert!(w[WAVE_BARS - 3] > 0.0 && w[WAVE_BARS - 3] < w[WAVE_BARS - 2] && w[WAVE_BARS - 1] == 1.0);
        for _ in 0..40 {
            level(&mut m, 0.2);
        }
        assert!(m.wave(false).iter().all(|&v| v > 0.0), "the oldest bars leave on the left");
        // Reduced motion: one still shape while speech is heard, flat in silence
        assert_eq!(m.wave(true), STILL);
        level(&mut m, 0.0);
        assert!(m.wave(true).iter().all(|&v| v == 0.0));
    }

    #[test]
    fn finals_go_in_at_the_caret() {
        assert_eq!(insert_at("", 0, "Hello"), ("Hello".into(), 5));
        assert_eq!(insert_at("Hello", 5, "world."), ("Hello world.".into(), 12));
        assert_eq!(insert_at("Hello ", 6, "world"), ("Hello world".into(), 11));
        assert_eq!(insert_at("Hello there", 5, "big"), ("Hello big there".into(), 9));
        assert_eq!(insert_at("ab", 1, "x"), ("a x b".into(), 3));
        // A caret inside a character, or past the end
        assert_eq!(insert_at("Привет", 3, "мир"), ("П мир ривет".into(), 9));
        assert_eq!(insert_at("Hi", 99, "there"), ("Hi there".into(), 8));
        assert_eq!(ghost("Какая погода будет", "в Казани"), "Какая погода будет в Казани");
        assert_eq!(ghost("", "hello"), "hello");
        assert_eq!(ghost("text", ""), "");
    }

    #[test]
    fn the_mic_menu_rows() {
        let state = serde_json::json!({"device": "{0.0.1}.{b}", "devices": [{"id": "{0.0.1}.{a}", "name": "Microphone (Realtek(R) Audio)"}, {"id": "{0.0.1}.{b}", "name": "マイク (USB Webcam)"}, {"name": "no id"}]});
        let rows = mic_rows(&state);
        let names: Vec<_> = rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(names, ["Default", "Communications", "Microphone (Realtek(R) Audio)", "マイク (USB Webcam)"]);
        assert_eq!(rows.iter().filter(|r| r.2).map(|r| r.0.as_str()).collect::<Vec<_>>(), ["{0.0.1}.{b}"]);
        // None chosen, or one that's gone: Default
        for device in [serde_json::Value::Null, "{gone}".into()] {
            assert!(mic_rows(&serde_json::json!({"device": device}))[0].2);
        }
        assert!(mic_rows(&serde_json::json!({"device": "communications"}))[1].2);
    }
}
