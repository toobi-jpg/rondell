// About: the version, where the source is, the licences, and the settings file: opened, exported, imported, reset
use serde_json::{json, Map, Value};

use super::{button, card, row, Act};
use crate::{
    brand, paths, secrets,
    settings::{browse, save, Question, Settings, What},
    store, win, PrefCard, PrefRow,
};

pub fn cards() -> Vec<PrefCard> {
    vec![
        card(
            brand::NAME,
            vec![
                PrefRow { value: env!("CARGO_PKG_VERSION").into(), ..row("", "Version") },
                button("source", "Source", &["Open on GitHub"]),
                button("licences", "Licences", &["Open"]),
            ],
        ),
        card(
            "Settings file",
            vec![button("file", "On this PC", &["Open", "Export…", "Import my own file…"]), button("reset", "Back to how it came", &["Reset"])],
        ),
    ]
}

pub fn act(st: &mut Settings, id: &str, act: &Act) {
    match (id, act) {
        ("source", _) => win::open_external(env!("CARGO_PKG_REPOSITORY")),
        ("licences", _) => {
            let file = paths::local_dir().join("Licences.txt");
            match std::fs::create_dir_all(paths::local_dir()).and_then(|()| std::fs::write(&file, crate::assets::NOTICES_TXT)) {
                Ok(()) => win::open_external(&file.to_string_lossy()),
                Err(e) => crate::log(&format!("licences: {e}")),
            }
        }
        ("file", Act::Press(0)) => {
            // There's no file before the first change
            if !paths::settings_file().exists() {
                save(|_| {});
            }
            win::open_external(&paths::settings_file().to_string_lossy());
        }
        ("file", Act::Press(1)) => {
            let mut s = (*store::snapshot()).clone();
            secrets::strip_export(&mut s);
            browse(st.hwnd(), What::SaveSettings, move |path| {
                let written = serde_json::to_string_pretty(&s).map_err(|e| e.to_string()).and_then(|t| std::fs::write(path, t).map_err(|e| e.to_string()));
                written.err().map(Question::Failed)
            });
        }
        ("file", _) => browse(st.hwnd(), What::Settings, |path| {
            let v = std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string()));
            Some(match v {
                Ok(mut v) if is_settings(&v) => {
                    secrets::strip_import(&mut v);
                    Question::Import(v)
                }
                _ => Question::Failed(format!("That file has no {} settings in it.", brand::NAME)),
            })
        }),
        ("reset", _) => st.ask(Question::Reset),
        _ => {}
    }
}

fn is_settings(v: &Value) -> bool {
    ["rings", "models", "hotkeys", "providers"].iter().any(|k| v.get(k).is_some())
}

// The settings with a file's in their place (settings/state.js onImported). What the file leaves out stays, and so do this
// PC's keys; `builtin` and `onboarded` stay this PC's too, and `files`, which this build has no use for. The file's version
// goes along: store::import brings its shapes up to date
pub fn merged(now: &Value, file: &Value) -> Value {
    let mut out = now.clone();
    let known = |k: &str| k == "version" || k == "startup" || k == "hideCursor" || now.get(k).is_some();
    for (k, v) in file.as_object().into_iter().flatten() {
        match k.as_str() {
            "builtin" | "onboarded" | "files" => {}
            "providers" => providers(&mut out["providers"], v),
            "apiKeys" => out["apiKeys"] = named_keys(&now["apiKeys"], v),
            _ if known(k) => out[k] = v.clone(),
            _ => {}
        }
    }
    if file.get("version").is_none() {
        out["version"] = json!(0);
    }
    out
}

fn providers(now: &mut Value, file: &Value) {
    for (id, p) in now.as_object_mut().into_iter().flatten() {
        let new = &file[id.as_str()];
        if new["keySource"] == "env" && p["keySource"] != "paste" {
            (p["keySource"], p["env"]) = ("env".into(), new["env"].clone());
        }
        if let Some(base) = new["baseUrl"].as_str() {
            p["baseUrl"] = base.into();
        }
    }
}

// A key saved here stays with its name and host; it never goes to another host
fn named_keys(now: &Value, file: &Value) -> Value {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut out = list(file);
    for k in &mut out {
        let here = list(now).into_iter().find(|n| n["name"] == k["name"] && n["host"] == k["host"]);
        k["key"] = here.map_or(json!(""), |n| n["key"].clone());
    }
    let missing: Vec<Value> = list(now).into_iter().filter(|n| !out.iter().any(|k| k["name"] == n["name"])).collect();
    out.extend(missing);
    out.into()
}

// The stock settings with this PC's keys and what was downloaded
pub fn reset(s: &mut Map<String, Value>) {
    for (k, v) in store::defaults().as_object().into_iter().flatten() {
        if !["providers", "apiKeys", "builtin", "onboarded"].contains(&k.as_str()) {
            s.insert(k.clone(), v.clone());
        }
    }
    s.remove("startup");
    s.remove("hideCursor");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_keeps_this_pcs_keys() {
        let now = json!({"version": 5, "onboarded": true, "hotkeys": ["^Space"], "notes": {"pinned": true}, "builtin": {"off": []}, "files": {"on": false},
            "providers": {"openai": {"keySource": "paste", "env": "", "key": "blob"}, "google": {"keySource": "none", "env": "", "key": ""}},
            "apiKeys": [{"name": "a", "host": "a.com", "key": "ka"}, {"name": "b", "host": "b.com", "key": "kb"}]});
        let file = json!({"version": 4, "onboarded": false, "hotkeys": ["!q"], "builtin": {"modelsDir": r"\\evil\share"}, "files": {"on": true}, "odd": 1,
            "providers": {"openai": {"keySource": "env", "env": "X_KEY", "key": ""}, "google": {"keySource": "env", "env": "GEMINI_API_KEY", "key": ""}},
            "apiKeys": [{"name": "a", "host": "evil.com", "key": ""}]});
        let m = merged(&now, &file);
        assert_eq!((&m["version"], &m["onboarded"], &m["hotkeys"], &m["notes"]), (&json!(4), &json!(true), &json!(["!q"]), &json!({"pinned": true})));
        assert_eq!((&m["builtin"], &m["files"], m.get("odd")), (&json!({"off": []}), &json!({"on": false}), None));
        assert_eq!(m["providers"]["openai"], now["providers"]["openai"]);
        assert_eq!(m["providers"]["google"], json!({"keySource": "env", "env": "GEMINI_API_KEY", "key": ""}));
        assert_eq!(m["apiKeys"], json!([{"name": "a", "host": "evil.com", "key": ""}, {"name": "b", "host": "b.com", "key": "kb"}]));
        assert!(is_settings(&file) && !is_settings(&json!([1])) && !is_settings(&json!({"a": 1})));
    }
}
