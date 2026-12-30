// A file's text: its snippet (the first SNIPPET characters) and the rest of it up to a cap (PROSE_TEXT for prose,
// rules::prose, OTHER_TEXT for code and the rest). Plain text and code: UTF-8, UTF-16 with a BOM, else Windows-1252 (a
// NUL means binary: none); web pages without their markup, scripts and styles; RTF without its control words; mail
// (.eml) as its subject, people and text parts. Word, Excel and PowerPoint files (and OpenDocument) are zips of XML, and
// EPUB books zips of XHTML: their text, through the runtime's zip reader. PDFs: Windows' own PDF filter (the IFilter in
// Windows.Data.Pdf.dll that Windows Search uses), and the text in pictures and scanned PDFs (ocr.rs), in a helper
// process (`rondell.exe --extract`) so a bad file can never take Rondell down (the Find files preview's PDF page too,
// pdf_page); at most HELPERS at once (the readers and the indexer's OCR share them), fed a request a line on stdin,
// replaced when one hangs, in a job object of its own that ends it with Rondell and holds it to HELPER_MEMORY; it reads a
// PDF for PDF_BUDGET at most and answers with what it has. Files over 50 MB, and anything else, have no text. Nothing here logs a file's name or its text.
use std::{
    fs::File,
    io::{BufRead, Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{mpsc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use windows::{
    core::{Interface, GUID, PCWSTR, PWSTR},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode},
    Storage::{
        FileAccessMode,
        Streams::{IRandomAccessStream, InMemoryRandomAccessStream},
    },
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Storage::IndexServer::{IFilter, CHUNK_TEXT, FILTER_S_LAST_TEXT, IFILTER_INIT_CANON_PARAGRAPHS, IFILTER_INIT_HARD_LINE_BREAKS, STAT_CHUNK},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ, STGM_SHARE_DENY_NONE},
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation, QueryInformationJobObject,
                SetInformationJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOB_OBJECT_LIMIT_PROCESS_MEMORY,
            },
            Threading::{CREATE_NO_WINDOW, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS},
            WinRT::CreateRandomAccessStreamOnFile,
        },
        UI::Shell::{PropertiesSystem::IInitializeWithStream, SHCreateStreamOnFileEx},
    },
};

use super::{rank, rules};
use crate::core::{builtin, spawn_job, CancelToken};
use crate::pure::OcrWord;

pub const SNIPPET: usize = 500;
const MAX_SIZE: u64 = 50 << 20;
// The most text kept of a file (characters): prose is read far, code and the rest less (its words are what's searched;
// most of a big code file is other people's)
pub const PROSE_TEXT: usize = 1 << 20;
pub const OTHER_TEXT: usize = 256 << 10;
// A document's XML read at most this far per part (markup is most of it)
const XML_HEAD: usize = 8 << 20;
// and all of a document's parts together at most this far (a ZIP can list one part under any number of names)
const XML_TOTAL: usize = 32 << 20;
// How long the helper reads a PDF before it answers with the text it has; one it hasn't answered by WAIT is ended (a
// picture or a scanned PDF's pages are read well within it)
const PDF_BUDGET: Duration = Duration::from_secs(10);
const WAIT: Duration = Duration::from_secs(20);
// The most memory a helper may commit (a file that would take more fails, and stays name-only)
const HELPER_MEMORY: usize = 512 << 20;
// Helpers at once, whatever the number of readers: memory stays bounded (HELPER_MEMORY each)
const HELPERS: usize = 2;
// A helper that couldn't start is tried again this long after (Read text's are kept for the session)
const RESTART: Duration = Duration::from_secs(60);
// The preview's PDF page: at most PAGE_WIDE px wide and PAGE_PIXELS in all; a helper silent for PAGE_WAIT is ended
// (under preview.rs's STUCK, so the preview's worker never counts as stuck on it)
const PAGE_WIDE: u32 = 2048;
const PAGE_PIXELS: u32 = 4 << 20;
const PAGE_WAIT: Duration = Duration::from_secs(5);
// Windows' PDF filter ("Reader Search Handler", Windows.Data.Pdf.dll): asked for by its class, so another program's PDF
// filter registered for .pdf (Adobe's) is never loaded
const PDF_FILTER: GUID = GUID::from_u128(0x6C337B26_3E38_4F98_813B_FBA18BAB64F5);

// A file's text: its snippet, and the rest of it (whitespace runs as one space)
#[derive(Debug, Default, PartialEq)]
pub struct Text {
    pub snippet: String,
    pub body: String,
    pub cut: Cut,
}

// A PDF's read cut off, so it has no text yet: its helper was silent past WAIT (starved at idle priority), or the
// indexer stops
#[derive(Debug, Default, PartialEq)]
pub enum Cut {
    #[default]
    No,
    Late,
    Stopped,
}

// The most text kept of a file of this type
pub fn cap(ext: &str) -> usize {
    if rules::prose(ext) {
        PROSE_TEXT
    } else {
        OTHER_TEXT
    }
}

// cancel: a PDF being read is given up (its helper ended) when the indexer stops
pub fn read(path: &str, ext: &str, size: u64, x: &Extractors, cancel: &CancelToken) -> Text {
    if size > MAX_SIZE {
        return Text::default();
    }
    // A file that trips the reader (files' a_readers_panic_ends_the_indexer)
    #[cfg(test)]
    if path.ends_with("rondell-test-panic.txt") {
        panic!("a reader's panic (test)");
    }
    let cap = cap(ext);
    let text = match ext {
        "html" | "htm" => text_file(path, cap).map(|t| html_text(&t)),
        "rtf" => text_file(path, cap * 4).map(|t| rtf_text(&t)),
        "eml" => text_file(path, cap * 2).map(|t| eml_text(&t)),
        _ if rules::text_like(ext) => text_file(path, cap),
        "docx" | "docm" | "xlsx" | "xlsm" | "pptx" | "odt" | "ods" | "odp" | "epub" => office(path, ext, cap),
        "pdf" => match pdf_reply(x.reply(&serde_json::json!({"op": "pdf", "path": path}), cancel), cancel.is_cancelled()) {
            Ok(t) => t,
            Err(cut) => return Text { cut, ..Text::default() },
        },
        _ => None,
    };
    text.map_or_else(Text::default, |t| split(&t, cap))
}

// A PDF's text from its helper's reply (None: none, or the file took the helper down: it stays name-only); Err: the
// read was cut off
fn pdf_reply(reply: Reply, cancelled: bool) -> Result<Option<String>, Cut> {
    match reply {
        Reply::Line(v) => Ok(v.as_str().map(String::from)),
        Reply::Late => Err(Cut::Late),
        Reply::Failed if cancelled => Err(Cut::Stopped),
        Reply::Failed => Ok(None),
    }
}

// A text as the index holds it, up to `cap`: its snippet and the rest
pub fn split(text: &str, cap: usize) -> Text {
    let all = rank::clean(text, cap);
    // The snippet ends at a space, so no word is cut in two
    let mut cut = rank::clean(&all, SNIPPET).len();
    if all.len() > cut && !all[cut..].starts_with(' ') {
        cut = all[..cut].rfind(' ').unwrap_or(cut);
    }
    Text { snippet: all[..cut].to_string(), body: all[cut..].trim_start().to_string(), cut: Cut::No }
}

