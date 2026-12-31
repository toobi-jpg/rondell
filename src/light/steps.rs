// The actions a pill is made of, for the light build's pill editor: what a user may add, each one's fields and what they
// change, the data it gives, what it still lacks, and the ready-made pills. The page's settings/steps.js says the same
// (STEPS, STEP_GROUPS, RECIPES); docs/steps.md has the fields. An action this file doesn't know keeps all it holds.
//
// `steps` is the list the action at `i` is in, all that runs before it first. For an action in a yes or no lane, that list
// is path_to(the pill's steps, its id): take it, change its last one, and put that back.
#[path = "steps/form.rs"]
mod form;

use std::{collections::HashSet, sync::OnceLock};

use serde_json::{json, Value};

pub use self::form::{fields, set, After, Change};
use crate::core::{
    engine::{
        generate::{self, Route},
        text::{self, field},
    },
    send_label,
};

pub struct Kind {
    pub ty: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub group: &'static str,
}

// type, title, icon, group (steps.js STEPS, STEP_GROUPS; pills.js AUTO_ICONS). "ai:…" is an Ask AI with one question of that
// kind. Record and replay has no recorder here, and Find files no file search: an old one shows its title, none can be added
const KINDS: [(&str, &str, &str, &str); 36] = [
    ("ai", "Ask AI", "sparks", "Ask"),
    ("ai:yesno", "Check", "check-circle", "Ask"),
    ("ai:sort", "Sort into", "label", "Ask"),
    ("ai:rate", "Rate", "star", "Ask"),
    ("ai:find", "Find on screen", "area-search", "Ask"),
    ("if", "If…", "git-fork", "Logic"),
    ("stop", "Stop", "square", "Logic"),
    ("set", "Set a value", "code-brackets", "Logic"),
    ("ask", "Input", "help-circle", "Logic"),
    ("screenshot", "Screenshot", "frame-simple", "Screen"),
    ("readtext", "Read text", "text-magnifying-glass", "Screen"),
    ("pickcolor", "Pick a color", "color-picker", "Screen"),
    ("box", "Render element", "square-dashed", "Screen"),
    ("transform", "Text", "type", "Text"),
    ("paste", "Paste text", "paste-clipboard", "Text"),
    ("copy", "Copy to clipboard", "copy", "Text"),
    ("notify", "Show a message", "bell", "Text"),
    ("readfile", "Read a file", "page", "Files"),
    ("append", "Append to file", "page-plus", "Files"),
    ("savefile", "Save as a file", "floppy-disk", "Files"),
    ("rename", "Rename files", "edit-pencil", "Files"),
    ("convert", "Convert images", "media-image", "Files"),
    ("open", "Open a website", "globe", "Open"),
    ("api", "API call", "data-transfer-both", "Open"),
    ("run", "Run a program", "app-window", "Open"),
    ("panel", "Chat panel", "layout-right", "Open"),
    ("note", "Note", "notes", "Open"),
    ("ring", "Open a ring", "color-wheel", "Open"),
    ("bookmarks", "Show bookmarks", "bookmark", "Open"),
    ("clipboard", "Clipboard history", "paste-clipboard", "Open"),
    ("click", "Click", "cursor-pointer", "Do"),
    ("window", "Window", "app-window", "Do"),
    ("system", "System", "computer", "Do"),
    ("media", "Control the music", "play", "Do"),
    ("keys", "Press keys", "key-command", "Do"),
    ("wait", "Wait", "clock", "Do"),
];

// What a user may add here, in menu order. `ty` goes to new_step as it is
pub fn kinds() -> Vec<Kind> {
    KINDS.iter().map(|&(ty, title, icon, group)| Kind { ty, title, icon, group }).collect()
}

fn ty(step: &Value) -> &str {
    step["type"].as_str().unwrap_or("")
}

pub fn title(step: &Value) -> String {
    match ty(step) {
        "files" => "Find files".into(),
        "actions" => "Record and replay".into(),
        t => KINDS.iter().find(|k| k.0 == t).map_or_else(|| t.to_string(), |k| k.1.trim_end_matches('…').to_string()),
    }
}

// The icon of an action's card: its kind's
pub fn icon(step: &Value) -> &'static str {
    match ty(step) {
        "files" => "page-search",
        "actions" => "square-cursor",
        t => KINDS.iter().find(|k| k.0 == t).map_or("help-circle", |k| k.2),
    }
}

// Whether its yesSteps and noSteps run (an If, an Input's Yes or no, an Ask AI with one yes or no question)
pub fn has_lanes(step: &Value) -> bool {
    match ty(step) {
        "ask" => step["mode"] == "yesno",
        _ => text::holds_lanes(step),
    }
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

const LANES: [&str; 2] = ["yesSteps", "noSteps"];

// Every action of a list, lanes included, in the editor's order
fn flat(steps: &[Value]) -> Vec<&Value> {
    let lanes = |s| LANES.iter().filter(move |_| has_lanes(s)).flat_map(move |k| flat(list(s, k)));
    steps.iter().flat_map(|s| std::iter::once(s).chain(lanes(s))).collect()
}

// The actions that run before the one with this id, then itself: those before it in its lane, the lane's owner (without its
// lanes, but with the names of the pill's Set a values: "sets") and those before that. Empty: there is no such action
pub fn path_to(steps: &[Value], id: &str) -> Vec<Value> {
    for (i, s) in steps.iter().enumerate() {
        if s["id"] == id {
            return steps[..=i].to_vec();
        }
        for lane in LANES.iter().filter(|_| has_lanes(s)) {
            let inner = path_to(list(s, lane), id);
            if !inner.is_empty() {
                let mut owner = s.clone();
                LANES.iter().for_each(|k| drop(owner.as_object_mut().and_then(|o| o.remove(*k))));
                owner["sets"] = flat(steps).into_iter().filter(|s| ty(s) == "set").map(|s| s["name"].clone()).collect();
                return steps[..i].iter().cloned().chain([owner]).chain(inner).collect();
            }
        }
    }
    Vec::new()
}

// An id no action of these has, lanes included (store.rs step_ids): give the whole pill's, as a repeated id would be changed
pub fn free_id(steps: &[Value]) -> String {
    fn ids(steps: &[Value], out: &mut Vec<String>) {
        for s in steps {
            out.push(field(&s["id"]));
            LANES.iter().for_each(|k| ids(list(s, k), out));
        }
    }
    let mut taken = Vec::new();
    ids(steps, &mut taken);
    (1..).map(|n| format!("s{n}")).find(|id| !taken.contains(id)).unwrap_or_default()
}

// The first model that writes, as steps.js firstModelId: none of them does: "", so the action asks for one; no models yet:
// the preset the first key makes
fn first_model(settings: &Value) -> String {
    let models = list(settings, "models");
    let writes = |m: &&Value| route(m) == Route::Chat;
    if models.is_empty() {
        "fast".into()
    } else {
        models.iter().find(writes).map_or(String::new(), |m| field(&m["id"]))
    }
}

fn route(model: &Value) -> Route {
    generate::makes(&field(&model["provider"]), &field(&model["model"])).route
}

fn model<'a>(settings: &'a Value, id: &Value) -> Option<&'a Value> {
    list(settings, "models").iter().find(|m| m["id"] == *id)
}

