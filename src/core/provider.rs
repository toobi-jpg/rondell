// The providers' rules, one copy for the engine's calls (engine/model.rs) and the answers' turns (answers/request.rs):
// which providers there are, their keys and names, what a Claude model accepts, Gemini's thinking, OpenAI's reasoning
// effort, and files as content parts.
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{
        EqualSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TokenIsAppContainer, TokenUser,
        TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER,
    },
    System::{
        Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::Shell::FOLDERID_ProgramFiles,
};

use super::{builtin, engine::text::uri_encode, launcher::apps::reg_string};
use crate::{paths, pure, settings, win};

// The providers a model can be from (N38), with COMPAT's. Beside them only TypeSafe (Jev, core/jev.rs) is asked, and a
// provider's key goes only to that provider. local: an OpenAI-compatible
// server on this PC (Ollama, LM Studio, llama.cpp), always at 127.0.0.1 (endpoint). builtin: a catalog model Rondell runs
// itself with llama-server (core/builtin), found per request
// (builtin::ready). antigravity: Google's Antigravity CLI, a program of the user's with its own sign-in
// (core/antigravity.rs): what it gets goes to Google.
pub const PROVIDERS: [&str; 6] = ["anthropic", "google", "openai", "local", "builtin", "antigravity"];

// Cloud providers that speak OpenAI's Chat Completions at a fixed https base with a Bearer key. A request carries only
// what all of them take (Mistral refuses a field it doesn't know, 422). usage: it streams the token counts when asked
// (stream_options.include_usage); reasoning_split: MiniMax keeps an M2 model's thinking out of the text.
pub struct Compat {
    pub id: &'static str,
    pub name: &'static str,
    pub base: &'static str,
    pub usage: bool,
    pub reasoning_split: bool,
}

const fn compat_one(id: &'static str, name: &'static str, base: &'static str, usage: bool) -> Compat {
    Compat { id, name, base, usage, reasoning_split: false }
}

pub const COMPAT: &[Compat] = &[
    compat_one("deepseek", "DeepSeek", "https://api.deepseek.com", true),
    compat_one("mistral", "Mistral", "https://api.mistral.ai/v1", false),
    compat_one("xai", "xAI", "https://api.x.ai/v1", true),
    compat_one("groq", "Groq", "https://api.groq.com/openai/v1", true),
    compat_one("moonshot", "Moonshot", "https://api.moonshot.ai/v1", false),
    Compat { id: "minimax", name: "MiniMax", base: "https://api.minimax.io/v1", usage: false, reasoning_split: true },
    compat_one("zai", "Z.ai", "https://api.z.ai/api/paas/v4", false),
    compat_one("together", "Together AI", "https://api.together.ai/v1", true),
    compat_one("fireworks", "Fireworks", "https://api.fireworks.ai/inference/v1", true),
    compat_one("huggingface", "Hugging Face", "https://router.huggingface.co/v1", true),
    compat_one("vercel", "Vercel AI Gateway", "https://ai-gateway.vercel.sh/v1", true),
    compat_one("nvidia", "NVIDIA", "https://integrate.api.nvidia.com/v1", false),
];

pub fn compat(provider: &str) -> Option<&'static Compat> {
    COMPAT.iter().find(|c| c.id == provider)
}

pub fn known(provider: &str) -> bool {
    PROVIDERS.contains(&provider) || compat(provider).is_some()
}

// Providers a chat panel answer can search the web with: Claude's and Gemini's tools, the Antigravity CLI's search
pub fn web_search(provider: &str) -> bool {
    matches!(provider, "anthropic" | "google" | "antigravity")
}

// OpenAI's Chat Completions: OpenAI's own, a local server's, the built-in one's and the compatible providers'
pub fn chat_completions(provider: &str) -> bool {
    matches!(provider, "openai" | "local" | "builtin") || compat(provider).is_some()
}

// Providers that take text files and images only: attach_named leaves the rest out and unread names them
pub fn images_only(provider: &str) -> bool {
    is_local(provider) || compat(provider).is_some()
}

// Providers reached at 127.0.0.1: a pill sends them files without asking first. builtin's models run on this computer; a local
// server may pass a request on (Ollama's cloud models do). Both speak OpenAI's Chat Completions at a base address on 127.0.0.1.
const LOCAL: [&str; 2] = ["local", "builtin"];

pub fn is_local(provider: &str) -> bool {
    LOCAL.contains(&provider)
}

// Providers that work without a key: one that isn't set up is no error
pub fn keyless(provider: &str) -> bool {
    is_local(provider) || provider == "antigravity"
}

// Ollama's address; LM Studio's is http://127.0.0.1:1234/v1
pub const LOCAL_BASE: &str = "http://127.0.0.1:11434/v1";