// A text or code file's text as the index holds it, up to OTHER_TEXT (for an excerpt from where a query's word is)
pub fn read_plain(path: &str) -> String {
    let html = [".html", ".htm"].iter().any(|x| path.to_ascii_lowercase().ends_with(x));
    text_file(path, OTHER_TEXT).map(|t| rank::clean(&if html { html_text(&t) } else { t }, OTHER_TEXT)).unwrap_or_default()
}

// The start of a text file, `max` bytes at most, as text
fn text_file(path: &str, max: usize) -> Option<String> {
    let mut buf = Vec::new();
    File::open(path).ok()?.take(max as u64).read_to_end(&mut buf).ok()?;
    decode(&buf)
}

// A web page's text: no scripts or styles, no markup
fn html_text(html: &str) -> String {
    // (ASCII lowercase keeps every byte where it was)
    let low = html.to_ascii_lowercase();
    let (mut out, mut at) = (String::new(), 0);
    // Where the next of each starts (each found again only once it's behind: a page of many scripts stays linear)
    let next = |t: &str, from: usize| low[from..].find(t).map_or(usize::MAX, |k| from + k);
    let (mut script, mut style) = (next("<script", 0), next("<style", 0));
    loop {
        if script < at {
            script = next("<script", at);
        }
        if style < at {
            style = next("<style", at);
        }
        let start = script.min(style);
        if start == usize::MAX {
            break;
        }
        out.push_str(&html[at..start]);
        let tag = if low[start..].starts_with("<script") { "</script" } else { "</style" };
        let end = low[start..].find(tag).map_or(html.len(), |e| start + e);
        at = low[end..].find('>').map_or(html.len(), |g| end + g + 1);
    }
    out.push_str(&html[at..]);
    xml_text(&out)
}

// RTF's text: control words and the groups that hold no text (fonts, colours, styles, pictures, `{\*…}`) go; \par,
// \line and \tab are spaces, \'hh a Windows-1252 byte, \uN a character (and its fallback is skipped)
pub fn rtf_text(rtf: &str) -> String {
    const HIDDEN: [&str; 8] = ["fonttbl", "colortbl", "stylesheet", "info", "pict", "listtable", "listoverridetable", "themedata"];
    let cs: Vec<char> = rtf.chars().collect();
    let (mut out, mut i, mut skip_to): (String, usize, Option<usize>) = (String::new(), 0, None);
    let mut depth = 0usize;
    let mut fallback = 0usize; // characters still to skip after a \uN
    while i < cs.len() {
        let c = cs[i];
        match c {
            '{' => {
                depth += 1;
                // A group that holds no text: skipped to its end
                if skip_to.is_none() {
                    let word: String = cs[i + 1..].iter().skip_while(|&&c| c == '\\').take_while(|c| c.is_ascii_alphabetic()).collect();
                    if cs.get(i + 1..i + 3) == Some(&['\\', '*'][..]) || (cs.get(i + 1) == Some(&'\\') && HIDDEN.contains(&word.as_str())) {
                        skip_to = Some(depth - 1);
                    }
                }
                i += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if skip_to == Some(depth) {
                    skip_to = None;
                }
                i += 1;
            }
            '\\' => {
                let next = cs.get(i + 1).copied().unwrap_or(' ');
                if next.is_ascii_alphabetic() {
                    let start = i + 1;
                    let mut j = start;
                    while j < cs.len() && cs[j].is_ascii_alphabetic() {
                        j += 1;
                    }
                    let word: String = cs[start..j].iter().collect();
                    let num_start = j;
                    if j < cs.len() && (cs[j] == '-' || cs[j].is_ascii_digit()) {
                        j += 1;
                        while j < cs.len() && cs[j].is_ascii_digit() {
                            j += 1;
                        }
                    }
                    let num: Option<i32> = cs[num_start..j].iter().collect::<String>().parse().ok();
                    if j < cs.len() && cs[j] == ' ' {
                        j += 1;
                    }
                    i = j;
                    if skip_to.is_some() {
                        continue;
                    }
                    match word.as_str() {
                        "par" | "line" | "tab" | "cell" | "row" | "sect" | "page" => out.push(' '),
                        "u" => {
                            if let Some(c) = num.and_then(|n| char::from_u32(if n < 0 { (n + 65536) as u32 } else { n as u32 })) {
                                out.push(c);
                            }
                            fallback = 1;
                        }
                        _ => {}
                    }
                } else if next == '\'' {
                    let hex: String = cs.get(i + 2..i + 4).map(|h| h.iter().collect()).unwrap_or_default();
                    i += 4;
                    if skip_to.is_none() {
                        if fallback > 0 {
                            fallback -= 1;
                        } else if let Ok(b) = u8::from_str_radix(&hex, 16) {
                            out.push(if (0x80..0xA0).contains(&b) { CP1252[(b - 0x80) as usize] } else { b as char });
                        }
                    }
                } else {
                    // \\ \{ \} and the like: the character itself
                    if skip_to.is_none() && matches!(next, '\\' | '{' | '}') {
                        out.push(next);
                    }
                    i += 2;
                }
            }
            '\r' | '\n' => i += 1,
            _ => {
                if skip_to.is_none() {
                    if fallback > 0 {
                        fallback -= 1;
                    } else {
                        out.push(c);
                    }
                }
                i += 1;
            }
        }
    }
    out
}

// A mail's text: its subject and people (encoded words decoded), then its plain-text parts (else its HTML ones) with
// their transfer encoding undone; attachments and other parts are left out
pub fn eml_text(eml: &str) -> String {
    let (head, body) = split_head(eml);
    let mut out = String::new();
    for h in ["subject", "from", "to"] {
        if let Some(v) = header(head, h) {
            out.push_str(&words_decoded(&v));
            out.push('\n');
        }
    }
    let mut plain = Vec::new();
    let mut html = Vec::new();
    parts(head, body, &mut plain, &mut html, 0);
    for p in if plain.is_empty() { html.iter().map(|h| html_text(h)).collect() } else { plain } {
        out.push_str(&p);
        out.push('\n');
    }
    out
}

fn split_head(s: &str) -> (&str, &str) {
    for sep in ["\r\n\r\n", "\n\n"] {
        if let Some(k) = s.find(sep) {
            return (&s[..k], &s[k + sep.len()..]);
        }
    }
    (s, "")
}

// A header's value, its folded lines joined
fn header(head: &str, name: &str) -> Option<String> {
    let mut value: Option<String> = None;
    for line in head.lines() {
        if let Some(v) = value.as_mut() {
            if line.starts_with([' ', '\t']) {
                v.push(' ');
                v.push_str(line.trim());
                continue;
            }
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name) {
                value = Some(v.trim().to_string());
            }
        }
    }
    value
}

// A header's parameter (boundary, charset)
fn param(v: &str, name: &str) -> Option<String> {
    v.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim().trim_matches('"').to_string())
    })
}