// A new action after steps_before (the path to it). Its id is free among those: set free_id(the whole pill) when more follow
pub fn new_step(ty: &str, steps_before: &[Value], settings: &Value) -> Value {
    let mut st = match ty {
        "ai" => json!({"type": "ai", "panel": true, "model": first_model(settings), "web": true, "instruction": "", "message": "{selection}"}),
        "ai:yesno" | "ai:sort" | "ai:rate" | "ai:find" => {
            let q = json!({"id": "q1", "kind": &ty[3..], "text": "", "name": "Question 1"});
            let mut st = json!({"type": "ai", "model": "jev", "input": "{selection}", "questions": [q]});
            if ty == "ai:yesno" {
                st["sure"] = 80.into();
            }
            st
        }
        "click" => json!({"type": ty, "where": "", "part": "centre", "button": "left", "dx": "0", "dy": "0"}),
        "box" => json!({"type": ty, "where": ""}),
        "paste" | "copy" => json!({"type": ty, "text": "{result}"}),
        "notify" => json!({"type": ty, "text": "Done"}),
        "media" => json!({"type": ty, "action": "playpause"}),
        "open" => json!({"type": ty, "url": "https://"}),
        "api" => json!({"type": ty, "method": "GET", "url": "https://", "headers": "", "body": "", "fields": []}),
        "run" => json!({"type": ty, "command": "", "args": ""}),
        "keys" => json!({"type": ty, "keys": ""}),
        "ring" => json!({"type": ty, "ring": ""}),
        "bookmarks" => json!({"type": ty, "browser": "", "folder": "bar"}),
        "clipboard" => json!({"type": ty, "show": "panel"}),
        "wait" => json!({"type": ty, "ms": 500}),
        "if" => json!({"type": ty, "source": "selection", "test": "contains", "values": []}),
        "ask" => json!({"type": ty, "options": []}),
        "set" => json!({"type": ty, "name": "", "value": ""}),
        "transform" => json!({"type": ty, "op": "", "text": "{selection}"}),
        "readfile" => json!({"type": ty, "file": ""}),
        "panel" => json!({"type": ty, "action": "open"}),
        "window" => json!({"type": ty, "action": "focus", "target": "app", "app": ""}),
        "system" => json!({"type": ty, "action": "awake", "awake": "on"}),
        "append" => json!({"type": ty, "file": "Notes.md", "text": "{selection}", "stamp": true}),
        "savefile" => json!({"type": ty, "text": "{selection}", "name": "Note.txt"}),
        "rename" | "convert" => json!({"type": ty, "files": "{files}"}),
        _ => json!({"type": ty}),
    };
    st["id"] = free_id(steps_before).into();
    fill(&mut st, steps_before);
    st
}

// Its main text is the nearest whole text before it (editor.js fillText), and a Render element's or a Click's place the
// nearest Find on screen's
fn fill(st: &mut Value, before: &[Value]) {
    let decides = text::questions(st).is_some();
    let nearest = |fits: &dyn Fn(&Value, &Give) -> bool| {
        before.iter().rev().find_map(|s| gives(s).into_iter().find(|g| fits(s, g)).map(|g| (field(&s["id"]), g, setter(s))))
    };
    let whole = |s: &Value, g: &Give| g.kind == Data::Text && !g.part && ty(s) != "window";
    let key = match ty(st) {
        "ai" if decides => "input",
        "ai" => "message",
        "transform" | "append" | "savefile" => "text",
        "note" => "what",
        "if" => {
            if let Some((id, g, set)) = nearest(&|s, g| whole(s, g) || (g.kind == Data::YesNo && text::questions(s).is_some())) {
                st["source"] = set.unwrap_or(format!("{id}.{}", g.key)).into();
                if g.kind == Data::YesNo {
                    st["test"] = "is".into();
                    st["values"] = json!(["Yes"]);
                }
            }
            return;
        }
        "box" | "click" => {
            if let Some((id, g, _)) = nearest(&|_, g| g.kind == Data::Spot && !g.key.eq("area")) {
                st["where"] = format!("{{{id}.{}}}", g.key).into();
            }
            return;
        }
        _ => return,
    };
    if let Some((id, g, _)) = nearest(&|s, g| whole(s, g) || (decides && g.kind == Data::Picture)) {
        st[key] = format!("{{{id}.{}}}", g.key).into();
    }
}

