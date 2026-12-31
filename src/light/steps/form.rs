// The fields of an action, as the form shows them (specs), and what a change of one does to the action (set). A field's id is
// where its value lies in the action ("url", "conds.1.source"), but for the few that `write`, `pick` and `press` name.
use std::rc::Rc;

use serde_json::{json, Map, Value};
use slint::VecModel;

use super::{apart, auto_name, cut, data, lacks, list, one_picture, or, question_name, route, send_label, show, text, ty, unshow, values, Data, Datum};
use crate::{core::engine::text::field, pure, FormField};

pub enum Change<'a> {
    Text(&'a str),
    On(bool),
    Pick(usize),
    Press,
    Insert(usize),
}

pub enum After {
    Nothing,
    // Ask fields() again
    Refill,
    // Let the user pick a file (a folder), then call set with the id and its path as Text
    Browse { id: String, folder: bool },
    // Record a shortcut, then call set with the id and the shortcut as Text ("^+s", "F8"): it becomes the action's keys
    Record { id: String },
}

type Opts = [(&'static str, &'static str)];

pub const SHOT_AREAS: [(&str, &str); 4] = [("", "Screen under the cursor"), ("window", "Active window"), ("all", "All screens"), ("region", "A region I drag")];
pub const READ_FROM: [(&str, &str); 3] = [("", "Latest screenshot"), ("attached", "Attached image"), ("copied", "Copied image")];
pub const CLICK_PARTS: [(&str, &str); 9] = [
    ("centre", "Centre"),
    ("left", "Left edge"),
    ("right", "Right edge"),
    ("top", "Top edge"),
    ("bottom", "Bottom edge"),
    ("topleft", "Top left corner"),
    ("topright", "Top right corner"),
    ("bottomleft", "Bottom left corner"),
    ("bottomright", "Bottom right corner"),
];
pub const CLICK_BUTTONS: [(&str, &str); 3] = [("left", "Left click"), ("right", "Right click"), ("double", "Double click")];
const BOX_ANIMS: [(&str, &str); 3] = [("", "Draw"), ("fade", "Fade"), ("none", "None")];
pub const MEDIA: [(&str, &str); 9] = [
    ("playpause", "Play or pause"),
    ("next", "Next track"),
    ("previous", "Previous track"),
    ("volup", "Volume up"),
    ("voldown", "Volume down"),
    ("mute", "Mute or unmute"),
    ("volume", "Change volume by"),
    ("mic", "Mute or unmute the mic"),
    ("output", "Switch the sound output"),
];
const METHODS: [(&str, &str); 5] = [("GET", "GET"), ("POST", "POST"), ("PUT", "PUT"), ("PATCH", "PATCH"), ("DELETE", "DELETE")];
const FOLDERS: [(&str, &str); 4] = [("bar", "Bookmarks bar"), ("other", "Other bookmarks"), ("mobile", "Mobile bookmarks"), ("menu", "Bookmarks menu")];
const SPEEDS: [(&str, &str); 4] = [("0.5", "0.5×"), ("1", "1×"), ("2", "2×"), ("4", "4×")];
pub const TEXT_OPS: [(&str, &str); 18] = [
    ("upper", "Uppercase"),
    ("lower", "Lowercase"),
    ("title", "Title case"),
    ("sentence", "Sentence case"),
    ("trim", "Trim spaces"),
    ("replace", "Find and replace"),
    ("extract", "Pull out"),
    ("sort", "Sort lines"),
    ("dedupe", "Remove duplicate lines"),
    ("random", "Pick a random line"),
    ("base64", "To Base64"),
    ("unbase64", "From Base64"),
    ("urlencode", "Encode for a link"),
    ("urldecode", "Decode a link"),
    ("sha256", "SHA-256 hash"),
    ("json-format", "Format JSON"),
    ("json-minify", "Minify JSON"),
    ("calc", "Calculate"),
];
const TEXT_WHAT: [(&str, &str); 4] = [("", "Links"), ("email", "Email addresses"), ("number", "Numbers"), ("pattern", "What has a pattern")];
const PANEL_DO: [(&str, &str); 6] = [
    ("open:newest", "Show the last answer"),
    ("open:history", "Show the history"),
    ("open:words", "Find a conversation"),
    ("toggle", "Open or close"),
    ("close", "Close"),
    ("show", "Show text"),
];
const NOTE_DO: [(&str, &str); 3] = [("", "Add to a note"), ("open", "Open"), ("close", "Close")];
const NOTE_SHOW: [(&str, &str); 3] = [("", "Sticky note"), ("panel", "Panel"), ("none", "Don’t show")];
pub const WINDOW_DO: [(&str, &str); 8] = [
    ("focus", "Bring to front"),
    ("close", "Close"),
    ("minimize", "Minimize"),
    ("maximize", "Maximize"),
    ("restore", "Restore"),
    ("top", "Keep on top"),
    ("move", "Move to"),
    ("next", "Next window"),
];
const ON_TOP: [(&str, &str); 3] = [("toggle", "Switch on or off"), ("on", "Turn on"), ("off", "Turn off")];
const SCREENS: [(&str, &str); 6] =
    [("all", "All screens"), ("mouse", "Screen under the mouse"), ("main", "Main screen"), ("2", "2nd screen"), ("3", "3rd screen"), ("4", "4th screen")];
const WINDOW_SCREENS: [(&str, &str); 5] = [("this", "Same screen"), SCREENS[2], SCREENS[3], SCREENS[4], SCREENS[5]];
pub const PLACES: [(&str, &str); 11] = [
    ("left-half", "Left half"),
    ("right-half", "Right half"),
    ("left-third", "Left third"),
    ("centre-third", "Centre third"),
    ("right-third", "Right third"),
    ("top-left", "Top left quarter"),
    ("top-right", "Top right quarter"),
    ("bottom-left", "Bottom left quarter"),
    ("bottom-right", "Bottom right quarter"),
    ("full", "Whole screen"),
    ("custom", "Custom"),
];
const SYSTEM_DO: [(&str, &str); 4] = [("awake", "Keep awake"), ("theme", "Theme"), ("brightness", "Brightness"), ("wireless", "Wi-Fi or Bluetooth")];
const AWAKE: [(&str, &str); 3] = [("on", "Until turned off"), ("for", "For a while"), ("off", "Turn off")];
pub const THEMES: [(&str, &str); 3] = [("switch", "Switch light or dark"), ("light", "Light"), ("dark", "Dark")];
pub const CHANGES: [(&str, &str); 3] = [("to", "Set to"), ("up", "Up by"), ("down", "Down by")];
pub const RADIOS: [(&str, &str); 2] = [("wifi", "Wi-Fi"), ("bluetooth", "Bluetooth")];
pub const TURNS: [(&str, &str); 3] = [("toggle", "On or off"), ("on", "On"), ("off", "Off")];
const RENAME_HOW: [(&str, &str); 3] = [("", "Pattern"), ("replace", "Find and replace"), ("ai", "Names from AI")];
pub const SIZES: [(&str, &str); 4] = [("", "Keep the size"), ("long", "Longest side"), ("pct", "Percent"), ("same", "Same as a picture")];
const ASK_MODES: [(&str, &str); 3] = [("", "Pick one"), ("yesno", "Yes or no"), ("type", "Type it")];
const QUESTIONS: [(&str, &str); 4] = [("yesno", "Yes or no"), ("sort", "Sort into"), ("rate", "Rate"), ("find", "Find")];
const SURE: [(&str, &str); 5] = [("60", "60%"), ("70", "70%"), ("80", "80%"), ("90", "90%"), ("95", "95%")];

// What an If tests: always there, with tests of its own
const NOW: [(&str, &str); 6] =
    [("panel", "Chat panel"), ("app", "App in front"), ("site", "Site"), ("title", "Window title"), ("file", "A file"), ("time", "Day and time")];
