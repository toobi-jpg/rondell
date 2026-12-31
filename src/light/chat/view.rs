// The conversation in the chat window: its turns and blocks as Slint's models. A push changes only the rows that differ, so an
// answer that grows costs the same whether it's short or long.
use std::{collections::HashMap, rc::Rc};

use slint::{Image, Model, ModelRc, SharedString, StyledText, VecModel};

use super::{
    markdown::{self, Block, Kind},
    turns::{web, Chat, Turn},
};
use crate::{ChatBlock, ChatLink, ChatRow, ChatTurn};

const LINKS: usize = 12; // as many sources get a button

#[derive(Default)]
struct Shown {
    model: Rc<VecModel<ChatBlock>>,
    keys: Vec<(Block, f32, bool)>, // each row's block, the gap above it and whether its picture is there
    links: Rc<VecModel<ChatLink>>,
}

#[derive(Default)]
pub struct View {
    pub turns: Rc<VecModel<ChatTurn>>,
    shown: Vec<Shown>,
    pub pictures: HashMap<(String, usize), Option<Image>>, // by the turn's nonce and which of its files it is; None: being read
}

impl View {
    // Every turn (`live`: only the one that runs)
    pub fn show(&mut self, chat: &Chat, details: bool, can_ask: bool, live: bool) {
        let busy = chat.busy().is_some();
        for (i, t) in chat.turns.iter().enumerate() {
            if live && !t.pending && i < self.turns.row_count() {
                continue;
            }
            if self.shown.len() <= i {
                self.shown.push(Shown::default());
            }
            self.blocks(i, t, chat);
            let mut sources = t.cited();
            if sources.is_empty() {
                sources = t.sources.iter().collect();
            }
            let links = sources.into_iter().filter_map(|s| Some(ChatLink { name: s.site().into(), url: web(&s.url)?.into() }));
            let links: Vec<ChatLink> = links.take(LINKS).collect();
            // (the same ones stay as they are: a button made anew loses the press it's in)
            if !self.shown[i].links.iter().eq(links.iter().cloned()) {
                self.shown[i].links.set_vec(links);
            }
            let row = ChatTurn {
                question: t.question.as_str().into(),
                files: t.files.join(", ").into(),
                blocks: ModelRc::from(self.shown[i].model.clone()),
                sources: ModelRc::from(self.shown[i].links.clone()),
                busy: t.pending,
                stopping: t.stopping,
                status: t.status().into(),
                note: if t.pending { SharedString::new() } else { t.trouble(&chat.provider).into() },
                retry: t.retry && can_ask && !busy && i + 1 == chat.turns.len(),
                copyable: !t.pending && t.has_text(),
                info: if details { t.info(&chat.model).into() } else { SharedString::new() },
            };
            match self.turns.row_data(i) {
                Some(old) if old == row => {}
                Some(_) => self.turns.set_row_data(i, row),
                None => self.turns.push(row),
            }
        }
        while self.turns.row_count() > chat.turns.len() {
            self.turns.remove(self.turns.row_count() - 1);
        }
        self.shown.truncate(chat.turns.len());
    }

    fn blocks(&mut self, i: usize, t: &Turn, chat: &Chat) {
        let blocks = markdown::answer(&t.parts, &t.sources, t.pending);
        let (mut keys, mut rows) = (Vec::with_capacity(blocks.len()), Vec::new());
        let mut files = 0;
        for (n, b) in blocks.iter().enumerate() {
            let before = n.checked_sub(1).map(|n| &blocks[n]);
            let mut picture = None;
            if let Kind::Media(_) = b.kind {
                picture = self.pictures.get(&(t.nonce.clone(), files)).cloned().flatten();
                files += 1;
            }
            let key = (b.clone(), gap(before, b), picture.is_some());
            if self.shown[i].keys.get(n) != Some(&key) {
                rows.push((n, row(&key.0, key.1, before, picture, i, chat)));
            }
            keys.push(key);
        }
        let shown = &mut self.shown[i];
        for (n, r) in rows {
            if n < shown.model.row_count() {
                shown.model.set_row_data(n, r);
            } else {
                shown.model.push(r);
            }
        }
        while shown.model.row_count() > keys.len() {
            shown.model.remove(shown.model.row_count() - 1);
        }
        shown.keys = keys;
    }
}

