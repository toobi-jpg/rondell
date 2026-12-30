// One stateless model call and what it needs; the providers' rules it shares with the answers are in core/provider.rs.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{
    generate,
    text::{trim_st, uri_encode, WS},
};
use crate::{
    core::{
        antigravity, builtin, jev, pattern,
        provider::{
            attach_parts, chat_completions, claude_caps, claude_effort, compat, endpoint, file_part, file_type, gemini_thinking, images_only, is_local,
            local_thinking, not_running, openai_effort, provider_name, provider_of, Endpoint,
        },
        CancelToken,
    },
    http, store,
};

// A model call's whole time, retries included, when the caller has no deadline of its own
pub const DEADLINE: Duration = Duration::from_secs(300);

// What a model call returns: the text, or a short error for the HUD with the HTTP status and the whole message.
// retry / quota: from Google's 429 only (google_limit)
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Reply {
    pub text: String,
    pub error: String,
    pub status: u16,
    pub detail: String,
    pub retry: u32,
    pub quota: String,
    pub outputs: Vec<Output>,
}

// What a generating model made (generate.rs): its bytes, or with `file` the file holding them, a download too big for memory
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub file: Option<std::sync::Arc<generate::MadeFile>>,
}

impl Reply {
    pub(super) fn fail(detail: impl Into<String>) -> Self {
        let detail = detail.into();
        Reply { error: detail.chars().take(40).collect(), detail, ..Default::default() }
    }
}

// The first models[] entry with this id
pub fn preset(settings: &Value, id: &str) -> Option<Value> {
    settings["models"].as_array()?.iter().find(|m| m["id"] == id).cloned()
}

// The schema's place in a body: the placeholder is swapped for the schema as written, so its key order survives
const SLOT: &str = "@@schema:6b1f@@";

// `,"additionalProperties": true|false` and the like, removed (Gemini's OpenAPI subset has none)
fn strip_additional(schema: &str) -> String {
    let mut s = schema.to_string();
    for p in [r#",\s*"additionalProperties"\s*:\s*(?:true|false)"#, r#""additionalProperties"\s*:\s*(?:true|false)\s*,?"#] {
        let Ok(re) = pattern::compile(p) else { continue };
        let mut out = String::with_capacity(s.len());
        let mut pos = 0;
        for m in re.find_iter(s.as_bytes()).flatten() {
            out.push_str(&s[pos..m.start()]);
            pos = m.end();
        }
        out.push_str(&s[pos..]);
        s = out;
    }
    s
}

