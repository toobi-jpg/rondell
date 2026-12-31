// What Settings does to the list of models and the providers' keys, on the settings alone: the presets a first key makes, the
// Fast and the Strong model, a model added, changed or removed
use serde_json::{json, Map, Value};

// The stock AI steps name two models, "fast" and "strong"; Rondell.defaults.json ships none. What they are on each service:
// (model, name), fast then strong. The same table as settings/models.js PRESET_MODELS
pub const PRESETS: [(&str, [(&str, &str); 2]); 6] = [
    ("anthropic", [("claude-haiku-5-5", "Haiku"), ("claude-sonnet-5-5", "Sonnet")]),
    ("google", [("gemini-3.5-flash-lite", "Gemini Flash Lite"), ("gemini-3.8-flash", "Gemini Flash")]),
    ("openai", [("gpt-6-luna", "GPT-6 Luna"), ("gpt-6.1-sol", "GPT-6.1 Sol")]),
    ("mistral", [("mistral-small-latest", "Mistral Small"), ("mistral-medium-latest", "Mistral Medium")]),
    ("deepseek", [("deepseek-flash", "DeepSeek Flash"), ("deepseek-v4-pro", "DeepSeek Pro")]),
    ("xai", [("grok-4.3", "Grok 4.3"), ("grok-4.7", "Grok 4.7")]),
];
pub const ROLES: [&str; 2] = ["fast", "strong"];

fn models(s: &mut Map<String, Value>) -> &mut Vec<Value> {
    let m = s.entry("models").or_insert_with(|| json!([]));
    if !m.is_array() {
        *m = json!([]);
    }
    m.as_array_mut().expect("an array since the line above")
}

// Every "model" that names a model by its id: AI steps' in the rings' and the library's pills, rules' questions'
fn each_use(v: &mut Value, f: &mut impl FnMut(&mut Value)) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(|x| each_use(x, f)),
        Value::Object(o) => {
            for (k, x) in o {
                if k == "model" && x.is_string() {
                    f(x);
                } else {
                    each_use(x, f);
                }
            }
        }
        _ => {}
    }
}

fn every_use(s: &mut Map<String, Value>, mut f: impl FnMut(&mut Value)) {
    for part in ["rings", "library", "rules"] {
        if let Some(v) = s.get_mut(part) {
            each_use(v, &mut f);
        }
    }
}

fn rename(s: &mut Map<String, Value>, from: &str, to: &str) {
    every_use(s, |m| {
        if m.as_str() == Some(from) {
            *m = to.into();
        }
    });
}

// How many AI steps and rules use a model
pub fn uses(s: &Value, id: &str) -> usize {
    let mut n = 0;
    if let Some(mut o) = s.as_object().cloned() {
        every_use(&mut o, |m| n += usize::from(m.as_str() == Some(id)));
    }
    n
}

// A provider's first key makes both models (switchPresets, while neither is there; always both, as a pill added later may
// name the other). true when it did
pub fn give_presets(s: &mut Map<String, Value>, provider: &str) -> bool {
    let Some((_, pair)) = PRESETS.iter().find(|p| p.0 == provider) else { return false };
    let list = models(s);
    if list.iter().any(|m| ROLES.iter().any(|r| m["id"] == *r)) {
        return false;
    }
    for (i, ((model, name), id)) in pair.iter().zip(ROLES).enumerate() {
        list.push(json!({"id": id, "name": name, "provider": provider, "model": model, "effort": if i == 1 { "high" } else { "medium" }, "fallback": i == 1}));
    }
    true
}

// A provider's pasted key as it's stored (encrypted), or none
pub fn set_key(s: &mut Map<String, Value>, provider: &str, sealed: Option<String>) {
    if let Some(p) = s.get_mut("providers").and_then(|p| p.get_mut(provider)).and_then(Value::as_object_mut) {
        p.insert("keySource".into(), if sealed.is_some() { "paste" } else { "none" }.into());
        p.insert("key".into(), sealed.unwrap_or_default().into());
    }
}

// Its key from an environment variable
pub fn use_variable(s: &mut Map<String, Value>, provider: &str, name: &str) {
    if let Some(p) = s.get_mut("providers").and_then(|p| p.get_mut(provider)).and_then(Value::as_object_mut) {
        p.insert("keySource".into(), "env".into());
        p.insert("env".into(), name.into());
        p.insert("key".into(), "".into());
    }
}

fn free_id(list: &[Value], name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = Some(slug.trim_matches('-')).filter(|s| !s.is_empty()).unwrap_or("model").to_string();
    let mut id = slug.clone();
    let mut n = 2;
    while list.iter().any(|m| m["id"] == id.as_str()) {
        id = format!("{slug}-{n}");
        n += 1;
    }
    id
}