const TESTS: [(&str, &str); 21] = [
    ("contains", "contains"),
    ("not-contains", "doesn’t contain"),
    ("regex", "matches a pattern"),
    ("link", "is a link"),
    ("email", "is an email address"),
    ("number", "is a number"),
    ("empty", "is empty"),
    ("longer", "is longer than"),
    ("shorter", "is shorter than"),
    ("above", "is above"),
    ("below", "is below"),
    ("at-least", "is at least"),
    ("equals", "equals"),
    ("open", "is open"),
    ("closed", "is closed"),
    ("is", "is one of"),
    ("is-not", "isn’t one of"),
    ("exists", "exists"),
    ("missing", "is missing"),
    ("weekday", "is on"),
    ("between", "is between"),
];
const TEXT_TESTS: usize = 13;
const COND_KEYS: [&str; 11] = ["source", "test", "values", "pattern", "n", "path", "from", "to", "days", "apps", "sites"];
const COND_MAX: usize = 10;
const DAYS: [(&str, &str); 10] = [
    ("mon,tue,wed,thu,fri", "Weekdays"),
    ("sat,sun", "The weekend"),
    ("mon,tue,wed,thu,fri,sat,sun", "Every day"),
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
    ("sat", "Saturday"),
    ("sun", "Sunday"),
];

// A number's range, what one of it is saved as (Wait shows seconds, saves ms), whether it is whole, and saved as text
#[derive(Clone, Copy)]
struct Num {
    min: f64,
    max: f64,
    scale: f64,
    whole: bool,
    as_text: bool,
}

#[derive(Clone, Default)]
struct Spec {
    id: String,
    kind: &'static str,
    label: String,
    value: String,
    raw: String, // the value as the action has it, for a text that names other values (named)
    on: bool,
    options: Vec<String>,
    vals: Vec<String>, // a choice's values, by its options
    current: i32,
    placeholder: String,
    warn: String,
    data: bool,
    more: bool,
    num: Option<Num>,
}

impl Spec {
    // Its text is a template: it shows each value by name
    fn named(&self) -> bool {
        let question = self.id.starts_with("questions.") && !self.id.ends_with(".name");
        matches!(self.kind, "text" | "area" | "number") && (self.data || question || self.id == "where")
    }

    fn hint(mut self, t: &str) -> Self {
        self.placeholder = t.into();
        self
    }
    fn more(mut self) -> Self {
        self.more = true;
        self
    }
    fn data(mut self) -> Self {
        self.data = true;
        self
    }
}

fn spec(kind: &'static str, id: &str, label: &str, value: String) -> Spec {
    Spec { id: id.into(), kind, label: label.into(), value, current: -1, ..Default::default() }
}

fn button(id: &str, label: &str) -> Spec {
    spec("button", id, label, String::new())
}

// A template text, and one over several lines
fn line(st: &Value, id: &str, label: &str) -> Spec {
    spec("text", id, label, field(&st[id])).data()
}

fn area(st: &Value, id: &str, label: &str) -> Spec {
    spec("area", id, label, field(&st[id])).data()
}

fn switch(st: &Value, id: &str, label: &str) -> Spec {
    Spec { on: st[id] == true, ..spec("switch", id, label, String::new()) }
}

// A dropdown; a value that isn't one of its own (a newer or hand-written file) stays, by its own name
fn choice_of(id: &str, label: &str, opts: Vec<(String, String)>, now: &str) -> Spec {
    let (mut vals, mut options): (Vec<_>, Vec<_>) = opts.into_iter().unzip();
    if !now.is_empty() && !vals.iter().any(|v| v == now) {
        vals.push(now.into());
        options.push(now.into());
    }
    let current = vals.iter().position(|v| v == now).map_or(-1, |n| n as i32);
    Spec { options, vals, current, ..spec("choice", id, label, String::new()) }
}

fn owned(opts: &Opts) -> Vec<(String, String)> {
    opts.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()
}

fn choice(st: &Value, id: &str, label: &str, opts: &Opts, default: &str) -> Spec {
    let now = field(&st[id]);
    choice_of(id, label, owned(opts), if now.is_empty() { default } else { &now })
}

fn seg(st: &Value, id: &str, label: &str, opts: &Opts, default: &str) -> Spec {
    let c = choice(st, id, label, opts, default);
    // (a value of its own makes it a dropdown: the row has room for its own choices only)
    Spec { kind: if c.vals.len() == opts.len() { "seg" } else { "choice" }, ..c }
}

fn num(st: &Value, id: &str, label: &str, default: f64, n: Num) -> Spec {
    let v = &st[id];
    let own = field(v);
    let value = match own.trim().parse::<f64>() {
        Ok(x) => number(x / n.scale),
        Err(_) if text::has_vars(&own) => own,
        Err(_) => number(default),
    };
    // (a value from an earlier action is no number to type)
    let kind = if text::has_vars(&value) { "text" } else { "number" };
    Spec { num: Some(n), ..spec(kind, id, label, value).data() }
}

fn whole(min: f64, max: f64) -> Num {
    Num { min, max, scale: 1.0, whole: true, as_text: false }
}

pub fn number(x: f64) -> String {
    let x = (x * 10000.0).round() / 10000.0;
    format!("{x}")
}

// A Sort into's choice as its line: the name, and after a colon what belongs there, if it says so
fn choice_line(c: &Value) -> String {
    let (name, about) = (field(&c["name"]), field(&c["about"]));
    let line = if about.trim().is_empty() { name } else { format!("{name}: {about}") };
    line.replace('\n', " ").trim().to_string()
}

// A list as one line each: texts as they are, a Sort into's choices as above
pub fn lines(v: &Value) -> String {
    let one = |x: &Value| if x.is_object() { choice_line(x) } else { field(x) };
    v.as_array().map_or(String::new(), |a| a.iter().map(one).collect::<Vec<_>>().join("\n"))
}

fn line_list(st: &Value, id: &str, label: &str, key: &str) -> Spec {
    spec("area", id, label, lines(&st[key])).hint("One per line")
}

pub fn panel_do(st: &Value) -> String {
    match (field(&st["action"]).as_str(), field(&st["what"]).as_str()) {
        (a @ ("close" | "toggle" | "show"), _) => a.into(),
        (_, w @ ("history" | "words")) => format!("open:{w}"),
        _ => "open:newest".into(),
    }
}

// Window's target: the window in front, or an app's (missing: the app's when one is named)
pub fn in_front(st: &Value) -> bool {
    st["target"] == "front" || (st["target"] != "app" && field(&st["app"]).trim().is_empty())
}

// A bookmarks folder's own name: a path's last title, its % and / unescaped (steps.js bmTitle)
pub fn folder_name(path: &str) -> String {
    let path = or(path, "bar");
    match FOLDERS.iter().find(|f| f.0 == path) {
        Some(f) => f.1.into(),
        None => path.rsplit('/').next().unwrap_or("").replace("%2F", "/").replace("%2f", "/").replace("%25", "%"),
    }
}