// The request for one call: url, headers and the body as JSON text
#[derive(Debug)]
pub struct Built {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

// The system prompt: its parts (none for a plain string), and the whole
fn system_text(system: &Value) -> (Vec<String>, String) {
    match system {
        Value::Array(a) => {
            let parts: Vec<String> = a.iter().map(super::text::field).filter(|p| !p.is_empty()).collect();
            let all = parts.join("\n\n");
            (parts, all)
        }
        other => (Vec::new(), super::text::field(other)),
    }
}

// The body (keys sorted; the schema spliced in as written).
// system: a string, or an array of parts (stable first: Claude caches up to the end of the first). schema: "" none,
// "json" any JSON (Gemini, OpenAI), else a JSON schema. parts: the files, before the message. ep: the key, and a local
// server's address.
pub fn build(preset: &Value, ep: &Endpoint, system: &Value, user_msg: &str, schema: &str, mut parts: Vec<Value>) -> Result<Built, String> {
    let key = ep.key.as_str();
    let provider = provider_of(preset);
    let model = preset["model"].as_str().unwrap_or("");
    let effort = match preset.get("effort") {
        None => "medium",
        Some(e) => e.as_str().unwrap_or(""),
    };
    let has_text = !user_msg.trim_matches(WS).is_empty();
    let (sys_parts, system) = system_text(system);
    let has_system = !system.trim_matches(WS).is_empty();
    let mut raw = String::new();
    let mut slot = |s: &str| -> Result<Value, String> {
        serde_json::from_str::<Value>(s).map_err(|e| format!("The schema isn't valid JSON: {e}"))?;
        raw = s.to_string();
        Ok(SLOT.into())
    };
    let content = if parts.is_empty() {
        Value::from(user_msg)
    } else {
        if has_text {
            parts.push(if provider == "google" { json!({"text": user_msg}) } else { json!({"type": "text", "text": user_msg}) });
        }
        Value::Array(parts.clone())
    };
    let (url, mut headers, body) = match provider {
        "google" => {
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", uri_encode(model));
            let mut body = json!({"contents": [{"role": "user", "parts": if parts.is_empty() { json!([{"text": user_msg}]) } else { Value::Array(parts) }}]});
            if has_system {
                body["system_instruction"] = json!({"parts": [{"text": system}]});
            }
            let mut config = serde_json::Map::new();
            if let Some(t) = gemini_thinking(model, effort) {
                config.insert("thinkingConfig".into(), t);
            }
            if schema == "json" {
                config.insert("responseMimeType".into(), "application/json".into());
            } else if !schema.is_empty() {
                config.insert("responseMimeType".into(), "application/json".into());
                // agent.js writes Gemini's OpenAPI subset (it has propertyOrdering) for responseSchema, which has no
                // additionalProperties; any other schema is full JSON Schema, for responseJsonSchema
                if schema.to_ascii_lowercase().contains("\"propertyordering\"") {
                    config.insert("responseSchema".into(), slot(&strip_additional(schema))?);
                } else {
                    config.insert("responseJsonSchema".into(), slot(schema)?);
                }
            }
            if !config.is_empty() {
                body["generationConfig"] = Value::Object(config);
            }
            (url, vec![("x-goog-api-key".to_string(), key.to_string())], body)
        }
        // A local server (and the built-in one) speaks OpenAI's Chat Completions too; it may take no key. So do the
        // compatible providers, at their own base
        p if chat_completions(p) => {
            let mut messages = Vec::new();
            if has_system {
                messages.push(json!({"role": "system", "content": system}));
            }
            messages.push(json!({"role": "user", "content": content}));
            let mut body = json!({"model": model, "messages": messages});
            if let Some(e) = openai_effort(model, effort) {
                body["reasoning_effort"] = e.into();
            }
            if schema == "json" {
                body["response_format"] = json!({"type": "json_object"});
            } else if !schema.is_empty() {
                body["response_format"] = json!({"type": "json_schema", "json_schema": {"name": "result", "strict": true, "schema": slot(schema)?}});
            }
            let auth = if key.is_empty() { vec![] } else { vec![("Authorization".to_string(), format!("Bearer {key}"))] };
            if is_local(provider) {
                local_thinking(&mut body, effort);
            }
            if compat(provider).is_some_and(|c| c.reasoning_split) {
                body["reasoning_split"] = true.into();
            }
            if provider == "openai" {
                ("https://api.openai.com/v1/chat/completions".to_string(), auth, body)
            } else {
                (format!("{}/chat/completions", ep.base), auth, body)
            }
        }
        "anthropic" => {
            let caps = claude_caps(model);
            let mut body = json!({"model": model, "max_tokens": 16000, "messages": [{"role": "user", "content": content}]});
            if caps.adaptive {
                body["thinking"] = json!({"type": "adaptive"});
            }
            let mut config = serde_json::Map::new();
            let level = claude_effort(&caps, effort);
            if !level.is_empty() {
                config.insert("effort".into(), level.into());
            }
            if !schema.is_empty() && schema != "json" {
                config.insert("format".into(), json!({"type": "json_schema", "schema": slot(schema)?}));
            }
            if !config.is_empty() {
                body["output_config"] = Value::Object(config);
            }
            if has_system {
                body["system"] = system.into();
                // One text block per part, the cache breakpoint after the first
                if sys_parts.len() > 1 {
                    let mut blocks: Vec<Value> = sys_parts.iter().map(|p| json!({"type": "text", "text": p})).collect();
                    blocks[0]["cache_control"] = json!({"type": "ephemeral"});
                    body["system"] = Value::Array(blocks);
                }
            }
            let mut headers = vec![("x-api-key".to_string(), key.to_string()), ("anthropic-version".to_string(), "2023-06-01".to_string())];
            if store::truthy(&preset["fallback"]) && caps.fallback {
                headers.push(("anthropic-beta".into(), "server-side-fallback-2026-07-01".into()));
                body["fallbacks"] = "default".into();
            }
            ("https://api.anthropic.com/v1/messages".to_string(), headers, body)
        }
        // N38: never another provider's request (or key) sent to one of these
        _ => return Err("Unknown provider".into()),
    };
    headers.push(("content-type".into(), "application/json".into()));
    let mut body = body.to_string();
    if !raw.is_empty() {
        body = body.replacen(&format!("\"{SLOT}\""), &raw, 1);
    }
    Ok(Built { url, headers, body })
}

// One stateless model call. files, then a Screenshot's JPEG (`shot`, sent from memory, never written:
// N42), go before the message. deadline: the whole call, retries included (none: 300 s); 429 / 5xx are retried
// twice within it. A refusal or an answer cut off at the output limit is an error ("Refused", "Cut off"). loaded:
// called once a built-in model's server is ready, before the call.
#[allow(clippy::too_many_arguments)]
pub fn request(
    settings: &Value,
    preset: &Value,
    system: &Value,
    user_msg: &str,
    schema: &str,
    files: &[PathBuf],
    shot: Option<&[u8]>,
    deadline: Option<Instant>,
    cancel: Option<&CancelToken>,
    loaded: &mut dyn FnMut(),
) -> Reply {
    let provider = provider_of(preset);
    let mut ep = endpoint(settings, provider);
    if let Some(why) = ep.missing() {
        return Reply { error: why.into(), detail: why.into(), ..Default::default() };
    }
    let mut parts = match attach_parts(provider, files, false) {
        Ok(p) => p,
        Err(e) => return Reply::fail(e),
    };
    if let Some(jpeg) = shot {
        let Some(data) = crate::settings::b64_encode(jpeg) else { return Reply::fail("The screenshot couldn't be sent") };
        parts.push(file_part(provider, "image", "image/jpeg", "jpg", "Screenshot.jpg", &data));
    }
    if user_msg.trim_matches(WS).is_empty() && parts.is_empty() {
        // every provider rejects an empty message (400)
        return Reply { error: "Nothing to send".into(), detail: "Nothing to send".into(), ..Default::default() };
    }
    let deadline = deadline.unwrap_or_else(|| Instant::now() + DEADLINE);
    if provider == "antigravity" {
        return ask_antigravity(preset, &system_text(system).1, user_msg, parts, deadline, cancel);
    }
    // A built-in model: its server, started (and loaded) for this call if need be, kept until the reply is in
    let _lease = if provider == "builtin" {
        let vision = shot.is_some() || files.iter().any(|f| file_type(f).0 == "image");
        match builtin::ready(settings, preset["model"].as_str().unwrap_or(""), vision, cancel, deadline, &mut || {}) {
            Ok(lease) => {
                (ep.base, ep.key) = (lease.base.clone(), lease.key.clone());
                loaded();
                Some(lease)
            }
            Err(e) => return Reply { error: e.clone(), detail: e, ..Default::default() },
        }
    } else {
        None
    };
    let built = match build(preset, &ep, system, user_msg, schema, parts) {
        Ok(b) => b,
        Err(e) => return Reply::fail(e),
    };
    send(&built, provider, deadline, cancel)
}

// The same call through the Antigravity CLI: no schema (a system prompt that wants a format says so itself), no effort (its
// model ids hold one), and never tried twice
fn ask_antigravity(preset: &Value, system: &str, user_msg: &str, parts: Vec<Value>, deadline: Instant, cancel: Option<&CancelToken>) -> Reply {
    let user = json!({"role": "user", "content": parts.into_iter().chain([json!({"type": "text", "text": user_msg})]).collect::<Vec<_>>()});
    let ask = antigravity::Ask {
        web: false,
        model: preset["model"].as_str().unwrap_or(""),
        or_default: preset["orDefault"] == true,
        system,
        prompt: antigravity::blocks(&[], &user, ""),
    };
    let mut out = String::new();
    let end = antigravity::ask(ask, deadline, cancel, &mut |s| {
        if let antigravity::Said::Text(t) = s {
            out.push_str(t);
        }
    });
    match end {
        Ok(end) => answered(if end.stop == "max_turn_requests" { "max_tokens" } else { &end.stop }, &out),
        Err(e) => {
            // The HUD names the provider before the error
            let detail = e.text();
            let error = detail.strip_prefix(provider_name("antigravity")).unwrap_or(&detail).trim_start();
            Reply { error: error.chars().take(40).collect(), detail, ..Default::default() }
        }
    }
}

// The statuses a text call retries (a call that fails has cost nothing)
const RETRIED: &[u16] = &[408, 429, 500, 502, 503, 504, 529];

// The call itself, and the reply read per provider
pub fn send(built: &Built, provider: &str, deadline: Instant, cancel: Option<&CancelToken>) -> Reply {
    match send_raw(built, provider, deadline, cancel, http::MAX_BODY, RETRIED) {
        Ok(res) => read(provider, res.status, &res.text()),
        Err(reply) => reply,
    }
}

// The call itself, retried on `retry` within the deadline: the provider's reply whatever its status, or why there is none
pub fn send_raw(
    built: &Built,
    provider: &str,
    deadline: Instant,
    cancel: Option<&CancelToken>,
    max_body: usize,
    retry: &[u16],
) -> Result<http::Response, Reply> {
    let started = Instant::now();
    let headers: Vec<(&str, &str)> = built.headers.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    let mut attempt = 1;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let wait = left.as_millis().clamp(1, u32::MAX as u128) as u32;
        let req = http::Request {
            method: "POST",
            url: &built.url,
            headers: &headers,
            body: built.body.as_bytes(),
            timeouts: http::Timeouts { resolve: 5000, connect: 5000, send: wait, receive: wait },
            deadline: Some(deadline),
            cancel,
            max_body,
        };
        let res = match http::send(&req, None) {
            Ok(r) => r,
            Err(http::Error::Deadline) => {
                let secs = started.elapsed().as_secs_f64().round();
                return Err(Reply { error: "Timed out".into(), detail: format!("Timed out after {secs} s"), ..Default::default() });
            }
            Err(e) if is_local(provider) && e.cannot_connect() => {
                let down = not_running(&built.url);
                return Err(Reply { error: down.clone(), detail: down, ..Default::default() });
            }
            Err(e) => return Err(Reply::fail(e.to_string())),
        };
        if !retry.contains(&res.status) {
            return Ok(res);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let mut after = jev::retry_after(&res);
        if provider == "google" && res.status == 429 {
            // A day's quota (or a limit of 0) no wait fixes; Google's own wait only when it is short (a longer one is the
            // caller's to show, and a call nobody waits for any more mustn't spend the quota later) and the answer still
            // has time after it
            let (retry, quota) = google_limit(&serde_json::from_str(&res.text()).unwrap_or_default());
            let wait = Duration::from_secs(retry.into());
            if quota == "day" || retry > 0 && (wait > GOOGLE_WAIT_MAX || wait + GOOGLE_SPARE >= left) {
                return Ok(res);
            }
            if retry > 0 {
                after = Some(retry.into());
            }
        }
        let Some(pause) = jev::retry_pause(res.status, attempt, after, left) else { return Ok(res) };
        let slept = match cancel {
            Some(c) => c.sleep(pause),
            None => {
                std::thread::sleep(pause);
                true
            }
        };
        if !slept {
            return Err(Reply::fail(http::Error::Cancelled.to_string()));
        }
        attempt += 1;
    }
}

// A provider's reply, read into a Reply: its text, or why there is none
pub fn read(provider: &str, status: u16, text: &str) -> Reply {
    let resp: Value = serde_json::from_str(text).unwrap_or_else(|_| json!({}));
    if status != 200 {
        let msg = match &resp["error"]["message"] {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => format!("HTTP {status}"),
        };
        let (retry, quota) = if provider == "google" && status == 429 { google_limit(&resp) } else { (0, "") };
        return Reply { error: msg.chars().take(40).collect(), status, detail: msg, retry, quota: quota.into(), ..Default::default() };
    }
    let unexpected = || Reply::fail("The provider's reply had no answer in it");
    let mut out = String::new();
    let stop = match provider {
        "google" => {
            let cand = resp["candidates"].get(0).cloned().unwrap_or_else(|| json!({}));
            for part in cand["content"]["parts"].as_array().into_iter().flatten() {
                if !store::truthy(&part["thought"]) {
                    out.push_str(part["text"].as_str().unwrap_or(""));
                }
            }
            let reason = match cand["finishReason"].as_str() {
                Some(r) => r.to_string(),
                None if resp.get("promptFeedback").is_some() => "SAFETY".into(),
                None => String::new(),
            };
            match reason.as_str() {
                "MAX_TOKENS" => "max_tokens".to_string(),
                "SAFETY" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII" | "RECITATION" => "refusal".into(),
                r => r.into(),
            }
        }
        p if chat_completions(p) => {
            // A provider can answer a failed upstream with a 200 holding only {"error": {"message"}}
            let Some(choice) = resp["choices"].get(0) else {
                let Some(msg) = resp["error"]["message"].as_str().filter(|m| !m.is_empty()) else { return unexpected() };
                return Reply { error: msg.chars().take(40).collect(), status, detail: msg.into(), ..Default::default() };
            };
            out = choice["message"]["content"].as_str().unwrap_or("").to_string();
            if store::truthy(&choice["message"]["refusal"]) {
                "refusal".into()
            } else if choice["finish_reason"] == "length" {
                "max_tokens".into()
            } else {
                String::new()
            }
        }
        _ => {
            // Content can start with (empty) thinking blocks; only the text blocks count
            let Some(blocks) = resp["content"].as_array() else { return unexpected() };
            for b in blocks.iter().filter(|b| b["type"] == "text") {
                out.push_str(b["text"].as_str().unwrap_or(""));
            }
            resp["stop_reason"].as_str().unwrap_or("").to_string()
        }
    };
    answered(&stop, &out)
}

// What a reply that ended for this reason says: its text, or why there is none
fn answered(stop: &str, out: &str) -> Reply {
    if stop == "refusal" {
        return Reply { error: "Refused".into(), detail: "Refused".into(), ..Default::default() };
    }
    if stop == "max_tokens" {
        // half an answer (or of a JSON reply) must not be pasted as if it were whole
        return Reply { error: "Cut off".into(), detail: "Cut off: the answer reached the output limit".into(), ..Default::default() };
    }
    let text = trim_st(out).to_string();
    if text.is_empty() {
        return Reply { error: "Empty Result".into(), detail: "Empty Result".into(), ..Default::default() };
    }
    Reply { text, ..Default::default() }
}

// What a call waiting out Google's retryDelay still needs for the answer itself
const GOOGLE_SPARE: Duration = Duration::from_secs(5);
// The longest of Google's waits a call sits out itself
const GOOGLE_WAIT_MAX: Duration = Duration::from_secs(10);

// Google's 429 (RESOURCE_EXHAUSTED): its RetryInfo wait in whole seconds (0 = none said) and the quota that ran out:
// "day" (also a limit of 0, which no wait fixes; then no wait either), "minute", or "" when it doesn't say
fn google_limit(resp: &Value) -> (u32, &'static str) {
    let err = &resp["error"];
    let mut retry = 0;
    let (mut day, mut minute) = (false, false);
    for d in err["details"].as_array().into_iter().flatten() {
        let kind = d["@type"].as_str().unwrap_or("");
        if kind.ends_with("google.rpc.RetryInfo") {
            let secs = d["retryDelay"].as_str().and_then(|s| s.trim().trim_end_matches('s').parse::<f64>().ok()).unwrap_or(0.0);
            if secs.is_finite() && secs > 0.0 {
                retry = secs.ceil().min(u32::MAX as f64) as u32;
            }
        } else if kind.ends_with("google.rpc.QuotaFailure") {
            for v in d["violations"].as_array().into_iter().flatten() {
                let id = v["quotaId"].as_str().unwrap_or("");
                day |= id.contains("PerDay") || v["quotaValue"].as_str().is_some_and(|q| q.trim() == "0") || v["quotaValue"] == 0;
                minute |= id.contains("PerMinute");
            }
        }
    }
    // The message names the limit too: "…, limit: 0, model: …"
    let msg = err["message"].as_str().unwrap_or("");
    day |= msg.match_indices("limit: 0").any(|(i, m)| !msg[i + m.len()..].starts_with(|c: char| c.is_ascii_digit()));
    match (day, minute) {
        (true, _) => (0, "day"),
        (_, true) => (retry, "minute"),
        _ => (retry, ""),
    }
}

// --- Attachments ---

// What a model can read from attached files, by its provider: kinds, the largest image (0 = no
// limit of its own; Claude takes 5 MiB of base64, so 3.9 MB of file), the largest request with the files counted as
// base64, and the only audio extensions it takes (OpenAI's input_audio is wav or mp3). The prompt bar gets this.
pub fn model_attach(preset: &Value) -> Value {
    let model = preset["model"].as_str().unwrap_or("").to_ascii_lowercase();
    let name = preset["name"].as_str().unwrap_or("");
    let row = |kinds: &[&str], image: f64, total: u32| json!({"name": name, "kinds": kinds, "imageMb": image, "totalMb": total});
    let makes = generate::makes(provider_of(preset), preset["model"].as_str().unwrap_or(""));
    if makes.route.generates() {
        return row(if makes.takes_images { &["image"] } else { &[] }, 0.0, 50);
    }
    match provider_of(preset) {
        "anthropic" => row(&["image", "pdf", "text"], 3.9, 32),
        "google" => row(&["image", "pdf", "text", "audio", "video"], 0.0, 20),
        "antigravity" => row(&["image", "pdf", "text"], 0.0, 20),
        "openai" if model.starts_with("gpt-audio") => {
            let mut r = row(&["image", "pdf", "audio"], 0.0, 50);
            r["audio"] = json!(["wav", "mp3"]);
            r
        }
        "openai" => row(&["image", "pdf"], 0.0, 50),
        // Images reach a local model that can see; text files go in as text. A compatible provider's model the same
        p if images_only(p) => row(&["image", "text"], 0.0, 20),
        _ => row(&["image"], 0.0, 20),
    }
}

// Where a provider whose model list is public says whether the key is good (any key lists their models)
fn key_check(provider: &str) -> Option<&'static str> {
    (provider == "huggingface").then_some("https://huggingface.co/api/whoami-v2")
}