// Where a model's requests go and the key they carry
#[derive(Debug, Default, PartialEq)]
pub struct Endpoint {
    pub base: String, // local, a compatible provider: the OpenAI-compatible API's base URL, ".../v1"; "" for the others (their own URLs)
    pub key: String,
    pub why: String, // why there's no key; "" with no key = none needed (keyless)
}

impl Endpoint {
    // Why the request can't go: a key that's needed but missing
    pub fn missing(&self) -> Option<&str> {
        (self.key.is_empty() && !self.why.is_empty()).then_some(self.why.as_str())
    }
}

// The one place a model's endpoint is found. Local: Settings' address (only ever 127.0.0.1, pure::local_base) and
// its key, if it takes one. Built-in: none yet; the request's worker gets the address and key of the server it starts
// (builtin::ready), which needs no settings key. A compatible provider: its own base (COMPAT), never Settings'.
pub fn endpoint(settings: &Value, provider: &str) -> Endpoint {
    let (mut key, mut why) = provider_key(settings, provider);
    let base = if provider == "local" {
        pure::local_base(settings["providers"]["local"]["baseUrl"].as_str().unwrap_or("")).unwrap_or_else(|| LOCAL_BASE.into())
    } else if let Some(c) = compat(provider) {
        c.base.into()
    } else {
        String::new()
    };
    if provider == "local" {
        let port = pure::split_url(&base).map_or(0, |u| u.port);
        let owners: Vec<Listener> = builtin::listeners(port).into_iter().map(|pid| Listener { image: win::pid_image(pid), ours: same_user(pid) }).collect();
        if let Some(e) = not_ours(port, &owners, &ollama_installs()) {
            (key, why) = (String::new(), e);
        }
    }
    Endpoint { base, key, why }
}

// Ollama's port: a request there goes only to Ollama, never to another program that took the port (it would get the
// prompts and the key)
const OLLAMA_PORT: u16 = 11434;

// A program listening on the local server's port: its program's full path (None: it can't be asked) and same_user's
struct Listener {
    image: Option<String>,
    ours: bool,
}

// Why a request to the local server can't go: a listener that isn't the user's own (one that is could read the
// settings and keys anyway), or on Ollama's port one that isn't an Ollama install's program (ollama: their paths).
// No listener: nothing runs, the request says so itself
fn not_ours(port: u16, listeners: &[Listener], ollama: &[String]) -> Option<String> {
    if listeners.iter().any(|l| !l.ours) {
        return Some(format!("A program run by another user listens at 127.0.0.1:{port}"));
    }
    let installed = |l: &Listener| l.image.as_deref().is_some_and(|i| ollama.iter().any(|o| o.to_lowercase() == i.to_lowercase()));
    (port == OLLAMA_PORT && !listeners.iter().all(installed)).then(|| format!("Another program, not Ollama, listens at 127.0.0.1:{OLLAMA_PORT}"))
}

// Where Ollama's installer puts its program: the folder its uninstall key records (one picked with /DIR=), for the user
// or for everyone, and its default folders
fn ollama_installs() -> Vec<String> {
    let recorded = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(|root| reg_string(root, OLLAMA_UNINSTALL, Some("InstallLocation")));
    let user = paths::local_appdata().join(r"Programs\Ollama");
    let all = paths::known_folder(&FOLDERID_ProgramFiles).map(|p| p.join("Ollama"));
    ollama_exes(recorded.map(PathBuf::from).chain([user]).chain(all))
}

// Ollama's installer's AppId (app/ollama.iss), as Inno Setup names its uninstall key
const OLLAMA_UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{44E83376-CE68-45EB-8FC1-393500EB558C}_is1";

fn ollama_exes(folders: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
    folders.into_iter().map(|f| f.join("ollama.exe").to_string_lossy().into_owned()).collect()
}

// Whether a process runs as the user Rondell runs as, outside an AppContainer and at medium integrity or above. false:
// another user's, a sandboxed one, or one whose token can't be read
fn same_user(pid: u32) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (theirs, me) = (token_of(process), token_of(GetCurrentProcess()));
        let _ = CloseHandle(process);
        let ours = match (theirs, me) {
            (Some(t), Some(m)) => {
                let user = |b: &Vec<u64>| (*(b.as_ptr() as *const TOKEN_USER)).User.Sid;
                let same = token_info(t, TokenUser).zip(token_info(m, TokenUser)).is_some_and(|(a, b)| EqualSid(user(&a), user(&b)).is_ok());
                let boxed = token_info(t, TokenIsAppContainer).is_none_or(|b| b.first() != Some(&0));
                let medium = token_info(t, TokenIntegrityLevel).is_some_and(|b| {
                    let sid = (*(b.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
                    *GetSidSubAuthority(sid, *GetSidSubAuthorityCount(sid) as u32 - 1) >= MEDIUM_RID
                });
                same && !boxed && medium
            }
            _ => false,
        };
        for t in [theirs, me].into_iter().flatten() {
            let _ = CloseHandle(t);
        }
        ours
    }
}