// The id of a Set a value, by which an If names its value
fn setter(step: &Value) -> Option<String> {
    (ty(step) == "set").then(|| text::set_name(&field(&step["name"])).ok()).flatten()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Data {
    Text,
    Number,
    Percent,
    YesNo,
    Picture,
    Spot,
}

// A value a later action can read, {id.key}, with its one name (steps.js GIVES)
struct Give {
    key: String,
    name: String,
    kind: Data,
    part: bool, // a part of the one before it: never filled in by itself
}

fn gives(st: &Value) -> Vec<Give> {
    let give = |key: &str, name: &str, kind| Give { key: key.into(), name: name.into(), kind, part: false };
    let part = |key: &str, name: &str, kind| Give { part: true, ..give(key, name, kind) };
    let action = field(&st["action"]);
    match ty(st) {
        "ai" => match text::questions(st) {
            Some(qs) => qs.iter().enumerate().flat_map(|(i, q)| question_gives(q, i)).collect(),
            None => vec![give("answer", "AI answer", Data::Text)],
        },
        "screenshot" => vec![
            give("picture", "Screenshot", Data::Picture),
            give("area", "Screenshot · Area", Data::Spot),
            part("screen", "Screenshot · Screen", Data::Number),
        ],
        "transform" => vec![give("text", "Changed text", Data::Text)],
        "readfile" => vec![give("text", "File text", Data::Text)],
        "readtext" => vec![give("text", "Screen text", Data::Text)],
        "pickcolor" => vec![give("hex", "Color", Data::Text), part("rgb", "Color · RGB", Data::Text), part("hsl", "Color · HSL", Data::Text)],
        "ask" if st["mode"] == "type" => vec![give("text", "Your text", Data::Text), part("number", "Your text · Number", Data::Number)],
        "ask" => vec![give("choice", "Your choice", Data::Text)],
        "set" => {
            let name = field(&st["name"]);
            let ok = text::set_name(&name).is_ok();
            vec![give("value", if ok { name.trim() } else { "Value" }, Data::Text)]
        }
        "media" => {
            let mut out = Vec::new();
            if matches!(action.as_str(), "volup" | "voldown" | "mute" | "volume") {
                out.push(give("level", "Volume", Data::Percent));
            }
            match action.as_str() {
                "mute" => out.push(give("muted", "Sound muted", Data::YesNo)),
                "mic" => out.push(give("muted", "Mic muted", Data::YesNo)),
                _ => {}
            }
            out
        }
        "system" => match action.as_str() {
            "wireless" => Vec::new(),
            "theme" => vec![give("theme", "Theme", Data::Text)],
            "brightness" => vec![give("brightness", "Brightness", Data::Percent)],
            _ => vec![give("awake", "Awake", Data::YesNo)],
        },
        "savefile" => vec![give("path", "Saved file", Data::Text)],
        "rename" => vec![give("names", "New names", Data::Text)],
        "convert" if one_picture(&field(&st["files"])) => vec![give("picture", "Converted picture", Data::Picture)],
        "convert" => vec![give("paths", "Converted files", Data::Text)],
        "window" => vec![give("window", "Window", Data::Text), part("app", "Window · App", Data::Text), part("title", "Window · Title", Data::Text)],
        "api" => {
            let paths: Vec<String> = list(st, "fields").iter().map(field).collect();
            let values = text::api_keys(&paths).into_iter().zip(&paths).map(|(k, p)| give(&k, p, Data::Text));
            [give("status", "Status", Data::Number), give("text", "Reply", Data::Text)].into_iter().chain(values).collect()
        }
        _ => Vec::new(),
    }
}

// An Ask AI question's (steps.js askGives); one from before Ask AI (id "") gives the old keys
fn question_gives(q: &Value, i: usize) -> Vec<Give> {
    let (id, name) = (field(&q["id"]), question_name(q, i));
    let find = q["kind"] == "find";
    let key = |own: &str, old: &str| if id.is_empty() { old.to_string() } else { format!("{id}{own}") };
    let value = match q["kind"].as_str() {
        Some("find") => Data::Spot,
        Some("sort" | "rate") => Data::Text,
        _ => Data::YesNo,
    };
    let mut out = vec![Give { key: key("", if find { "spot" } else { "decision" }), name: name.clone(), kind: value, part: false }];
    if find {
        out.push(Give { key: key("_found", "found"), name: format!("{name} · Found"), kind: Data::YesNo, part: true });
    }
    out.push(Give { key: key("_confidence", "confidence"), name: format!("{name} · Confidence"), kind: Data::Percent, part: true });
    out
}

fn question_name(q: &Value, i: usize) -> String {
    // (one the page took from a wording with a value in it is no name to show)
    let own = |n: &String| !n.is_empty() && (q["named"] == true || !n.contains('{'));
    Some(field(&q["name"])).filter(own).unwrap_or_else(|| auto_name(&field(&q["text"]), i))
}

// A question's name from its wording: its first three words (state.js qAutoName)
fn auto_name(text: &str, i: usize) -> String {
    let text = friendly(text);
    let words: Vec<&str> = text.split_whitespace().take(3).collect();
    let s = words.join(" ");
    let mut c = s.trim_end_matches(|c: char| c.is_ascii_punctuation()).chars();
    c.next().map_or_else(|| format!("Question {}", i + 1), |f| f.to_uppercase().chain(c).collect())
}

fn one_picture(files: &str) -> bool {
    let t = files.trim();
    t == "{picture}" || reference(t).is_some_and(|(_, k)| k == "picture")
}

// The one {sN.key} a text is, as (sN, key)
fn reference(t: &str) -> Option<(&str, &str)> {
    let t = t.trim();
    match text::var_spans(t)[..] {
        [(0, end, name)] if end == t.len() => name.split_once('.').filter(|(id, _)| text::is_step_id(id)),
        _ => None,
    }
}

// The built-in values: name, its plain name, and how a sentence says it (base.js VARS)
const OWN: [(&str, &str, &str); 9] = [
    ("selection", "Selected text", "the selected text"),
    ("prompt", "What I type", "what you type"),
    ("clipboard", "Clipboard", "the clipboard"),
    ("files", "Selected files", "the selected files"),
    ("link", "Link", "the link"),
    ("date", "Today's date", "today's date"),
    ("time", "Time", "the time"),
    ("app", "App in front", "the app in front"),
    ("uuid", "Unique ID", "a unique ID"),
];

// A value an action can read: its name, what a template names it by ("s1.answer", "selection"), its kind, the name of the
// Set a value it comes from, and whether Insert offers it (else a text may name it, and shows its name)
struct Datum {
    name: String,
    var: String,
    kind: Data,
    set: Option<String>,
    offered: bool,
}

// Values a text can name that no list offers: the newest of a kind, from before the actions had ids
const LATEST: [(&str, &str); 6] = [
    ("result", "Latest result"),
    ("picture", "Latest screenshot"),
    ("box", "Latest found place"),
    ("decision", "Latest answer"),
    ("confidence", "Latest confidence"),
    ("scroll", "Scroll"),
];
// What a Rename's pattern has of its own
const PATTERN: [(&str, &str); 3] = [("name", "Old name"), ("n", "Number"), ("ext", "Extension")];

// The nearest action's values first, then the built-in ones, then those that aren't offered. Two actions with the same name
// are told apart by a number, and no two values have one name: a name stands for its value in a text (show, unshow)
fn values(steps: &[Value], i: usize) -> Vec<Datum> {
    let before = &steps[..i.min(steps.len())];
    let (all, ran) = (flat(steps), flat(before));
    let own_name = |s: &Value| gives(s).first().map(|g| g.name.clone());
    let number = |s: &Value| {
        let same: Vec<&&Value> = all.iter().filter(|o| own_name(o).is_some() && own_name(o) == own_name(s)).collect();
        same.iter().position(|o| o["id"] == s["id"]).filter(|_| same.len() > 1).map_or(String::new(), |n| format!(" {}", n + 1))
    };
    let fixed = |list: &[(&str, &str)], offered| {
        list.iter().map(|(v, name)| Datum { name: name.to_string(), var: v.to_string(), kind: Data::Text, set: None, offered }).collect::<Vec<_>>()
    };
    let of = |s: &Value, offered| {
        let (id, no) = (field(&s["id"]), number(s));
        let datum = |g: Give| Datum { name: format!("{}{no}", g.name), var: format!("{id}.{}", g.key), kind: g.kind, set: setter(s), offered };
        let list = if offered { gives(s) } else { gives(s).into_iter().chain(also_gives(s)).collect() };
        list.into_iter().filter(|_| text::is_step_id(&id)).map(datum).collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    if steps.get(i).is_some_and(|s| ty(s) == "rename" && field(&s["how"]).is_empty()) {
        out.extend(fixed(&PATTERN, true));
    }
    before.iter().rev().for_each(|s| out.extend(of(s, true)));
    out.extend(fixed(&OWN.map(|o| (o.0, o.1)), true));
    ran.iter().for_each(|s| out.extend(of(s, false)));
    // a Set a value by its id: in a lane one of the other lane or a later one too, as it may be kept from the last run
    let kept = all.iter().flat_map(|s| s["sets"].as_array().cloned().unwrap_or_default());
    for name in all.iter().filter(|s| ty(s) == "set").map(|s| s["name"].clone()).chain(kept).map(|n| field(&n)) {
        if let Ok(id) = text::set_name(&name) {
            out.push(Datum { name, var: id, kind: Data::Text, set: None, offered: false });
        }
    }
    out.extend(fixed(&LATEST, false));
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert(d.var.clone()));
    for d in &mut out {
        d.name = d.name.replace(['‹', '›', '{', '}'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
        if d.name.is_empty() {
            d.name = "Value".into();
        }
    }
    apart(&mut out, "");
    out
}

// Gives each value a name of its own, and none that `raw` already has in ‹ ›: there it is the user's own words
fn apart(list: &mut [Datum], raw: &str) {
    let own: HashSet<String> = list.iter().map(|d| d.name.clone()).collect();
    let words = |n: &str| raw.contains(&format!("‹{n}›"));
    let mut used = HashSet::new();
    for d in list {
        if words(&d.name) || used.contains(&d.name) {
            let next = (2..).map(|n| format!("{} {n}", d.name)).find(|n| !own.contains(n) && !used.contains(n) && !words(n));
            d.name = next.unwrap_or_default();
        }
        used.insert(d.name.clone());
    }
}

// What gives() leaves out but a text may name: the parts of a place, the keys from before it, what a model made
fn also_gives(st: &Value) -> Vec<Give> {
    let give = |key: String, name: String| Give { key, name, kind: Data::Text, part: true };
    let sides = |keys: &[(&str, &str)], at: &str, name: &str| keys.iter().map(|(k, l)| give(format!("{at}{k}"), format!("{name} · {l}"))).collect::<Vec<_>>();
    const PLACE: [(&str, &str); 4] = [("x", "Left"), ("y", "Top"), ("width", "Width"), ("height", "Height")];
    const PARTS: [(&str, &str); 8] = [
        ("cx", "Centre X"),
        ("cy", "Centre Y"),
        ("left", "Left"),
        ("top", "Top"),
        ("right", "Right"),
        ("bottom", "Bottom"),
        ("width", "Width"),
        ("height", "Height"),
    ];
    let mut out: Vec<Give> = gives(st).iter().filter(|g| g.kind == Data::Spot).flat_map(|g| sides(&PARTS, &format!("{}_", g.key), &g.name)).collect();
    if ty(st) == "screenshot" {
        out.extend(sides(&PLACE, "", "Screenshot"));
    } else if text::spot_key(st).is_some_and(|k| k == "spot") {
        out.extend(sides(&PLACE, "", "Found place"));
        out.extend(sides(&PARTS[2..6], "", "Found place in the picture"));
    } else if ty(st) == "ai" && text::questions(st).is_none() {
        out.extend([give("picture".into(), "Generated picture".into()), give("file".into(), "Generated file".into())]);
    }
    out
}

fn data(steps: &[Value], i: usize) -> Vec<Datum> {
    values(steps, i).into_iter().filter(|d| d.offered).collect()
}

// A template as the form shows it: each value it names as ‹its name›. names: values(), apart from what the text says itself.
// Any other {name} stays
fn show(raw: &str, names: &[Datum]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (from, to, var) in text::var_spans(raw) {
        if let Some(d) = names.iter().find(|d| d.var == var) {
            out += &raw[at..from];
            out += &format!("‹{}›", d.name);
            at = to;
        }
    }
    out + &raw[at..]
}

// The template of a shown text: show's opposite, with the same names. Any other ‹word› stays (no name has a ‹ or › in it)
fn unshow(shown: &str, names: &[Datum]) -> String {
    let mut out = String::new();
    let mut rest = shown;
    while let Some(n) = rest.find('‹') {
        out += &rest[..n];
        let word = &rest[n + '‹'.len_utf8()..];
        match word.split_once('›').and_then(|(name, after)| names.iter().find(|d| d.name == name).map(|d| (d, after))) {
            Some((d, after)) => {
                out += &format!("{{{}}}", d.var);
                rest = after;
            }
            None => {
                out.push('‹');
                rest = word;
            }
        }
    }
    out + rest
}

// What the action at i can take, in the order of Form's data-names and Change::Insert
pub fn data_before(steps: &[Value], i: usize) -> Vec<(String, String)> {
    data(steps, i).into_iter().map(|d| (d.name, format!("{{{}}}", d.var))).collect()
}

// A value's name in a sentence, for a card that doesn't know the other actions
fn plain(name: &str) -> String {
    let own = OWN.iter().find(|o| o.0 == name).map(|o| o.2);
    let said = own.unwrap_or_else(|| match name.split_once('.').map_or(name, |(_, key)| key) {
        "answer" | "result" => "the AI answer",
        "decision" => "the answer",
        k if name.contains('.') && k.strip_prefix('q').is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) => "the answer",
        "choice" => "your choice",
        "picture" => "the picture",
        "text" => "the text",
        "hex" => "the color",
        "path" => "the saved file",
        "scroll" => "the scroll",
        "muted" => "muted",
        _ if name.contains('.') => "an earlier value",
        _ => "",
    });
    // (a Set a value's id)
    if said.is_empty() {
        name.replace('_', " ")
    } else {
        said.into()
    }
}

// A text with its {names} said in plain words
fn friendly(s: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (from, to, name) in text::var_spans(s) {
        out += &s[at..from];
        out += &plain(name);
        at = to;
    }
    out + &s[at..]
}

fn cut(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        one.chars().take(n - 1).collect::<String>().trim_end().to_string() + "…"
    } else {
        one
    }
}

fn quoted(s: &str, n: usize) -> String {
    if s.trim().is_empty() {
        String::new()
    } else {
        format!("“{}”", cut(&friendly(s), n))
    }
}

fn label<'a>(list: &[(&str, &'a str)], value: &str) -> &'a str {
    list.iter().find(|o| o.0 == value).map_or("", |o| o.1)
}

