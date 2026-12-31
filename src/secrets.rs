// Keys and what guards them, apart from the Settings window: DPAPI for the ones the settings file keeps, the environment
// variables they may come from, and what an exported or imported settings file leaves out. Keys are never logged.
use serde_json::Value;
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL},
        Security::Cryptography::{
            CryptBinaryToStringW, CryptProtectData, CryptStringToBinaryW, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB, CRYPT_STRING,
            CRYPT_STRING_BASE64, CRYPT_STRING_NOCRLF,
        },
        System::Registry::{
            RegCloseKey, RegEnumValueW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ,
            RRF_RT_REG_SZ,
        },
    },
};

use crate::pure;

const SYSTEM_ENV: PCWSTR = w!(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment");

fn strip_keys(settings: &mut Value) {
    if let Some(providers) = settings.get_mut("providers").and_then(Value::as_object_mut) {
        for p in providers.values_mut().filter_map(Value::as_object_mut) {
            p.remove("plainKey");
            if p.contains_key("key") {
                p.insert("key".into(), "".into());
            }
        }
    }
    // Named keys keep their name and host
    for k in settings.get_mut("apiKeys").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
        k.remove("plainKey");
        k.insert("key".into(), "".into());
    }
    // Every text in a step (its lanes walked on their own) without key-shaped values (pure::key_shapes, T45); picture
    // data (an Ask AI step's pics, what follows ";base64," in a whole "data:image/…;base64,…") stays whole: its base64 is
    // full of runs that look like keys. The options before it don't (agent.js PICTURE_HEAD is the same rule)
    fn picture_head(s: &str) -> Option<&str> {
        let (kind, data) = s.strip_prefix("data:image/")?.split_once(";base64,")?;
        let ok = !kind.is_empty()
            && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.+;=-".contains(&b))
            && data.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
        ok.then(|| &s[..s.len() - data.len()])
    }
    fn shapes(v: &mut Value) {
        match v {
            Value::String(s) => {
                *s = match picture_head(s) {
                    Some(head) => pure::strip_key_shapes(head) + &s[head.len()..],
                    None => pure::strip_key_shapes(s),
                }
            }
            Value::Array(a) => a.iter_mut().for_each(shapes),
            Value::Object(o) => o.values_mut().for_each(shapes),
            _ => {}
        }
    }
    // An API call's secrets, then key-shaped values anywhere
    each_step(settings, |st| {
        if st["type"] == "api" {
            if let Some(h) = st["headers"].as_str().map(strip_api_headers) {
                st["headers"] = h.into();
            }
            if let Some(u) = st["url"].as_str().map(strip_api_url) {
                st["url"] = u.into();
            }
            if let Some(b) = st["body"].as_str().map(strip_api_body) {
                st["body"] = b.into();
            }
        }
        for (_, v) in st.as_object_mut().into_iter().flatten().filter(|(k, _)| !["yesSteps", "noSteps", "pics"].contains(&k.as_str())) {
            shapes(v);
        }
    });
}

// Each step of every pill and every lane, an Ask AI's kept but unused ones too (3 levels; the page's exportSettings and
// blankApiSecrets walk the same)
fn each_step(settings: &mut Value, f: fn(&mut Value)) {
    fn walk(steps: Option<&mut Value>, depth: u32, f: fn(&mut Value)) {
        for st in steps.and_then(Value::as_array_mut).into_iter().flatten() {
            f(st);
            if depth < 3 {
                walk(st.get_mut("yesSteps"), depth + 1, f);
                walk(st.get_mut("noSteps"), depth + 1, f);
            }
        }
    }
    // Every pill list: the rings', the library's own and its rings'
    for rings in ["/rings", "/library/rings"] {
        for ring in settings.pointer_mut(rings).and_then(Value::as_array_mut).into_iter().flatten() {
            for pill in ring.get_mut("pills").and_then(Value::as_array_mut).into_iter().flatten() {
                walk(pill.get_mut("steps"), 1, f);
            }
        }
    }
    for pill in settings.pointer_mut("/library/pills").and_then(Value::as_array_mut).into_iter().flatten() {
        walk(pill.get_mut("steps"), 1, f);
    }
}

