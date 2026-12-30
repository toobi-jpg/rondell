// What the answer panel's WebView may load, navigate to and hear from, and how pushed stream ops are kept for a page
// that isn't ready yet. No Windows calls, so it is unit tested on any host:
//   rustc --edition 2021 --test src/qsguard.rs -o target/qsguard-tests && target/qsguard-tests

// --- Files the custom protocol serves (panel.rs) ---

// Windows' reserved device names: "COM1", "con.html" etc. open the device, not a file
const DEVICES: [&str; 8] = ["con", "prn", "aux", "nul", "conin$", "conout$", "clock$", "config$"];

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    if DEVICES.contains(&stem.as_str()) {
        return true;
    }
    // COM1-9, LPT1-9 (and the superscript digits Windows also treats as devices)
    let b = stem.as_str();
    (b.starts_with("com") || b.starts_with("lpt")) && b.chars().count() == 4 && {
        let c = b.chars().nth(3).unwrap_or(' ');
        c.is_ascii_digit() && c != '0' || "¹²³".contains(c)
    }
}

// One plain file name: no separators, no drive ("C:x"), no stream (":"), no "." / "..", no device, no trailing
// dot or space (Windows drops them, so "a.html." would name another file), printable
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 240
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(|c| c.is_control())
        && name != "."
        && name != ".."
        && !name.ends_with(['.', ' '])
        && !is_device(name)
}

// A page in the answers folder: a plain name ending in .html
pub fn page_name_ok(name: &str) -> bool {
    plain_name(name) && name.to_ascii_lowercase().ends_with(".html")
}

// generate::ext_of's list, as this file compiles alone; none runs when opened (a test in generate.rs holds both)
pub const MADE_EXTS: [&str; 15] = ["png", "jpg", "webp", "gif", "svg", "mp4", "webm", "mov", "mp3", "wav", "ogg", "flac", "aac", "m4a", "bin"];

// A generated file beside a page, as the page names it (`made:`): `made <n>.<ext>`, of the types Rondell writes. Its folder is
// never served (N43): Rust acts on it, the page only names it.
pub fn made_name_ok(name: &str) -> bool {
    let Some((n, ext)) = name.strip_prefix("made ").and_then(|r| r.split_once('.')) else { return false };
    plain_name(name) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && MADE_EXTS.contains(&ext)
}

#[derive(Debug, PartialEq)]
pub enum Served {
    Page(String),     // a page in the answers folder
    Lib(Vec<String>), // QuickSearch/lib/<parts>: scripts, fonts
    Shared(String),   // settings/<name>: a component the page shares with Settings
    Missing,
}

// A request path (already percent-decoded) to what is served: pages by name, and lib/ (one subfolder deep, for
// fonts) with the extensions the page needs. Anything else is a 404.
pub fn served(path: &str) -> Served {
    let path = path.trim_start_matches('/');
    if let Some(rest) = path.strip_prefix("lib/") {
        // Shared components have one copy, in the Settings page's folder; only these names reach it
        let lower = rest.to_ascii_lowercase();
        if matches!(lower.as_str(), "menu.js" | "menu.css") {
            return Served::Shared(lower);
        }
        let parts: Vec<&str> = rest.split('/').collect();
        let ext_ok = |n: &str| {
            let n = n.to_ascii_lowercase();
            [".js", ".woff2", ".css"].iter().any(|e| n.ends_with(e))
        };
        if parts.len() <= 2 && parts.iter().all(|p| plain_name(p)) && ext_ok(parts[parts.len() - 1]) {
            return Served::Lib(parts.iter().map(|p| p.to_string()).collect());
        }
        return Served::Missing;
    }
    if page_name_ok(path) {
        Served::Page(path.to_string())
    } else {
        Served::Missing
    }
}

pub fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "woff2" => "font/woff2",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    }
}

// --- URLs (navigation, IPC origin) ---

// scheme and host of an absolute URL, lowercased; the host without userinfo and port. None if it isn't one.
pub fn scheme_host(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once(':')?;
    if scheme.is_empty() || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let Some(rest) = rest.strip_prefix("//") else { return Some((scheme, String::new())) };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().unwrap_or("").to_string() + "]"
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    };
    Some((scheme, host.to_ascii_lowercase()))
}

