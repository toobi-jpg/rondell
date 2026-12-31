// An answer's Markdown as the list of blocks the chat window draws, one below the other. Slint draws the text of a paragraph
// (StyledText: bold, italic, code, links) but knows no headings, quotes, tables or code blocks, so those are blocks of their own
// here, and each block's text goes to Slint as Markdown again, with everything escaped that isn't a mark (inline).
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd, TextMergeStream};

use super::turns::{web, Part, Source};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Text,
    Heading(u8),
    Code,
    Table(Vec<Vec<String>>), // rows of cells, the first one the head; each cell as `text`
    Rule,
    Media(usize), // the answer's part that holds it
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub kind: Kind,
    pub text: String, // Markdown for Slint; Code: the code as it is
    pub lang: String, // Code
    pub mark: String, // a list item's dot or number
    pub depth: u8,    // how deep in lists
    pub quote: u8,    // how deep in quotes
}

// Citations travel through the parser as private-use characters, taken from the model's own text first. The last is Slint's
// own mark for a value to fill in
const OPEN: char = '\u{e000}';
const CLOSE: char = '\u{e001}';
const TOKENS: [char; 3] = [OPEN, CLOSE, '\u{e541}'];

// `live`: more text is still coming, so a mark that isn't closed yet is closed for drawing
pub fn answer(parts: &[Part], sources: &[Source], live: bool) -> Vec<Block> {
    let (mut out, mut md) = (Vec::new(), String::new());
    for (i, p) in parts.iter().enumerate() {
        if p.media.is_some() {
            out.extend(blocks(&std::mem::take(&mut md), sources));
            out.push(Block { kind: Kind::Media(i), ..Default::default() });
            continue;
        }
        let t = p.text.replace(TOKENS, "");
        if p.cites.is_empty() {
            md += &t;
        } else {
            // Before the part's trailing blanks: the next one's list or fence still starts a line
            let end = t.trim_end_matches([' ', '\t', '\r', '\n']).len();
            let cites: Vec<String> = p.cites.iter().map(usize::to_string).collect();
            md += &format!("{}{OPEN}{}{CLOSE}{}", &t[..end], cites.join(","), &t[end..]);
        }
    }
    if live {
        close_marks(&mut md);
    }
    out.extend(blocks(&md, sources));
    out
}

pub fn blocks(md: &str, sources: &[Source]) -> Vec<Block> {
    let md = tex(md);
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_GFM;
    let mut w = Writer { sources, ..Default::default() };
    for e in TextMergeStream::new(Parser::new_ext(&md, options)) {
        w.event(e);
    }
    w.flush();
    w.out
}

#[derive(Default)]
struct Writer<'a> {
    sources: &'a [Source],
    out: Vec<Block>,
    text: String, // the block being read
    mark: String, // the list item's, until its first block takes it
    lists: Vec<Option<u64>>,
    quote: u8,
    code: Option<String>, // in a code block: its language
    heading: bool,
    links: Vec<Option<String>>, // the links and pictures open here; None: one that leads nowhere
    rows: Vec<Vec<String>>,
}