// What an exported file leaves out: keys, and a picked note's title, which is the note's first line (N71). An import still
// reads one that a file has
pub(crate) fn strip_export(settings: &mut Value) {
    strip_keys(settings);
    each_step(settings, |st| {
        if let Some(o) = st.as_object_mut() {
            o.remove("noteTitle");
        }
    });
}

// The (start, end) of each secret-looking value: a run of 20 or more A-Z a-z 0-9 _ - holding an uppercase letter, a
// lowercase letter and a digit (a pasted key or token; a slug or a UUID isn't one)
fn secret_runs(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let run = b[i..].iter().take_while(|&&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-').count();
        let r = &b[i..i + run];
        if run >= 20 && [u8::is_ascii_uppercase, u8::is_ascii_lowercase, u8::is_ascii_digit].iter().all(|f| r.iter().any(f)) {
            out.push((i, i + run));
        }
        i += run.max(1);
    }
    out
}

// The text without its secret-looking values
fn strip_secret_runs(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for (start, end) in secret_runs(text) {
        out.push_str(&text[pos..start]);
        pos = end;
    }
    out.push_str(&text[pos..]);
    out
}

// The (start, end) of each saved key's reference, {key.<name>} (agent.js KEY_REF): it carries no key
fn key_refs(s: &str) -> Vec<(usize, usize)> {
    s.match_indices("{key.")
        .filter_map(|(i, _)| {
            let name = &s[i + 5..];
            let end = name.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')).unwrap_or(name.len());
            (end > 0 && name.as_bytes()[0].is_ascii_lowercase() && name[end..].starts_with('}')).then_some((i, i + 5 + end + 1))
        })
        .collect()
}

// A secret-named value holding a key's reference: its references, leading whitespace, an auth scheme word at its start
// with the spaces after it, and everything but letters and digits stay ("Basic {key.u}:hunter2" → "Basic {key.u}:"), so
// the share still names the key and nothing typed beside it travels. In a JSON string (`json`) a backslash escape is one
// unit: \" \\ \/ stay, \n \t \u… go whole, so the share stays valid JSON. None: it holds no reference.
fn keep_refs(value: &str, json: bool) -> Option<String> {
    let refs = key_refs(value);
    if refs.is_empty() {
        return None;
    }
    let lead = value.len() - value.trim_start().len();
    let rest = &value[lead..];
    let word = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
    const SCHEMES: [&str; 7] = ["bearer", "basic", "token", "bot", "key", "apikey", "digest"];
    let spaces = rest[word..].len() - rest[word..].trim_start_matches(' ').len();
    let kept = if spaces > 0 && SCHEMES.iter().any(|s| rest[..word].eq_ignore_ascii_case(s)) { lead + word + spaces } else { lead };
    let mut out = value[..kept].to_string();
    let mut refs = refs.into_iter().peekable();
    let mut i = kept;
    while i < value.len() {
        if let Some(&(start, end)) = refs.peek().filter(|r| r.0 <= i) {
            refs.next();
            if start == i {
                out.push_str(&value[start..end]);
                i = end;
            }
            continue;
        }
        let c = value[i..].chars().next().unwrap_or(' ');
        if json && c == '\\' {
            let next = value[i + 1..].chars().next();
            let len = 1 + next.map_or(0, char::len_utf8);
            if next.is_some_and(|n| !n.is_ascii_alphanumeric()) {
                out.push_str(&value[i..i + len]);
            }
            i += len;
            continue;
        }
        if !c.is_ascii_alphanumeric() {
            out.push(c);
        }
        i += c.len_utf8();
    }
    Some(out)
}

