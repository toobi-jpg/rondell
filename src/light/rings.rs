// Settings' rings: the ring page and the pill editor (ui/light/rings.slint). Every change edits the settings' JSON where it
// lies (settings::save), so what this page doesn't show or doesn't know stays as it was. The first half is those edits, on
// the settings alone; the second fills the window and answers it.
use std::{cell::RefCell, collections::HashSet, path::Path, rc::Rc, time::Duration};

use serde_json::{json, Map, Value};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, MapVirtualKeyW, MAPVK_VK_TO_VSC_EX},
        Shell::{FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH},
    },
};

use super::{keys, record_key, stop_recording, Heard};
use crate::{
    attach,
    core::{self, engine::text, rings, Press},
    icons, look, pure, settings,
    steps::{self, After, Change},
    store, Art, FormField, IconCell, Named, NavRing, PickRow, RingPill, RingRule, Rings, SettingsWindow, Shade, StepRow,
};

type Settings = Map<String, Value>;

const LANES: [(&str, &str); 2] = [("yesSteps", "If yes"), ("noSteps", "If no")];
const DEPTH: usize = 3; // levels of actions: the pill's, a lane's, a lane's lane (store.rs has_lanes)
const NAME_MAX: usize = 28;

// --- The settings ---

fn array<'a>(s: &'a mut Settings, key: &str) -> &'a mut Vec<Value> {
    let v = s.entry(key).or_insert_with(|| json!([]));
    if !v.is_array() {
        *v = json!([]);
    }
    v.as_array_mut().unwrap()
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn by_id<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    items(list).iter().find(|v| v["id"] == id)
}

fn ring_mut<'a>(s: &'a mut Settings, id: &str) -> Option<&'a mut Settings> {
    array(s, "rings").iter_mut().find(|r| r["id"] == id)?.as_object_mut()
}

fn pill_mut<'a>(s: &'a mut Settings, ring: &str, id: &str) -> Option<&'a mut Settings> {
    array(ring_mut(s, ring)?, "pills").iter_mut().find(|p| p["id"] == id)?.as_object_mut()
}

fn new_id(prefix: &str) -> String {
    let mut n = u64::from(std::process::id());
    n ^= std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    thread_local! { static LAST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }
    let n = LAST.with(|l| {
        l.set(l.get().wrapping_add(n).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        l.get() >> 24
    });
    format!("{prefix}_{n:010x}")
}

// At most `n` characters, a longer one cut with an ellipsis (settings/base.js trunc)
fn short(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n {
        return s;
    }
    let cut: String = s.chars().take(n - 1).collect();
    format!("{}…", cut.trim_end())
}

// The ring's own look, else the template's, as app.rs show_ring reads it
fn look_of(settings: &Value, ring: &Value) -> pure::RingLook {
    let l = [&ring["look"], &settings["ringLook"]].into_iter().find(|v| v.is_object()).unwrap_or(&Value::Null);
    pure::RingLook {
        middle: pure::Middle::parse(str_of(l, "middle")),
        ..pure::RingLook::parse(str_of(l, "formation"), l["w"].as_f64(), l["h"].as_f64(), l["gap"].as_f64(), l["distance"].as_f64())
    }
}

fn room(settings: &Value, ring: &str) -> usize {
    by_id(&settings["rings"], ring).map_or(0, |r| pure::ring_max(look_of(settings, r).formation))
}

// The ring's pills in its order (clockwise from the top), by their place in `pills`; one without a slot isn't on the ring
fn order(pills: &[Value]) -> Vec<usize> {
    let mut on: Vec<usize> = (0..pills.len()).filter(|&i| !str_of(&pills[i], "slot").is_empty()).collect();
    on.sort_by_key(|&i| pure::slot_rank(str_of(&pills[i], "slot")));
    on
}

// Puts one of the ring's pills there in its order: the k-th pill gets the k-th slot (settings/pills.js insertPill).
// False: the ring is full
fn place(pills: &mut [Value], pill: usize, at: usize, max: usize) -> bool {
    let mut on = order(pills);
    on.retain(|&i| i != pill);
    if on.len() >= max {
        return false;
    }
    on.insert(at.min(on.len()), pill);
    for (k, i) in on.into_iter().enumerate() {
        let slot = pure::slot_name(k);
        if pills[i]["slot"] != slot.as_str() {
            pills[i]["slot"] = slot.into();
        }
    }
    true
}

fn add_pill(s: &mut Settings, ring: &str, mut pill: Value, at: usize, max: usize) -> Option<String> {
    let id = new_id("p");
    pill["id"] = id.as_str().into();
    pill["slot"] = "".into();
    let pills = array(ring_mut(s, ring)?, "pills");
    if order(pills).len() >= max {
        return None;
    }
    pills.push(pill);
    let last = pills.len() - 1;
    place(pills, last, at, max).then_some(id)
}

// Two pills of a ring trade places: only their slots change
fn trade(s: &mut Settings, ring: &str, a: &str, b: &str) {
    let Some(ring) = ring_mut(s, ring) else { return };
    let pills = array(ring, "pills");
    let at = |id: &str| pills.iter().position(|p| p["id"] == id);
    let (Some(a), Some(b)) = (at(a), at(b)) else { return };
    let (x, y) = (pills[a]["slot"].clone(), pills[b]["slot"].clone());
    if a != b && x != "" && y != "" {
        (pills[a]["slot"], pills[b]["slot"]) = (y, x);
    }
}

// The pill one place further round the ring, `by` 1 clockwise or -1
fn beside(ring: &Value, pill: &str, by: isize) -> Option<String> {
    let pills = items(&ring["pills"]);
    let on = order(pills);
    let at = on.iter().position(|&i| pills[i]["id"] == pill)? as isize;
    let next = on[(at + by).rem_euclid(on.len() as isize) as usize];
    Some(str_of(&pills[next], "id").to_string())
}

fn copy_pill(s: &mut Settings, ring: &str, id: &str, max: usize) -> Option<String> {
    let pills = array(ring_mut(s, ring)?, "pills");
    let from = pills.iter().position(|p| p["id"] == id)?;
    let mut copy = pills[from].clone();
    let at = order(pills).iter().position(|&i| i == from).map_or(usize::MAX, |i| i + 1);
    let o = copy.as_object_mut()?;
    for key in ["hotkey", "gesture", "abbrev"] {
        o.remove(key);
    }
    if let Some(label) = o.get("label").and_then(Value::as_str).filter(|l| !l.is_empty()) {
        let label = short(&format!("{label} copy"), NAME_MAX);
        o.insert("label".into(), label.into());
    }
    add_pill(s, ring, copy, at, max)
}

fn delete_pill(s: &mut Settings, ring: &str, id: &str) {
    let Some(ring) = ring_mut(s, ring) else { return };
    array(ring, "pills").retain(|p| p["id"] != id);
    if ring.get("tap").is_some_and(|t| t == id) {
        ring.insert("tap".into(), "ring".into());
    }
}

// The ring a pill opens when that is all it does
fn folder(pill: &Value) -> Option<&str> {
    match items(&pill["steps"]) {
        [one] if one["type"] == "ring" => one["ring"].as_str(),
        _ => None,
    }
}

fn opens(pill: &Value, ring: &str) -> bool {
    core::engine::pill_steps(pill).iter().any(|s| s["type"] == "ring" && s["ring"] == ring)
}

fn rules_of<'a>(settings: &'a Value, ring: &'a str) -> impl Iterator<Item = &'a Value> {
    items(&settings["rules"]).iter().filter(move |r| r["ring"] == ring)
}

// The ring a ring without rules lies under: the first whose pill opens it (settings/rings.js parentRing)
fn parent<'a>(settings: &'a Value, ring: &str) -> Option<&'a Value> {
    if rules_of(settings, ring).next().is_some() {
        return None;
    }
    items(&settings["rings"]).iter().find(|r| r["id"] != ring && items(&r["pills"]).iter().any(|p| opens(p, ring)))
}