// The model that's Fast or Strong from now on. The steps that ask for the role follow it. A model that a step names by
// itself, or that has the other role, stays in the list under its own id too: a step that named one keeps it, however
// often the role moves. The one that had the role stays in the list
pub fn set_role(s: &mut Map<String, Value>, role: &str, id: &str) {
    if role == id {
        return;
    }
    let stays = ROLES.contains(&id) || uses(&Value::Object(s.clone()), id) > 0;
    let list = models(s);
    let Some(at) = list.iter().position(|m| m["id"] == id) else { return };
    let mut new = if stays { list[at].clone() } else { list.remove(at) };
    new["id"] = role.into();
    let old = list.iter().position(|m| m["id"] == role).map(|o| list.remove(o));
    list.push(new);
    if let Some(mut was) = old {
        // (unless the list has it under another id, with all its settings)
        let same = |m: &Value| {
            let mut m = m.clone();
            m["id"] = was["id"].clone();
            m == was
        };
        if !list.iter().any(same) {
            was["id"] = free_id(list, was["name"].as_str().unwrap_or("")).into();
            list.push(was);
        }
    }
    list.sort_by_key(|m| ROLES.iter().position(|r| m["id"] == *r).unwrap_or(ROLES.len()));
}

// `m`: a model as the dialog has it, with its id ("" for a new one); what else the saved one has stays. The first model of all takes both roles, or the stock
// AI pills find none
pub fn save(s: &mut Map<String, Value>, mut m: Value) {
    let list = models(s);
    if let Some(old) = list.iter_mut().find(|o| o["id"] == m["id"]) {
        if let (Some(old), Value::Object(m)) = (old.as_object_mut(), m) {
            old.extend(m);
        }
        return;
    }
    if list.is_empty() {
        for role in ROLES {
            m["id"] = role.into();
            list.push(m.clone());
        }
        return;
    }
    m["id"] = free_id(list, m["name"].as_str().unwrap_or("")).into();
    list.push(m);
}

// The steps that used it go to another model (`to`: its id, "" when it was the last one)
pub fn remove(s: &mut Map<String, Value>, id: &str, to: &str) {
    models(s).retain(|m| m["id"] != id);
    if !to.is_empty() {
        rename(s, id, to);
    }
}

