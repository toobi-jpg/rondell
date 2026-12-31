// What the answer turns push for their pages (core::CoreMsg::Stream), kept for a chat window (answer.rs, light/answer.rs)
// that opens or reloads mid-stream.
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::qsguard;

// What a turn pushed for one page's running turn (one nonce), kept so a page that opens or reloads mid-stream can
// catch up: consecutive text deltas are joined. Dropped two minutes after the turn ended (the page file is final then),
// or a quarter of an hour after its last push when it never ended (its turn died).
struct Stream {
    nonce: Value,
    ops: Vec<Value>,
    done: Option<Instant>,
    last: Instant,
}

const STREAM_KEPT: Duration = Duration::from_secs(120);
const STREAM_IDLE: Duration = Duration::from_secs(900);

// By page name, lowercase
#[derive(Default)]
pub struct Streams(HashMap<String, Stream>);

impl Streams {
    // A push: {"cmd": "qs-stream", file, nonce, turn, op, ...}, kept for its page. Some: that page's name; None: not one
    pub fn push(&mut self, v: &Value) -> Option<String> {
        if v["cmd"] != "qs-stream" {
            return None;
        }
        let file = v["file"].as_str().filter(|f| qsguard::page_name_ok(f))?.to_string();
        let now = Instant::now();
        self.0.retain(|_, s| match s.done {
            Some(t) => now.duration_since(t) < STREAM_KEPT,
            None => now.duration_since(s.last) < STREAM_IDLE,
        });
        let op = v["op"].as_str().unwrap_or("");
        // A follow-up refused because a turn is running (busy) is only for the page: the running turn's ops stay kept
        let refusal = op == "error" && v["busy"].as_bool() == Some(true);
        let key = file.to_lowercase();
        if !(refusal && self.0.get(&key).is_some_and(|s| s.nonce != v["nonce"])) {
            let s = self.0.entry(key).or_insert_with(|| Stream { nonce: v["nonce"].clone(), ops: Vec::new(), done: None, last: now });
            if s.nonce != v["nonce"] {
                *s = Stream { nonce: v["nonce"].clone(), ops: Vec::new(), done: None, last: now };
            }
            s.last = now;
            let joined = match s.ops.last_mut() {
                Some(last) if qsguard::joins(last["op"].as_str().unwrap_or(""), last.get("c").is_some(), op, v.get("t").is_some(), v.get("c").is_some()) => {
                    let t = last["t"].as_str().unwrap_or("").to_string() + v["t"].as_str().unwrap_or("");
                    last["t"] = Value::String(t);
                    true
                }
                _ => false,
            };
            // A sources push has every source so far: it takes the place of the one kept before. "alive" only says
            // the turn still runs; a page that opens later needn't hear it.
            let kept = if op == "sources" { s.ops.iter().position(|o| o["op"] == "sources") } else { None };
            if let Some(i) = kept {
                s.ops[i] = v.clone();
            } else if !joined && op != "alive" {
                s.ops.push(v.clone());
            }
            if op == "done" || op == "error" {
                s.done = Some(now);
            }
        }
        Some(file)
    }

    // What the page's turn pushed so far, as one array; None: nothing
    pub fn pushed(&self, page: &str) -> Option<Value> {
        self.0.get(&page.to_lowercase()).filter(|s| !s.ops.is_empty()).map(|s| Value::Array(s.ops.clone()))
    }

    // A turn pushed lately and hasn't said done or error yet
    pub fn running(&self) -> bool {
        self.0.values().any(|s| s.done.is_none() && s.last.elapsed() < STREAM_IDLE)
    }
}