// The rings as the left column lists them: in their rules' order, each followed by the ones its pills open
fn tree(settings: &Value) -> Vec<(&Value, bool)> {
    fn add<'a>(settings: &'a Value, all: &[&'a Value], ring: &'a Value, sub: bool, out: &mut Vec<(&'a Value, bool)>) {
        if out.iter().any(|(r, _)| r["id"] == ring["id"]) {
            return;
        }
        out.push((ring, sub));
        for r in all {
            if parent(settings, str_of(r, "id")).is_some_and(|p| p["id"] == ring["id"]) {
                add(settings, all, r, true, out);
            }
        }
    }
    let mut all: Vec<&Value> = items(&settings["rings"]).iter().collect();
    let first = |r: &Value| items(&settings["rules"]).iter().position(|x| x["ring"] == r["id"]).unwrap_or(usize::MAX);
    all.sort_by_key(|r| first(r));
    let mut out = Vec::new();
    for ring in all.iter().filter(|r| parent(settings, str_of(r, "id")).is_none()) {
        add(settings, &all, ring, false, &mut out);
    }
    // (rings that only open each other)
    for ring in &all {
        add(settings, &all, ring, false, &mut out);
    }
    out
}

// The ring whose rules come right before (-1) or after (1) this one's
fn neighbour(settings: &Value, ring: &str, by: isize) -> Option<String> {
    let mut ids: Vec<&str> = Vec::new();
    for r in items(&settings["rules"]) {
        let id = str_of(r, "ring");
        if !ids.contains(&id) && by_id(&settings["rings"], id).is_some() {
            ids.push(id);
        }
    }
    let at = ids.iter().position(|i| *i == ring)?;
    ids.get(at.checked_add_signed(by)?).map(|i| i.to_string())
}

// The ring's rules go as a block before the previous ring's first or after the next one's last (settings/rings.js ringMove)
fn move_ring(s: &mut Settings, ring: &str, other: &str, by: isize) {
    let rules = array(s, "rules");
    let (mine, mut rest): (Vec<Value>, Vec<Value>) = std::mem::take(rules).into_iter().partition(|r| r["ring"] == ring);
    let at = if by < 0 { rest.iter().position(|r| r["ring"] == other) } else { rest.iter().rposition(|r| r["ring"] == other).map(|i| i + 1) };
    let at = at.unwrap_or(rest.len());
    rest.splice(at..at, mine);
    *rules = rest;
    sort_rings(s);
}

fn sort_rings(s: &mut Settings) {
    let ids: Vec<Value> = array(s, "rules").iter().map(|r| r["ring"].clone()).collect();
    array(s, "rings").sort_by_key(|g| ids.iter().position(|id| *id == g["id"]).unwrap_or(usize::MAX));
}

// Where a new ring's rule goes: before the first that takes anything, any text or nothing, or it would never be reached
// (settings/rings.js catchAllAt)
fn before_catch_all(rules: &[Value]) -> usize {
    let edge = |r: &Value| matches!(r["at"]["area"].as_str(), Some("corner" | "edge"));
    rules.iter().position(|r| !edge(r) && matches!(r["when"].as_str(), Some("any" | "text" | "nothing"))).unwrap_or(rules.len())
}

fn add_rule(s: &mut Settings, ring: &str) {
    let rules = array(s, "rules");
    let at = before_catch_all(rules);
    rules.insert(at, json!({"id": new_id("rule"), "when": "contains", "values": [], "pattern": "", "ring": ring}));
}

fn free_name(settings: &Value, name: &str) -> String {
    let taken = |n: &str| items(&settings["rings"]).iter().any(|r| str_of(r, "name").eq_ignore_ascii_case(n));
    (1..).map(|k| if k == 1 { name.to_string() } else { format!("{name} {k}") }).find(|n| !taken(n)).unwrap_or_default()
}

fn add_ring(s: &mut Settings, name: String) -> String {
    let id = new_id("ring");
    let own = |key: &str, without: &[&str]| {
        let mut v = s.get(key).cloned().unwrap_or(Value::Null);
        if let Some(o) = v.as_object_mut() {
            o.retain(|k, _| !without.contains(&k.as_str()));
        }
        v
    };
    let mut ring = json!({"id": id, "name": name, "tap": "ring", "pills": []});
    for (key, v) in [("look", own("ringLook", &["position", "spot"])), ("sound", own("ringSound", &[])), ("pick", own("ringPick", &["beside"]))] {
        if v.is_object() {
            ring[key] = v;
        }
    }
    ring["hideCursor"] = (s.get("hideCursor") == Some(&Value::Bool(true))).into();
    array(s, "rings").push(ring);
    add_rule(s, &id);
    sort_rings(s);
    id
}

// A copy with new ids, no keys, and its source's rules after the source's (settings/rings.js copyRing, createRing)
fn copy_ring(s: &mut Settings, from: &str, name: String) -> Option<String> {
    let id = new_id("ring");
    let mut ring = array(s, "rings").iter().find(|r| r["id"] == from)?.clone();
    let o = ring.as_object_mut()?;
    for key in ["rules", "hotkeys", "gesture"] {
        o.remove(key);
    }
    o.insert("id".into(), id.as_str().into());
    o.insert("name".into(), name.into());
    let mut tap = Value::from("ring");
    let was = o.get("tap").cloned();
    for p in array(o, "pills").iter_mut().filter_map(Value::as_object_mut) {
        let pill = Value::from(new_id("p"));
        if p.get("id") == was.as_ref() {
            tap = pill.clone();
        }
        p.insert("id".into(), pill);
        for key in ["hotkey", "gesture", "abbrev"] {
            p.remove(key);
        }
    }
    o.insert("tap".into(), tap);
    array(s, "rings").push(ring);
    let rules = array(s, "rules");
    let own: Vec<Value> = rules.iter().filter(|r| r["ring"] == from).cloned().collect();
    if own.is_empty() {
        add_rule(s, &id);
    } else {
        let at = rules.iter().rposition(|r| r["ring"] == from).map_or(rules.len(), |i| i + 1);
        rules.splice(
            at..at,
            own.into_iter().map(|mut r| {
                r["id"] = new_id("rule").into();
                r["ring"] = id.as_str().into();
                r
            }),
        );
    }
    sort_rings(s);
    Some(id)
}

// The ring, its rules and, for one only pills open, the pills that do nothing else (settings/rings.js deleteRing)
fn delete_ring(s: &mut Settings, id: &str) {
    let sub = parent(&Value::Object(s.clone()), id).is_some();
    array(s, "rings").retain(|r| r["id"] != id);
    array(s, "rules").retain(|r| r["ring"] != id);
    if !sub {
        return;
    }
    for ring in array(s, "rings").iter_mut().filter_map(Value::as_object_mut) {
        let gone: Vec<Value> = array(ring, "pills").iter().filter(|p| folder(p) == Some(id)).map(|p| p["id"].clone()).collect();
        array(ring, "pills").retain(|p| !gone.contains(&p["id"]));
        if ring.get("tap").is_some_and(|t| gone.contains(t)) {
            ring.insert("tap".into(), "ring".into());
        }
    }
}

// What a quick tap can run: a pill that needs no typing and isn't a ring or a dial; the one it runs now in any case
fn taps(settings: &Value, ring: &Value) -> Vec<(String, String)> {
    let mut out = vec![("ring".to_string(), "Open the ring".to_string())];
    let fits = |p: &&Value| p["id"] == ring["tap"] || (folder(p).is_none() && p["input"] != "prompt" && !p["dial"].is_object());
    out.extend(items(&ring["pills"]).iter().filter(fits).map(|p| (str_of(p, "id").to_string(), pill_name(settings, p))));
    out
}

// The quick tap; the old one, when it was only that (no place, no shortcut), goes into the ring. False: no room for it
fn set_tap(s: &mut Settings, ring: &str, tap: &str, max: usize) -> bool {
    let Some(ring) = ring_mut(s, ring) else { return false };
    let was = ring.get("tap").cloned().unwrap_or_default();
    if was == tap {
        return true;
    }
    let pills = array(ring, "pills");
    let alone = |p: &Value| p["id"] == was && str_of(p, "slot").is_empty() && ["hotkey", "gesture", "abbrev"].iter().all(|k| !store::truthy(&p[*k]));
    if let Some(i) = pills.iter().position(alone) {
        if !place(pills, i, usize::MAX, max) {
            return false;
        }
    }
    ring.insert("tap".into(), tap.into());
    true
}

// --- Rules ---

// What a rule can wait for: (as the list shows it, `when`, `kind`)
const WHENS: [(&str, &str, &str); 15] = [
    ("Anything", "any", ""),
    ("Nothing selected", "nothing", ""),
    ("Files", "files", ""),
    ("Any text", "text", ""),
    ("Text with words", "contains", ""),
    ("A link", "kind", "url"),
    ("An email address", "kind", "email"),
    ("A phone number", "kind", "phone"),
    ("A street address", "kind", "address"),
    ("A date or time", "kind", "date"),
    ("Math", "kind", "math"),
    ("Code", "kind", "code"),
    ("Text in another language", "kind", "foreign"),
    ("Ordinary text", "kind", "prose"),
    ("Text that fits a pattern", "regex", ""),
];

// The rule's place in WHENS; None: something this form can't show (where the cursor is, a question, a kind it doesn't
// know, a word with a comma), so it is left alone
fn when_of(rule: &Value) -> Option<usize> {
    if store::truthy(&rule["at"]) || store::truthy(&rule["under"]) {
        return None;
    }
    let comma = |key: &str| items(&rule[key]).iter().any(|v| v.as_str().is_none_or(|v| v.contains(',') || v.trim() != v));
    let when = str_of(rule, "when");
    if (when == "contains" && comma("values")) || (when == "files" && comma("types")) || comma("apps") || comma("sites") {
        return None;
    }
    WHENS.iter().position(|w| w.1 == when && (w.2.is_empty() || w.2 == str_of(rule, "kind")))
}

fn rule_mut<'a>(s: &'a mut Settings, id: &str) -> Option<&'a mut Settings> {
    array(s, "rules").iter_mut().find(|r| r["id"] == id && when_of(r).is_some())?.as_object_mut()
}

fn set_when(s: &mut Settings, id: &str, pick: usize) {
    let (Some(rule), Some(&(_, when, kind))) = (rule_mut(s, id), WHENS.get(pick)) else { return };
    rule.insert("when".into(), when.into());
    match when {
        "kind" => {
            rule.insert("kind".into(), kind.into());
        }
        "files" => {
            rule.entry("types").or_insert_with(|| json!([]));
        }
        "contains" => {
            rule.entry("values").or_insert_with(|| json!([]));
        }
        "regex" => {
            rule.entry("pattern").or_insert_with(|| "".into());
        }
        _ => {}
    }
}

fn joined(v: &Value) -> String {
    items(v).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
}

fn split(text: &str, clean: impl Fn(&str) -> String) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for v in text.split(',').map(|v| clean(v.trim())).filter(|v| !v.is_empty()) {
        if !out.contains(&Value::from(v.as_str())) {
            out.push(v.into());
        }
    }
    out
}

// Apps read without ".exe" and are kept as Rondell compares them (settings/state.js normApps)
fn apps_text(v: &Value) -> String {
    items(v).iter().filter_map(Value::as_str).map(|a| a.strip_suffix(".exe").unwrap_or(a)).collect::<Vec<_>>().join(", ")
}

fn apps_of(text: &str) -> Vec<Value> {
    split(text, |a| {
        let a = a.to_lowercase();
        let a = a.rsplit(['\\', '/']).next().unwrap_or("").trim();
        if a.is_empty() || a.ends_with(".exe") {
            a.to_string()
        } else {
            format!("{a}.exe")
        }
    })
}