fn or<'a>(s: &'a str, default: &'a str) -> &'a str {
    if s.trim().is_empty() {
        default
    } else {
        s
    }
}

// The short setting on an action's card (STEPS[…].short), "" for none
pub fn summary(step: &Value, settings: &Value) -> String {
    let s = |k: &str| field(&step[k]);
    let file = |k: &str| cut(friendly(&s(k)).rsplit(['\\', '/']).next().unwrap_or(""), 30);
    let address = || {
        let u = friendly(&s("url"));
        let u = u.trim().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
        cut(u, 40)
    };
    match ty(step) {
        "ai" => match text::questions(step) {
            Some(qs) if qs.len() == 1 => question_name(&qs[0], 0),
            Some(qs) if qs.is_empty() => String::new(),
            Some(qs) => format!("{} questions", qs.len()),
            None => {
                let name = model(settings, &step["model"]).map(|m| field(&m["name"])).unwrap_or_default();
                match (name.is_empty(), step["panel"] == true) {
                    (true, true) => "Chat panel".into(),
                    (false, true) => format!("{name} · Chat panel"),
                    _ => name,
                }
            }
        },
        "screenshot" => label(&form::SHOT_AREAS, &s("capture")).into(),
        "readtext" => label(&form::READ_FROM, &s("picture")).into(),
        "click" => {
            let button = s("button");
            let part = label(&form::CLICK_PARTS, or(&s("part"), "centre"));
            if button.is_empty() || button == "left" {
                part.into()
            } else {
                format!("{} · {part}", label(&form::CLICK_BUTTONS, &button))
            }
        }
        "paste" | "copy" => match (s("text").trim(), reference(&s("text"))) {
            ("" | "{result}", _) | (_, Some((_, "answer"))) => String::new(),
            (t, _) => quoted(t, 30),
        },
        "notify" => quoted(&s("text"), 30),
        "media" => match s("action").as_str() {
            "output" if !s("device").is_empty() => format!("Sound to {}", cut(or(&s("deviceName"), "an output"), 30)),
            "volume" => format!("Volume by {}", friendly(or(&s("amount"), "5"))),
            a => label(&form::MEDIA, a).into(),
        },
        "open" => address(),
        "api" => match s("method").as_str() {
            "" | "GET" => address(),
            m => format!("{m} {}", address()).trim_end().to_string(),
        },
        "run" => cut(s("command").rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".exe"), 40),
        "keys" => send_label(&s("keys")),
        "files" => quoted(&s("query"), 30),
        "ring" => {
            list(settings, "rings").iter().find(|r| r["id"] == step["ring"]).map_or(String::new(), |r| or(&field(&r["name"]), "Untitled ring").to_string())
        }
        "bookmarks" => form::folder_name(&s("folder")),
        "actions" => match list(step, "actions").len() {
            0 => String::new(),
            n => format!("{n} recorded"),
        },
        "wait" => step["ms"].as_f64().map_or_else(|| friendly(&s("ms")), |ms| format!("{} s", form::number(ms / 1000.0))),
        "if" => {
            let (_, conds) = text::conditions(step);
            let first = conds.first().map_or(String::new(), |c| form::cond_text(c));
            if conds.len() > 1 {
                format!("{first} +{}", conds.len() - 1)
            } else {
                first
            }
        }
        "ask" => match s("mode").as_str() {
            "yesno" => "Yes or no".into(),
            "type" => Some(quoted(&s("question"), 40)).filter(|q| !q.is_empty()).unwrap_or("Type it".into()),
            _ => quoted(&form::lines(&step["options"]).replace('\n', ", "), 40),
        },
        "set" => s("name"),
        "transform" => label(&form::TEXT_OPS, &s("op")).into(),
        "readfile" | "append" => file("file"),
        "panel" => match form::panel_do(step).as_str() {
            "open:history" => "History".into(),
            "open:words" => quoted(or(&s("words"), "{selection}"), 30),
            "toggle" => "Open or close".into(),
            "close" => "Close".into(),
            "show" => "Show text".into(),
            _ => "Last answer".into(),
        },
        "window" => {
            let what = match s("action").as_str() {
                "move" => label(&form::PLACES, or(&s("place"), "left-half")),
                a => label(&form::WINDOW_DO, or(a, "focus")),
            };
            let which = if form::in_front(step) {
                "In front".into()
            } else {
                cut(s("app").trim().rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".exe"), 30)
            };
            if which.is_empty() {
                what.into()
            } else {
                format!("{what} · {which}")
            }
        }
        "system" => match s("action").as_str() {
            "theme" => label(&form::THEMES, or(&s("theme"), "switch")).into(),
            "brightness" => {
                let to = matches!(s("change").as_str(), "" | "to");
                let n = friendly(or(&s("amount"), if to { "70" } else { "10" }));
                format!("Brightness {} {n}", label(&form::CHANGES, or(&s("change"), "to")).to_lowercase().trim_start_matches("set "))
            }
            "wireless" => format!("{} {}", label(&form::RADIOS, or(&s("radio"), "wifi")), label(&form::TURNS, or(&s("turn"), "toggle")).to_lowercase()),
            _ => match s("awake").as_str() {
                "off" => "Stop keeping awake".into(),
                "for" => format!("Keep awake for {} min", friendly(or(&s("minutes"), "30"))),
                _ => "Keep awake".into(),
            },
        },
        "savefile" => cut(&friendly(or(&s("name"), "Note.txt")), 30),
        "rename" => match (s("action").as_str(), s("how").as_str()) {
            ("undo", _) => "Undo".into(),
            (_, "ai") => "AI names".into(),
            (_, "replace") => quoted(&s("find"), 20),
            _ => {
                let said = PATTERN.iter().fold(or(&s("pattern"), "{name}").to_string(), |t, (v, name)| t.replace(&format!("{{{v}}}"), &name.to_lowercase()));
                cut(&friendly(&said), 30)
            }
        },
        "convert" => match one_picture(&s("files")) {
            true => label(&form::SIZES, &s("resize")).into(),
            false => or(&s("format"), "png").to_uppercase(),
        },
        "note" => match s("do").as_str() {
            "open" => "Open".into(),
            "close" => "Close".into(),
            _ => format!("Add {}", friendly(or(&s("what"), "{selection}"))).chars().take(40).collect(),
        },
        _ => String::new(),
    }
}