fn parts(head: &str, body: &str, plain: &mut Vec<String>, html: &mut Vec<String>, depth: usize) {
    let ctype = header(head, "content-type").unwrap_or_else(|| "text/plain".into());
    let low = ctype.to_ascii_lowercase();
    if low.starts_with("multipart/") {
        let Some(b) = param(&ctype, "boundary").filter(|_| depth < 5) else { return };
        let mark = format!("--{b}");
        for part in body.split(mark.as_str()).skip(1) {
            if part.starts_with("--") {
                break;
            }
            let (h, b) = split_head(part.trim_start_matches(['\r', '\n']));
            parts(h, b, plain, html, depth + 1);
        }
        return;
    }
    let attached = header(head, "content-disposition").is_some_and(|d| d.to_ascii_lowercase().starts_with("attachment"));
    if attached || !(low.starts_with("text/plain") || low.starts_with("text/html")) {
        return;
    }
    let bytes = match header(head, "content-transfer-encoding").map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("base64") => crate::qsguard::base64_decode(body).unwrap_or_default(),
        Some("quoted-printable") => quoted_printable(body),
        _ => body.as_bytes().to_vec(),
    };
    let text = decode(&bytes).unwrap_or_default();
    if low.starts_with("text/html") { html } else { plain }.push(text);
}

fn quoted_printable(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'=' {
            // A soft line break, or a byte in hex
            if b.get(i + 1) == Some(&b'\r') && b.get(i + 2) == Some(&b'\n') {
                i += 3;
                continue;
            }
            if b.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if let Some(v) = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

// A header's encoded words (=?utf-8?B?…?= and =?…?Q?…?=) decoded
fn words_decoded(v: &str) -> String {
    let mut out = String::new();
    let mut rest = v;
    while let Some(k) = rest.find("=?") {
        out.push_str(&rest[..k]);
        let w = &rest[k + 2..];
        let mut f = w.splitn(3, '?');
        let (Some(charset), Some(enc), Some(more)) = (f.next(), f.next(), f.next()) else {
            out.push_str("=?");
            rest = w;
            continue;
        };
        // No end from here on: no later word has one either, so the rest is text (looking again from each `=?` would
        // scan to the end once per word)
        let Some(end) = more.find("?=") else {
            out.push_str("=?");
            rest = w;
            break;
        };
        let text = &more[..end];
        let bytes =
            if enc.eq_ignore_ascii_case("b") { crate::qsguard::base64_decode(text).unwrap_or_default() } else { quoted_printable(&text.replace('_', " ")) };
        out.push_str(&decode(&bytes).unwrap_or_default());
        // The space between two encoded words isn't text; after the last one it is
        let after = &w[charset.len() + enc.len() + 2 + end + 2..];
        rest = if after.trim_start().starts_with("=?") { after.trim_start() } else { after };
    }
    out.push_str(rest);
    out
}

// Windows-1252's 0x80-0x9F (the rest of its upper half is Latin-1)
const CP1252: [char; 32] = [
    '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž', '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜',
    '™', 'š', '›', 'œ', '\u{fffd}', 'ž', 'Ÿ',
];

// The start of a text file as text; None: binary
pub fn decode(b: &[u8]) -> Option<String> {
    let utf16 = |b: &[u8], le: bool| {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        return Some(utf16(rest, true));
    }
    if let Some(rest) = b.strip_prefix(&[0xFE, 0xFF]) {
        return Some(utf16(rest, false));
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    if b.contains(&0) {
        return None;
    }
    match std::str::from_utf8(b) {
        Ok(s) => Some(s.to_string()),
        // Cut inside a character at the end of what was read
        Err(e) if e.error_len().is_none() => Some(String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned()),
        Err(_) => Some(b.iter().map(|&c| if (0x80..0xA0).contains(&c) { CP1252[(c - 0x80) as usize] } else { c as char }).collect()),
    }
}

// The XML parts that hold an Office document's text (an EPUB book's chapters), in reading order, up to `cap` characters
fn office(path: &str, ext: &str, cap: usize) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let entries = builtin::zip::entries(&mut f).ok()?;
    let mut parts: Vec<&builtin::zip::Entry> = match ext {
        "docx" | "docm" => entries.iter().filter(|e| e.name == "word/document.xml").collect(),
        "xlsx" | "xlsm" => entries.iter().filter(|e| e.name == "xl/sharedStrings.xml").collect(),
        "pptx" => entries.iter().filter(|e| e.name.starts_with("ppt/slides/slide") && e.name.ends_with(".xml")).collect(),
        "epub" => entries.iter().filter(|e| [".xhtml", ".html", ".htm"].iter().any(|x| e.name.to_ascii_lowercase().ends_with(x))).collect(),
        _ => entries.iter().filter(|e| e.name == "content.xml").collect(),
    };
    // slide2 before slide10 (a book's chapters by their number too, then their name)
    let number = |n: &str| n.rsplit('/').next().unwrap_or(n).chars().filter(char::is_ascii_digit).collect::<String>().parse::<u32>().unwrap_or(0);
    parts.sort_by(|a, b| number(&a.name).cmp(&number(&b.name)).then(a.name.cmp(&b.name)));
    parts.dedup_by(|a, b| a.name == b.name);
    let (mut text, mut left) = (String::new(), XML_TOTAL);
    for e in parts {
        if left == 0 {
            break;
        }
        // A part that fails may have inflated all it was let
        let Ok(xml) = builtin::zip::read_head(&mut f, e, XML_HEAD.min(left)) else {
            left -= XML_HEAD.min(left);
            continue;
        };
        left -= xml.len();
        let xml = String::from_utf8_lossy(&xml);
        text.push_str(&if ext == "epub" { html_text(&xml) } else { xml_text(&xml) });
        text.push(' ');
        if text.len() > cap * 2 {
            break;
        }
    }
    Some(text)
}

// The text of a document's XML: the markup goes, paragraphs, cells, tabs and breaks become spaces (runs of a word stay
// one word), entities are decoded
pub fn xml_text(xml: &str) -> String {
    const SPACE: [&str; 18] = ["p", "h", "si", "tab", "br", "s", "line-break", "table-cell", "tc", "cr", "div", "li", "td", "th", "tr", "title", "h1", "h2"];
    let mut out = String::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        out.push_str(&entities(&rest[..lt]));
        let Some(gt) = rest[lt..].find('>') else { break };
        let tag = rest[lt + 1..lt + gt].trim_start_matches('/').trim_end_matches('/');
        let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or("");
        let local = name.rsplit(':').next().unwrap_or(name);
        if SPACE.contains(&local) {
            out.push(' ');
        }
        rest = &rest[lt + gt + 1..];
    }
    out
}

fn entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        // A name is at most 9 bytes: looking further would scan to the end once per `&`
        let end = rest.as_bytes()[amp..].iter().take(11).position(|&b| b == b';');
        let Some(end) = end else {
            out.push('&');
            rest = &rest[amp + 1..];
            continue;
        };
        let name = &rest[amp + 1..amp + end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => name
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[amp..=amp + end]),
        }
        rest = &rest[amp + end + 1..];
    }
    out.push_str(rest);
    out
}

// --- The helper process ---

// The exe that runs `--extract`: Rondell itself (a test sets another)
pub static HELPER: OnceLock<PathBuf> = OnceLock::new();

struct Helper {
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
}

#[derive(Default)]
pub struct Slot {
    helper: Option<Helper>,
    failed: Option<Instant>, // when it couldn't start: no PDFs or pictures till RESTART after
}