// The field a rule's words go to, with its label and hint
fn words_field(when: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match when {
        "contains" => Some(("values", "Words", "invoice, order")),
        "files" => Some(("types", "Types", "Any file, or pdf, docx")),
        "regex" => Some(("pattern", "Pattern", "")),
        _ => None,
    }
}

fn set_words(s: &mut Settings, id: &str, text: &str) {
    let Some(rule) = rule_mut(s, id) else { return };
    let when = rule.get("when").and_then(Value::as_str).unwrap_or("").to_string();
    let Some((key, ..)) = words_field(&when) else { return };
    let v: Value = match when.as_str() {
        "regex" => text.into(),
        "files" => split(text, |t| t.trim_start_matches(['*', '.']).to_lowercase()).into(),
        _ => split(text, str::to_string).into(),
    };
    rule.insert(key.into(), v);
}

// A list that may be missing: an empty one is taken out
fn set_list(o: &mut Settings, key: &str, list: Vec<Value>) {
    if list.is_empty() {
        o.remove(key);
    } else {
        o.insert(key.into(), list.into());
    }
}

// --- A pill's actions ---

// Where an action lies: the way there (each owner's place and the lane taken) and its place in that list
#[derive(Debug, PartialEq, Clone)]
struct Spot {
    way: Vec<(usize, &'static str)>,
    at: usize,
}

fn spot(steps: &[Value], id: &str) -> Option<Spot> {
    for (at, step) in steps.iter().enumerate() {
        if step["id"] == id {
            return Some(Spot { way: Vec::new(), at });
        }
        for (lane, _) in LANES {
            if let Some(mut s) = spot(items(&step[lane]), id) {
                s.way.insert(0, (at, lane));
                return Some(s);
            }
        }
    }
    None
}

fn step_at<'a>(steps: &'a [Value], id: &str) -> Option<&'a Value> {
    let s = spot(steps, id)?;
    s.way.iter().fold(steps, |list, (at, lane)| items(&list[*at][*lane])).get(s.at)
}

