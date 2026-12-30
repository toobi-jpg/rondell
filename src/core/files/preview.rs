// The Find files bar's preview panel (docs/find-files.md, The preview): the picked row as it looks, made on a
// worker of its own (MTA; one at a time, and of what's asked meanwhile only the latest waits) and sent as
// CoreMsg::FindPreview for the bar and pick it was asked for, so the bar drops a stale one and typing never waits. A
// file or folder that reading could fetch (thumbs::may_fetch: a cloud placeholder, an offline file, a link, a network
// file) is never read: it gets Look::Icon. Pictures and other files with a thumbnail handler come from the shell, as
// their icons do; a PDF's first page from the extraction helper (text::pdf_page, N53). A worker stuck on one file for
// STUCK (a hung shell handler) is left to it: that file isn't read again this session and a fresh worker takes the rest.
use std::{
    fs::File,
    io::Read,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

use slint::{Rgba8Pixel, SharedPixelBuffer};
use windows::{
    core::{GUID, HSTRING},
    Win32::{
        Foundation::PROPERTYKEY,
        System::Com::{CoInitializeEx, IBindCtx, COINIT_MULTITHREADED},
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY},
    },
};

use super::{browse, query, rules, text, thumbs, Latest};
use crate::{
    core::{send, spawn_job, BarId, CoreMsg},
    pure,
};

// What the panel shows
pub enum Look {
    Picture { pixels: SharedPixelBuffer<Rgba8Pixel>, line: String }, // a picture (line: its size · when it was taken) or a file's thumbnail
    Page { pixels: SharedPixelBuffer<Rgba8Pixel>, pages: u32 },      // a PDF's first page
    Lines(Vec<String>),                                              // a text's lines from just before the query's first word
    Entries(Vec<(String, String)>),                                  // a folder's first entries: name, kind
    Icon,                                                            // only the row's icon
}

// One preview asked for: the bar, its pick's number (App's), the row's file (a folder?), the query's words, the image
// box (px)
pub struct Ask {
    pub bar: BarId,
    pub seq: u64,
    pub path: PathBuf,
    pub folder: bool,
    pub terms: Vec<String>,
    pub px: (u32, u32),
}

// A text's lines shown, each at most LINE characters; a folder's entries
const LINES: usize = 40;
const LINE: usize = 160;
const ENTRIES: usize = 14;
// A text is read this far for its lines
const TEXT_MAX: u64 = 256 * 1024;
const STUCK: Duration = Duration::from_secs(10);

static ASKED: Mutex<Latest<Ask>> = Mutex::new(Latest::new());

// The file a worker reads and since when; the files a worker was stuck on
struct Work {
    on: Option<(Instant, PathBuf)>,
    hung: Vec<PathBuf>,
}

static WORK: Mutex<Work> = Mutex::new(Work { on: None, hung: Vec::new() });

fn work() -> std::sync::MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn request(ask: Ask) {
    let lock = || ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if !lock().put(ask) {
        // A worker runs: it takes this one next, unless it's stuck
        let mut w = work();
        let Some((_, path)) = w.on.take_if(|(since, _)| since.elapsed() >= STUCK) else { return };
        w.hung.push(path);
    }
    let started = spawn_job("file preview", move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            // Its own statement, so the lock isn't held while it reads
            let next = lock().take();
            let Some(a) = next else { break };
            work().on = Some((Instant::now(), a.path.clone()));
            let look = catch_unwind(AssertUnwindSafe(|| look(&a))).unwrap_or(Look::Icon);
            work().on = None;
            send(CoreMsg::FindPreview { bar: a.bar, seq: a.seq, look });
        }
    });
    // No worker: it's dropped, and the next ask starts one
    if !started {
        lock().take();
    }
}

fn look(a: &Ask) -> Look {
    let p = a.path.to_string_lossy();
    if thumbs::may_fetch(&p) || work().hung.contains(&a.path) {
        return Look::Icon;
    }
    // A folder's listing comes from its entries: nothing in it is opened
    if a.folder {
        let entries = browse(&a.path, "").unwrap_or_default();
        return Look::Entries(entries.into_iter().take(ENTRIES).map(|h| (h.name, h.kind)).collect());
    }
    let ext = rules::ext(&a.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let long = a.px.0.max(a.px.1);
    if ext == "pdf" {
        return text::pdf_page(&p, a.px.0).map_or(Look::Icon, |(px, w, h, pages)| Look::Page { pixels: SharedPixelBuffer::clone_from_slice(&px, w, h), pages });
    }
    if rules::text_like(&ext) {
        return Look::Lines(lines_around(&read_text(&a.path), &a.terms));
    }
    if !thumbs::thumbnailer(&ext) {
        return Look::Icon;
    }
    let Some((px, w, h)) = (unsafe { thumbs::shell_image(&a.path, long, SIIGBF_THUMBNAILONLY) }) else { return Look::Icon };
    let (px, w, h) = pure::fit_box(&px, w, h, long, false);
    let line = if rules::kind(&ext) == "image" { picture_line(&a.path) } else { String::new() };
    Look::Picture { pixels: SharedPixelBuffer::clone_from_slice(&px, w, h), line }
}

// A text file's start as it is written, its lines kept (the index's text::read_plain makes it one line), in its
// encoding; "" when it isn't text
fn read_text(path: &Path) -> String {
    let mut buf = Vec::new();
    let _ = File::open(path).and_then(|f| f.take(TEXT_MAX).read_to_end(&mut buf));
    text::decode(&buf).unwrap_or_default()
}

// The lines of a text from just before the first one with a query's word (its start when none has one), tabs as spaces
pub fn lines_around(text: &str, terms: &[String]) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|l| query::count_terms(l, terms) > 0).unwrap_or(0);
    lines.iter().skip(first.saturating_sub(2)).take(LINES).map(|l| pure::cut_chars(&l.replace('\t', "    "), LINE).to_string()).collect()
}