// What an action still lacks or can't use: the field it is about ("" for the action itself) and why, in plain words
// (editor.js problemsOf, agent.js lacks). before: every action that runs first, lanes too
fn lacks(path: &[Value], before: &[&Value], settings: &Value) -> Vec<(String, String)> {
    let Some((st, earlier)) = path.split_last() else { return Vec::new() };
    let s = |k: &str| field(&st[k]);
    let empty = |k: &str| s(k).trim().is_empty();
    let mut out: Vec<(String, String)> = Vec::new();
    let mut need = |bad: bool, msg: &str, at: &str| {
        if bad && !out.iter().any(|(_, m)| m == msg) {
            out.push((at.to_string(), msg.to_string()));
        }
    };
    let no_url = || matches!(s("url").trim().to_lowercase().as_str(), "" | "http://" | "https://");
    let spot_before = || earlier.iter().any(|e| text::spot_key(e).is_some());
    match ty(st) {
        "files" => need(true, "This version has no file search", ""),
        "actions" => need(list(st, "actions").is_empty(), "Nothing recorded yet", "actions"),
        "run" => need(empty("command"), "No program chosen", "command"),
        "keys" => need(empty("keys"), "No keys yet", "keys"),
        "open" => need(no_url(), "No web address", "url"),
        "api" => need(no_url(), "No web address", "url"),
        "ring" if empty("ring") => need(true, "No ring chosen", "ring"),
        "ring" => need(!list(settings, "rings").iter().any(|r| r["id"] == st["ring"]), "Its ring is gone: pick another", "ring"),
        "window" => need(st["target"] == "app" && empty("app"), "No app chosen", "app"),
        "ask" => need(empty("mode") && form::lines(&st["options"]).trim().is_empty(), "No choices", "options"),
        "readfile" | "append" => need(empty("file"), "No file chosen", "file"),
        "savefile" => need(!st["name"].is_null() && empty("name"), "No file name", "name"),
        "rename" => need(st["action"] != "undo" && st["how"] == "replace" && s("find").is_empty(), "Nothing to find", "find"),
        "set" if empty("name") => need(true, "No name", "name"),
        "set" => need(text::set_name(&s("name")).is_err(), "Use a letter or a digit in the name", "name"),
        "transform" => {
            need(empty("op"), "No change chosen", "op");
            need(st["op"] == "replace" && s("find").is_empty(), "Nothing to find", "find");
            need(st["op"] == "extract" && st["what"] == "pattern" && empty("pattern"), "No pattern", "pattern");
        }
        "box" | "click" => {
            let place = s("where");
            // an old Render element without a place still draws as it did
            let old = ty(st) == "box" && st["where"].is_null() && !(st["value"].is_null() && st["x"].is_null());
            if place.trim().is_empty() && !old {
                need(true, if spot_before() { "Pick a place" } else { "Needs Find on screen first" }, "where");
            }
            need(!place.trim().is_empty() && !text::has_vars(&place) && crate::pure::parse_spot(&place).is_none(), "Not a place on the screen", "where");
        }
        "convert" => {
            let picture = earlier.iter().any(|e| gives(e).iter().any(|g| g.kind == Data::Picture));
            need(st["resize"] == "same" && !picture, "Needs a Screenshot first", "like");
        }
        "ai" => match text::questions(st) {
            Some(qs) => {
                need(st["model"] != "jev", "Pick a model that can answer questions", "model");
                need(qs.is_empty(), "Add a question", "questions.add");
                let looks = s("input");
                let picture = one_picture(&looks);
                for (i, q) in qs.iter().enumerate() {
                    let (at, name) = (|k: &str| format!("questions.{i}.{k}"), question_name(q, i));
                    let none = |k: &str| form::lines(&q[k]).trim().is_empty();
                    match q["kind"].as_str() {
                        Some("find") => need(!picture, "Find needs a picture to look at", "input"),
                        _ => need(field(&q["text"]).trim().is_empty(), &format!("Type {name}"), &at("text")),
                    }
                    need(q["kind"] == "sort" && none("choices"), &format!("Add choices to {name}"), &at("choices"));
                    need(q["kind"] == "rate" && none("levels"), &format!("Add levels to {name}"), &at("levels"));
                }
            }
            None => {
                let found = model(settings, &st["model"]);
                let kind = found.map(route);
                match (found, &kind) {
                    (_, Some(Route::Refused(why))) => need(true, why, "model"),
                    (None, _) if empty("model") || list(settings, "models").is_empty() => need(true, "No model chosen", "model"),
                    (None, _) => need(true, "Its model is gone: pick another", "model"),
                    _ => {}
                }
                let message = s("message");
                let only_data = matches!(text::var_spans(or(&message, "{selection}").trim())[..], [(0, end, name)] if end == or(&message, "{selection}").trim().len() && name != "prompt");
                need(kind == Some(Route::Chat) && st["panel"] != true && empty("instruction") && only_data, "No instruction", "instruction");
            }
        },
        "if" => form::conds(st).iter().for_each(|(at, c)| {
            let (key, msg) = form::cond_lacks(c);
            need(!msg.is_empty(), msg, &format!("{at}{key}"));
        }),
        t => need(!KINDS.iter().any(|k| k.0 == t), "This version doesn't know this action", ""),
    }
    for (key, name) in reads(st) {
        let msg = match name.split_once('.') {
            None if name == "result" => {
                let gives_text = |e: &&&Value| {
                    matches!(ty(e), "transform" | "readfile" | "readtext" | "pickcolor" | "convert")
                        || (ty(e) == "ask" && e["mode"] != "yesno")
                        || (ty(e) == "ai" && text::questions(e).is_none())
                };
                (!before.iter().any(|e| gives_text(&e))).then(|| "Needs text from an earlier action".to_string())
            }
            // (one in a lane that didn't run reads as empty, which Pull out's two lanes count on)
            Some((id, sub)) if text::is_step_id(id) => match before.iter().find(|e| e["id"] == id) {
                Some(e) if gives_key(e, sub) => None,
                Some(e) => Some(format!("{} doesn't give that value", title(e))),
                None => Some("It uses a value that no earlier action gives".to_string()),
            },
            _ => None,
        };
        need(msg.is_some(), msg.as_deref().unwrap_or(""), &key);
    }
    out
}