// SECURITY_MANDATORY_MEDIUM_RID
const MEDIUM_RID: u32 = 0x2000;

fn token_of(process: HANDLE) -> Option<HANDLE> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok().map(|_| token)
}

// A token's information of one class, in u64s for its structs' alignment
fn token_info(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> Option<Vec<u64>> {
    let mut len = 0u32;
    unsafe {
        let _ = GetTokenInformation(token, class, None, 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        GetTokenInformation(token, class, Some(buf.as_mut_ptr() as _), len, &mut len).ok()?;
        Some(buf)
    }
}

// A local server that refused the connection isn't running ("Local model: Server isn't running at 127.0.0.1:11434")
pub fn not_running(url: &str) -> String {
    let at = pure::split_url(url).map(|u| format!("{}:{}", u.host, u.port)).unwrap_or_default();
    format!("Server isn't running at {at}")
}

// A model preset's provider; none is Anthropic
pub fn provider_of(preset: &Value) -> &str {
    preset["provider"].as_str().filter(|p| !p.is_empty()).unwrap_or("anthropic")
}

// For the HUD and the page: "Claude: Timed out"
pub fn provider_name(provider: &str) -> &str {
    match provider {
        "anthropic" => "Claude",
        "google" => "Gemini",
        "openai" => "OpenAI",
        "local" => "Local model",
        "builtin" => "Built-in model",
        "antigravity" => "Antigravity CLI",
        p => compat(p).map_or(p, |c| c.name),
    }
}

// The key for a provider (a model's, or typesafe for Jev) and, when there's none, why. A variable only if Settings
// lists it (KEY / TOKEN / SECRET names), as the page offers no other (N38). A local server needs none: no key set up
// gives no reason. The Antigravity CLI never has one: it signs in itself.
pub fn provider_key(settings: &Value, provider: &str) -> (String, String) {
    if !known(provider) && provider != "typesafe" {
        return (String::new(), "Unknown provider".into());
    }
    if provider == "antigravity" {
        return Default::default();
    }
    let p = &settings["providers"][provider];
    let (env, key) = (p["env"].as_str().unwrap_or(""), p["key"].as_str().unwrap_or(""));
    match p["keySource"].as_str() {
        Some("env") if !env.is_empty() => (settings::listed_env_value(env), format!("{env} not set")),
        Some("paste") if !key.is_empty() => (settings::unprotect(key).unwrap_or_default().trim().to_string(), "API key can't be decrypted".into()),
        _ if is_local(provider) => (String::new(), String::new()),
        _ => (String::new(), "No API key set".into()),
    }
}

// The host a provider's own key may go to: a compatible provider's base's, the fixed API host of the others that have a
// key. None: no key of its own to send (local, builtin, antigravity, unknown)
pub fn host_of(provider: &str) -> Option<String> {
    let host = match provider {
        "anthropic" => "api.anthropic.com",
        "google" => "generativelanguage.googleapis.com",
        "openai" => "api.openai.com",
        "typesafe" => "api.typesafe.ai",
        p => return compat(p).and_then(|c| pure::split_url(c.base)).map(|u| u.host.to_string()),
    };
    Some(host.into())
}

// A named key's entry (settings apiKeys, store.rs normalize)
fn named_entry<'a>(settings: &'a Value, name: &str) -> Option<&'a Value> {
    settings["apiKeys"].as_array()?.iter().find(|e| e["name"] == name)
}

// An API call's {key.<name>} (N84): the host it may go to when the key is set up, without reading it (Try it): a named
// key's own, or a provider's (host_of) whose key is pasted or read from a variable
pub fn key_host(settings: &Value, name: &str) -> Option<String> {
    if let Some(e) = named_entry(settings, name) {
        return e["key"].as_str().is_some_and(|k| !k.is_empty()).then(|| e["host"].as_str().unwrap_or("").to_string());
    }
    let p = &settings["providers"][name];
    let set = match p["keySource"].as_str() {
        Some("paste") => p["key"].as_str().is_some_and(|k| !k.is_empty()),
        Some("env") => p["env"].as_str().is_some_and(|e| !e.is_empty()),
        _ => false,
    };
    set.then(|| host_of(name)).flatten()
}

// An API call's {key.<name>} in its body (tests/fixtures/api-call.json "bodyKeys"): a model may hand a key back
// rewritten, past text::scrub, so a provider's own key never goes there, and a named key not to a model's host (any
// provider's, or this PC's own: the local server's address is always one, and any of the three reaches it). host: the
// request's, port aside, in any case (a trailing dot names the same host)
pub fn body_key_refused(name: &str, host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    let this_pc = ["127.0.0.1", "localhost", "::1"].map(String::from);
    let mut model = PROVIDERS.iter().copied().chain(COMPAT.iter().map(|c| c.id)).chain(["typesafe"]).filter_map(host_of).chain(this_pc);
    known(name) || name == "typesafe" || model.any(|h| h.eq_ignore_ascii_case(host))
}