// "4032 × 3024 · 14 Aug 2026, 20:41": the shell's size and date taken (as Explorer reads them), "" without them
fn picture_line(path: &Path) -> String {
    const IMAGE: GUID = GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03);
    const PHOTO: GUID = GUID::from_u128(0x14b81da1_0135_4d31_96d9_6cbfc9671a99);
    let Ok(item) = (unsafe { SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>) }) else {
        return String::new();
    };
    let get = |fmtid: GUID, pid: u32| unsafe { item.GetUInt32(&PROPERTYKEY { fmtid, pid }) }.ok().filter(|&v| v > 0);
    let size = get(IMAGE, 3).zip(get(IMAGE, 4)).map(|(w, h)| format!("{w} × {h}"));
    let taken = unsafe { item.GetFileTime(&PROPERTYKEY { fmtid: PHOTO, pid: 36867 }) }.ok().map(|t| {
        let ft = (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64;
        query::taken(ft / 10_000 - 11_644_473_600_000, super::clock())
    });
    [size, taken].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    // From just before the first line with a query's word, any script; a text without one from its start
    #[test]
    fn lines_from_the_first_word() {
        let text = "one\ntwo\nthree\nдоговор аренды\nfive\n\tsix";
        let terms = vec!["договор".to_string()];
        assert_eq!(lines_around(text, &terms), ["two", "three", "договор аренды", "five", "    six"]);
        assert_eq!(lines_around("会议记录\nb", &["zzz".to_string()]), ["会议记录", "b"]);
        let long = "x".repeat(400);
        assert_eq!(lines_around(&long, &[])[0].chars().count(), LINE);
        assert_eq!(lines_around(&"l\n".repeat(100), &[]).len(), LINES);
    }

    // Through the real read: a text file's own lines (CRLF, UTF-16 too) around the word, a folder's entries, and a file
    // a worker hung on only its icon
    #[test]
    fn looks_of_real_files() {
        let dir = std::env::temp_dir().join(format!("rondell-preview-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let ask = |path: PathBuf, folder: bool, term: &str| Ask { bar: 1, seq: 1, path, folder, terms: vec![term.to_string()], px: (400, 300) };
        let notes = dir.join("notes.txt");
        let body: String = (1..=30).map(|i| format!("line {i}\r\n")).collect::<String>() + "счёт invoice\r\nlast";
        std::fs::write(&notes, &body).unwrap();
        let Look::Lines(lines) = look(&ask(notes.clone(), false, "invoice")) else { panic!("a text's lines") };
        assert_eq!(lines[..4], ["line 29", "line 30", "счёт invoice", "last"]);
        let wide = dir.join("wide.txt");
        std::fs::write(&wide, [0xFF, 0xFE].into_iter().chain("a\nb 会议\n".encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>()).unwrap();
        let Look::Lines(lines) = look(&ask(wide, false, "会议")) else { panic!("UTF-16 text") };
        assert_eq!(lines, ["a", "b 会议"]);
        let Look::Entries(entries) = look(&ask(dir.clone(), true, "")) else { panic!("a folder's entries") };
        assert!(entries.iter().any(|(n, k)| n == "sub" && k == "folder") && entries.iter().any(|(n, _)| n == "notes.txt"), "{entries:?}");
        work().hung.push(notes.clone());
        assert!(matches!(look(&ask(notes, false, "invoice")), Look::Icon), "a hung file isn't read again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // N53: a PDF's page is rendered in the --extract helper (text::pdf_page), never in Rondell
    #[test]
    fn no_pdf_rendering_in_process() {
        let code = include_str!("preview.rs").split("#[cfg(test)]").next().unwrap();
        assert!(!code.contains("Data::Pdf") && !code.contains("PdfDocument"), "preview.rs renders a PDF in-process");
    }
}