// Whether an action gives the field, the parts of a place and the keys only saved pills name (STEPS[…].old) included
fn gives_key(st: &Value, key: &str) -> bool {
    const PARTS: [&str; 8] = ["cx", "cy", "left", "top", "right", "bottom", "width", "height"];
    let own = gives(st).iter().any(|g| g.key == key || (g.kind == Data::Spot && PARTS.iter().any(|p| key == format!("{}_{p}", g.key))));
    let old = (ty(st) == "screenshot" || text::spot_key(st).is_some()) && (PARTS.contains(&key) || matches!(key, "x" | "y"));
    let made = ty(st) == "ai" && matches!(key, "picture" | "file");
    own || old || made
}

// The values an action's templates name: (field, name). An empty text that stands for the result names it
fn reads(st: &Value) -> Vec<(String, String)> {
    const NOT_TEXT: [&str; 14] = ["type", "id", "model", "mode", "command", "keys", "test", "op", "target", "app", "name", "do", "note", "noteTitle"];
    let mut out = Vec::new();
    let mut read = |key: &str, t: &str| out.extend(text::var_spans(t).into_iter().map(|(_, _, n)| (key.to_string(), n.to_string())));
    let empty_is_result = match ty(st) {
        "paste" | "copy" => "text",
        "panel" if st["action"] == "show" => "text",
        "rename" if st["how"] == "ai" => "names",
        _ => "",
    };
    for (k, v) in st.as_object().into_iter().flatten().filter(|(k, _)| !NOT_TEXT.contains(&k.as_str())) {
        match v {
            Value::String(t) if k == "source" && ty(st) == "if" => read(k, &format!("{{{}}}", t.trim_matches(['{', '}']))),
            Value::String(t) => read(k, t),
            Value::Array(a) if k == "options" || k == "input" => a.iter().for_each(|t| read(k, &field(t))),
            Value::Array(a) if k == "questions" => a.iter().enumerate().for_each(|(i, q)| read(&format!("questions.{i}.text"), &field(&q["text"]))),
            Value::Array(a) if k == "conds" => {
                a.iter().enumerate().for_each(|(i, c)| read(&format!("conds.{i}.source"), &format!("{{{}}}", field(&c["source"]).trim_matches(['{', '}']))))
            }
            _ => {}
        }
    }
    if !empty_is_result.is_empty() && field(&st[empty_is_result]).trim().is_empty() {
        read(empty_is_result, "{result}");
    }
    out
}