impl Writer<'_> {
    fn push(&mut self, kind: Kind, text: String, lang: String) {
        // An item that starts with a code block or a table has its number on a line above
        if kind != Kind::Text && !self.mark.is_empty() {
            self.push(Kind::Text, String::new(), String::new());
        }
        let mark = std::mem::take(&mut self.mark);
        self.out.push(Block { kind, text, lang, mark, depth: self.lists.len() as u8, quote: self.quote });
    }

    fn flush(&mut self) {
        let t = std::mem::take(&mut self.text);
        if !t.trim().is_empty() {
            self.push(Kind::Text, t.trim().into(), String::new());
        }
    }

    fn event(&mut self, e: Event) {
        match e {
            Event::Start(t) => self.start(t),
            Event::End(t) => self.end(t),
            Event::Text(t) if self.code.is_some() => self.text += &t.replace(TOKENS, ""),
            Event::Text(t) => self.words(&t),
            Event::Code(t) => self.code_span(&t),
            Event::InlineMath(t) => self.code_span(&t),
            Event::DisplayMath(t) => {
                self.flush();
                self.push(Kind::Code, t.trim().replace(TOKENS, ""), String::new());
            }
            Event::SoftBreak => self.text.push(' '),
            Event::HardBreak => self.line_break(),
            Event::InlineHtml(t) if t.to_ascii_lowercase().starts_with("<br") => self.line_break(),
            Event::InlineHtml(_) => {}
            Event::Html(t) => {
                let t = without_tags(&t);
                self.words(&t);
                self.text.push(' ');
            }
            Event::FootnoteReference(t) => self.words(&format!("[{t}]")),
            Event::Rule => {
                self.flush();
                self.push(Kind::Rule, String::new(), String::new());
            }
            Event::TaskListMarker(done) => self.mark = if done { "☑" } else { "☐" }.into(),
        }
    }

    fn start(&mut self, t: Tag) {
        match t {
            Tag::Paragraph | Tag::HtmlBlock => self.flush(),
            Tag::Heading { .. } => {
                self.flush();
                self.heading = true;
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.code = Some(match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").replace(TOKENS, ""),
                    CodeBlockKind::Indented => String::new(),
                });
            }
            Tag::BlockQuote(kind) => {
                self.flush();
                self.quote += 1;
                let name = match kind {
                    Some(BlockQuoteKind::Note) => "Note",
                    Some(BlockQuoteKind::Tip) => "Tip",
                    Some(BlockQuoteKind::Important) => "Important",
                    Some(BlockQuoteKind::Warning) => "Warning",
                    Some(BlockQuoteKind::Caution) => "Caution",
                    None => return,
                };
                self.push(Kind::Text, format!("**{name}**"), String::new());
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                let deep = self.lists.len();
                self.mark = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => if deep > 1 { "◦" } else { "•" }.into(),
                };
            }
            Tag::FootnoteDefinition(name) => {
                self.flush();
                self.lists.push(None);
                self.mark = format!("{name}.");
            }
            Tag::Table(_) => {
                self.flush();
                self.rows.clear();
            }
            Tag::TableHead | Tag::TableRow => self.rows.push(Vec::new()),
            Tag::TableCell => self.text.clear(),
            Tag::Emphasis => self.text.push('*'),
            // (a heading is bold as it is)
            Tag::Strong if !self.heading => self.text += "**",
            Tag::Strikethrough => self.text += "~~",
            // Nothing in an answer loads from the web: a picture there is a link to it
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                let url = web(&dest_url).filter(|_| self.links.is_empty());
                if url.is_some() {
                    self.text.push('[');
                }
                self.links.push(url);
            }
            _ => {}
        }
    }

    fn end(&mut self, t: TagEnd) {
        match t {
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.flush(),
            TagEnd::Heading(level) => {
                self.heading = false;
                let t = std::mem::take(&mut self.text);
                if !t.trim().is_empty() {
                    self.push(Kind::Heading(level as u8), format!("**{}**", t.trim()), String::new());
                }
            }
            TagEnd::CodeBlock => {
                let (lang, mut t) = (self.code.take().unwrap_or_default(), std::mem::take(&mut self.text));
                if t.ends_with('\n') {
                    t.pop();
                }
                self.push(Kind::Code, t, lang);
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quote = self.quote.saturating_sub(1);
            }
            TagEnd::List(_) | TagEnd::FootnoteDefinition => {
                self.flush();
                self.mark.clear();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.flush();
                if !self.mark.is_empty() {
                    self.push(Kind::Text, String::new(), String::new());
                }
            }
            TagEnd::TableCell => {
                let t = std::mem::take(&mut self.text);
                if let Some(row) = self.rows.last_mut() {
                    row.push(t.trim().into());
                }
            }
            TagEnd::Table => {
                let rows = std::mem::take(&mut self.rows);
                self.push(Kind::Table(rows), String::new(), String::new());
            }
            TagEnd::Emphasis => self.text.push('*'),
            TagEnd::Strong if !self.heading => self.text += "**",
            TagEnd::Strikethrough => self.text += "~~",
            TagEnd::Link | TagEnd::Image => {
                if let Some(Some(url)) = self.links.pop() {
                    if self.text.ends_with('[') {
                        self.text += "link";
                    }
                    self.text += &format!("](<{url}>)");
                }
            }
            _ => {}
        }
    }

    fn line_break(&mut self) {
        if !self.text.is_empty() {
            self.text += "\\\n";
        }
    }

    // Plain words: citations become links by their site's name, and so do bare addresses
    fn words(&mut self, t: &str) {
        let mut rest = t;
        while let Some(at) = rest.find(OPEN) {
            self.bare(&rest[..at]);
            let end = rest[at..].find(CLOSE).map_or(rest.len(), |n| at + n);
            for s in rest[at + OPEN.len_utf8()..end].split(',').filter_map(|i| i.parse::<usize>().ok()).filter_map(|i| self.sources.get(i)) {
                if let Some(url) = web(&s.url).filter(|_| self.links.is_empty()) {
                    self.text += &format!(" [{}](<{url}>)", escape(&s.site()));
                }
            }
            rest = rest[end..].strip_prefix(CLOSE).unwrap_or("");
        }
        self.bare(rest);
    }

    fn bare(&mut self, t: &str) {
        let mut rest = t;
        while let Some(at) = ["https://", "http://"].iter().filter_map(|s| rest.find(s)).min().filter(|_| self.links.is_empty()) {
            let len = rest[at..].find(|c: char| c.is_whitespace() || "<>\"`".contains(c)).unwrap_or(rest.len() - at);
            let found = rest[at..at + len].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '\'', '。', '，', '、']);
            self.text += &escape(&rest[..at]);
            match web(found) {
                Some(url) => self.text += &format!("[{}](<{url}>)", escape(found)),
                None => self.text += &escape(found),
            }
            rest = &rest[at + found.len()..];
        }
        self.text += &escape(rest);
    }

    fn code_span(&mut self, t: &str) {
        let t = t.replace(TOKENS, "");
        let run = t.split(|c| c != '`').map(str::len).max().unwrap_or(0);
        let (fence, pad) = ("`".repeat(run + 1), if t.starts_with('`') || t.ends_with('`') { " " } else { "" });
        self.text += &format!("{fence}{pad}{t}{pad}{fence}");
    }
}

