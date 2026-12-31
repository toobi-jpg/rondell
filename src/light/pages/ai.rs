// AI: a provider and its key, the models the pills use, the built-in models of this PC
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{button, card, choice, list, models, row, strings, text, Act, View};
use crate::{
    core::{self, builtin, provider, CoreMsg, UiEvent},
    http, pure, secrets,
    settings::{save, Question, Settings},
    store, PrefCard, PrefRow,
};

// (id, name, its key's usual environment variable: a part of its name, whole for the compatible ones), as settings/base.js
// PROVIDERS and models.js guessEnv have them
const PROVIDERS: [(&str, &str, &str); 17] = [
    ("anthropic", "Anthropic", "ANTHROPIC|CLAUDE"),
    ("google", "Google Gemini", "GEMINI|GOOGLE"),
    ("openai", "OpenAI", "OPENAI"),
    ("local", "Server on this PC", ""),
    ("deepseek", "DeepSeek", "DEEPSEEK_API_KEY"),
    ("mistral", "Mistral", "MISTRAL_API_KEY"),
    ("xai", "xAI", "XAI_API_KEY"),
    ("groq", "Groq", "GROQ_API_KEY"),
    ("moonshot", "Moonshot", "MOONSHOT_API_KEY"),
    ("minimax", "MiniMax", "MINIMAX_API_KEY"),
    ("zai", "Z.ai", "ZHIPU_API_KEY"),
    ("together", "Together AI", "TOGETHER_API_KEY"),
    ("fireworks", "Fireworks", "FIREWORKS_API_KEY"),
    ("huggingface", "Hugging Face", "HF_TOKEN"),
    ("vercel", "Vercel AI Gateway", "AI_GATEWAY_API_KEY"),
    ("nvidia", "NVIDIA", "NVIDIA_API_KEY"),
    ("typesafe", "TypeSafe", "TYPESAFE|JEV"),
];
const BUILTIN: &str = "builtin";
const EFFORTS: [&str; 3] = ["low", "medium", "high"];

fn name_of(p: &str) -> &str {
    PROVIDERS.iter().find(|x| x.0 == p).map_or(if p == BUILTIN { "Built-in" } else { provider::provider_name(p) }, |x| x.1)
}

// Where a provider's key is
#[derive(PartialEq)]
enum Key {
    No,
    Saved,
    Variable(String),
}

fn key_of(s: &Value, p: &str) -> Key {
    let p = &s["providers"][p];
    let set = |k: &str| p[k].as_str().filter(|v| !v.is_empty());
    match p["keySource"].as_str() {
        Some("paste") if set("key").is_some() => Key::Saved,
        Some("env") => set("env").filter(|e| !secrets::listed_env_value(e).is_empty()).map_or(Key::No, |e| Key::Variable(e.into())),
        _ => Key::No,
    }
}

// A variable that looks like the provider's key and is set. None for a server on this PC: what looks like its key is as
// often a cloud service's
fn variable_for(p: &str) -> Option<String> {
    let words = PROVIDERS.iter().find(|x| x.0 == p).filter(|x| !x.2.is_empty())?.2;
    let fits = |n: &str| if provider::compat(p).is_some() { n == words } else { words.split('|').any(|w| n.contains(w)) };
    secrets::env_names().into_iter().filter(|n| fits(&n.to_uppercase())).find(|n| !secrets::listed_env_value(n).is_empty())
}

// The provider the page starts on: the fast model's, else the first with a key, else the first
pub fn start_provider(s: &Value) -> String {
    let fast = s["models"].as_array().into_iter().flatten().find(|m| m["id"] == "fast").and_then(|m| m["provider"].as_str());
    let known = fast.filter(|p| PROVIDERS.iter().any(|x| x.0 == *p));
    known.or_else(|| PROVIDERS.iter().map(|p| p.0).find(|p| key_of(s, p) != Key::No)).unwrap_or("anthropic").into()
}

// A key from an environment variable makes the presets as a pasted one does; the page does it as it opens (envPresets)
pub fn variable_presets() {
    let s = store::snapshot();
    if s["models"].as_array().into_iter().flatten().any(|m| models::ROLES.iter().any(|r| m["id"] == *r)) {
        return;
    }
    if let Some((p, _)) = models::PRESETS.iter().find(|(p, _)| matches!(key_of(&s, p), Key::Variable(_))) {
        save(|s| {
            models::give_presets(s, p);
        });
    }
}

