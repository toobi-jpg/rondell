// A conversation as the chat window shows it: read from a page's data (core/answers/turn.rs writes it) and kept up with the
// pushes of a running turn (core::CoreMsg::Stream). Turns are matched by their nonce, never by position. Nothing here draws.
use std::rc::Rc;

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub host: String,
}

impl Source {
    fn read(v: &Value) -> Self {
        Self { title: text(&v["title"]), url: text(&v["url"]), host: text(&v["host"]) }
    }

    // The site's name: "wikipedia" of en.wikipedia.org, "bbc" of www.bbc.co.uk
    pub fn site(&self) -> String {
        let p: Vec<&str> = self.host.split('.').collect();
        match p.len() {
            0 | 1 => self.host.clone(),
            n if n > 2 && p[n - 1].len() == 2 && p[n - 2].len() <= 3 => p[n - 3].into(),
            n => p[n - 2].into(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Part {
    pub text: String,
    pub cites: Vec<usize>,
    pub media: Option<Rc<Value>>, // {mime, name, size, data (base64) and/or made (its file beside the page)}
}

impl Part {
    fn read(v: &Value) -> Self {
        Self { text: text(&v["t"]), cites: cites(&v["c"]), media: v["m"].is_object().then(|| Rc::new(v["m"].clone())) }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Turn {
    pub nonce: String,
    pub question: String,
    pub files: Vec<String>,
    pub parts: Vec<Part>,
    pub sources: Vec<Source>,
    pub pending: bool,
    pub stopping: bool,
    pub local: bool, // asked in this window and not heard of since: a refusal gives its question back
    pub retry: bool,
    error: String,
    notes: Vec<String>, // what it couldn't do on the way, and why it ended early
    elapsed: f64,
    fallback: String, // the model that answered in the conversation's place
    phase: String,
    query: String,
    note: String,
}

impl Turn {
    fn read(v: &Value) -> Self {
        let question = Some(text(&v["question"])).filter(|q| !q.is_empty()).unwrap_or_else(|| "Explain the selected text".into());
        let list = |k: &str| v[k].as_array().into_iter().flatten().map(text).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        let mut notes = [list("notes"), list("quiet")].concat();
        match v["stop"].as_str() {
            Some("refusal") => notes.push("The model declined to answer this.".into()),
            Some("max_tokens") => notes.push("The answer was cut off at the length limit.".into()),
            Some("pause_turn") => notes.push("The search ran out of steps, so this answer may be incomplete.".into()),
            _ => {}
        }
        Self {
            nonce: text(&v["nonce"]),
            question,
            files: list("files"),
            parts: v["parts"].as_array().into_iter().flatten().map(Part::read).collect(),
            sources: v["sources"].as_array().into_iter().flatten().map(Source::read).collect(),
            pending: v["kind"] == "pending" || v["pending"] == true,
            retry: v["retry"] == true,
            error: text(&v["error"]),
            notes,
            elapsed: v["elapsedMs"].as_f64().unwrap_or(0.0),
            fallback: if v["fallback"] == true { text(&v["model"]) } else { String::new() },
            ..Default::default()
        }
    }

    pub fn status(&self) -> String {
        if !self.note.is_empty() {
            return self.note.clone();
        }
        match self.phase.as_str() {
            "searching" if self.query.is_empty() => "Searching the web…".into(),
            "searching" => format!("Searching “{}”…", self.query),
            "writing" => "Writing…".into(),
            "thinking" => "Thinking…".into(),
            _ => "Waiting for the model…".into(),
        }
    }

    // What went wrong, else what the turn couldn't do
    pub fn trouble(&self, provider: &str) -> String {
        match self.error.as_str() {
            "" => self.notes.join("\n"),
            "Stopped." => "Stopped".into(),
            e if provider.is_empty() || e.starts_with(provider) => e.into(),
            e => format!("{provider}: {e}"),
        }
    }

    pub fn has_text(&self) -> bool {
        self.parts.iter().any(|p| !p.text.trim().is_empty())
    }

    // The sources it cites, else all it found
    pub fn cited(&self) -> Vec<&Source> {
        let mut seen = Vec::new();
        for i in self.parts.iter().flat_map(|p| &p.cites) {
            if !seen.contains(i) {
                seen.push(*i);
            }
        }
        seen.iter().filter_map(|i| self.sources.get(*i)).collect()
    }

    // The answer to copy: its Markdown, then the sources it cites
    pub fn markdown(&self) -> String {
        let md: String = self.parts.iter().map(|p| p.text.as_str()).collect();
        let cited: Vec<String> = self.cited().iter().map(|s| format!("- [{}]({})", s.title, s.url)).collect();
        if cited.is_empty() {
            md.trim().into()
        } else {
            format!("{}\n\nSources:\n{}", md.trim(), cited.join("\n"))
        }
    }

    pub fn info(&self, model: &str) -> String {
        let model = if self.fallback.is_empty() { model } else { &self.fallback };
        let secs = if self.elapsed > 0.0 { format!("{:.1} s", self.elapsed / 1000.0) } else { String::new() };
        [model, &secs].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    fn op(&mut self, v: &Value) {
        match v["op"].as_str().unwrap_or("") {
            "status" => {
                let (phase, query) = (text(&v["phase"]), text(&v["query"]));
                if !query.is_empty() || phase != "searching" {
                    self.query = query;
                }
                if !phase.is_empty() {
                    self.phase = phase;
                }
                self.note = text(&v["note"]);
            }
            "delta" => {
                if let Some(t) = v["t"].as_str() {
                    self.last().text += t;
                }
                if v["c"].is_array() {
                    self.last().cites = cites(&v["c"]);
                    self.parts.push(Part::default());
                }
            }
            "media" if v["m"].is_object() => {
                self.parts.push(Part { media: Some(Rc::new(v["m"].clone())), ..Default::default() });
                self.parts.push(Part::default());
            }
            "sources" => self.sources = v["sources"].as_array().into_iter().flatten().map(Source::read).collect(),
            _ => {}
        }
    }

    fn last(&mut self) -> &mut Part {
        if self.parts.is_empty() {
            self.parts.push(Part::default());
        }
        self.parts.last_mut().expect("one was pushed")
    }

    fn fail(&mut self, error: &str, retry: bool) {
        (self.pending, self.stopping) = (false, false);
        (self.error, self.retry) = (error.into(), retry);
    }
}

#[derive(Clone, Debug, Default)]
pub struct Chat {
    pub provider: String,
    pub model: String,
    pub turns: Vec<Turn>,
}

impl Chat {
    pub fn read(data: &Value) -> Self {
        let turns = std::iter::once(data).chain(data["followups"].as_array().into_iter().flatten()).map(Turn::read).collect();
        // The label: "<title> · <model's name>"
        let label = data["label"].as_str().unwrap_or("");
        let model = label.rsplit_once(" · ").map_or("", |(_, m)| m).to_string();
        // (an answer of the Chat panel step has no model behind it)
        let provider = Some(text(&data["provider"])).filter(|p| p != "Rondell").unwrap_or_default();
        Self { provider, model, turns }
    }

    pub fn busy(&self) -> Option<&Turn> {
        self.turns.iter().rfind(|t| t.pending)
    }

    // A question asked here, on its way to the core. `retry`: the nonce of the failed turn it asks again
    pub fn ask(&mut self, question: &str, nonce: &str, retry: &str) {
        let mut new = Turn { nonce: nonce.into(), question: question.into(), pending: true, local: true, ..Default::default() };
        match self.turns.iter_mut().find(|t| !retry.is_empty() && t.nonce == retry) {
            Some(old) => {
                (new.files, new.local) = (std::mem::take(&mut old.files), false);
                *old = new;
            }
            None => self.turns.push(new),
        }
    }

    // The core refused a question before it was sent (an empty nonce: the running one): Some(the question) goes back
    // into the field
    pub fn refuse(&mut self, nonce: &str, error: &str) -> Option<String> {
        let t = self.turns.iter_mut().rfind(|t| t.pending && (nonce.is_empty() || t.nonce == nonce))?;
        let back = (t.local && !t.has_text()).then(|| t.question.clone());
        t.fail(error, false);
        back
    }

    // A push. Some(a question to give back): only of one refused because another turn runs
    pub fn push(&mut self, v: &Value) -> Option<String> {
        let nonce = v["nonce"].as_str().unwrap_or("");
        match v["op"].as_str().unwrap_or("") {
            "done" if v["data"].is_object() => {
                // The page as it is now. A question asked since that it doesn't know stays
                let mut new = Self::read(&v["data"]);
                new.turns.extend(
                    self.turns.iter().filter(|t| t.pending && t.nonce != nonce && new.turns.iter().all(|n| n.nonce != t.nonce)).cloned().collect::<Vec<_>>(),
                );
                *self = new;
            }
            "error" if v["busy"] == true => return self.refuse(nonce, v["error"].as_str().unwrap_or("")).filter(|_| !nonce.is_empty()),
            "error" => {
                if let Some(t) = self.turns.iter_mut().find(|t| t.pending && t.nonce == nonce) {
                    t.fail(v["error"].as_str().unwrap_or("Something went wrong."), v["retry"] == true);
                }
            }
            _ => {
                if let Some(t) = self.turns.iter_mut().find(|t| t.pending && t.nonce == nonce) {
                    t.local = false;
                    t.op(v);
                }
            }
        }
        None
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").into()
}

fn cites(v: &Value) -> Vec<usize> {
    v.as_array().into_iter().flatten().filter_map(|i| i.as_u64().map(|i| i as usize)).collect()
}

// An address the panel may open: http or https, written out as a browser reads it
pub fn web(url: &str) -> Option<String> {
    let u = url::Url::parse(url.trim()).ok()?;
    (matches!(u.scheme(), "http" | "https") && u.has_host()).then(|| u.to_string().replace('<', "%3C").replace('>', "%3E"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_turn_streams_and_ends() {
        let mut c = Chat::read(&json!({"kind": "pending", "question": "Q", "label": "Quick Search · Opus", "provider": "Claude", "nonce": "a"}));
        assert_eq!((c.model.as_str(), c.busy().map(|t| t.status())), ("Opus", Some("Waiting for the model…".into())));
        c.push(&json!({"op": "status", "nonce": "a", "phase": "searching", "query": "cats"}));
        assert_eq!(c.turns[0].status(), "Searching “cats”…");
        c.push(&json!({"op": "sources", "nonce": "a", "sources": [{"title": "T", "url": "https://www.bbc.co.uk/x", "host": "www.bbc.co.uk"}]}));
        for v in [json!({"t": "He"}), json!({"t": "llo"}), json!({"c": [0]}), json!({"t": " there"})] {
            let mut v = v;
            (v["op"], v["nonce"]) = ("delta".into(), "a".into());
            c.push(&v);
        }
        c.push(&json!({"op": "delta", "nonce": "other", "t": "no"}));
        let t = &c.turns[0];
        assert_eq!((t.parts.len(), t.parts[0].text.as_str(), t.parts[0].cites.as_slice()), (2, "Hello", &[0][..]));
        assert_eq!(t.markdown(), "Hello there\n\nSources:\n- [T](https://www.bbc.co.uk/x)");
        assert_eq!(t.sources[0].site(), "bbc");
        c.push(&json!({"op": "done", "nonce": "a", "data": {"kind": "answer", "question": "Q", "nonce": "a", "label": "x · Opus",
                       "elapsedMs": 4210, "parts": [{"t": "Hello there", "c": []}]}}));
        assert!(c.busy().is_none() && c.turns[0].info(&c.model) == "Opus · 4.2 s");
    }

    #[test]
    fn follow_ups_fail_and_go_back() {
        let mut c = Chat::read(&json!({"kind": "answer", "question": "Q", "nonce": "a", "provider": "Claude", "followups": []}));
        c.ask("And?", "b", "");
        assert_eq!(c.push(&json!({"op": "error", "nonce": "b", "busy": true, "error": "Still running"})).as_deref(), Some("And?"));
        assert_eq!(c.turns[1].trouble("Claude"), "Claude: Still running");
        c.ask("And?", "c", "b");
        assert_eq!((c.turns.len(), c.busy().map(|t| t.nonce.as_str())), (2, Some("c")), "a retry takes the failed turn's place");
        c.push(&json!({"op": "error", "nonce": "c", "error": "Claude: overloaded", "retry": true}));
        assert!(c.turns[1].retry && c.turns[1].trouble("Claude") == "Claude: overloaded");
        c.ask("More", "d", "");
        assert_eq!(c.refuse("", "no").as_deref(), Some("More"));
    }

    #[test]
    fn only_web_addresses_open() {
        assert_eq!(web("https://a.b/c?d=<e>").as_deref(), Some("https://a.b/c?d=%3Ce%3E"));
        for bad in ["file:///c:/x", "javascript:alert(1)", "ms-settings:", "//a.b", "C:\\x.exe", "mailto:a@b.c", ""] {
            assert_eq!(web(bad), None, "{bad}");
        }
    }
}
