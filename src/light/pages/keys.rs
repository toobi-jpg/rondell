// Hotkeys as Settings records and shows them, the twin of settings/controls.js (keyChips, hkCanon, hotkeyUser)
use serde_json::Value;

use crate::{core, pure};

const MODS: [(char, &str); 4] = [('^', "Ctrl"), ('!', "Alt"), ('+', "Shift"), ('#', "Win")];

// "#+sc027" without what doesn't tell it apart: a pass-through mark, a side of the keyboard, the letters' case
fn canon(hotkey: &str) -> (Vec<char>, String) {
    let k: String = hotkey.trim_start_matches(['$', '~', '*']).chars().filter(|c| !"<>".contains(*c)).collect();
    let end = k.char_indices().find(|(_, c)| !MODS.iter().any(|m| m.0 == *c)).map_or(k.len().saturating_sub(1), |(i, _)| i);
    (MODS.iter().map(|m| m.0).filter(|c| k[..end].contains(*c)).collect(), k[end..].to_string())
}

fn same(a: &str, b: &str) -> bool {
    let ((am, ak), (bm, bk)) = (canon(a), canon(b));
    am == bm && ak.eq_ignore_ascii_case(&bk)
}

// "^Space" as it's read: "Ctrl + Space"
pub fn label(hotkey: &str) -> String {
    let (mods, key) = canon(hotkey);
    let named = match key.as_str() {
        "PenButton" => "Pen button 1",
        "PenButton2" => "Pen button 2",
        "PenEraser" => "Eraser",
        "XButton1" => "Mouse back",
        "XButton2" => "Mouse forward",
        "TouchHold" => "Touch hold",
        _ => "",
    };
    if !named.is_empty() {
        let mut parts: Vec<&str> = MODS.iter().filter(|m| mods.contains(&m.0)).map(|m| m.1).collect();
        parts.push(named);
        return parts.join(" + ");
    }
    let key = if key.chars().count() > 1 { format!("{{{key}}}") } else { key };
    core::keys::send_label(&(mods.into_iter().collect::<String>() + &key))
}

// The hotkey of a recorded press: the held modifiers' names and the key's (pure::catch_key_name). Err: why it can't be one
pub fn hotkey(mods: &[&str], key: &str) -> Result<String, &'static str> {
    if key.is_empty() {
        return Err("Can't use that key");
    }
    let function = key.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
    let alone = function || ["PrintScreen", "Pause", "ScrollLock", "PenButton", "PenButton2", "PenEraser", "TouchHold", "XButton1", "XButton2"].contains(&key);
    // Shift alone still types
    if !alone && !mods.iter().any(|m| *m != "Shift") {
        return Err("Add Ctrl, Alt or Win");
    }
    let k = MODS.iter().filter(|m| mods.contains(&m.1)).map(|m| m.0).collect::<String>() + key;
    // The secure desktop's own never reach the app
    if same(&k, "#l") || same(&k, "^!Delete") {
        return Err("Windows keeps that one");
    }
    Ok(k)
}

// Who else has this hotkey, in words ("" : nobody). `own`: the id of the ring or pill it belongs to, "" for the main ones.
// A ring that's off, and its pills, hold no key
pub fn used_by(s: &Value, hotkey: &str, own: &str) -> String {
    let has = |v: &Value| v.as_str().is_some_and(|k| same(k, hotkey));
    let any = |v: &Value| v.as_array().into_iter().flatten().any(has);
    let list = |at: &str| s.pointer(at).and_then(Value::as_array).into_iter().flatten().collect::<Vec<_>>();
    let name = |v: &Value, key: &str, or: &str| v[key].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(or).to_string();
    if !own.is_empty() && any(&s["hotkeys"]) {
        return "Your main hotkey uses this too".into();
    }
    let rings: Vec<&Value> = list("/rings").into_iter().filter(|r| r["off"] != true).collect();
    if let Some(r) = rings.iter().find(|r| r["id"] != own && any(&r["hotkeys"])) {
        return format!("The ring {} uses this too", name(r, "name", "Untitled ring"));
    }
    let pills = rings.iter().flat_map(|r| r["pills"].as_array().into_iter().flatten()).chain(list("/library/pills"));
    if let Some(p) = pills.into_iter().find(|p| p["id"] != own && has(&p["hotkey"])) {
        return format!("The pill {} uses this too", name(p, "label", "without a name"));
    }
    let (mods, key) = canon(hotkey);
    if core::hook::key_held(&(mods.into_iter().collect::<String>() + &key)) {
        return "Another app uses this too".into();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_press_is_a_hotkey() {
        assert_eq!(hotkey(&["Alt", "Ctrl"], "Space").as_deref(), Ok("^!Space"));
        assert_eq!(hotkey(&[], "F9").as_deref(), Ok("F9"));
        assert_eq!(hotkey(&["Win"], "XButton1").as_deref(), Ok("#XButton1"));
        assert!(hotkey(&["Shift"], "a").is_err() && hotkey(&["Ctrl"], "").is_err() && hotkey(&["Win"], "l").is_err() && hotkey(&[], "Fx").is_err());
        for k in ["^!Space", "F9", "#sc027", "!0", "+F24"] {
            assert!(core::keys::parse_hotkey(k).is_ok(), "{k}");
        }
    }

    #[test]
    fn hotkeys_read_as_words() {
        assert_eq!(label("^Space"), "Ctrl + Space");
        assert_eq!(label("~<^>!d"), "Ctrl + Alt + D");
        assert_eq!(label("#XButton1"), "Win + Mouse back");
        assert_eq!(label("F9"), "F9");
    }

    #[test]
    fn a_hotkey_has_one_owner() {
        let s = json!({"hotkeys": ["^Space"], "rings": [
            {"id": "a", "name": "AI", "hotkeys": ["!q"], "pills": [{"id": "p", "label": "Reply", "hotkey": "!w"}]},
            {"id": "b", "name": "Old", "off": true, "hotkeys": ["!e"], "pills": []}]});
        assert_eq!(used_by(&s, "<!Q", ""), "The ring AI uses this too");
        assert_eq!(used_by(&s, "!w", "a"), "The pill Reply uses this too");
        assert_eq!(used_by(&s, "^space", "p"), "Your main hotkey uses this too");
    }
}