// An API call's {key.<name>} at send time: (its value, the host it may go to). Err: the step's message for a key that
// isn't there (or can't be read). The value is never logged or kept (N84).
pub fn named_key(settings: &Value, name: &str) -> Result<(String, String), String> {
    let missing = || format!("API call: no key named {name}");
    let host = key_host(settings, name).ok_or_else(missing)?;
    let value = match named_entry(settings, name) {
        Some(e) => settings::unprotect(e["key"].as_str().unwrap_or("")).unwrap_or_default().trim().to_string(),
        None => provider_key(settings, name).0,
    };
    if value.is_empty() {
        return Err(missing());
    }
    Ok((value, host))
}

// --- Claude ---

// What a Claude model accepts
#[derive(Debug, PartialEq)]
pub struct Caps {
    pub adaptive: bool,
    pub efforts: &'static [&'static str],
    pub search: &'static str,
    pub fallback: bool,
}

const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

// family and v = major * 100 + minor of "claude-<family>-<major>[-<minor>]"; a dated id (claude-opus-4-20250514) is 4.0
pub fn claude_version(model: &str) -> Option<(String, u64)> {
    let m = model.to_lowercase();
    let rest = m.strip_prefix("claude-")?;
    let fam = rest.bytes().take_while(u8::is_ascii_lowercase).count();
    if fam == 0 {
        return None;
    }
    let (family, rest) = rest.split_at(fam);
    let rest = rest.strip_prefix('-')?;
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digits(rest);
    if n == 0 {
        return None;
    }
    let major: u64 = rest[..n].parse().unwrap_or(u64::MAX / 200);
    // A minor is one or two digits, never the start of a longer number (a date)
    let minor = rest[n..].strip_prefix('-').map(|r| (r, digits(r))).filter(|(_, d)| (1..=2).contains(d)).map(|(r, d)| r[..d].parse().unwrap_or(0)).unwrap_or(0);
    Some((family.to_string(), major.saturating_mul(100).saturating_add(minor)))
}

// Adaptive thinking and effort from 4.6 (low/medium/high/max, xhigh from 4.7); Opus 4.5: effort low/medium/high only;
// older ones and claude-3-*: neither. The dynamic-filtering web search on Opus / Sonnet 4.6+ and Fable / Mythos; the
// server-side fallback on Opus / Fable / Mythos 5+ and Sonnet 5.5+.
pub fn claude_caps(model: &str) -> Caps {
    let mut caps = Caps { adaptive: false, efforts: &[], search: "web_search_20250305", fallback: false };
    let Some((fam, v)) = claude_version(model) else { return caps };
    if v >= 406 {
        caps.adaptive = true;
        caps.efforts = if v >= 407 { &EFFORTS } else { &["low", "medium", "high", "max"] };
    } else if fam == "opus" && v >= 405 {
        caps.efforts = &["low", "medium", "high"];
    }
    if (fam == "opus" || fam == "sonnet") && v >= 406 || fam == "fable" || fam == "mythos" {
        caps.search = "web_search_20260209";
    }
    caps.fallback = (fam == "opus" || fam == "fable" || fam == "mythos") && v >= 500 || fam == "sonnet" && v >= 505;
    caps
}

// The effort to send: the preset's, or the highest one below it the model takes ("" = none, left out)
pub fn claude_effort(caps: &Caps, effort: &str) -> &'static str {
    let Some(i) = EFFORTS.iter().position(|e| *e == effort) else { return "" };
    EFFORTS[..=i].iter().rev().find(|e| caps.efforts.contains(e)).copied().unwrap_or("")
}

// --- Gemini and OpenAI ---

// generationConfig.thinkingConfig for a Gemini model at an effort; "" = the model's default, no config.
// 3.x: thinkingLevel ("minimal" for flash-lite at low effort); 2.5: thinkingBudget (0 = off, -1 = dynamic)
pub fn gemini_thinking(model: &str, effort: &str) -> Option<Value> {
    if effort.is_empty() {
        return None;
    }
    let level = if effort == "low" || effort == "medium" { effort } else { "high" };
    let m = model.to_lowercase();
    let major: Option<u64> = m.strip_prefix("gemini-").and_then(|r| r[..r.bytes().take_while(u8::is_ascii_digit).count()].parse().ok());
    if major.is_some_and(|v| v >= 3) {
        return Some(json!({"thinkingLevel": if level == "low" && m.contains("flash-lite") { "minimal" } else { level }}));
    }
    if m.starts_with("gemini-2.5") {
        // 2.5 Pro can't turn thinking off
        return Some(json!({"thinkingBudget": if level != "low" { -1 } else if m.contains("pro") { 128 } else { 0 }}));
    }
    None
}