fn player_name(p: &str) -> String {
    match p {
        "" => "Default player".into(),
        "now-playing" => "Now playing".into(),
        "system" => "Windows volume".into(),
        exe => capital(exe.trim_end_matches(".exe")),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

// The fields of the action at i, those under More options last
pub fn fields(steps: &[Value], i: usize, settings: &Value) -> Vec<FormField> {
    let mut out = specs(steps, i, settings);
    let before: Vec<&Value> = super::flat(steps.get(..i).unwrap_or_default());
    for (at, msg) in steps.get(..=i).map_or(Vec::new(), |path| lacks(path, &before, settings)) {
        let n = out.iter().position(|s| s.id == at).or((!out.is_empty()).then_some(0));
        if let Some(s) = n.map(|n| &mut out[n]).filter(|s| s.warn.is_empty()) {
            s.warn = msg;
            s.more = false; // never hidden
        }
    }
    out.sort_by_key(|s| s.more);
    let ui = |s: Spec| FormField {
        id: s.id.into(),
        kind: s.kind.into(),
        label: s.label.into(),
        value: s.value.into(),
        on: s.on,
        options: Rc::new(VecModel::from_iter(s.options.into_iter().map(slint::SharedString::from))).into(),
        current: s.current,
        placeholder: s.placeholder.into(),
        warn: s.warn.into(),
        data: s.data,
        more: s.more,
    };
    out.into_iter().map(ui).collect()
}

// The names a text shows its values by: those the action can read, and the keys on this PC ({key.github})
pub(super) fn names(steps: &[Value], i: usize, settings: &Value, raw: &str) -> Vec<Datum> {
    let mut out = values(steps, i);
    let saved = list(settings, "apiKeys").iter().map(|k| field(&k["name"]));
    let own = settings["providers"].as_object().into_iter().flatten().map(|(k, _)| k.clone());
    let here = text::var_spans(raw).into_iter().filter_map(|(_, _, v)| text::key_ref(v).map(String::from));
    for key in saved.chain(own).chain(here) {
        let var = format!("key.{key}");
        if text::key_ref(&var).is_some() && !out.iter().any(|d| d.var == var) {
            out.push(Datum { name: format!("Key · {key}"), var, kind: Data::Text, set: None, offered: false });
        }
    }
    apart(&mut out, raw);
    out
}

fn specs(steps: &[Value], i: usize, settings: &Value) -> Vec<Spec> {
    let mut out = raw_specs(steps, i, settings);
    for s in out.iter_mut().filter(|s| s.named()) {
        s.raw = std::mem::take(&mut s.value);
        s.value = show(&s.raw, &names(steps, i, settings, &s.raw));
    }
    out
}

fn raw_specs(steps: &[Value], i: usize, settings: &Value) -> Vec<Spec> {
    let Some(st) = steps.get(i) else { return Vec::new() };
    let s = |k: &str| field(&st[k]);
    let mut out = Vec::new();
    match ty(st) {
        "ai" => ai(st, settings, &mut out),
        "screenshot" => out.push(choice(st, "capture", "Capture", &SHOT_AREAS, "")),
        "readtext" => out.push(choice(st, "picture", "Picture", &READ_FROM, "")),
        "box" => {
            place(steps, i, &mut out);
            out.push(spec("text", "color", "Colour", s("color")).hint("#ff0000").more());
            let half = |max| Num { min: 0.5, whole: false, ..whole(0.5, max) };
            out.push(Spec { data: false, ..num(st, "thickness", "Thickness", 3.0, whole(1.0, 20.0)) }.more());
            out.push(Spec { data: false, ..num(st, "radius", "Corners", 8.0, whole(0.0, 64.0)) }.more());
            out.push(Spec { data: false, ..num(st, "stays", "Seconds it stays", 5.0, half(60.0)) }.more());
            out.push(seg(st, "animation", "Animation", &BOX_ANIMS, "").more());
        }
        "click" => {
            place(steps, i, &mut out);
            out.push(choice(st, "part", "Which part", &CLICK_PARTS, "centre"));
            out.push(seg(st, "button", "Button", &CLICK_BUTTONS, "left"));
            let px = Num { as_text: true, ..whole(-10000.0, 10000.0) };
            out.push(num(st, "dx", "Pixels to the right", 0.0, px).more());
            out.push(num(st, "dy", "Pixels down", 0.0, px).more());
        }
        "paste" | "copy" => out.push(area(st, "text", "Text").hint("Usually the result")),
        "notify" => out.push(line(st, "text", "Message").hint("Done")),
        "media" => {
            out.push(choice(st, "action", "What to do", &MEDIA, "playpause"));
            match s("action").as_str() {
                "volume" => out.push(num(st, "amount", "Percent", 5.0, whole(-100.0, 100.0))),
                "output" if !s("device").is_empty() => {
                    let own = (s("device"), or(&s("deviceName"), "The one you picked").to_string());
                    out.push(choice_of("device", "Output", vec![(String::new(), "Next one".into()), own], &s("device")));
                }
                _ => {}
            }
            if !matches!(s("action").as_str(), "mic" | "output") {
                let now = s("player");
                let mut opts: Vec<(String, String)> = ["", "now-playing", "system"].iter().map(|p| (p.to_string(), player_name(p))).collect();
                if !opts.iter().any(|o| o.0 == now) {
                    opts.push((now.clone(), player_name(&now)));
                }
                opts.push((BROWSE.into(), "Another app…".into()));
                out.push(choice_of("player", "Player", opts, &now));
            }
        }
        "open" => out.push(line(st, "url", "Web address").hint("https://")),
        "api" => {
            out.push(choice(st, "method", "Method", &METHODS, "GET"));
            out.push(line(st, "url", "Web address").hint("https://"));
            if !matches!(s("method").as_str(), "" | "GET") {
                out.push(area(st, "body", "Body").hint("What to send"));
            }
            out.push(area(st, "headers", "Headers").hint("For example: Accept: application/json").more());
            out.push(line_list(st, "fields", "Reply values", "fields").hint("One per line, for example: data.name").more());
        }
        "run" => {
            out.push(spec("file", "command", "Program or file", s("command")).hint("For example: notepad.exe"));
            out.push(line(st, "args", "Extra options").hint("Anything the program needs"));
            out.push(switch(st, "newCopy", "New copy each time"));
        }
        "keys" => {
            out.push(spec("keys", "keys", "Keys", send_label(&s("keys"))));
            if !s("keys").is_empty() {
                out.push(button("keys.add", "Add another"));
                out.push(button("keys.clear", "Clear"));
            }
        }
        "files" => out.push(line(st, "query", "Look for")),
        "ring" => {
            let rings = list(settings, "rings").iter().map(|r| (field(&r["id"]), or(&field(&r["name"]), "Untitled ring").to_string())).collect();
            let c = choice_of("ring", "Ring", rings, &s("ring"));
            let gone = !list(settings, "rings").iter().any(|r| r["id"] == st["ring"]);
            out.push(Spec { current: if gone { -1 } else { c.current }, ..c }.hint("Pick a ring"));
        }
        "bookmarks" => {
            let own = |v: &str| (v.to_string(), v.replacen(':', " · ", 1));
            let mut browsers = vec![(String::new(), "Default browser".to_string()), ("front".into(), "The one in front".into())];
            let now = s("browser");
            if !now.is_empty() && now != "front" {
                browsers.insert(1, own(&now));
            }
            out.push(choice_of("browser", "Browser", browsers, &now));
            let folder = or(&s("folder"), "bar").to_string();
            let mut folders = owned(&FOLDERS);
            if !folders.iter().any(|f| f.0 == folder) {
                folders.insert(0, (folder.clone(), folder_name(&folder)));
            }
            out.push(choice_of("folder", "Folder", folders, &folder));
        }
        "clipboard" => out.push(seg(st, "show", "Show as", &[("panel", "Panel"), ("ring", "Ring")], "panel")),
        "actions" => {
            let moves = list(st, "actions");
            if !moves.is_empty() {
                out.push(Spec { options: moves.iter().map(recorded).collect(), ..spec("list", "actions", "Recorded", String::new()) });
            }
            out.push(seg(st, "speed", "Speed", &SPEEDS, "1"));
        }
        "wait" => out.push(num(st, "ms", "Seconds", 0.5, Num { min: 0.0, max: 60.0, scale: 1000.0, whole: false, as_text: false })),
        "if" => {
            let all = conds(st);
            let many = st["conds"].is_array();
            if all.len() > 1 {
                out.push(seg(st, "match", "Match", &[("all", "All"), ("any", "Any")], "all"));
            }
            let data = data(steps, i);
            for (n, (at, c)) in all.iter().enumerate() {
                let label = if n == 0 {
                    "If"
                } else if st["match"] == "any" {
                    "Or"
                } else {
                    "And"
                };
                cond(c, at, label, &data, &mut out);
                if many {
                    out.push(button(&format!("conds.{n}.remove"), "Remove condition"));
                }
            }
            if all.len() < COND_MAX {
                out.push(button("conds.add", "Add a condition"));
            }
        }
        "ask" => {
            out.push(seg(st, "mode", "Mode", &ASK_MODES, ""));
            match s("mode").as_str() {
                "yesno" => {}
                "type" => {
                    out.push(line(st, "question", "Question").hint("For example: How many minutes?"));
                    out.push(switch(st, "listen", "Listen right away"));
                }
                _ => out.push(line_list(st, "options", "Choices", "options").data()),
            }
        }
        "set" => {
            out.push(spec("text", "name", "Name", s("name")).hint("For example: Email subject"));
            out.push(area(st, "value", "Value").hint("Text, or data from earlier actions"));
            out.push(switch(st, "keep", "Keep between runs"));
        }
        "transform" => {
            out.push(choice(st, "op", "What to do", &TEXT_OPS, ""));
            if st["op"] == "extract" {
                out.push(choice(st, "what", "Pull out", &TEXT_WHAT, ""));
                if st["what"] == "pattern" {
                    out.push(spec("text", "pattern", "Pattern", s("pattern")).hint("For example: \\d{5}"));
                }
            }
            out.push(area(st, "text", "Text").hint("Usually the selected text"));
            if st["op"] == "replace" {
                let find = line(st, "find", "Find").hint(if st["regex"] == true { "For example: \\d+" } else { "For example: utm_" });
                out.push(Spec { data: st["regex"] != true, ..find });
                out.push(line(st, "with", "Replace with").hint("Leave empty to remove it"));
                out.push(switch(st, "regex", "Match a pattern").more());
            }
        }
        "readfile" => out.push(line(st, "file", "File").hint("For example: todo.md")),
        "panel" => {
            out.push(choice_of("action", "What to do", owned(&PANEL_DO), &panel_do(st)));
            match panel_do(st).as_str() {
                "open:words" => out.push(line(st, "words", "Words").hint("Usually the selected text")),
                "show" => out.push(area(st, "text", "Text").hint("Usually the result")),
                _ => {}
            }
        }
        "window" => {
            let act = s("action");
            out.push(choice(st, "action", "What to do", &WINDOW_DO, "focus"));
            if act == "top" {
                out.push(choice(st, "onTop", "On top", &ON_TOP, "toggle"));
            }
            if act == "move" {
                out.push(choice(st, "screen", "Screen", &WINDOW_SCREENS, "this"));
                out.push(choice(st, "place", "Place", &PLACES, "left-half"));
                if st["place"] == "custom" {
                    for (k, label, default) in
                        [("left", "From left, %", 10.0), ("top", "From top, %", 10.0), ("width", "Width, %", 80.0), ("height", "Height, %", 80.0)]
                    {
                        out.push(num(st, k, label, default, Num { whole: false, ..whole(0.0, 100.0) }));
                    }
                }
            }
            let which = if in_front(st) { "front" } else { "app" };
            out.push(choice_of("target", "Which window", owned(&[("front", "The window in front"), ("app", "An app’s window")]), which));
            if !in_front(st) {
                out.push(spec("file", "app", "App", s("app")).hint("For example: spotify.exe"));
            }
        }
        "system" => system(st, &mut out),
        "append" => {
            out.push(area(st, "text", "Text").hint("Usually the selected text"));
            out.push(line(st, "file", "File").hint("Notes.md"));
            out.push(switch(st, "stamp", "Add the date and time"));
        }
        "savefile" => {
            let clip = st["from"] == "clipboard";
            out.push(seg(st, "from", "From", &[("", "Text"), ("clipboard", "Clipboard")], ""));
            if !clip {
                out.push(area(st, "text", "Text").hint("Usually the selected text"));
            }
            out.push(line(st, "name", "Name").hint("Note.txt"));
            out.push(choice(st, "folder", "Folder", &[("", "Open in Explorer"), ("documents", "Documents")], ""));
            out.push(switch(st, "open", "Open it when saved"));
        }
        "rename" => rename(st, &mut out),
        "convert" => {
            let picture = one_picture(&s("files"));
            out.push(area(st, "files", "Files").hint("Usually the selected files"));
            if !picture {
                out.push(seg(st, "format", "Format", &[("png", "PNG"), ("jpg", "JPG")], "png"));
            }
            out.push(choice(st, "resize", "Size", &SIZES, ""));
            match s("resize").as_str() {
                "long" => out.push(num(st, "px", "Pixels", 1920.0, whole(16.0, 10000.0))),
                "pct" => out.push(num(st, "pct", "Percent", 50.0, whole(1.0, 400.0))),
                "same" => {
                    let mut pictures: Vec<(String, String)> =
                        data(steps, i).into_iter().filter(|d| d.kind == Data::Picture).map(|d| (format!("{{{}}}", d.var), d.name)).collect();
                    let latest = pictures.first().map_or(String::new(), |p| p.0.clone());
                    let now = if matches!(s("like").trim(), "" | "{picture}") { latest } else { s("like") };
                    if !now.is_empty() && !pictures.iter().any(|p| p.0 == now) {
                        pictures.push((now.clone(), "A picture that’s gone".into()));
                    }
                    out.push(choice_of("like", "Picture", pictures, &now));
                }
                _ => {}
            }
            if !picture && st["format"] == "jpg" {
                out.push(num(st, "quality", "Quality", 90.0, whole(1.0, 100.0)));
            }
        }
        "note" => {
            let act = s("do");
            out.push(choice(st, "do", "What to do", &NOTE_DO, ""));
            if act != "close" {
                let mut notes = vec![(String::new(), "Current note".to_string()), ("new".into(), "New note".into())];
                if !matches!(s("note").as_str(), "" | "new" | "current") {
                    notes.push((s("note"), or(&s("noteTitle"), "The note you picked").to_string()));
                }
                let now = if st["note"] == "current" { String::new() } else { s("note") };
                out.push(choice_of("note", "Note", notes, &now));
                if act != "open" {
                    out.push(area(st, "what", "Add").hint("Usually the selected text"));
                }
                let show = if act == "open" { &NOTE_SHOW[..2] } else { &NOTE_SHOW[..] };
                out.push(seg(st, "show", "Show", show, ""));
            }
        }
        _ => {}
    }
    out
}

// The value of a choice that opens the file picker
const BROWSE: &str = ":browse";

fn ai(st: &Value, settings: &Value, out: &mut Vec<Spec>) {
    let models = list(settings, "models");
    let jev = ("jev".to_string(), "Jev".to_string());
    let opts = std::iter::once(jev).chain(models.iter().map(|m| (field(&m["id"]), field(&m["name"])))).collect();
    let known = st["model"] == "jev" || models.iter().any(|m| m["id"] == st["model"]);
    out.push(choice_of("model", "Model", opts, if known { st["model"].as_str().unwrap_or("") } else { "" }).hint("Choose a model…"));
    let Some(qs) = text::questions(st) else {
        let panel = st["panel"] == true;
        // a model that makes something neither searches nor follows up
        let writes = !models.iter().find(|m| m["id"] == st["model"]).is_some_and(|m| route(m).generates());
        out.push(area(st, "instruction", "System prompt").hint(if panel { "Standard answer" } else { "For example: Translate this into German" }));
        out.push(area(st, "message", "Prompt").hint(if panel { "What you type" } else { "Usually the selected text" }));
        out.push(switch(st, "panel", "Show in the chat panel"));
        if panel && writes {
            out.push(switch(st, "web", "Search the web"));
            out.push(switch(st, "continue", "Follow up recent answers").more());
        }
        out.push(switch(st, "files", "Send the selected files"));
        return;
    };
    let looks = match &st["input"] {
        Value::Array(a) => a.iter().map(field).collect::<Vec<_>>().join(LOOK_SEP),
        v => field(v),
    };
    out.push(spec("text", "input", "Looks at", looks).data().hint("Usually the selected text"));
    for (i, q) in qs.iter().enumerate() {
        let id = |k: &str| format!("questions.{i}.{k}");
        let find = q["kind"] == "find";
        out.push(choice_of(&id("kind"), "Kind of question", owned(&QUESTIONS), or(&field(&q["kind"]), "yesno")));
        out.push(spec("area", &id("text"), if find { "Find" } else { "Question" }, field(&q["text"])).data().hint(if find {
            "For example: Sign in"
        } else {
            "For example: Is there something to drink?"
        }));
        match q["kind"].as_str() {
            Some("sort") => out.push(line_list(q, &id("choices"), "Choices", "choices").hint("One per line, like Food: what you can eat")),
            Some("rate") => out.push(line_list(q, &id("levels"), "Levels", "levels").hint("One per line, the lowest first")),
            Some("find") => out.push(choice_of(&id("by"), "Find by", owned(&[("", "Look"), ("text", "Text")]), &field(&q["by"]))),
            _ => {
                out.push(spec("text", &id("yes"), "Yes means", field(&q["yes"])).hint("Optional").more());
                out.push(spec("text", &id("no"), "No means", field(&q["no"])).hint("Optional").more());
            }
        }
        out.push(spec("text", &id("name"), "Name", question_name(q, i)).more());
        if qs.len() > 1 {
            out.push(button(&id("remove"), "Remove question"));
        }
    }
    out.push(button("questions.add", "Add a question"));
    if text::one_yes_no(st) && st["model"] == "jev" {
        out.push(choice(st, "sure", "Sure at", &SURE, "80"));
    }
    if qs.iter().any(|q| q["kind"] == "find") {
        out.push(choice(st, "ifNotFound", "If not found", &[("", "Stop"), ("continue", "Carry on")], ""));
    }
}

const LOOK_SEP: &str = " + ";

// Render element's and Click's place: one that Find on screen gives, or four numbers
fn place(steps: &[Value], i: usize, out: &mut Vec<Spec>) {
    let now = field(&steps[i]["where"]);
    let mut spots: Vec<(String, String)> = data(steps, i).into_iter().filter(|d| d.kind == Data::Spot).map(|d| (format!("{{{}}}", d.var), d.name)).collect();
    let fixed = !spots.iter().any(|s| s.0 == now) && !(text::has_vars(&now) || (now.is_empty() && !spots.is_empty()));
    if !spots.is_empty() {
        spots.push((String::new(), "A fixed place".into()));
        let c = choice_of("place", "Where", spots.clone(), if fixed { "" } else { &now });
        // (nothing picked yet, or a place that's gone)
        let known = fixed || spots.iter().any(|s| !now.is_empty() && s.0 == now);
        out.push(Spec { current: if known { c.current } else { -1 }, options: spots.iter().map(|s| s.1.clone()).collect(), ..c });
    }
    if fixed || spots.is_empty() {
        out.push(spec("text", "where", if spots.is_empty() { "Where" } else { "Left, top, width, height" }, now.trim().into()).hint("120, 340, 140, 40"));
    }
}

fn system(st: &Value, out: &mut Vec<Spec>) {
    let s = |k: &str| field(&st[k]);
    out.push(choice(st, "action", "What to do", &SYSTEM_DO, "awake"));
    match s("action").as_str() {
        "theme" => {
            out.push(choice(st, "theme", "Theme", &THEMES, "switch"));
            out.push(switch(st, "appsOnly", "Only apps"));
        }
        "brightness" => {
            let to = matches!(s("change").as_str(), "" | "to");
            out.push(seg(st, "change", "Change", &CHANGES, "to"));
            out.push(num(st, "amount", "Percent", if to { 70.0 } else { 10.0 }, whole(0.0, 100.0)));
            out.push(choice(st, "screen", "Screen", &SCREENS, "all"));
        }
        "wireless" => {
            out.push(seg(st, "radio", "Which", &RADIOS, "wifi"));
            out.push(seg(st, "turn", "Turn", &TURNS, "toggle"));
        }
        _ => {
            out.push(choice(st, "awake", "How long", &AWAKE, "on"));
            if st["awake"] == "for" {
                out.push(num(st, "minutes", "Minutes", 30.0, whole(1.0, 1440.0)));
            }
            if st["awake"] != "off" {
                out.push(switch(st, "display", "Screen stays on"));
            }
        }
    }
}

fn rename(st: &Value, out: &mut Vec<Spec>) {
    let s = |k: &str| field(&st[k]);
    out.push(choice(st, "action", "What to do", &[("", "Rename"), ("undo", "Undo the last rename")], ""));
    if st["action"] == "undo" {
        return;
    }
    out.push(choice(st, "how", "Rename by", &RENAME_HOW, ""));
    out.push(area(st, "files", "Files").hint("Usually the selected files"));
    match s("how").as_str() {
        "ai" => out.push(area(st, "names", "Names").hint("One per line, usually an AI answer")),
        "replace" => {
            out.push(spec("text", "find", "Find", s("find")).hint(if st["regex"] == true { "For example: \\d+" } else { "For example: IMG_" }));
            out.push(spec("text", "replace", "Replace with", s("replace")).hint("Leave empty to remove it"));
            out.push(switch(st, "regex", "Match a pattern").more());
        }
        _ => {
            out.push(line(st, "pattern", "Pattern").hint("‹Old name›"));
            if s("pattern").contains("{n}") {
                out.push(num(st, "start", "Start at", 1.0, whole(0.0, 1e9)));
            }
        }
    }
}

// An If's conditions, each with where its fields lie ("" or "conds.1.")
pub fn conds(st: &Value) -> Vec<(String, &Value)> {
    match list(st, "conds") {
        [] => vec![(String::new(), st)],
        cs => cs.iter().enumerate().map(|(i, c)| (format!("conds.{i}."), c)).collect(),
    }
}

fn source(c: &Value) -> String {
    or(field(&c["source"]).trim().trim_matches(['{', '}']), "selection").to_string()
}

// The tests a source has (steps.js testsFor)
fn tests(source: &str) -> &'static Opts {
    let own = |a: &str| TESTS.iter().position(|t| t.0 == a).unwrap_or(0);
    match source {
        "panel" => &TESTS[own("open")..=own("closed")],
        "app" | "site" => &TESTS[own("is")..=own("is-not")],
        "file" => &TESTS[own("exists")..=own("missing")],
        "time" => &TESTS[own("weekday")..=own("between")],
        _ => &TESTS[..TEXT_TESTS],
    }
}

// An If on a yes or no value tests only that: is, values ["Yes"] or ["No"]
fn yes_no(c: &Value) -> Option<&str> {
    let one = c["test"] == "is" && list(c, "apps").is_empty() && list(c, "sites").is_empty() && list(c, "values").len() == 1;
    c["values"][0].as_str().filter(|v| one && matches!(*v, "Yes" | "No"))
}

fn needs_number(test: &str) -> bool {
    matches!(test, "longer" | "shorter" | "above" | "below" | "at-least" | "equals")
}

fn cond(c: &Value, at: &str, label: &str, data: &[Datum], out: &mut Vec<Spec>) {
    let id = |k: &str| format!("{at}{k}");
    let src = source(c);
    // an If names a Set a value by its id, so a kept one counts too
    let var = |d: &Datum| d.set.clone().unwrap_or(d.var.clone());
    let fit = |d: &&Datum| !matches!(d.kind, Data::Picture | Data::Spot) && !matches!(d.var.as_str(), "time" | "app" | "uuid");
    let mut sources: Vec<(String, String)> = data.iter().filter(fit).map(|d| (var(d), d.name.clone())).collect();
    sources.extend(owned(&NOW));
    if !sources.iter().any(|o| o.0 == src) {
        let name = if src.contains('.') { "A value that’s gone" } else { &src };
        sources.push((src.clone(), if src == "result" { "AI answer".into() } else { name.into() }));
    }
    out.push(choice_of(&id("source"), label, sources, &src));

    let kind = data.iter().find(|d| var(d) == src || d.var == src).map(|d| d.kind);
    let (is, test) = (yes_no(c), field(&c["test"]));
    let mut opts = Vec::new();
    if kind == Some(Data::YesNo) || src == "decision" || is.is_some() {
        opts.extend(owned(&[("is:Yes", "is Yes"), ("is:No", "is No")]));
    }
    if kind != Some(Data::YesNo) {
        opts.extend(owned(tests(&src)));
    }
    let now = is.map_or(or(&test, "contains").to_string(), |v| format!("is:{v}"));
    if !opts.iter().any(|o| o.0 == now) {
        opts.push((now.clone(), super::label(&TESTS, &now).into()));
    }
    out.push(choice_of(&id("test"), "Test", opts, &now));
    if is.is_some() {
        return;
    }
    let text = |k: &str, label: &str| spec("text", &id(k), label, field(&c[k]));
    match test.as_str() {
        "contains" | "not-contains" | "" => out.push(line_list(c, &id("values"), "Words", "values")),
        "regex" => out.push(text("pattern", "Pattern").hint("For example: \\d{5}")),
        t if needs_number(t) => {
            let letters = matches!(t, "longer" | "shorter");
            let label = if letters {
                "Characters"
            } else if kind == Some(Data::Percent) || src == "confidence" {
                "Percent"
            } else {
                "Number"
            };
            let range = if letters { whole(0.0, 1e9) } else { Num { whole: false, ..whole(-1e15, 1e15) } };
            let n = num(c, "n", label, 0.0, range);
            // (above and the like have no number of their own)
            let value = if c["n"].is_null() && !letters { String::new() } else { n.value.clone() };
            out.push(Spec { id: id("n"), value, ..n });
        }
        "is" | "is-not" if src == "site" => out.push(line_list(c, &id("sites"), "Sites", "sites").hint("One per line, for example: github.com")),
        "is" | "is-not" if src == "app" => out.push(line_list(c, &id("apps"), "Apps", "apps").hint("One per line, for example: chrome.exe")),
        "is" | "is-not" => out.push(line_list(c, &id("values"), "Words", "values")),
        "exists" | "missing" => out.push(text("path", "File").data().hint("For example: Notes.md")),
        "weekday" => {
            let days = lines(&c["days"]).replace('\n', ",");
            let mut opts = owned(&DAYS);
            if !days.is_empty() && !opts.iter().any(|d| d.0 == days) {
                let name = |d: &str| super::label(&DAYS, d).chars().take(3).collect::<String>();
                opts.push((days.clone(), days.split(',').map(name).collect::<Vec<_>>().join(", ")));
            }
            out.push(choice_of(&id("days"), "Days", opts, &days));
        }
        "between" => {
            out.push(text("from", "From").hint("08:00"));
            out.push(text("to", "To").hint("17:00"));
        }
        _ => {}
    }
}

// What a test starts with
fn start_test(c: &mut Value) {
    let test = field(&c["test"]);
    let (src, mut defaults) = (source(c), Vec::new());
    match test.as_str() {
        "contains" | "not-contains" => defaults.push(("values", json!([]))),
        "is" | "is-not" if !matches!(src.as_str(), "app" | "site") => defaults.push(("values", json!([]))),
        "regex" => defaults.push(("pattern", json!(""))),
        "weekday" => defaults.push(("days", json!(["mon", "tue", "wed", "thu", "fri"]))),
        "between" => defaults.extend([("from", json!("08:00")), ("to", json!("17:00"))]),
        _ => {}
    }
    for (k, v) in defaults {
        if c[k].is_null() {
            c[k] = v;
        }
    }
}

// A card's condition ("Selected text contains “x”"), without the other actions at hand
pub fn cond_text(c: &Value) -> String {
    let (src, test) = (source(c), field(&c["test"]));
    let own = super::OWN.iter().find(|o| o.0 == src).map_or(super::label(&NOW, &src), |o| o.1);
    let subject = if own.is_empty() { capital(super::plain(&src).trim_start_matches("the ")) } else { own.into() };
    let words = |k: &str| lines(&c[k]).replace('\n', ", ");
    let value = match test.as_str() {
        _ if yes_no(c).is_some() => return format!("{subject} is {}", words("values")),
        "contains" | "not-contains" | "" => format!("“{}”", words("values")),
        "is" | "is-not" => ["apps", "sites", "values"].iter().map(|k| words(k)).find(|w| !w.is_empty()).unwrap_or_default(),
        "between" => format!("{} and {}", field(&c["from"]), field(&c["to"])),
        t if needs_number(t) => super::friendly(&field(&c["n"])),
        _ => String::new(),
    };
    let test = match test.as_str() {
        "is" => "is",
        "is-not" => "isn’t",
        "weekday" => return format!("{subject}: {}", lines(&c["days"]).replace('\n', ", ")),
        t => super::label(&TESTS, or(t, "contains")),
    };
    cut(format!("{subject} {test} {value}").trim_end_matches("“”"), 48)
}

// What a condition's test still needs: its field and why, "" for nothing
pub fn cond_lacks(c: &Value) -> (&'static str, &'static str) {
    let (src, test) = (source(c), field(&c["test"]));
    let none = |k: &str| lines(&c[k]).trim().is_empty();
    let time = |k: &str| {
        let t = field(&c[k]);
        t.split_once(':').is_some_and(|(h, m)| h.len() <= 2 && m.len() == 2 && h.parse::<u8>().is_ok_and(|h| h < 24) && m.parse::<u8>().is_ok_and(|m| m < 60))
    };
    match test.as_str() {
        "is" | "is-not" if src == "app" && none("apps") => ("apps", "No apps chosen"),
        "is" | "is-not" if src == "site" && none("sites") => ("sites", "No sites chosen"),
        "is" | "is-not" if !matches!(src.as_str(), "app" | "site") && none("values") => ("values", "No words"),
        "contains" | "not-contains" if none("values") => ("values", "No words"),
        "exists" | "missing" if field(&c["path"]).trim().is_empty() => ("path", "No file chosen"),
        "regex" if field(&c["pattern"]).trim().is_empty() => ("pattern", "No pattern"),
        "above" | "below" | "at-least" | "equals" => {
            let n = field(&c["n"]);
            if text::has_vars(&n) || n.trim().parse::<f64>().is_ok() {
                ("", "")
            } else {
                ("n", "No number")
            }
        }
        "weekday" if none("days") => ("days", "No days chosen"),
        "between" if !time("from") => ("from", "Not a time, like 17:30"),
        "between" if !time("to") => ("to", "Not a time, like 17:30"),
        _ => ("", ""),
    }
}

// A recorded move in words (steps.js actionText)
fn recorded(a: &Value) -> String {
    let s = |k: &str| field(&a[k]);
    match s("do").as_str() {
        "click" => {
            let verb = match (s("button").as_str(), a["count"].as_u64()) {
                ("right", _) => "Right-click",
                ("middle", _) => "Middle-click",
                (_, Some(2)) => "Double-click",
                _ => "Click",
            };
            let place = if s("app").is_empty() { String::new() } else { format!(" in {}", s("app")) };
            let name = field(&a["el"]["name"]);
            let what = match (a["el"].is_object(), name.is_empty()) {
                (true, false) => format!(" “{}”", cut(&name, 40)),
                (true, true) => " an item".into(),
                _ => format!(" at {}, {}", field(&a["at"][0]), field(&a["at"][1])),
            };
            format!("{verb}{what}{place}")
        }
        "type" => format!("Type {}", cut(&s("text"), 40)),
        "scroll" => format!("Scroll {}", if a["delta"].as_f64().unwrap_or(0.0) > 0.0 { "up" } else { "down" }),
        "move" => "Move the mouse".into(),
        other => other.into(),
    }
}

// Changes the one field of the action at i, and what goes with it
pub fn set(steps: &mut [Value], i: usize, id: &str, change: Change, settings: &Value) -> After {
    let now = specs(steps, i, settings);
    let Some(f) = now.iter().find(|f| f.id == id) else { return After::Nothing };
    match change {
        Change::Text(t) if t == f.value && f.kind != "choice" => After::Nothing,
        Change::Text(t) => {
            let raw = if f.named() { unshow(t, &names(steps, i, settings, &f.raw)) } else { t.to_string() };
            write(&mut steps[i], f, &raw);
            // (a template typed by hand shows its name from now on)
            let as_shown = !f.named() || show(&raw, &names(steps, i, settings, &raw)) == t;
            // a field came or went with it (Rename's Start at), or the picker or the recorder gave it
            let same = |a: &Spec, b: &Spec| (&a.id, a.kind) == (&b.id, b.kind);
            let after = specs(steps, i, settings);
            let shown = after.len() == now.len() && after.iter().zip(&now).all(|(a, b)| same(a, b));
            if shown && as_shown && matches!(f.kind, "text" | "area" | "number") {
                After::Nothing
            } else {
                After::Refill
            }
        }
        Change::On(on) if on == f.on => After::Nothing,
        Change::On(on) => {
            // (panel and web are kept as false too)
            put(&mut steps[i], id, if on || matches!(id, "panel" | "web") { Some(on.into()) } else { None });
            After::Refill
        }
        Change::Pick(n) if n as i32 == f.current => After::Nothing,
        Change::Pick(n) => match f.vals.get(n) {
            Some(v) if v == BROWSE => After::Browse { id: id.into(), folder: false },
            Some(v) => {
                pick(steps, i, id, v);
                After::Refill
            }
            None => After::Nothing,
        },
        Change::Press => press(&mut steps[i], id),
        Change::Insert(n) => {
            let Some(d) = data(steps, i).into_iter().nth(n) else { return After::Nothing };
            let (var, old) = (format!("{{{}}}", d.var), if f.named() { &f.raw } else { &f.value });
            let t = match f.num.is_some() || old.trim().is_empty() || (id == "url" && old.ends_with("://")) {
                true => var,
                false if f.kind == "area" && !old.ends_with([' ', '\n']) => format!("{old} {var}"),
                false => format!("{old}{var}"),
            };
            write(&mut steps[i], f, &t);
            After::Refill
        }
    }
}

// The object a field's id lies in, and its key there
fn slot<'a, 'b>(st: &'a mut Value, id: &'b str) -> Option<(&'a mut Map<String, Value>, &'b str)> {
    let (at, key) = id.rsplit_once('.').unwrap_or(("", id));
    let owner = if at.is_empty() { Some(st) } else { st.pointer_mut(&format!("/{}", at.replace('.', "/"))) };
    Some((owner?.as_object_mut()?, key))
}

fn put(st: &mut Value, id: &str, v: Option<Value>) {
    if let Some((o, key)) = slot(st, id) {
        match v {
            Some(v) => drop(o.insert(key.into(), v)),
            None => drop(o.remove(key)),
        }
    }
}

fn write(st: &mut Value, f: &Spec, t: &str) {
    let id = f.id.as_str();
    let kind = ty(st).to_string();
    let key = id.rsplit('.').next().unwrap_or(id);
    let filled = |t: &str| t.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>();
    if let Some(n) = f.num {
        let v = match t.trim().replace(',', ".").parse::<f64>() {
            Ok(x) if x.is_finite() => {
                let x = x.clamp(n.min, n.max);
                let x = if n.whole { x.round() } else { x } * n.scale;
                let v = if n.whole || x == x.round() { Value::from(x.round() as i64) } else { json!(x) };
                Some(if n.as_text { field(&v).into() } else { v })
            }
            _ if text::has_vars(t) => Some(t.trim().into()),
            // Wait and Click name their number always; the others have a default
            _ if kind == "wait" => Some(json!(500)),
            _ if n.as_text => Some("0".into()),
            _ => None,
        };
        return put(st, id, v);
    }
    let v: Option<Value> = match (kind.as_str(), key) {
        (_, "options" | "fields" | "values" | "levels") => Some(filled(t).into()),
        (_, "apps") => {
            Some(filled(t).iter().filter_map(|a| pure::exe_name(a)).map(|a| if a.ends_with(".exe") { a } else { a + ".exe" }).collect::<Vec<_>>().into())
        }
        (_, "sites") => {
            let host = |s: &String| {
                s.to_lowercase()
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .trim_start_matches("www.")
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .to_string()
            };
            Some(filled(t).iter().map(host).filter(|h| !h.is_empty()).collect::<Vec<_>>().into())
        }
        (_, "choices") => {
            // A line that didn't change is the choice it was. A changed one is the choice that lay there, with all else it has
            let old = st.pointer(&format!("/{}", id.replace('.', "/"))).and_then(Value::as_array).cloned().unwrap_or_default();
            let mut left: Vec<Option<Value>> = old.into_iter().map(Some).collect();
            let lines = filled(t);
            let mut same = |l: &String| left.iter_mut().find(|c| c.as_ref().is_some_and(|c| choice_line(c) == *l)).and_then(Option::take);
            let kept: Vec<Option<Value>> = lines.iter().map(&mut same).collect();
            let changed = |(i, (kept, line)): (usize, (Option<Value>, String))| {
                kept.unwrap_or_else(|| {
                    let mut c = left.get_mut(i).and_then(Option::take).filter(Value::is_object).unwrap_or_else(|| json!({}));
                    let (name, about) = line.split_once(": ").unwrap_or((&line, ""));
                    c["name"] = name.trim().into();
                    put(&mut c, "about", (!about.trim().is_empty()).then(|| about.trim().into()));
                    c
                })
            };
            Some(kept.into_iter().zip(lines).enumerate().map(changed).collect())
        }
        ("ai", "input") => {
            let parts: Vec<&str> = t.split(LOOK_SEP).collect();
            let datum = |p: &&str| matches!(text::var_spans(p)[..], [(0, end, _)] if end == p.len());
            Some(if parts.len() > 1 && parts.iter().all(datum) { json!(parts) } else { t.into() })
        }
        ("ai", "text") => {
            if let Some((q, _)) = slot(st, id) {
                if q.get("named") != Some(&Value::Bool(true)) {
                    let n = id.split('.').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
                    q.insert("name".into(), auto_name(t, n).into());
                }
            }
            Some(t.into())
        }
        ("ai", "name") => {
            let own = !t.trim().is_empty();
            put(st, &id.replace(".name", ".named"), own.then_some(true.into()));
            let n = id.split('.').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            let auto = slot(st, id).map(|(q, _)| auto_name(&field(q.get("text").unwrap_or(&Value::Null)), n));
            Some(if own { t.trim().into() } else { auto.unwrap_or_default().into() })
        }
        ("ai", "yes" | "no") | ("rename", "pattern" | "find" | "replace") | ("note", "what") => (!t.is_empty()).then(|| t.into()),
        ("box", "color") => {
            let hex = t.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
            hex.then(|| t.into())
        }
        ("media", "player") => pure::exe_name(t).map(Value::from),
        ("keys", "keys") => Some(send(t).into()),
        ("keys", "keys.add" | "add") => return put(st, "keys", Some((field(&st["keys"]) + &send(t)).into())),
        ("set", "name") | ("window", "app") => Some(t.trim().into()),
        _ => Some(t.into()),
    };
    put(st, id, v);
}

// A recorded shortcut ("^+s", "!F8") as the action keeps it: a key with a name in braces (controls.js buildCombo)
fn send(shortcut: &str) -> String {
    let key = shortcut.trim_start_matches(['^', '!', '+', '#']);
    let (mods, key) = if key.is_empty() { shortcut.split_at(shortcut.len().saturating_sub(1)) } else { (&shortcut[..shortcut.len() - key.len()], key) };
    let braced = key.len() > 2 && key.starts_with('{') && key.ends_with('}');
    if !braced && (key.chars().count() > 1 || matches!(key, "^" | "!" | "+" | "#" | "{" | "}")) {
        format!("{mods}{{{key}}}")
    } else {
        format!("{mods}{key}")
    }
}

fn pick(steps: &mut [Value], i: usize, id: &str, v: &str) {
    let decides = text::questions(&steps[i]).is_some();
    let latest = data(steps, i).into_iter().find(|d| d.kind == Data::Picture).map(|d| format!("{{{}}}", d.var));
    let source_kind = data(steps, i).into_iter().find(|d| d.set.as_deref().unwrap_or(&d.var) == v).map(|d| d.kind);
    let st = &mut steps[i];
    let kind = ty(st).to_string();
    let drop_all = |st: &mut Value, keys: &[&str]| keys.iter().for_each(|k| put(st, k, None));
    let some = |v: &str| (!v.is_empty()).then(|| Value::from(v));
    match (kind.as_str(), id.rsplit('.').next().unwrap_or(id)) {
        // Jev answers questions, the other models write: a pick across converts the action (steps.js askSwitch)
        ("ai", "model") => {
            if v == "jev" && !decides {
                let ask = field(&st["instruction"]);
                let name = auto_name(&ask, 0);
                st["questions"] = json!([{"id": "q1", "kind": "yesno", "text": ask, "name": name}]);
                if st["input"].is_null() {
                    let message = field(&st["message"]);
                    let one = matches!(text::var_spans(&message)[..], [(0, end, _)] if end == message.len());
                    st["input"] = if one { message } else { "{selection}".into() }.into();
                }
                if st["sure"].is_null() {
                    st["sure"] = 80.into();
                }
            } else if v != "jev" {
                drop_all(st, &["questions", "pics", "quick"]);
            }
            st["model"] = v.into();
        }
        ("ai", "kind") => {
            put(st, id, Some(v.into()));
            if v != "find" {
                put(st, &id.replace(".kind", ".by"), None);
            }
        }
        ("ai", "sure") => st["sure"] = v.parse::<i64>().unwrap_or(80).into(),
        ("actions", "speed") => st["speed"] = v.parse::<f64>().map_or(json!(1), |n| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }),
        // (a fixed place starts as a space: empty is a place still to pick, which shows no text field)
        ("box" | "click", "place") => put(st, "where", Some(if v.is_empty() { " " } else { v }.into())),
        ("media", "action") => {
            st["action"] = v.into();
            if v == "volume" && st["amount"].is_null() {
                st["amount"] = 5.into();
            }
            if v != "output" {
                drop_all(st, &["device", "deviceName"]);
            }
        }
        ("media", "device") if v.is_empty() => drop_all(st, &["device", "deviceName"]),
        ("panel", "action") => {
            let (action, what) = v.split_once(':').unwrap_or((v, ""));
            st["action"] = action.into();
            put(st, "what", some(what).filter(|w| w != "newest"));
            for (k, shown) in [("words", v == "open:words"), ("text", v == "show")] {
                if !shown {
                    put(st, k, None);
                } else if st[k].is_null() {
                    st[k] = "".into();
                }
            }
        }
        ("system", "change") => {
            st["change"] = v.into();
            put(st, "amount", None); // a new change starts from its own default
        }
        ("savefile", "from") => {
            put(st, "from", some(v));
            put(st, "text", v.is_empty().then(|| "{selection}".into()));
        }
        ("rename", "action") => {
            if v.is_empty() {
                put(st, "action", None);
                st["files"] = "{files}".into();
            } else {
                drop_all(st, &["files", "how", "pattern", "start", "find", "replace", "regex", "names"]);
                st["action"] = v.into();
            }
        }
        ("rename", "how") => {
            put(st, "how", some(v));
            for (how, keys) in [("", &["pattern", "start"][..]), ("replace", &["find", "replace", "regex"]), ("ai", &["names"])] {
                if how != v {
                    drop_all(st, keys);
                }
            }
        }
        ("convert", "format") => {
            put(st, "format", some(v).filter(|f| f != "png"));
            if v == "png" {
                put(st, "quality", None);
            }
        }
        ("convert", "resize") => {
            put(st, "resize", some(v));
            for (size, key) in [("long", "px"), ("pct", "pct"), ("same", "like")] {
                if size != v {
                    put(st, key, None);
                }
            }
            if v == "same" && st["like"].is_null() {
                put(st, "like", latest.map(Value::from));
            }
        }
        ("transform", "what") => {
            put(st, "what", some(v));
            if v == "pattern" && st["pattern"].is_null() {
                st["pattern"] = "".into();
            }
        }
        ("note", "note") => {
            // (only a note picked before is in the list, with its title)
            if matches!(v, "" | "new") {
                drop_all(st, &["noteTitle"]);
            }
            put(st, "note", some(v));
        }
        ("if", "source") => {
            let Some(c) = cond_mut(st, id) else { return };
            let was = yes_no(c).map(String::from);
            c["source"] = v.into();
            for (own, key) in [("app", "apps"), ("site", "sites")] {
                if v != own {
                    put(c, key, None);
                }
            }
            if source_kind == Some(Data::YesNo) {
                c["test"] = "is".into();
                c["values"] = json!([was.unwrap_or("Yes".into())]);
                return;
            }
            if was.is_some() {
                put(c, "values", None);
            }
            let fit = tests(v);
            if !fit.iter().any(|t| c["test"] == t.0) {
                c["test"] = fit[0].0.into();
            }
            start_test(c);
        }
        ("if", "test") => {
            let Some(c) = cond_mut(st, id) else { return };
            if let Some(is) = v.strip_prefix("is:") {
                c["test"] = "is".into();
                c["values"] = json!([is]);
                put(c, "apps", None);
                put(c, "sites", None);
                return;
            }
            if yes_no(c).is_some() {
                put(c, "values", None);
            }
            c["test"] = v.into();
            if !needs_number(v) && text::has_vars(&field(&c["n"])) {
                put(c, "n", None);
            }
            start_test(c);
        }
        ("if", "days") => put(st, id, Some(v.split(',').collect::<Vec<_>>().into())),
        // the first of these is the one a missing field means
        ("screenshot" | "readtext" | "box" | "media" | "ask" | "savefile" | "note" | "ai", _) => put(st, id, some(v)),
        _ => put(st, id, Some(v.into())),
    }
}

