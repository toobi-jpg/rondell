// General: the main hotkeys, how the app starts and behaves, the user's languages, the apps it stays out of
use serde_json::{json, Map, Value};

use super::{button, card, choice, keys, language_names, list, row, switch, Act, View};
use crate::{core, pure::LANGUAGES, PrefCard, PrefRow};

pub fn language(code: &str) -> String {
    LANGUAGES.iter().find(|l| l.0 == code).map_or_else(|| code.to_uppercase(), |l| l.1.to_string())
}

fn texts(s: &Value, key: &str) -> Vec<String> {
    s[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

// The row that records a hotkey: `idle` its button at rest
fn recorder(v: &View, title: &str, idle: &str) -> PrefRow {
    match &v.recording {
        Some(say) => PrefRow { value: say.as_str().into(), ..button("key", title, &["Cancel"]) },
        None => button("key", title, &[idle]),
    }
}

// The first run's: the one main hotkey, changed in place
pub fn first_key(v: &View, s: &Value) -> PrefRow {
    let mut r = recorder(v, "Hotkey", "Change");
    if v.recording.is_none() {
        r.value = s["hotkeys"][0].as_str().map(keys::label).unwrap_or_default().into();
    }
    r
}

pub fn cards(v: &View, s: &Value) -> Vec<PrefCard> {
    let hotkeys = texts(s, "hotkeys");
    let mut key_rows: Vec<PrefRow> = hotkeys
        .iter()
        .enumerate()
        .map(|(i, k)| PrefRow { warn: keys::used_by(s, k, "").into(), trash: true, ..row(&format!("key:{i}"), &keys::label(k)) })
        .collect();
    let mut add = recorder(v, if hotkeys.is_empty() { "No hotkey" } else { "" }, "Add hotkey");
    if hotkeys.is_empty() {
        add.warn = "Nothing opens the ring without one".into();
    }
    key_rows.extend([add, choice(v, s, "/holdMs", "Hold time"), choice(v, s, "/copyWaitMs", "Extra wait for slow apps")]);

    let langs = texts(s, "languages");
    let mut lang_rows: Vec<PrefRow> = if langs.is_empty() {
        vec![PrefRow { value: "Same as Windows".into(), ..row("", &language_names(s).join(", ")) }]
    } else {
        langs.iter().enumerate().map(|(i, c)| PrefRow { trash: true, ..row(&format!("lang:{i}"), &language(c)) }).collect()
    };
    lang_rows.push(list("lang", "", more_languages(s).into_iter().map(|l| l.1.to_string()).collect(), None, "Add a language"));

    let mut app_rows: Vec<PrefRow> =
        texts(s, "excludedApps").iter().enumerate().map(|(i, a)| PrefRow { trash: true, ..row(&format!("app:{i}"), a.trim_end_matches(".exe")) }).collect();
    let names = open_apps(v, s).into_iter().map(|a| a.0).chain(["Browse…".into()]).collect();
    app_rows.push(list("app", "", names, None, "Add an app"));

    let app = vec![
        switch(s, "/startup", "Start with Windows"),
        switch(s, "/fullScreenAside", "Step aside in full screen"),
        switch(s, "/keepPasted", "Keep the result on the clipboard"),
        switch(s, "/sounds/done", "Sound when a pill is done"),
        switch(s, "/sounds/error", "Sound when a pill fails"),
    ];
    vec![card("Hotkeys", key_rows), card("", app), card("Your languages", lang_rows), card("Apps it stays out of", app_rows)]
}

fn more_languages(s: &Value) -> Vec<(&'static str, &'static str)> {
    let have = texts(s, "languages");
    LANGUAGES.iter().filter(|l| !have.iter().any(|h| h == l.0)).copied().collect()
}

fn open_apps(v: &View, s: &Value) -> Vec<(String, String)> {
    let have = texts(s, "excludedApps");
    v.programs.iter().filter(|p| !have.contains(&p.1)).cloned().collect()
}

// An apps list keeps a program's own name, lowercase (settings/state.js normApps)
fn exe_of(path: &str) -> Option<String> {
    let name = path.trim().to_lowercase();
    let name = name.rsplit(['\\', '/']).next().filter(|n| !n.is_empty())?.to_string();
    Some(if name.ends_with(".exe") { name } else { name + ".exe" })
}

fn push(s: &mut Map<String, Value>, key: &str, value: &str) {
    let l = s.entry(key).or_insert_with(|| json!([]));
    if let Some(l) = l.as_array_mut().filter(|l| !l.iter().any(|x| x == value)) {
        l.push(value.into());
    }
}

pub fn add_app(s: &mut Map<String, Value>, path: &str) {
    if let Some(exe) = exe_of(path) {
        push(s, "excludedApps", &exe);
    }
}

// first: the first run's row, which has one main hotkey and changes it
pub fn add_key(s: &mut Map<String, Value>, hotkey: &str, first: bool) {
    if first {
        if let Some(l) = s.get_mut("hotkeys").and_then(Value::as_array_mut).filter(|l| !l.is_empty()) {
            l.remove(0);
            l.retain(|k| k != hotkey);
            l.insert(0, hotkey.into());
            return;
        }
    }
    push(s, "hotkeys", hotkey);
}

pub enum Do {
    Nothing,
    Browse, // for an app
    Save(Box<dyn FnOnce(&mut Map<String, Value>)>),
}

pub fn act(v: &View, s: &Value, id: &str, act: &Act) -> Do {
    match (id.split_once(':'), act) {
        (Some((what, i)), Act::Press(-1)) => {
            let key = match what {
                "key" => "hotkeys",
                "lang" => "languages",
                _ => "excludedApps",
            };
            let i = i.parse().unwrap_or(usize::MAX);
            Do::Save(Box::new(move |s| {
                if let Some(l) = s.get_mut(key).and_then(Value::as_array_mut).filter(|l| i < l.len()) {
                    l.remove(i);
                }
            }))
        }
        (None, Act::Pick(i)) if id == "lang" => {
            let Some((code, _)) = more_languages(s).get(*i).copied() else { return Do::Nothing };
            // The first pick starts from the languages in use, which were Windows' until then
            let mut now = texts(s, "languages");
            if now.is_empty() {
                now = core::route::windows_languages().to_vec();
            }
            now.retain(|c| c != code);
            now.push(code.into());
            Do::Save(Box::new(move |s| {
                s.insert("languages".into(), now.into());
            }))
        }
        (None, Act::Pick(i)) if id == "app" => match open_apps(v, s).into_iter().nth(*i) {
            Some((_, exe)) => Do::Save(Box::new(move |s| add_app(s, &exe))),
            None => Do::Browse,
        },
        _ => Do::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(s: &mut Value, v: &View, id: &str, a: Act) {
        if let Do::Save(f) = act(v, &s.clone(), id, &a) {
            f(s.as_object_mut().unwrap());
        }
    }

    #[test]
    fn lists_grow_and_shrink() {
        let mut s = json!({"hotkeys": ["^Space", "!q"], "languages": ["en"], "excludedApps": []});
        let v = View { programs: vec![("Paint".into(), "mspaint.exe".into())], ..Default::default() };
        done(&mut s, &v, "key:0", Act::Press(-1));
        done(&mut s, &v, "key:7", Act::Press(-1));
        done(&mut s, &v, "app", Act::Pick(0));
        done(&mut s, &v, "lang", Act::Pick(0));
        assert_eq!(s, json!({"hotkeys": ["!q"], "languages": ["en", "cs"], "excludedApps": ["mspaint.exe"]}));
        assert!(matches!(act(&v, &s, "app", &Act::Pick(0)), Do::Browse), "listed already: only Browse is left");
        let o = s.as_object_mut().unwrap();
        add_app(o, r"C:\Games\Doom.EXE");
        add_key(o, "^Space", true);
        add_key(o, "F9", false);
        add_key(o, "F9", false);
        assert_eq!((&s["excludedApps"], &s["hotkeys"]), (&json!(["mspaint.exe", "doom.exe"]), &json!(["^Space", "F9"])));
    }
}