// name=value pairs split by & with a secret name's value emptied ("api_key=&page=2"), or cut to its references
fn strip_pairs(pairs: &str) -> String {
    let pair = |p: &str| match p.split_once('=') {
        Some((name, value)) if pure::secret_name(name) => format!("{name}={}", keep_refs(value, false).unwrap_or_default()),
        _ => p.to_string(),
    };
    pairs.split('&').map(pair).collect::<Vec<_>>().join("&")
}

// An API call's header lines (split at \n) with a secret name's or a secret-looking value blanked ("Authorization:",
// its \r gone too) or a secret name's cut to its references, the rest as they were (tests/fixtures/api-call.json "strip")
fn strip_api_headers(headers: &str) -> String {
    let line = |l: &str| match l.split_once(':') {
        Some((name, value)) if pure::secret_name(name) && !key_refs(value).is_empty() => format!("{name}:{}", keep_refs(value, false).unwrap_or_default()),
        Some((_, value)) if !key_refs(value).is_empty() => l.to_string(),
        Some((name, value)) if pure::secret_name(name) || !secret_runs(value).is_empty() => format!("{name}:"),
        _ => l.to_string(),
    };
    headers.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

// An API call's URL with a secret query parameter's value blanked ("?api_key=&page=2") and secret-looking values
// removed (a bot token in the path), the rest as it was
fn strip_api_url(url: &str) -> String {
    let url = match url.split_once('?') {
        Some((base, rest)) => {
            let (query, fragment) = rest.split_once('#').map_or((rest, None), |(q, f)| (q, Some(f)));
            format!("{base}?{}{}", strip_pairs(query), fragment.map(|f| format!("#{f}")).unwrap_or_default())
        }
        None => url.to_string(),
    };
    strip_secret_runs(&url)
}

// An API call's body with secrets blanked: in JSON (past leading whitespace a { or [) a string value under a secret key
// becomes "", else name=value pairs as a URL's query; then secret-looking values removed. The body is a template, not
// always valid JSON, so it's scanned for "string" literals rather than parsed.
fn strip_api_body(body: &str) -> String {
    if !body.trim_start().starts_with(['{', '[']) {
        return strip_secret_runs(&strip_pairs(body));
    }
    let b = body.as_bytes();
    // The end (past the closing quote) of the string literal opening at i; None: unclosed
    let string_end = |i: usize| {
        let mut j = i + 1;
        while j < b.len() {
            match b[j] {
                b'\\' => j += 2,
                b'"' => return Some(j + 1),
                _ => j += 1,
            }
        }
        None
    };
    let skip_ws = |mut j: usize| {
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        j
    };
    let mut out = String::with_capacity(body.len());
    let mut pos = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let Some(end) = string_end(i) else { break };
        let key = &body[i + 1..end - 1];
        i = end;
        let colon = skip_ws(end);
        if colon < b.len() && b[colon] == b':' && pure::secret_name(key) {
            let value = skip_ws(colon + 1);
            if let Some(value_end) = (value < b.len() && b[value] == b'"').then(|| string_end(value)).flatten() {
                out.push_str(&body[pos..value]);
                out.push_str(&format!("\"{}\"", keep_refs(&body[value + 1..value_end - 1], true).unwrap_or_default()));
                pos = value_end;
                i = value_end;
            }
        }
    }
    out.push_str(&body[pos..]);
    strip_secret_runs(&out)
}

// What an imported file never sets here: keys, and the models folder (a share in a file would send this PC's sign-in
// there, and its files could change between their check and their load)
pub(crate) fn strip_import(settings: &mut Value) {
    strip_keys(settings);
    if let Some(o) = settings.as_object_mut() {
        o.remove("builtin");
    }
}