pub fn provider_rows(v: &View, s: &Value) -> Vec<PrefRow> {
    let p = v.provider.as_str();
    let mut rows = vec![list("provider", "Provider", PROVIDERS.iter().map(|x| x.1.to_string()).collect(), PROVIDERS.iter().position(|x| x.0 == p), "")];
    let local = p == "local";
    if local {
        let warn = if v.local_bad { "Only an address on this PC: 127.0.0.1 or localhost" } else { "" };
        rows.push(PrefRow { warn: warn.into(), ..text("base", "Address", s["providers"]["local"]["baseUrl"].as_str().unwrap_or(""), provider::LOCAL_BASE) });
    }
    let key = key_of(s, p);
    let error = v.key_error.get(p).cloned().unwrap_or_default();
    rows.push(match &key {
        Key::Saved if !v.changing => PrefRow { value: "Saved".into(), ..button("key-saved", "Key", &["Change", "Remove"]) },
        Key::Variable(name) if !v.changing => PrefRow { value: name.as_str().into(), ..button("key-saved", "Key", &["Change"]) },
        _ => {
            let mut b = Vec::new();
            if key != Key::No {
                b.push("Cancel".to_string());
            } else if let Some(name) = variable_for(p) {
                b.push(format!("Use {name}"));
            }
            let hint = if local { "Only if the server asks for one" } else { "Paste your key" };
            PrefRow { kind: "secret".into(), placeholder: hint.into(), buttons: strings(b), ..row(&format!("new-key:{p}"), "Key") }
        }
    });
    if local || key != Key::No {
        let value = match v.lists.get(p) {
            _ if v.testing == p => "Checking…".into(),
            Some(_) if p == "typesafe" => "Works".into(),
            Some(l) => format!("Works, {} models", l.len()),
            None => String::new(),
        };
        rows.push(PrefRow { value: value.into(), warn: error.into(), fixed: v.testing == p, ..button("test", "Connection", &["Test"]) });
    }
    rows
}

fn list_of(s: &Value) -> &[Value] {
    s["models"].as_array().map_or(&[], Vec::as_slice)
}

fn text_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

pub fn cards(v: &View, s: &Value) -> Vec<PrefCard> {
    let all = list_of(s);
    let mut rows = Vec::new();
    if !all.is_empty() {
        for (role, title) in models::ROLES.into_iter().zip(["Fast", "Strong"]) {
            let names = all.iter().map(|m| text_of(m, "name").to_string()).collect();
            rows.push(list(&format!("role:{role}"), title, names, all.iter().position(|m| m["id"] == role), "Choose…"));
        }
        for m in all {
            let (id, p) = (text_of(m, "id"), provider::provider_of(m));
            let unset = !provider::keyless(p) && key_of(s, p) == Key::No;
            let warn = if unset { format!("{} has no key", name_of(p)) } else { String::new() };
            rows.push(PrefRow {
                value: text_of(m, "model").into(),
                warn: warn.into(),
                trash: true,
                ..button(&format!("model:{id}"), text_of(m, "name"), &["Edit"])
            });
        }
    }
    rows.push(button("add-model", "", &["Add model"]));
    let mut here: Vec<PrefRow> =
        catalog(v).filter(|m| builtin::CHAT_ROLES.contains(&text_of(m, "role")) || m["role"] == builtin::EMBED_ROLE).map(|m| builtin_row(v, s, m)).collect();
    if here.is_empty() {
        let why = if v.builtin["ok"] == false { text_of(&v.builtin, "error") } else { "Looking at this PC…" };
        here.push(row("", why));
    } else {
        here.push(choice(v, s, "/builtin/unload", "Free the memory"));
    }
    vec![card("Provider", provider_rows(v, s)), card("Models", rows), card("Built-in models", here)]
}

// --- Built-in models (builtinStatus' reply) ---

pub fn catalog(v: &View) -> impl Iterator<Item = &Value> {
    v.builtin["models"].as_array().into_iter().flatten()
}

pub fn is_off(s: &Value, id: &str) -> bool {
    s["builtin"]["off"].as_array().into_iter().flatten().any(|o| o == id)
}

// Here, and switched on
pub fn usable(s: &Value, m: &Value) -> bool {
    m["state"] == "installed" && !is_off(s, text_of(m, "id"))
}