// The helpers the readers and the indexer's OCR share: a free one, else a wait for the first. Started at idle priority
// (N51), except `waited`'s: a step the user waits on (Read text) must not starve on a busy CPU.
#[derive(Default)]
pub struct Extractors([Mutex<Slot>; HELPERS], bool);

// A helper's answer to a request: its JSON line (a text, null, or false: no OCR recognizer), none in WAIT (it was
// ended), or none at all (it couldn't start, ended, or the indexer stops)
#[derive(Debug, PartialEq)]
pub enum Reply {
    Line(serde_json::Value),
    Late,
    Failed,
}

impl Extractors {
    // A request ({op: pdf | ocr | pdf-ocr, path, langs}) and its answer
    pub fn reply(&self, req: &serde_json::Value, cancel: &CancelToken) -> Reply {
        self.reply_in(req, cancel, WAIT)
    }

    // The same, its helper ended when silent for `wait`
    fn reply_in(&self, req: &serde_json::Value, cancel: &CancelToken, wait: Duration) -> Reply {
        let mut slot = self.0.iter().find_map(|p| p.try_lock().ok()).unwrap_or_else(|| self.0[0].lock().unwrap_or_else(|e| e.into_inner()));
        slot.reply(req, cancel, self.1, wait)
    }

    pub fn waited() -> Self {
        Extractors(Default::default(), true)
    }

    // A helper couldn't start (the OCR doesn't count its files as read then; it asks one at a time, so the others may
    // never have been tried)
    pub fn failed(&self) -> bool {
        self.0.iter().any(|p| p.lock().is_ok_and(|p| p.failed.is_some()))
    }
}

