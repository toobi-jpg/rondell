// Windows settings pages: PowerToys' list (winsettings.json, built by tools/winsettings.js; English), cut to this
// Windows' build, with each page's name in the user's languages from Windows' own settings index where it has one.
// The index (C:\Windows\ImmersiveControlPanel\Settings\AllSystemSettings_*.xml) has no links, only resource references
// for each setting's description: they're resolved in English and matched to PowerToys' names ("Mouse" or "Mouse
// settings"), then resolved in Windows' display language and each of the user's languages (Windows falls back to
// English for one it doesn't have).
use std::collections::{HashMap, HashSet};

use serde_json::Value;
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{Globalization::SetThreadPreferredUILanguages, Globalization::MUI_LANGUAGE_NAME, UI::Shell::SHLoadIndirectString},
};

use super::rank::fold;

const JSON: &str = include_str!("winsettings.json");

pub struct Setting {
    pub name: String, // English
    pub link: String,
    pub keywords: Vec<String>,
    pub area: String,
    pub local: Vec<String>, // the name in Windows' display language (first) and the user's other languages
}

// The pages this Windows build has
pub fn list(build: u32) -> Vec<Setting> {
    let v: Value = serde_json::from_str(JSON).unwrap_or_default();
    let strs = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>();
    v["settings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["since"].as_u64().is_none_or(|b| build == 0 || build as u64 >= b) && s["until"].as_u64().is_none_or(|b| build == 0 || (build as u64) < b))
        .map(|s| Setting {
            name: s["name"].as_str().unwrap_or("").into(),
            link: s["link"].as_str().unwrap_or("").into(),
            keywords: strs(&s["keywords"]),
            area: s["area"].as_str().unwrap_or("").into(),
            local: Vec::new(),
        })
        .collect()
}

// ShellExecute's file and parameters for a link ("control /name Microsoft.Mouse" → control.exe, "/name Microsoft.Mouse")
pub fn open_args(link: &str) -> (String, String) {
    let (file, params) = link.split_once(' ').unwrap_or((link, ""));
    let file = if file.eq_ignore_ascii_case("control") { "control.exe" } else { file };
    (file.to_string(), params.to_string())
}

// The index's description references, once each, from every file of it
pub fn index_refs() -> Result<Vec<String>, String> {
    let windir = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir")).ok_or("no Windows folder")?;
    let dir = std::path::PathBuf::from(windir).join("ImmersiveControlPanel").join("Settings");
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for f in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let name = f.file_name().to_string_lossy().to_lowercase();
        if !(name.starts_with("allsystemsettings_") && name.ends_with(".xml")) {
            continue;
        }
        let text = std::fs::read_to_string(f.path()).map_err(|e| e.to_string())?;
        for r in descriptions(&text) {
            if seen.insert(r.clone()) {
                out.push(r);
            }
        }
    }
    Ok(out)
}

// What each <SearchableContent>'s <Description> holds, entities decoded
fn descriptions(xml: &str) -> Vec<String> {
    let unxml = |s: &str| s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
    xml.split("<SearchableContent")
        .skip(1)
        .filter_map(|block| {
            let start = block.find("<Description>")? + "<Description>".len();
            let end = block[start..].find("</Description>")?;
            Some(unxml(block[start..start + end].trim()))
        })
        .filter(|d| !d.is_empty())
        .collect()
}

// A resource reference ("@{windows?ms-resource://…}", "@shell32.dll,-25070") in the thread's languages; plain text as
// it is
fn resolve(r: &str) -> Option<String> {
    if !r.starts_with('@') {
        return Some(r.to_string());
    }
    let mut buf = [0u16; 512];
    unsafe { SHLoadIndirectString(&HSTRING::from(r), &mut buf, None) }.ok()?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len])).filter(|s| !s.trim().is_empty())
}

// This thread's UI languages for resources (None: Windows' own again)
pub fn set_thread_language(lang: Option<&str>) {
    unsafe {
        match lang {
            Some(l) => {
                let list: Vec<u16> = l.encode_utf16().chain([0, 0]).collect();
                let _ = SetThreadPreferredUILanguages(MUI_LANGUAGE_NAME, PCWSTR(list.as_ptr()), None);
            }
            None => {
                let _ = SetThreadPreferredUILanguages(MUI_LANGUAGE_NAME, PCWSTR::null(), None);
            }
        }
    }
}

