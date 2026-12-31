// Settings' pages (ui/light/pages/prefs.slint): each makes its cards of rows from the settings and what the workers told
// (View), and takes what is done to a row by the row's id. A row whose id is a JSON pointer ("/panel/pinned") is that
// setting itself: options() has its values, and set() writes it.
use std::collections::HashMap;

use serde_json::{json, Map, Value};
use slint::{ModelRc, SharedString, VecModel};

use crate::{core, look, pure, win, PrefCard, PrefRow};

pub mod about;
pub mod ai;
pub mod general;
pub mod keys;
pub mod media;
pub mod models;
pub mod voice;

// What the pages show beside the settings
#[derive(Default)]
pub struct View {
    pub provider: String,                              // AI: the one picked
    pub changing: bool,                                // AI: a new key goes in the saved one's place
    pub key_error: HashMap<String, String>,            // by provider: why its key or address doesn't work
    pub lists: HashMap<String, Vec<(String, String)>>, // by provider: its models' ids and names
    pub testing: String,                               // the provider whose list was asked for
    pub local_bad: bool,                               // AI: the address typed isn't on this PC
    pub builtin: Value,                                // builtinStatus' reply, kept up with builtinProgress
    pub programs: Vec<(String, String)>,               // the open apps' names and exes
    pub sounding: Vec<(String, String)>,               // the apps with sound: names and exes
    pub devices: Vec<(String, String)>,                // microphones: names and ids
    pub recording: Option<String>,                     // a hotkey is recorded: what to say
    pub no_blur: bool,
}

// What was done to a row
pub enum Act {
    On(bool),
    Pick(usize),
    Text(String),
    Press(i32), // a button by its index, -1 the bin
}

pub fn title(page: &str, s: &Value) -> String {
    match page {
        "ai" => "AI".into(),
        "look" => "Look".into(),
        "panels" => "Chat and notes".into(),
        "voice" => "Voice".into(),
        "media" => "Mouse and media".into(),
        "about" => "About".into(),
        "start" => match s["hotkeys"][0].as_str() {
            Some(k) => format!("Hold {} over a selection", keys::label(k)),
            None => "Pick a hotkey".into(),
        },
        _ => "General".into(),
    }
}

pub fn cards(page: &str, v: &View, s: &Value) -> Vec<PrefCard> {
    match page {
        "ai" => ai::cards(v, s),
        "look" => look_cards(v, s),
        "panels" => panel_cards(v, s),
        "voice" => voice::cards(v, s),
        "media" => media::cards(v, s),
        "about" => about::cards(),
        "start" => {
            vec![card("", vec![general::first_key(v, s)]), card("AI", ai::provider_rows(v, s)), card("", vec![switch(s, "/startup", "Start with Windows")])]
        }
        _ => general::cards(v, s),
    }
}

fn look_cards(v: &View, s: &Value) -> Vec<PrefCard> {
    let taken = look::current().is_some(); // RustyFiles decides the theme
    let mut first = Vec::new();
    if look::file().is_some() {
        first.push(switch(s, "/rustyfilesLook", "Follow RustyFiles"));
    }
    let blur = if v.no_blur && !taken { "Windows can't blur the desktop now, so it looks like Flat" } else { "" };
    first.push(PrefRow { fixed: taken, warn: blur.into(), ..choice(v, s, "/theme/name", "Theme") });
    vec![card("", first), card("", vec![seg(v, s, "/noticeMs", "Messages stay"), switch(s, "/reduceMotion", "Reduce motion")])]
}

fn panel_cards(v: &View, s: &Value) -> Vec<PrefCard> {
    let mut chat = vec![choice(v, s, "/panel/mode", "Opens")];
    if s["panel"]["mode"] == "right" {
        chat.push(choice(v, s, "/panel/monitor", "Screen"));
    }
    chat.extend([
        switch(s, "/panel/pinned", "Stay open when I click elsewhere"),
        choice(v, s, "/panel/textSize", "Text size"),
        choice(v, s, "/panel/keepDays", "Keep answers"),
        choice(v, s, "/panel/continueMin", "Continue chats"),
    ]);
    vec![
        card("Chat panel", chat),
        card("Notes", vec![choice(v, s, "/notes/place", "Opens"), switch(s, "/notes/pinned", "Stay open when I click elsewhere")]),
        card("Clipboard history", vec![button("clips", "Copies", &["Clear history"])]),
    ]
}

