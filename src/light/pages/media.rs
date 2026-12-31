// Mouse and media: the wheel's volume and brightness, and the circle that opens the ring. A gesture is drawn in the full
// build only; here it's on or off
use serde_json::{json, Map, Value};

use super::{card, choice, keys, row, seg, switch, Act, View};
use crate::{store, PrefCard, PrefRow};

pub fn cards(v: &View, s: &Value) -> Vec<PrefCard> {
    let m = &s["media"];
    let hotkey = s["hotkeys"][0].as_str().map(keys::label);
    let how = |more: &str| match &hotkey {
        Some(k) => format!("Hold {k}{more} and scroll"),
        None => "Needs a hotkey".into(),
    };
    let mut volume = vec![
        PrefRow { value: how("").into(), ..row("", "Volume") },
        choice(v, s, "/media/player", "Player"),
        choice(v, s, "/media/volumeStep", "Step"),
        seg(v, s, "/media/volumeLook", "Look"),
        choice(v, s, "/media/volumeSound/sound", "Sound"),
        choice(v, s, "/media/overlayMs", "Stays on screen"),
        switch(s, "/media/showSong", "Show the song"),
    ];
    // The card is its own song look
    if m["showSong"] == true && m["volumeLook"] != "card" {
        volume.push(seg(v, s, "/media/songLook", "Song look"));
    }
    let mut bright = vec![choice(v, s, "/media/brightnessWheel", "Extra key for the wheel")];
    if let Some(k) = m["brightnessWheel"].as_str().filter(|k| *k != "off") {
        let k = k[..1].to_uppercase() + &k[1..];
        bright.push(PrefRow { value: how(&format!(" + {k}")).into(), ..row("", "Brightness") });
        bright.push(choice(v, s, "/media/brightnessStep", "Step"));
    }
    let gesture = PrefRow { kind: "switch".into(), on: drawn(s), ..row("gesture", "Open the ring with a gesture") };
    vec![card("Volume", volume), card("Brightness", bright), card("Mouse", vec![gesture])]
}

fn drawn(s: &Value) -> bool {
    s["gesture"]["points"].as_array().is_some_and(|p| p.len() >= 2)
}

pub fn players(v: &View) -> Vec<(String, Value)> {
    let fixed = [("What's playing now", "now-playing"), ("Windows volume", "system")].map(|(n, p)| (n.to_string(), json!(p)));
    fixed.into_iter().chain(v.sounding.iter().map(|(n, exe)| (n.clone(), json!(exe)))).collect()
}

// On: the drawing there was before, else the stock circle. Off: no drawing, which stays under "kept", as this build can't
// draw one; its margins stay (settings/shortcuts.js scSet.gesture)
pub fn set_gesture(s: &mut Map<String, Value>, act: &Act) {
    let stock = store::defaults()["gesture"].clone();
    gesture(s, matches!(act, Act::On(true)), stock);
}

fn gesture(s: &mut Map<String, Value>, on: bool, stock: Value) {
    let was = s.get("gesture").cloned().unwrap_or_default();
    let has = |g: &Value| g["points"].as_array().is_some_and(|p| !p.is_empty());
    if on && has(&was) {
        return;
    }
    let mut g = match on {
        true if has(&was["kept"]) => was["kept"].clone(),
        true => stock,
        false => json!({"points": [], "ms": 0, "size": 0, "useSize": false}),
    };
    if !on {
        g["kept"] =
            if has(&was) { ["points", "ms", "size", "useSize"].map(|k| (k.to_string(), was[k].clone())).into_iter().collect() } else { was["kept"].clone() };
    }
    for k in ["margin", "timeMargin", "sizeMargin"] {
        if let Some(v) = was.get(k) {
            g[k] = v.clone();
        }
    }
    s.insert("gesture".into(), g);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gesture_goes_and_comes_back() {
        let d: Value = serde_json::from_str(crate::assets::DEFAULTS_JSON).unwrap();
        let mut s = d.clone();
        s["gesture"]["margin"] = json!(30);
        gesture(s.as_object_mut().unwrap(), false, d["gesture"].clone());
        assert!(!drawn(&s) && s["gesture"]["margin"] == 30);
        gesture(s.as_object_mut().unwrap(), true, d["gesture"].clone());
        assert!(drawn(&s) && s["gesture"]["margin"] == 30 && s["gesture"]["points"] == d["gesture"]["points"]);
        // One the user drew comes back, also after two times off
        s["gesture"]["points"] = json!([[0, 0], [5, 5]]);
        for on in [false, false, true] {
            gesture(s.as_object_mut().unwrap(), on, d["gesture"].clone());
        }
        assert_eq!(s["gesture"]["points"], json!([[0, 0], [5, 5]]));
        gesture(s.as_object_mut().unwrap(), true, d["gesture"].clone());
        assert_eq!(s["gesture"]["points"], json!([[0, 0], [5, 5]]), "on already");
    }
}