// A model's name from its id (settings/models.js suggestName)
pub fn name_for(provider: &str, model: &str) -> String {
    let s = model.to_lowercase();
    let s = s.rsplit('/').next().unwrap_or("");
    let cap = |w: &str| w.chars().next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + &w[c.len_utf8()..]);
    if provider == "anthropic" || s.starts_with("claude") {
        if let Some(k) = ["haiku", "sonnet", "opus"].iter().find(|k| s.contains(**k)) {
            return cap(k);
        }
    }
    if s.starts_with("gemini") {
        let kind = [("flash-lite", " Flash Lite"), ("flash", " Flash"), ("pro", " Pro"), ("ultra", " Ultra"), ("nano", " Nano")];
        return format!("Gemini{}", kind.iter().find(|k| s.contains(k.0)).map_or("", |k| k.1));
    }
    if let Some(rest) = s.strip_prefix("gpt-") {
        return format!("GPT-{}", rest.replace('-', " "));
    }
    cap(s.replace(['-', '_'], " ").trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock() -> Value {
        serde_json::from_str(crate::assets::DEFAULTS_JSON).unwrap()
    }

    fn preset<'a>(s: &'a Value, id: &str) -> &'a Value {
        s["models"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()
    }

    #[test]
    fn a_first_key_gives_the_presets() {
        for (provider, [fast, strong]) in PRESETS {
            let mut s = stock();
            let o = s.as_object_mut().unwrap();
            set_key(o, provider, Some("sealed".into()));
            assert!(give_presets(o, provider));
            assert!(!give_presets(o, "openai"), "a second key leaves them");
            assert_eq!((&s["providers"][provider]["keySource"], &s["providers"][provider]["key"]), (&json!("paste"), &json!("sealed")));
            assert_eq!(
                *preset(&s, "fast"),
                json!({"id": "fast", "name": fast.1, "provider": provider, "model": fast.0, "effort": "medium", "fallback": false})
            );
            assert_eq!(
                *preset(&s, "strong"),
                json!({"id": "strong", "name": strong.1, "provider": provider, "model": strong.0, "effort": "high", "fallback": true})
            );
            // Every stock AI step has its model now
            let mut missing = Vec::new();
            every_use(s.clone().as_object_mut().unwrap(), |m| {
                if !s["models"].as_array().unwrap().iter().any(|x| x["id"] == *m) {
                    missing.push(m.clone());
                }
            });
            assert!(missing.is_empty(), "{missing:?}");
        }
        let mut s = stock();
        assert!(!give_presets(s.as_object_mut().unwrap(), "groq"), "no table for it");
        assert_eq!(s["models"], json!([]));
    }

    // The page's table and this one are the same
    #[test]
    fn the_presets_are_the_pages() {
        let js = include_str!("../../../settings/models.js");
        for (provider, pair) in PRESETS {
            let line = format!("{provider}: [['{}', '{}'], ['{}', '{}']],", pair[0].0, pair[0].1, pair[1].0, pair[1].1);
            assert!(js.contains(&line), "{line}");
        }
    }

    fn three() -> Value {
        json!({"models": [{"id": "fast", "name": "Haiku", "provider": "anthropic", "model": "h"}, {"id": "strong", "name": "Sonnet", "provider": "anthropic", "model": "s"},
                {"id": "luna", "name": "Luna", "provider": "openai", "model": "l"}],
            "rings": [{"pills": [{"steps": [{"type": "ai", "model": "fast"}, {"type": "if", "yesSteps": [{"type": "ai", "model": "luna"}]}]}]}],
            "library": {"pills": [{"steps": [{"type": "ai", "model": "strong"}]}], "rings": []}, "rules": [{"when": "jev", "model": "luna"}]})
    }

    fn model_of<'a>(s: &'a Value, at: &str) -> &'a Value {
        &preset(s, s.pointer(at).unwrap().as_str().unwrap())["model"]
    }

    #[test]
    fn a_role_moves_and_named_models_stay() {
        let mut s = three();
        set_role(s.as_object_mut().unwrap(), "fast", "luna");
        assert_eq!(preset(&s, "fast")["model"], "l");
        assert_eq!(model_of(&s, "/rings/0/pills/0/steps/0/model"), "l", "the role's step follows");
        assert_eq!(model_of(&s, "/rings/0/pills/0/steps/1/yesSteps/0/model"), "l", "the one that named it keeps it");
        assert_eq!(model_of(&s, "/rules/0/model"), "l");
        assert_eq!(preset(&s, "haiku")["model"], "h", "the old one stays in the list");
        // The other role's: both are it, and the one before stays
        let mut s = three();
        set_role(s.as_object_mut().unwrap(), "fast", "strong");
        assert_eq!((&preset(&s, "fast")["model"], &preset(&s, "strong")["model"], &preset(&s, "haiku")["model"]), (&json!("s"), &json!("s"), &json!("h")));
        set_role(s.as_object_mut().unwrap(), "fast", "haiku");
        assert_eq!((&preset(&s, "fast")["model"], &preset(&s, "strong")["model"]), (&json!("h"), &json!("s")));
        // There and back: the step that named a model still has it, and no model is there twice
        let mut s = three();
        set_role(s.as_object_mut().unwrap(), "fast", "luna");
        set_role(s.as_object_mut().unwrap(), "fast", "haiku");
        assert_eq!((model_of(&s, "/rings/0/pills/0/steps/0/model"), model_of(&s, "/rings/0/pills/0/steps/1/yesSteps/0/model")), (&json!("h"), &json!("l")));
        assert_eq!((model_of(&s, "/rules/0/model"), s["models"].as_array().unwrap().len()), (&json!("l"), 3));
        // The same model with another effort is another entry
        let mut s =
            json!({"models": [{"id": "fast", "name": "S", "model": "s", "effort": "low"}, {"id": "strong", "name": "S", "model": "s", "effort": "high"}]});
        set_role(s.as_object_mut().unwrap(), "fast", "strong");
        assert_eq!((&preset(&s, "fast")["effort"], &preset(&s, "s")["effort"]), (&json!("high"), &json!("low")));
        // No model has the role yet
        let mut s = json!({"models": [{"id": "a", "name": "A", "model": "a"}]});
        set_role(s.as_object_mut().unwrap(), "strong", "a");
        assert_eq!(preset(&s, "strong")["model"], "a");
    }

    #[test]
    fn models_come_and_go() {
        let mut s = three();
        let o = s.as_object_mut().unwrap();
        save(o, json!({"id": "", "name": "Luna", "model": "l2"}));
        save(o, json!({"id": "luna", "name": "Luna", "model": "l3"}));
        o["models"][2]["own"] = 1.into();
        save(o, json!({"id": "luna", "name": "Luna 3"}));
        assert_eq!(
            o["models"][2],
            json!({"id": "luna", "name": "Luna 3", "provider": "openai", "model": "l3", "own": 1}),
            "what the dialog doesn't have stays"
        );
        remove(o, "fast", "luna");
        assert_eq!((&preset(&s, "luna-2")["model"], &preset(&s, "luna")["model"]), (&json!("l2"), &json!("l3")));
        assert_eq!((uses(&s, "luna"), uses(&s, "fast"), uses(&s, "strong")), (3, 0, 1));
        let mut s = json!({});
        save(s.as_object_mut().unwrap(), json!({"id": "", "name": "Qwen", "model": "q"}));
        assert_eq!((&preset(&s, "fast")["model"], &preset(&s, "strong")["model"]), (&json!("q"), &json!("q")), "the first one takes both roles");
    }

    #[test]
    fn a_model_gets_a_short_name() {
        let is = |p, m, name: &str| assert_eq!(name_for(p, m), name);
        is("anthropic", "claude-opus-5", "Opus");
        is("google", "gemini-3.5-flash-lite", "Gemini Flash Lite");
        is("openai", "gpt-6-luna", "GPT-6 luna");
        is("local", "qwen3:4b", "Qwen3:4b");
        is("vercel", "anthropic/claude-sonnet-5-5", "Sonnet");
        is("local", "", "");
    }
}