// Settings → Models: the models the local server or a compatible provider ({id, provider}; none = local) has (GET
// {base}/models, OpenAI's list), for the page's localModels reply: {id, ok, models, names?} or {id, ok: false, error,
// status?}. Rondell asks, not the page: few local servers let a web page in, nor does every provider (NVIDIA sends no
// CORS headers), and the key stays here. The Antigravity CLI is asked for its own.
pub fn local_models(req: &Value, settings: &Value) -> Value {
    if req["provider"] == "antigravity" {
        return match antigravity::models(Instant::now() + Duration::from_secs(60)) {
            Ok(all) => {
                let (models, names): (Vec<String>, Vec<String>) = all.into_iter().unzip();
                json!({"op": "localModels", "id": req["id"], "ok": true, "models": models, "names": names})
            }
            Err(e) => json!({"op": "localModels", "id": req["id"], "ok": false, "error": e.text()}),
        };
    }
    let provider = req["provider"].as_str().filter(|p| compat(p).is_some()).unwrap_or("local");
    let ep = endpoint(settings, provider);
    let fail = |error: &str| json!({"op": "localModels", "id": req["id"], "ok": false, "error": error});
    if let Some(why) = ep.missing() {
        return fail(why);
    }
    let url = format!("{}/models", ep.base);
    let auth = format!("Bearer {}", ep.key);
    let headers: Vec<(&str, &str)> = if ep.key.is_empty() { vec![] } else { vec![("Authorization", auth.as_str())] };
    let deadline = Instant::now() + Duration::from_secs(15);
    let get = |url: &str| http::send(&http::Request { headers: &headers, deadline: Some(deadline), ..http::Request::new("GET", url) }, None);
    let res = match key_check(provider).map(get) {
        Some(Ok(r)) if r.status == 200 => get(&url),
        Some(checked) => checked,
        None => get(&url),
    };
    match res {
        Err(e) if provider == "local" && e.cannot_connect() => fail(&not_running(&url)),
        Err(e) => fail(&e.to_string()),
        Ok(r) if r.status != 200 => {
            let mut f = fail(&format!("HTTP {}", r.status));
            f["status"] = r.status.into();
            f
        }
        Ok(r) => {
            let v: Value = serde_json::from_str(&r.text()).unwrap_or_default();
            // Something else answered there (another program, or an API without /models)
            let Some(list) = v["data"].as_array() else { return fail(&format!("No model list at {url}")) };
            let listed: Vec<&Value> = list.iter().filter(|m| m["id"].is_string()).collect();
            let models: Vec<&str> = listed.iter().filter_map(|m| m["id"].as_str()).collect();
            let mut reply = json!({"op": "localModels", "id": req["id"], "ok": true, "models": models});
            // Some name their models (Vercel: "Claude Sonnet 5.5")
            if listed.iter().any(|m| m["name"].is_string()) {
                reply["names"] = listed.iter().map(|m| m["name"].as_str().or(m["id"].as_str()).unwrap_or("")).collect::<Vec<_>>().into();
            }
            reply
        }
    }
}