fn size(bytes: u64) -> String {
    if bytes < 500_000_000 {
        format!("{} MB", (bytes as f64 / 1e6).round())
    } else {
        format!("{:.1} GB", bytes as f64 / 1e9)
    }
}

pub fn builtin_row(v: &View, s: &Value, m: &Value) -> PrefRow {
    let id = text_of(m, "id");
    let base = PrefRow { warn: text_of(m, "error").into(), ..row(&format!("here:{id}"), text_of(m, "name")) };
    let (got, total) = (m["got"].as_f64().unwrap_or(0.0), m["total"].as_f64().unwrap_or(0.0).max(1.0));
    let percent = || format!("{}%", (got / total * 100.0).floor().min(100.0));
    let bytes = size(m["bytes"].as_u64().unwrap_or(0));
    match text_of(m, "state") {
        state @ ("downloading" | "checking" | "unpacking") => {
            let value = match state {
                "checking" => "Checking…".into(),
                "unpacking" => "Unpacking…".into(),
                _ => percent(),
            };
            PrefRow { kind: "bar".into(), value: value.into(), progress: (got / total) as f32, buttons: strings(["Cancel"]), ..base }
        }
        "installed" => {
            let on = !is_off(s, id);
            let value = if !on {
                ""
            } else if m["running"] == true {
                "Running"
            } else {
                "Ready"
            };
            // A shared folder's files are for whoever fills it to delete
            PrefRow { kind: "switch".into(), on, value: value.into(), trash: v.builtin["shared"] != true, ..base }
        }
        state => {
            let partial = state == "partial";
            let value = if partial {
                percent()
            } else if v.builtin["recommended"] == id {
                format!("Best for this PC, {bytes}")
            } else {
                bytes
            };
            PrefRow { value: value.into(), buttons: strings([if partial { "Resume" } else { "Download" }]), ..base }
        }
    }
}

fn switch_builtin(id: &str, on: bool) {
    let id = id.to_string();
    save(move |s| {
        if let Some(off) = s.get_mut("builtin").and_then(|b| b.get_mut("off")).and_then(Value::as_array_mut) {
            off.retain(|o| *o != id.as_str());
            if !on {
                off.push(id.into());
            }
        }
    });
}

pub fn act_builtin(st: &mut Settings, id: &str, act: &Act) {
    let state = catalog(&st.v).find(|m| m["id"] == id).map(|m| text_of(m, "state").to_string()).unwrap_or_default();
    match act {
        Act::On(on) => switch_builtin(id, *on),
        Act::Press(-1) => st.ask(Question::DropBuiltin(id.into())),
        Act::Press(_) if matches!(state.as_str(), "downloading" | "checking" | "unpacking") => {
            core::emit(UiEvent::Builtin(json!({"op": "builtinCancel", "model": id})));
        }
        Act::Press(_) => {
            // A download is for using it
            if is_off(&store::snapshot(), id) {
                switch_builtin(id, true);
            }
            if let Some(m) = st.v.builtin["models"].as_array_mut().into_iter().flatten().find(|m| m["id"] == id) {
                (m["state"], m["error"]) = ("downloading".into(), "".into());
                m["total"] = m["bytes"].clone();
            }
            core::emit(UiEvent::Builtin(json!({"op": "builtinDownload", "model": id})));
        }
        _ => {}
    }
}

// What frees a built-in model's place on the disk
pub fn freed(v: &View, id: &str) -> (String, String) {
    let m = catalog(v).find(|m| m["id"] == id).cloned().unwrap_or_default();
    (text_of(&m, "name").into(), size(m["disk"].as_u64().or(m["bytes"].as_u64()).unwrap_or(0)))
}

// --- A provider's models: its list, which is also how its key is tried ---

// The answer comes as localModels, with the provider as its id. The core asks a server on this PC and the compatible
// providers; the three others' lists the page asks for itself, so here they're asked too (settings/controls.js API)
pub fn ask_models(v: &mut View, provider: &str) {
    v.testing = provider.into();
    v.key_error.remove(provider);
    let p = provider.to_string();
    if list_url(provider).is_none() {
        core::emit(UiEvent::LocalModels(json!({"id": p, "provider": p})));
        return;
    }
    let settings = store::snapshot();
    if !core::spawn_job("model list", move || core::send(CoreMsg::Reply(fetch_models(&p, &settings)))) {
        v.testing.clear();
    }
}