// The page's own origin: http://<scheme>.localhost (wry serves custom protocols there on Windows). Never https: wry
// intercepts only http, so an https page on that name would come from the loopback address.
pub fn is_origin(url: &str, scheme: &str) -> bool {
    scheme_host(url).is_some_and(|(s, h)| s == "http" && h == format!("{scheme}.localhost"))
}

#[derive(Debug, PartialEq)]
pub enum Nav {
    Allow,    // stays in the panel
    External, // opens in the browser / mail app
    Deny,
}

pub fn navigation(url: &str, scheme: &str) -> Nav {
    if url == "about:blank" || is_origin(url, scheme) {
        return Nav::Allow;
    }
    external(url)
}

// Links that leave the panel: only the web and mail
pub fn external(url: &str) -> Nav {
    match scheme_host(url) {
        Some((s, h)) if (s == "http" || s == "https") && !h.is_empty() => Nav::External,
        Some((s, _)) if s == "mailto" => Nav::External,
        _ => Nav::Deny,
    }
}

// --- Files the page hands over to save (saveas.rs) ---

// The name the Save dialog proposes: the page's, with what Windows can't take as "_", or "download"
pub fn save_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).take(120).collect();
    let n = n.trim().trim_end_matches(['.', ' ']);
    if plain_name(n) {
        n.to_string()
    } else {
        "download".into()
    }
}

// Standard or URL-safe base64, padding optional, whitespace ignored; None if it isn't base64
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.trim_end_matches(|c: char| c == '=' || c.is_ascii_whitespace()).bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

// --- Stream ops kept for a page (answer.rs) ---