// The key a name is matched by: folded, letters and digits only, "and" for "&"
fn match_key(s: &str) -> String {
    fold(&s.replace('&', " and ")).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

// Fills each matched setting's `local` from the index's references, in Windows' display language first, then the
// user's other languages (ISO 639-1 codes; English is the list's own). Runs on a worker: ~1,500 references are
// resolved once in English. Returns how many settings got a name.
pub fn localize(settings: &mut [Setting], refs: &[String], languages: &[String]) -> usize {
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, s) in settings.iter().enumerate() {
        by_name.entry(match_key(&s.name)).or_insert(i);
    }
    // Display language first (the thread's own), then English for the matching, then the others
    let display: Vec<Option<String>> = refs.iter().map(|r| resolve(r)).collect();
    set_thread_language(Some("en-US"));
    let mut matched: Vec<(usize, usize)> = Vec::new(); // (setting, ref)
    for (k, r) in refs.iter().enumerate() {
        let Some(en) = resolve(r) else { continue };
        let key = match_key(&en);
        let hit = by_name.get(&key).or_else(|| key.strip_suffix(" settings").and_then(|k| by_name.get(k)));
        if let Some(&i) = hit {
            if !matched.iter().any(|m| m.0 == i) {
                matched.push((i, k));
            }
        }
    }
    let add = |s: &mut Setting, name: Option<String>| {
        if let Some(n) = name.filter(|n| match_key(n) != match_key(&s.name) && !s.local.iter().any(|l| match_key(l) == match_key(n))) {
            s.local.push(n);
        }
    };
    for &(i, k) in &matched {
        add(&mut settings[i], display[k].clone());
    }
    for lang in languages.iter().filter(|l| l.as_str() != "en") {
        set_thread_language(Some(lang));
        for &(i, k) in &matched {
            add(&mut settings[i], resolve(&refs[k]));
        }
    }
    set_thread_language(None);
    settings.iter().filter(|s| !s.local.is_empty()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_whole() {
        let v: Value = serde_json::from_str(JSON).unwrap();
        assert!(v["_"].as_str().unwrap().contains("tools/winsettings.js"), "the header says how to regenerate it");
        let all = list(0);
        assert!(all.len() > 250, "{}", all.len());
        let apps = v["settings"].as_array().unwrap().iter().map(|s| s["app"].as_str().unwrap_or(""));
        assert!(apps.into_iter().all(|a| ["settings", "control", "mmc"].contains(&a)));
        let mut links = HashSet::new();
        let mut names = HashSet::new();
        for s in &all {
            assert!(!s.name.trim().is_empty() && !s.name.contains('(') && s.name.chars().count() < 80, "{:?}", s.name);
            let l = s.link.to_lowercase();
            let allowed = l.starts_with("ms-settings:")
                || l == "control.exe"
                || l.starts_with("control ")
                || (l.starts_with("shell:::{") && l.ends_with('}') && l.len() == 46)
                || (l.ends_with(".msc") && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'))
                || l == "mmc.exe";
            assert!(allowed, "a link of another kind: {}", s.link);
            assert!(!s.link.contains(['&', '|', '<', '>', '^', '"', '%']), "{}", s.link);
            assert!(links.insert(l), "the same link twice: {}", s.link);
            assert!(names.insert((s.name.to_lowercase(), s.area.clone())), "the same name twice: {}", s.name);
            assert!(!s.keywords.iter().any(|k| k.trim().is_empty() || *k == s.name));
        }
        // Cut to the build: Bluetooth & devices came with Windows 11 (22000)
        let w11 = |s: &Setting| s.name == "Bluetooth & devices";
        assert!(list(26100).iter().any(w11) && !list(19045).iter().any(w11));
        assert!(list(26100).len() < all.len());
        assert_eq!(open_args("control /name Microsoft.Mouse"), ("control.exe".into(), "/name Microsoft.Mouse".into()));
        assert_eq!(open_args("ms-settings:display"), ("ms-settings:display".into(), String::new()));
    }

    // This PC's own index: it parses, its references resolve, and PowerToys' names find theirs in it
    #[test]
    fn windows_index_parses() {
        let refs = index_refs().unwrap();
        assert!(refs.len() > 500, "{}", refs.len());
        assert!(refs.iter().filter(|r| r.starts_with("@{windows?ms-resource://")).count() > 300);
        let mut settings = list(0);
        let t = std::time::Instant::now();
        let n = localize(&mut settings, &refs, &["de".into(), "ru".into()]);
        println!("{} references, {} settings named in {:?}", refs.len(), n, t.elapsed());
        // A language this Windows doesn't have falls back to English, which is left out
        for s in settings.iter().filter(|s| !s.local.is_empty()).take(3) {
            println!("{}: {:?}", s.name, s.local);
        }
        assert!(settings.iter().all(|s| s.local.iter().all(|l| match_key(l) != match_key(&s.name))));
        assert_eq!(match_key("Bluetooth & devices"), "bluetooth and devices");
        assert_eq!(resolve("plain"), Some("plain".into()));
    }

    #[test]
    fn reads_descriptions() {
        let xml = "<PCSettings><SearchableContent><Filename>a</Filename><SettingInformation><Description>@{windows?ms-resource://X/Y/Description}</Description></SettingInformation></SearchableContent><SearchableContent><SettingInformation><Description>Tom &amp; Jerry</Description></SettingInformation></SearchableContent><SearchableContent></SearchableContent></PCSettings>";
        assert_eq!(descriptions(xml), ["@{windows?ms-resource://X/Y/Description}", "Tom & Jerry"]);
    }
}
