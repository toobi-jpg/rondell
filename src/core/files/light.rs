// The light build has no file search: no index, no Find files bar, and nothing of them runs. These are the parts other
// features use: the text in a picture (ocr.rs, text.rs with its helper process), a file's icon or thumbnail (thumbs.rs),
// what a file name says (rules.rs, query.rs), folded words (rank.rs), the time (clock.rs), the PC's load (gate.rs) and
// one job at a time (latest.rs). The functions below stand for the full build's (mod.rs), whose callers stay as they are.
mod clock;
mod gate;
mod latest;
mod ocr;
pub mod query;
pub mod rank;
pub mod rules;
mod text;
pub mod thumbs;

use serde_json::Value;

pub use clock::clock;
pub use gate::{on_battery, Background, Gate, HIGH};
pub(crate) use latest::Latest;
#[cfg(test)]
pub use ocr::tests::picture_of;
pub use text::{extract_helper, picture_text, picture_words, PictureError};

use super::{send, spawn_job, CoreMsg};

// A picked row's preview: only core's message names it (CoreMsg::FindPreview)
pub mod preview {
    pub struct Look;
}

pub fn sync(_settings: &Value) {}

pub fn stop() {}

// The tray has no line for it
pub fn tray() -> Option<(String, Option<bool>)> {
    None
}

pub fn paused() -> bool {
    false
}

pub fn set_paused(_on: bool) {}

// The bar's folder list (engine/rowacts.rs)
pub fn forget_listing() {}

// Settings has no File search page here
pub fn page_op(_v: Value) {}
