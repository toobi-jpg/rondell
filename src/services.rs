// The online services a build may use: `services.json` (git-ignored; `services.example.json` names every key) as it was
// when the exe was built (build.rs, assets::SERVICES_JSON), never a file beside the exe. Not secrets: anyone can read
// them in the exe. Without the file, or a key, that service is off:
//   updateFeedUrl  updates: the feed's https address (update.rs)
//   downloadsUrl   a mirror for the built-in models' files (core/builtin/fetch.rs); without it their own hosts
use std::{collections::HashMap, sync::OnceLock};

// A key's value; None when the file or the key is missing, or the value is empty or neither text nor a number (a
// number reads as its digits)
pub fn get(name: &str) -> Option<String> {
    static ALL: OnceLock<HashMap<String, String>> = OnceLock::new();
    ALL.get_or_init(|| if cfg!(test) { HashMap::new() } else { parse(crate::assets::SERVICES_JSON) }).get(name).cloned()
}

fn parse(text: &str) -> HashMap<String, String> {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(text) else { return HashMap::new() };
    let text = |v: serde_json::Value| match v {
        serde_json::Value::String(s) => Some(s.trim().to_string()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    map.into_iter().filter_map(|(k, v)| text(v).filter(|s| !s.is_empty()).map(|s| (k, s))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_non_empty_top_level_strings_and_numbers_count() {
        let m = parse(r#"{"updateFeedUrl": " https://dl.example/feed ", "downloadsUrl": "", "n": 12345, "b": true, "o": {"a": "b"}}"#);
        assert_eq!(m.get("updateFeedUrl").map(String::as_str), Some("https://dl.example/feed"));
        assert_eq!(m.get("n").map(String::as_str), Some("12345"));
        assert_eq!(m.len(), 2);
        assert!(parse("not json").is_empty() && parse("[]").is_empty());
    }

    #[test]
    fn tests_read_none() {
        assert_eq!(get("updateFeedUrl"), None);
    }
}