impl Slot {
    fn reply(&mut self, req: &serde_json::Value, cancel: &CancelToken, waited: bool, wait: Duration) -> Reply {
        if self.resting() {
            return Reply::Failed;
        }
        if self.helper.is_none() {
            self.helper = start(waited);
            self.failed = self.helper.is_none().then(Instant::now);
        }
        let Some(h) = self.helper.as_mut() else { return Reply::Failed };
        let sent = writeln!(h.stdin, "{req}").and_then(|_| h.stdin.flush());
        let until = Instant::now() + wait;
        let mut line = None;
        while sent.is_ok() && !cancel.is_cancelled() && Instant::now() < until {
            match h.lines.recv_timeout(Duration::from_millis(250)) {
                Ok(l) => {
                    line = Some(l);
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        match line {
            Some(line) => Reply::Line(serde_json::from_str(&line).unwrap_or_default()),
            // It hung, ended or the indexer stops: the next file gets a new one
            None => {
                self.stop();
                if sent.is_ok() && !cancel.is_cancelled() && Instant::now() >= until {
                    Reply::Late
                } else {
                    Reply::Failed
                }
            }
        }
    }

    // It couldn't start less than RESTART ago: not tried again yet
    fn resting(&self) -> bool {
        self.failed.is_some_and(|t| t.elapsed() < RESTART)
    }

    fn stop(&mut self) {
        if let Some(mut h) = self.helper.take() {
            let _ = h.child.kill();
            let _ = h.child.wait();
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.stop();
    }
}

fn start(waited: bool) -> Option<Helper> {
    let exe = HELPER.get().cloned().or_else(|| std::env::current_exe().ok())?;
    let priority = if waited { NORMAL_PRIORITY_CLASS } else { IDLE_PRIORITY_CLASS };
    let mut child = Command::new(exe)
        .arg("--extract")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0 | priority.0)
        .spawn()
        .map_err(|e| crate::log(&format!("file search: the extraction helper didn't start: {e}")))
        .ok()?;
    // It ends with Rondell, crash included, and a file can't make it take all the memory
    let tied = job()
        .ok_or_else(|| "no job object".to_string())
        .and_then(|j| unsafe { AssignProcessToJobObject(j, HANDLE(child.as_raw_handle())) }.map_err(|e| e.message()));
    if let Err(e) = tied {
        crate::log(&format!("file search: the extraction helper can't be tied to Rondell ({e})"));
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let (stdin, stdout) = (child.stdin.take()?, child.stdout.take()?);
    let (tx, lines) = mpsc::channel();
    spawn_job("extraction helper", move || {
        for line in std::io::BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    Some(Helper { child, stdin, lines })
}

// The helpers' job object: it kills a helper when Rondell's handle closes (Rondell exits or crashes) and limits its
// memory; never closed before that. One that couldn't be made isn't kept: the next helper's start tries again.
static JOB: OnceLock<usize> = OnceLock::new();

fn job() -> Option<HANDLE> {
    if let Some(h) = JOB.get() {
        return Some(HANDLE(*h as _));
    }
    let made = unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = HELPER_MEMORY;
        let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        if SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, size).is_err() {
            let _ = CloseHandle(job);
            return None;
        }
        job
    };
    // Two first starts at once: one job is kept, the other closed (no helper is in it yet)
    if JOB.set(made.0 as usize).is_err() {
        let _ = unsafe { CloseHandle(made) };
    }
    JOB.get().map(|h| HANDLE(*h as _))
}

// The CPU time the helpers have used, ended ones too (100 ns): indexing's, not another program's (gate.rs)
pub fn helpers_cpu() -> u64 {
    let Some(h) = JOB.get() else { return 0 };
    let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    let size = std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32;
    match unsafe { QueryInformationJobObject(Some(HANDLE(*h as _)), JobObjectBasicAccountingInformation, &mut info as *mut _ as _, size, None) } {
        Ok(()) => (info.TotalUserTime + info.TotalKernelTime).max(0) as u64,
        Err(_) => 0,
    }
}

// Why Read text (or Find on screen by text) got no text
#[derive(Debug, PartialEq)]
pub enum PictureError {
    NoRecognizer, // no OCR language is installed
    Unreadable,   // the picture couldn't be decoded
    NoAnswer,     // the helper didn't start, ended or took too long
}

// The helpers of Read text, Find on screen by text and the preview's PDF page: at normal priority (the user waits on
// them), started on the first use and kept for the next
static READERS: OnceLock<Extractors> = OnceLock::new();

// Read text (engine): a picture's text by the helper (OCR stays there, N53), the picture handed over its pipe in base64
// (never a file: N42)
pub fn picture_text(bytes: &[u8], langs: &[String], cancel: &CancelToken) -> Result<String, PictureError> {
    let req = serde_json::json!({"op": "ocr-picture", "data": crate::core::answers::disk::base64(bytes), "langs": langs});
    match READERS.get_or_init(Extractors::waited).reply(&req, cancel) {
        Reply::Line(serde_json::Value::String(t)) => Ok(t),
        Reply::Line(serde_json::Value::Bool(false)) => Err(PictureError::NoRecognizer),
        Reply::Line(_) => Err(PictureError::Unreadable),
        Reply::Late | Reply::Failed => Err(PictureError::NoAnswer),
    }
}

// Find on screen by text (engine): a picture's words and their boxes in its px, read as picture_text's (never logged:
// they're the screen's text)
pub fn picture_words(bytes: &[u8], langs: &[String], cancel: &CancelToken) -> Result<Vec<OcrWord>, PictureError> {
    let req = serde_json::json!({"op": "ocr-words", "data": crate::core::answers::disk::base64(bytes), "langs": langs});
    match words_reply(&req, cancel) {
        Reply::Line(serde_json::Value::Array(words)) => Ok(words.iter().filter_map(word_of).collect()),
        Reply::Line(serde_json::Value::Bool(false)) => Err(PictureError::NoRecognizer),
        Reply::Line(_) => Err(PictureError::Unreadable),
        Reply::Late | Reply::Failed => Err(PictureError::NoAnswer),
    }
}

// The Find files preview's PDF page by the helper (rendering loads the graphics driver, N53): the first page `width`
// px wide, premultiplied RGBA, its width, height and the page count; None: it can't be opened or the helper failed
pub fn pdf_page(path: &str, width: u32) -> Option<(Vec<u8>, u32, u32, u32)> {
    let req = serde_json::json!({"op": "pdf-page", "path": path, "width": width});
    match READERS.get_or_init(Extractors::waited).reply_in(&req, &CancelToken::new(), PAGE_WAIT) {
        Reply::Line(v) => page_of(&v),
        Reply::Late | Reply::Failed => None,
    }
}

// A page on the helper's pipe ({data, width, height, pages}), its pixels held to the size it says and that to the caps
// (the helper read a file anyone could have put there)
fn page_of(v: &serde_json::Value) -> Option<(Vec<u8>, u32, u32, u32)> {
    let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
    let (w, h, pages) = (n("width")?, n("height")?, n("pages")?);
    if !(1..=PAGE_WIDE).contains(&w) || !(1..=(4 * w).min(PAGE_PIXELS / w)).contains(&h) {
        return None;
    }
    let px = crate::qsguard::base64_decode(v["data"].as_str()?)?;
    (px.len() == (w * h * 4) as usize).then_some((px, w, h, pages))
}

#[cfg(not(test))]
fn words_reply(req: &serde_json::Value, cancel: &CancelToken) -> Reply {
    READERS.get_or_init(Extractors::waited).reply(req, cancel)
}

// A test binary can't be the helper (it has no `--extract`): a test's words come from the helper's own loop, in-process
#[cfg(test)]
fn words_reply(req: &serde_json::Value, _cancel: &CancelToken) -> Reply {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut out = Vec::new();
    serve(format!("{req}\n").as_bytes(), &mut out);
    Reply::Line(serde_json::from_slice(&out).unwrap_or_default())
}

// A word on the helper's pipe: {text, line, x, y, w, h}
fn word_json(w: &OcrWord) -> serde_json::Value {
    serde_json::json!({"text": w.text, "line": w.line, "x": w.x, "y": w.y, "w": w.w, "h": w.h})
}

fn word_of(v: &serde_json::Value) -> Option<OcrWord> {
    let n = |k: &str| v[k].as_f64().map(|n| n as f32);
    Some(OcrWord { text: v["text"].as_str()?.to_string(), line: v["line"].as_u64()? as u32, x: n("x")?, y: n("y")?, w: n("w")?, h: n("h")? })
}

// `rondell.exe --extract`: reads a request per line on stdin ({op, path, langs}: pdf, a PDF's text; ocr, a picture's;
// pdf-ocr, a scanned PDF's first pages', read in the first of `langs` that has a recognizer; ocr-picture: {data}, a
// picture's bytes in base64, Read text's, which is never a file; ocr-words: the same, Find on screen by text's, its
// words; pdf-page: {path, width}, the preview's PDF page), answers each with a JSON line, the text (ocr-words: an array
// of words; pdf-page: {data, width, height, pages}) or null (false: no OCR recognizer is installed, nothing was read);
// ends when stdin closes
pub fn extract_helper() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    serve(std::io::stdin().lock(), &mut std::io::stdout());
}

// The helper's loop: a request line in, an answer line out (a test runs it on buffers)
fn serve(input: impl BufRead, out: &mut impl Write) {
    for line in input.lines() {
        let Ok(line) = line else { break };
        let req: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        let (path, langs) = (req["path"].as_str().unwrap_or(""), serde_json::from_value::<Vec<String>>(req["langs"].clone()).unwrap_or_default());
        let op = req["op"].as_str().unwrap_or("");
        let answer = if op.contains("ocr") && !super::ocr::has_engine(&langs) {
            serde_json::Value::Bool(false)
        } else if op == "ocr-words" {
            let words = req["data"].as_str().and_then(crate::qsguard::base64_decode).and_then(|b| super::ocr::picture_words(&b, &langs));
            words.map_or(serde_json::Value::Null, |w| serde_json::Value::Array(w.iter().map(word_json).collect()))
        } else if op == "pdf-page" {
            let width = req["width"].as_u64().map_or(0, |w| w.min(PAGE_WIDE.into()) as u32);
            page_pixels(path, width).map_or(
                serde_json::Value::Null,
                |(px, w, h, pages)| serde_json::json!({"data": crate::core::answers::disk::base64(&px), "width": w, "height": h, "pages": pages}),
            )
        } else {
            serde_json::Value::from(match op {
                "pdf" => pdf_text(path),
                "ocr" => super::ocr::image_text(path, &langs),
                "pdf-ocr" => super::ocr::pdf_text(path, &langs),
                "ocr-picture" => req["data"].as_str().and_then(crate::qsguard::base64_decode).and_then(|b| super::ocr::picture_text(&b, &langs)),
                _ => None,
            })
        };
        if writeln!(out, "{answer}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

// The helper's pdf-page: a PDF's first page `width` px wide (1..PAGE_WIDE), its height at most 4 times that and
// PAGE_PIXELS in all, premultiplied RGBA, and its page count; None: it can't be opened (encrypted, broken)
fn page_pixels(path: &str, width: u32) -> Option<(Vec<u8>, u32, u32, u32)> {
    let width = width.clamp(1, PAGE_WIDE);
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let file: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(PCWSTR(wide.as_ptr()), FileAccessMode::Read.0 as u32) }.ok()?;
    let doc = PdfDocument::LoadFromStreamAsync(&file).ok()?.join().ok()?;
    let pages = doc.PageCount().ok()?;
    let page = doc.GetPage(0).ok()?;
    let size = page.Size().ok()?;
    let k = width as f32 / size.Width.max(1.0);
    let opts = PdfPageRenderOptions::new().ok()?;
    opts.SetDestinationWidth(width).ok()?;
    opts.SetDestinationHeight(((size.Height * k) as u32).clamp(1, (4 * width).min(PAGE_PIXELS / width))).ok()?;
    let png = InMemoryRandomAccessStream::new().ok()?;
    page.RenderWithOptionsToStreamAsync(&png, &opts).ok()?.join().ok()?;
    let stream: IRandomAccessStream = png.cast().ok()?;
    stream.Seek(0).ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let (w, h) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Premultiplied,
            &BitmapTransform::new().ok()?,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()?
        .DetachPixelData()
        .ok()?;
    (data.len() == (w * h * 4) as usize).then(|| (data.to_vec(), w, h, pages))
}

fn pdf_text(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let filter: IFilter = CoCreateInstance(&PDF_FILTER, None, CLSCTX_INPROC_SERVER).ok()?;
        // It reads a stream (IInitializeWithStream), not a path
        let stream = SHCreateStreamOnFileEx(PCWSTR(wide.as_ptr()), (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None).ok()?;
        filter.cast::<IInitializeWithStream>().ok()?.Initialize(&stream, STGM_READ.0).ok()?;
        let mut flags = 0u32;
        if filter.Init((IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_HARD_LINE_BREAKS.0) as u32, &[], &mut flags) < 0 {
            return None;
        }
        // Up to PROSE_TEXT, for PDF_BUDGET at most: then what it has
        let until = Instant::now() + PDF_BUDGET;
        let mut text: Vec<u16> = Vec::new();
        let mut buf = vec![0u16; 4096];
        while text.len() < PROSE_TEXT && Instant::now() < until {
            let mut chunk = STAT_CHUNK::default();
            if filter.GetChunk(&mut chunk) < 0 {
                break;
            }
            if chunk.flags != CHUNK_TEXT {
                continue;
            }
            while text.len() < PROSE_TEXT {
                let mut n = buf.len() as u32;
                let hr = filter.GetText(&mut n, PWSTR(buf.as_mut_ptr()));
                if hr < 0 {
                    break;
                }
                // A chunk's text may come in several pieces: a word can run across them
                text.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
                if hr == FILTER_S_LAST_TEXT.0 {
                    break;
                }
            }
            text.push(b' ' as u16);
        }
        Some(String::from_utf16_lossy(&text))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn text_files_in_their_encodings() {
        assert_eq!(decode("Reçu café".as_bytes()).as_deref(), Some("Reçu café"));
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'h', b'i']).as_deref(), Some("hi"));
        assert_eq!(decode(&[0xFF, 0xFE, b'h', 0, b'i', 0]).as_deref(), Some("hi"), "UTF-16 with a BOM");
        assert_eq!(decode(b"\xd6l \x80 5").as_deref(), Some("Öl € 5"), "Windows-1252");
        assert_eq!(decode(b"MZ\x90\x00\x03"), None, "binary");
        // What was read can end inside a character
        let mut b = "ab".as_bytes().to_vec();
        b.extend_from_slice(&"ö".as_bytes()[..1]);
        assert_eq!(decode(&b).as_deref(), Some("ab"));
    }

    #[test]
    fn office_xml_as_text() {
        let docx = r#"<w:document><w:body><w:p><w:r><w:t>Miet</w:t></w:r><w:r><w:t xml:space="preserve">vertrag &amp; Anlagen</w:t></w:r></w:p><w:p><w:r><w:t>Seite</w:t><w:tab/><w:t>2</w:t></w:r></w:p></w:body></w:document>"#;
        assert_eq!(rank::clean(&xml_text(docx), 100), "Mietvertrag & Anlagen Seite 2");
        let xlsx = "<sst><si><t>Budget</t></si><si><t>Q1 f&#252;r caf&#xE9;</t></si></sst>";
        assert_eq!(rank::clean(&xml_text(xlsx), 100), "Budget Q1 für café");
        assert_eq!(entities("a & b &bogus; &#xZZ;"), "a & b &bogus; &#xZZ;");
    }

    // A file of open entities or encoded words is read in one pass: each scan for an end stops a few bytes on (a scan to
    // the end per `&` or `=?` held a reader for minutes)
    #[test]
    fn unended_entities_and_encoded_words_are_linear() {
        let t = std::time::Instant::now();
        let amps = "&".repeat(1 << 20);
        assert_eq!(entities(&amps), amps);
        let words = "=?a?b?c".repeat(200_000);
        assert_eq!(words_decoded(&words), words);
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        // Encoded words still decode, two in a row with no space between them
        assert_eq!(words_decoded("Re: =?utf-8?B?Q2Fmw6k=?= =?iso-8859-1?Q?f=FCr?= x"), "Re: Caféfür x");
        // One long unfolded word (a CJK subject from a mailer that doesn't fold) is still one word
        let subject = "東京の会議".repeat(30);
        let long = format!("=?UTF-8?B?{}?=", crate::core::answers::disk::base64(subject.as_bytes()));
        assert!(long.len() > 500);
        assert_eq!(words_decoded(&long), subject);
    }

    // An Office file's ZIP lists one inflating part under many names: each name is read once, and all of them together
    // inflate at most XML_TOTAL (a few KB of file inflated gigabytes)
    #[test]
    fn an_office_file_inflates_its_parts_once_and_within_a_budget() {
        let part = "<a:t>w</a:t>".repeat(XML_HEAD / 12 / 8);
        let body = miniz_oxide::deflate::compress_to_vec(part.as_bytes(), 6);
        let mut z = Vec::new();
        z.extend(0x0403_4b50u32.to_le_bytes());
        z.extend([20, 0, 0, 0, 8, 0]);
        z.extend([0; 8]);
        z.extend((body.len() as u32).to_le_bytes());
        z.extend((part.len() as u32).to_le_bytes());
        z.extend(1u16.to_le_bytes());
        z.extend([0, 0]);
        z.extend(b"x");
        z.extend(&body);
        let at = z.len() as u32;
        // 400 directory records, every one pointing at the one entry: 200 slide names, then one name 200 times
        let names: Vec<String> = (0..200).map(|i| format!("ppt/slides/slide{i}.xml")).chain((0..200).map(|_| "ppt/slides/slide0.xml".into())).collect();
        let mut dir = Vec::new();
        for name in &names {
            dir.extend(0x0201_4b50u32.to_le_bytes());
            dir.extend([20, 0, 20, 0, 0, 0, 8, 0]);
            dir.extend([0; 8]);
            dir.extend((body.len() as u32).to_le_bytes());
            dir.extend((part.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0; 12]);
            dir.extend(0u32.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        z.extend(&dir);
        z.extend(0x0605_4b50u32.to_le_bytes());
        z.extend([0; 4]);
        z.extend((names.len() as u16).to_le_bytes());
        z.extend((names.len() as u16).to_le_bytes());
        z.extend((dir.len() as u32).to_le_bytes());
        z.extend(at.to_le_bytes());
        z.extend([0, 0]);
        let file = std::env::temp_dir().join(format!("rondell-files-quine-{}.pptx", std::process::id()));
        std::fs::write(&file, z).unwrap();
        let text = office(file.to_str().unwrap(), "pptx", usize::MAX / 4).unwrap();
        let _ = std::fs::remove_file(&file);
        // Each part gives one "w " per 12 bytes of XML
        assert!(text.len() <= XML_TOTAL / 12 * 2 + 2, "{} bytes of text: parts inflated past XML_TOTAL", text.len());
        assert!(text.len() >= part.len() / 12 * 2, "the first part is read");
    }

    // A one-page PDF with this line in 18 pt Helvetica (ocr.rs's a_scanned_pdf and indexer.rs's test use it too)
    pub fn one_page_pdf(line: &str) -> String {
        let stream = format!("BT /F1 18 Tf 50 750 Td ({line}) Tj ET");
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut at = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            at.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
        }
        let xref = pdf.len();
        pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
        for a in at {
            pdf.push_str(&format!("{a:010} 00000 n \n"));
        }
        pdf.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1));
        pdf
    }

    // Windows' PDF filter, as the helper process runs it, on a one-page PDF written here
    #[test]
    fn a_pdfs_text() {
        let file = std::env::temp_dir().join(format!("rondell-files-pdf-{}.pdf", std::process::id()));
        std::fs::write(&file, one_page_pdf("Invoice for the electrician")).unwrap();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        assert_eq!(pdf_text(file.to_str().unwrap()).map(|t| rank::clean(&t, 100)).as_deref(), Some("Invoice for the electrician"));
        assert_eq!(pdf_text("C:\\no such file.pdf"), None);
        let _ = std::fs::remove_file(&file);
    }

    // A PDF helper's reply: a text or none is the file's; silent past WAIT or stopped, the read is cut off (read again
    // later); a helper the file took down leaves it name-only
    #[test]
    fn what_a_reply_does_to_a_pdf() {
        assert_eq!(pdf_reply(Reply::Line("Invoice".into()), false), Ok(Some("Invoice".into())));
        assert_eq!(pdf_reply(Reply::Line(serde_json::Value::Null), false), Ok(None));
        assert_eq!(pdf_reply(Reply::Late, false), Err(Cut::Late));
        assert_eq!(pdf_reply(Reply::Failed, true), Err(Cut::Stopped));
        assert_eq!(pdf_reply(Reply::Failed, false), Ok(None), "it took its helper down");
    }

    // A helper that couldn't start rests RESTART, then is tried again (Read text's live for the session); the OCR still
    // hears it failed
    #[test]
    fn a_failed_start_is_tried_again_later() {
        let mut slot = Slot { helper: None, failed: Some(Instant::now()) };
        assert_eq!(slot.reply(&serde_json::json!({}), &CancelToken::new(), true, WAIT), Reply::Failed);
        assert!(slot.helper.is_none() && slot.resting(), "not started again at once");
        slot.failed = Instant::now().checked_sub(RESTART + Duration::from_secs(1));
        assert!(slot.failed.is_some() && !slot.resting(), "tried again after RESTART");
        let x = Extractors::default();
        x.0[1].lock().unwrap().failed = slot.failed;
        assert!(x.failed());
    }

    #[test]
    fn an_office_file_and_a_big_one() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-text-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        // A docx is a zip with word/document.xml (deflated); write one with the runtime zip's layout
        let xml = format!(
            "<w:document><w:body><w:p><w:r><w:t>Invoice for the electrician</w:t></w:r></w:p>{}</w:body></w:document>",
            "<w:p><w:r><w:t>more</w:t></w:r></w:p>".repeat(20000)
        );
        let body = miniz_oxide::deflate::compress_to_vec(xml.as_bytes(), 6);
        let name = b"word/document.xml";
        let mut z = Vec::new();
        z.extend(0x0403_4b50u32.to_le_bytes());
        z.extend([20, 0, 0, 0, 8, 0]);
        z.extend([0; 8]);
        z.extend((body.len() as u32).to_le_bytes());
        z.extend((xml.len() as u32).to_le_bytes());
        z.extend((name.len() as u16).to_le_bytes());
        z.extend([0, 0]);
        z.extend(name);
        z.extend(&body);
        let at = z.len() as u32;
        let mut dir = Vec::new();
        dir.extend(0x0201_4b50u32.to_le_bytes());
        dir.extend([20, 0, 20, 0, 0, 0, 8, 0]);
        dir.extend([0; 8]);
        dir.extend((body.len() as u32).to_le_bytes());
        dir.extend((xml.len() as u32).to_le_bytes());
        dir.extend((name.len() as u16).to_le_bytes());
        dir.extend([0; 12]);
        dir.extend(0u32.to_le_bytes());
        dir.extend(name);
        z.extend(&dir);
        z.extend(0x0605_4b50u32.to_le_bytes());
        z.extend([0; 4]);
        z.extend(1u16.to_le_bytes());
        z.extend(1u16.to_le_bytes());
        z.extend((dir.len() as u32).to_le_bytes());
        z.extend(at.to_le_bytes());
        z.extend([0, 0]);
        let doc = tmp.join("a.docx");
        std::fs::write(&doc, z).unwrap();
        let (pdf, c) = (Extractors::default(), CancelToken::new());
        let t = read(doc.to_str().unwrap(), "docx", 1000, &pdf, &c);
        assert!(t.snippet.starts_with("Invoice for the electrician more more") && t.snippet.chars().count() <= SNIPPET, "{}", t.snippet.len());
        // The whole document: 20,000 "more" past the snippet (a long docx is read to its end)
        assert_eq!(t.body.split(' ').count() + t.snippet.split(' ').count(), 20004, "the rest is the body");
        assert_eq!(read(doc.to_str().unwrap(), "docx", MAX_SIZE + 1, &pdf, &c), Text::default(), "over 50 MB: name only");
        std::fs::write(tmp.join("n.txt"), "Shopping list:\n\n  milk\n  bread").unwrap();
        assert_eq!(read(tmp.join("n.txt").to_str().unwrap(), "txt", 30, &pdf, &c).snippet, "Shopping list: milk bread");
        assert_eq!(read(tmp.join("n.txt").to_str().unwrap(), "zip", 30, &pdf, &c), Text::default(), "other types: none");
        // Code past the snippet is read up to OTHER_TEXT
        std::fs::write(tmp.join("a.rs"), format!("fn main() {{}}\n{}// the needle\n{}", "x ".repeat(2000), "y ".repeat(200_000))).unwrap();
        let code = read(tmp.join("a.rs").to_str().unwrap(), "rs", 500_000, &pdf, &c);
        assert!(code.body.contains("needle") && code.snippet.len() + code.body.len() <= OTHER_TEXT + 1, "{}", code.body.len());
        std::fs::write(tmp.join("p.html"), "<html><head><style>p{color:red}</style><script>var x = '<p>no</p>';</script><title>Trip</title></head><body><p>Ferry at&nbsp;16:40</p><SCRIPT>hidden()</SCRIPT></body></html>").unwrap();
        assert_eq!(
            read(tmp.join("p.html").to_str().unwrap(), "html", 200, &pdf, &c).snippet,
            "Trip Ferry at 16:40",
            "a web page: no markup, scripts or styles"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Read text's request through the helper's loop: a picture's bytes in base64 on one line, its text back on one line
    // (null: not a picture). Each language where Windows has its recognizer (the output says which didn't run)
    #[test]
    fn a_picture_over_the_pipe() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let bmp = std::env::temp_dir().join(format!("rondell-pipe-ocr-{}.bmp", std::process::id()));
        let ask = |req: serde_json::Value| -> serde_json::Value {
            let mut out = Vec::new();
            serve(format!("{req}\n").as_bytes(), &mut out);
            let line = String::from_utf8(out).unwrap();
            assert_eq!(line.matches('\n').count(), 1, "one answer line");
            serde_json::from_str(&line).unwrap()
        };
        let read = |text: &str, lang: &str| {
            super::super::ocr::tests::picture_of(text, &bmp);
            let data = crate::core::answers::disk::base64(&std::fs::read(&bmp).unwrap());
            ask(serde_json::json!({"op": "ocr-picture", "data": data, "langs": [lang]})).as_str().map(|t| rank::clean(t, 1000).to_lowercase())
        };
        if super::super::ocr::has_engine(&["en".to_string()]) {
            assert_eq!(ask(serde_json::json!({"op": "ocr-picture", "data": "bm90IGEgcGljdHVyZQ==", "langs": ["en"]})), serde_json::Value::Null);
        }
        for (lang, text) in [("en", "Invoice for the electrician"), ("ru", "Счёт за электрика"), ("ja", "東京駅の切符")] {
            if !super::super::ocr::engine_language(&[lang.to_string()]).is_some_and(|l| l.starts_with(lang)) {
                println!("a_picture_over_the_pipe: no {lang} recognizer on this PC, not run");
                continue;
            }
            let got = read(text, lang).unwrap_or_default();
            assert!(got.replace(' ', "").contains(&text.to_lowercase().replace(' ', "")), "{lang}: {got}");
        }
        let _ = std::fs::remove_file(&bmp);
    }

    // Find on screen by text's request through the helper's loop: its words with their boxes, an array on one line
    #[test]
    fn words_over_the_pipe() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let ask = |req: serde_json::Value| -> serde_json::Value {
            let mut out = Vec::new();
            serve(format!("{req}\n").as_bytes(), &mut out);
            serde_json::from_str(&String::from_utf8(out).unwrap()).unwrap()
        };
        if !super::super::ocr::has_engine(&["en".to_string()]) {
            assert_eq!(ask(serde_json::json!({"op": "ocr-words", "data": "", "langs": ["en"]})), serde_json::Value::Bool(false));
            println!("words_over_the_pipe: no recognizer on this PC, not run");
            return;
        }
        let bmp = std::env::temp_dir().join(format!("rondell-pipe-words-{}.bmp", std::process::id()));
        super::super::ocr::tests::picture_of("Invoice electrician", &bmp);
        let data = crate::core::answers::disk::base64(&std::fs::read(&bmp).unwrap());
        let _ = std::fs::remove_file(&bmp);
        let got = ask(serde_json::json!({"op": "ocr-words", "data": data, "langs": ["en"]}));
        let words: Vec<OcrWord> = got.as_array().unwrap_or_else(|| panic!("{got}")).iter().filter_map(word_of).collect();
        assert_eq!(words.iter().map(|w| w.text.to_lowercase()).collect::<Vec<_>>(), ["invoice", "electrician"], "{got}");
        assert!(words.iter().all(|w| w.line == 0 && w.x > 30.0 && w.y > 150.0 && w.w > 50.0 && w.h > 15.0), "{words:?}");
        assert_eq!(word_of(&word_json(&words[1])).as_ref(), Some(&words[1]));
        assert_eq!(ask(serde_json::json!({"op": "ocr-words", "data": "bm90IGEgcGljdHVyZQ==", "langs": ["en"]})), serde_json::Value::Null);
    }

    // The preview's request through the helper's loop: a PDF's first page, premultiplied RGBA in base64 on one line, and
    // its page count. Run by hand (cargo test a_pdf_page_over_the_pipe -- --ignored): a rendered page can crash the test
    // process as it exits (ocr.rs picture_of).
    #[test]
    #[ignore]
    fn a_pdf_page_over_the_pipe() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let file = std::env::temp_dir().join(format!("rondell-pipe-page-{}.pdf", std::process::id()));
        std::fs::write(&file, one_page_pdf("Invoice for the electrician")).unwrap();
        let ask = |req: serde_json::Value| -> serde_json::Value {
            let mut out = Vec::new();
            serve(format!("{req}\n").as_bytes(), &mut out);
            let line = String::from_utf8(out).unwrap();
            assert_eq!(line.matches('\n').count(), 1, "one answer line");
            serde_json::from_str(&line).unwrap()
        };
        let got = ask(serde_json::json!({"op": "pdf-page", "path": file.to_str().unwrap(), "width": 300}));
        let _ = std::fs::remove_file(&file);
        assert!(got.is_object(), "no page: {}", got.to_string().chars().take(200).collect::<String>());
        // 612 x 792 pt at 300 px wide
        assert_eq!((&got["width"], &got["height"], &got["pages"]), (&300.into(), &388.into(), &1.into()));
        let px = got["data"].as_str().and_then(crate::qsguard::base64_decode).unwrap();
        assert_eq!(px.len(), 300 * 388 * 4);
        assert!(px.chunks(4).all(|p| p[3] == 255) && px.chunks(4).any(|p| p[0] < 128), "an opaque page with dark text");
        assert_eq!(page_of(&got).map(|(_, w, h, pages)| (w, h, pages)), Some((300, 388, 1)));
        assert_eq!(ask(serde_json::json!({"op": "pdf-page", "path": "C:\\no such file.pdf", "width": 300})), serde_json::Value::Null);
    }