fn list_at<'a>(steps: &'a mut Vec<Value>, way: &[(usize, &'static str)]) -> Option<&'a mut Vec<Value>> {
    let mut list = steps;
    for (at, lane) in way {
        list = list.get_mut(*at)?.get_mut(*lane)?.as_array_mut()?;
    }
    Some(list)
}

fn put_step(steps: &mut [Value], new: &Value) {
    for step in steps {
        if step["id"] == new["id"] {
            *step = new.clone();
            return;
        }
        for (lane, _) in LANES {
            if let Some(list) = step.get_mut(lane).and_then(Value::as_array_mut) {
                put_step(list, new);
            }
        }
    }
}

// A new action at the end of the pill's list, or of `lane` of the action `owner`
fn add_step(pill: &mut Settings, owner: &str, lane: &'static str, step: Value) {
    let steps = array(pill, "steps");
    let list = if owner.is_empty() {
        Some(steps)
    } else {
        spot(steps, owner).and_then(|s| list_at(steps, &s.way)?.get_mut(s.at)?.as_object_mut()).map(|o| array(o, lane))
    };
    if let Some(list) = list {
        list.push(step);
    }
    sync_input(pill);
}

fn delete_step(pill: &mut Settings, id: &str) {
    let steps = array(pill, "steps");
    let Some(mut s) = spot(steps, id) else { return };
    let Some(list) = list_at(steps, &s.way) else { return };
    list.remove(s.at);
    // an empty lane isn't kept (settings/state.js normSteps)
    if list.is_empty() {
        if let Some((at, lane)) = s.way.pop() {
            if let Some(owner) = list_at(steps, &s.way).and_then(|l| l[at].as_object_mut()) {
                owner.remove(lane);
            }
        }
    }
    sync_input(pill);
}

fn move_step(pill: &mut Settings, id: &str, by: isize) {
    let steps = array(pill, "steps");
    let Some(s) = spot(steps, id) else { return };
    let Some(list) = list_at(steps, &s.way) else { return };
    if let Some(to) = s.at.checked_add_signed(by).filter(|&to| to < list.len()) {
        list.swap(s.at, to);
    }
}

fn each_step(list: &mut [Value], f: &mut impl FnMut(&mut Value)) {
    for step in list {
        f(step);
        for (lane, _) in LANES {
            if let Some(l) = step.get_mut(lane).and_then(Value::as_array_mut) {
                each_step(l, f);
            }
        }
    }
}

// A copy right after the action, with ids of its own; what its lanes take from each other they take from the copies
fn copy_step(pill: &mut Settings, id: &str) -> Option<String> {
    let steps = array(pill, "steps");
    let mut taken = HashSet::new();
    each_step(steps, &mut |s| {
        taken.insert(str_of(s, "id").to_string());
    });
    let s = spot(steps, id)?;
    let list = list_at(steps, &s.way)?;
    let mut copy = [list[s.at].clone()];
    let mut ids: Vec<(String, String)> = Vec::new();
    each_step(&mut copy, &mut |s| {
        let new = (1..).map(|n| format!("s{n}")).find(|n| !taken.contains(n)).unwrap_or_default();
        taken.insert(new.clone());
        ids.push((str_of(s, "id").to_string(), new.clone()));
        s["id"] = new.into();
    });
    let [mut copy] = copy;
    rename_refs(&mut copy, &ids);
    list.insert(s.at + 1, copy);
    ids.first().map(|i| i.1.clone())
}

// "{s3.text}" in a text and "s3.text" as an If's source
fn rename_refs(v: &mut Value, ids: &[(String, String)]) {
    match v {
        Value::String(s) => {
            for (old, new) in ids.iter().filter(|i| !i.0.is_empty()) {
                if s.contains(&format!("{{{old}.")) {
                    *s = s.replace(&format!("{{{old}."), &format!("{{{new}."));
                }
                if let Some(rest) = s.strip_prefix(&format!("{old}.")).filter(|r| !r.contains(char::is_whitespace)) {
                    *s = format!("{new}.{rest}");
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| rename_refs(v, ids)),
        Value::Object(o) => o.values_mut().for_each(|v| rename_refs(v, ids)),
        _ => {}
    }
}

// The pill's bar opens when an action asks for what you type (settings/editor.js stepAsks, syncInput)
fn sync_input(pill: &mut Settings) {
    fn has(v: &Value) -> bool {
        match v {
            Value::String(s) => s.contains("{prompt}"),
            Value::Array(a) => a.iter().any(has),
            Value::Object(o) => o.values().any(has),
            _ => false,
        }
    }
    fn blank(step: &Value, key: &str) -> bool {
        str_of(step, key).trim().is_empty()
    }
    fn asks(step: &Value) -> bool {
        let own = step.as_object().is_some_and(|o| o.iter().any(|(k, v)| LANES.iter().all(|l| l.0 != k) && has(v)));
        let questions = text::questions(step);
        own || match str_of(step, "type") {
            "ai" => {
                (questions.is_none() && step["panel"] == true && blank(step, "message"))
                    || questions.is_some_and(|q| q.iter().any(|q| q["kind"] == "find" && blank(q, "text")))
            }
            "files" => blank(step, "query"),
            "find" => true,
            _ => false,
        }
    }
    let probe = json!({"steps": pill.get("steps").cloned().unwrap_or_default()});
    let input = if core::engine::pill_steps(&probe).into_iter().any(asks) { "prompt" } else { "none" };
    if pill.get("input").is_none_or(|i| i != input) {
        pill.insert("input".into(), input.into());
    }
}

// --- Names ---

fn ring_name(ring: &Value) -> String {
    Some(str_of(ring, "name")).filter(|n| !n.trim().is_empty()).unwrap_or("Untitled ring").to_string()
}

fn pill_name(settings: &Value, pill: &Value) -> String {
    let label = str_of(pill, "label");
    if !label.trim().is_empty() {
        return label.to_string();
    }
    if let Some(r) = folder(pill).and_then(|id| by_id(&settings["rings"], id)) {
        return ring_name(r);
    }
    items(&pill["steps"]).first().map(steps::title).filter(|t| !t.is_empty()).unwrap_or_else(|| "Pill".into())
}

// Who else has one of these keys, "" for no one; `own`: the ring or pill they are for
fn key_warn(settings: &Value, keys: &[&str], own: &str) -> String {
    keys.iter().map(|k| keys::used_by(settings, k, own)).find(|u| !u.is_empty()).unwrap_or_default()
}

// --- The window ---

// What a text field changes, kept while it is being typed in
struct Typing {
    what: String,
    id: String,
    text: String,
    ring: String,
    pill: String,
    step: String,
}

enum Ask {
    Ring(String),
    Pill(String, String),
}

// Who the next keys are for
enum Record {
    Ring(String),
    Pill(String, String),
    Field(String),
}

// The rings and rules around a deletion, or a change that loses something: it can be taken back until something else
// changes them
struct Undo {
    text: String,
    before: (Value, Value),
    after: (Value, Value),
}

#[derive(Default)]
struct State {
    typing: Option<Typing>,
    pause: Timer,
    ask: Option<Ask>,
    record: Option<Record>,
    undo: Option<Undo>,
    lane: (String, &'static str), // where Add action adds: the owner's id ("" for the pill) and its lane
    icons: Rc<Vec<icons::Found>>,
    apps: Vec<String>, // the open ones, by name
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

const SHADES: [u32; 8] = [0xd97757, 0xf2c14e, 0x9bd8a9, 0x4fb3bf, 0x4285f4, 0x9b7ede, 0xe57399, 0xffffff];
const TYPING_PAUSE: Duration = Duration::from_millis(600);
const ICONS_SHOWN: usize = 200;

pub fn attach(ui: &SettingsWindow) {
    commit();
    STATE.with(|s| *s.borrow_mut() = State::default());
    let g = ui.global::<Rings>();
    let weak = ui.as_weak();
    // Each callback with the window, while it is there
    macro_rules! on {
        ($set:ident, |$ui:ident $(, $arg:ident)*| $body:expr) => {{
            let weak = weak.clone();
            g.$set(move |$($arg),*| {
                if let Some($ui) = weak.upgrade() {
                    $body
                }
            });
        }};
    }
    on!(on_open, |ui, id| {
        flush(&ui);
        show_ring(&ui, &id);
    });
    on!(on_add, |ui| {
        flush(&ui);
        let name = free_name(&store::snapshot(), "New ring");
        let mut id = String::new();
        settings::save(|s| id = add_ring(s, name));
        show_ring(&ui, &id);
    });
    on!(on_act, |ui, what, id| {
        flush(&ui);
        act(&ui, &what, &id);
    });
    on!(on_typed, |ui, what, id, text| typed(&ui, &what, &id, &text));
    on!(on_done, |ui| flush(&ui));
    on!(on_chose, |ui, what, id, i| {
        flush(&ui);
        chose(&ui, &what, &id, i.max(0) as usize);
    });
    on!(on_turn, |ui, v| {
        flush(&ui);
        let ring = ui.global::<Rings>().get_current();
        settings::save(|s| {
            if let Some(r) = ring_mut(s, &ring) {
                if v {
                    r.remove("off");
                } else {
                    r.insert("off".into(), true.into());
                }
            }
        });
        refresh(&ui);
    });
    on!(on_answer, |ui, yes| answer(&ui, yes));
    on!(on_key_down, |ui| key_down(&ui));
    on!(on_field_text, |ui, id, text| typed(&ui, "field", &id, &text));
    on!(on_field_on, |ui, id, v| set_field(&ui, &id, Change::On(v)));
    on!(on_field_pick, |ui, id, i| set_field(&ui, &id, Change::Pick(i.max(0) as usize)));
    on!(on_field_press, |ui, id| set_field(&ui, &id, Change::Press));
    on!(on_field_insert, |ui, id, i| set_field(&ui, &id, Change::Insert(i.max(0) as usize)));
    let near = ui.as_weak();
    g.on_near(move |x, y| {
        let pills = near.upgrade().map(|ui| ui.global::<Rings>().get_pills());
        let pills = pills.iter().flat_map(|p| p.iter());
        // over a pill, its own size round its centre
        pills.into_iter().find(|p| (p.x - x).abs() < p.w / 2.0 && (p.y - y).abs() < p.h / 2.0).map_or_else(SharedString::new, |p| p.id)
    });
    g.set_whens(model(WHENS.iter().map(|w| w.0.into()).collect()));
    refresh(ui);
}

// What is being typed goes into the settings now
fn flush(ui: &SettingsWindow) {
    match commit() {
        Some(After::Refill) => renew(ui),
        Some(_) => refresh(ui),
        None => {}
    }
}

// None: nothing was being typed. Needs no window: the pause after the last letter may end when it is closed
pub fn commit() -> Option<After> {
    let t = with(|s| {
        s.pause.stop();
        s.typing.take()
    })?;
    if t.what == "field" {
        return apply(&t.ring, &t.pill, &t.step, &t.id, Change::Text(&t.text));
    }
    settings::save(|s| match t.what.as_str() {
        "ring-name" => {
            if let Some(r) = ring_mut(s, &t.ring) {
                r.insert("name".into(), t.text.trim().into());
            }
        }
        "not-in" => {
            if let Some(r) = ring_mut(s, &t.ring) {
                set_list(r, "notApps", apps_of(&t.text));
            }
        }
        "pill-name" => {
            if let Some(p) = pill_mut(s, &t.ring, &t.pill) {
                p.insert("label".into(), t.text.trim().into());
            }
        }
        "rule-words" => set_words(s, &t.id, &t.text),
        "rule-apps" => {
            if let Some(r) = rule_mut(s, &t.id) {
                set_list(r, "apps", apps_of(&t.text));
            }
        }
        "rule-sites" => {
            if let Some(r) = rule_mut(s, &t.id) {
                set_list(r, "sites", split(&t.text, str::to_string));
            }
        }
        _ => {}
    });
    Some(After::Nothing)
}

fn typed(ui: &SettingsWindow, what: &str, id: &str, text: &str) {
    if what == "search" {
        return fill_sheet(ui);
    }
    let g = ui.global::<Rings>();
    let (ring, pill, step) = (g.get_current().to_string(), g.get_pill().to_string(), g.get_step().to_string());
    let same = with(|s| s.typing.as_ref().is_none_or(|t| t.what == what && t.id == id && t.ring == ring && t.pill == pill && t.step == step));
    if !same {
        // (without a refresh, which would take the letter just typed)
        commit();
    }
    let weak = ui.as_weak();
    with(|s| {
        s.typing = Some(Typing { what: what.into(), id: id.into(), text: text.into(), ring, pill, step });
        s.pause.start(TimerMode::SingleShot, TYPING_PAUSE, move || match weak.upgrade() {
            Some(ui) => flush(&ui),
            None => {
                commit();
            }
        });
    });
}

fn show_ring(ui: &SettingsWindow, id: &str) {
    let g = ui.global::<Rings>();
    close_sheet(ui);
    g.set_current(id.into());
    g.set_pill("".into());
    g.set_step("".into());
    let apps = pure::app_list(crate::win::top_windows()).into_iter().map(|(exe, _)| exe.trim_end_matches(".exe").to_string()).collect();
    with(|s| s.apps = apps);
    renew(ui);
}

pub fn open_pill(ui: &SettingsWindow, ring: &str, pill: &str) {
    flush(ui);
    let settings = store::snapshot();
    let Some(ring) = by_id(&settings["rings"], ring).or_else(|| rings::ring_of_pill(&settings, pill)) else { return };
    show_ring(ui, str_of(ring, "id"));
    if by_id(&ring["pills"], pill).is_some() {
        ui.global::<Rings>().set_pill(pill.into());
        renew(ui);
    }
}

fn act(ui: &SettingsWindow, what: &str, id: &str) {
    let g = ui.global::<Rings>();
    let settings = store::snapshot();
    let ring = g.get_current().to_string();
    let pill = g.get_pill().to_string();
    let max = room(&settings, &ring);
    let step = |f: &dyn Fn(&mut Settings)| {
        settings::save(|s| {
            if let Some(p) = pill_mut(s, &ring, &pill) {
                f(p);
            }
        });
    };
    match what {
        "back" => {
            g.set_pill("".into());
            g.set_step("".into());
        }
        "ring-up" | "ring-down" => {
            let by = if what == "ring-up" { -1 } else { 1 };
            if let Some(other) = neighbour(&settings, &ring, by) {
                settings::save(|s| move_ring(s, &ring, &other, by));
            }
        }
        "ring-copy" => {
            let Some(from) = by_id(&settings["rings"], &ring) else { return };
            let name = free_name(&settings, &format!("{} copy", short(&ring_name(from), NAME_MAX - 7)));
            let mut new = None;
            settings::save(|s| new = copy_ring(s, &ring, name));
            if let Some(new) = new {
                return show_ring(ui, &new);
            }
        }
        "ring-delete" => return ask(ui, &settings, Ask::Ring(ring)),
        "ring-key" => return record(ui, Record::Ring(ring)),
        "ring-key-remove" => settings::save(|s| {
            if let Some(r) = ring_mut(s, &ring) {
                let left = array(r, "hotkeys").iter().filter(|k| *k != id).cloned().collect();
                set_list(r, "hotkeys", left);
            }
        }),
        "rule-add" => settings::save(|s| add_rule(s, &ring)),
        "rule-remove" => undoable("Deleted the rule".into(), |s| array(s, "rules").retain(|r| r["id"] != id)),
        "pill-edit" => {
            g.set_pill(id.into());
            g.set_step("".into());
        }
        "pill" => {
            // a pill that only opens a ring shows that ring; its menu edits the pill
            let found = by_id(&settings["rings"], &ring).and_then(|r| by_id(&r["pills"], id));
            if let Some(sub) = found.and_then(folder).filter(|r| by_id(&settings["rings"], r).is_some()) {
                return show_ring(ui, sub);
            }
            g.set_pill(id.into());
            g.set_step("".into());
        }
        "pill-trade" => settings::save(|s| trade(s, &ring, id, &g.get_over())),
        "pill-left" | "pill-right" => {
            let by = if what == "pill-left" { -1 } else { 1 };
            if let Some(other) = by_id(&settings["rings"], &ring).and_then(|r| beside(r, id, by)) {
                settings::save(|s| trade(s, &ring, id, &other));
            }
        }
        "pill-copy" => {
            let from = if id.is_empty() { &pill } else { id };
            let mut new = None;
            settings::save(|s| new = copy_pill(s, &ring, from, max));
            if let Some(new) = new.filter(|_| id.is_empty()) {
                g.set_pill(new.into());
                g.set_step("".into());
            }
        }
        "pill-place" => settings::save(|s| {
            if let Some(r) = ring_mut(s, &ring) {
                let pills = array(r, "pills");
                if let Some(i) = pills.iter().position(|p| p["id"] == pill.as_str()) {
                    place(pills, i, usize::MAX, max);
                }
            }
        }),
        "pill-delete" => return ask(ui, &settings, Ask::Pill(ring, if id.is_empty() { pill } else { id.into() })),
        "pill-key" => return record(ui, Record::Pill(ring, pill)),
        "pill-key-remove" => step(&|p| {
            p.remove("hotkey");
        }),
        "shade" => step(&|p| {
            if id.is_empty() {
                p.remove("color");
            } else {
                p.insert("color".into(), id.into());
            }
        }),
        "icon" => {
            let found = with(|s| s.icons.iter().find(|i| i.name == id).map(|i| i.path.clone()));
            if let Some(path) = found {
                icons::learn(id, path);
            }
            step(&|p| {
                p.insert("icon".into(), id.into());
                p.insert("iconSet".into(), true.into());
                if id.is_empty() {
                    p.remove("iconOnly");
                }
            });
            close_sheet(ui);
        }
        "step" => {
            let open = g.get_step() == id;
            g.set_step(if open { "" } else { id }.into());
        }
        "step-up" => step(&|p| move_step(p, id, -1)),
        "step-down" => step(&|p| move_step(p, id, 1)),
        "step-copy" => {
            let mut new = None;
            settings::save(|s| new = pill_mut(s, &ring, &pill).and_then(|p| copy_step(p, id)));
            if let Some(new) = new {
                g.set_step(new.into());
            }
        }
        "step-delete" => {
            let steps = by_id(&settings["rings"], &ring).and_then(|r| by_id(&r["pills"], &pill)).map_or(&[][..], |p| items(&p["steps"]));
            let title = step_at(steps, id).map_or(String::new(), steps::title);
            deleting(&title, |s| {
                if let Some(p) = pill_mut(s, &ring, &pill) {
                    delete_step(p, id);
                }
            });
            g.set_step("".into());
        }
        "sheet-pill" => return open_sheet(ui, "pill", ("", "")),
        "sheet-icon" => return open_sheet(ui, "icon", ("", "")),
        "sheet-action" => return open_sheet(ui, "action", ("", "")),
        "sheet-yesSteps" => return open_sheet(ui, "action", (id, "yesSteps")),
        "sheet-noSteps" => return open_sheet(ui, "action", (id, "noSteps")),
        "sheet-close" => return close_sheet(ui),
        "picked" => picked(ui, &settings, id, max),
        "record-end" => {
            let hotkey = with(|s| s.record.take()).is_some_and(|r| !matches!(r, Record::Field(_)));
            g.set_recording(false);
            if hotkey {
                stop_recording();
            }
            return;
        }
        "undo" => {
            if let Some(u) = with(|s| s.undo.take()) {
                settings::save(|s| {
                    s.insert("rings".into(), u.before.0);
                    s.insert("rules".into(), u.before.1);
                });
            }
        }
        _ => {}
    }
    renew(ui);
}

fn chose(ui: &SettingsWindow, what: &str, id: &str, i: usize) {
    let ring = ui.global::<Rings>().get_current().to_string();
    let settings = store::snapshot();
    let app = with(|s| s.apps.get(i).cloned());
    let add = |o: &mut Settings, key: &str| {
        let was = apps_text(o.get(key).unwrap_or(&Value::Null));
        set_list(o, key, apps_of(&format!("{was},{}", app.as_deref().unwrap_or(""))));
    };
    match what {
        "rule-when" => settings::save(|s| set_when(s, id, i)),
        "rule-apps" => settings::save(|s| {
            if let Some(r) = rule_mut(s, id) {
                add(r, "apps");
            }
        }),
        "not-in" => settings::save(|s| {
            if let Some(r) = ring_mut(s, &ring) {
                add(r, "notApps");
            }
        }),
        "tap" => {
            let tap = by_id(&settings["rings"], &ring).and_then(|r| taps(&settings, r).into_iter().nth(i));
            if let Some((tap, _)) = tap {
                let max = room(&settings, &ring);
                settings::save(|s| {
                    set_tap(s, &ring, &tap, max);
                });
            }
        }
        _ => {}
    }
    renew(ui);
}

// --- Deleting and undo ---

fn parts(settings: &Value) -> (Value, Value) {
    (settings["rings"].clone(), settings["rules"].clone())
}

fn deleting(name: &str, f: impl FnOnce(&mut Settings)) {
    undoable(format!("Deleted “{}”", short(name, NAME_MAX)), f);
}

fn undoable(text: String, f: impl FnOnce(&mut Settings)) {
    let before = parts(&store::snapshot());
    settings::save(f);
    let after = parts(&store::snapshot());
    with(|s| s.undo = (before != after).then_some(Undo { text, before, after }));
}

fn ask(ui: &SettingsWindow, settings: &Value, what: Ask) {
    let ring = |id: &str| by_id(&settings["rings"], id);
    let (name, body) = match &what {
        Ask::Ring(id) => {
            let Some(r) = ring(id) else { return };
            let pills = items(&r["pills"]).len();
            let also = if parent(settings, id).is_some() { ", and the pill that opens it" } else { "" };
            (ring_name(r), format!("The ring and its {pills} {} go{also}.", if pills == 1 { "pill" } else { "pills" }))
        }
        Ask::Pill(r, id) => {
            let Some(p) = ring(r).and_then(|r| by_id(&r["pills"], id)) else { return };
            (pill_name(settings, p), String::new())
        }
    };
    let g = ui.global::<Rings>();
    g.set_ask(format!("Delete “{}”?", short(&name, NAME_MAX)).into());
    g.set_ask_body(body.into());
    with(|s| s.ask = Some(what));
}

fn answer(ui: &SettingsWindow, yes: bool) {
    let g = ui.global::<Rings>();
    g.set_ask("".into());
    let Some(what) = with(|s| s.ask.take()).filter(|_| yes) else { return };
    let settings = store::snapshot();
    match what {
        Ask::Ring(id) => {
            let name = by_id(&settings["rings"], &id).map_or(String::new(), ring_name);
            let next = parent(&settings, &id).map(|r| str_of(r, "id").to_string());
            deleting(&name, |s| delete_ring(s, &id));
            let settings = store::snapshot();
            let next = next.or_else(|| tree(&settings).first().map(|(r, _)| str_of(r, "id").to_string()));
            show_ring(ui, &next.unwrap_or_default());
        }
        Ask::Pill(ring, id) => {
            let name = by_id(&settings["rings"], &ring).and_then(|r| by_id(&r["pills"], &id)).map_or(String::new(), |p| pill_name(&settings, p));
            deleting(&name, |s| delete_pill(s, &ring, &id));
            g.set_pill("".into());
            g.set_step("".into());
            renew(ui);
        }
    }
}

// --- The lists to add from ---

fn open_sheet(ui: &SettingsWindow, which: &str, (owner, lane): (&str, &'static str)) {
    let g = ui.global::<Rings>();
    with(|s| s.lane = (owner.into(), lane));
    g.set_search("".into());
    g.set_rows(model(Vec::new()));
    g.set_icons(model(Vec::new()));
    if which == "icon" && with(|s| s.icons.is_empty()) {
        // megabytes of JSON: read on a worker, dropped with the list
        let weak = ui.as_weak();
        core::spawn_job("icon list", move || {
            let found = icons::all();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                if ui.global::<Rings>().get_sheet() == "icon" {
                    with(|s| s.icons = Rc::new(found));
                    fill_sheet(&ui);
                }
            });
        });
    }
    g.set_sheet(which.into());
    fill_sheet(ui);
}

fn close_sheet(ui: &SettingsWindow) {
    let g = ui.global::<Rings>();
    g.set_sheet("".into());
    g.set_rows(model(Vec::new()));
    g.set_icons(model(Vec::new()));
    with(|s| s.icons = Rc::default());
}

fn library_icon(name: &str) -> SharedString {
    icons::library(name).unwrap_or("").into()
}

fn fill_sheet(ui: &SettingsWindow) {
    let g = ui.global::<Rings>();
    let search = g.get_search().to_lowercase();
    let words: Vec<&str> = search.split_whitespace().collect();
    let fits = |text: &str| words.iter().all(|w| text.to_lowercase().contains(w));
    if g.get_sheet() == "icon" {
        let icons = with(|s| s.icons.clone());
        let found = icons.iter().filter(|i| i.has(&words)).take(ICONS_SHOWN);
        g.set_icons(model(found.map(|i| IconCell { name: i.name.as_str().into(), path: i.path.as_str().into(), filled: i.filled }).collect()));
        return;
    }
    let settings = store::snapshot();
    // (id, group, name, icon)
    let mut all: Vec<(String, String, String, SharedString)> = Vec::new();
    if g.get_sheet() == "action" {
        all.extend(steps::kinds().into_iter().map(|k| (k.ty.to_string(), k.group.to_string(), k.title.to_string(), library_icon(k.icon))));
    } else {
        let icon = |p: &Value| library_icon(&rings::pill_icon(&settings, p));
        all.push(("empty".into(), String::new(), "Empty pill".into(), library_icon("plus")));
        all.extend(
            items(&settings["library"]["pills"]).iter().map(|p| (format!("lib:{}", str_of(p, "id")), "library".into(), pill_name(&settings, p), icon(p))),
        );
        all.extend(
            ready_made(&settings, &g.get_current()).iter().enumerate().map(|(i, (name, p))| (format!("ready:{i}"), "ready".into(), name.to_string(), icon(p))),
        );
    }
    all.retain(|r| fits(&r.2));
    let rows = (0..all.len()).map(|i| {
        let (id, group, text, icon) = &all[i];
        PickRow { id: id.into(), text: text.into(), icon: icon.clone(), line: i > 0 && all[i - 1].1 != *group }
    });
    g.set_rows(model(rows.collect()));
}

// The ready-made pills as this ring needs them: one that opens with nothing selected gets those that ask for the text
fn ready_made(settings: &Value, ring: &str) -> Vec<(&'static str, Value)> {
    if rules_of(settings, ring).any(|r| r["when"] == "nothing") {
        steps::ready_made_typed()
    } else {
        steps::ready_made()
    }
}

fn picked(ui: &SettingsWindow, settings: &Value, id: &str, max: usize) {
    let g = ui.global::<Rings>();
    let (ring, pill) = (g.get_current().to_string(), g.get_pill().to_string());
    let action = g.get_sheet() == "action";
    close_sheet(ui);
    if action {
        let (owner, lane) = with(|s| s.lane.clone());
        let Some(steps) = by_id(&settings["rings"], &ring).and_then(|r| by_id(&r["pills"], &pill)).map(|p| items(&p["steps"])) else { return };
        let before = match step_at(steps, &owner) {
            Some(o) => [steps::path_to(steps, &owner), items(&o[lane]).to_vec()].concat(),
            None => steps.to_vec(),
        };
        let mut step = steps::new_step(id, &before, settings);
        let new = steps::free_id(steps);
        step["id"] = new.as_str().into();
        settings::save(|s| {
            if let Some(p) = pill_mut(s, &ring, &pill) {
                add_step(p, &owner, lane, step);
            }
        });
        g.set_step(new.into());
        return;
    }
    let new = match id.split_once(':') {
        Some(("ready", i)) => i.parse().ok().and_then(|i: usize| ready_made(settings, &ring).into_iter().nth(i)).map(|(_, mut p)| {
            steps::fit_model(&mut p, settings);
            p
        }),
        Some((_, id)) => by_id(&settings["library"]["pills"], id).cloned().map(|mut p| {
            if let Some(o) = p.as_object_mut() {
                // (its key stays with the library's)
                o.remove("hotkey");
            }
            p
        }),
        None => Some(json!({"label": "New pill", "icon": "auto", "input": "none", "hint": "", "steps": []})),
    };
    let Some(new) = new else { return };
    let mut made = None;
    settings::save(|s| made = add_pill(s, &ring, new, usize::MAX, max));
    if let Some(made) = made.filter(|_| id == "empty") {
        g.set_pill(made.into());
    }
}

// --- Actions ---

fn set_field(ui: &SettingsWindow, field: &str, change: Change) {
    flush(ui);
    let g = ui.global::<Rings>();
    change_step(ui, &g.get_current(), &g.get_pill(), &g.get_step(), field, change);
}

// None: the action is gone
fn apply(ring: &str, pill: &str, step: &str, field: &str, change: Change) -> Option<After> {
    let settings = store::snapshot();
    let steps = items(&by_id(&by_id(&settings["rings"], ring)?["pills"], pill)?["steps"]);
    let mut path = steps::path_to(steps, step);
    let i = path.len().checked_sub(1)?;
    let was = path[i].clone();
    let after = steps::set(&mut path, i, field, change, &settings);
    if path[i] != was {
        let put = |s: &mut Settings| {
            if let Some(p) = pill_mut(s, ring, pill) {
                put_step(array(p, "steps"), &path[i]);
                sync_input(p);
            }
        };
        // Another model than Jev takes no questions
        if items(&was["questions"]).is_empty() || path[i]["questions"].is_array() {
            settings::save(put);
        } else {
            undoable("Removed the questions".into(), put);
        }
    }
    Some(after)
}

fn change_step(ui: &SettingsWindow, ring: &str, pill: &str, step: &str, field: &str, change: Change) {
    let Some(after) = apply(ring, pill, step, field, change) else { return };
    match after {
        After::Nothing => refresh(ui),
        After::Refill => renew(ui),
        After::Browse { id, folder } => {
            let (weak, ring, pill, step) = (ui.as_weak(), ring.to_string(), pill.to_string(), step.to_string());
            let owner = crate::hwnd_of(ui.window()).unwrap_or_default().0 as isize;
            core::spawn_job("file picker", move || {
                let Some(path) = browse(HWND(owner as _), folder) else { return };
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    change_step(&ui, &ring, &pill, &step, &id, Change::Text(&path));
                    renew(&ui);
                });
            });
        }
        After::Record { id } => record(ui, Record::Field(id)),
    }
}

// Windows' own dialog, on a worker of its own
fn browse(owner: HWND, folder: bool) -> Option<String> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let picked = (|| {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            dialog.SetOptions(dialog.GetOptions().ok()? | if folder { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST }).ok()?;
            dialog.Show(Some(owner)).ok()?;
            let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as _));
            path
        })();
        if com {
            CoUninitialize();
        }
        picked
    }
}

