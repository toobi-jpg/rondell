// The history's lines (answers.db's rows, history.json's before) and what the history page (index.html) shows: one
// line per page with totals over its turns; retention by panel.keepDays; Remove and Clear all.
use serde_json::{json, Value};

use crate::qsguard;

// None when the history parses (or is empty), else why not: the file is then set aside as history.json.bad
pub fn problem(text: &str) -> Option<String> {
    if text.trim_start_matches('\u{feff}').is_empty() {
        return None;
    }
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Array(_)) => None,
        Ok(_) => Some("not a list".into()),
        Err(e) => Some(e.to_string()),
    }
}

pub fn list(text: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Array(a)) => a,
        _ => Vec::new(),
    }
}

// A page the history may delete: a plain page name (no folders, no device names), never index.html
pub fn safe_name(f: &str) -> bool {
    qsguard::page_name_ok(f) && !f.eq_ignore_ascii_case("index.html")
}

// The page's line, from its data: totals over the answer and its follow-ups. usd is null when a turn has no price.
// updated: the last activity (retention counts from it).
pub fn entry(file: &str, d: &Value, updated: &str) -> Value {
    let followups = d["followups"].as_array().cloned().unwrap_or_default();
    let turns: Vec<&Value> = std::iter::once(d).chain(followups.iter()).collect();
    let sources: usize = turns.iter().map(|t| t["sources"].as_array().map_or(0, Vec::len)).sum();
    let usd = turns.iter().try_fold(0.0, |sum, t| match &t["usage"]["usd"] {
        Value::Null if t["usage"].is_object() && t["usage"].get("usd").is_some() => None,
        v => Some(sum + v.as_f64().unwrap_or(0.0)),
    });
    let mut e = json!({"file": file, "question": d["question"], "label": d["label"], "created": d["created"], "files": d["files"],
                       "sources": sources, "usd": usd, "error": d["error"].as_str().unwrap_or(""), "updated": updated});
    if !followups.is_empty() {
        e["followups"] = followups.len().into();
    }
    e
}