// reasoning_effort for an OpenAI reasoning model (o-series, gpt-5), None = left out. Chat Completions takes
// minimal / low / medium / high; the preset's xhigh and max become high, "" sends none.
pub fn openai_effort(model: &str, effort: &str) -> Option<&'static str> {
    let m = model.to_lowercase();
    let reasons = m.starts_with("gpt-5") || m.strip_prefix('o').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    if !reasons {
        return None;
    }
    match effort {
        "minimal" => Some("minimal"),
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" | "xhigh" | "max" => Some("high"),
        _ => None,
    }
}

// A local model at low effort thinks not at all (Qwen and other hybrid models); otherwise the model decides. Ollama's
// OpenAI API reads only reasoning_effort "none", llama.cpp's server the chat template's enable_thinking; each ignores
// the other's field.
pub fn local_thinking(body: &mut Value, effort: &str) {
    if effort == "low" {
        body["reasoning_effort"] = "none".into();
        body["chat_template_kwargs"] = json!({"enable_thinking": false});
    }
}

// --- Attachments ---

pub const TEXT_EXTS: &[&str] = &[
    "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "xml", "html", "htm", "css", "js", "mjs", "ts", "tsx", "jsx", "py", "rs", "ahk", "ah2", "c", "h",
    "cpp", "hpp", "cs", "java", "kt", "go", "rb", "php", "swift", "lua", "sh", "bash", "ps1", "psm1", "bat", "cmd", "sql", "yaml", "yml", "toml", "ini", "cfg",
    "conf", "log", "tex", "rst", "srt", "vtt",
];

// A file's kind and MIME type by its lowercase extension: image, pdf, text, audio, video; "other" for a type no model
// takes
pub fn file_type(path: &Path) -> (&'static str, String) {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => ("image", "image/jpeg".into()),
        "png" | "gif" | "webp" => ("image", format!("image/{ext}")),
        "pdf" => ("pdf", "application/pdf".into()),
        "mp3" | "wav" | "aac" | "ogg" | "flac" | "aiff" => ("audio", format!("audio/{ext}")),
        "mp4" | "mov" | "avi" | "webm" | "mpeg" | "mpg" | "wmv" => ("video", format!("video/{ext}")),
        "flv" => ("video", "video/x-flv".into()),
        "3gp" => ("video", "video/3gpp".into()),
        e if TEXT_EXTS.contains(&e) => ("text", "text/plain".into()),
        _ => ("other", String::new()),
    }
}

// Every extension a model may take, by kind: the ring's `types` (ext → kind) for the prompt bar's chips and picker
pub fn file_kinds() -> Value {
    let media = [
        "jpg", "jpeg", "png", "gif", "webp", "pdf", "mp3", "wav", "aac", "ogg", "flac", "aiff", "mp4", "mov", "avi", "webm", "mpeg", "mpg", "wmv", "flv", "3gp",
    ];
    let map: serde_json::Map<String, Value> =
        media.iter().chain(TEXT_EXTS).map(|e| (e.to_string(), file_type(Path::new(&format!("x.{e}"))).0.into())).collect();
    Value::Object(map)
}

// A text file: a BOM decides its encoding, else UTF-8
fn read_text(path: &Path, name: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
    if let Some(b) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(b).into_owned());
    }
    if let Some(b) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

// The files as content parts in the provider's own form, to go before the message: text files as text, the others as
// base64, or with placeholders ("__QS_FILE_<n>__", n = 1-based) the answer worker fills in on every request
pub fn attach_parts(provider: &str, files: &[impl AsRef<Path>], placeholders: bool) -> Result<Vec<Value>, String> {
    let named: Vec<(String, &Path)> =
        files.iter().map(|f| (f.as_ref().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), f.as_ref())).collect();
    attach_named(provider, &named, placeholders, 0)
}