// --- Recording keys ---

fn record(ui: &SettingsWindow, who: Record) {
    let hotkey = !matches!(who, Record::Field(_));
    with(|s| s.record = Some(who));
    let g = ui.global::<Rings>();
    g.set_record_note("".into());
    g.set_recording(true);
    if hotkey {
        let weak = ui.as_weak();
        record_key(move |h| {
            if let Some(ui) = weak.upgrade() {
                heard(&ui, h);
            }
        });
    }
}

// The key that is down now with its modifiers: (their signs, its name); None: only modifiers, or one without a name
fn pressed() -> Option<(String, &'static str)> {
    let down = |vk: u16| unsafe { GetKeyState(vk.into()) } < 0;
    let mods: String = [(0x11, '^'), (0x12, '!'), (0x10, '+')].iter().filter(|m| down(m.0)).map(|m| m.1).collect();
    let win = if down(0x5B) || down(0x5C) { "#" } else { "" };
    // (not the mouse's buttons)
    let vk = (0x08..=0xFE).find(|&vk| pure::catch_mod(vk) == 0 && down(vk))?;
    let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX) } as u16;
    let ext = scan & 0xFF00 != 0 || matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x6F);
    Some((format!("{mods}{win}"), pure::catch_key_name(vk, scan & 0xFF, ext)?))
}

