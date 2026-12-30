// Voice input: the microphones Settings lists, the `rondell.exe --voice` helper that
// records and recognizes (helper.rs), and the core's side that runs it and routes what it hears (client.rs). Its model
// and runtime download as a built-in model's (core::builtin, voice_files).
mod capture;
mod client;
mod ffi;
mod helper;
mod pure;

pub use client::{languages, ring_listens, stop_now, Avail, Client};
pub use helper::voice_helper;
#[cfg(test)]
pub use pure::WAVE_BARS;
pub use pure::{ask_of, ghost, insert_at, mic_rows, Ask, BarMic, MicAct, MicIn, Owner, Said};

use serde_json::{json, Value};
use windows::Win32::Media::Audio::eCapture;

use super::media::{endpoints, with_com};

// Settings' voiceDevices {id}: the active capture devices, {op, id, devices: [{id, name}]}. Default and Communications
// are the page's own entries, not here. On a worker.
pub fn devices(id: Value) -> Value {
    json!({"op": "voiceDevices", "id": id, "devices": with_com(|| unsafe { capture_devices() })})
}

unsafe fn capture_devices() -> Vec<Value> {
    endpoints(eCapture).into_iter().map(|(id, name)| json!({"id": id, "name": name})).collect()
}