    // Rondell takes a helper's page only at the size it says, within the caps
    #[test]
    fn what_a_page_reply_holds() {
        let page = |w: u32, h: u32, bytes: usize| serde_json::json!({"data": crate::core::answers::disk::base64(&vec![255; bytes]), "width": w, "height": h, "pages": 3});
        assert_eq!(page_of(&page(4, 5, 80)).map(|(px, w, h, pages)| (px.len(), w, h, pages)), Some((80, 4, 5, 3)));
        assert_eq!(page_of(&page(4, 5, 79)), None, "fewer pixels than it says");
        assert_eq!(page_of(&page(4, 17, 4 * 17 * 4)), None, "over 4 times its width");
        assert_eq!(page_of(&page(PAGE_WIDE + 1, 1, (PAGE_WIDE as usize + 1) * 4)), None, "over PAGE_WIDE");
        assert_eq!(page_of(&page(2048, 2049, 0)), None, "over PAGE_PIXELS");
        assert_eq!(page_of(&page(0, 0, 0)), None);
        assert_eq!(page_of(&serde_json::Value::Null), None);
    }

    #[test]
    fn rtf_and_mail_as_text() {
        let rtf = r"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\colortbl;\red0\green0\blue0;}{\*\generator Word;}\f0\fs24 Mietvertrag f\'fcr \b Hauptstra\'dfe\b0\par Preis: 9#u8364? 850 EUR\par\tab Ende \{ok\}}".replace('#', &char::from(92u8).to_string());
        assert_eq!(rank::clean(&rtf_text(&rtf), 200), "Mietvertrag für Hauptstraße Preis: 9€ 850 EUR Ende {ok}");
        let eml = "From: =?utf-8?B?QW5uYSBCZXJn?= <anna@example.com>\r\nTo: lukas@example.com\r\nSubject: =?iso-8859-1?Q?Kaution_zur=FCck?=\r\nContent-Type: multipart/alternative; boundary=\"b1\"\r\n\r\n--b1\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHallo Lukas! Die Kaution f=C3=BCr Mai, 1.500 EUR: w=\r\nann kommt sie?\r\n--b1\r\nContent-Type: text/html\r\n\r\n<p>Hallo</p>\r\n--b1\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=a.pdf\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0x\r\n--b1--\r\n";
        assert_eq!(
            rank::clean(&eml_text(eml), 300),
            "Kaution zurück Anna Berg <anna@example.com> lukas@example.com Hallo Lukas! Die Kaution für Mai, 1.500 EUR: wann kommt sie?"
        );
        // Only HTML: its text
        let html = "Subject: Hi\n\n";
        assert_eq!(rank::clean(&eml_text(html), 100), "Hi");
        let h = "Subject: Order\nContent-Type: text/html\nContent-Transfer-Encoding: base64\n\nPHA+T3JkZXIgNDgyMTM8L3A+\n";
        assert_eq!(rank::clean(&eml_text(h), 100), "Order Order 48213");
    }
}
