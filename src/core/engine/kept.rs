// Values a Set a value step keeps between runs (docs/steps.md): {name: value} in their own file
// (paths::kept_file, %LOCALAPPDATA%\Rondell), never in the settings file, so an export or a shared pill never carries
// them. By name, shared by every pill. Read as a run starts and written by the step, on the run's worker; one lock, so
// two runs keeping values at once don't lose either. Never logged.
use std::{collections::BTreeMap, path::Path, sync::Mutex};

use serde_json::{Map, Value};

use crate::pure;

// The characters a kept value keeps
pub const MAX: usize = 100_000;

static LOCK: Mutex<()> = Mutex::new(());

// Every kept value; a missing or unreadable file keeps none
pub fn load(file: &Path) -> BTreeMap<String, String> {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read(file).unwrap_or_default().into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect()
}

// The file as it is (none: empty). Err: it exists but can't be read, so it's never written over (store.rs's rule).
fn read(file: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(e.to_string()),
    };
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "kept.json isn't readable".to_string())
}

// Keeps `value` (cut to MAX characters) under `name`, the others as they are (a value that isn't text too)
pub fn save(file: &Path, name: &str, value: &str) -> Result<(), String> {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read(file)?;
    all.insert(name.to_string(), pure::cut_chars(value, MAX).into());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    crate::store::write_atomic(file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_between_runs() {
        let dir = std::env::temp_dir().join(format!("rondell-kept-test-{}", std::process::id()));
        let file = dir.join("kept.json");
        assert!(load(&file).is_empty(), "no file: nothing kept");
        save(&file, "mode", "a").unwrap();
        save(&file, "stack", &"é".repeat(MAX + 5)).unwrap();
        save(&file, "mode", "b").unwrap();
        let kept = load(&file);
        assert_eq!(kept.get("mode").map(String::as_str), Some("b"));
        assert_eq!(kept["stack"].chars().count(), MAX);
        // A value that isn't text is kept as it is (only text ones are read)
        std::fs::write(&file, "\u{feff}{\"n\": 5, \"list\": [1, \"a\"], \"mode\": \"b\"}").unwrap();
        save(&file, "x", "1").unwrap();
        let all: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(all, serde_json::json!({"n": 5, "list": [1, "a"], "mode": "b", "x": "1"}));
        assert_eq!(load(&file).into_iter().collect::<Vec<_>>(), [("mode".to_string(), "b".to_string()), ("x".to_string(), "1".to_string())]);
        // A file that can't be read keeps none and is never written over
        for bad in ["{not json", "[1, 2]"] {
            std::fs::write(&file, bad).unwrap();
            assert!(load(&file).is_empty(), "unreadable: nothing kept");
            assert_eq!(save(&file, "x", "2"), Err("kept.json isn't readable".into()), "{bad}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), bad);
        }
        std::fs::write(&file, b"{\"a\": \"\xff\"}").unwrap();
        assert!(save(&file, "x", "2").is_err(), "not UTF-8");
        assert_eq!(std::fs::read(&file).unwrap(), b"{\"a\": \"\xff\"}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
