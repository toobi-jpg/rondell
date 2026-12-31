// The answers folder's files, local time as the pages and the log write it, and the small helpers the turns share.
use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

use crate::{paths, pure};

// --- Local time ---

#[repr(C)]
#[derive(Default)]
struct SystemTimeW {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(st: *mut SystemTimeW);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

pub fn now() -> Local {
    let mut st = SystemTimeW::default();
    unsafe { GetLocalTime(&mut st) };
    Local { year: st.year, month: st.month, day: st.day, hour: st.hour, minute: st.minute, second: st.second }
}

impl Local {
    // yyyy-MM-dd ({date}, retention's today)
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    // yyyy-MM-dd HHmmss (page names)
    pub fn stamp(&self) -> String {
        format!("{} {:02}{:02}{:02}", self.date(), self.hour, self.minute, self.second)
    }

    // yyyy-MM-ddTHH:mm:ss (created, local, no zone)
    pub fn iso(&self) -> String {
        format!("{}T{:02}:{:02}:{:02}", self.date(), self.hour, self.minute, self.second)
    }

    fn log(&self) -> String {
        format!("{} {:02}:{:02}:{:02}", self.date(), self.hour, self.minute, self.second)
    }

    fn epoch_secs(&self) -> i64 {
        days_from_civil(self.year as i64, self.month as i64, self.day as i64) * 86400 + self.hour as i64 * 3600 + self.minute as i64 * 60 + self.second as i64
    }
}

pub fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

// Days since 1970-01-01 of a civil date (proleptic Gregorian; Howard Hinnant's algorithm, as in files/query.rs)
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

// Seconds from a yyyy-MM-ddTHH:mm:ss local time (the history's `updated`) to now; None: not such a time
pub fn secs_since(iso: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| iso.get(r)?.parse::<i64>().ok();
    let t = days_from_civil(n(0..4)?, n(5..7)?, n(8..10)?) * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?;
    Some(now().epoch_secs() - t)
}

// yyyy-MM-ddTHH:mm:ss local, `secs` ago (compared with the history's `updated` as text)
pub fn iso_ago(secs: i64) -> String {
    let t = now().epoch_secs() - secs;
    let (days, s) = (t.div_euclid(86400), t.rem_euclid(86400));
    // civil_from_days, the inverse of days_from_civil
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

// The local day (days since 1970) a file was last written
pub fn modified_day(path: &Path) -> Option<i64> {
    let t = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let utc = t.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let offset = now().epoch_secs() - SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    Some((utc + offset).div_euclid(86400))
}

// 16 hex digits: the page matches pushes and its file to the turn it waits for by this
pub fn nonce() -> String {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    format!("{:016x}", h.finish())
}

// --- Files ---

// Writes a temporary file, then moves it over the target. The browser or a virus scanner can hold the target for a
// moment: tried for 5 s, then logged.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    replace(&write_tmp(path, text)?, path)
}

// The text in full on disk next to `path`, not yet in its place
pub fn write_tmp(path: &Path, text: &str) -> Result<PathBuf, String> {
    let tmp = tmp_path(path);
    let written = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        log(&format!("couldn't replace {} ({e})", log_name(path)));
        return Err(format!("couldn't write {}", log_name(path)));
    }
    Ok(tmp)
}

pub fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(tmp)
}