// The same with each file's own name (a follow-up's copies are named "<n> <name>"); the placeholders go on from
// `first`, the files the conversation already has, so a follow-up's files never take an earlier turn's numbers
pub fn attach_named(provider: &str, files: &[(String, impl AsRef<Path>)], placeholders: bool, first: usize) -> Result<Vec<Value>, String> {
    let mut parts = Vec::new();
    for (i, (name, path)) in files.iter().enumerate() {
        let path = path.as_ref();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (kind, mime) = file_type(path);
        if kind == "text" && provider == "antigravity" {
            parts.push(json!({"type": "resource", "resource": {"uri": file_uri(name), "mimeType": mime, "text": read_text(path, name)?}}));
            continue;
        }
        if kind == "text" {
            let text = format!("<file name=\"{name}\">\n{}\n</file>", read_text(path, name)?);
            parts.push(if provider == "google" { json!({"text": text}) } else { json!({"type": "text", "text": text}) });
            continue;
        }
        // llama-server (and Ollama) take text and images only: a file part is "unsupported content[].type", audio
        // needs an audio model; a compatible provider's models may not read a file part either. Left out; the answer
        // says so (unread)
        if leaves_out(provider, kind) {
            continue;
        }
        let data = if placeholders {
            format!("__QS_FILE_{}__", first + i + 1)
        } else {
            let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
            settings::b64_encode(&bytes).ok_or_else(|| format!("{name} couldn't be read"))?
        };
        parts.push(file_part(provider, kind, &mime, &ext, name, &data));
    }
    Ok(parts)
}

// A file's address for the Antigravity CLI: its name only, never where it lies
fn file_uri(name: &str) -> String {
    format!("file:///{}", uri_encode(name))
}

// A file that isn't text as a content part in the provider's own form: its kind and MIME type (file_type), extension,
// name and base64 `data` (or a placeholder)
pub fn file_part(provider: &str, kind: &str, mime: &str, ext: &str, name: &str, data: &str) -> Value {
    match provider {
        "google" => json!({"inline_data": {"mime_type": mime, "data": data}}),
        // Content blocks of the Agent Client Protocol
        "antigravity" if kind == "image" => json!({"type": "image", "mimeType": mime, "data": data}),
        "antigravity" => json!({"type": "resource", "resource": {"uri": file_uri(name), "mimeType": mime, "blob": data}}),
        p if chat_completions(p) => match kind {
            "image" => json!({"type": "image_url", "image_url": {"url": format!("data:{mime};base64,{data}")}}),
            "audio" => json!({"type": "input_audio", "input_audio": {"data": data, "format": ext}}),
            _ => json!({"type": "file", "file": {"filename": name, "file_data": format!("data:{mime};base64,{data}")}}),
        },
        _ => {
            let source = json!({"type": "base64", "media_type": mime, "data": data});
            if kind == "image" {
                json!({"type": "image", "source": source})
            } else {
                json!({"type": "document", "source": source, "title": name})
            }
        }
    }
}

// A file of this kind doesn't go to this provider: text and images only, for the Antigravity CLI PDFs too
fn leaves_out(provider: &str, kind: &str) -> bool {
    match kind {
        "image" | "text" => false,
        "audio" | "video" => images_only(provider) || provider == "antigravity",
        _ => images_only(provider),
    }
}