pub(crate) fn env_names() -> Vec<String> {
    let mut names: Vec<String> = std::env::vars_os().filter_map(|(k, _)| k.into_string().ok()).collect();
    names.extend(reg_value_names(HKEY_CURRENT_USER, w!("Environment")));
    names.extend(reg_value_names(HKEY_LOCAL_MACHINE, SYSTEM_ENV));
    names.retain(|n| {
        let n = n.to_ascii_uppercase();
        n.contains("KEY") || n.contains("TOKEN") || n.contains("SECRET")
    });
    names.sort_by_key(|n| n.to_ascii_uppercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

// The page and the providers' keys may read a variable only if it's one env_names() lists
pub(crate) fn listed_env_value(name: &str) -> String {
    if env_names().iter().any(|n| n.eq_ignore_ascii_case(name)) {
        env_value(name)
    } else {
        String::new()
    }
}

// Looked up in this order: process, then HKCU\Environment, then the system environment
pub(crate) fn env_value(name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    if let Some(v) = std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()).filter(|v| !v.is_empty()) {
        return v;
    }
    reg_string(HKEY_CURRENT_USER, w!("Environment"), name)
        .filter(|v| !v.is_empty())
        .or_else(|| reg_string(HKEY_LOCAL_MACHINE, SYSTEM_ENV, name))
        .unwrap_or_default()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn reg_value_names(root: HKEY, subkey: PCWSTR) -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(root, subkey, None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return names;
        }
        let mut buf = vec![0u16; 16384];
        for i in 0.. {
            let mut len = buf.len() as u32;
            if RegEnumValueW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    names
}

fn reg_string(root: HKEY, subkey: PCWSTR, name: &str) -> Option<String> {
    let name = wide(name);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    unsafe {
        let mut size = 0u32;
        if RegGetValueW(root, subkey, PCWSTR(name.as_ptr()), flags, None, None, Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; size as usize / 2 + 1];
        size = (buf.len() * 2) as u32;
        if RegGetValueW(root, subkey, PCWSTR(name.as_ptr()), flags, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

// DPAPI, for store.rs's save of pasted keys
pub(crate) fn protect(plain: &str) -> Option<String> {
    b64_encode(&seal(plain.as_bytes())?)
}

pub(crate) fn unprotect(b64: &str) -> Option<String> {
    String::from_utf8(unseal(&b64_decode(b64)?)?).ok()
}

// The same as bytes, for files too large for base64 (clipboard history's pinned copies)
pub(crate) fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
    unsafe { dpapi(|out| CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, out)) }
}

pub(crate) fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: sealed.len() as u32, pbData: sealed.as_ptr() as *mut u8 };
    unsafe { dpapi(|out| CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, out)) }
}