fn list_url(provider: &str) -> Option<&'static str> {
    Some(match provider {
        "anthropic" => "https://api.anthropic.com/v1/models?limit=1000",
        "google" => "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000",
        "openai" => "https://api.openai.com/v1/models",
        "typesafe" => "https://api.typesafe.ai/v1/models",
        _ => return None,
    })
}

fn fetch_models(p: &str, settings: &Value) -> Value {
    let fail = |error: String, status: u16| json!({"op": "localModels", "id": p, "ok": false, "error": error, "status": status});
    let (key, why) = provider::provider_key(settings, p);
    let Some(url) = list_url(p).filter(|_| !key.is_empty()) else { return fail(why, 0) };
    let bearer = format!("Bearer {key}");
    let headers: Vec<(&str, &str)> = match p {
        "anthropic" => vec![("x-api-key", &key), ("anthropic-version", "2023-06-01")],
        "google" => vec![("x-goog-api-key", &key)],
        _ => vec![("Authorization", &bearer)],
    };
    let ask = http::Request { headers: &headers, deadline: Some(Instant::now() + Duration::from_secs(15)), ..http::Request::new("GET", url) };
    match http::send(&ask, None) {
        Err(_) => fail(format!("Couldn't reach {}", name_of(p)), 0),
        Ok(r) if !r.ok() => fail(String::new(), r.status),
        Ok(r) => {
            let (ids, names): (Vec<String>, Vec<String>) = parse_models(p, &serde_json::from_str(&r.text()).unwrap_or_default()).into_iter().unzip();
            json!({"op": "localModels", "id": p, "ok": true, "models": ids, "names": names})
        }
    }
}

fn parse_models(p: &str, v: &Value) -> Vec<(String, String)> {
    let all = v[if matches!(p, "google" | "typesafe") { "models" } else { "data" }].as_array().cloned().unwrap_or_default();
    let named = |m: &Value, id: &str, name: &str| {
        let i = m[id].as_str()?;
        Some((i.trim_start_matches("models/").to_string(), m[name].as_str().unwrap_or(i).to_string()))
    };
    all.iter()
        .filter(|m| p != "google" || m["supportedGenerationMethods"].as_array().into_iter().flatten().any(|g| g == "generateContent"))
        .filter_map(|m| match p {
            "google" => named(m, "name", "displayName"),
            "typesafe" => named(m, "name", "name"),
            _ => named(m, "id", "display_name"),
        })
        .collect()
}

// Models that make something else than an answer (settings/controls.js NON_CHAT, and the local servers' embedders)
fn chats(id: &str) -> bool {
    const OTHER: [&str; 17] = [
        "embed",
        "minilm",
        "rerank",
        "whisper",
        "tts",
        "dall-e",
        "moderation",
        "davinci",
        "babbage",
        "realtime",
        "audio",
        "transcribe",
        "image",
        "search-preview",
        "sora",
        "veo",
        "imagen",
    ];
    let id = id.to_lowercase();
    !OTHER.iter().any(|o| id.contains(o))
}

pub fn got_models(v: &mut View, r: &Value) {
    let p = text_of(r, "id").to_string();
    if v.testing == p {
        v.testing.clear();
    }
    let name = name_of(&p);
    if r["ok"] == true {
        let names = r["names"].as_array();
        let mut all: Vec<(String, String)> = r["models"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(i, m)| {
                let id = m.as_str()?.to_string();
                let name = names.and_then(|n| n.get(i)).and_then(Value::as_str).unwrap_or(&id).to_string();
                Some((id, name))
            })
            .filter(|m| chats(&m.0))
            .collect();
        if p != "local" && p != "anthropic" {
            all.sort();
        }
        v.lists.insert(p, all);
        return;
    }
    let error = match r["status"].as_u64().unwrap_or(0) {
        400 | 401 | 403 => format!("{name} didn't accept this key"),
        429 => format!("{name} says too many requests right now"),
        0 => text_of(r, "error").to_string(),
        code => format!("{name} had a problem ({code})"),
    };
    v.lists.remove(&p);
    v.key_error.insert(p, if error.is_empty() { "The list didn't load".into() } else { error });
}

// --- What's done on the page ---