// The condition a field's id is about
fn cond_mut<'a>(st: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    match id.rsplit_once('.') {
        Some((at, _)) => st.pointer_mut(&format!("/{}", at.replace('.', "/"))),
        None => Some(st),
    }
}

fn press(st: &mut Value, id: &str) -> After {
    let n = id.split('.').nth(1).and_then(|n| n.parse::<usize>().ok());
    match (ty(st), id) {
        ("keys", "keys.clear") => st["keys"] = "".into(),
        ("keys", _) => return After::Record { id: id.into() },
        ("run" | "window", _) => return After::Browse { id: id.into(), folder: false },
        ("if", "conds.add") => {
            if let (false, Some(o)) = (st["conds"].is_array(), st.as_object_mut()) {
                let first: Map<String, Value> = COND_KEYS.iter().filter_map(|k| o.remove(*k).map(|v| (k.to_string(), v))).collect();
                o.insert("match".into(), "all".into());
                o.insert("conds".into(), json!([first]));
            }
            if let Some(cs) = st["conds"].as_array_mut() {
                cs.push(json!({"source": "selection", "test": "contains", "values": []}));
            }
        }
        ("if", _) => {
            let (Some(cs), Some(n)) = (st["conds"].as_array_mut(), n) else { return After::Nothing };
            if n < cs.len() {
                cs.remove(n);
            }
            // one condition left is the plain If again
            if cs.len() < 2 {
                let last = cs.pop();
                put(st, "conds", None);
                put(st, "match", None);
                for (k, v) in last.as_ref().and_then(Value::as_object).into_iter().flatten() {
                    st[k.as_str()] = v.clone();
                }
            }
        }
        ("ai", "questions.add") => {
            let Some(qs) = st["questions"].as_array_mut() else { return After::Nothing };
            let last = qs.iter().filter_map(|q| field(&q["id"]).strip_prefix('q')?.parse::<u32>().ok()).max().unwrap_or(0);
            qs.push(json!({"id": format!("q{}", last + 1), "kind": "yesno", "text": "", "name": format!("Question {}", qs.len() + 1)}));
        }
        ("ai", _) => match (st["questions"].as_array_mut(), n) {
            (Some(qs), Some(n)) if n < qs.len() => drop(qs.remove(n)),
            _ => return After::Nothing,
        },
        _ => return After::Nothing,
    }
    After::Refill
}