// One line, no line breaks
pub(crate) fn b64_encode(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    let flags = CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_NOCRLF);
    unsafe {
        let mut len = 0u32;
        if !CryptBinaryToStringW(bytes, flags, None, &mut len).as_bool() {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if !CryptBinaryToStringW(bytes, flags, Some(PWSTR(buf.as_mut_ptr())), &mut len).as_bool() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub(crate) fn b64_decode(b64: &str) -> Option<Vec<u8>> {
    let text: Vec<u16> = b64.trim().encode_utf16().collect();
    if text.is_empty() {
        return None;
    }
    unsafe {
        let mut len = 0u32;
        CryptStringToBinaryW(&text, CRYPT_STRING_BASE64, None, &mut len, None, None).ok()?;
        let mut buf = vec![0u8; len as usize];
        CryptStringToBinaryW(&text, CRYPT_STRING_BASE64, Some(buf.as_mut_ptr()), &mut len, None, None).ok()?;
        buf.truncate(len as usize);
        Some(buf)
    }
}

// Runs a DPAPI call and copies its output out of the LocalAlloc'd blob
unsafe fn dpapi(call: impl FnOnce(*mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    call(&mut out).ok()?;
    let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(out.pbData as _)));
    Some(bytes)
}
#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn import_drops_keys_and_models_folder() {
        let mut s = json!({"hotkeys": ["^F9"], "builtin": {"modelsDir": r"\\host\share"}, "providers": {"openai": {"key": "sk-x", "plainKey": "sk-y", "keySource": "paste"}},
            "apiKeys": [{"name": "github", "host": "api.github.com", "key": "blob", "plainKey": "ghp_x"}]});
        strip_import(&mut s);
        let keys = json!([{"name": "github", "host": "api.github.com", "key": ""}]);
        assert_eq!(
            s,
            json!({"hotkeys": ["^F9"], "providers": {"openai": {"key": "", "keySource": "paste"}}, "apiKeys": keys}),
            "a named key keeps its name and host"
        );
    }

    // What looks like a pasted key: one rule with settings/agent.js keyShapes (tests/fixtures/key-shapes.json "cases", T45)
    #[test]
    fn key_shaped_values() {
        let file: Value = serde_json::from_str(include_str!("../tests/fixtures/key-shapes.json")).unwrap();
        for c in file["cases"].as_array().unwrap() {
            let text = c["text"].as_str().unwrap();
            let found: Vec<&str> = pure::key_shapes(text).into_iter().map(|(s, e)| &text[s..e]).collect();
            assert_eq!(json!(found), c["found"], "{text}");
            assert_eq!(pure::strip_key_shapes(text), c["stripped"].as_str().unwrap(), "{text}");
        }
    }

    // On top of the API call's name-based blanking, export and import take key-shaped values out of every text of every
    // step, lanes and nested fields too
    #[test]
    fn export_drops_key_shaped_values() {
        let run = json!({"type": "run", "id": "s1", "command": "tool.exe", "args": "--key sk-proj-abcdefghijklmnop1234 --v"});
        let api = json!({"type": "api", "id": "s2", "method": "POST", "url": "https://x.test/hooks/k9x8w7v6u5t4s3r2q1p0onmlkjihgfedcbaz", "body": "{\"path\": \"/k9x8w7v6u5t4s3r2q1p0onmlkjihgfedcbaz\"}"});
        let note = json!({"type": "note", "id": "s3", "what": "token ghp_abcdefghijklmnopqrstuvwxyz0123456789 {key.github}"});
        let pic = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk";
        // (and the step's own pics: {name: {format, data}}, raw base64)
        let raw = pic.trim_start_matches("data:image/png;base64,");
        let ask = json!({"type": "ai", "model": "jev", "questions": [{"id": "q1", "text": "Bearer abcdefghijklmnopqrstuvwxyz?", "pics": [pic]}, {"id": "q2"}], "noSteps": [note],
            "pics": {"rondel-pic-1": {"format": "png", "data": raw}}});
        // (text that only starts like picture data isn't)
        let said = json!({"type": "note", "what": "data: my key is sk-proj-abcdefghijklmnop1234"});
        let mixed = json!({"type": "note", "what": "data:image/png;base64, my key is sk-proj-abcdefghijklmnop1234"});
        let svg = format!("data:image/svg+xml;charset=utf-8;base64,{raw}");
        let drawn = json!({"type": "note", "what": svg});
        let keyed = json!({"type": "note", "what": format!("data:image/png;token=ghp_abcdefghijklmnopqrstuvwxyz0123456789;base64,{raw}")});
        let mut s = json!({"rings": [{"pills": [{"steps": [run, {"type": "if", "yesSteps": [api, ask]}, said, mixed, drawn, keyed]}]}]});
        strip_keys(&mut s);
        let steps = &s["rings"][0]["pills"][0]["steps"];
        assert_eq!(steps[2]["what"], "data: my key is ");
        assert_eq!(steps[3]["what"], "data:image/png;base64, my key is ");
        assert_eq!(steps[4]["what"], svg.as_str(), "a picture's data with options stays whole");
        assert_eq!(steps[5]["what"], format!("data:image/png;token=;base64,{raw}"), "a key in its options goes, its data stays");
        assert_eq!(steps[0]["args"], "--key  --v");
        let api = &steps[1]["yesSteps"][0];
        assert_eq!((&api["url"], &api["body"]), (&json!("https://x.test/hooks/"), &json!("{\"path\": \"/\"}")));
        let ask = &steps[1]["yesSteps"][1];
        assert_eq!(ask["questions"][0]["text"], "Bearer ?");
        assert!(!pure::key_shapes(pic).is_empty() && ask["questions"][0]["pics"][0] == pic, "picture data stays byte-identical");
        assert_eq!(ask["pics"]["rondel-pic-1"]["data"], raw, "a step's pictures too");
        assert_eq!(ask["noSteps"][0]["what"], "token  {key.github}", "a reference stays");
        let lib = &serde_json::from_str::<Value>(include_str!("../tests/fixtures/key-shapes.json")).unwrap()["library"];
        let mut s = lib["in"].clone();
        strip_keys(&mut s);
        assert_eq!(s, lib["out"], "library pills and library rings' pills too");
    }

    // A picked note's title stays out of an export in every pill list and lane; an import keeps one that is there
    #[test]
    fn export_drops_note_titles() {
        let settings = |title: Option<&str>| {
            let mut note = json!({"type": "note", "id": "s1", "note": "00000000000000a1", "what": "Tea"});
            if let Some(t) = title {
                note["noteTitle"] = t.into();
            }
            let ask = json!({"type": "ai", "model": "jev", "questions": [{"id": "q1"}, {"id": "q2"}], "yesSteps": [note], "noSteps": [note]});
            let pill = json!({"id": "p", "steps": [note, {"type": "if", "yesSteps": [note], "noSteps": [ask]}]});
            json!({"rings": [{"id": "r", "pills": [pill]}], "library": {"pills": [pill], "rings": [{"id": "l", "pills": [pill]}]}})
        };
        let mut s = settings(Some("Groceries"));
        strip_export(&mut s);
        assert_eq!(s, settings(None));
        let mut s = settings(Some("Groceries"));
        strip_import(&mut s);
        assert_eq!(s, settings(Some("Groceries")));
    }

    // An export blanks an API call's secret header, query and body values in every pill, lanes too (the page's share
    // judges the same cases); a missing body stays missing
    #[test]
    fn export_blanks_api_secrets() {
        let file: Value = serde_json::from_str(include_str!("../tests/fixtures/api-call.json")).unwrap();
        for c in file["strip"].as_array().unwrap() {
            let step = |url: &Value, headers: &Value, body: &Value| {
                let mut st = json!({"type": "api", "id": "s2", "method": "POST", "url": url, "headers": headers});
                if !body.is_null() {
                    st["body"] = body.clone();
                }
                st
            };
            let api = step(&c["url"], &c["headers"], &c["body"]);
            let want = step(&c["strippedUrl"], &c["strippedHeaders"], &c["strippedBody"]);
            let lane = |st: &Value| json!({"type": "if", "yesSteps": [{"type": "ask", "mode": "yesno", "noSteps": [st]}]});
            let mut s = json!({"rings": [{"id": "r", "pills": [{"id": "p", "steps": [api, lane(&api)]}]}]});
            strip_keys(&mut s);
            assert_eq!(s["rings"][0]["pills"][0]["steps"], json!([want, lane(&want)]), "{}", c["headers"]);
        }
        let deep = json!({"type": "api", "headers": "Token: t"});
        let mut s =
            json!({"rings": [{"pills": [{"steps": [{"type": "if", "yesSteps": [{"type": "if", "yesSteps": [{"type": "if", "yesSteps": [deep]}]}]}]}]}]});
        let before = s.clone();
        strip_keys(&mut s);
        assert_eq!(s, before, "below the 3rd level no step runs");
        // an Ask AI with two questions keeps its lanes unused: blanked all the same
        let kept = |h: &str| json!({"type": "ai", "model": "jev", "questions": [{"id": "q1"}, {"id": "q2"}], "yesSteps": [{"type": "api", "headers": h}]});
        let mut s = json!({"rings": [{"pills": [{"steps": [kept("Token: t")]}]}]});
        strip_keys(&mut s);
        assert_eq!(s["rings"][0]["pills"][0]["steps"][0], kept("Token:"));
        let mut s = file["library"]["in"].clone();
        strip_keys(&mut s);
        assert_eq!(s, file["library"]["out"], "library pills and library rings' pills too");
    }
}