// The values a setting can have, with their names. The page's own (settings/sections.js, shortcuts.js), a slider's as steps
pub fn options(v: &View, at: &str) -> Vec<(String, Value)> {
    let named = |l: &[(&str, &str)]| l.iter().map(|(n, x)| (n.to_string(), json!(x))).collect::<Vec<_>>();
    let steps = |l: &[u64], name: fn(u64) -> String| l.iter().map(|x| (name(*x), json!(x))).collect::<Vec<_>>();
    match at {
        "/holdMs" => (5..=20).map(|n| (format!("{} ms", n * 50), json!(n * 50))).collect(),
        "/copyWaitMs" => (0..=10).map(|n| (if n == 0 { "None".into() } else { format!("{} ms", n * 100) }, json!(n * 100))).collect(),
        "/noticeMs" => vec![("Short".into(), json!(800)), ("Normal".into(), json!(1100)), ("Long".into(), json!(3000))],
        "/theme/name" => named(&[("Clear", "clear"), ("Acrylic", "acrylic"), ("Liquid", "liquid"), ("Flat", "flat")]),
        "/panel/mode" => named(&[("Where I left it", "last"), ("At the right edge", "right"), ("At the cursor", "cursor")]),
        "/panel/monitor" => {
            let number = |id: &str| id.trim_start_matches(|c: char| !c.is_ascii_digit()).to_string();
            let mut all: Vec<(String, Value)> = win::monitors().into_iter().map(|m| (format!("Display {}", number(&m.0)), json!(m.0))).collect();
            all.sort_by(|a, b| a.0.cmp(&b.0));
            all.insert(0, ("Where my cursor is".into(), json!("")));
            all
        }
        "/panel/textSize" => named(&[("Small", "s"), ("Medium", "m"), ("Large", "l"), ("Extra large", "xl")]),
        "/panel/keepDays" => steps(&[30, 90, 365, 0], |n| match n {
            0 => "Forever".into(),
            365 => "1 year".into(),
            n => format!("{n} days"),
        }),
        "/panel/continueMin" => steps(&[15, 60, 240, 1440], |n| match n {
            1440 => "1 day".into(),
            60 => "1 hour".into(),
            n if n > 60 => format!("{} hours", n / 60),
            n => format!("{n} minutes"),
        }),
        "/notes/place" => named(&[("Where I left it", "last"), ("By the cursor", "cursor")]),
        "/builtin/unload" => named(&[("Sooner", "soon"), ("Normal", "normal"), ("Later", "late")]),
        "/voice/device" => voice::microphones(v),
        "/media/player" => media::players(v),
        "/media/volumeStep" | "/media/brightnessStep" => (1..=10).map(|n| (format!("{n}%"), json!(n))).collect(),
        "/media/volumeLook" => named(&[("Card", "card"), ("Round", "round"), ("Bar", "bar")]),
        "/media/songLook" => named(&[("Pill", "pill"), ("Card", "card"), ("Tray", "tray")]),
        "/media/overlayMs" => steps(&[500, 900, 1500, 2000, 3000, 5000], |n| format!("{} s", n as f64 / 1000.0)),
        "/media/volumeSound/sound" => {
            let name = |k: &str| k[..1].to_uppercase() + &k[1..].replace('-', " ");
            [("Off".to_string(), json!("off"))].into_iter().chain(pure::RING_SOUNDS.iter().map(|k| (name(k), json!(k)))).collect()
        }
        "/media/brightnessWheel" => named(&[("Off", "off"), ("Shift", "shift"), ("Ctrl", "ctrl"), ("Alt", "alt")]),
        _ => Vec::new(),
    }
}

// A setting by its pointer, from what was done to its row. None: it has no such value
pub fn value_of(v: &View, at: &str, act: &Act) -> Option<Value> {
    match act {
        Act::On(on) => Some((*on).into()),
        Act::Pick(i) => options(v, at).into_iter().nth(*i).map(|o| o.1),
        _ => None,
    }
}

// Writes the setting at a pointer; a section the settings haven't got is made
pub fn set(s: &mut Map<String, Value>, at: &str, value: Value) {
    let mut path = at.split('/').skip(1).peekable();
    let mut o = s;
    while let Some(key) = path.next() {
        if path.peek().is_none() {
            o.insert(key.into(), value);
            return;
        }
        let next = o.entry(key).or_insert_with(|| json!({}));
        if !next.is_object() {
            *next = json!({});
        }
        let Some(n) = next.as_object_mut() else { return };
        o = n;
    }
}