pub fn act(st: &mut Settings, id: &str, act: &Act) {
    let (what, of) = id.split_once(':').unwrap_or((id, ""));
    let provider = st.v.provider.clone();
    match (what, act) {
        ("provider", Act::Pick(i)) => {
            st.v.provider = PROVIDERS.get(*i).map_or("anthropic", |p| p.0).into();
            (st.v.changing, st.v.local_bad) = (false, false);
        }
        ("base", Act::Text(t)) => {
            let base = if t.trim().is_empty() { Some(provider::LOCAL_BASE.to_string()) } else { local_address(t) };
            st.v.local_bad = base.is_none();
            if let Some(b) = base.filter(|b| store::snapshot()["providers"]["local"]["baseUrl"] != b.as_str()) {
                save(move |s| super::set(s, "/providers/local/baseUrl", b.into()));
                ask_models(&mut st.v, "local");
            }
        }
        // `of`: the provider the field was for, which may not be the one shown any more
        ("new-key", Act::Text(t)) if !t.trim().is_empty() => {
            let Some(sealed) = secrets::protect(t.trim()) else { return st.ask(Question::Failed("Windows couldn't encrypt the key.".into())) };
            let p = of.to_string();
            save(move |s| {
                models::set_key(s, &p, Some(sealed));
                models::give_presets(s, &p);
            });
            st.v.changing = false;
            ask_models(&mut st.v, of);
        }
        ("new-key", Act::Press(_)) if st.v.changing => st.v.changing = false,
        ("new-key", Act::Press(_)) => {
            if let Some(name) = variable_for(of) {
                let p = of.to_string();
                save(move |s| {
                    models::use_variable(s, &p, &name);
                    models::give_presets(s, &p);
                });
                ask_models(&mut st.v, of);
            }
        }
        ("key-saved", Act::Press(0)) => st.v.changing = true,
        ("key-saved", Act::Press(_)) => {
            st.v.lists.remove(&provider);
            st.v.key_error.remove(&provider);
            save(move |s| models::set_key(s, &provider, None));
        }
        ("test", _) => ask_models(&mut st.v, &provider),
        ("role", Act::Pick(i)) => {
            let to = list_of(&store::snapshot()).get(*i).map(|m| text_of(m, "id").to_string());
            if let Some(to) = to {
                let role = of.to_string();
                save(move |s| models::set_role(s, &role, &to));
            }
        }
        ("model", Act::Press(b)) => {
            let s = store::snapshot();
            let Some(m) = list_of(&s).iter().find(|m| m["id"] == of) else { return };
            if *b >= 0 {
                let d = Draft::of(m);
                d.load(&mut st.v, &s);
                st.ask(Question::Model(d));
            } else {
                let to = list_of(&s).iter().find(|m| m["id"] != of).map(|m| text_of(m, "id").to_string()).unwrap_or_default();
                st.ask(Question::DropModel { id: of.into(), to });
            }
        }
        ("add-model", _) => {
            let s = store::snapshot();
            let p = if provider == "typesafe" { "anthropic".to_string() } else { provider };
            let d = Draft { effort: effort_for(&p), provider: p, ..Default::default() };
            d.load(&mut st.v, &s);
            st.ask(Question::Model(d));
        }
        ("here", _) => act_builtin(st, of, act),
        _ => {}
    }
}

// The address of a server on this PC; one typed without http:// is taken too (settings/base.js normLocalBase)
fn local_address(t: &str) -> Option<String> {
    let t = t.trim();
    pure::local_base(&if t.contains("://") { t.to_string() } else { format!("http://{t}") })
}

// --- The model dialog ---

#[derive(Clone, Default)]
pub struct Draft {
    id: String, // "" for a new one
    provider: String,
    model: String,
    name: String,
    named: bool,           // the name is the user's own: a picked model leaves it
    effort: Option<usize>, // None: one the dialog doesn't have, which stays
    fallback: bool,
}

// A model on this PC that thinks first is slow: it starts at Low
fn effort_for(p: &str) -> Option<usize> {
    Some(usize::from(!provider::is_local(p)))
}

impl Draft {
    fn of(m: &Value) -> Self {
        Self {
            id: text_of(m, "id").into(),
            provider: provider::provider_of(m).into(),
            model: text_of(m, "model").into(),
            name: text_of(m, "name").into(),
            named: true,
            effort: EFFORTS.iter().position(|e| m["effort"] == *e),
            fallback: m["fallback"] == true,
        }
    }