// What keeps the pill from working, in plain words
pub fn problems(pill: &Value, settings: &Value) -> Vec<String> {
    let steps = list(pill, "steps");
    if steps.is_empty() {
        return vec!["It has no actions yet".into()];
    }
    let all = flat(steps);
    let mut out = Vec::new();
    for (n, st) in all.iter().enumerate() {
        // (an action without an id is only in a pill made by hand: nothing before it is known)
        let mut path = path_to(steps, st["id"].as_str().unwrap_or("-"));
        if path.is_empty() {
            path.push((*st).clone());
        }
        for (_, msg) in lacks(&path, &all[..n], settings) {
            let line = format!("{}: {msg}", title(st));
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    out
}

struct Ready {
    name: String,
    pill: Value,
    typed: Value, // the pill for a ring that opens with nothing selected, where it differs: it asks for the text
}

// ready_made.json: steps.js RECIPES as the page builds them (without Find files, the ring and the recorder), then a few pills
// of the stock rings
fn ready() -> &'static [Ready] {
    static READY: OnceLock<Vec<Ready>> = OnceLock::new();
    READY.get_or_init(|| {
        let all: Vec<Value> = serde_json::from_str(include_str!("ready_made.json")).unwrap_or_default();
        all.into_iter().map(|mut r| Ready { name: field(&r["name"]), pill: r["pill"].take(), typed: r["typed"].take() }).collect()
    })
}

// The pills to add with one click: a name and the pill, without an id and a slot. Their model is "fast": fit_model after
pub fn ready_made() -> Vec<(&'static str, Value)> {
    ready().iter().map(|r| (r.name.as_str(), r.pill.clone())).collect()
}

// The same for a ring that opens with nothing selected
pub fn ready_made_typed() -> Vec<(&'static str, Value)> {
    ready().iter().map(|r| (r.name.as_str(), if r.typed.is_null() { r.pill.clone() } else { r.typed.clone() })).collect()
}

// A ready-made pill's actions get the user's first model that writes
pub fn fit_model(pill: &mut Value, settings: &Value) {
    fn fit(steps: &mut Value, id: &str) {
        for st in steps.as_array_mut().into_iter().flatten() {
            if st["model"] == "fast" {
                st["model"] = id.into();
            }
            for k in LANES {
                if let Some(lane) = st.get_mut(k) {
                    fit(lane, id);
                }
            }
        }
    }
    if let Some(steps) = pill.get_mut("steps") {
        fit(steps, &first_model(settings));
    }
}

#[cfg(test)]
mod tests {
    use slint::Model;

    use super::*;

    fn defaults() -> Value {
        serde_json::from_str(include_str!("../../Rondell.defaults.json")).unwrap()
    }

    fn settings() -> Value {
        json!({"models": [{"id": "m1", "name": "Haiku", "provider": "anthropic", "model": "claude-haiku-5-5"}, {"id": "m2", "name": "Image", "provider": "openai", "model": "gpt-image-2"}],
            "rings": defaults()["rings"].take()})
    }

    // The types run_step knows, read from its match
    fn engine_types() -> Vec<String> {
        let src = include_str!("../core/engine/mod.rs");
        let body = &src[src.find("fn run_step(").unwrap()..];
        let body = &body[..body.find("Unknown action").unwrap()];
        let arms = body.lines().filter_map(|l| l.strip_prefix("            \"")?.split_once("=>").map(|(a, _)| a.to_string()));
        arms.flat_map(|a| a.split('|').map(|t| t.trim().trim_matches('"').to_string()).collect::<Vec<_>>()).collect()
    }

    fn stock_pills() -> Vec<Value> {
        let rings = defaults()["rings"].take();
        rings
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| list(r, "pills").to_vec())
            .chain(ready_made().into_iter().chain(ready_made_typed()).map(|r| r.1))
            .collect()
    }

    // Every action of a pill, with the list it is last in
    fn paths(pill: &Value) -> Vec<Vec<Value>> {
        flat(list(pill, "steps")).iter().map(|s| path_to(list(pill, "steps"), s["id"].as_str().unwrap())).collect()
    }

    // Each field set to the value it shows
    fn same(path: &mut [Value], settings: &Value) {
        let i = path.len() - 1;
        for f in fields(path, i, settings) {
            let was = path[i].clone();
            let id = f.id.as_str();
            match f.kind.as_str() {
                "text" | "area" | "secret" | "number" | "keys" | "file" => drop(set(path, i, id, Change::Text(&f.value), settings)),
                "switch" => drop(set(path, i, id, Change::On(f.on), settings)),
                "choice" | "seg" if f.current >= 0 => drop(set(path, i, id, Change::Pick(f.current as usize), settings)),
                "choice" | "button" | "list" => {}
                k => panic!("{k}"),
            }
            assert_eq!(path[i], was, "{id}");
        }
    }

    fn shown(steps: &[Value], i: usize, id: &str) -> FormFieldIs {
        let f = fields(steps, i, &settings()).into_iter().find(|f| f.id == id).unwrap_or_else(|| panic!("no {id}"));
        FormFieldIs { options: f.options.iter().map(|o| o.to_string()).collect(), current: f.current, value: f.value.into(), warn: f.warn.into() }
    }

    struct FormFieldIs {
        options: Vec<String>,
        current: i32,
        value: String,
        warn: String,
    }

    fn pick(steps: &mut [Value], i: usize, id: &str, option: &str) {
        let n = shown(steps, i, id).options.iter().position(|o| o == option).unwrap_or_else(|| panic!("{id}: no {option}"));
        assert!(matches!(set(steps, i, id, Change::Pick(n), &settings()), After::Refill), "{id}");
        assert_eq!(shown(steps, i, id).current, n as i32, "{id} = {option}");
    }

    #[test]
    fn stock_actions_have_fields() {
        let settings = settings();
        for pill in stock_pills() {
            for mut path in paths(&pill) {
                let st = path.last().unwrap().clone();
                assert!(!title(&st).is_empty() && !title(&st).contains("doesn't"), "{st}");
                assert!(KINDS.iter().any(|k| k.0 == st["type"]) || st["type"] == "files", "{st}");
                summary(&st, &settings);
                assert!(!fields(&path, path.len() - 1, &settings).is_empty() || st["type"] == "stop" || st["type"] == "pickcolor", "{st}");
                same(&mut path, &settings);
            }
        }
    }

    #[test]
    fn kinds_are_the_engines() {
        let known = engine_types();
        assert!(known.len() > 30, "{known:?}");
        let mut settings = settings();
        settings["models"].as_array_mut().unwrap().reverse(); // the one that makes pictures first
        for k in kinds() {
            assert!(crate::icons::library(k.icon).is_some(), "{}", k.icon);
            let st = new_step(k.ty, &[], &settings);
            assert!(known.contains(&ty(&st).to_string()), "{}", k.ty);
            assert_eq!(st["id"], "s1");
            assert!(st["model"].is_null() || st["model"] == "m1" || st["model"] == "jev");
            same(&mut [st], &settings);
        }
        // every choice of every new action, and a change there and back
        for k in kinds() {
            let first = [new_step("screenshot", &[], &settings), new_step("ai", &[], &settings)];
            let new = new_step(k.ty, &first, &settings);
            let start = [first.to_vec(), vec![new]].concat();
            for f in fields(&start, 2, &settings) {
                for n in 0..f.options.row_count() {
                    let mut steps = start.clone();
                    set(&mut steps, 2, &f.id, Change::Pick(n), &settings);
                    same(&mut steps, &settings);
                }
                let mut steps = start.clone();
                set(&mut steps, 2, &f.id, Change::Press, &settings);
                set(&mut steps, 2, &f.id, Change::On(!f.on), &settings);
                set(&mut steps, 2, &f.id, Change::Insert(0), &settings);
                same(&mut steps, &settings);
            }
        }
    }

    #[test]
    fn data_of_earlier_actions() {
        let steps = [
            json!({"type": "ai", "id": "s1", "model": "m1"}),
            json!({"type": "set", "id": "s2", "name": "Email subject", "value": ""}),
            json!({"type": "ai", "id": "s4", "model": "m1"}),
            json!({"type": "paste", "id": "s5", "text": ""}),
        ];
        let all = data_before(&steps, 3);
        let first: Vec<(&str, &str)> = all.iter().map(|(n, v)| (n.as_str(), v.as_str())).take(4).collect();
        assert_eq!(first, [("AI answer 2", "{s4.answer}"), ("Email subject", "{s2.value}"), ("AI answer 1", "{s1.answer}"), ("Selected text", "{selection}")]);
        // an If names a Set a value by its id
        let mut steps = steps.to_vec();
        steps[3] = new_step("if", &steps[..2], &settings());
        assert_eq!(steps[3]["source"], "Email_subject".to_lowercase());
        // the nearest text and place
        let shot = new_step("screenshot", &[], &settings());
        let find = new_step("ai:find", std::slice::from_ref(&shot), &settings());
        assert_eq!(find["input"], "{s1.picture}");
        let click = new_step("click", &[shot.clone(), find.clone()], &settings());
        assert_eq!((&click["where"], &click["id"]), (&json!("{s2.q1}"), &json!("s3")));
        let steps = [shot, find, click];
        assert_eq!(shown(&steps, 2, "place").options, ["Question 1", "Screenshot · Area", "A fixed place"]);
    }

    #[test]
    fn a_change_goes_with_its_others() {
        let mut s = [new_step("media", &[], &settings())];
        pick(&mut s, 0, "action", "Change volume by");
        assert_eq!(s[0], json!({"type": "media", "id": "s1", "action": "volume", "amount": 5}));

        let mut s = [new_step("wait", &[], &settings())];
        assert_eq!(shown(&s, 0, "ms").value, "0.5");
        set(&mut s, 0, "ms", Change::Text("1,5"), &settings());
        assert_eq!(s[0]["ms"], 1500);

        let mut s = [new_step("keys", &[], &settings())];
        assert!(matches!(set(&mut s, 0, "keys", Change::Press, &settings()), After::Record { .. }));
        set(&mut s, 0, "keys", Change::Text("^+F8"), &settings());
        set(&mut s, 0, "keys.add", Change::Text("v"), &settings());
        assert_eq!(s[0]["keys"], "^+{F8}v");
        assert_eq!((send_of("^+"), send_of("{Tab}")), ("^{+}".into(), "{Tab}".into()));

        let mut s = [new_step("if", &[], &settings())];
        s[0]["yesSteps"] = json!([{"type": "stop", "id": "s2"}]);
        let was = s[0].clone();
        set(&mut s, 0, "conds.add", Change::Press, &settings());
        assert_eq!((list(&s[0], "conds").len(), &s[0]["source"]), (2, &Value::Null));
        pick(&mut s, 0, "conds.1.source", "Day and time");
        assert_eq!(s[0]["conds"][1]["days"][4], "fri");
        set(&mut s, 0, "conds.1.remove", Change::Press, &settings());
        assert_eq!(s[0], was);

        let mut s = [new_step("ai", &[], &settings())];
        s[0]["own"] = 1.into();
        pick(&mut s, 0, "model", "Jev");
        assert!(has_lanes(&s[0]) && s[0]["questions"][0]["id"] == "q1");
        set(&mut s, 0, "questions.0.text", Change::Text("Is it a scam?"), &settings());
        assert_eq!(s[0]["questions"][0]["name"], "Is it a");
        pick(&mut s, 0, "questions.0.kind", "Sort into");
        set(&mut s, 0, "questions.0.choices", Change::Text("Ideas\nTasks\n"), &settings());
        assert_eq!(s[0]["questions"][0]["choices"], json!([{"name": "Ideas"}, {"name": "Tasks"}]));
        // what belongs to a choice shows in its line, and a new name keeps it with all else the choice has
        s[0]["questions"][0]["choices"] = json!([{"name": "Soap", "about": "To wash,\nwith {prompt}", "own": 1}, {"name": "Food"}]);
        assert_eq!(form::lines(&s[0]["questions"][0]["choices"]), "Soap: To wash, with {prompt}\nFood");
        set(&mut s, 0, "questions.0.choices", Change::Text("Soap: To wash, with {prompt}\nFoo"), &settings());
        assert_eq!(s[0]["questions"][0]["choices"], json!([{"name": "Soap", "about": "To wash,\nwith {prompt}", "own": 1}, {"name": "Foo"}]));
        set(&mut s, 0, "questions.0.choices", Change::Text("Cleaning: To wash\nFoo\nMore"), &settings());
        assert_eq!(s[0]["questions"][0]["choices"], json!([{"name": "Cleaning", "about": "To wash", "own": 1}, {"name": "Foo"}, {"name": "More"}]));
        pick(&mut s, 0, "model", "Haiku");
        assert!(s[0]["questions"].is_null() && s[0]["own"] == 1);

        // a value goes into a number whole, into a text after what is there
        let mut s = [new_step("open", &[], &settings())];
        set(&mut s, 0, "url", Change::Text("https://x.com/?q="), &settings());
        set(&mut s, 0, "url", Change::Insert(0), &settings());
        assert_eq!(s[0]["url"], "https://x.com/?q={selection}");
        let mut s = [new_step("wait", &[], &settings())];
        set(&mut s, 0, "ms", Change::Insert(1), &settings());
        let name = data_before(&s, 0)[1].0.clone();
        assert_eq!((&s[0]["ms"], shown(&s, 0, "ms").value), (&json!("{prompt}"), format!("‹{name}›")));
    }

    fn texts(v: &Value) -> Vec<String> {
        match v {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a.iter().flat_map(texts).collect(),
            Value::Object(o) => o.values().flat_map(texts).collect(),
            _ => Vec::new(),
        }
    }

    // As the form shows a text of the action at i; what it writes back is the same text
    fn there_and_back(steps: &[Value], i: usize, raw: &str) -> String {
        let names = form::names(steps, i, &settings(), raw);
        let said: HashSet<&String> = names.iter().map(|d| &d.name).collect();
        assert_eq!(said.len(), names.len(), "two values with one name");
        let shown = show(raw, &names);
        assert_eq!(unshow(&shown, &names), raw, "{shown}");
        shown
    }

    #[test]
    fn stock_texts_show_names() {
        let settings = settings();
        for pill in stock_pills() {
            for mut path in paths(&pill) {
                let i = path.len() - 1;
                let st = path[i].clone();
                texts(&st).iter().for_each(|raw| drop(there_and_back(&path, i, raw)));
                assert!(!text::has_vars(&summary(&st, &settings)), "{}", summary(&st, &settings));
                for f in fields(&path, i, &settings) {
                    assert!(!text::has_vars(&f.value), "{}: {}", f.id, f.value);
                    assert!(f.options.iter().all(|o| !text::has_vars(&o)), "{}", f.id);
                    // a letter more and it away again
                    if matches!(f.kind.as_str(), "text" | "area") && f.value.contains('‹') {
                        set(&mut path, i, &f.id, Change::Text(&format!("{}x", f.value)), &settings);
                        assert_ne!(path[i], st, "{}", f.id);
                        set(&mut path, i, &f.id, Change::Text(&f.value), &settings);
                        // (a question without a name of its own takes one from its text)
                        if f.id.starts_with("questions.") {
                            path[i]["questions"][0]["name"] = st["questions"][0]["name"].clone();
                        }
                        assert_eq!(path[i], st, "{}", f.id);
                    }
                }
            }
        }
    }

    #[test]
    fn names_stand_for_their_values() {
        let steps = [
            json!({"type": "ai", "id": "s1", "model": "m1"}),
            json!({"type": "set", "id": "s2", "name": "Mode", "value": ""}),
            json!({"type": "set", "id": "s3", "name": "mode", "value": ""}),
            json!({"type": "set", "id": "s4", "name": "AI answer 1", "value": ""}),
            json!({"type": "ai", "id": "s5", "model": "m1"}),
            json!({"type": "copy", "id": "s6", "text": ""}),
        ];
        assert_eq!(there_and_back(&steps, 5, "a {s5.answer} b"), "a ‹AI answer 2› b");
        // unknown templates, the user's own words, and a word that is also a value's name
        for raw in ["{nope} {s9.answer} {", "‹word› ‹ › ‹", "‹AI answer 2›"] {
            assert_eq!(there_and_back(&steps, 5, raw), raw);
        }
        let every: String = values(&steps, 5).iter().map(|d| format!("{{{}}}", d.var)).collect();
        for raw in [
            every.as_str(),
            "‹AI answer 2› {s5.answer} {s1.answer}",
            "‹AI answer 2› ‹AI answer 2 2› {s5.answer}",
            "‹{selection}› ‹‹{prompt}",
            "{\"k\": \"{key.github}\", \"t\": \"{s1.answer}\"}",
            "https://x.com/{Mode}?q={mode}",
        ] {
            assert!(!text::has_vars(&there_and_back(&steps, 5, raw)), "{raw}");
        }

        // typed, and put in by Insert
        let mut s = steps.to_vec();
        set(&mut s, 5, "text", Change::Text("‹word› ‹AI answer 1›"), &settings());
        let first = data_before(&s, 5).into_iter().find(|d| d.0 == "AI answer 1").unwrap().1;
        assert_eq!(s[5]["text"], format!("‹word› {first}"));
        set(&mut s, 5, "text", Change::Insert(0), &settings());
        assert_eq!(s[5]["text"], format!("‹word› {first} {{s5.answer}}"));
        assert_eq!(shown(&s, 5, "text").value, "‹word› ‹AI answer 1› ‹AI answer 2›");
        // a template typed by hand is shown by its name
        assert!(matches!(set(&mut s, 5, "text", Change::Text("{selection}"), &settings()), After::Refill));
        assert!(matches!(set(&mut s, 5, "text", Change::Text("‹Selected text› and"), &settings()), After::Nothing));
        assert_eq!(s[5]["text"], "{selection} and");
    }

    fn send_of(s: &str) -> String {
        let mut st = [json!({"type": "keys", "id": "s1", "keys": ""})];
        set(&mut st, 0, "keys", Change::Text(s), &Value::Null);
        field(&st[0]["keys"])
    }

    #[test]
    fn pills_say_what_is_missing() {
        let settings = settings();
        let say = |steps: Value| problems(&json!({ "steps": steps }), &settings);
        assert_eq!(say(json!([])), ["It has no actions yet"]);
        assert_eq!(say(json!([{"type": "ai", "id": "s1", "model": "", "panel": true}])), ["Ask AI: No model chosen"]);
        assert_eq!(say(json!([{"type": "ai", "id": "s1", "model": "gone", "panel": true}])), ["Ask AI: Its model is gone: pick another"]);
        assert_eq!(say(json!([{"type": "files", "id": "s1"}])), ["Find files: This version has no file search"]);
        assert_eq!(say(json!([{"type": "paste", "id": "s1", "text": "{result}"}])), ["Paste text: Needs text from an earlier action"]);
        let lane = json!([{"type": "if", "id": "s1", "source": "selection", "test": "empty", "yesSteps": [{"type": "ai", "id": "s2", "model": "m1", "panel": true}]},
            {"type": "copy", "id": "s3", "text": "{s2.answer}"}, {"type": "copy", "id": "s4", "text": "{s9.answer}"}]);
        assert_eq!(say(lane), ["Copy to clipboard: It uses a value that no earlier action gives"]);
        assert_eq!(shown(&[json!({"type": "run", "id": "s1", "command": ""})], 0, "command").warn, "No program chosen");
        // the ready-made pills work as they are, but for those that ask for their own part
        let asks = ["Snippet", "Open a website", "Run a program", "Press keys", "Open app or focus it", "Make with AI", "Rewrite", "Yes or no check"];
        for ((name, mut pill), (_, mut typed)) in ready_made().into_iter().zip(ready_made_typed()) {
            fit_model(&mut pill, &settings);
            fit_model(&mut typed, &settings);
            let bad = problems(&pill, &settings);
            assert_eq!(bad.is_empty(), !asks.contains(&name), "{name}: {bad:?}");
            // (Rewrite has what you type to go by)
            assert!(bad.is_empty() <= problems(&typed, &settings).is_empty(), "{name}, typed");
        }
    }
}
