// The light build has no launcher: nothing lists the installed apps or Windows' settings pages. The programs' icons
// (icon.rs) and the registry reader (apps.rs) stay, and Settings' app pickers offer the apps with a window open.
pub mod apps;
pub mod icon;
mod programs;

use serde_json::Value;

pub use self::programs::programs;

pub struct Entry {
    pub id: String,
    pub name: String,
    pub target: (String, String),
}

// The full build's installed apps (mod.rs)
fn installed() -> (Vec<Entry>, bool) {
    (Vec::new(), false)
}

pub fn start(_settings: &Value) {}