// Every sign that could be a mark, so that Slint's parser takes the text as it is
fn escape(t: &str) -> String {
    let mut out = String::with_capacity(t.len() + 8);
    for c in t.chars().filter(|c| !TOKENS.contains(c)) {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(if c == '\n' { ' ' } else { c });
    }
    out
}

// A text for Slint without its marks, should it ever refuse one
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '*' | '~' | '`' | '[' => {}
            ']' => {
                // its address: "(<…>)"
                for c in chars.by_ref() {
                    if c == ')' {
                        break;
                    }
                }
            }
            c => out.push(c),
        }
    }
    out
}

fn without_tags(html: &str) -> String {
    let (mut out, mut tag) = (String::new(), false);
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.trim().into()
}

// Whether each line lies in a code fence, the fences' own lines too
fn fenced(md: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut open: Option<(char, usize)> = None;
    md.split_inclusive('\n').map(move |line| {
        let t = line.trim_start();
        let c = t.chars().next().filter(|c| matches!(c, '`' | '~'));
        let run = c.map_or(0, |c| t.chars().take_while(|x| *x == c).count());
        match open {
            Some((mark, n)) => {
                if c == Some(mark) && run >= n && t.trim_end().len() == run {
                    open = None;
                }
                (line, true)
            }
            None if run >= 3 => {
                open = c.map(|c| (c, run));
                (line, true)
            }
            None => (line, false),
        }
    })
}