// Moves a written temporary file over the target (5 s of tries); a failure deletes it
pub fn replace(tmp: &Path, path: &Path) -> Result<(), String> {
    let mut last = None;
    for _ in 0..100 {
        match std::fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_file(tmp);
    log(&format!("couldn't replace {} ({})", log_name(path), last.map(|e| e.to_string()).unwrap_or_default()));
    Err(format!("couldn't write {}", log_name(path)))
}

// JSON that is safe inside <script type="application/json">
pub fn safe(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

pub fn write_page(path: &Path, template: &str, data: &Value) -> Result<(), String> {
    write_atomic(path, &page_html(template, data))
}

#[cfg(feature = "full")]
fn page_html(template: &str, data: &Value) -> String {
    template.replace("__QS_DATA__", &safe(data))
}

// The light build has no template: a small page of its own with the same data
#[cfg(not(feature = "full"))]
fn page_html(_template: &str, data: &Value) -> String {
    crate::answer::page::html(data)
}

const FALLBACK_TEMPLATE: &str = "<!doctype html><meta charset=\"utf-8\"><title>Quick Search</title><pre id=\"qs-error\"></pre><script type=\"application/json\" id=\"qs-data\">__QS_DATA__</script>";

// The exe's template.html with the page's look filled in (pages opened in a browser keep it; the panel fills in its
// own). Without its data slot: a plain page that still holds the data.
pub fn template(look: &Look) -> String {
    let Some(t) = crate::assets::text(crate::assets::TEMPLATE).filter(|t| t.contains("__QS_DATA__")) else {
        return FALLBACK_TEMPLATE.into();
    };
    with_look(t.to_string(), look)
}

// A page opened in a browser (or with no WebView2) loads `../lib/` from the answers folder's parent; the panel serves
// lib/ from the exe. So the installed build, whose answers folder is in %APPDATA%, writes the exe's lib/ files there
// (quicksearch/lib/ and Settings' shared menu.js and menu.css, as qsguard serves them), each one missing or different.
// Returns how many it wrote.
pub fn sync_lib(lib: &Path) -> Result<usize, String> {
    let mut wrote = 0;
    for (key, bytes) in crate::assets::FILES {
        let shared = match *key {
            "settings/menu.js" => Some("menu.js"),
            "settings/menu.css" => Some("menu.css"),
            _ => None,
        };
        let Some(name) = key.strip_prefix("quicksearch/lib/").or(shared) else { continue };
        let to = lib.join(name);
        if std::fs::metadata(&to).is_ok_and(|m| m.len() == bytes.len() as u64) && std::fs::read(&to).is_ok_and(|b| b == *bytes) {
            continue;
        }
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{name}: {e}"))?;
        }
        std::fs::write(&to, bytes).map_err(|e| format!("{name}: {e}"))?;
        wrote += 1;
    }
    Ok(wrote)
}

fn with_look(mut t: String, look: &Look) -> String {
    for (mark, v) in [
        ("__QS_VIEW__", &look.view),
        ("__QS_THEME__", &look.theme),
        ("__QS_SIZE__", &look.size),
        ("__QS_FAVICONS__", &look.favicons),
        ("__QS_OPENUI__", &look.openui),
    ] {
        if plain_word(v) {
            t = t.replace(mark, v);
        }
    }
    // (a browser has its own reduced motion: Rondell's setting stays in the panel)
    t.replace("__QS_FONT__", &crate::pure::attr_escape(&look.font)).replace("__QS_CALM__", "")
}

fn plain_word(s: &str) -> bool {
    (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase())
}

// The look baked into written pages: panel.view, panel.theme ("system" left to the browser), panel.textSize, panel.font,
// panel.favicons, panel.openui
#[derive(Clone, Debug)]
pub struct Look {
    pub view: String,
    pub theme: String,
    pub size: String,
    pub font: String, // fonts::valid
    pub favicons: String,
    pub openui: String,
}

impl Look {
    pub fn from_settings(settings: &Value) -> Self {
        let p = &settings["panel"];
        let s = |k: &str, d: &str| p[k].as_str().filter(|v| !v.is_empty()).unwrap_or(d).to_string();
        Look {
            view: s("view", "advanced"),
            theme: s("theme", "system"),
            size: text_size(settings),
            font: crate::fonts::valid(&s("font", "")),
            favicons: favicons(settings).into(),
            openui: openui(settings).into(),
        }
    }
}

// panel.openui (Intelligent UI): the page draws openui-lang replies only with "on", so anything but true is "off"
pub fn openui(settings: &Value) -> &'static str {
    if settings["panel"]["openui"] == true {
        "on"
    } else {
        "off"
    }
}

// panel.favicons: the sources' icons from Google's favicon service, "off" only when turned off (the page then asks for none)
pub fn favicons(settings: &Value) -> &'static str {
    if settings["panel"]["favicons"] == false {
        "off"
    } else {
        "on"
    }
}

// panel.textSize: s, m (default), l or xl
pub fn text_size(settings: &Value) -> String {
    let size = settings["panel"]["textSize"].as_str().unwrap_or("m");
    if ["s", "m", "l", "xl"].contains(&size) { size } else { "m" }.to_string()
}

// The data a page holds (its qs-data script)
pub fn page_data(html: &str) -> Option<&str> {
    const OPEN: &str = "<script type=\"application/json\" id=\"qs-data\">";
    let start = html.find(OPEN)? + OPEN.len();
    let len = html[start..].find("</script>")?;
    Some(&html[start..start + len])
}

pub fn read_page_data(page: &Path) -> Option<Value> {
    let html = std::fs::read_to_string(page).ok()?;
    serde_json::from_str(page_data(&html)?).ok()
}

// The page's conversation and attachments live next to it: <base>.conv.json, <base>.files
pub fn sibling(page: &Path, ext: &str) -> PathBuf {
    let name = page.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    page.with_file_name(format!("{}{ext}", base_name(&name)))
}