// An action types any key, so its recorder isn't the hotkeys'; Esc ends it
fn key_down(ui: &SettingsWindow) {
    let Some(id) = with(|s| match &s.record {
        Some(Record::Field(id)) => Some(id.clone()),
        _ => None,
    }) else {
        return;
    };
    let Some((mods, key)) = pressed() else { return };
    with(|s| s.record = None);
    ui.global::<Rings>().set_recording(false);
    if !mods.is_empty() || key != "Esc" {
        set_field(ui, &id, Change::Text(&format!("{mods}{key}")));
        renew(ui);
    }
}

fn heard(ui: &SettingsWindow, heard: Heard) {
    let g = ui.global::<Rings>();
    let key = match heard {
        Heard::Held(mods) => return g.set_record_note(mods.into()),
        Heard::Refused(why) => return g.set_record_note(why.into()),
        Heard::Key(key) => Some(key),
        Heard::End => None,
    };
    g.set_recording(false);
    let Some((who, key)) = with(|s| s.record.take()).zip(key) else { return };
    settings::save(|s| match who {
        Record::Ring(ring) => {
            if let Some(r) = ring_mut(s, &ring) {
                let keys = array(r, "hotkeys");
                if !keys.iter().any(|k| *k == key) {
                    keys.push(key.into());
                }
            }
        }
        Record::Pill(ring, pill) => {
            if let Some(p) = pill_mut(s, &ring, &pill) {
                p.insert("hotkey".into(), key.into());
            }
        }
        Record::Field(_) => {}
    });
    renew(ui);
}

// --- Filling the window ---

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(rows))
}

// The rows a list shows: the same ones changed in place, so a field keeps the keyboard; others anew
fn fill<T: Clone + PartialEq + 'static>(old: ModelRc<T>, new: Vec<T>, fresh: bool, same: impl Fn(&T, &T) -> bool) -> ModelRc<T> {
    if fresh || old.row_count() != new.len() || !old.iter().zip(&new).all(|(a, b)| same(&a, b)) {
        return model(new);
    }
    for (i, row) in new.into_iter().enumerate() {
        if old.row_data(i).as_ref() != Some(&row) {
            old.set_row_data(i, row);
        }
    }
    old
}

pub fn refresh(ui: &SettingsWindow) {
    show(ui, false);
}

// The fields too as they are saved, not as they were typed
fn renew(ui: &SettingsWindow) {
    show(ui, true);
}

fn show(ui: &SettingsWindow, fresh: bool) {
    let settings = store::snapshot();
    let g = ui.global::<Rings>();
    let rows = tree(&settings);
    let nav = rows.iter().map(|(r, sub)| NavRing { id: str_of(r, "id").into(), name: ring_name(r).into(), on: r["off"] != true, sub: *sub }).collect();
    g.set_list(fill(g.get_list(), nav, false, |a, b| a.id == b.id));
    if by_id(&settings["rings"], &g.get_current()).is_none() {
        g.set_current(rows.first().map_or("", |(r, _)| str_of(r, "id")).into());
        g.set_pill("".into());
        g.set_step("".into());
    }
    let undo = with(|s| {
        if s.undo.as_ref().is_some_and(|u| u.after.0 != settings["rings"] || u.after.1 != settings["rules"]) {
            s.undo = None;
        }
        s.undo.as_ref().map_or(SharedString::new(), |u| u.text.as_str().into())
    });
    g.set_undo(undo);
    let Some(ring) = by_id(&settings["rings"], &g.get_current()) else { return };
    show_picture(&g, &settings, ring);
    if !g.get_pill().is_empty() {
        match by_id(&ring["pills"], &g.get_pill()) {
            Some(pill) => return show_pill(&g, &settings, pill, fresh),
            None => {
                g.set_pill("".into());
                g.set_step("".into());
            }
        }
    }
    show_rules(&g, &settings, ring, fresh);
}

fn show_picture(g: &Rings<'_>, settings: &Value, ring: &Value) {
    let look = look_of(settings, ring);
    let pills = items(&ring["pills"]);
    let only = rings::icons_only(settings, ring);
    let press = Press::empty(1);
    let shown: Vec<(&Value, Value)> = order(pills).into_iter().map(|i| (&pills[i], rings::pill_item(settings, &pills[i], &press, "", only))).collect();
    let (rows, reach) = picture(&look, shown.iter().map(|(_, item)| item["iconOnly"] == true));
    let rows = rows.into_iter().zip(&shown).map(|((x, y, w, h), (pill, item))| RingPill {
        id: str_of(pill, "id").into(),
        label: pill_name(settings, pill).into(),
        art: art(item),
        only: item["iconOnly"] == true,
        x,
        y,
        w,
        h,
    });
    g.set_pills(fill(g.get_pills(), rows.collect(), false, |a, b| a.id == b.id));
    g.set_reach_x(reach.0);
    g.set_reach_y(reach.1);
    g.set_full(shown.len() >= pure::ring_max(look.formation));
}