    pub fn is_new(&self) -> bool {
        self.id.is_empty()
    }

    pub fn ready(&self) -> bool {
        !self.model.is_empty() && !self.name.trim().is_empty()
    }

    pub fn value(&self) -> Value {
        let mut m = json!({"id": self.id, "name": self.name.trim().chars().take(28).collect::<String>(), "provider": self.provider, "model": self.model,
            "fallback": self.fallback && self.provider == "anthropic"});
        if let Some(e) = self.effort {
            m["effort"] = EFFORTS[e].into();
        }
        m
    }

    // The provider's list, unless it's here
    fn load(&self, v: &mut View, s: &Value) {
        let reachable = self.provider == "local" || key_of(s, &self.provider) != Key::No;
        if self.provider != BUILTIN && reachable && !v.lists.contains_key(&self.provider) {
            ask_models(v, &self.provider);
        }
    }

    // Every provider that can answer, and its own
    fn providers(&self, s: &Value) -> Vec<&'static str> {
        let fits = |p: &str| p != "typesafe" && (p == "local" || p == self.provider || key_of(s, p) != Key::No);
        PROVIDERS.iter().map(|p| p.0).filter(|p| fits(p)).chain([BUILTIN]).collect()
    }

    // The models to pick from: (id, name)
    fn models(&self, v: &View, s: &Value) -> Vec<(String, String)> {
        if self.provider == BUILTIN {
            let chat = |m: &&Value| builtin::CHAT_ROLES.contains(&text_of(m, "role")) && usable(s, m);
            return catalog(v).filter(chat).map(|m| (text_of(m, "id").into(), text_of(m, "name").into())).collect();
        }
        let typed = self.model.to_lowercase();
        let preset = || models::PRESETS.iter().filter(|p| p.0 == self.provider).flat_map(|p| p.1).map(|m| (m.0.to_string(), m.1.to_string())).collect();
        let all: Vec<(String, String)> = v.lists.get(&self.provider).cloned().unwrap_or_else(preset);
        // One of them already: all of them, to pick another
        if all.iter().any(|m| m.0 == self.model) {
            return all;
        }
        all.into_iter().filter(|m| m.0.to_lowercase().contains(&typed) || m.1.to_lowercase().contains(&typed)).collect()
    }

    pub fn rows(&self, v: &View, s: &Value) -> Vec<PrefRow> {
        let providers = self.providers(s);
        let here = self.provider == BUILTIN;
        let mut rows = vec![list(
            "m:provider",
            "Provider",
            providers.iter().map(|p| name_of(p).to_string()).collect(),
            providers.iter().position(|p| *p == self.provider),
            name_of(&self.provider),
        )];
        let all = self.models(v, s);
        if !here {
            let warn = v.key_error.get(&self.provider).cloned().unwrap_or_default();
            rows.push(PrefRow { warn: warn.into(), ..text("m:model", "Model", &self.model, if v.testing == self.provider { "Loading…" } else { "" }) });
        }
        if !all.is_empty() {
            let current = all.iter().position(|m| m.0 == self.model);
            let shown = all.into_iter().map(|m| if here { m.1 } else { m.0 }).collect();
            rows.push(PrefRow { kind: "list".into(), ..list("m:list", "", shown, current, "") });
        } else if here {
            rows.push(row("", "Download a built-in model first"));
        }
        rows.push(text("m:name", "Name", &self.name, ""));
        if self.provider != "antigravity" {
            rows.push(PrefRow { kind: "seg".into(), ..list("m:effort", "Effort", ["Low", "Medium", "High"].map(String::from).to_vec(), self.effort, "") });
        }
        if self.provider == "anthropic" {
            rows.push(PrefRow { kind: "switch".into(), on: self.fallback, ..row("m:fallback", "Use another model when it's busy") });
        }
        rows
    }

    pub fn act(&mut self, v: &mut View, s: &Value, id: &str, act: &Act) {
        match (id, act) {
            ("m:provider", Act::Pick(i)) => {
                let Some(p) = self.providers(s).get(*i).copied() else { return };
                if provider::is_local(p) != provider::is_local(&self.provider) {
                    self.effort = effort_for(p);
                }
                self.provider = p.into();
                self.model.clear();
                self.auto_name(None);
                self.load(v, s);
            }
            ("m:model", Act::Text(t)) => {
                if t.trim() != self.model {
                    self.model = t.trim().into();
                    self.auto_name(None);
                }
            }
            ("m:list", Act::Pick(i)) => {
                if let Some((id, name)) = self.models(v, s).into_iter().nth(*i) {
                    self.model = id;
                    self.auto_name((self.provider == BUILTIN).then_some(name));
                }
            }
            ("m:name", Act::Text(t)) => {
                if *t != self.name {
                    (self.name, self.named) = (t.clone(), !t.trim().is_empty());
                }
            }
            ("m:effort", Act::Pick(i)) => self.effort = Some((*i).min(2)),
            ("m:fallback", Act::On(on)) => self.fallback = *on,
            _ => {}
        }
    }

    fn auto_name(&mut self, known: Option<String>) {
        if !self.named {
            self.name = known.unwrap_or_else(|| models::name_for(&self.provider, &self.model));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_models_is_read() {
        let v = json!({"models": [{"name": "models/gemini-3.8-flash", "displayName": "Gemini 3.8 Flash", "supportedGenerationMethods": ["generateContent"]},
            {"name": "models/embedding-1", "supportedGenerationMethods": ["embedContent"]}]});
        assert_eq!(parse_models("google", &v), [("gemini-3.8-flash".to_string(), "Gemini 3.8 Flash".to_string())]);
        assert_eq!(parse_models("openai", &json!({"data": [{"id": "gpt-6-luna"}]})), [("gpt-6-luna".to_string(), "gpt-6-luna".to_string())]);
        assert!(parse_models("anthropic", &json!({"error": "no"})).is_empty());
        let mut v = View { testing: "openai".into(), ..Default::default() };
        got_models(&mut v, &json!({"id": "openai", "ok": true, "models": ["gpt-6-luna", "tts-1", "gpt-6"]}));
        assert_eq!(v.lists["openai"].iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["gpt-6", "gpt-6-luna"]);
        assert!(v.testing.is_empty());
        got_models(&mut v, &json!({"id": "openai", "ok": false, "status": 401}));
        assert_eq!(v.key_error["openai"], "OpenAI didn't accept this key");
        assert!(!v.lists.contains_key("openai"));
    }

    #[test]
    fn a_server_on_this_pc_only() {
        assert_eq!(local_address(" localhost:1234 ").as_deref(), Some("http://127.0.0.1:1234/v1"));
        assert_eq!(local_address("http://192.168.0.2:1234"), None);
    }

    #[test]
    fn a_draft_names_itself_until_the_user_does() {
        let (s, mut v) = (json!({"providers": {"anthropic": {"keySource": "paste", "key": "x"}}}), View::default());
        v.lists.insert("anthropic".into(), vec![("claude-haiku-5-5".into(), "Claude Haiku 5.5".into())]);
        let mut d = Draft { provider: "anthropic".into(), effort: Some(1), ..Default::default() };
        assert!(!d.ready());
        d.act(&mut v, &s, "m:list", &Act::Pick(0));
        assert_eq!(d.value(), json!({"id": "", "name": "Haiku", "provider": "anthropic", "model": "claude-haiku-5-5", "effort": "medium", "fallback": false}));
        d.act(&mut v, &s, "m:name", &Act::Text("Mine".into()));
        d.act(&mut v, &s, "m:model", &Act::Text("claude-opus-5".into()));
        assert_eq!((d.name.as_str(), d.model.as_str(), d.ready()), ("Mine", "claude-opus-5", true));
    }

    #[test]
    fn a_built_in_models_row_follows_its_state() {
        let s = json!({"builtin": {"off": ["b"]}});
        let v = View { builtin: json!({"recommended": "a"}), ..Default::default() };
        let r = |m: Value| builtin_row(&v, &s, &m);
        assert_eq!(r(json!({"id": "a", "state": "none", "bytes": 2_400_000_000u64})).value, "Best for this PC, 2.4 GB");
        let d = r(json!({"id": "a", "state": "downloading", "got": 40, "total": 100}));
        assert_eq!((d.kind.as_str(), d.value.as_str(), d.progress), ("bar", "40%", 0.4));
        assert!(!r(json!({"id": "b", "state": "installed"})).on && r(json!({"id": "a", "state": "installed"})).on);
    }
}