// \( … \) and \[ … \], as many models write maths, to the $ marks that pulldown-cmark reads
fn tex(md: &str) -> String {
    if !md.contains("\\(") && !md.contains("\\[") {
        return md.into();
    }
    let mut out = String::with_capacity(md.len());
    for (line, code) in fenced(md) {
        if code {
            out += line;
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find('\\') {
            out += &rest[..at];
            let next = rest[at + 1..].chars().next();
            match next {
                Some('(') => {
                    out.push('$');
                    rest = rest[at + 2..].trim_start_matches(' ');
                }
                Some(')') => {
                    out.truncate(out.trim_end_matches(' ').len());
                    out.push('$');
                    rest = &rest[at + 2..];
                }
                Some('[' | ']') => {
                    out += "$$";
                    rest = &rest[at + 2..];
                }
                Some(c) => {
                    out.push('\\');
                    out.push(c);
                    rest = &rest[at + 1 + c.len_utf8()..];
                }
                None => {
                    out.push('\\');
                    rest = "";
                }
            }
        }
        out += rest;
    }
    out
}

// The last line's code and bold marks that are still open: closed, or left out when nothing follows them yet
fn close_marks(md: &mut String) {
    let Some((line, false)) = fenced(md).last() else { return };
    if line.ends_with('\n') {
        return;
    }
    let start = md.len() - line.len();
    for mark in ["`", "**"] {
        // (marks in a code span aren't any)
        let line: String = if mark == "`" { md[start..].into() } else { md[start..].split('`').step_by(2).collect::<Vec<_>>().join(" ") };
        if line.matches(mark).count() % 2 == 0 {
            continue;
        }
        let end = md.trim_end().len();
        md.truncate(end);
        if md.ends_with(mark) {
            md.truncate(end - mark.len());
        } else {
            *md += mark;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(md: &str) -> Vec<Block> {
        blocks(md, &[])
    }

    fn slint_takes(blocks: &[Block]) {
        for b in blocks.iter().filter(|b| b.kind != Kind::Code) {
            assert!(slint::StyledText::from_markdown(&b.text).is_ok(), "{:?}", b.text);
        }
    }

    #[test]
    fn nested_lists() {
        let b = read("Intro:\n\n1. one\n   - deep\n     more\n   - *it*\n2. two\n\n   again\n- [x] done\n");
        let got: Vec<(&str, &str, u8)> = b.iter().map(|b| (b.mark.as_str(), b.text.as_str(), b.depth)).collect();
        assert_eq!(got, [("", "Intro\\:", 0), ("1.", "one", 1), ("◦", "deep more", 2), ("◦", "*it*", 2), ("2.", "two", 1), ("", "again", 1), ("☑", "done", 1)]);
        slint_takes(&b);
    }

    #[test]
    fn a_code_block_still_open() {
        let part = |t: &str| [Part { text: t.into(), ..Default::default() }];
        let b = answer(&part("See:\n\n```rust\nlet a = \"**\";\nlet `b"), &[], true);
        assert_eq!((b.len(), &b[1].kind, b[1].lang.as_str(), b[1].text.as_str()), (2, &Kind::Code, "rust", "let a = \"**\";\nlet `b"));
        // Marks that are open are closed while the text comes, and shown as written once it's done
        assert_eq!(answer(&part("It is **bol"), &[], true)[0].text, "It is **bol**");
        assert_eq!(answer(&part("It is **"), &[], true)[0].text, "It is");
        assert_eq!(answer(&part("Run `cargo"), &[], true)[0].text, "Run `cargo`");
        assert_eq!(answer(&part("It is **bol"), &[], false)[0].text, "It is \\*\\*bol");
    }

    #[test]
    fn tables_and_other_blocks() {
        let b = read("# A *b*\n\n| N | V |\n|---|--:|\n| x | **1** |\n| a\\|b | `c`<br>d |\n\n> [!NOTE]\n> Careful\n\n---\nend");
        assert_eq!((&b[0].kind, b[0].text.as_str()), (&Kind::Heading(1), "**A *b***"));
        let Kind::Table(rows) = &b[1].kind else { panic!("{:?}", b[1]) };
        assert_eq!(rows, &[["N", "V"], ["x", "**1**"], ["a\\|b", "`c`\\\nd"]]);
        assert_eq!((b[2].text.as_str(), b[2].quote, b[3].text.as_str(), b[3].quote), ("**Note**", 1, "Careful", 1));
        assert_eq!((&b[4].kind, b[5].text.as_str(), b.len()), (&Kind::Rule, "end", 6));
        slint_takes(&b);
    }

    #[test]
    fn every_script_comes_through() {
        let b = read("## Räksmörgås på väg\n\nДобрый **день**, мир!\n\n- 你好，**世界**。\n- https://例子.测试/路。\n");
        let got: Vec<&str> = b.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(got[..3], ["**Räksmörgås på väg**", "Добрый **день**\\, мир\\!", "你好，**世界**。"]);
        slint_takes(&b);
    }

    #[test]
    fn links_and_citations() {
        let s = [Source { title: "T".into(), url: "https://en.wikipedia.org/a_(b)".into(), host: "en.wikipedia.org".into() }];
        let part = Part { text: "Yes.\n".into(), cites: vec![0, 7], media: None };
        assert_eq!(answer(&[part], &s, false)[0].text, "Yes\\. [wikipedia](<https://en.wikipedia.org/a_(b)>)");
        assert_eq!(read("[a](https://x.y) [b](file:///c) <https://q.z>")[0].text, "[a](<https://x.y/>) b [https\\:\\/\\/q\\.z](<https://q.z/>)");
        assert_eq!(read("See https://a.b/c_d.")[0].text, "See [https\\:\\/\\/a\\.b\\/c\\_d](<https://a.b/c_d>)\\.");
        assert_eq!(read("![cat](https://a.b/cat.png)")[0].text, "[cat](<https://a.b/cat.png>)");
        assert_eq!(plain("a\\*b **c** [d](<https://x.y/>)."), "a*b c d.");
    }

    #[test]
    fn maths_shows_its_source() {
        let b = read("So \\( x^2 \\) costs $5 and $10:\n\n\\[\na = b\n\\]\n");
        assert_eq!((b[0].text.as_str(), &b[1].kind, b[1].text.as_str()), ("So `x^2` costs \\$5 and \\$10\\:", &Kind::Code, "a = b"));
    }
}