// Why the model (model_attach) can't take these files and a Screenshot's JPEG of `shot` bytes, "" when it can (the
// bar's red chips say the same)
pub fn attach_problem(files: &[PathBuf], shot: Option<usize>, accept: &Value) -> String {
    let name = accept["name"].as_str().unwrap_or("");
    let has = |list: &Value, v: &str| list.as_array().is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(v))));
    let image_mb = accept["imageMb"].as_f64().unwrap_or(0.0);
    let total_mb = accept["totalMb"].as_f64().unwrap_or(0.0);
    let mut total = 0u64;
    // An image over the model's own limit, or the request's files past its total (counted as base64)
    let mut over = |kind: &str, size: u64| {
        if kind == "image" && image_mb > 0.0 && size as f64 > image_mb * 1e6 {
            return Some(format!("{name} takes images up to {image_mb} MB"));
        }
        total += size.div_ceil(3) * 4;
        (total as f64 > total_mb * 1e6).then(|| format!("{name} takes up to {total_mb} MB of files"))
    };
    for path in files {
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let (kind, _) = file_type(path);
        if has(&accept["kinds"], kind) && kind == "audio" && accept.get("audio").is_some() && !has(&accept["audio"], &ext) {
            let audio: Vec<String> = accept["audio"].as_array().into_iter().flatten().filter_map(|a| a.as_str()).map(str::to_uppercase).collect();
            return format!("{name} takes {} audio", audio.join(" or "));
        }
        if !has(&accept["kinds"], kind) {
            let what = match kind {
                "image" => "images".to_string(),
                "pdf" => "PDFs".into(),
                "text" => "text files".into(),
                "audio" | "video" => kind.into(),
                _ if !ext.is_empty() => format!(".{} files", ext.to_lowercase()),
                _ => file.clone(),
            };
            return format!("{name} can't read {what}");
        }
        let Ok(meta) = std::fs::metadata(path) else { return format!("{file} is gone") };
        if let Some(problem) = over(kind, meta.len()) {
            return problem;
        }
    }
    shot.and_then(|size| over("image", size as u64)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::provider::{file_kinds, Caps, TEXT_EXTS};

    #[test]
    fn claude_caps_and_effort() {
        let c = claude_caps("claude-opus-4-7");
        assert!(c.adaptive && c.efforts.contains(&"xhigh") && !c.fallback);
        let c = claude_caps("claude-sonnet-4-6");
        assert!(c.adaptive && !c.efforts.contains(&"xhigh"));
        assert_eq!(claude_effort(&c, "xhigh"), "high", "4.6 has no xhigh: the level below");
        let c = claude_caps("claude-opus-4-5-20251101");
        assert_eq!((c.adaptive, c.efforts.len()), (false, 3));
        assert_eq!(claude_effort(&c, "max"), "high");
        let c = claude_caps("claude-sonnet-4-20250514");
        assert_eq!(c, Caps { adaptive: false, efforts: &[], search: "web_search_20250305", fallback: false }, "a date is no minor version");
        assert_eq!(claude_effort(&c, "low"), "");
        assert_eq!(claude_caps("claude-3-5-sonnet-latest"), Caps { adaptive: false, efforts: &[], search: "web_search_20250305", fallback: false });
        assert!(claude_caps("claude-fable-5").fallback && claude_caps("Claude-Sonnet-5-5").fallback && !claude_caps("claude-sonnet-5").fallback);
        assert!(!claude_caps("claude-haiku-5-5").fallback);
        assert_eq!(claude_effort(&claude_caps("claude-opus-4-7"), ""), "");
        assert_eq!(claude_effort(&claude_caps("claude-opus-4-7"), "minimal"), "");
    }

    #[test]
    fn gemini_thinking_levels() {
        assert_eq!(gemini_thinking("gemini-3-pro-preview", "max"), Some(json!({"thinkingLevel": "high"})));
        assert_eq!(gemini_thinking("gemini-3-flash-lite", "low"), Some(json!({"thinkingLevel": "minimal"})));
        assert_eq!(gemini_thinking("gemini-2.5-pro", "low"), Some(json!({"thinkingBudget": 128})));
        assert_eq!(gemini_thinking("gemini-2.5-flash", "low"), Some(json!({"thinkingBudget": 0})));
        assert_eq!(gemini_thinking("gemini-2.5-flash", "medium"), Some(json!({"thinkingBudget": -1})));
        assert_eq!(gemini_thinking("gemini-2.0-flash", "high"), None);
        assert_eq!(gemini_thinking("gemini-3-pro", ""), None, "no effort is the model's default");
    }

    fn body(b: &Built) -> Value {
        serde_json::from_str(&b.body).unwrap()
    }

    fn k() -> Endpoint {
        Endpoint { key: "k".into(), ..Default::default() }
    }

    // A local server: OpenAI's Chat Completions at its own address, a key only when it has one, thinking off at low effort
    #[test]
    fn local_bodies() {
        let ep = Endpoint { base: "http://127.0.0.1:1234/v1".into(), ..Default::default() };
        let preset = json!({"provider": "local", "model": "qwen3.5:0.8b", "effort": "low"});
        let b = build(&preset, &ep, &json!("sys"), "hi", "json", vec![json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,x"}})]).unwrap();
        assert_eq!(b.url, "http://127.0.0.1:1234/v1/chat/completions");
        assert_eq!(b.headers, vec![("content-type".to_string(), "application/json".to_string())], "no key: no Authorization");
        let v = body(&b);
        assert_eq!(
            v["messages"][1]["content"],
            json!([{"type": "image_url", "image_url": {"url": "data:image/png;base64,x"}}, {"type": "text", "text": "hi"}])
        );
        assert_eq!((v["reasoning_effort"].as_str(), &v["chat_template_kwargs"]), (Some("none"), &json!({"enable_thinking": false})));
        assert_eq!(v["response_format"], json!({"type": "json_object"}));
        let ep = Endpoint { key: "lk".into(), ..ep };
        let b = build(&json!({"provider": "local", "model": "m"}), &ep, &json!(""), "hi", "", vec![]).unwrap();
        assert!(b.headers.contains(&("Authorization".into(), "Bearer lk".into())));
        assert!(body(&b).get("chat_template_kwargs").is_none() && body(&b).get("reasoning_effort").is_none(), "medium: the model decides");
        assert_eq!(read("local", 200, r#"{"choices":[{"message":{"content":"ok","reasoning":"hm"}}]}"#).text, "ok");
        assert_eq!(model_attach(&json!({"provider": "local"}))["kinds"], json!(["image", "text"]));
    }

    // A local server that isn't running: said at once, with its address
    #[test]
    fn local_server_down() {
        // A connected socket's own port: nothing listens there, and while it's held no parallel test's server can get it
        let down = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let held = std::net::TcpStream::connect(down.local_addr().unwrap()).unwrap();
        let port = held.local_addr().unwrap().port();
        let settings = json!({"providers": {"local": {"keySource": "none", "baseUrl": format!("http://localhost:{port}/v1")}}});
        let r = request(&settings, &json!({"provider": "local", "model": "m"}), &json!(""), "hi", "", &[], None, None, None, &mut || {});
        assert_eq!(r.error, format!("Server isn't running at 127.0.0.1:{port}"));
        let list = local_models(&json!({"id": 7}), &settings);
        assert_eq!((list["ok"].as_bool(), list["id"].as_i64(), list["error"].as_str()), (Some(false), Some(7), Some(r.error.as_str())));
        // Running: its list
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            // Its list, then something that isn't one (another program on that port)
            for body in [r#"{"object":"list","data":[{"id":"qwen3.5:0.8b"},{"id":"qwen3:1.7b"}]}"#, "<html>Hello</html>"] {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
            }
        });
        let settings = json!({"providers": {"local": {"keySource": "none", "baseUrl": format!("http://127.0.0.1:{port}/v1")}}});
        assert_eq!(local_models(&json!({"id": 8}), &settings), json!({"op": "localModels", "id": 8, "ok": true, "models": ["qwen3.5:0.8b", "qwen3:1.7b"]}));
        let other = local_models(&json!({"id": 9}), &settings);
        assert_eq!(
            (other["ok"].as_bool(), other["error"].as_str()),
            (Some(false), Some(format!("No model list at http://127.0.0.1:{port}/v1/models").as_str()))
        );
    }

    #[test]
    fn claude_bodies() {
        let preset = json!({"provider": "anthropic", "model": "claude-opus-5", "effort": "xhigh", "fallback": true});
        let b = build(
            &preset,
            &k(),
            &json!(["stable", "", "volatile"]),
            "hi",
            r#"{"type":"object","properties":{"z":{"type":"string"},"a":{"type":"string"}}}"#,
            vec![],
        )
        .unwrap();
        assert_eq!(b.url, "https://api.anthropic.com/v1/messages");
        assert!(b.headers.contains(&("x-api-key".into(), "k".into())) && b.headers.contains(&("anthropic-version".into(), "2023-06-01".into())));
        assert!(
            b.headers.contains(&("anthropic-beta".into(), "server-side-fallback-2026-07-01".into()))
                && b.headers.contains(&("content-type".into(), "application/json".into()))
        );
        let v = body(&b);
        assert_eq!(v["system"], json!([{"type": "text", "text": "stable", "cache_control": {"type": "ephemeral"}}, {"type": "text", "text": "volatile"}]));
        assert_eq!(v["output_config"]["effort"], "xhigh");
        assert_eq!((v["max_tokens"].as_u64(), v["thinking"]["type"].as_str(), v["fallbacks"].as_str()), (Some(16000), Some("adaptive"), Some("default")));
        assert_eq!(v["messages"], json!([{"role": "user", "content": "hi"}]));
        assert!(
            b.body.contains(r#""schema":{"type":"object","properties":{"z":{"type":"string"},"a":{"type":"string"}}}"#),
            "the schema's own key order: {}",
            b.body
        );
        // One system part: a plain string; no effort the model has: none sent; "json" has no Claude mode
        let preset = json!({"model": "claude-sonnet-4-20250514"});
        let v = body(&build(&preset, &k(), &json!("sys"), "hi", "json", vec![]).unwrap());
        assert!(v["system"] == "sys" && v.get("output_config").is_none() && v.get("thinking").is_none() && v.get("fallbacks").is_none());
        assert!(build(&preset, &k(), &json!(""), "hi", "{nope", vec![]).is_err(), "an invalid schema fails the call");
    }

    #[test]
    fn gemini_and_openai_bodies() {
        let preset = json!({"provider": "google", "model": "gemini-2.5 pro/x?y", "effort": ""});
        let schema = r#"{"type":"OBJECT","properties":{"b":{"type":"STRING"}},"propertyOrdering":["b"],"additionalProperties":false}"#;
        let b = build(&preset, &k(), &json!(["a", "b"]), "hi", schema, vec![json!({"inline_data": {"mime_type": "image/png", "data": "x"}})]).unwrap();
        assert_eq!(b.url, "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5%20pro%2Fx%3Fy:generateContent", "the model id is encoded");
        let v = body(&b);
        assert_eq!(v["contents"][0]["parts"], json!([{"inline_data": {"mime_type": "image/png", "data": "x"}}, {"text": "hi"}]));
        assert_eq!(v["system_instruction"], json!({"parts": [{"text": "a\n\nb"}]}));
        assert!(v["generationConfig"].get("thinkingConfig").is_none(), "no effort is the model's default");
        assert_eq!(v["generationConfig"]["responseMimeType"], "application/json");
        assert!(b.body.contains(r#""responseSchema":{"type":"OBJECT","properties":{"b":{"type":"STRING"}},"propertyOrdering":["b"]}"#), "{}", b.body);
        let v = body(&build(&json!({"provider": "google", "model": "gemini-3-flash"}), &k(), &json!(""), "hi", "", vec![]).unwrap());
        assert_eq!(v, json!({"contents": [{"role": "user", "parts": [{"text": "hi"}]}], "generationConfig": {"thinkingConfig": {"thinkingLevel": "medium"}}}));

        let preset = json!({"provider": "openai", "model": "gpt-5-mini", "effort": "low"});
        let b = build(&preset, &k(), &json!("sys"), "hi", r#"{"type":"object"}"#, vec![]).unwrap();
        assert_eq!((b.url.as_str(), b.headers[0].1.as_str()), ("https://api.openai.com/v1/chat/completions", "Bearer k"));
        let v = body(&b);
        assert_eq!(v["messages"], json!([{"role": "system", "content": "sys"}, {"role": "user", "content": "hi"}]));
        assert_eq!(v["reasoning_effort"], "low");
        assert_eq!(v["response_format"], json!({"type": "json_schema", "json_schema": {"name": "result", "strict": true, "schema": {"type": "object"}}}));
        let v = body(&build(&json!({"provider": "openai", "model": "gpt-4.1"}), &k(), &json!(""), "hi", "json", vec![]).unwrap());
        assert!(v.get("reasoning_effort").is_none() && v["response_format"] == json!({"type": "json_object"}));
        assert_eq!(body(&build(&json!({"provider": "openai", "model": "o3"}), &k(), &json!(""), "hi", "", vec![]).unwrap())["reasoning_effort"], "medium");
        // What Chat Completions takes
        assert_eq!(
            body(&build(&json!({"provider": "openai", "model": "gpt-5", "effort": "max"}), &k(), &json!(""), "hi", "", vec![]).unwrap())["reasoning_effort"],
            "high"
        );
        assert!(body(&build(&json!({"provider": "openai", "model": "gpt-5", "effort": ""}), &k(), &json!(""), "hi", "", vec![]).unwrap())
            .get("reasoning_effort")
            .is_none());
        // N38: no request for a provider Rondell doesn't know
        assert_eq!(build(&json!({"provider": "evil", "model": "m"}), &k(), &json!(""), "hi", "", vec![]).unwrap_err(), "Unknown provider");
    }

    // A compatible provider: OpenAI's Chat Completions at its own base, only the fields every one of them takes
    #[test]
    fn compat_bodies() {
        let ep = |p: &str| Endpoint { key: "k".into(), ..endpoint(&json!({}), p) };
        let b =
            build(&json!({"provider": "mistral", "model": "mistral-large-latest", "effort": "high"}), &ep("mistral"), &json!("sys"), "hi", "", vec![]).unwrap();
        assert_eq!((b.url.as_str(), b.headers[0].1.as_str()), ("https://api.mistral.ai/v1/chat/completions", "Bearer k"));
        assert_eq!(body(&b), json!({"model": "mistral-large-latest", "messages": [{"role": "system", "content": "sys"}, {"role": "user", "content": "hi"}]}));
        let v = body(&build(&json!({"provider": "minimax", "model": "MiniMax-M2"}), &ep("minimax"), &json!(""), "hi", "json", vec![]).unwrap());
        assert_eq!((v["reasoning_split"].as_bool(), &v["response_format"]), (Some(true), &json!({"type": "json_object"})));
        let b = build(&json!({"provider": "vercel", "model": "openai/gpt-5"}), &ep("vercel"), &json!(""), "hi", "", vec![]).unwrap();
        assert!(
            b.url == "https://ai-gateway.vercel.sh/v1/chat/completions" && body(&b).get("reasoning_effort").is_none(),
            "the effort rule reads the model's own name"
        );
        assert_eq!(read("deepseek", 200, r#"{"choices":[{"message":{"content":"ok","reasoning_content":"hm"}}]}"#).text, "ok");
        assert_eq!(model_attach(&json!({"provider": "groq"}))["kinds"], json!(["image", "text"]));
        let list = local_models(&json!({"id": 3, "provider": "groq"}), &json!({"providers": {"groq": {"keySource": "none"}}}));
        assert_eq!((list["ok"].as_bool(), list["error"].as_str()), (Some(false), Some("No API key set")), "its list needs its key");
    }

    #[test]
    fn replies() {
        let r = read(
            "anthropic",
            200,
            r#"{"content":[{"type":"thinking","thinking":""},{"type":"text","text":" Hi "},{"type":"text","text":"there\n"}],"stop_reason":"end_turn"}"#,
        );
        assert_eq!(r.text, "Hi there\n", "trimmed: spaces and tabs only");
        assert_eq!(read("anthropic", 200, r#"{"content":[],"stop_reason":"refusal"}"#).error, "Refused");
        let r = read("anthropic", 200, r#"{"content":[{"type":"text","text":"half"}],"stop_reason":"max_tokens"}"#);
        assert_eq!((r.text.as_str(), r.error.as_str(), r.detail.as_str()), ("", "Cut off", "Cut off: the answer reached the output limit"));
        assert_eq!(read("anthropic", 200, r#"{"content":[{"type":"text","text":"  "}]}"#).error, "Empty Result");
        let r = read("anthropic", 529, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded, please try again in a little while"}}"#);
        assert_eq!(
            (r.status, r.error.as_str(), r.detail.as_str()),
            (529, "Overloaded, please try again in a little", "Overloaded, please try again in a little while")
        );
        assert_eq!(read("openai", 500, "gateway").error, "HTTP 500");
        assert_eq!(
            read("google", 200, r#"{"candidates":[{"content":{"parts":[{"text":"x","thought":true},{"text":"ok"}]},"finishReason":"STOP"}]}"#).text,
            "ok"
        );
        assert_eq!(read("google", 200, r#"{"promptFeedback":{"blockReason":"OTHER"}}"#).error, "Refused");
        assert_eq!(read("google", 200, r#"{"candidates":[{"content":{"parts":[{"text":"x"}]},"finishReason":"MAX_TOKENS"}]}"#).error, "Cut off");
        assert_eq!(read("openai", 200, r#"{"choices":[{"message":{"content":null,"refusal":"no"},"finish_reason":"stop"}]}"#).error, "Refused");
        assert_eq!(read("openai", 200, r#"{"choices":[{"message":{"content":"x"},"finish_reason":"length"}]}"#).error, "Cut off");
        assert_eq!(read("openai", 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#).text, "ok");
        let r = read("groq", 200, r#"{"error":{"message":"Provider returned error","code":502}}"#);
        assert_eq!((r.error.as_str(), r.detail.as_str()), ("Provider returned error", "Provider returned error"), "a 200 that's an error: its message");
        assert_eq!(read("groq", 200, "{}").detail, "The provider's reply had no answer in it", "no answer, no message");
    }

    // Google's 429 bodies as its API sends them (a free-tier key)
    const PER_MINUTE: &str = r#"{"error":{"code":429,"message":"You exceeded your current quota, please check your plan and billing details. For more information on this error, head to: https://ai.google.dev/gemini-api/docs/rate-limits.\n* Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 15, model: gemini-3.5-flash-lite\nPlease retry in 36.4s.","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaMetric":"generativelanguage.googleapis.com/generate_content_free_tier_requests","quotaId":"GenerateRequestsPerMinutePerProjectPerModel-FreeTier","quotaDimensions":{"location":"global","model":"gemini-3.5-flash-lite"},"quotaValue":"15"}]},{"@type":"type.googleapis.com/google.rpc.Help","links":[{"description":"Learn more about Gemini API quotas","url":"https://ai.google.dev/gemini-api/docs/rate-limits"}]},{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"37s"}]}}"#;
    const PER_DAY: &str = r#"{"error":{"code":429,"message":"You exceeded your current quota, please check your plan and billing details.\n* Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 1000, model: gemini-3.5-flash-lite\nPlease retry in 5h12m.","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaMetric":"generativelanguage.googleapis.com/generate_content_free_tier_requests","quotaId":"GenerateRequestsPerDayPerProjectPerModel-FreeTier","quotaDimensions":{"location":"global","model":"gemini-3.5-flash-lite"},"quotaValue":"1000"}]},{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"1.5s"}]}}"#;

    #[test]
    fn google_quota_replies() {
        let r = read("google", 429, PER_MINUTE);
        assert_eq!((r.status, r.retry, r.quota.as_str()), (429, 37, "minute"));
        let r = read("google", 429, PER_DAY);
        assert_eq!((r.retry, r.quota.as_str()), (0, "day"), "no wait fixes a day's quota");
        let r = read(
            "google",
            429,
            r#"{"error":{"code":429,"message":"* Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_input_token_count, limit: 0, model: gemini-3.5-pro","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"1.5s"}]}}"#,
        );
        assert_eq!((r.retry, r.quota.as_str()), (0, "day"), "limit 0: none for this key");
        let r = read("google", 429, r#"{"error":{"code":429,"message":"Resource has been exhausted (e.g. check quota).","status":"RESOURCE_EXHAUSTED"}}"#);
        assert_eq!((r.retry, r.quota.as_str(), r.detail.as_str()), (0, "", "Resource has been exhausted (e.g. check quota)."));
        let short = PER_MINUTE.replace("\"37s\"", "\"1.5s\"");
        assert_eq!(read("google", 429, &short).retry, 2, "rounded up");
        assert_eq!((read("anthropic", 429, PER_MINUTE).retry, read("google", 503, PER_MINUTE).quota.as_str()), (0, ""), "Google's 429 only");
    }

    // A day's quota is never retried, nor a wait that wouldn't leave the answer time
    #[test]
    fn send_gives_up_on_google_quotas() {
        use std::{io::Write, net::TcpListener};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for body in [PER_DAY, PER_MINUTE] {
                let Ok((mut s, _)) = listener.accept() else { return };
                crate::http::read_request(&mut s);
                let _ = s.write_all(format!("HTTP/1.1 429 Too Many Requests\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
            }
        });
        let built = Built { url: format!("http://127.0.0.1:{port}/v1beta/models/m:generateContent"), headers: vec![], body: "{}".into() };
        let started = Instant::now();
        let r = send(&built, "google", Instant::now() + Duration::from_secs(20), None);
        assert_eq!((r.status, r.quota.as_str()), (429, "day"));
        let r = send(&built, "google", Instant::now() + Duration::from_secs(20), None);
        assert_eq!((r.status, r.retry, r.quota.as_str()), (429, 37, "minute"), "37 s don't fit in 20");
        assert!(started.elapsed() < Duration::from_secs(5), "neither waited");
    }

    #[test]
    fn attachments() {
        let claude = model_attach(&json!({"name": "Claude", "provider": "anthropic", "model": "claude-x"}));
        assert_eq!(claude, json!({"name": "Claude", "kinds": ["image", "pdf", "text"], "imageMb": 3.9, "totalMb": 32}));
        assert_eq!(model_attach(&json!({"provider": "openai", "model": "chatgpt-4o-latest"}))["kinds"], json!(["image", "pdf"]), "by provider");
        assert_eq!(model_attach(&json!({"provider": "openai", "model": "gpt-audio"}))["audio"], json!(["wav", "mp3"]));
        assert_eq!(model_attach(&json!({"model": "gemini-3"}))["kinds"], json!(["image", "pdf", "text"]), "no provider is Anthropic, as the call");
        let kinds = file_kinds();
        assert_eq!(
            (kinds["jpeg"].as_str(), kinds["3gp"].as_str(), kinds["vtt"].as_str(), kinds["flac"].as_str()),
            (Some("image"), Some("video"), Some("text"), Some("audio"))
        );
        assert_eq!(kinds.as_object().unwrap().len(), 21 + TEXT_EXTS.len());
        let dir = std::env::temp_dir().join(format!("rondell-engine-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("n.md");
        std::fs::write(&note, b"\xEF\xBB\xBFhello").unwrap();
        let png = dir.join("p.png");
        std::fs::write(&png, b"\x89PNG").unwrap();
        assert_eq!(attach_problem(&[note.clone(), png.clone()], None, &claude), "");
        assert_eq!(attach_problem(&[dir.join("x.mp3")], None, &claude), "Claude can't read audio");
        assert_eq!(attach_problem(&[dir.join("x.zip")], None, &claude), "Claude can't read .zip files");
        assert_eq!(attach_problem(&[dir.join("gone.txt")], None, &claude), "gone.txt is gone");
        let audio = model_attach(&json!({"name": "GPT", "provider": "openai", "model": "gpt-audio"}));
        assert_eq!(attach_problem(&[dir.join("x.ogg")], None, &audio), "GPT takes WAV or MP3 audio");
        let tiny = json!({"name": "M", "kinds": ["image"], "imageMb": 0, "totalMb": 0.000001});
        assert_eq!(attach_problem(std::slice::from_ref(&png), None, &tiny), "M takes up to 0.000001 MB of files");
        let parts = attach_parts("anthropic", &[note.clone(), png.clone()], false).unwrap();
        assert_eq!(parts[0], json!({"type": "text", "text": "<file name=\"n.md\">\nhello\n</file>"}));
        assert_eq!(parts[1], json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "iVBORw=="}}));
        let parts = attach_parts("openai", &[png.clone(), dir.join("d.pdf")], true).unwrap();
        assert_eq!(parts[0], json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,__QS_FILE_1__"}}));
        assert_eq!(parts[1], json!({"type": "file", "file": {"filename": "d.pdf", "file_data": "data:application/pdf;base64,__QS_FILE_2__"}}));
        assert_eq!(attach_parts("google", &[png], true).unwrap()[0], json!({"inline_data": {"mime_type": "image/png", "data": "__QS_FILE_1__"}}));
        let _ = std::fs::remove_dir_all(&dir);
        // A Screenshot's JPEG, sent from memory, counts toward the image and total limits
        assert_eq!(attach_problem(&[], Some(3_000_000), &claude), "");
        assert_eq!(attach_problem(&[], Some(4_000_000), &claude), "Claude takes images up to 3.9 MB");
        assert_eq!(attach_problem(&[], Some(16), &tiny), "M takes up to 0.000001 MB of files");
        let shot = |p: &str| file_part(p, "image", "image/jpeg", "jpg", "Screenshot.jpg", "QUJD");
        assert_eq!(shot("anthropic"), json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": "QUJD"}}));
        assert_eq!(shot("openai"), json!({"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,QUJD"}}));
        assert_eq!(shot("builtin"), shot("groq"), "every Chat Completions provider alike");
        assert_eq!(shot("google"), json!({"inline_data": {"mime_type": "image/jpeg", "data": "QUJD"}}));
    }

    // An ai step's Screenshot goes in the request as an image part from memory, after the files
    #[test]
    fn screenshot_sent_from_memory() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 8192];
            // the headers, then the body to its Content-Length
            let whole = |got: &[u8]| {
                let text = String::from_utf8_lossy(got).to_ascii_lowercase();
                let Some(end) = text.find("\r\n\r\n") else { return false };
                let len = text.split("content-length:").nth(1).and_then(|r| r.lines().next()).and_then(|l| l.trim().parse::<usize>().ok()).unwrap_or(0);
                got.len() >= end + 4 + len
            };
            while !whole(&got) {
                let n = s.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
            }
            let ok = r#"{"choices":[{"message":{"content":"seen"},"finish_reason":"stop"}]}"#;
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{ok}", ok.len()).as_bytes());
            String::from_utf8_lossy(&got).into_owned()
        });
        let settings = json!({"providers": {"local": {"keySource": "none", "baseUrl": format!("http://127.0.0.1:{port}/v1")}}});
        let preset = json!({"provider": "local", "model": "m"});
        let r = request(
            &settings,
            &preset,
            &Value::from(""),
            "What is this?",
            "",
            &[],
            Some(b"ABC"),
            Some(Instant::now() + Duration::from_secs(10)),
            None,
            &mut || {},
        );
        assert_eq!(r.text, "seen", "{}", r.detail);
        let got = server.join().unwrap();
        assert!(got.contains(r#""url":"data:image/jpeg;base64,QUJD""#) && got.contains(r#""type":"image_url""#), "{got}");
    }

    // The whole call against a local server: a busy reply retried, then the answer read
    #[test]
    fn send_retries_then_reads() {
        use std::{io::Write, net::TcpListener};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let ok = r#"{"content":[{"type":"text","text":"done"}],"stop_reason":"end_turn"}"#;
        let replies = [
            "HTTP/1.1 529 Overloaded\r\nretry-after: 0\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_string(),
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok}", ok.len()),
        ];
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut s, _)) = listener.accept() else { return };
                crate::http::read_request(&mut s);
                let _ = s.write_all(reply.as_bytes());
            }
        });
        let built =
            Built { url: format!("http://127.0.0.1:{port}/v1/messages"), headers: vec![("content-type".into(), "application/json".into())], body: "{}".into() };
        let r = send(&built, "anthropic", Instant::now() + Duration::from_secs(10), None);
        assert_eq!(r.text, "done");
        // Past the deadline: "Timed out", never a wait
        let r = send(&built, "anthropic", Instant::now(), None);
        assert_eq!(r.error, "Timed out");
    }
}
