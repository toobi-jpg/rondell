// Voice: the model that hears, its microphone and when it starts to listen
use serde_json::{json, Value};

use super::{ai, button, card, choice, general, row, switch, View};
use crate::{core::builtin, PrefCard, PrefRow};

fn model(v: &View) -> Option<&Value> {
    ai::catalog(v).find(|m| m["role"] == builtin::VOICE_ROLE)
}

pub fn cards(v: &View, s: &Value) -> Vec<PrefCard> {
    let Some(m) = model(v) else {
        let why = if v.builtin["ok"] == false { v.builtin["error"].as_str().unwrap_or("") } else { "Looking at this PC…" };
        return vec![card("", vec![row("", why)])];
    };
    let mut cards = vec![card("", vec![ai::builtin_row(v, s, m)])];
    if !ai::usable(s, m) {
        return cards;
    }
    // Which of the user's languages it hears: none, and there's nothing to set
    let heard: Vec<String> = m["languages"]["covered"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(general::language)).collect();
    let none = heard.is_empty();
    let languages = PrefRow { value: if none { "None of yours".into() } else { heard.join(", ").into() }, ..button("languages", "Languages", &["Change"]) };
    let mut rows = vec![languages];
    if !none {
        rows.extend([
            choice(v, s, "/voice/device", "Microphone"),
            switch(s, "/voice/hold", "Record only while I hold the button"),
            switch(s, "/voice/chat", "Listen when the chat opens"),
            switch(s, "/voice/notes", "Listen when a note opens"),
        ]);
    }
    cards.push(card("", rows));
    cards
}

// A saved microphone that's gone isn't listed: the helper takes the default one then
pub fn microphones(v: &View) -> Vec<(String, Value)> {
    let fixed = [("Default", "default"), ("Communications", "communications")].map(|(n, d)| (n.to_string(), json!(d)));
    fixed.into_iter().chain(v.devices.iter().map(|(n, d)| (n.clone(), json!(d)))).collect()
}