// Each pill's centre and size, from the ring's own layout, and half the size they take together
type Boxes = Vec<(f32, f32, f32, f32)>;
fn picture(look: &pure::RingLook, only: impl Iterator<Item = bool>) -> (Boxes, (f32, f32)) {
    let sizes: Vec<(f32, f32)> = only.map(|o| if o { (look.icon_d(), look.icon_d()) } else { (look.w, look.h) }).collect();
    let widths: Vec<f32> = sizes.iter().map(|s| s.0).collect();
    let boxes: Boxes = pure::ring_layout(&widths, look).into_iter().zip(sizes).map(|((x, y), (w, h))| (x, y, w, h)).collect();
    let reach = boxes.iter().fold((1.0f32, 1.0f32), |r, b| (r.0.max(b.0.abs() + b.2 / 2.0), r.1.max(b.1.abs() + b.3 / 2.0)));
    (boxes, reach)
}

fn hex(s: &str) -> Option<Color> {
    let n = u32::from_str_radix(s.strip_prefix('#').filter(|s| s.len() == 6)?, 16).ok()?;
    Some(Color::from_argb_encoded(0xFF00_0000 | n))
}

// A pill's icon as the ring draws it (app.rs Look::of)
fn art(item: &Value) -> Art {
    let (name, file) = (str_of(item, "icon"), str_of(item, "iconFile"));
    let mut art = Art::default();
    if !file.is_empty() {
        if let Some(img) = attach::icon(Path::new(file), 48) {
            art.has_img = true;
            art.img = img;
        }
    } else if let Some(logo) = icons::get(name) {
        (art.path, art.filled, art.own, art.ink) = (logo.path.into(), true, true, look::mark(logo.color));
    } else if let Some((path, filled)) = icons::prefixed(name) {
        (art.path, art.filled) = (path.into(), filled);
    } else if let Some(path) = icons::library(name) {
        art.path = path.into();
    }
    if let Some(ink) = hex(str_of(item, "iconColor")) {
        (art.own, art.ink) = (true, ink);
    }
    art
}

// That field holds what isn't saved yet
fn typing(what: &str) -> bool {
    with(|s| s.typing.as_ref().is_some_and(|t| t.what == what))
}

fn show_rules(g: &Rings<'_>, settings: &Value, ring: &Value, fresh: bool) {
    let id = str_of(ring, "id");
    if fresh || (!typing("ring-name") && g.get_name().trim() != str_of(ring, "name")) {
        g.set_name(str_of(ring, "name").into());
    }
    g.set_on(ring["off"] != true);
    let rules = rules_of(settings, id).map(|r| {
        let when = when_of(r);
        let words = when.and_then(|_| words_field(str_of(r, "when")));
        RingRule {
            id: str_of(r, "id").into(),
            kind: when.map_or(-1, |w| w as i32),
            words_label: words.map_or("", |w| w.1).into(),
            words_hint: words.map_or("", |w| w.2).into(),
            words: words.map_or(String::new(), |w| if w.0 == "pattern" { str_of(r, w.0).to_string() } else { joined(&r[w.0]) }).into(),
            apps: apps_text(&r["apps"]).into(),
            sites: joined(&r["sites"]).into(),
            has_sites: !items(&r["sites"]).is_empty(),
        }
    });
    g.set_rules(fill(g.get_rules(), rules.collect(), fresh, |a, b| a.id == b.id && a.kind == b.kind));
    let from = items(&settings["rings"]).iter().flat_map(|r| items(&r["pills"]).iter().map(move |p| (r, p))).filter(|(_, p)| opens(p, id));
    let from: Vec<String> = from.map(|(r, p)| format!("{} in {}", pill_name(settings, p), ring_name(r))).collect();
    g.set_opens_from(from.join(", ").into());
    g.set_open_apps(fill(g.get_open_apps(), with(|s| s.apps.iter().map(|a| a.into()).collect()), false, |a, b| a == b));
    if fresh || (!typing("not-in") && apps_of(&g.get_not_in()) != items(&ring["notApps"])) {
        g.set_not_in(apps_text(&ring["notApps"]).into());
    }
    let keys: Vec<&str> = items(&ring["hotkeys"]).iter().filter_map(Value::as_str).collect();
    g.set_keys(model(keys.iter().map(|k| Named { id: (*k).into(), text: keys::label(k).into() }).collect()));
    g.set_keys_warn(key_warn(settings, &keys, id).into());
    let taps = taps(settings, ring);
    g.set_tap(taps.iter().position(|(t, _)| ring["tap"] == t.as_str()).unwrap_or(0) as i32);
    g.set_taps(model(taps.iter().map(|(_, name)| name.into()).collect()));
    let aside = items(&ring["pills"]).iter().filter(|p| str_of(p, "slot").is_empty());
    g.set_aside(model(aside.map(|p| Named { id: str_of(p, "id").into(), text: pill_name(settings, p).into() }).collect()));
    g.set_can_up(neighbour(settings, id, -1).is_some());
    g.set_can_down(neighbour(settings, id, 1).is_some());
}

fn show_pill(g: &Rings<'_>, settings: &Value, pill: &Value, fresh: bool) {
    if fresh || (!typing("pill-name") && g.get_label().trim() != str_of(pill, "label")) {
        g.set_label(str_of(pill, "label").into());
    }
    g.set_art(art(&rings::pill_item(settings, pill, &Press::empty(1), "", false)));
    let color = str_of(pill, "color").to_lowercase();
    let mut shades: Vec<String> = SHADES.iter().map(|c| format!("#{c:06x}")).collect();
    if hex(&color).is_some() && !shades.contains(&color) {
        shades.push(color.clone());
    }
    g.set_shades(fill(g.get_shades(), shades.iter().map(|s| Shade { hex: s.into(), color: hex(s).unwrap_or_default() }).collect(), false, |a, b| {
        a.hex == b.hex
    }));
    g.set_shade(color.into());
    g.set_off_ring(str_of(pill, "slot").is_empty());
    g.set_dial(pill["dial"].is_object());
    let key = str_of(pill, "hotkey");
    g.set_key(keys::label(key).into());
    g.set_key_warn(if key.is_empty() { String::new() } else { key_warn(settings, &[key], str_of(pill, "id")) }.into());

    let steps = items(&pill["steps"]);
    let mut rows = Vec::new();
    step_rows(settings, steps, steps, 0, &mut rows);
    // What a card's own triangle says isn't said again above the cards
    let shown = |p: &String| rows.iter().any(|r| r.warn.lines().any(|w| p.ends_with(w)));
    let problems: Vec<String> = steps::problems(pill, settings).into_iter().filter(|p| !shown(p)).collect();
    g.set_problems(problems.join("\n").into());
    g.set_steps(fill(g.get_steps(), rows, false, |a, b| a.id == b.id && a.kind == b.kind && a.lane == b.lane));
    let path = steps::path_to(steps, &g.get_step());
    let (fields, names) = match path.len().checked_sub(1) {
        Some(i) => {
            let names = steps::data_before(&path, i).into_iter().map(|d| d.0.into()).collect();
            (steps::fields(&path, i, settings), names)
        }
        None => (Vec::new(), Vec::new()),
    };
    g.set_fields(fill(g.get_fields(), fields, fresh, |a: &FormField, b| a.id == b.id && a.kind == b.kind));
    g.set_data_names(fill(g.get_data_names(), names, false, |a, b| a == b));
}