// Remove (which: page names) or Clear all (None): (kept, removed, skipped). Unsafe names are never removed; busy ones
// (a turn is writing them) stay and are skipped.
pub fn remove(hist: Vec<Value>, which: Option<&[String]>, busy: impl Fn(&str) -> bool) -> (Vec<Value>, Vec<String>, Vec<String>) {
    let (mut kept, mut removed, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
    for h in hist {
        let f = h["file"].as_str().unwrap_or("").to_string();
        if !safe_name(&f) || which.is_some_and(|w| !w.contains(&f)) {
            kept.push(h);
        } else if busy(&f) {
            skipped.push(f);
            kept.push(h);
        } else {
            removed.push(f);
        }
    }
    (kept, removed, skipped)
}

// Days since 1970 of a "yyyy-MM-dd..." date
pub fn day(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| -> Option<i64> { b.get(r.clone()).filter(|d| d.iter().all(u8::is_ascii_digit)).and_then(|_| s[r].parse().ok()) };
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    Some(super::disk::days_from_civil(digits(0..4)?, digits(5..7)?, digits(8..10)?))
}

// Retention (panel.keepDays): answers whose last activity is more than that many days before today leave the history
// and are deleted; 0 keeps them all. Last activity: the line's updated, else created and the page file's day
// (modified(file); lines written before `updated` existed). A busy page (a turn is writing it) stays. Returns (kept,
// removed).
pub fn expire(hist: Vec<Value>, keep_days: i64, today: i64, modified: impl Fn(&str) -> Option<i64>, busy: impl Fn(&str) -> bool) -> (Vec<Value>, Vec<String>) {
    if keep_days <= 0 {
        return (hist, Vec::new());
    }
    let (mut kept, mut removed) = (Vec::new(), Vec::new());
    for h in hist {
        let f = h["file"].as_str().unwrap_or("").to_string();
        let created = day(h["created"].as_str().unwrap_or(""));
        let last = match h["updated"].as_str().and_then(day) {
            Some(u) => Some(created.map_or(u, |c| c.max(u))),
            None => created.map(|c| modified(&f).map_or(c, |m| c.max(m))),
        };
        if safe_name(&f) && last.is_some_and(|l| today - l > keep_days) && !busy(&f) {
            removed.push(f);
        } else {
            kept.push(h);
        }
    }
    (kept, removed)
}

pub fn index_data(hist: &[Value]) -> Value {
    json!({"kind": "index", "entries": hist})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torn_history_and_totals() {
        assert!(problem("[{\"file\":\"a.ht").is_some() && problem("").is_none() && problem("[]").is_none(), "a torn history.json is noticed");
        assert_eq!(problem("{}").as_deref(), Some("not a list"));
        let d = json!({"question": "Q", "label": "L", "created": "2026-10-12T10:00:00", "files": [], "sources": [{}], "usage": {"usd": 0.5},
                       "followups": [{"sources": [{}, {}], "usage": {"usd": 0.25}}]});
        let h = entry("a.html", &d, "2026-10-12T10:00:00");
        assert!(h["file"] == "a.html" && h["updated"] == "2026-10-12T10:00:00");
        assert_eq!((h["sources"].as_u64(), h["usd"].as_f64(), h["followups"].as_u64()), (Some(3), Some(0.75), Some(1)));
        // A turn without a price makes the total unknown
        let free = json!({"usage": {"usd": null}, "followups": [{"usage": {"usd": 0.1}}]});
        assert!(entry("c.html", &free, "x")["usd"].is_null());
    }

    #[test]
    fn retention() {
        let old = vec![
            json!({"file": "new.html", "created": "2026-10-01T10:00:00"}),
            json!({"file": "old.html", "created": "2026-01-01T10:00:00"}),
            json!({"file": "index.html", "created": "2020-01-01"}),
        ];
        let today = day("2026-10-12").unwrap();
        let idle = |_: &str| false;
        let (kept, removed) = expire(old.clone(), 90, today, |_| None, idle);
        assert_eq!(kept.iter().map(|e| e["file"].as_str().unwrap()).collect::<Vec<_>>(), ["new.html", "index.html"]);
        assert_eq!(removed, ["old.html"], "retention: older than keepDays is deleted, never index.html");
        let (kept, removed) = expire(old.clone(), 0, today, |_| None, idle);
        assert!(kept.len() == 3 && removed.is_empty(), "keepDays 0 keeps everything");
        // By the last activity, not the first question
        let followed = vec![json!({"file": "old.html", "created": "2026-01-01T10:00:00", "updated": "2026-10-11T09:00:00"})];
        assert!(expire(followed, 90, today, |_| None, idle).1.is_empty());
        let (_, removed) = expire(old.clone(), 90, today, |f| (f == "old.html").then(|| day("2026-10-10").unwrap()), idle);
        assert!(removed.is_empty(), "a line from before `updated`: the page file's day counts");
        // A page a turn is writing stays
        let (kept, removed) = expire(old, 90, today, |_| None, |f| f == "old.html");
        assert!(removed.is_empty() && kept.len() == 3);
    }

    #[test]
    fn deletes() {
        let hist = vec![json!({"file": "a.html"}), json!({"file": "b.html"}), json!({"file": "index.html"}), json!({"file": "..\\x.html"})];
        let files = |h: &[Value]| h.iter().map(|e| e["file"].as_str().unwrap().to_string()).collect::<Vec<_>>().join(",");
        let idle = |_: &str| false;
        let (kept, removed, _) = remove(hist.clone(), Some(&["b.html".into(), "zzz.html".into(), "index.html".into()]), idle);
        assert_eq!(files(&kept), "a.html,index.html,..\\x.html", "one entry removed");
        assert_eq!(removed, ["b.html"], "only the listed page is deleted");
        let (kept, removed, _) = remove(hist.clone(), None, idle);
        assert_eq!(files(&kept), "index.html,..\\x.html", "clear all keeps unsafe names");
        assert_eq!(removed, ["a.html", "b.html"], "clear all deletes the answers");
        // A page a turn is writing stays, in its place
        let (kept, removed, skipped) = remove(hist, None, |f| f == "a.html");
        assert_eq!((files(&kept).as_str(), removed, skipped), ("a.html,index.html,..\\x.html", vec!["b.html".to_string()], vec!["a.html".to_string()]));
        assert!(!safe_name("CON.html") && !safe_name("INDEX.HTML") && safe_name("2026-10-12 094100 Q.html"), "device names aren't pages");
    }
}
