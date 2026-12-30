// What a turn sends (url, headers, body, user message), errors and prices. The providers' rules
// behind it (Claude's capabilities, Gemini's thinking, OpenAI's effort, attachments) are core/provider.rs, shared with
// the engine.
use std::path::Path;

use serde_json::{json, Value};

use crate::{
    core::provider::{self, claude_caps, claude_effort, claude_version, gemini_thinking, openai_effort},
    store::truthy,
};

// Searches one answer may run
pub const MAX_USES: u64 = 10;

// The request's settings, as a search starts them and the conversation keeps them for follow-ups
#[derive(Clone, Debug, Default)]
pub struct Cfg {
    pub provider: String, // anthropic | google | openai | local | antigravity
    pub provider_name: String,
    pub key_error: String, // why there's no key, when there's none
    pub base: String,      // a local server's or compatible provider's address (provider::endpoint), found again for each turn, never saved
    pub model: String,
    pub effort: String,
    pub max_uses: Value,
    pub fallback: bool,
    pub web: bool,
    pub system: String,
    pub user_msg: String,
    pub parts: Vec<Value>,  // the attachments, file data as __QS_FILE_<n>__ placeholders
    pub files: Vec<String>, // their paths (the page's copies once made), n-th placeholder = n-th file
}

impl Cfg {
    // A conversation's cfg (the provider defaults to Claude, web search to on)
    pub fn from_json(c: &Value) -> Self {
        let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
        let provider = s("provider");
        Cfg {
            provider: if provider.is_empty() { "anthropic".into() } else { provider },
            provider_name: s("providerName"),
            key_error: String::new(),
            base: String::new(),
            model: s("model"),
            effort: s("effort"),
            max_uses: c["maxUses"].clone(),
            fallback: truthy(&c["fallback"]),
            web: c.get("web").is_none_or(truthy),
            system: s("system"),
            user_msg: s("userMsg"),
            parts: c["parts"].as_array().cloned().unwrap_or_default(),
            files: c["files"].as_array().map(|a| a.iter().filter_map(|f| f.as_str().map(String::from)).collect()).unwrap_or_default(),
        }
    }

    pub fn google(&self) -> bool {
        self.provider == "google"
    }

    // OpenAI's Chat Completions: OpenAI's own, a local server's (local() tells them apart) and a compatible provider's
    pub fn openai(&self) -> bool {
        provider::chat_completions(&self.provider)
    }

    pub fn local(&self) -> bool {
        provider::is_local(&self.provider)
    }

    // The user's own program, not an address: url, headers and body aren't its (worker::ask_antigravity)
    pub fn antigravity(&self) -> bool {
        self.provider == "antigravity"
    }

    // N38: only Anthropic itself, never an unknown provider (precheck refuses those)
    pub fn anthropic(&self) -> bool {
        self.provider == "anthropic"
    }
}

// JavaScript's encodeURIComponent
fn uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn url(c: &Cfg) -> String {
    if c.google() {
        return format!("https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse", uri_component(&c.model));
    }
    if c.provider == "openai" {
        return "https://api.openai.com/v1/chat/completions".into();
    }
    if c.openai() {
        return format!("{}/chat/completions", c.base);
    }
    "https://api.anthropic.com/v1/messages".into()
}

// The key goes only to its own provider (a local server may have none)
pub fn headers(c: &Cfg, key: &str) -> Vec<(String, String)> {
    let mut h = vec![("content-type".to_string(), "application/json".to_string())];
    if c.google() {
        h.push(("x-goog-api-key".into(), key.into()));
    } else if c.openai() {
        if !key.is_empty() {
            h.push(("Authorization".into(), format!("Bearer {key}")));
        }
    } else {
        h.push(("x-api-key".into(), key.into()));
        h.push(("anthropic-version".into(), "2023-06-01".into()));
        if c.fallback && claude_caps(&c.model).fallback {
            h.push(("anthropic-beta".into(), "server-side-fallback-2026-07-01".into()));
        }
    }
    h
}

// Files API requests (a file Claude's code execution made): the key and version only. The API is out of beta, so no
// files-api beta header (it would bring back the beta response shapes).
pub fn files_headers(key: &str) -> Vec<(String, String)> {
    vec![("x-api-key".into(), key.into()), ("anthropic-version".into(), "2023-06-01".into())]
}

// Images a Gemini model made go back inline with every later request. Past this much base64 the older ones stay out
// (the newest answer's always go: they're what "change that" means); the conversation file keeps them all.
const GEMINI_RESEND: usize = 8_000_000;

fn gemini_history(messages: Vec<Value>) -> Vec<Value> {
    let mut out = messages;
    let (mut budget, mut newest) = (GEMINI_RESEND, true);
    for m in out.iter_mut().rev().filter(|m| m["role"] == "model") {
        for p in m["parts"].as_array_mut().into_iter().flatten().rev() {
            let Some(len) = p["inlineData"]["data"].as_str().map(str::len) else { continue };
            if newest || len <= budget {
                budget = budget.saturating_sub(len);
                continue;
            }
            budget = 0;
            // The part's thought signature stays, on the text that stands in for the image
            let mut text = json!({"text": "[An image made earlier, not sent again]"});
            if let Some(sig) = p.get("thoughtSignature") {
                text["thoughtSignature"] = sig.clone();
            }
            *p = text;
        }
        newest = false;
    }
    out
}

// The question as a user message in the provider's format; files go before the text
pub fn user_message(c: &Cfg) -> Value {
    if c.google() {
        let mut parts = c.parts.clone();
        parts.push(json!({"text": c.user_msg}));
        return json!({"role": "user", "parts": parts});
    }
    if c.parts.is_empty() {
        return json!({"role": "user", "content": c.user_msg});
    }
    let mut parts = c.parts.clone();
    parts.push(json!({"type": "text", "text": c.user_msg}));
    json!({"role": "user", "content": parts})
}