// A file's number for ChatWindow.act: its turn and its part
const PARTS: usize = 10_000;

pub fn media_at(id: i32) -> (usize, usize) {
    (id as usize / PARTS, id as usize % PARTS)
}

fn gap(before: Option<&Block>, b: &Block) -> f32 {
    match (before, &b.kind) {
        (None, _) => 2.0,
        (_, Kind::Heading(_)) => 18.0,
        (Some(p), Kind::Text) if p.depth > 0 && b.depth > 0 && p.kind == Kind::Text => 5.0,
        (_, Kind::Rule) => 14.0,
        _ => 11.0,
    }
}

fn row(b: &Block, gap: f32, before: Option<&Block>, picture: Option<Image>, turn: usize, chat: &Chat) -> ChatBlock {
    let mut out = ChatBlock {
        gap,
        scale: 1.0,
        mark: b.mark.as_str().into(),
        depth: b.depth.into(),
        quote: b.quote.into(),
        joined: b.quote > 0 && before.is_some_and(|p| p.quote > 0),
        ..Default::default()
    };
    match &b.kind {
        Kind::Text | Kind::Heading(_) => {
            out.kind = "text".into();
            out.text = styled(&b.text);
            out.scale = match b.kind {
                Kind::Heading(1) => 1.35,
                Kind::Heading(2) => 1.2,
                Kind::Heading(3) => 1.08,
                _ => 1.0,
            };
        }
        Kind::Code => {
            out.kind = "code".into();
            out.raw = b.text.as_str().into();
            out.note = b.lang.as_str().into();
        }
        Kind::Rule => out.kind = "rule".into(),
        Kind::Table(rows) => {
            out.kind = "table".into();
            let widths = widths(rows);
            out.table_width = widths.iter().sum();
            let rows = rows.iter().enumerate().map(|(n, cells)| {
                // The head is bold; a short row has empty cells at its end
                let cell = |i: usize| match cells.get(i) {
                    Some(c) if n == 0 && !c.is_empty() && !c.contains("**") => styled(&format!("**{c}**")),
                    c => styled(c.map_or("", |c| c)),
                };
                ChatRow { cells: ModelRc::new(VecModel::from((0..widths.len()).map(cell).collect::<Vec<_>>())) }
            });
            out.rows = ModelRc::new(VecModel::from(rows.collect::<Vec<_>>()));
            out.widths = ModelRc::new(VecModel::from(widths));
        }
        Kind::Media(part) => {
            out.media = (turn * PARTS + part) as i32;
            let m = chat.turns[turn].parts[*part].media.as_deref();
            out.openable = m.is_some_and(|m| m["made"].is_string());
            match picture {
                Some(p) => (out.kind, out.picture) = ("picture".into(), p),
                None => {
                    out.kind = "file".into();
                    out.raw = m.and_then(|m| m["name"].as_str()).unwrap_or("File").into();
                    out.note = size(m.and_then(|m| m["size"].as_u64()).unwrap_or(0)).into();
                }
            }
        }
    }
    out
}

fn styled(text: &str) -> StyledText {
    StyledText::from_markdown(text).unwrap_or_else(|_| StyledText::from_plain_text(&markdown::plain(text)))
}

// What each column wants, in px: its longest cell, within limits
fn widths(rows: &[Vec<String>]) -> Vec<f32> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let of = |i: usize| rows.iter().filter_map(|r| r.get(i)).map(|c| markdown::plain(c).chars().count()).max().unwrap_or(0);
    (0..columns).map(|i| (of(i) as f32 * 8.0 + 18.0).clamp(64.0, 260.0)).collect()
}

fn size(bytes: u64) -> String {
    match bytes {
        0 => String::new(),
        1..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}