fn step_rows(settings: &Value, all: &[Value], list: &[Value], depth: usize, rows: &mut Vec<StepRow>) {
    for (i, step) in list.iter().enumerate() {
        let id = str_of(step, "id");
        let path = steps::path_to(all, id);
        let fields = path.len().checked_sub(1).map_or(Vec::new(), |i| steps::fields(&path, i, settings));
        let warn: Vec<&str> = fields.iter().map(|f| f.warn.as_str()).filter(|w| !w.is_empty()).collect();
        rows.push(StepRow {
            kind: "step".into(),
            id: id.into(),
            lane: "".into(),
            depth: depth as i32,
            icon: library_icon(steps::icon(step)),
            title: steps::title(step).into(),
            summary: steps::summary(step, settings).into(),
            warn: warn.join("\n").into(),
            first: i == 0,
            last: i + 1 == list.len(),
        });
        if !steps::has_lanes(step) || depth + 1 >= DEPTH {
            continue;
        }
        for (lane, title) in LANES {
            rows.push(StepRow { kind: "lane".into(), id: id.into(), lane: lane.into(), depth: depth as i32 + 1, title: title.into(), ..Default::default() });
            step_rows(settings, all, items(&step[lane]), depth + 1, rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock() -> Settings {
        serde_json::from_str::<Value>(crate::assets::DEFAULTS_JSON).unwrap().as_object().unwrap().clone()
    }

    fn ring<'a>(s: &'a Settings, id: &str) -> &'a Value {
        by_id(&s["rings"], id).unwrap()
    }

    fn pill<'a>(s: &'a Settings, r: &str, id: &str) -> &'a Value {
        by_id(&ring(s, r)["pills"], id).unwrap()
    }

    fn names(s: &Settings, r: &str) -> Vec<String> {
        let pills = items(&ring(s, r)["pills"]);
        order(pills).into_iter().map(|i| str_of(&pills[i], "id").to_string()).collect()
    }

    // `a` with every pill's slot blanked
    fn no_slots(s: &Settings) -> Value {
        let mut v = Value::Object(s.clone());
        for r in v["rings"].as_array_mut().unwrap() {
            for p in r["pills"].as_array_mut().unwrap() {
                p["slot"] = "".into();
            }
        }
        v
    }

    #[test]
    fn a_rename_changes_only_the_name() {
        let (was, mut s) = (stock(), stock());
        pill_mut(&mut s, "text", "sel_case").unwrap().insert("label".into(), "Case".into());
        assert_ne!(s, was);
        pill_mut(&mut s, "text", "sel_case").unwrap().insert("label".into(), "Change case".into());
        assert_eq!(s, was, "and back again nothing is left of it");
        ring_mut(&mut s, "text").unwrap().insert("name".into(), "Text".into());
        s["rings"][0]["name"] = was["rings"][0]["name"].clone();
        assert_eq!(s, was);
    }

    #[test]
    fn what_is_shown_saves_back_as_it_was() {
        let was = stock();
        let mut s = was.clone();
        // the rules' own text put back, and the input as it is worked out from the actions
        for r in items(&was["rules"]) {
            let id = str_of(r, "id");
            assert!(when_of(r).is_some(), "{id}");
            if let Some((key, ..)) = words_field(str_of(r, "when")).filter(|w| r.get(w.0).is_some()) {
                set_words(&mut s, id, &joined(&r[key]));
            }
            set_list(rule_mut(&mut s, id).unwrap(), "apps", apps_of(&apps_text(&r["apps"])));
        }
        for r in items(&was["rings"]) {
            for p in items(&r["pills"]) {
                sync_input(pill_mut(&mut s, str_of(r, "id"), str_of(p, "id")).unwrap());
            }
        }
        assert_eq!(s, was);
    }

    #[test]
    fn moving_a_pill_keeps_every_pill() {
        let (was, mut s) = (stock(), stock());
        assert_eq!(names(&s, "text")[..3], ["sel_search", "sel_translate", "sel_case"]);
        trade(&mut s, "text", "sel_case", "sel_search");
        assert_eq!(names(&s, "text")[..3], ["sel_case", "sel_translate", "sel_search"]);
        assert_eq!(no_slots(&s), no_slots(&was), "only places changed");
        trade(&mut s, "text", "sel_case", "sel_search");
        assert_eq!(s, was);
        // round the ring's end
        assert_eq!(beside(ring(&s, "text"), "sel_search", -1).as_deref(), Some("sel_ai"));
        assert_eq!(beside(ring(&s, "text"), "sel_ai", 1).as_deref(), Some("sel_search"));
    }

    #[test]
    fn pills_come_and_go() {
        let (was, mut s) = (stock(), stock());
        pill_mut(&mut s, "text", "sel_search").unwrap().insert("hotkey".into(), "^!s".into());
        pill_mut(&mut s, "text", "sel_search").unwrap().insert("mystery".into(), json!({"a": [1, null]}));
        let new = copy_pill(&mut s, "text", "sel_search", 10).unwrap();
        assert_eq!(names(&s, "text")[..3], ["sel_search".to_string(), new.clone(), "sel_translate".into()]);
        let copy = pill(&s, "text", &new);
        assert_eq!((str_of(copy, "label"), copy.get("hotkey")), ("Search copy", None));
        assert_eq!(copy["mystery"], json!({"a": [1, null]}), "what the page doesn't know comes along");
        ring_mut(&mut s, "text").unwrap().insert("tap".into(), new.as_str().into());
        delete_pill(&mut s, "text", &new);
        assert_eq!(ring(&s, "text")["tap"], "ring");
        assert_eq!(no_slots(&s)["rings"][0]["pills"][1], no_slots(&was)["rings"][0]["pills"][1]);
        // a full ring takes no more
        assert_eq!(add_pill(&mut s, "text", json!({"steps": []}), usize::MAX, 6), None);
        assert_eq!(items(&ring(&s, "text")["pills"]).len(), 6);
    }

    #[test]
    fn the_quick_tap_leaves_no_pill_behind() {
        let mut s = stock();
        pill_mut(&mut s, "text", "sel_note").unwrap().insert("slot".into(), "".into());
        assert!(set_tap(&mut s, "text", "sel_note", 10));
        assert!(!names(&s, "text").contains(&"sel_note".to_string()));
        assert!(!set_tap(&mut s, "text", "ring", 5), "no room for the old one");
        assert_eq!(ring(&s, "text")["tap"], "sel_note");
        assert!(set_tap(&mut s, "text", "ring", 10));
        assert_eq!(names(&s, "text").last().unwrap(), "sel_note");
    }

    #[test]
    fn rings_copy_move_and_go() {
        let (was, mut s) = (stock(), stock());
        let list = |s: &Settings| tree(&Value::Object(s.clone())).iter().map(|(r, sub)| (str_of(r, "id").to_string(), *sub)).collect::<Vec<_>>();
        let row = |id: &str, sub: bool| (id.to_string(), sub);
        assert_eq!(list(&s), [row("files", false), row("text", false), row("ai", true), row("nothing", false), row("programs", true)]);
        let other = neighbour(&Value::Object(s.clone()), "text", -1).unwrap();
        assert_eq!(other, "files");
        move_ring(&mut s, "text", &other, -1);
        assert_eq!(list(&s)[0], row("text", false));
        let copy = copy_ring(&mut s, "text", "Text copy".into()).unwrap();
        assert_eq!(rules_of(&Value::Object(s.clone()), &copy).count(), 1);
        assert_eq!(items(&ring(&s, &copy)["pills"]).len(), 6);
        delete_ring(&mut s, &copy);
        assert_eq!(items(&s["rules"]).len(), 3);
        // a sub ring takes the pill that opens it along
        delete_ring(&mut s, "ai");
        assert!(by_id(&ring(&s, "text")["pills"], "sel_ai").is_none());
        for r in ["nothing", "files", "programs"] {
            assert_eq!(ring(&s, r), ring(&was, r));
        }
        let new = add_ring(&mut s, "New ring".into());
        assert_eq!(ring(&s, &new)["look"]["formation"], "circle");
        let rules = items(&s["rules"]);
        assert!(rules.iter().position(|r| r["ring"] == new.as_str()) < rules.iter().position(|r| r["when"] == "text"), "before the catch-alls");
    }

    #[test]
    fn a_rule_it_cannot_show_is_left_alone() {
        let mut s = stock();
        s["rules"] = json!([
            {"id": "a", "when": "contains", "values": ["a, b"], "ring": "text"},
            {"id": "b", "when": "text", "at": {"area": "corner", "corner": "top-left"}, "ring": "text"},
            {"id": "c", "when": "jev", "question": "Is it?", "ring": "text"},
            {"id": "d", "when": "contains", "values": ["todo"], "extra": 1, "ring": "text"},
            {"id": "e", "when": "kind", "kind": "math", "ring": "text"},
        ]);
        let was = s.clone();
        for id in ["a", "b", "c"] {
            set_words(&mut s, id, "x");
            set_when(&mut s, id, 0);
        }
        assert_eq!(s, was);
        set_words(&mut s, "d", " todo, bug ,,bug");
        assert_eq!(s["rules"][3], json!({"id": "d", "when": "contains", "values": ["todo", "bug"], "extra": 1, "ring": "text"}));
        assert_eq!(when_of(&s["rules"][4]).map(|w| WHENS[w].0), Some("Math"));
        assert_eq!(apps_of(r"Notepad, C:\x\Code.exe, notepad.exe"), ["notepad.exe", "code.exe"]);
    }

    #[test]
    fn actions_change_in_place() {
        let (was, mut s) = (stock(), stock());
        let p = pill_mut(&mut s, "text", "sel_case").unwrap();
        // s4 lies in s2's yes lane and reads s3
        let steps = p["steps"].as_array().unwrap().clone();
        let at = spot(&steps, "s4").unwrap();
        assert_eq!(at, Spot { way: vec![(1, "yesSteps")], at: 1 });
        assert_eq!(step_at(&steps, "s4").unwrap()["type"], "paste");
        // a copy's own actions read each other
        let copy = copy_step(p, "s2").unwrap();
        let copy = spot(items(&p["steps"]), &copy).map(|s| p["steps"][s.at].clone()).unwrap();
        let lane = &copy["yesSteps"];
        assert_eq!(lane[1]["text"], format!("{{{}.text}}", str_of(&lane[0], "id")));
        assert_eq!(copy["source"], "s1.choice", "what lies before the copy stays");
        let id = str_of(&copy, "id").to_string();
        delete_step(p, &id);
        assert_eq!(p["steps"].as_array().unwrap(), &steps);
        move_step(p, "s4", -1);
        assert_eq!(p["steps"][1]["yesSteps"][0]["id"], "s4");
        move_step(p, "s4", 1);
        move_step(p, "s1", -1);
        assert_eq!(s, was);
        // a lane made and emptied again leaves nothing
        let p = pill_mut(&mut s, "text", "sel_case").unwrap();
        add_step(p, "s2", "noSteps", json!({"id": "s99", "type": "files", "query": ""}));
        assert_eq!(p["input"], "prompt", "Find files asks for what you type");
        delete_step(p, "s99");
        assert_eq!(s, was);
    }

    #[test]
    fn the_picture_is_the_rings_own_layout() {
        let s = Value::Object(stock());
        let r = by_id(&s["rings"], "programs").unwrap();
        let look = look_of(&s, r);
        let (boxes, reach) = picture(&look, [true; 4].into_iter());
        assert!(boxes.iter().all(|b| b.1 == 0.0) && boxes.windows(2).all(|w| w[0].0 < w[1].0), "a row, left to right");
        assert_eq!(reach.0, boxes[3].0 + boxes[3].2 / 2.0);
    }

    #[test]
    fn every_icon_is_found_by_its_words() {
        let all = icons::all();
        let first = |words: &[&str]| all.iter().find(|i| i.has(words)).map(|i| i.name.as_str());
        assert!(first(&["search"]).and_then(icons::library).is_some());
        assert!(all.iter().any(|i| i.name == "brand:github" && i.filled));
        assert_eq!(first(&["no-such-icon"]), None);
    }
}