// A page name without its .html
pub fn base_name(name: &str) -> &str {
    match name.len().checked_sub(5) {
        Some(n) if name.is_char_boundary(n) && name[n..].eq_ignore_ascii_case(".html") => &name[..n],
        _ => name,
    }
}

// --- worker.log in the answers folder: one line per turn event, about 1 MB kept ---

pub fn log(line: &str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = paths::answers_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("worker.log")) {
        let _ = writeln!(f, "{}  {line}", now().log());
    }
}

// At a turn's start: past 1 MB the log moves to worker.log.1
pub fn rotate_log() {
    let file = paths::answers_dir().join("worker.log");
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&file, file.with_extension("log.1"));
    }
}

// The log never holds what was asked or attached. A page's name starts with its question, so the log names a page by
// its time and a short hash of its name ("2025-03-14 101500 #3fa2"; the hash tells two pages of one second apart), an
// attachment by its number, and a provider's error only as pure::log_safe leaves it.
pub fn log_id(name: &str) -> String {
    let base = base_name(name);
    let hash = pure::fnv1a(base.to_lowercase().as_bytes()) as u16;
    match base.get(..17).filter(|s| is_stamp(s)) {
        Some(stamp) => format!("{stamp} #{hash:04x}"),
        None => format!("#{hash:04x}"),
    }
}

// yyyy-MM-dd HHmmss, the start of every page name Rondell gives
fn is_stamp(s: &str) -> bool {
    s.len() == 17
        && s.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b' ',
            _ => b.is_ascii_digit(),
        })
}

// A file in the answers folder as the log names it: the history's own by name, a page or its conversation by log_id
pub fn log_name(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if ["index.html", "history.json"].iter().any(|f| name.eq_ignore_ascii_case(f)) {
        return name;
    }
    match name.strip_suffix(".conv.json") {
        Some(base) => format!("{} conversation", log_id(base)),
        None => log_id(&name),
    }
}

// Once (answers.db remembers it): lines older builds wrote named pages by their question, attachments by name and
// could quote a provider's error; each keeps its time, the page's log_id and only a message known to be safe
pub fn scrub_old_log(dir: &Path) {
    const SAFE: [&str; 11] = [
        "stopped",
        "started",
        "HTTP 200 after",
        "refused,",
        "nothing typed",
        "this answer can't be followed up",
        "No answer after",
        "No API key set",
        "The search stopped unexpectedly.",
        "Quick Search stopped unexpectedly.",
        "Loading model",
    ];
    for file in ["worker.log", "worker.log.1"] {
        let path = dir.join(file);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let lines: Vec<String> = text
            .lines()
            .map(|line| {
                let (time, rest) = match line.get(..21) {
                    Some(t) if t.ends_with("  ") => (t, &line[21..]),
                    _ => ("", line),
                };
                let safe = |m: &str| SAFE.iter().any(|s| m.trim_start().starts_with(s));
                let msg = match rest.split_once(':') {
                    // A line this build wrote (the page's log_id) stays as it is
                    Some((head, _)) if head.len() >= 23 && head.as_bytes()[17..19] == *b" #" && head.as_bytes()[19..23].iter().all(u8::is_ascii_hexdigit) => {
                        rest.to_string()
                    }
                    Some((head, tail)) if rest.get(..17).is_some_and(is_stamp) => {
                        let (name, follow) = head.strip_suffix(" follow-up").map_or((head, ""), |n| (n, " follow-up"));
                        format!("{}{follow}: {}", log_id(name), if safe(tail) { tail.trim_start() } else { "(scrubbed)" })
                    }
                    _ if rest.starts_with("deleted ") || rest.starts_with("failed: ") || safe(rest) => rest.to_string(),
                    _ => "(scrubbed)".into(),
                };
                format!("{time}{msg}")
            })
            .collect();
        if lines.join("\n") != text.trim_end_matches(['\r', '\n']) {
            let _ = write_atomic(&path, &(lines.join("\n") + "\n"));
        }
    }
}

// --- Base64 (standard alphabet, padded, one line) ---

pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every file a page's ../lib/ names, written once; one changed or gone is written again, the rest left alone
    #[cfg(feature = "full")]
    #[test]
    fn lib_beside_the_answers_folder() {
        let lib = std::env::temp_dir().join(format!("rondell-answers-lib-{}", std::process::id())).join("lib");
        let _ = std::fs::remove_dir_all(&lib);
        let all = sync_lib(&lib).unwrap();
        assert!(all > 15, "{all}");
        for name in ["qs-page.js", "qs-theme.js", "menu.css", "menu.js", "fonts/geist-latin-wght-normal.woff2"] {
            assert!(lib.join(name).is_file(), "{name}");
        }
        assert!(!lib.join("README.md").exists() && !lib.join("licenses").exists());
        assert_eq!(std::fs::read(lib.join("menu.css")).unwrap(), crate::assets::get("settings/menu.css").unwrap());
        assert_eq!(sync_lib(&lib), Ok(0));
        std::fs::write(lib.join("qs-page.js"), "changed").unwrap();
        std::fs::remove_file(lib.join("menu.js")).unwrap();
        assert_eq!(sync_lib(&lib), Ok(2));
        assert_eq!(std::fs::read(lib.join("qs-page.js")).unwrap(), crate::assets::get("quicksearch/lib/qs-page.js").unwrap());
        let _ = std::fs::remove_dir_all(lib.parent().unwrap());
    }

    #[test]
    fn helpers() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar\xff"), "Zm9vYmFy/w==");
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 10, 12) - days_from_civil(2026, 1, 1), 284);
        assert_eq!(page_data("x<script type=\"application/json\" id=\"qs-data\">{\"a\":1}</script><script>"), Some("{\"a\":1}"));
        assert_eq!(safe(&serde_json::json!({"t": "</script>\u{2028}"})), "{\"t\":\"\\u003c/script>\\u2028\"}");
        assert_eq!(base_name("a b.HTML"), "a b");
        assert_eq!(sibling(Path::new("C:\\A\\a.html"), ".conv.json"), PathBuf::from("C:\\A\\a.conv.json"));
        let n = nonce();
        assert!(n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit()) && n != nonce());
        let t = now();
        assert!(t.year >= 2024 && t.iso().len() == 19 && t.stamp().len() == 17);
        assert!(iso_ago(0) >= t.iso() && iso_ago(3600) < t.iso() && iso_ago(400 * 86400).len() == 19);
        assert_eq!(iso_ago(0)[..10], t.date());
    }

    #[test]
    fn log_names_no_question() {
        let id = log_id("2026-10-12 094100 Is my suitcase allowed.html");
        assert!(id.starts_with("2026-10-12 094100 #") && id.len() == 23 && !id.contains("suitcase"), "{id}");
        assert_ne!(id, log_id("2026-10-12 094100 Is my suitcase allowed (2).html"), "two pages of one second");
        assert_eq!(log_name(Path::new("C:\\A\\2026-10-12 094100 Is my suitcase allowed.conv.json")), format!("{id} conversation"));
        assert!(log_name(Path::new("C:\\A\\old question.html")).starts_with('#'));
        assert_eq!(log_name(Path::new("C:\\A\\index.html")), "index.html");
        let dir = std::env::temp_dir().join(format!("rondell-scrub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let old = "2026-10-12 09:41:00  2026-10-12 094100 Is my suitcase allowed.html: HTTP 200 after 4.2 s, 900 chars sent\n\
                   2026-10-12 09:41:01  2026-10-12 094100 Is my suitcase allowed.html follow-up: rules.pdf: The system cannot find the file\n\
                   2026-10-12 09:41:02  2026-10-12 094100 Is my suitcase allowed.html: Invalid value 'Is my suitcase allowed', retrying in 2 s\n\
                   2026-10-12 09:41:03  couldn't replace C:\\Answers\\2026-10-12 094100 Is my suitcase allowed.html (denied)\n\
                   2026-10-12 09:41:04  deleted 2 answers\n";
        std::fs::write(dir.join("worker.log"), old).unwrap();
        scrub_old_log(&dir);
        let new = std::fs::read_to_string(dir.join("worker.log")).unwrap();
        assert!(!new.contains("suitcase") && !new.contains("rules.pdf"), "{new}");
        assert!(new.contains(&format!("09:41:00  {id}: HTTP 200 after 4.2 s")) && new.contains(&format!("{id} follow-up: (scrubbed)")), "{new}");
        assert!(new.contains("09:41:03  (scrubbed)\n") && new.ends_with("09:41:04  deleted 2 answers\n"), "{new}");
        scrub_old_log(&dir);
        assert_eq!(std::fs::read_to_string(dir.join("worker.log")).unwrap(), new, "a scrubbed log stays as it is");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // QuickSearch/template.html's data-openui: "on" only for panel.openui true, never the bare mark
    #[test]
    fn written_pages_carry_intelligent_ui() {
        let tpl = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("QuickSearch/template.html")).unwrap();
        let page = |panel: Value| with_look(tpl.clone(), &Look::from_settings(&serde_json::json!({ "panel": panel })));
        assert!(page(serde_json::json!({"openui": true})).contains(r#"data-openui="on""#));
        for panel in [serde_json::json!({"openui": false}), serde_json::json!({})] {
            let t = page(panel);
            assert!(t.contains(r#"data-openui="off""#) && !t.contains("__QS_OPENUI__"), "{t}");
        }
    }
}