// paused: Claude's content so far after a pause_turn (sent back as the assistant turn, the server resumes)
pub fn body(c: &Cfg, history: &[Value], paused: &[Value]) -> Value {
    let mut messages = history.to_vec();
    messages.push(user_message(c));
    if c.google() {
        let mut body = json!({"contents": gemini_history(messages)});
        // An empty system prompt is rejected (Gemini) or pointless: left out
        if !c.system.is_empty() {
            body["system_instruction"] = json!({"parts": [{"text": c.system}]});
        }
        if let Some(t) = gemini_thinking(&c.model, &c.effort) {
            body["generationConfig"] = json!({"thinkingConfig": t});
        }
        if c.web {
            body["tools"] = json!([{"google_search": {}}]);
        }
        return body;
    }
    if c.openai() {
        let mut all = Vec::new();
        if !c.system.is_empty() {
            all.push(json!({"role": "system", "content": c.system}));
        }
        all.extend(messages);
        let mut body = json!({"model": c.model, "messages": all, "stream": true});
        // A compatible provider gets only what it takes (Mistral refuses stream_options)
        let compat = provider::compat(&c.provider);
        if compat.is_none_or(|p| p.usage) {
            body["stream_options"] = json!({"include_usage": true});
        }
        if let Some(e) = openai_effort(&c.model, &c.effort) {
            body["reasoning_effort"] = e.into();
        }
        if c.local() {
            provider::local_thinking(&mut body, &c.effort);
        }
        if compat.is_some_and(|p| p.reasoning_split) {
            body["reasoning_split"] = true.into();
        }
        return body;
    }
    let caps = claude_caps(&c.model);
    if !paused.is_empty() {
        messages.push(json!({"role": "assistant", "content": paused}));
    }
    let mut body = json!({"model": c.model, "max_tokens": 16000, "stream": true, "messages": messages});
    if !c.system.is_empty() {
        body["system"] = c.system.clone().into();
    }
    if caps.adaptive {
        body["thinking"] = json!({"type": "adaptive"});
    }
    let effort = claude_effort(&caps, &c.effort);
    if !effort.is_empty() {
        body["output_config"] = json!({"effort": effort});
    }
    if c.web {
        let mut tool = json!({"type": caps.search, "name": "web_search"});
        if !c.max_uses.is_null() {
            tool["max_uses"] = c.max_uses.clone();
        }
        body["tools"] = json!([tool]);
    }
    if c.web || !history.is_empty() {
        body["cache_control"] = json!({"type": "ephemeral"});
    }
    if c.fallback && caps.fallback {
        body["fallbacks"] = "default".into();
    }
    body
}

// Why the request can't be sent (None = it can)
pub fn precheck(c: &Cfg, key: &str) -> Option<String> {
    if !provider::known(&c.provider) {
        return Some("Unknown provider".into());
    }
    // A local server and the Antigravity CLI need no key: none set up gives no key_error
    if key.is_empty() && !(provider::keyless(&c.provider) && c.key_error.is_empty()) {
        return Some(if c.key_error.is_empty() { "No API key set".into() } else { c.key_error.clone() });
    }
    None
}

// The provider's error message for a failed request
pub fn api_error(c: &Cfg, body: &str, status: u16) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let msg = v["error"]["message"].as_str().or_else(|| v[0]["error"]["message"].as_str()).unwrap_or("").to_string();
    // Grounding isn't part of Gemini's free tier; a rate limit that doesn't name it is a plain one
    if c.google() && c.web && status == 429 {
        let all = format!("{msg} {body}").to_lowercase();
        if all.contains("grounding") || ["google search", "google_search", "googlesearch", "google-search"].iter().any(|g| all.contains(g)) {
            return "web search needs a paid key; turn off web search for this action".into();
        }
    }
    if msg.is_empty() {
        format!("HTTP {status}")
    } else {
        msg
    }
}

// A stream's error type worth retrying (overloaded, rate limited, a server error)
pub fn stream_retryable(error_type: &str) -> bool {
    let t = error_type.to_lowercase();
    ["overloaded", "rate_limit", "api_error", "unavailable", "resource_exhausted", "internal", "server_error"].iter().any(|k| t.contains(k))
}

// A page's host for the sources list: "https://www.example.com/x" → "example.com"
pub fn host(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &url[8..]
    } else if lower.starts_with("http://") {
        &url[7..]
    } else {
        return String::new();
    };
    let h = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    match h.get(..4) {
        Some(w) if w.eq_ignore_ascii_case("www.") => h[4..].to_string(),
        _ => h.to_string(),
    }
}

// $ per million tokens (input, output) and what a cache read costs of the input price, by model family. A model
// that isn't listed has no price (null), never $0.
pub fn price(model: &str) -> Option<[f64; 3]> {
    let (fam, v) = claude_version(model)?;
    Some(match (fam.as_str(), v) {
        ("opus", 505..=599) => [4.0, 20.0, 0.05],
        ("opus", 500..=504) => [5.0, 25.0, 0.1],
        ("opus", 405..=499) => [5.0, 25.0, 0.1],
        ("opus", 400..=401) => [15.0, 75.0, 0.1],
        ("sonnet", 505..=599) => [2.0, 10.0, 0.05],
        ("sonnet", 500..=504) => [2.0, 10.0, 0.1],
        ("sonnet", 400..=499) => [3.0, 15.0, 0.1],
        ("haiku", 505..=599) => [0.10, 0.50, 0.1], // prompts up to 100k tokens (above: 5x)
        ("haiku", 405..=499) => [1.0, 5.0, 0.1],
        _ => return None,
    })
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
