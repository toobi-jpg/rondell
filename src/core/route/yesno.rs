// Rondell's own yes/no with the small built-in model (answers/session.rs: does a prompt continue a recent conversation?):
// the probability that the model's first word is yes, from Chat Completions' logprobs (llama.cpp's server gives them),
// else a reply that can only be {"answer": "yes" | "no"}. Thinking is off (effort low), so the first token is the answer.
// Never a step's or a ring rule's question: only Jev answers those.
use std::time::Instant;

use serde_json::{json, Value};

use crate::{
    core::{engine::model, provider, CancelToken},
    http, pure,
};

// What the yes/no reads of a long text (its start keeps it quick on a CPU)
const TEXT_CHARS: usize = 4000;
const SCHEMA: &str = r#"{"type":"object","properties":{"answer":{"type":"string","enum":["yes","no"]}},"required":["answer"],"additionalProperties":false}"#;

pub fn prompt(question: &str, criteria: &Value, text: &str) -> String {
    let mut p = format!("Answer this question about the selected text with yes or no. Reply with yes or no only.\nQuestion: {}", question.trim());
    for (k, what) in [("true", "Yes means"), ("false", "No means")] {
        if let Some(c) = criteria[k].as_str().map(str::trim).filter(|c| !c.is_empty()) {
            p.push_str(&format!("\n{what}: {c}"));
        }
    }
    format!("{p}\n\n<text>\n{}\n</text>", pure::cut_chars(text.trim(), TEXT_CHARS))
}

fn post(url: &str, headers: &[(String, String)], body: &str, deadline: Instant, cancel: Option<&CancelToken>) -> Result<(u16, String), String> {
    let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    let wait = deadline.saturating_duration_since(Instant::now()).as_millis().clamp(1, u32::MAX as u128) as u32;
    let req = http::Request {
        method: "POST",
        url,
        headers: &headers,
        body: body.as_bytes(),
        timeouts: http::Timeouts { resolve: 2000, connect: 2000, send: wait, receive: wait },
        deadline: Some(deadline),
        cancel,
        max_body: http::MAX_BODY,
    };
    match http::send(&req, None) {
        Ok(r) => Ok((r.status, r.text())),
        Err(http::Error::Deadline) => Err("Timed out".into()),
        Err(e) if e.cannot_connect() => Err(provider::not_running(url)),
        Err(e) => Err(e.to_string()),
    }
}

// The yes/no on a server that's there (ep: its address and key; a built-in model's from its Lease, which the caller holds
// until this returns): the probability that the reply to `prompt` (prompt's shape) starts with yes
pub fn p_yes_on(preset: &Value, ep: &provider::Endpoint, prompt: &str, cancel: Option<&CancelToken>, deadline: Instant) -> Result<f64, String> {
    let provider = provider::provider_of(preset).to_string();
    let mut low = preset.clone();
    low["effort"] = "low".into();
    let built = model::build(&low, ep, &json!(""), prompt, "", vec![])?;
    let mut body: Value = serde_json::from_str(&built.body).map_err(|e| e.to_string())?;
    for (k, v) in [("max_tokens", json!(1)), ("temperature", json!(0)), ("logprobs", json!(true)), ("top_logprobs", json!(20))] {
        body[k] = v;
    }
    let (status, reply) = post(&built.url, &built.headers, &body.to_string(), deadline, cancel)?;
    if status != 200 {
        return Err(model::read(&provider, status, &reply).detail);
    }
    let v: Value = serde_json::from_str(&reply).unwrap_or_default();
    let top = v["choices"][0]["logprobs"]["content"][0]["top_logprobs"].as_array().cloned().unwrap_or_default();
    if let Some(p) = pure::p_yes(top.iter().filter_map(|t| Some((t["token"].as_str()?, t["logprob"].as_f64()?)))) {
        return Ok(p);
    }
    // No logprobs, or a first word that's neither: a reply that can only be yes or no
    let built = model::build(&low, ep, &json!(""), prompt, SCHEMA, vec![])?;
    let r = model::send(&built, &provider, deadline, cancel);
    if !r.error.is_empty() {
        return Err(r.detail);
    }
    let answer: Value = serde_json::from_str(&r.text).unwrap_or_default();
    match answer["answer"].as_str() {
        Some("yes") => Ok(1.0),
        Some("no") => Ok(0.0),
        _ => Err("No yes or no in the model's answer".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Duration,
    };

    // A local server that answers each request in turn; the requests' bodies come back
    fn server(replies: Vec<String>) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for body in replies {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut buf = vec![0u8; 65536];
                let mut got = Vec::new();
                // the headers, then the body by its length
                loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                            .unwrap_or(0);
                        if got.len() >= end + 4 + len || n == 0 {
                            let _ = tx.send(text[end + 4..].to_string());
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
            }
        });
        (format!("http://127.0.0.1:{port}/v1"), rx)
    }

    fn on(base: &str) -> (Value, provider::Endpoint) {
        let preset = json!({"provider": "local", "model": "qwen3.5:2b", "name": "Qwen", "effort": "medium"});
        (preset, provider::Endpoint { base: base.into(), key: String::new(), why: String::new() })
    }

    #[test]
    fn logprobs_then_a_constrained_reply() {
        let lp = r#"{"choices":[{"message":{"content":"Yes"},"logprobs":{"content":[{"token":"Yes","logprob":-0.1,"top_logprobs":[{"token":"Yes","logprob":-0.2231},{"token":"No","logprob":-1.6094}]}]}}]}"#;
        let (base, bodies) = server(vec![lp.to_string()]);
        let (preset, ep) = on(&base);
        let text = prompt("Is it a complaint?", &json!({"true": "Unhappy"}), "Nobody answered!");
        let p = p_yes_on(&preset, &ep, &text, None, Instant::now() + Duration::from_secs(10)).unwrap();
        assert!((p - 0.8).abs() < 1e-3, "{p}");
        let sent: Value = serde_json::from_str(&bodies.recv().unwrap()).unwrap();
        assert_eq!((sent["max_tokens"].as_u64(), sent["logprobs"].as_bool(), sent["top_logprobs"].as_u64()), (Some(1), Some(true), Some(20)));
        assert_eq!(sent["chat_template_kwargs"], json!({"enable_thinking": false}), "thinking off, whatever the preset's effort");
        let msg = sent["messages"][0]["content"].as_str().unwrap();
        assert!(msg.contains("Question: Is it a complaint?\nYes means: Unhappy") && msg.ends_with("<text>\nNobody answered!\n</text>"), "{msg}");

        // No logprobs: the second request's JSON answer
        let none = r#"{"choices":[{"message":{"content":"N"}}]}"#;
        let json_no = r#"{"choices":[{"message":{"content":"{\"answer\":\"no\"}"},"finish_reason":"stop"}]}"#;
        let (base, bodies) = server(vec![none.to_string(), json_no.to_string()]);
        let (preset, ep) = on(&base);
        assert_eq!(p_yes_on(&preset, &ep, "Q?", None, Instant::now() + Duration::from_secs(10)), Ok(0.0));
        bodies.recv().unwrap();
        let second: Value = serde_json::from_str(&bodies.recv().unwrap()).unwrap();
        assert_eq!(second["response_format"]["json_schema"]["schema"]["properties"]["answer"]["enum"], json!(["yes", "no"]));
    }
}
