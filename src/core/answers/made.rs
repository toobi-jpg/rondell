// Files Claude's code execution made (a chart, a CSV): the turn has their Files API ids; after the stream they're
// fetched (metadata, then the content) with the turn's key and go into the page as parts of their own, where the code
// ran (an image shows, anything else is a Save chip). One that can't be fetched, or is too large, is said under the
// answer instead.
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{disk, turn::Turn, worker::push};
use crate::{core::CancelToken, http};

const MAX_FILE: usize = 10_000_000; // bytes; the page keeps each as base64
pub const MAX_ALL: usize = 20_000_000; // a turn's files together
const WAIT: Duration = Duration::from_secs(120);

fn base() -> String {
    #[cfg(test)]
    if let Some(u) = super::tests::files_url() {
        return u;
    }
    "https://api.anthropic.com/v1/files".into()
}

// A Files API id goes into the URL: letters, digits, _ and - only
pub(crate) fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn fetch(t: &mut Turn, cancel: &CancelToken, what: &str) {
    let ids = if t.cfg.anthropic() { t.made_ids() } else { Vec::new() };
    if ids.is_empty() || cancel.is_cancelled() {
        return;
    }
    push(t.status_op("writing", "Getting files…"));
    let headers = t.files_headers();
    let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    let deadline = Instant::now() + WAIT;
    let (mut left, mut failed) = (MAX_ALL, 0);
    for id in &ids {
        match one(id, &headers, cancel, deadline, left) {
            Ok((name, mime, bytes)) => {
                left -= bytes.len();
                t.set_made(id, json!({"mime": mime, "data": disk::base64(&bytes), "name": name}));
            }
            Err(note) => {
                failed += 1;
                t.note(note);
            }
        }
    }
    disk::log(&format!("{what}: {} made by code execution, {failed} not shown", ids.len()));
}

// (name, MIME type, content); Err: the note for the page
fn one(id: &str, headers: &[(&str, &str)], cancel: &CancelToken, deadline: Instant, left: usize) -> Result<(String, String, Vec<u8>), String> {
    let mut name = "A file the model made".to_string();
    let fail = |name: &str, why: &str| format!("{name} couldn't be shown: {why}.");
    if !id_ok(id) {
        return Err(fail(&name, "its id isn't valid"));
    }
    let load = |url: &str, limit: usize| get(url, headers, cancel, deadline, limit);
    let url = format!("{}/{id}", base());
    let meta: Value = load(&url, 65536).map_err(|e| fail(&name, &e))?.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if let Some(n) = meta["filename"].as_str().filter(|n| !n.trim().is_empty()) {
        name = n.trim().to_string();
    }
    let mime = meta["mime_type"].as_str().filter(|m| !m.is_empty()).unwrap_or("application/octet-stream").to_string();
    let size = meta["size_bytes"].as_u64().unwrap_or(0) as usize;
    if meta["downloadable"] == false {
        return Err(fail(&name, "it can't be downloaded"));
    }
    let limit = MAX_FILE.min(left);
    let too_large = |size: usize| fail(&name, &format!("it's too large to show here ({:.1} MB)", size as f64 / 1e6));
    if size > limit {
        return Err(too_large(size));
    }
    match load(&format!("{url}/content"), limit).map_err(|e| fail(&name, &e))? {
        Some(body) => Ok((name, mime, body)),
        None => Err(too_large(size.max(limit + 1))),
    }
}

// A GET's 200 body, None past `limit` bytes; Err: the API's message
fn get(url: &str, headers: &[(&str, &str)], cancel: &CancelToken, deadline: Instant, limit: usize) -> Result<Option<Vec<u8>>, String> {
    let req = http::Request { headers, deadline: Some(deadline), cancel: Some(cancel), ..http::Request::new("GET", url) };
    let (mut body, mut over) = (Vec::new(), false);
    let mut sink = |b: &[u8]| {
        over |= body.len() + b.len() > limit;
        if !over {
            body.extend_from_slice(b);
        }
    };
    match http::send(&req, Some(&mut sink)) {
        Ok(r) if r.status == 200 => Ok((!over).then_some(body)),
        Ok(r) => {
            let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
            Err(v["error"]["message"].as_str().filter(|m| !m.is_empty()).map_or_else(|| format!("HTTP {}", r.status), String::from))
        }
        Err(e) => Err(e.to_string()),
    }
}