// A text delta (op "delta" with "t" and no "c") can join the one before it
pub fn joins(prev_op: &str, prev_has_c: bool, op: &str, has_t: bool, has_c: bool) -> bool {
    prev_op == "delta" && !prev_has_c && op == "delta" && has_t && !has_c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_names() {
        assert!(page_name_ok("2026-10-12 094100 How do I debounce.html"));
        assert!(page_name_ok("index.html"));
        for bad in [
            "",
            "..",
            ".",
            "a/b.html",
            "a\\b.html",
            "C:x.html",
            "C:\\x.html",
            "a.html:stream",
            "con.html",
            "CON.html",
            "com1.html",
            "LPT9.html",
            "conin$.html",
            "CONOUT$.html",
            "aux",
            "nul.txt.html",
            "a.html.",
            "a.html ",
            "a\u{0}.html",
            "a.txt",
            "a.htm",
            "x.conv.json",
        ] {
            assert!(!page_name_ok(bad), "{bad:?} must be refused");
        }
        assert!(page_name_ok("com10.html") && page_name_ok("console.html") && page_name_ok("lpt.html"));
    }

    #[test]
    fn made_names() {
        for good in ["made 1.mp4", "made 12.wav", "made 3.png", "made 1.bin"] {
            assert!(made_name_ok(good), "{good}");
        }
        for bad in [
            "",
            "made .mp4",
            "made 1",
            "made 1.exe",
            "made 1.bat",
            "made 1.mp4.exe",
            "made 1.MP4",
            "made x.mp4",
            "Made 1.mp4",
            "1.mp4",
            "../made 1.mp4",
            "made 1/../x.mp4",
            "made 1.mp4:evil",
            "made 1.mp4.",
            "made 1.mp4 ",
            "other.html",
        ] {
            assert!(!made_name_ok(bad), "{bad:?} must be refused");
        }
    }

    #[test]
    fn served_paths() {
        assert_eq!(served("/a.html"), Served::Page("a.html".into()));
        assert_eq!(served("/lib/qs-page.js"), Served::Lib(vec!["qs-page.js".into()]));
        assert_eq!(served("/lib/fonts/x.woff2"), Served::Lib(vec!["fonts".into(), "x.woff2".into()]));
        assert_eq!(served("/lib/katex.min.css"), Served::Lib(vec!["katex.min.css".into()]));
        assert_eq!(served("/lib/menu.js"), Served::Shared("menu.js".into()));
        assert_eq!(served("/lib/Menu.CSS"), Served::Shared("menu.css".into()));
        // Only those two names reach the Settings folder; any other lib/ name stays in QuickSearch/lib
        for other in ["settings.css", "controls.js", "fonts/menu.js", "menu.js.css"] {
            assert!(!matches!(served(&format!("/lib/{other}")), Served::Shared(_)), "{other}");
        }
        for bad in [
            "/lib/../x.js",
            "/lib/a/b/c.js",
            "/lib/x.html",
            "/lib/C:x.js",
            "/lib/con.js",
            "/x.conv.json",
            "/history.json",
            "/../a.html",
            "/sub/a.html",
            "/lib/",
            "/worker.log",
            "/lib/fonts/..",
        ] {
            assert_eq!(served(bad), Served::Missing, "{bad}");
        }
    }

    #[test]
    fn urls() {
        assert!(is_origin("http://qs.localhost/a.html?panel", "qs"));
        assert!(is_origin("http://QS.localhost", "qs"));
        assert!(!is_origin("http://qs.localhost.evil.com/", "qs"));
        assert!(!is_origin("http://qs.localhost@evil.com/", "qs"));
        assert!(!is_origin("http://evil.com/qs.localhost", "qs"));
        assert!(!is_origin("http://evil.com\\@qs.localhost/", "qs"));
        assert!(!is_origin("file:///C:/qs.localhost", "qs"));
        assert!(!is_origin("http://settings.localhost/", "qs"));
        assert!(!is_origin("https://qs.localhost/", "qs"));
        assert_eq!(navigation("http://qs.localhost/index.html", "qs"), Nav::Allow);
        assert_eq!(navigation("about:blank", "qs"), Nav::Allow);
        assert_eq!(navigation("https://example.com/x", "qs"), Nav::External);
        assert_eq!(navigation("http://qs.localhost.evil.com/", "qs"), Nav::External);
        assert_eq!(navigation("file:///C:/Windows/system32/calc.exe", "qs"), Nav::Deny);
        assert_eq!(navigation("javascript:alert(1)", "qs"), Nav::Deny);
        assert_eq!(navigation("ms-settings:privacy", "qs"), Nav::Deny);
        assert_eq!(navigation("about:srcdoc", "qs"), Nav::Deny);
        assert_eq!(external("mailto:a@b.c"), Nav::External);
        assert_eq!(external("data:text/html,x"), Nav::Deny);
        assert_eq!(external("https:/x"), Nav::Deny);
    }

    #[test]
    fn saving() {
        assert_eq!(save_name("snippet.py"), "snippet.py");
        assert_eq!(save_name("..\\..\\Windows\\x.dll"), ".._.._Windows_x.dll");
        assert_eq!(save_name("C:/a?b.txt"), "C__a_b.txt");
        for bad in ["", "con.txt", "...", " ", "a\u{0}"] {
            assert!(plain_name(&save_name(bad)), "{bad:?}");
        }
        assert_eq!(save_name("con.txt"), "download");
        assert_eq!(save_name(&"x".repeat(300)).len(), 120);
        assert_eq!(base64_decode("Zm9vYmFy/w==").as_deref(), Some(&b"foobar\xff"[..]));
        assert_eq!(base64_decode("Zm9v\r\nYg").as_deref(), Some(&b"foob"[..]));
        assert_eq!(base64_decode("_-8").as_deref(), Some(&[0xff, 0xef][..]));
        assert_eq!(base64_decode("").as_deref(), Some(&b""[..]));
        assert!(base64_decode("Zm9v!").is_none() && base64_decode("a=b").is_none());
    }

    #[test]
    fn delta_joining() {
        assert!(joins("delta", false, "delta", true, false));
        assert!(!joins("delta", true, "delta", true, false));
        assert!(!joins("status", false, "delta", true, false));
        assert!(!joins("delta", false, "delta", false, true));
    }
}