// The names of the files attach_named leaves out for this provider (a local or compatible model's PDFs, audio, video; the
// Antigravity CLI's audio and video)
pub fn unread<'a>(provider: &str, files: &'a [(String, impl AsRef<Path>)]) -> Vec<&'a str> {
    files.iter().filter(|(_, p)| leaves_out(provider, file_type(p.as_ref()).0)).map(|(n, _)| n.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The rules the engine and the answers share
    #[test]
    fn shared_rules() {
        assert_eq!(gemini_thinking("gemini-3-pro", ""), None, "no effort is the model's default");
        assert_eq!(gemini_thinking("gemini-3-pro", "medium"), Some(json!({"thinkingLevel": "medium"})));
        assert_eq!((openai_effort("gpt-5", "max"), openai_effort("o3", "xhigh"), openai_effort("gpt-5", "")), (Some("high"), Some("high"), None));
        assert_eq!(openai_effort("gpt-4.1", "high"), None);
        assert_eq!(claude_effort(&claude_caps("claude-sonnet-4-6"), "xhigh"), "high");
        assert_eq!(claude_caps("claude-sonnet-4-20250514"), Caps { adaptive: false, efforts: &[], search: "web_search_20250305", fallback: false });
        assert_eq!((provider_name("google"), provider_of(&json!({"model": "x"})), provider_of(&json!({"provider": ""}))), ("Gemini", "anthropic", "anthropic"));
    }

    // N38: an unknown provider has no key, whatever its settings say
    #[test]
    fn only_known_providers() {
        let settings = json!({"providers": {"evil": {"keySource": "env", "env": "PATH"}, "openai": {"keySource": "none"}}});
        assert_eq!(provider_key(&settings, "evil"), (String::new(), "Unknown provider".into()));
        assert_eq!(provider_key(&settings, "openai"), (String::new(), "No API key set".into()));
        let settings = json!({"providers": {"google": {"keySource": "env", "env": "PATH"}}});
        assert_eq!(provider_key(&settings, "google").0, "", "a variable Settings doesn't list (no KEY / TOKEN / SECRET) isn't read");
        assert!(known("openai") && known("local") && known("builtin") && !known("typesafe") && !known(""));
        assert!(PROVIDERS.iter().filter(|p| !["local", "builtin"].contains(p)).all(|p| !is_local(p)), "the cloud providers: their files are asked about");
        assert!(is_local("local") && is_local("builtin"));
        // Built-in: no key needed, its address comes from the server Rondell starts
        let ep = endpoint(&json!({"providers": {"local": {"baseUrl": "http://127.0.0.1:1234/v1"}}}), "builtin");
        assert_eq!((ep.base.as_str(), ep.missing()), ("", None));
    }

    // The compatible providers: known, named, cloud (their files are asked about), each at its own https base
    #[test]
    fn compat_providers() {
        assert_eq!(COMPAT.len(), 12);
        for c in COMPAT {
            assert!(known(c.id) && chat_completions(c.id) && images_only(c.id) && !is_local(c.id), "{}", c.id);
            assert!(provider_name(c.id) == c.name && !c.name.is_empty() && c.base.starts_with("https://") && !c.base.ends_with('/'), "{}", c.id);
            let ep = endpoint(&json!({"providers": {c.id: {"keySource": "none", "baseUrl": "http://127.0.0.1:1/v1"}}}), c.id);
            assert_eq!((ep.base.as_str(), ep.missing()), (c.base, Some("No API key set")), "{}: its own base, never Settings'", c.id);
        }
        assert!(!chat_completions("anthropic") && !chat_completions("google") && !images_only("openai") && !known("evil"));
        assert_eq!(provider_name("zai"), "Z.ai");
        let web: Vec<&str> = PROVIDERS.iter().copied().chain(COMPAT.iter().map(|c| c.id)).filter(|p| web_search(p)).collect();
        assert_eq!(web, ["anthropic", "google", "antigravity"], "the rest answer without web search");
        // The Antigravity CLI: no key and none missing, but not on this PC; it reads no sound or video
        assert!(keyless("antigravity") && !is_local("antigravity") && !chat_completions("antigravity"));
        let ep = endpoint(&json!({"providers": {"antigravity": {"keySource": "paste", "key": "x"}}}), "antigravity");
        assert!(ep.key.is_empty() && ep.why.is_empty() && ep.missing().is_none());
        let files = ["a.pdf", "b.png", "c.mp3", "d.mp4"].map(|n| (n.to_string(), n));
        assert_eq!(unread("antigravity", &files), ["c.mp3", "d.mp4"]);
        let dir = std::env::temp_dir().join(format!("rondell-compat-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (png, pdf) = (dir.join("p.png"), dir.join("d.pdf"));
        std::fs::write(&png, b"\x89PNG").unwrap();
        let named = [("p.png".to_string(), png.clone()), ("d.pdf".to_string(), pdf.clone())];
        let parts = attach_named("mistral", &named[..], true, 0).unwrap();
        assert_eq!(parts, vec![json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,__QS_FILE_1__"}})], "the PDF is left out");
        assert_eq!(unread("mistral", &named[..]), ["d.pdf"]);
        assert!(unread("openai", &named[..]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A local server: Settings' address on this PC (else Ollama's), its key optional
    #[test]
    fn local_endpoints() {
        let ep = endpoint(&json!({"providers": {"local": {"keySource": "none", "baseUrl": "http://localhost:1234/v1/"}}}), "local");
        assert_eq!(ep, Endpoint { base: "http://127.0.0.1:1234/v1".into(), key: String::new(), why: String::new() });
        assert_eq!(ep.missing(), None, "no key needed");
        let ep = endpoint(&json!({"providers": {"local": {"keySource": "env", "env": "NOPE_NOT_SET_KEY", "baseUrl": "https://api.openai.com/v1"}}}), "local");
        assert_eq!((ep.base.as_str(), ep.missing()), (LOCAL_BASE, Some("NOPE_NOT_SET_KEY not set")), "only ever this PC; a key set up but missing is said");
        assert_eq!(endpoint(&json!({}), "local").base, LOCAL_BASE);
        let ep = endpoint(&json!({"providers": {"openai": {"keySource": "none"}}}), "openai");
        assert_eq!((ep.base.as_str(), ep.missing()), ("", Some("No API key set")));
        assert_eq!(not_running("http://127.0.0.1:11434/v1/chat/completions"), "Server isn't running at 127.0.0.1:11434");
        // Only the user's own programs; Ollama's port goes only to an Ollama install; nothing listening is the request's
        // own "isn't running"
        let installs = [r"C:\Users\Ö\AppData\Local\Programs\Ollama\ollama.exe".to_string(), r"C:\Program Files\Ollama\ollama.exe".into()];
        let at = |image: &str, ours: bool| Listener { image: Some(image.into()), ours };
        let ollama = at(r"c:\users\ö\appdata\local\programs\ollama\OLLAMA.EXE", true);
        assert_eq!(not_ours(OLLAMA_PORT, &[ollama, at(&installs[1], true)], &installs), None);
        assert_eq!(not_ours(OLLAMA_PORT, &[], &installs), None);
        let blocked = Some("Another program, not Ollama, listens at 127.0.0.1:11434".to_string());
        let ollama = || at(&installs[0], true);
        assert_eq!(not_ours(OLLAMA_PORT, &[ollama(), at(r"C:\x\python.exe", true)], &installs), blocked);
        assert_eq!(not_ours(OLLAMA_PORT, &[Listener { image: None, ours: true }], &installs), blocked, "a program that can't be asked isn't Ollama");
        assert_eq!(not_ours(OLLAMA_PORT, &[at(r"C:\x\ollama.exe", true)], &installs), blocked, "only an Ollama install's ollama.exe");
        let theirs = Some("A program run by another user listens at 127.0.0.1:11434".to_string());
        assert_eq!(not_ours(OLLAMA_PORT, &[at(&installs[1], false)], &installs), theirs, "not ours, even at Ollama's path");
        assert_eq!(not_ours(1234, &[at(r"C:\x\lms.exe", true)], &installs), None, "the user's own LM Studio");
        let theirs = Some("A program run by another user listens at 127.0.0.1:1234".to_string());
        assert_eq!(not_ours(1234, &[at(r"C:\x\lms.exe", true), at(r"C:\x\lms.exe", false)], &installs), theirs);
        assert_eq!(not_ours(1234, &[Listener { image: None, ours: false }], &installs), theirs, "one that can't be asked isn't ours");
        assert!(same_user(std::process::id()) && !same_user(4), "this test is the user's, System isn't");
        assert!(ollama_installs().iter().all(|p| p.ends_with(r"\ollama.exe")) && ollama_installs().len() >= 2);
        // The installer's own folder (/DIR=), as its uninstall key records it
        let custom = ollama_exes([PathBuf::from(r"D:\Apps\Local AI\")]);
        assert_eq!(custom, [r"D:\Apps\Local AI\ollama.exe"]);
        assert_eq!(not_ours(OLLAMA_PORT, &[at(r"d:\apps\local ai\ollama.exe", true)], &custom), None);
        let mut body = json!({});
        local_thinking(&mut body, "medium");
        assert_eq!(body, json!({}), "left to the model");
        local_thinking(&mut body, "low");
        assert_eq!(body, json!({"reasoning_effort": "none", "chat_template_kwargs": {"enable_thinking": false}}));
    }

    // An API call's keys (N84): a named key or a provider's own, each bound to its one host; one not set up is missing
    #[test]
    fn named_keys() {
        assert_eq!(
            (host_of("mistral"), host_of("anthropic"), host_of("local"), host_of("evil")),
            (Some("api.mistral.ai".into()), Some("api.anthropic.com".into()), None, None)
        );
        assert!(COMPAT.iter().all(|c| host_of(c.id).is_some()), "every compatible provider's base has a host");
        let s = json!({"apiKeys": [{"name": "github", "host": "api.github.com", "key": settings::protect(" t1 ").unwrap()}, {"name": "empty", "host": "a.com", "key": ""}],
            "providers": {"openai": {"keySource": "paste", "key": settings::protect("sk-o").unwrap()}, "google": {"keySource": "none"}, "local": {"keySource": "none"}}});
        assert_eq!(named_key(&s, "github"), Ok(("t1".into(), "api.github.com".into())));
        assert_eq!(named_key(&s, "openai"), Ok(("sk-o".into(), "api.openai.com".into())));
        for name in ["empty", "google", "local", "nope"] {
            assert_eq!(named_key(&s, name), Err(format!("API call: no key named {name}")));
        }
        let bad = json!({"apiKeys": [{"name": "x", "host": "x.com", "key": "not a blob"}]});
        assert_eq!((key_host(&bad, "x"), named_key(&bad, "x")), (Some("x.com".into()), Err("API call: no key named x".into())), "Try it reads no value");
    }

    // Which keys an API call's body may hold (tests/fixtures/api-call.json "bodyKeys", the page's agent.js too)
    #[test]
    fn body_keys() {
        let file: Value = serde_json::from_str(include_str!("../../tests/fixtures/api-call.json")).unwrap();
        for c in file["bodyKeys"]["cases"].as_array().unwrap() {
            let (name, url) = (c["name"].as_str().unwrap(), c["url"].as_str().unwrap());
            // the host, port aside ([::1] is ::1; split_url takes no IPv6 address)
            let at = url.split_once("://").unwrap().1.split('/').next().unwrap();
            let host = at.strip_prefix('[').map_or_else(|| at.split(':').next().unwrap(), |h| h.split(']').next().unwrap());
            assert_eq!(body_key_refused(name, host), c["refused"].as_bool().unwrap(), "{name} to {url}");
        }
    }
}