pub fn strings<S: Into<SharedString>>(v: impl IntoIterator<Item = S>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(v.into_iter().map(Into::into)))
}

pub fn card(title: &str, rows: Vec<PrefRow>) -> PrefCard {
    PrefCard { title: title.into(), rows: ModelRc::new(VecModel::from(rows)) }
}

// A row with only its name; the others are this one with more
pub fn row(id: &str, title: &str) -> PrefRow {
    PrefRow { id: id.into(), title: title.into(), current: -1, ..Default::default() }
}

pub fn button(id: &str, title: &str, buttons: &[&str]) -> PrefRow {
    PrefRow { buttons: strings(buttons.iter().copied()), ..row(id, title) }
}

pub fn switch(s: &Value, at: &str, title: &str) -> PrefRow {
    PrefRow { kind: "switch".into(), on: s.pointer(at) == Some(&json!(true)), ..row(at, title) }
}

// A dropdown over names, with an id of the page's own
pub fn list(id: &str, title: &str, names: Vec<String>, current: Option<usize>, placeholder: &str) -> PrefRow {
    PrefRow { kind: "choice".into(), options: strings(names), current: current.map_or(-1, |i| i as i32), placeholder: placeholder.into(), ..row(id, title) }
}

// A value that is none of the choices (set by hand, or a step between two of them) is shown as it is
pub fn choice(v: &View, s: &Value, at: &str, title: &str) -> PrefRow {
    let all = options(v, at);
    let now = s.pointer(at).unwrap_or(&Value::Null);
    let current = all.iter().position(|o| o.1 == *now);
    let shown = now.as_str().map_or_else(|| now.to_string(), str::to_string);
    list(at, title, all.into_iter().map(|o| o.0).collect(), current, &shown)
}

pub fn seg(v: &View, s: &Value, at: &str, title: &str) -> PrefRow {
    PrefRow { kind: "seg".into(), ..choice(v, s, at, title) }
}

pub fn text(id: &str, title: &str, value: &str, placeholder: &str) -> PrefRow {
    PrefRow { kind: "text".into(), value: value.into(), placeholder: placeholder.into(), ..row(id, title) }
}

// "the user's" languages by name, Windows' when Settings names none
pub fn language_names(s: &Value) -> Vec<String> {
    let own: Vec<String> = s["languages"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect();
    let codes = if own.is_empty() { core::route::windows_languages().to_vec() } else { own };
    codes.iter().map(|c| general::language(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_has_the_stock_value() {
        let d: Value = serde_json::from_str(crate::assets::DEFAULTS_JSON).unwrap();
        let v = View::default();
        for at in [
            "/holdMs",
            "/copyWaitMs",
            "/noticeMs",
            "/theme/name",
            "/panel/mode",
            "/panel/monitor",
            "/panel/textSize",
            "/panel/keepDays",
            "/panel/continueMin",
            "/notes/place",
            "/builtin/unload",
            "/voice/device",
            "/media/player",
            "/media/volumeStep",
            "/media/brightnessStep",
            "/media/volumeLook",
            "/media/songLook",
            "/media/overlayMs",
            "/media/volumeSound/sound",
            "/media/brightnessWheel",
        ] {
            assert!(options(&v, at).iter().any(|o| Some(&o.1) == d.pointer(at)), "{at}: {:?}", d.pointer(at));
        }
    }

    #[test]
    fn a_setting_is_written_where_its_pointer_says() {
        let mut s = json!({"panel": {"pinned": true, "keepDays": 90}});
        let o = s.as_object_mut().unwrap();
        set(o, "/panel/keepDays", json!(0));
        set(o, "/startup", json!(true));
        set(o, "/media/volumeSound/sound", json!("off"));
        assert_eq!(s, json!({"panel": {"pinned": true, "keepDays": 0}, "startup": true, "media": {"volumeSound": {"sound": "off"}}}));
        assert_eq!(value_of(&View::default(), "/panel/keepDays", &Act::Pick(3)), Some(json!(0)));
        assert_eq!(value_of(&View::default(), "/panel/keepDays", &Act::Pick(9)), None);
    }
}
