// The turn's logic on recorded event streams (tests/fixtures/*.sse) for Claude, Gemini and OpenAI: the pushes they
// queue, request shapes per model, follow-ups and retries matched by nonce, the conversation, abandoned turns (the
// page's half: tests/stream.test.js and tests/panel.test.js). Then the request loop against a local server: streaming, Stop, retries.
use std::{
    cell::RefCell,
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{
    copy_attachments, disk, made, page_base, read_followup,
    request::{self, Cfg},
    save_files,
    turn::{abandon, literal_cites, Follow, Meta, Turn, STOPPED},
    worker, CancelToken, NewFile, STANDARD_SYSTEM,
};
use crate::core::{
    antigravity::tests::fake as fake_antigravity,
    engine::{
        generate::{self, Makes, Route},
        model::{Output, Reply},
        tests::fake_server,
        text::expand_vars,
    },
    provider,
};

thread_local! {
    static PUSHED: RefCell<Option<Vec<Value>>> = const { RefCell::new(None) };
    static URL: RefCell<Option<String>> = const { RefCell::new(None) };
    static FILES_URL: RefCell<Option<String>> = const { RefCell::new(None) };
}

// The Files API in tests: a local server
pub fn files_url() -> Option<String> {
    FILES_URL.with(|u| u.borrow().clone())
}

// worker::push in tests: kept here instead of going to the UI
pub fn pushed(op: &Value) -> bool {
    PUSHED.with(|p| p.borrow_mut().get_or_insert_with(Vec::new).push(op.clone()));
    true
}

fn take_pushed() -> Vec<Value> {
    PUSHED.with(|p| p.borrow_mut().take().unwrap_or_default())
}

// The request loop's endpoint in tests: a local server
pub fn url() -> Option<String> {
    URL.with(|u| u.borrow().clone())
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn cfg(provider: &str, model: &str) -> Cfg {
    Cfg {
        provider: provider.into(),
        provider_name: provider.into(),
        model: model.into(),
        effort: "high".into(),
        max_uses: 5.into(),
        fallback: true,
        web: provider != "openai",
        system: "SYS".into(),
        user_msg: "Q?".into(),
        ..Cfg::default()
    }
}

fn meta() -> Meta {
    Meta {
        question: "Q?".into(),
        label: "Quick Search · X".into(),
        created: "2026-10-12T10:00:00".into(),
        files: json!([]),
        file: "a.html".into(),
        ..Meta::default()
    }
}

fn job(provider: &str, model: &str, key: &str, edit: impl FnOnce(&mut Cfg)) -> Turn {
    let mut c = cfg(provider, model);
    edit(&mut c);
    Turn::start(c, meta(), key.into(), "n0".into())
}

// A provider without web search, web on: sent without it (never an error), a quiet note under the first answer, and
// the conversation keeps web off so follow-ups don't say it again
fn no_web(provider: &str, key: &str) {
    let mut t = job(provider, "m", key, |c| c.web = true);
    let b = t.body();
    assert!(t.precheck().is_none() && b.get("tools").is_none() && b.get("plugins").is_none() && b.get("web_search_options").is_none(), "{provider}: {b}");
    let page = t.page(1, "", false);
    assert!(page["quiet"] == json!(["Answered without web search"]) && page.get("notes").is_none(), "{provider}: {page}");
    let conv = t.conv();
    assert_eq!(conv["cfg"]["web"], false, "{provider}");
    let f = Follow { question: "And?", created: "2026-10-12T10:01:00", file: "a.html", nonce: "n1", retry: "", files: &[] };
    let mut t = Turn::follow(&conv, Some(page), &f, key.into(), String::new()).unwrap();
    assert!(t.page(1, "", false)["followups"][0].get("quiet").is_none(), "{provider}: a follow-up has no note");
}

// The worker hands over whatever arrived; the parser must cope with any split
fn feed(t: &mut Turn, bytes: &[u8], size: usize) {
    for chunk in bytes.chunks(size) {
        t.feed(chunk);
    }
}

fn texts(ops: &[Value]) -> String {
    ops.iter().filter(|o| o["op"] == "delta").filter_map(|o| o["t"].as_str()).collect()
}

fn header(t: &Turn, name: &str) -> Option<String> {
    t.headers().into_iter().find(|(n, _)| n == name).map(|(_, v)| v)
}

fn ids(v: &Value) -> String {
    v.as_array().unwrap().iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

// --- Claude: thinking, a web search, cited text, multi-byte text ---

#[test]
fn claude_stream() {
    for size in [7, 64, 100000] {
        let mut t = job("anthropic", "claude-sonnet-5-5", "KEY", |_| {});
        t.stream_begin(false);
        feed(&mut t, &fixture("claude.sse"), size);
        let ops = t.take();
        let text = texts(&ops);
        assert!(text.starts_with("Node.js 24 was released on **May 6, 2025**.") && text.contains("„Krypton“ 🐢"), "claude ({size}): text deltas in order");
        assert!(
            ops.iter().all(|o| o["cmd"] == "qs-stream" && o["file"] == "a.html" && o["nonce"] == "n0" && o["turn"] == 0),
            "claude: pushes carry file, nonce, turn"
        );
        assert!(
            ops.iter().any(|o| o["op"] == "status" && o["phase"] == "searching" && o["query"] == "node 24 release date"),
            "claude: search status with its query"
        );
        let src = ops.iter().rfind(|o| o["op"] == "sources").unwrap();
        assert!(src["sources"].as_array().unwrap().len() == 2 && ids(&src["queries"][0]["results"]) == "0,1", "claude: sources and the query's results");
        assert!(ops.iter().any(|o| o["op"] == "delta" && o.get("c").is_some_and(|c| ids(c) == "0")), "claude: the cited part ends with its source");
        assert!(t.shown() && t.stream_complete() && t.stream_error().is_empty(), "claude: shown, complete, no error");
        assert_eq!(t.stream_end(), "end_turn");
        let page = t.page(1000, "", false);
        assert!(
            page["parts"].as_array().unwrap().len() == 2
                && ids(&page["parts"][0]["c"]) == "0"
                && page["sources"][0]["url"].as_str().unwrap().contains("v24.0.0"),
            "claude: page parts and citations"
        );
        assert_eq!(
            (page["usage"]["input"].as_u64(), page["usage"]["output"].as_u64(), page["usage"]["searches"].as_u64()),
            (Some(2100), Some(120), Some(1)),
            "claude: usage from message_start + message_delta"
        );
        assert!(page["nonce"] == "n0" && page["followup"] == true, "claude: page keeps the nonce, can be followed up");
        let conv = t.conv();
        let blocks = &conv["messages"][1]["content"];
        assert!(
            blocks[0]["type"] == "thinking" && blocks[0]["signature"] == "EqQBCkgIARABGAIiQL",
            "claude: thinking block with its signature kept for the next turn"
        );
        assert!(
            blocks[1]["type"] == "server_tool_use" && blocks[1]["input"]["query"] == "node 24 release date" && blocks[1].get("_json").is_none(),
            "claude: tool input parsed from input_json_delta"
        );
        assert_eq!(blocks[3]["citations"].as_array().unwrap().len(), 1, "claude: citations_delta collected");
    }
}

// A recorded Claude Haiku answer in OpenUI with web search (Rich answers): its citations are tags inside escaped strings,
// which the API left as text. The page gets them as cited parts, the tags gone; the n-th tag number is the n-th result
#[test]
fn claude_openui_citations() {
    let mut t = job("anthropic", "claude-haiku-5-5", "KEY", |_| {});
    t.stream_begin(false);
    feed(&mut t, &fixture("claude-openui-cites.sse"), 4096);
    assert!(t.stream_complete() && t.stream_end() == "end_turn");
    let page = t.page(1000, "", false);
    let parts = page["parts"].as_array().unwrap();
    let text: String = parts.iter().filter_map(|p| p["t"].as_str()).collect();
    assert!(text.starts_with("root = Card(") && !text.contains("<cite") && !text.contains("</cite>"), "no tags left: {}", &text[..text.len().min(300)]);
    assert!(
        text.contains(r#"- **Python:** Python climbed back to 19.23% in the October 2026 TIOBE index, where it stays first.\n"#),
        "the cited text stays in its string"
    );
    let cited: Vec<&Value> = parts.iter().filter(|p| p["c"].as_array().is_some_and(|c| !c.is_empty())).collect();
    assert_eq!(cited.len(), 8, "every tag cites its piece");
    let url = |p: &Value| page["sources"][p["c"][0].as_u64().unwrap() as usize]["url"].as_str().unwrap().to_string();
    let python = cited.iter().find(|p| p["t"].as_str().unwrap().starts_with("Python climbed")).unwrap();
    assert!(url(python).contains("dpca.co.za") && url(python).contains("tiobe-index-for-october-2026"), "26-2 is the 27th result: {}", url(python));
    let go = cited.iter().find(|p| p["t"].as_str().unwrap().starts_with("Kubernetes")).unwrap();
    assert!(url(go).contains("levelupgo.dev"), "18-1: {}", url(go));
    assert!(!t.answer().contains("<cite") && t.answer().contains("Python climbed back"), "a later step and the titles read it without tags");
}

#[test]
fn claude_literal_cite_tags() {
    let p = |t: &str| {
        literal_cites(t).into_iter().map(|(t, d)| format!("{t}|{}", d.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(","))).collect::<Vec<_>>()
    };
    assert_eq!(p(r#"a <cite index=\"3-1\">b</cite> c"#), ["a |", "b|3", " c|"], "escaped, in a program's string");
    assert_eq!(p(r#"<cite index="5-12,9-3">b</cite>"#), ["b|5,9"], "plain quotes, two results");
    assert_eq!(p("no tags"), ["no tags|"]);
    assert_eq!(
        p(r#"x <cite index="a">y</cite> <cite index="2-1">open"#),
        [r#"x <cite index="a">y</cite> <cite index="2-1">open|"#],
        "a tag that doesn't parse or close stays as text"
    );
    assert_eq!(p(""), ["|"]);
}

// Request shapes per model: adaptive thinking and effort only where accepted, web search version, fallback
#[test]
fn claude_request_shapes() {
    let body = |model: &str, effort: &str| {
        let t = job("anthropic", model, "K", |c| c.effort = effort.into());
        (t.body(), t.headers())
    };
    let beta = |h: &[(String, String)]| h.iter().any(|(n, v)| n == "anthropic-beta" && v.contains("server-side-fallback"));
    let (b, h) = body("claude-sonnet-5-5", "high");
    assert!(b["stream"] == true && b["thinking"]["type"] == "adaptive" && b["output_config"]["effort"] == "high", "sonnet 5.5: streaming, adaptive, effort");
    assert!(b["tools"][0]["type"] == "web_search_20260209" && b["fallbacks"] == "default" && beta(&h), "sonnet 5.5: dynamic search, fallback");
    assert!(h.iter().any(|(n, v)| n == "x-api-key" && v == "K"), "the key goes in the provider's header");
    let (b, h) = body("claude-haiku-4-5", "high");
    assert!(
        b.get("thinking").is_none()
            && b.get("output_config").is_none()
            && b["tools"][0]["type"] == "web_search_20250305"
            && b.get("fallbacks").is_none()
            && !beta(&h),
        "haiku 4.5"
    );
    for m in ["claude-sonnet-4-5", "claude-opus-4-1", "claude-opus-4-20250514"] {
        let (b, _) = body(m, "high");
        assert!(b.get("thinking").is_none() && b.get("output_config").is_none(), "{m}: neither");
    }
    let (b, _) = body("claude-opus-4-5", "max");
    assert!(b.get("thinking").is_none() && b["output_config"]["effort"] == "high", "opus 4.5: effort capped at high, no adaptive thinking");
    let (b, _) = body("claude-haiku-5-5", "high");
    assert!(
        b["thinking"]["type"] == "adaptive"
            && b.get("output_config").is_some()
            && b["tools"][0]["type"] == "web_search_20250305"
            && b.get("fallbacks").is_none(),
        "haiku 5.5"
    );
    let (b, _) = body("claude-opus-4-6", "xhigh");
    assert!(
        b.get("thinking").is_some() && b["output_config"]["effort"] == "high" && b["tools"][0]["type"] == "web_search_20260209",
        "opus 4.6: xhigh clamps to high"
    );
    let (b, _) = body("claude-opus-4-7", "xhigh");
    assert!(b["output_config"]["effort"] == "xhigh" && b.get("fallbacks").is_none(), "opus 4.7: xhigh, no fallback");
    let (b, _) = body("claude-3-5-sonnet-latest", "high");
    assert!(b.get("thinking").is_none() && b.get("output_config").is_none() && b["tools"][0]["type"] == "web_search_20250305", "claude-3: neither");
    // The rest of the body
    assert!(b["max_tokens"] == 16000 && b["system"] == "SYS" && b["tools"][0]["max_uses"] == 5 && b["cache_control"]["type"] == "ephemeral");
    assert!(
        body("claude-opus-4-6", "").0.get("output_config").is_none() && body("claude-opus-4-6", "minimal").0.get("output_config").is_none(),
        "no effort: none sent"
    );
    let caps = provider::claude_caps("claude-fable-1");
    assert!(caps.search == "web_search_20260209" && !caps.fallback && !caps.adaptive);
    assert!(
        provider::claude_caps("claude-mythos-5").fallback
            && provider::claude_caps("claude-sonnet-5-5").fallback
            && !provider::claude_caps("claude-sonnet-5").fallback
    );
}

// pause_turn: the paused content goes back as the assistant turn; a dangling search and an unsigned thinking block
// don't go into the saved conversation
#[test]
fn claude_pause_turn() {
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |_| {});
    t.stream_begin(false);
    feed(&mut t, &fixture("claude-pause.sse"), 50);
    assert_eq!(t.stream_end(), "pause_turn");
    let b = t.body();
    assert!(
        b["messages"].as_array().unwrap().len() == 2 && b["messages"][1]["role"] == "assistant" && b["messages"][1]["content"].as_array().unwrap().len() == 3,
        "continuation sends the paused content"
    );
    t.page(10, "", false);
    let conv = t.conv();
    assert!(
        conv["messages"].as_array().unwrap().len() == 2
            && conv["messages"][1]["content"].as_array().unwrap().len() == 1
            && conv["messages"][1]["content"][0]["type"] == "text",
        "a paused turn is kept, without the dangling search and unsigned thinking"
    );
    assert_eq!(t.page(10, "", false)["followup"], true, "a paused answer can be followed up");
}

// A stream error: overloaded before any text is retryable (the worker retries without showing anything)
#[test]
fn claude_overloaded() {
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |_| {});
    t.stream_begin(false);
    feed(&mut t, &fixture("claude-overloaded.sse"), 1000);
    assert!(t.stream_error() == "Overloaded" && t.stream_retryable() && !t.shown(), "overloaded: retryable, nothing shown");
    assert!([529, 429, 503].iter().all(|s| crate::pure::retryable_status(*s)) && !crate::pure::retryable_status(400), "HTTP statuses worth retrying");
}

// A cut connection (no message_stop) isn't complete
#[test]
fn cut_stream() {
    let mut t = job("anthropic", "claude-sonnet-5-5", "K", |_| {});
    t.stream_begin(false);
    let all = fixture("claude.sse");
    let cut = String::from_utf8_lossy(&all).find("event: message_delta").unwrap();
    feed(&mut t, &all[..cut], 100);
    assert!(!t.stream_complete(), "cut stream: not complete");
}

// --- Gemini (alt=sse, CRLF): parts joined, thought signature kept, grounding at the end ---

#[test]
fn gemini_stream() {
    let mut t = job("google", "gemini-3-flash", "GK", |_| {});
    assert!(t.url().ends_with(":streamGenerateContent?alt=sse") && header(&t, "x-goog-api-key").as_deref() == Some("GK"), "gemini: streaming URL, key header");
    t.stream_begin(false);
    feed(&mut t, &fixture("gemini.sse"), 33);
    let ops = t.take();
    assert_eq!(texts(&ops), "The EUR to USD rate is about 1.1 (ECB). Rates move daily — check before you pay.", "gemini: text deltas");
    assert!(
        ops.iter().any(|o| o["op"] == "sources" && o["sources"].as_array().unwrap().len() == 2 && o["sources"][0]["host"] == "ecb.europa.eu"),
        "gemini: sources pushed when grounding arrives"
    );
    assert!(t.stream_complete() && t.stream_end() == "end_turn", "gemini: complete, end_turn");
    let page = t.page(10, "", false);
    assert!(
        page["parts"][0]["t"] == "The EUR to USD rate is about 1.1 (ECB)." && ids(&page["parts"][0]["c"]) == "0,1",
        "gemini: grounding supports become citations"
    );
    assert!(page["usage"]["input"] == 109 && page["usage"]["output"] == 64, "gemini: usage from the last chunk only (not summed)");
    let reply = &t.conv()["messages"][1];
    assert!(
        reply["role"] == "model" && reply["parts"][0]["thoughtSignature"] == "sigA" && reply["parts"][0]["text"] == "The EUR to USD rate is about 1.1 (ECB).",
        "gemini: the signature stays on its text"
    );
}

// A blocked prompt's stream holds only promptFeedback: complete, a refusal (not a cut connection to retry)
#[test]
fn gemini_blocked_prompt() {
    let mut t = job("google", "gemini-3-flash", "GK", |_| {});
    t.stream_begin(false);
    let sse = format!("data: {}\r\n\r\n", json!({"promptFeedback": {"blockReason": "PROHIBITED_CONTENT"}, "modelVersion": "gemini-3-flash"}));
    feed(&mut t, sse.as_bytes(), 40);
    assert!(t.stream_complete() && t.stream_end() == "refusal", "gemini: blocked is complete, a refusal");
}

// An image model: inline image parts go to the page where they came (pushed as "media"), and back with the conversation
#[test]
fn gemini_images() {
    let ev = |parts: Value, finish: &str| {
        let mut c = json!({"content": {"parts": parts, "role": "model"}});
        if !finish.is_empty() {
            c["finishReason"] = finish.into();
            // One support over all the text: the image cuts its part, the citation stays on the second half
            c["groundingMetadata"] = json!({"webSearchQueries": ["cats"], "groundingChunks": [{"web": {"uri": "https://x.example/r", "title": "cats.example"}}],
                                            "groundingSupports": [{"segment": {"endIndex": 25}, "groundingChunkIndices": [0]}]});
        }
        format!("data: {}\r\n\r\n", json!({"candidates": [c], "modelVersion": "gemini-3-pro-image"}))
    };
    let sse = ev(json!([{"text": "A cat", "thought": true}, {"inlineData": {"mimeType": "image/png", "data": "THOUGHT"}, "thought": true}]), "")
        + &ev(json!([{"text": "Here it is:"}]), "")
        + &ev(json!([{"inlineData": {"mimeType": "image/png", "data": "iVBORw0K"}, "thoughtSignature": "sigI"}]), "")
        + &ev(json!([{"text": " Want another?"}]), "STOP");
    let mut t = job("google", "gemini-3-pro-image", "K", |_| {});
    t.stream_begin(false);
    feed(&mut t, sse.as_bytes(), 40);
    let ops = t.take();
    let kinds: Vec<&str> = ops.iter().filter(|o| o["op"] == "delta" || o["op"] == "media").map(|o| o["op"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["delta", "media", "delta"], "gemini image: text, the image, text, in order");
    let media = ops.iter().find(|o| o["op"] == "media").unwrap();
    assert_eq!(media["m"], json!({"mime": "image/png", "data": "iVBORw0K"}), "gemini image: pushed with its type; a thought image isn't");
    assert!(t.shown() && t.stream_end() == "end_turn");
    let page = t.page(10, "", false);
    let parts: Vec<(String, Value)> = page["parts"].as_array().unwrap().iter().map(|p| (str_of(&p["t"]), p.get("m").cloned().unwrap_or(Value::Null))).collect();
    assert_eq!(parts.len(), 3, "gemini image: three parts: {parts:?}");
    assert!(
        parts[0].0 == "Here it is:" && parts[1].1["data"] == "iVBORw0K" && parts[2].0 == " Want another?",
        "gemini image: in the page between its text: {parts:?}"
    );
    assert!(ids(&page["parts"][0]["c"]).is_empty() && ids(&page["parts"][2]["c"]) == "0", "gemini image: the citation stays at the end of the cited text");
    let reply = &t.conv()["messages"][1];
    assert!(
        reply["parts"].as_array().unwrap().iter().any(|p| p["inlineData"]["data"] == "iVBORw0K" && p["thoughtSignature"] == "sigI"),
        "gemini image: kept in the conversation with its signature"
    );
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

#[test]
fn gemini_errors_and_thinking() {
    let c = cfg("google", "gemini-3-flash");
    let quota = json!({"error": {"message": "Resource has been exhausted (e.g. check quota).", "details": [{"quotaMetric": "generativelanguage.googleapis.com/generate_content_free_tier_requests"}]}});
    assert_eq!(
        request::api_error(&c, &quota.to_string(), 429),
        "Resource has been exhausted (e.g. check quota).",
        "a plain 429 (even on the free tier) is the provider's message"
    );
    let grounding = json!({"error": {"message": "Grounding with Google Search is not available on the free tier"}});
    assert!(request::api_error(&c, &grounding.to_string(), 429).contains("paid key"), "gemini 429 about grounding: needs a paid key");
    assert_eq!(
        request::api_error(&Cfg { web: false, ..c.clone() }, &grounding.to_string(), 429),
        "Grounding with Google Search is not available on the free tier"
    );
    assert_eq!(request::api_error(&c, "[{\"error\":{\"message\":\"listed\"}}]", 400), "listed");
    assert_eq!(request::api_error(&c, "<html>", 502), "HTTP 502");
    assert_eq!(provider::gemini_thinking("gemini-3-flash-lite", "low"), Some(json!({"thinkingLevel": "minimal"})));
    assert_eq!(provider::gemini_thinking("gemini-3-pro", "max"), Some(json!({"thinkingLevel": "high"})));
    assert_eq!(provider::gemini_thinking("gemini-2.5-pro", "low"), Some(json!({"thinkingBudget": 128})));
    assert_eq!(provider::gemini_thinking("gemini-2.5-flash", "medium"), Some(json!({"thinkingBudget": -1})));
    assert_eq!(provider::gemini_thinking("gemini-2.0-flash", "low"), None);
    assert!(job("google", "gemini-3-flash", "K", |c| c.effort = String::new()).body().get("generationConfig").is_none(), "no effort is the model's default");
    assert!(request::url(&cfg("google", "a b/c")).contains("/models/a%20b%2Fc:streamGenerateContent"), "the model id is URL-encoded");
}

// --- OpenAI: chat chunks, usage chunk, [DONE] ---

#[test]
fn openai_stream() {
    let mut t = job("openai", "gpt-5-mini", "OK", |_| {});
    let b = t.body();
    assert!(
        b["stream"] == true && b["stream_options"]["include_usage"] == true && header(&t, "Authorization").as_deref() == Some("Bearer OK"),
        "openai: streaming body, bearer key"
    );
    t.stream_begin(false);
    feed(&mut t, &fixture("openai.sse"), 20);
    assert_eq!(texts(&t.take()), "OpenAI says hi. ✓", "openai: text deltas");
    assert!(t.stream_complete() && t.stream_end() == "end_turn", "openai: complete");
    let page = t.page(10, "", false);
    assert!(
        page["parts"][0]["t"] == "OpenAI says hi. ✓" && page["usage"]["input"] == 10 && page["usage"]["output"] == 5 && page["model"] == "gpt-5-mini",
        "openai: page"
    );
    assert_eq!(t.answer(), "OpenAI says hi. ✓", "what the steps after a chat panel Ask AI get");
}

// A local server: OpenAI's stream at its own address, no key needed, thinking shown as such and off at low effort
#[test]
fn local_stream() {
    let mut t = job("local", "qwen3.5:0.8b", "", |c| {
        c.web = false;
        c.effort = "low".into();
        c.base = "http://127.0.0.1:11434/v1".into();
    });
    assert_eq!(t.precheck(), None, "no key needed");
    assert_eq!((t.url().as_str(), header(&t, "Authorization")), ("http://127.0.0.1:11434/v1/chat/completions", None));
    let b = t.body();
    assert_eq!(
        (b["reasoning_effort"].as_str(), b["chat_template_kwargs"]["enable_thinking"].as_bool(), b["stream"].as_bool()),
        (Some("none"), Some(false), Some(true))
    );
    t.stream_begin(false);
    feed(&mut t, b"data: {\"choices\":[{\"delta\":{\"reasoning\":\"Hm\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n", 9);
    let ops = t.take();
    assert!(ops.iter().any(|o| o["op"] == "status" && o["phase"] == "thinking"), "the reasoning shows as thinking");
    assert_eq!(texts(&ops), "Hi", "the reasoning isn't the answer");
    assert!(t.stream_complete() && t.stream_end() == "end_turn");
    assert!(t.conv()["cfg"].get("base").is_none(), "the address is found again for each turn");
    no_web("local", "");
    let t = job("local", "m", "", |c| {
        c.web = false;
        c.key_error = "LOCAL_KEY not set".into();
    });
    assert_eq!(t.precheck().as_deref(), Some("LOCAL_KEY not set"), "a key set up but missing is said");
}

#[test]
fn request_loop_local_server_down() {
    // A connected socket's own port: nothing listens there, and while it's held no parallel test's server can get it
    // (a port freed again could, and that server's connection was retried)
    let down = TcpListener::bind("127.0.0.1:0").unwrap();
    let held = std::net::TcpStream::connect(down.local_addr().unwrap()).unwrap();
    let port = held.local_addr().unwrap().port();
    let mut t = job("local", "m", "", |c| c.web = false);
    let start = Instant::now();
    let url = format!("http://127.0.0.1:{port}/v1/chat/completions");
    assert_eq!(run_requests(&mut t, &url, &CancelToken::new()), (format!("Server isn't running at 127.0.0.1:{port}."), true));
    assert!(start.elapsed() < Duration::from_secs(5), "said at once, no tries in between: {:?}", start.elapsed());
}

// OpenAI only gets the efforts it takes
#[test]
fn openai_effort() {
    let effort = |model: &str, e: &str| job("openai", model, "K", |c| c.effort = e.into()).body()["reasoning_effort"].clone();
    assert_eq!(effort("gpt-5-mini", "medium"), "medium");
    assert_eq!(effort("gpt-5", "xhigh"), "high");
    assert_eq!(effort("o3", "max"), "high");
    assert!(effort("gpt-5", "").is_null() && effort("gpt-4.1", "high").is_null(), "no effort, or a model without reasoning: none sent");
    no_web("openai", "K");
    let t = job("anthropic", "x", "", |c| c.key_error = "ANTHROPIC_API_KEY not set".into());
    assert_eq!(t.precheck().as_deref(), Some("ANTHROPIC_API_KEY not set"));
    assert_eq!(job("anthropic", "x", "", |_| {}).precheck().as_deref(), Some("No API key set"));
    assert_eq!(job("evil", "x", "K", |_| {}).precheck().as_deref(), Some("Unknown provider"), "N38: never sent anywhere");
}

// A compatible provider: its own base, a bearer key, only the fields it takes; a gateway's comment lines are no events
#[test]
fn compat_stream() {
    let base = |p: &str| provider::compat(p).unwrap().base.to_string();
    let mut t = job("vercel", "anthropic/claude-sonnet-5.5", "K", |c| {
        c.web = false;
        c.base = base("vercel");
    });
    assert_eq!(
        (t.precheck(), t.url().as_str(), header(&t, "Authorization").as_deref()),
        (None, "https://ai-gateway.vercel.sh/v1/chat/completions", Some("Bearer K"))
    );
    assert_eq!(t.body()["stream_options"], json!({"include_usage": true}));
    t.stream_begin(false);
    let sse = ": PROCESSING\n\n: PROCESSING\n\ndata: {\"model\":\"anthropic/claude-sonnet-5.5\",\"choices\":[{\"delta\":{\"reasoning\":\"Hm\"}}]}\n\n\
               data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":1}}\n\ndata: [DONE]\n\n";
    feed(&mut t, sse.as_bytes(), 7);
    assert_eq!(texts(&t.take()), "Hi", "the comment lines and the reasoning aren't the answer");
    assert!(t.stream_complete() && t.stream_end() == "end_turn");
    assert!(t.page(1, "", false)["usage"]["output"] == 1);
    let t = job("mistral", "mistral-large-latest", "K", |c| {
        c.web = false;
        c.base = base("mistral");
    });
    let b = t.body();
    assert!(
        b.get("stream_options").is_none() && b.get("reasoning_effort").is_none() && b.get("reasoning_split").is_none() && b["stream"] == true,
        "mistral: only what it takes: {b}"
    );
    let t = job("minimax", "MiniMax-M2", "K", |c| c.web = false);
    assert!(t.body()["reasoning_split"] == true && t.body().get("stream_options").is_none());
    no_web("groq", "K");
    // No compatible provider's body has a search tool (T25)
    for c in provider::COMPAT {
        let b = job(c.id, "x", "K", |_| {}).body();
        assert!(b.get("tools").is_none() && b.get("plugins").is_none() && b.get("web_search_options").is_none(), "{}: {b}", c.id);
    }
    let t = job("deepseek", "deepseek-chat", "", |c| {
        c.web = false;
        c.key_error = "No API key set".into();
    });
    assert_eq!(t.precheck().as_deref(), Some("No API key set"), "a cloud provider needs its key");
}

// --- Follow-ups match by nonce; the page as it is now is the base ---

#[test]
fn follow_ups_and_retries() {
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |_| {});
    t.add(&json!({"content": [{"type": "text", "text": "A1"}], "stop_reason": "end_turn", "usage": {}, "model": "claude-haiku-5-5"}));
    let first = t.page(10, "", false);
    let conv = t.conv();
    // The page meanwhile shows a failed follow-up (never in the conversation) and a dead pending one
    let mut now = first.clone();
    now["followups"] = json!([
        {"nonce": "f1", "question": "Failed?", "error": "HTTP 500", "parts": [], "sources": [], "usage": {"usd": 0}},
        {"nonce": "dead", "question": "Dead?", "pending": true},
    ]);
    let ask = |question, nonce, retry| Follow { question, created: "2026-10-12T10:05:00", file: "a.html", nonce, retry, files: &[] };
    let mut t = Turn::follow(&conv, Some(now.clone()), &ask("Next?", "f2", ""), "K2".into(), String::new()).unwrap();
    let pend = t.pending();
    assert!(
        pend["followups"].as_array().unwrap().len() == 2
            && pend["followups"][0]["nonce"] == "f1"
            && pend["followups"][1]["pending"] == true
            && pend["followups"][1]["nonce"] == "f2",
        "follow-up goes after the page's turns; a dead pending turn is dropped"
    );
    assert!(t.turn_index() == 2 && header(&t, "x-api-key").as_deref() == Some("K2"), "turn index and key");
    t.stream_begin(false);
    t.feed(b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-haiku-5-5\",\"usage\":{\"input_tokens\":5}}}\n\n");
    t.feed(b"event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"A2\"}}\n\n");
    assert!(t.take().iter().any(|o| o["op"] == "delta" && o["nonce"] == "f2" && o["turn"] == 2 && o["t"] == "A2"), "follow-up pushes carry its nonce");
    // Retry of the failed follow-up replaces it
    let t = Turn::follow(&conv, Some(now.clone()), &ask("Failed?", "f3", "f1"), "K".into(), String::new()).unwrap();
    assert_eq!(
        t.pending()["followups"].as_array().unwrap().iter().map(|f| f["nonce"].as_str().unwrap()).collect::<Vec<_>>(),
        ["f3"],
        "retry replaces the failed turn"
    );
    // Retry of a failed first answer asks the first question again
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |c| c.user_msg = "Selected text: x\n\nQ?".into());
    t.page(10, "HTTP 529", true);
    let failed = t.conv();
    assert!(failed["cfg"]["userMsg"].as_str().unwrap().starts_with("Selected text"), "a failed first answer keeps its message for Retry");
    let t = Turn::follow(&failed, Some(failed["page"].clone()), &ask("Q?", "r1", "n0"), "K".into(), String::new()).unwrap();
    let b = t.body();
    assert!(
        b["messages"].as_array().unwrap().len() == 1 && b["messages"][0]["content"].as_str().unwrap().starts_with("Selected text"),
        "retrying the first answer sends its message"
    );
    assert!(t.pending()["kind"] == "pending" && t.pending()["nonce"] == "r1", "the first answer is pending again, with the new nonce");
    // A page that can't be read: the conversation's page
    assert!(Turn::follow(&failed, None, &ask("Q?", "r2", ""), "K".into(), String::new()).is_ok());
    assert!(Turn::follow(&json!({"cfg": {}}), None, &ask("Q?", "r2", ""), "K".into(), String::new()).is_err());
}

// tests/panel.test.js: a first question, then a follow-up on the saved conversation, for each provider
#[test]
fn follow_ups_per_provider() {
    let resp = |p: &str| match p {
        "google" => {
            json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Gemini says hi.", "thoughtSignature": "sig1"}]}, "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5}})
        }
        "openai" => {
            json!({"choices": [{"message": {"content": "OpenAI says hi."}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 10, "completion_tokens": 5}, "model": "gpt-5-mini"})
        }
        _ => {
            json!({"content": [{"type": "text", "text": "Claude says hi."}], "stop_reason": "end_turn", "usage": {"input_tokens": 10, "output_tokens": 5}, "model": "claude-haiku-5-5"})
        }
    };
    let mut convs = json!({});
    for (provider, model) in [("anthropic", "claude-haiku-5-5"), ("google", "gemini-3-flash"), ("openai", "gpt-5-mini")] {
        let mut t = job(provider, model, "k", |c| {
            c.effort = "medium".into();
            c.fallback = false;
            c.user_msg = "First?".into();
        });
        assert!(t.precheck().is_none(), "{provider}: precheck passes");
        t.add(&resp(provider));
        assert_eq!(t.page(1200, "", false)["followup"], true, "{provider}: the answer can be followed up");
        let conv = t.conv();
        assert!(!conv.to_string().contains("\"key\"") && !conv.to_string().contains("\"k\""), "{provider}: no API key in the conversation");
        convs[provider] = conv.clone();

        let f = Follow { question: "And then?", created: "2026-10-12T10:01:00", file: "a.html", nonce: "", retry: "", files: &[] };
        let mut t = Turn::follow(&conv, None, &f, "k2".into(), String::new()).unwrap();
        assert!(t.precheck().is_none() && t.nonce.len() == 16, "{provider}: follow-up precheck passes, gets a nonce");
        let b = t.body();
        let roles = |m: &Value| m.as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>().join(",");
        match provider {
            "google" => {
                assert_eq!(roles(&b["contents"]), "user,model,user", "gemini: roles user/model/user");
                assert!(b["contents"][0]["parts"][0]["text"] == "First?" && b["contents"][2]["parts"][0]["text"] == "And then?", "gemini: questions in order");
                assert_eq!(b["contents"][1]["parts"][0]["thoughtSignature"], "sig1", "gemini: the answer goes back with its thought signature");
                assert!(
                    b["system_instruction"]["parts"][0]["text"] == "SYS" && b["tools"][0].get("google_search").is_some(),
                    "gemini: system prompt and grounding kept"
                );
                assert_eq!(header(&t, "x-goog-api-key").as_deref(), Some("k2"), "follow-up uses its own key");
            }
            "openai" => {
                assert_eq!(roles(&b["messages"]), "system,user,assistant,user");
                assert!(
                    b["messages"][2]["content"] == "OpenAI says hi." && b["messages"][3]["content"] == "And then?",
                    "openai: earlier answer and new question"
                );
                assert_eq!(b["reasoning_effort"], "medium", "openai: effort kept");
            }
            _ => {
                assert_eq!(roles(&b["messages"]), "user,assistant,user");
                assert!(b["messages"][1]["content"][0]["text"] == "Claude says hi." && b.get("cache_control").is_some(), "claude: earlier answer, cached");
            }
        }
        t.add(&resp(provider));
        let after = t.page(900, "", false);
        assert!(
            after["followups"].as_array().unwrap().len() == 1 && after["followups"][0]["question"] == "And then?",
            "{provider}: the follow-up is added to the page"
        );
        assert_eq!(t.conv()["messages"].as_array().unwrap().len(), 4, "{provider}: the conversation grows by two messages");
    }
    assert!(
        convs["google"]["messages"][1]["role"] == "model" && convs["openai"]["messages"][1]["role"] == "assistant",
        "answers saved in each provider's format"
    );

    // A refused answer can't be followed up
    let mut t = job("google", "gemini-3-flash", "k", |_| {});
    t.add(&json!({"candidates": [{"finishReason": "SAFETY"}]}));
    let p = t.page(10, "", false);
    assert!(p["followup"] == false && p["stop"] == "refusal" && p["stopDetails"]["category"] == "safety", "a refused answer has no follow-up");

    // Files go before the question, in the provider's format
    let t = job("google", "gemini-3-flash", "k", |c| c.parts = vec![json!({"inline_data": {"mime_type": "image/png", "data": "__QS_FILE_1__"}})]);
    let b = t.body();
    assert!(b["contents"][0]["parts"].as_array().unwrap().len() == 2 && b["contents"][0]["parts"][0].get("inline_data").is_some(), "gemini: file part first");
}

// --- Attachments ---

#[test]
fn attachments() {
    let dir = std::env::temp_dir().join(format!("rondell-attach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (txt, png, pdf, wav) = (dir.join("notes.md"), dir.join("shot.png"), dir.join("doc.pdf"), dir.join("voice.WAV"));
    std::fs::write(&txt, "\u{feff}# Hi").unwrap();
    let files = [&txt, &png, &pdf, &wav];
    let claude = provider::attach_parts("anthropic", &files, true).unwrap();
    assert_eq!(claude[0], json!({"type": "text", "text": "<file name=\"notes.md\">\n# Hi\n</file>"}));
    assert_eq!(claude[1], json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "__QS_FILE_2__"}}));
    assert_eq!(claude[2]["title"], "doc.pdf");
    let gemini = provider::attach_parts("google", &files, true).unwrap();
    assert!(gemini[0]["text"].is_string() && gemini[3]["inline_data"]["mime_type"] == "audio/wav");
    let openai = provider::attach_parts("openai", &files, true).unwrap();
    assert_eq!(openai[1]["image_url"]["url"], "data:image/png;base64,__QS_FILE_2__");
    assert_eq!(openai[2]["file"]["file_data"], "data:application/pdf;base64,__QS_FILE_3__");
    assert_eq!(openai[3], json!({"type": "input_audio", "input_audio": {"data": "__QS_FILE_4__", "format": "wav"}}));
    assert!(provider::attach_parts("anthropic", &[dir.join("gone.txt")], true).is_err(), "a text file that can't be read fails the search");
    // A local model gets text and images only (llama-server refuses a file part, and audio without an audio model):
    // the rest is left out and the answer says so
    let local = provider::attach_parts("builtin", &files, true).unwrap();
    assert!(local.len() == 2 && local[1]["image_url"]["url"] == "data:image/png;base64,__QS_FILE_2__", "builtin: the text and the image: {local:?}");
    let named: Vec<(String, PathBuf)> = files.iter().map(|f| (request::file_name(f), f.to_path_buf())).collect();
    let mut t = job("builtin", "qwen3.5-2b", "", |c| c.provider_name = "Built-in model".into());
    t.note_unread(&named);
    assert_eq!(
        t.page(1, "", false)["notes"],
        json!(["doc.pdf wasn't sent: Built-in model reads only images and text.", "voice.WAV wasn't sent: Built-in model reads only images and text."])
    );
    assert!(provider::unread("openai", &named).is_empty(), "the cloud models get them all");
    // The answer keeps its own copies; one that can't be made fails the search instead of keeping a %TEMP% path
    let page = dir.join("p.html");
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |c| c.files = vec![png.to_string_lossy().into_owned()]);
    assert!(copy_attachments(&mut t, &page).is_err_and(|e| e.starts_with("couldn't keep a copy of shot.png (") && e.ends_with("(os error 2))")));
    assert!(t.cfg.files[0].ends_with("shot.png") && !dir.join("p.files").exists(), "nothing half-copied stays");
    std::fs::write(&png, "PNG").unwrap();
    assert_eq!(copy_attachments(&mut t, &page), Ok(()));
    assert_eq!(PathBuf::from(&t.cfg.files[0]), dir.join("p.files").join("1 shot.png"));
    std::fs::remove_dir_all(&dir).unwrap();
}

// The page's followup: message, read on a worker (UiEvent::FollowUp carries it as it came): its files moved out of it,
// at most 20, a nonce the page may not pick dropped
#[test]
fn a_followup_message() {
    let files: Vec<Value> = (0..25).map(|i| json!({"name": format!("{i}.png"), "data": "QUFB"})).collect();
    let raw = json!({"file": "p.html", "text": "And these?", "nonce": "f1", "retry": "../x", "files": files}).to_string();
    let a = read_followup(&raw).expect("one");
    assert_eq!((a.name.as_str(), a.question.as_str(), a.nonce.as_str(), a.retry.as_str(), a.files.len()), ("p.html", "And these?", "f1", "", 20));
    assert!(matches!(&a.files[0], NewFile::Data { name, data } if name == "0.png" && data == "QUFB"));
    assert!(read_followup(r#"{"file": "p.html"}"#).is_none() && read_followup("not json").is_none());
    let a = read_followup(r#"{"file": "p.html", "text": "", "files": [{"name": "a.png"}, {"name": "b.png", "data": "QQ=="}]}"#).unwrap();
    assert_eq!(a.files.len(), 1, "a file without its data is left out");
}

// A follow-up's own files: saved next to the page and numbered on from the first answer's (the numbering trap: both
// would be __QS_FILE_1__), the earlier files kept and sent again; a Retry asks with the files of the turn it replaces
#[test]
fn follow_up_files() {
    let dir = std::env::temp_dir().join(format!("rondell-follow-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = dir.join("first.png");
    std::fs::write(&first, "AAA").unwrap();
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |c| {
        c.parts = provider::attach_parts("anthropic", &[&first], true).unwrap();
        c.files = vec![first.to_string_lossy().into_owned()];
    });
    t.add(&json!({"content": [{"type": "text", "text": "A picture of A."}], "stop_reason": "end_turn", "usage": {}}));
    t.page(10, "", false);
    let conv = t.conv();

    // The page's file (base64) and a path (the prompt bar's) are written as "<n> <name>" after the conversation's one
    let notes = dir.join("notes.md");
    std::fs::write(&notes, "# N").unwrap();
    let files = [NewFile::Data { name: "shot.png".into(), data: disk::base64(b"BBB") }, NewFile::Path(notes.clone())];
    let saved = save_files(&dir.join("p.files"), 1, &files).unwrap();
    assert_eq!(saved, [("shot.png".to_string(), dir.join("p.files").join("2 shot.png")), ("notes.md".to_string(), dir.join("p.files").join("3 notes.md"))]);
    assert_eq!(std::fs::read(&saved[0].1).unwrap(), b"BBB");
    let bad = [NewFile::Data { name: "x.png".into(), data: "BBB".into() }, NewFile::Data { name: "y.png".into(), data: "not base64!".into() }];
    assert!(save_files(&dir.join("q.files"), 0, &bad).is_err() && !dir.join("q.files").join("1 x.png").exists(), "a failure takes the files written before it");

    let ask = |question, nonce, retry, files| Follow { question, created: "2026-10-16T10:00:00", file: "p.html", nonce, retry, files };
    let mut t = Turn::follow(&conv, None, &ask("And these?", "f1", "", &saved), "K".into(), String::new()).unwrap();
    assert_eq!(t.cfg.files.len(), 3, "the first answer's file stays, the new ones follow it");
    let b = t.body();
    assert_eq!(b["messages"][0]["content"][0]["source"]["data"], "__QS_FILE_1__", "the first question keeps its file");
    let asked = &b["messages"][2]["content"];
    assert!(
        asked[0]["source"]["data"] == "__QS_FILE_2__" && asked[1]["text"] == "<file name=\"notes.md\">\n# N\n</file>" && asked[2]["text"] == "And these?",
        "the follow-up's files, numbered on, with their own names: {asked}"
    );
    let body = b.to_string();
    assert!(body.contains("__QS_FILE_1__") && body.contains("__QS_FILE_2__"));
    let filled = worker::fill_files(body, &t.cfg.files, &mut HashMap::new()).unwrap();
    assert!(filled.contains(&disk::base64(b"AAA")) && filled.contains(&disk::base64(b"BBB")) && !filled.contains("__QS_FILE_"), "every request fills both");
    let pending = &t.pending()["followups"][0];
    assert!(pending["files"] == json!(["shot.png", "notes.md"]) && pending["fileNums"] == json!([2, 3]), "the bubble's files, and their numbers for a Retry");

    // The turn fails; its Retry asks with the same files
    let failed_page = t.page(10, "HTTP 500", true);
    let conv2 = t.conv();
    assert_eq!(conv2["cfg"]["files"].as_array().unwrap().len(), 3);
    let t = Turn::follow(&conv2, Some(failed_page.clone()), &ask("And these?", "f2", "f1", &[]), "K".into(), String::new()).unwrap();
    let asked = &t.body()["messages"][2]["content"];
    assert!(asked[0]["source"]["data"] == "__QS_FILE_2__" && asked[2]["text"] == "And these?", "Retry sends the replaced turn's files: {asked}");
    assert_eq!(t.pending()["followups"][0]["files"], json!(["shot.png", "notes.md"]));
    // A later question without files keeps the conversation's files and adds none
    let t = Turn::follow(&conv2, Some(failed_page.clone()), &ask("Anything else?", "f3", "", &[]), "K".into(), String::new()).unwrap();
    assert!(t.cfg.files.len() == 3 && t.body()["messages"][2]["content"] == "Anything else?" && t.pending()["followups"][1].get("files").is_none());
    // A Retry whose file is gone: the page names it, the log only its number
    std::fs::remove_file(&saved[1].1).unwrap();
    let r = Turn::follow(&conv2, Some(failed_page), &ask("And these?", "f4", "f1", &[]), "K".into(), String::new()).err().expect("can't be read");
    assert!(r.page.starts_with("notes.md: ") && r.log.starts_with("attachment 3: ") && !r.log.contains("notes"), "{r:?}");
    let bad = [NewFile::Path(dir.join("gone.txt"))];
    let r = save_files(&dir.join("q.files"), 3, &bad).expect_err("can't be copied");
    assert!(r.log.starts_with("attachment 4: ") && !r.log.contains("gone") && !r.page.contains("gone"), "{r:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

// Claude's code execution made files: fetched with the Files API after the stream (the key and version, no beta
// header) and shown where the code ran; one the API won't give, or too large, is a note under the answer
#[test]
fn code_execution_files() {
    let outputs: Vec<Value> = ["file_A", "file_B", "file_C"].iter().map(|id| json!({"type": "bash_code_execution_output", "file_id": id})).collect();
    let result = json!({"type": "bash_code_execution_tool_result", "tool_use_id": "srv_1",
                        "content": {"type": "bash_code_execution_result", "stdout": "", "stderr": "", "return_code": 0, "content": outputs}});
    let sse: String = [
        json!({"type": "message_start", "message": {"model": "claude-sonnet-5-5", "usage": {"input_tokens": 5}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": "Here is the chart:"}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "content_block_start", "index": 1, "content_block": {"type": "server_tool_use", "id": "srv_1", "name": "bash_code_execution", "input": {}}}),
        json!({"type": "content_block_stop", "index": 1}),
        json!({"type": "content_block_start", "index": 2, "content_block": result}),
        json!({"type": "content_block_stop", "index": 2}),
        json!({"type": "content_block_start", "index": 3, "content_block": {"type": "text", "text": " Done."}}),
        json!({"type": "content_block_stop", "index": 3}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 9}}),
        json!({"type": "message_stop"}),
    ]
    .iter()
    .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
    .collect();
    let mut t = job("anthropic", "claude-sonnet-5-5", "K", |_| {});
    t.stream_begin(false);
    feed(&mut t, sse.as_bytes(), 30);
    assert_eq!(t.stream_end(), "end_turn");
    assert_eq!(t.made_ids(), ["file_A", "file_B", "file_C"]);

    let reply =
        |status: &str, body: &str| (format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()), vec![], Duration::ZERO);
    let (url, heads) = server_log(vec![
        reply("200 OK", r#"{"id":"file_A","type":"file","filename":"chart.png","mime_type":"image/png","size_bytes":3,"downloadable":true}"#),
        reply("200 OK", "PNG"),
        reply("404 Not Found", r#"{"type":"error","error":{"type":"not_found_error","message":"File not found"}}"#),
        reply("200 OK", r#"{"id":"file_C","type":"file","filename":"data.csv","mime_type":"text/csv","size_bytes":20000000,"downloadable":true}"#),
    ]);
    FILES_URL.with(|u| *u.borrow_mut() = Some(url.replace("/messages", "/files")));
    take_pushed();
    made::fetch(&mut t, &CancelToken::new(), "a.html");
    FILES_URL.with(|u| *u.borrow_mut() = None);
    assert!(take_pushed().iter().any(|o| o["op"] == "status" && o["note"] == "Getting files…"), "the page says what the wait is");
    let page = t.page(10, "", false);
    let parts = page["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 3, "{parts:?}");
    assert!(parts[0]["t"] == "Here is the chart:" && parts[2]["t"] == " Done.", "the file goes where the code ran: {parts:?}");
    assert_eq!(parts[1]["m"], json!({"mime": "image/png", "data": disk::base64(b"PNG"), "name": "chart.png"}));
    assert_eq!(
        page["notes"],
        json!(["A file the model made couldn't be shown: File not found.", "data.csv couldn't be shown: it's too large to show here (20.0 MB)."])
    );
    let heads = heads.lock().unwrap();
    let lines: Vec<&str> = heads.iter().map(|h| h.lines().next().unwrap_or("")).collect();
    assert_eq!(
        lines,
        ["GET /v1/files/file_A HTTP/1.1", "GET /v1/files/file_A/content HTTP/1.1", "GET /v1/files/file_B HTTP/1.1", "GET /v1/files/file_C HTTP/1.1"]
    );
    assert!(heads.iter().all(|h| {
        let h = h.to_lowercase();
        h.contains("x-api-key: k") && h.contains("anthropic-version: 2023-06-01") && !h.contains("anthropic-beta")
    }));
    assert!(
        t.conv()["messages"][1]["content"].as_array().unwrap().iter().any(|b| b["type"] == "bash_code_execution_tool_result"),
        "the result stays in the conversation, as Claude wants it back"
    );
}

// Images a Gemini model made go back with every follow-up: past 8 MB the older ones are left out (the newest answer's
// always go), each leaving its thought signature on a short text
#[test]
fn gemini_old_images_capped() {
    let image = |mb: usize, sig: &str| json!({"inlineData": {"mimeType": "image/png", "data": "A".repeat(mb * 1_000_000)}, "thoughtSignature": sig});
    let history = vec![
        json!({"role": "user", "parts": [{"text": "A cat"}]}),
        json!({"role": "model", "parts": [{"text": "Here:"}, image(5, "s1")]}),
        json!({"role": "user", "parts": [{"text": "Bigger"}]}),
        json!({"role": "model", "parts": [image(5, "s2")]}),
        json!({"role": "user", "parts": [{"text": "Bluer"}]}),
        json!({"role": "model", "parts": [image(9, "s3")]}),
    ];
    let b = request::body(&cfg("google", "gemini-3-pro-image"), &history, &[]);
    let c = &b["contents"];
    assert!(c[5]["parts"][0]["inlineData"]["data"].as_str().unwrap().len() == 9_000_000, "the newest answer's image goes, however large");
    assert_eq!(
        c[3]["parts"][0],
        json!({"text": "[An image made earlier, not sent again]", "thoughtSignature": "s2"}),
        "past the budget: left out, its signature kept"
    );
    assert_eq!(c[1]["parts"][1]["text"], "[An image made earlier, not sent again]");
    assert_eq!(c[1]["parts"][0]["text"], "Here:");
    let small =
        vec![history[0].clone(), json!({"role": "model", "parts": [image(3, "s1")]}), history[2].clone(), json!({"role": "model", "parts": [image(3, "s2")]})];
    let b = request::body(&cfg("google", "gemini-3-pro-image"), &small, &[]);
    assert!(b["contents"][1]["parts"][0]["inlineData"]["data"].is_string(), "under the budget everything goes");
}

// --- Abandoned turns ---

#[test]
fn abandoned_turns() {
    let mut d = json!({"kind": "answer", "question": "Q", "followups": [{"nonce": "x", "pending": true, "question": "F"}]});
    assert!(!abandon(&mut d.clone(), Some("other"), "e"), "abandon: another nonce changes nothing");
    assert!(abandon(&mut d, Some("x"), STOPPED));
    assert!(d["followups"][0]["error"] == STOPPED && d["followups"][0].get("pending").is_none(), "abandon: the pending turn gets the error");
    // At startup every pending turn of a page left by a previous run
    let mut p = json!({"kind": "pending", "nonce": "a", "question": "Q", "followups": [{"nonce": "b", "pending": true}]});
    assert!(abandon(&mut p, None, "The search stopped unexpectedly."));
    assert!(p["kind"] == "answer" && p["retry"] == false && p["usage"]["usd"] == 0 && p["followups"][0]["error"] == "The search stopped unexpectedly.");
}

// --- The page data never carries an API key; JSON is safe inside <script> ---

#[test]
fn no_key_and_safe_json() {
    let mut t = job("anthropic", "claude-haiku-5-5", "SECRET", |_| {});
    t.add(&json!({"content": [{"type": "text", "text": "</script><script>alert(1)</script>\u{2028}"}], "stop_reason": "end_turn", "usage": {}}));
    let p = disk::safe(&t.page(1, "", false));
    assert!(!p.contains("</script") && !p.contains('\u{2028}') && !p.contains("SECRET"));
    assert!(!t.conv().to_string().contains("SECRET") && !t.done_op().to_string().contains("SECRET"), "no key in page, conv or pushes");
}

// --- Fallback, costs, stops, generating turns ---

// Each turn says whether it fell back; only Claude's server-side fallback does (dated ids are the same model)
#[test]
fn fallback_flag() {
    let fell = |provider: &str, asked: &str, answered: &str, fallback: bool| {
        let mut t = job(provider, asked, "K", |c| c.fallback = fallback);
        let r = match provider {
            "openai" => json!({"choices": [{"message": {"content": "x"}}], "model": answered}),
            "google" => json!({"candidates": [{"content": {"parts": [{"text": "x"}]}, "finishReason": "STOP"}], "modelVersion": answered}),
            _ => json!({"content": [{"type": "text", "text": "x"}], "stop_reason": "end_turn", "model": answered}),
        };
        t.add(&r);
        t.page(1, "", false)["fallback"].clone()
    };
    assert_eq!(fell("anthropic", "claude-sonnet-5-5", "claude-haiku-5-5", true), true);
    assert_eq!(fell("anthropic", "claude-sonnet-5-5", "claude-sonnet-5-5-20260301", true), false);
    assert_eq!(fell("anthropic", "claude-sonnet-5-5", "claude-haiku-5-5", false), false);
    assert_eq!(fell("openai", "gpt-5", "gpt-4.1", true), false);
    assert_eq!(fell("google", "gemini-pro-latest", "gemini-3-pro-preview", true), false);
}

// Costs by model family; a model without a price has none (null), never $0
#[test]
fn costs() {
    let usd = |model: &str, provider: &str| {
        let mut t = job(provider, model, "K", |_| {});
        let r = match provider {
            "google" => {
                json!({"candidates": [{"content": {"parts": [{"text": "x"}]}, "finishReason": "STOP"}], "usageMetadata": {"promptTokenCount": 1000000}})
            }
            _ => json!({"content": [{"type": "text", "text": "x"}], "stop_reason": "end_turn", "model": model,
                        "usage": {"input_tokens": 1000000, "output_tokens": 1000000, "server_tool_use": {"web_search_requests": 2}}}),
        };
        t.add(&r);
        t.page(1, "", false)["usage"]["usd"].as_f64()
    };
    let near = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 1e-9);
    assert!(near(usd("claude-sonnet-5-5", "anthropic"), 12.02));
    assert!(near(usd("claude-sonnet-5-5-20260301", "anthropic"), 12.02), "a dated id is priced like its family");
    assert!(near(usd("claude-opus-4-1", "anthropic"), 90.02));
    assert!(near(usd("claude-haiku-4-5", "anthropic"), 6.02));
    assert_eq!(usd("claude-new-9", "anthropic"), None);
    assert_eq!(usd("gemini-3-flash", "google"), None);
    // Cache reads and writes
    let mut t = job("anthropic", "claude-opus-5-5", "K", |c| c.web = false);
    t.add(&json!({"content": [{"type": "text", "text": "x"}], "stop_reason": "end_turn", "usage": {"input_tokens": 0, "cache_read_input_tokens": 1000000, "cache_creation_input_tokens": 1000000}}));
    let u = &t.page(1, "", false)["usage"];
    assert!((u["usd"].as_f64().unwrap() - (1.25 * 4.0 + 0.05 * 4.0)).abs() < 1e-9 && u["input"] == 2000000 && u["cached"] == 1000000);
    // Claude through the Antigravity CLI is in the user's plan there: no price. Its output tokens hold its thoughts already
    let mut t = job("antigravity", "claude-opus-5-5", "", |_| {});
    t.agent_end("end_turn", &json!({"inputTokens": 1437, "outputTokens": 369, "thoughtTokens": 74, "cachedReadTokens": 5}));
    let u = &t.page(1, "", false)["usage"];
    assert!(u["usd"].is_null() && u["input"] == 1437 && u["output"] == 369 && u["cached"] == 5, "{u}");
}

// A stopped turn keeps its partial answer: it can be followed up, and Retry asks it again in its place
#[test]
fn stopped_turn_is_kept() {
    let partial = b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-haiku-5-5\",\"usage\":{\"input_tokens\":5}}}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Half an ans\"}}\n\n";
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |_| {});
    t.stream_begin(false);
    t.feed(partial);
    t.stream_end();
    let page = t.page(10, STOPPED, true);
    assert!(
        page["error"] == STOPPED && page["retry"] == true && page["followup"] == true && page["parts"][0]["t"] == "Half an ans",
        "the stopped answer stays, with Retry, and can be followed up"
    );
    assert_eq!(t.answer(), "", "the steps after a chat panel Ask AI don't run on half an answer");
    let conv = t.conv();
    assert!(conv["messages"].as_array().unwrap().len() == 2 && conv["lastNonce"] == "n0" && conv["messages"][1]["content"][0]["text"] == "Half an ans");
    // A follow-up goes on from it
    let f = Follow { question: "Go on", created: "t", file: "a.html", nonce: "f1", retry: "", files: &[] };
    let mut t = Turn::follow(&conv, Some(page.clone()), &f, "K".into(), String::new()).unwrap();
    assert_eq!(t.body()["messages"].as_array().unwrap().len(), 3);
    // The follow-up is stopped too; its Retry drops its kept messages and asks again
    t.stream_begin(false);
    t.feed(&partial[..]);
    t.stream_end();
    let page2 = t.page(10, STOPPED, true);
    let conv2 = t.conv();
    assert!(conv2["messages"].as_array().unwrap().len() == 4 && conv2["lastNonce"] == "f1");
    let again = Follow { question: "Go on", created: "t", file: "a.html", nonce: "f2", retry: "f1", files: &[] };
    let t = Turn::follow(&conv2, Some(page2), &again, "K".into(), String::new()).unwrap();
    let b = t.body();
    assert!(
        b["messages"].as_array().unwrap().len() == 3 && b["messages"][2]["content"] == "Go on",
        "Retry of the stopped follow-up: the question once, after the first answer"
    );
    assert_eq!(t.pending()["followups"].as_array().unwrap().len(), 1);
    // Stopped before any text: nothing to follow up, Retry still offered
    let mut t = job("anthropic", "claude-haiku-5-5", "K", |_| {});
    t.stream_begin(false);
    t.stream_end();
    let p = t.page(10, STOPPED, true);
    assert!(p["followup"] == false && p["retry"] == true && t.conv()["messages"].as_array().unwrap().is_empty());
}

// Page names: no control characters, never half a character, a plain file name
#[test]
fn page_names() {
    assert_eq!(page_base("2026-10-14 101010", "How do I: debounce? <now>"), "2026-10-14 101010 How do I debounce now");
    assert_eq!(page_base("2026-10-14 101010", ""), "2026-10-14 101010 Explain selection");
    assert_eq!(page_base("2026-10-14 101010", "???"), "2026-10-14 101010");
    assert_eq!(page_base("2026-10-14 101010", "a\u{7}b\u{7f}c\nd\te"), "2026-10-14 101010 a b c d e");
    assert_eq!(page_base("2026-10-14 101010", "...con."), "2026-10-14 101010 con");
    let long = format!("{}🐢🐢", "x".repeat(49));
    let base = page_base("s", &long);
    assert_eq!(base, format!("s {}🐢", "x".repeat(49)), "50 characters, the emoji whole");
    assert!(crate::qsguard::page_name_ok(&format!("{base}.html")));
}

#[test]
fn variables() {
    let vars = [("prompt", "P {selection}"), ("selection", "S"), ("date", "2026-10-14")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert_eq!(expand_vars("{prompt} | {selection} | {unknown} | {} | {date", &vars, false), "P {selection} | S | {unknown} | {} | {date");
    assert!(expand_vars(STANDARD_SYSTEM, &vars, false).starts_with("The current date is 2026-10-14."));
}

// The standard system prompt is the Settings page's ANSWER_STANDARD
#[test]
fn standard_system_prompt() {
    let js = std::fs::read_to_string(format!("{}/settings/state.js", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let start = js.find("const ANSWER_STANDARD = '").unwrap() + "const ANSWER_STANDARD = '".len();
    assert_eq!(&js[start..start + js[start..].find('\'').unwrap()], STANDARD_SYSTEM);
}

// panel.openui's system prompt: the date filled in, a step's own instruction after it
#[test]
fn openui_system_prompt() {
    let plain = super::openui_system("", "2026-10-26");
    assert!(
        plain.starts_with("You are an AI assistant that responds using openui-lang")
            && plain.contains("The current date is 2026-10-26.")
            && !plain.contains("{date}")
    );
    assert!(
        plain.contains("TextContent(") && !plain.contains("Image") && !plain.contains("Button") && !plain.contains("sources"),
        "only the components the page draws"
    );
    assert_eq!(super::openui_system("Be brief.", "2026-10-26"), format!("{plain}\n\nBe brief."));
}

// --- A generating model's turn against a local server (generate.rs; no real call) ---

const MAKER: &str = "gpt-image-2.5-sunburst";
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nmade";

fn picture_reply() -> (u16, String) {
    (200, json!({"data": [{"b64_json": disk::base64(PICTURE), "media_type": "image/png"}]}).to_string())
}

fn maker() -> Makes {
    Makes { route: Route::OaiImages, takes_images: true }
}

// `f` with this thread's generate.rs on a server at `port`
fn making<T>(port: u16, f: impl FnOnce() -> T) -> T {
    generate::BASE.with(|b| *b.borrow_mut() = Some(format!("http://127.0.0.1:{port}/v1")));
    let out = f();
    generate::BASE.with(|b| *b.borrow_mut() = None);
    out
}

fn a_page(name: &str) -> PathBuf {
    let dir = crate::paths::answers_dir();
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{name}-{}.html", std::process::id()))
}

fn page_name(page: &Path) -> String {
    page.file_name().unwrap().to_string_lossy().into_owned()
}

fn template() -> String {
    disk::template(&disk::Look::from_settings(&json!({})))
}

fn make_job(page: &Path, question: &str, shots: Vec<Vec<u8>>, done: Option<mpsc::Sender<worker::Answered>>) -> worker::Job {
    let mut turn = job("openai", MAKER, "K", |c| {
        c.web = false;
        c.system = "In ink".into();
        c.user_msg = question.into();
    });
    turn.meta.file = page_name(page);
    let (claim, cancel) = super::claim(&page_name(page), &turn.nonce, false).unwrap();
    worker::begin(&mut turn, page, &template(), &maker()).unwrap();
    worker::Job { turn, page: page.to_path_buf(), template: template(), cancel, claim, done, shots, makes: maker() }
}

fn sent_body(seen: &str) -> Value {
    serde_json::from_str(seen.split_once("\r\n\r\n").unwrap().1).unwrap()
}

fn forget(page: &Path) {
    worker::delete_answers(&crate::paths::answers_dir(), &[page_name(page)]);
    let _ = super::db::with(|db| db.delete(&[page_name(page)]));
}

// The pushes in order, the picture in the page, the history row without it (T29), a follow-up that goes on from it
#[test]
fn generating_turn_media_done_history() {
    let (port, server) = fake_server(vec![picture_reply(), picture_reply()]);
    let page = a_page("gen-turn");
    let name = page_name(&page);
    let data = disk::base64(PICTURE);
    take_pushed();
    let (tx, rx) = mpsc::channel();
    making(port, || worker::run(make_job(&page, "Draw a fox", Vec::new(), Some(tx))));
    let ops = take_pushed();
    let kinds: Vec<String> = ops.iter().map(|o| format!("{} {}", o["op"].as_str().unwrap(), o["phase"].as_str().unwrap_or(""))).collect();
    assert_eq!(kinds, ["status waiting", "status waiting", "status writing", "media ", "done "]);
    assert_eq!(ops[1]["note"], "Making a picture…");
    assert!(ops[1]["deadline"].as_u64().is_some(), "the page waits as long as the call may take");
    assert!(ops.iter().all(|o| o["cmd"] == "qs-stream" && o["file"] == name.as_str() && o["nonce"] == "n0"), "T28: kept and replayed as any push");
    assert_eq!(ops[3]["m"], json!({"mime": "image/png", "name": "Generated.png", "size": PICTURE.len(), "data": data}));
    let done = &ops[4]["data"];
    assert_eq!(done["parts"], json!([{"t": "", "c": [], "m": ops[3]["m"]}]));
    assert!(done["error"] == "" && done["followup"] == true && done["stop"] == "end_turn" && done["usage"]["usd"].is_null(), "{done}");
    assert_eq!(
        rx.recv().unwrap(),
        worker::Answered { text: String::new(), made: vec![Output { mime: "image/png".into(), bytes: PICTURE.to_vec(), file: None }] },
        "the steps after it take the picture"
    );

    let row = super::db::with(|db| db.entries()).unwrap().into_iter().find(|e| e["file"] == name.as_str()).unwrap();
    assert!(row["question"] == "Q?" && row["error"] == "" && !row.to_string().contains(&data), "the history keeps no parts: {row}");
    let conv: Value = serde_json::from_str(&std::fs::read_to_string(disk::sibling(&page, ".conv.json")).unwrap()).unwrap();
    assert_eq!(conv["messages"], json!([{"role": "user", "content": "Draw a fox"}, {"role": "assistant", "content": "[A picture]"}]));

    let settings = json!({"providers": {"openai": {"keySource": "paste", "key": crate::settings::protect("k").unwrap()}}});
    let (claim, cancel) = super::claim(&name, "f1", false).unwrap();
    let (turn, tmpl, makes) = making(port, || super::start_follow(&page, "Make it blue", "2026-11-04T10:00:00", "f1", "", &[], &settings, None)).unwrap();
    take_pushed();
    making(port, || worker::run(worker::Job { turn, page: page.clone(), template: tmpl, cancel, claim, done: None, shots: Vec::new(), makes }));
    let seen = server.join().unwrap();
    assert_eq!(sent_body(&seen[0]), json!({"model": MAKER, "prompt": "In ink\n\nDraw a fox"}), "the step's own instruction, no standard prompt, no web search");
    let before = json!({"image_url": format!("data:image/png;base64,{data}")});
    assert_eq!(sent_body(&seen[1]), json!({"model": MAKER, "prompt": "Make it blue", "images": [before]}), "the new words, on the picture before");
    let after = disk::read_page_data(&page).unwrap();
    assert_eq!(after["followups"][0]["parts"][0]["m"]["data"], json!(data));
    assert_eq!(after["followups"][0]["question"], "Make it blue");
    forget(&page);
}

// The route is decided once. A turn goes by the Makes it was built with, and its Screenshots go along: this id reads as a
// writing one
#[test]
fn a_turn_goes_by_the_route_in_its_job() {
    let (port, server) = fake_server(vec![picture_reply()]);
    let page = a_page("gen-route");
    let shot = b"SHOT".to_vec();
    let mut job = make_job(&page, "Edit it", vec![shot.clone()], None);
    job.turn.cfg.model = "gpt-5".into();
    making(port, || {
        assert_eq!(generate::makes("openai", "gpt-5").route, Route::Chat);
        worker::run(job);
    });
    let seen = server.join().unwrap();
    assert!(seen[0].starts_with("POST /v1/images/edits HTTP") && seen[0].contains(&disk::base64(&shot)), "{}", seen[0]);
    take_pushed();
    forget(&page);
}

// What a panel turn asks follows the same decision: never the standard prompt here and a video from the worker.
// No key in these settings, so each turn ends before any request
#[test]
fn a_panel_turn_asks_by_the_route_it_was_given() {
    let preset = json!({"id": "v", "provider": "openai", "model": "gpt-5", "name": "New"});
    let settings = Arc::new(json!({"models": [preset]}));
    let system_of = |makes: Makes, question: String| {
        let mut ctx = crate::core::StepCtx::new(json!({"label": "Clip"}), settings.clone(), crate::core::Press::empty(1), CancelToken::new());
        ctx.vars.insert("prompt".into(), question.clone());
        let done = super::answer_step(&mut ctx, &json!({"type": "ai", "id": "s1", "panel": true, "model": "v"}), Vec::new(), makes).unwrap();
        assert_eq!(done.recv_timeout(Duration::from_secs(20)).unwrap(), worker::Answered::default());
        let rows = super::db::with(|db| db.entries()).unwrap();
        let page = crate::paths::answers_dir().join(rows.iter().find(|e| e["question"] == question.as_str()).unwrap()["file"].as_str().unwrap());
        let conv: Value = serde_json::from_str(&std::fs::read_to_string(disk::sibling(&page, ".conv.json")).unwrap()).unwrap();
        forget(&page);
        conv["cfg"]["system"].as_str().unwrap().to_string()
    };
    let pid = std::process::id();
    let video = Makes { route: Route::GemOmni, takes_images: true };
    assert_eq!(system_of(video, format!("Routed video {pid}")), "", "only the step's own instruction");
    let chat = Makes { route: Route::Chat, takes_images: false };
    assert!(system_of(chat, format!("Routed chat {pid}")).starts_with("The current date is"), "the standard prompt");
}

// A `continue` kept from a writing model: a prompt the bar routed is a new turn on the generating route, the conversation it
// named untouched. No key in these settings, so the turn ends before any request
#[test]
fn a_generating_route_is_never_routed() {
    let preset = json!({"id": "v", "provider": "openai", "model": "gpt-5", "name": "New"});
    let settings = Arc::new(json!({"models": [preset]}));
    let name = format!("2026-10-16 101503 routed maker {}.html", std::process::id());
    let page = crate::paths::answers_dir().join(&name);
    std::fs::create_dir_all(crate::paths::answers_dir()).unwrap();
    std::fs::write(&page, "<p>").unwrap();
    let conv = json!({"cfg": {"provider": "openai", "model": "gpt-5"}, "meta": {"label": "Quick Search"}, "messages": [], "page": {"kind": "answer"}});
    std::fs::write(disk::sibling(&page, ".conv.json"), conv.to_string()).unwrap();
    let question = format!("Routed maker {}", std::process::id());
    let mut ctx = crate::core::StepCtx::new(json!({"label": "Clip"}), settings, crate::core::Press::empty(1), CancelToken::new());
    ctx.vars.insert("prompt".into(), question.clone());
    ctx.cont = Some(name);
    let step = json!({"type": "ai", "id": "s1", "panel": true, "model": "v", "continue": true});
    let done = super::answer_step(&mut ctx, &step, Vec::new(), maker()).unwrap();
    assert_eq!(done.recv_timeout(Duration::from_secs(20)).unwrap(), worker::Answered::default());
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "<p>", "the conversation wasn't touched");
    let rows = super::db::with(|db| db.entries()).unwrap();
    let new = crate::paths::answers_dir().join(rows.iter().find(|e| e["question"] == question.as_str()).unwrap()["file"].as_str().unwrap());
    forget(&new);
    std::fs::remove_file(&page).unwrap();
    std::fs::remove_file(disk::sibling(&page, ".conv.json")).unwrap();
}

// Retry of a first turn on a generating route asks what it asked: an instruction alone stays that, with no words of the page's
// added. A writing turn still gets them
#[test]
fn a_retried_making_turn_keeps_its_prompt() {
    let melted = (500, json!({"error": {"message": "Server melted"}}).to_string());
    let (port, server) = fake_server(vec![melted, picture_reply()]);
    let page = a_page("gen-retry");
    making(port, || worker::run(make_job(&page, "", Vec::new(), None)));
    assert_eq!(disk::read_page_data(&page).unwrap()["retry"], true);
    let settings = json!({"providers": {"openai": {"keySource": "paste", "key": crate::settings::protect("k").unwrap()}}});
    let (claim, cancel) = super::claim(&page_name(&page), "r1", false).unwrap();
    let (turn, tmpl, makes) = making(port, || super::start_follow(&page, "Q?", "2026-11-04T10:00:00", "r1", "n0", &[], &settings, None)).unwrap();
    making(port, || worker::run(worker::Job { turn, page: page.clone(), template: tmpl, cancel, claim, done: None, shots: Vec::new(), makes }));
    let seen = server.join().unwrap();
    assert_eq!(sent_body(&seen[1]), json!({"model": MAKER, "prompt": "In ink"}));
    assert_eq!(disk::read_page_data(&page).unwrap()["error"], "");
    take_pushed();
    forget(&page);

    let mut t = job("anthropic", "claude-haiku-5-5", "K", |c| c.user_msg = String::new());
    t.page(10, "HTTP 529", true);
    let failed = t.conv();
    let f = Follow { question: "Q?", created: "t", file: "a.html", nonce: "r1", retry: "n0", files: &[] };
    let mut t = Turn::follow(&failed, Some(failed["page"].clone()), &f, "K".into(), String::new()).unwrap();
    t.fill_retry();
    assert_eq!(t.body()["messages"][0]["content"], "Q?");
}

// A downloaded picture past what a page keeps: the page's own file, and that's what the steps after it hold, not the temp file
// it moved from. One that fits goes inline and its temp file stays for them
#[test]
fn a_downloaded_picture_in_a_page() {
    let page = a_page("gen-linked");
    let small = generate::MadeFile::write(PICTURE, "image/png").unwrap();
    let big = generate::MadeFile::write(&vec![7; super::made::MAX_ALL + 1], "image/png").unwrap();
    let was = big.path.clone();
    let out = |file| Output { mime: "image/png".into(), bytes: Vec::new(), file: Some(file) };
    let mut t = job("openai", MAKER, "K", |_| {});
    t.meta.file = page_name(&page);
    t.set_generated(Reply { outputs: vec![out(small.clone()), out(big)], ..Default::default() }, &page);
    let d = t.page(1, "", false);
    assert_eq!(d["parts"][0]["m"]["data"], json!(disk::base64(PICTURE)));
    assert_eq!(d["parts"][1]["m"]["made"], "made 1.png");
    let outs = t.take_outputs();
    assert_eq!(outs[0].file.as_ref(), Some(&small));
    let kept = disk::sibling(&page, ".files").join("made 1.png");
    assert_eq!(outs[1].file.as_ref().unwrap().path, kept);
    assert!(!was.exists() && kept.exists());
    drop(outs);
    assert!(kept.exists(), "the page's own stays");
    forget(&page);
}

// N42: a turn's Screenshots go only into its request. A turn that sent them has no Retry; one that didn't keeps it
#[test]
fn turn_with_shots_has_no_retry_and_no_file_holds_them() {
    let shot = b"SHOT n42 only in its request".to_vec();
    let marks = disk::base64(&shot);
    let melted = (500, json!({"error": {"message": "Server melted"}}).to_string());
    let (port, server) = fake_server(vec![melted.clone(), picture_reply(), melted]);
    let page = a_page("gen-shots");
    making(port, || worker::run(make_job(&page, "Edit it", vec![shot.clone()], None)));
    let failed = disk::read_page_data(&page).unwrap();
    assert_eq!((&failed["error"], &failed["retry"]), (&json!("Server melted"), &json!(false)));
    making(port, || worker::run(make_job(&page, "Edit it", vec![shot.clone()], None)));
    assert_eq!(disk::read_page_data(&page).unwrap()["error"], "");
    making(port, || worker::run(make_job(&page, "Draw it", Vec::new(), None)));
    let plain = disk::read_page_data(&page).unwrap();
    assert_eq!((&plain["error"], &plain["retry"]), (&json!("Server melted"), &json!(true)), "no Screenshots: Retry can ask it all again");
    let seen = server.join().unwrap();
    assert!(seen[0].contains(&marks) && seen[1].contains(&marks) && !seen[2].contains(&marks), "only into the requests of the turns that took them");
    take_pushed();
    fn holds(dir: &Path, marks: &str) -> bool {
        std::fs::read_dir(dir).unwrap().flatten().any(|e| match e.path() {
            p if p.is_dir() => holds(&p, marks),
            p => std::fs::read(&p).is_ok_and(|b| String::from_utf8_lossy(&b).contains(marks)),
        })
    }
    assert!(!holds(&crate::paths::answers_dir(), &marks), "no file holds them");
    forget(&page);
}

// An output past what a page keeps goes into its .files, named by its plain name; what's left stays inline; the steps
// after it and a follow-up still have it, and removing the page takes it along (N43, N45)
#[test]
fn big_output_goes_to_files() {
    let page = a_page("gen-big");
    let small = Output { mime: "image/jpeg".into(), bytes: vec![8; 3], file: None };
    let big = Output { mime: "image/png".into(), bytes: vec![7; super::made::MAX_ALL], file: None };
    let mut t = job("openai", MAKER, "K", |_| {});
    t.meta.file = page_name(&page);
    t.set_generated(Reply { outputs: vec![small, big], ..Default::default() }, &page);
    let d = t.page(1, "", false);
    assert_eq!(d["parts"][0]["m"]["data"], json!(disk::base64(&[8; 3])));
    let m = &d["parts"][1]["m"];
    assert_eq!(*m, json!({"mime": "image/png", "name": "Generated.png", "size": super::made::MAX_ALL, "made": "made 1.png"}), "no data in the page");
    let kept = disk::sibling(&page, ".files").join("made 1.png");
    assert_eq!(std::fs::metadata(&kept).unwrap().len(), super::made::MAX_ALL as u64);
    let medias: Vec<Value> = t.take().into_iter().filter(|o| o["op"] == "media").collect();
    assert_eq!((medias.len(), medias[1]["m"].get("data")), (2, None));
    assert_eq!(t.take_outputs().len(), 2);

    let f = Follow { question: "Blue", created: "2026-11-04T10:00:00", file: &page_name(&page), nonce: "f1", retry: "", files: &[] };
    let next = Turn::follow(&t.conv(), Some(d), &f, "K".into(), String::new()).unwrap();
    let inputs = next.make_inputs(true, &[], &page).unwrap();
    assert_eq!(
        (inputs.len(), inputs[0].mime.as_str(), inputs[0].data.len()),
        (1, "image/png", super::made::MAX_ALL.div_ceil(3) * 4),
        "the last picture, from its file"
    );
    assert!(next.make_inputs(false, &[], &page).unwrap().is_empty(), "a model that takes no pictures gets none");
    forget(&page);
    assert!(!kept.exists());
}

// A sound or video always goes beside the page, its bytes in the page too while they fit, for its player. The run's temp file
// moves there and the steps after it hold the page's copy, which outlives the run
#[test]
fn sound_and_video_go_beside_the_page() {
    let page = a_page("gen-video");
    let temp = crate::core::engine::generate::MadeFile::write(b"VIDEO", "video/mp4").unwrap();
    let was = temp.path.clone();
    let video = Output { mime: "video/mp4".into(), bytes: Vec::new(), file: Some(temp) };
    let sound = Output { mime: "audio/wav".into(), bytes: b"RIFF".to_vec(), file: None };
    let mut t = job("openai", MAKER, "K", |_| {});
    t.meta.file = page_name(&page);
    t.set_generated(Reply { outputs: vec![video, sound], ..Default::default() }, &page);
    let d = t.page(1, "", false);
    assert_eq!(d["parts"][0]["m"], json!({"mime": "video/mp4", "name": "Generated.mp4", "size": 5, "made": "made 1.mp4", "data": disk::base64(b"VIDEO")}));
    assert_eq!(d["parts"][1]["m"], json!({"mime": "audio/wav", "name": "Generated.wav", "size": 4, "made": "made 1.wav", "data": disk::base64(b"RIFF")}));
    let dir = disk::sibling(&page, ".files");
    assert_eq!(std::fs::read(dir.join("made 1.mp4")).unwrap(), b"VIDEO");
    assert!(!was.exists(), "moved");
    let outs = t.take_outputs();
    assert_eq!(outs[0].file.as_ref().unwrap().path, dir.join("made 1.mp4"));
    assert_eq!(outs[1].file.as_ref().unwrap().path, dir.join("made 1.wav"));
    drop(outs);
    assert!(dir.join("made 1.mp4").exists(), "the page's own stays when the run ends");
    assert_eq!(t.conv()["messages"][1]["content"], "[A video]");

    // Past what a page keeps: only the file, named
    let mut t = job("openai", MAKER, "K", |_| {});
    t.meta.file = page_name(&page);
    let big = Output { mime: "video/mp4".into(), bytes: vec![7; super::made::MAX_ALL + 1], file: None };
    t.set_generated(Reply { outputs: vec![big], ..Default::default() }, &page);
    assert_eq!(
        t.page(1, "", false)["parts"][0]["m"],
        json!({"mime": "video/mp4", "name": "Generated.mp4", "size": super::made::MAX_ALL + 1, "made": "made 2.mp4"})
    );
    forget(&page);
    assert!(!dir.exists());
}

// The Chat panel step's Show: a page of its own with the picture as a turn's part, listed, no conversation
#[test]
fn show_made_is_a_page_with_the_picture() {
    let title = format!("Shown {}", std::process::id());
    super::show_made(&json!({}), &title, Output { mime: "image/png".into(), bytes: PICTURE.to_vec(), file: None }).unwrap();
    let rows = super::db::with(|db| db.entries()).unwrap();
    let row = rows.iter().find(|e| e["question"] == title.as_str()).unwrap();
    let page = crate::paths::answers_dir().join(row["file"].as_str().unwrap());
    let d = disk::read_page_data(&page).unwrap();
    assert!(d["followup"] == false && d["parts"][0]["m"]["data"] == json!(disk::base64(PICTURE)), "{d}");
    assert!(!disk::sibling(&page, ".conv.json").exists());
    forget(&page);
}

// The page's Copy reads what it's sent; a bad message is an error for the status pill, never a panic
#[test]
fn a_copied_picture_is_read_on_the_worker() {
    let png = crate::core::screen::shot_of([0, 0, 40, 30], &[200u8; 4 * 40 * 30], true).unwrap().bmp.unwrap();
    assert_eq!(super::picture_of(&json!({"data": disk::base64(&png)}).to_string()).as_deref(), Ok(png.as_slice()));
    for bad in ["", "{}", r#"{"data": "@@"}"#, r#"{"data": "QQ=="}"#] {
        assert!(super::picture_of(bad).is_err(), "{bad}");
    }
}

// --- The request loop against a local server ---

// Answers each connection with the next reply; a reply's body is written in pieces, `pause` after the first one
fn server(replies: Vec<(String, Vec<String>, Duration)>) -> String {
    server_log(replies).0
}

// The same, and the requests it got (their head: request line and headers)
fn server_log(replies: Vec<(String, Vec<String>, Duration)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}/v1/messages", listener.local_addr().unwrap().port());
    let heads = Arc::new(Mutex::new(Vec::new()));
    let log = heads.clone();
    std::thread::spawn(move || {
        for (head, pieces, pause) in replies {
            let Ok((mut s, _)) = listener.accept() else { return };
            // The whole request (closing with some of it unread would reset the connection)
            let mut req = Vec::new();
            let mut buf = [0u8; 65536];
            loop {
                let text = String::from_utf8_lossy(&req).to_lowercase();
                if let Some(end) = text.find("\r\n\r\n") {
                    let len = text.split("content-length:").nth(1).and_then(|l| l.lines().next()).and_then(|l| l.trim().parse::<usize>().ok()).unwrap_or(0);
                    if req.len() >= end + 4 + len {
                        break;
                    }
                }
                match s.read(&mut buf) {
                    Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]),
                    _ => break,
                }
            }
            let text = String::from_utf8_lossy(&req).into_owned();
            log.lock().unwrap().push(text[..text.find("\r\n\r\n").unwrap_or(text.len())].to_string());
            let _ = s.write_all(head.as_bytes());
            for (i, p) in pieces.iter().enumerate() {
                let _ = s.write_all(p.as_bytes());
                let _ = s.flush();
                if i == 0 {
                    std::thread::sleep(pause);
                }
            }
        }
    });
    (url, heads)
}

fn sse_head() -> String {
    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n".into()
}

fn run_requests(t: &mut Turn, url: &str, cancel: &CancelToken) -> (String, bool) {
    URL.with(|u| *u.borrow_mut() = Some(url.into()));
    take_pushed();
    t.set_deadline(worker::DEADLINE_MS);
    worker::requests(t, cancel, "a.html", Instant::now())
}

#[test]
fn request_loop_streams() {
    let body = String::from_utf8(fixture("claude.sse")).unwrap();
    let (a, b) = body.split_at(body.len() / 2);
    let url = server(vec![(sse_head(), vec![a.into(), b.into()], Duration::from_millis(100))]);
    let mut t = job("anthropic", "claude-sonnet-5-5", "K", |_| {});
    assert_eq!(run_requests(&mut t, &url, &CancelToken::new()), (String::new(), false));
    let ops = take_pushed();
    assert!(texts(&ops).starts_with("Node.js 24 was released") && ops.iter().any(|o| o["op"] == "sources"), "the pushes went out as the answer arrived");
    assert_eq!(t.page(1, "", false)["followup"], true);
}

#[test]
fn request_loop_stop_is_instant() {
    let body = String::from_utf8(fixture("claude.sse")).unwrap();
    let cut = body.find("event: message_delta").unwrap();
    let url = server(vec![(sse_head(), vec![body[..cut].into(), body[cut..].into()], Duration::from_secs(20))]);
    let mut t = job("anthropic", "claude-sonnet-5-5", "K", |_| {});
    let cancel = CancelToken::new();
    let c = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        c.cancel();
    });
    let start = Instant::now();
    assert_eq!(run_requests(&mut t, &url, &cancel), (STOPPED.to_string(), true));
    assert!(start.elapsed() < Duration::from_secs(5), "Stop closes the request at once: {:?}", start.elapsed());
    let page = t.page(1, STOPPED, true);
    assert!(page["parts"].as_array().unwrap().len() == 2 && page["followup"] == true, "what arrived is kept");
}

// The Antigravity CLI (core/antigravity.rs, a fake one here): the same pushes, a follow-up with the earlier turns and
// every file in front, Stop and errors, each keeping what arrived
#[test]
fn antigravity_chat() {
    let f = fake_antigravity(json!({}));
    let dir = std::env::temp_dir().join(format!("rondell-antigravity-chat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (pdf, png, txt) = (dir.join("a doc.pdf"), dir.join("shot.png"), dir.join("notes.md"));
    std::fs::write(&pdf, "PDF").unwrap();
    std::fs::write(&png, "PNG").unwrap();
    std::fs::write(&txt, "# N").unwrap();
    let ask = |t: &mut Turn, cancel: &CancelToken| run_requests(t, "", cancel);
    let mut t = job("antigravity", "gemini-4-hydrogen-low", "", |c| {
        c.parts = provider::attach_parts("antigravity", &[&pdf], true).unwrap();
        c.files = vec![pdf.to_string_lossy().into_owned()];
        c.user_msg = "Read it".into();
    });
    assert!(t.precheck().is_none(), "no key, and none missing");
    assert_eq!(ask(&mut t, &CancelToken::new()), (String::new(), false));
    assert_eq!(texts(&take_pushed()), "One two „three“");
    let page = t.page(1, "", false);
    assert!(page["parts"][0]["t"] == "One two „three“" && page["followup"] == true && page.get("quiet").is_none(), "{page}");
    let doc = json!({"type": "resource", "resource": {"uri": "file:///a%20doc.pdf", "mimeType": "application/pdf", "blob": disk::base64(b"PDF")}});
    let text = |t: &str| json!({"type": "text", "text": t});
    assert_eq!(f.got("session/prompt")[0]["prompt"], json!([doc, text("Read it")]));
    assert_eq!(f.got("session/new")[0]["_meta"]["antigravity"]["systemPrompt"]["append"], "SYS");

    // A follow-up with a picture and a text file
    let files = [("shot.png".to_string(), png), ("notes.md".to_string(), txt)];
    let next = |question, nonce| Follow { question, created: "2026-10-16T10:00:00", file: "a.html", nonce, retry: "", files: &files };
    let mut t = Turn::follow(&t.conv(), Some(page), &next("And these?", "f1"), String::new(), String::new()).unwrap();
    assert_eq!(ask(&mut t, &CancelToken::new()), (String::new(), false));
    let sent = f.got("session/prompt")[1]["prompt"].as_array().unwrap().clone();
    let said = |i: usize| sent[i]["text"].as_str().unwrap_or("").to_string();
    assert!(said(0).contains("<earlier-") && said(1) == "The user:\nRead it\n\n" && sent[3] == doc && said(4) == "You:\nOne two „three“\n\n", "{sent:?}");
    assert!(said(5).starts_with("</earlier-") && sent[8] == text("And these?") && sent.len() == 9, "{sent:?}");
    assert_eq!(sent[6], json!({"type": "image", "mimeType": "image/png", "data": disk::base64(b"PNG")}));
    assert_eq!(sent[7], json!({"type": "resource", "resource": {"uri": "file:///notes.md", "mimeType": "text/plain", "text": "# N"}}));

    // Stop
    let mut t = job("antigravity", "gemini-4-hydrogen-low", "", |c| c.user_msg = "wait".into());
    let cancel = CancelToken::new();
    let c = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        c.cancel();
    });
    let start = Instant::now();
    assert_eq!(ask(&mut t, &cancel), (STOPPED.to_string(), true));
    assert!(start.elapsed() < Duration::from_millis(2500), "{:?}", start.elapsed());
    let page = t.page(1, STOPPED, true);
    assert!(page["parts"][0]["t"] == "Half" && page["followup"] == true && page["retry"] == true, "{page}");
    assert_eq!(t.conv()["messages"][1], json!({"role": "assistant", "content": "Half"}));

    // It ends in the middle, its own error, a model it doesn't have: said once, never asked again by itself
    let before = f.got("session/prompt").len();
    let failed = |question: &str, model: &str| {
        let mut t = job("antigravity", model, "", |c| c.user_msg = question.into());
        ask(&mut t, &CancelToken::new())
    };
    assert_eq!(failed("die", "gemini-4-hydrogen-low"), ("Antigravity CLI stopped unexpectedly".into(), true));
    assert_eq!(failed("error", "gemini-4-hydrogen-low"), ("Your plan is used up".into(), true));
    assert_eq!(failed("hi", "gone"), ("Antigravity CLI has no model gone".into(), false));
    assert_eq!(f.got("session/prompt").len(), before + 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn request_loop_retries_before_text() {
    let busy = "HTTP/1.1 529 Overloaded\r\nretry-after: 0\r\nConnection: close\r\n\r\n{\"type\":\"error\",\"error\":{\"message\":\"Overloaded\"}}";
    let ok = String::from_utf8(fixture("openai.sse")).unwrap();
    let url = server(vec![(busy.into(), vec![], Duration::ZERO), (sse_head(), vec![ok], Duration::ZERO)]);
    let mut t = job("openai", "gpt-5-mini", "K", |_| {});
    assert_eq!(run_requests(&mut t, &url, &CancelToken::new()), (String::new(), false));
    let ops = take_pushed();
    assert!(ops
        .iter()
        .any(|o| o["op"] == "status" && o["phase"] == "retrying" && o["note"] == "Busy, trying again in 0 s" && o["deadline"].as_u64().is_some()));
    assert_eq!(texts(&ops), "OpenAI says hi. ✓");
}

#[test]
fn request_loop_error_after_text_is_kept() {
    let partial =
        "data: {\"choices\":[{\"delta\":{\"content\":\"Some text\"}}]}\n\ndata: {\"error\":{\"message\":\"Server melted\",\"type\":\"server_error\"}}\n\n";
    let url = server(vec![(sse_head(), vec![partial.into()], Duration::ZERO)]);
    let mut t = job("openai", "gpt-5-mini", "K", |_| {});
    assert_eq!(run_requests(&mut t, &url, &CancelToken::new()), ("Server melted".to_string(), true), "no retry once text showed");
    assert_eq!(t.page(1, "Server melted", true)["parts"][0]["t"], "Some text");
    // A cut connection: the answer so far, and a Retry
    let url = server(vec![(sse_head(), vec!["data: {\"choices\":[{\"delta\":{\"content\":\"Cut\"}}]}\n\n".into()], Duration::ZERO)]);
    let mut t = job("openai", "gpt-5-mini", "K", |_| {});
    assert_eq!(run_requests(&mut t, &url, &CancelToken::new()), ("The connection closed before the answer finished.".to_string(), true));
    // No key: no request at all
    let mut t = job("openai", "gpt-5-mini", "", |_| {});
    assert_eq!(run_requests(&mut t, "http://127.0.0.1:1/", &CancelToken::new()), ("No API key set".to_string(), false));
}

// While Remove works, its pages can't be claimed (and a new search never takes their names); Clear all's sweep
// leaves a running turn's files and the history's own temporary files
#[test]
fn remove_vs_running_turns() {
    let names = vec!["r8-gone.html".to_string()];
    {
        let _marked = super::Deleting::mark(Some(&names));
        assert!(super::claim("R8-GONE.html", "n", false).is_none(), "a page being deleted");
        assert!(super::claim("r8-other.html", "n", false).is_some());
        let (name, _claim, _) = super::claim_free_name("r8-gone", "n");
        assert_eq!(name, "r8-gone (2).html");
    }
    assert!(super::claim("r8-gone.html", "n", false).is_some(), "done deleting");

    let dir = std::env::temp_dir().join(format!("rondell-sweep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files = [
        "old.html",
        "old.conv.json",
        "history.json",
        "history.json.42.tmp",
        "index.html.42.tmp",
        "history.json.bad",
        "r8-busy.html",
        "r8-busy.html.42.tmp",
        "answers.db",
        "answers.db-wal",
        "answers.db-shm",
        "history.json.migrated",
    ];
    for f in files {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let _busy = super::claim("r8-busy.html", "n", false).unwrap();
    worker::sweep(&dir);
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(
        left,
        [
            "answers.db",
            "answers.db-shm",
            "answers.db-wal",
            "history.json",
            "history.json.42.tmp",
            "history.json.migrated",
            "index.html.42.tmp",
            "r8-busy.html",
            "r8-busy.html.42.tmp"
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
