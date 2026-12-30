// Clipboard history (docs/clipboard.md): what was copied while a ring that's on holds a Clipboard history pill,
// newest first. The host window listens only then (sync); each update is read on a `clipboard` worker under
// win::clipboard_lock (N1, N68). Unpinned copies live in memory only; pinned ones (PINNED_MOST) also in a DPAPI-sealed
// file (paths::clipboard_file), read on first use and written by this module only. Never logged, traced or sent: a
// copy's text, pixels, file names or sizes (counts only, N3).
use std::{
    borrow::Cow,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex, MutexGuard, OnceLock,
    },
    time::Duration,
};

use serde_json::Value;
use windows::{
    core::w,
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        Graphics::Imaging::{GUID_WICPixelFormat32bppBGRA, IWICPalette, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner,
                GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY},
        },
        UI::Shell::CFSTR_PREFERREDDROPEFFECT,
    },
};

use super::{engine, rings, send, spawn_job, CoreMsg};
use crate::{attach, notes_files, paths, store, win};

pub mod ring;

// One copy in the history; `id` is this process's, never reused
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub kind: Kind,
    pub pinned: bool,
}

// An image's PNG is shared (Arc) by the history, its snapshots, the pinned file's save and put, never copied
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text(String),
    Image { png: Arc<[u8]>, w: u32, h: u32 },
    Files(Vec<PathBuf>),
}

impl Kind {
    // An image's PNG bytes (what the image budgets count), else 0
    fn png_len(&self) -> usize {
        match self {
            Kind::Image { png, .. } => png.len(),
            _ => 0,
        }
    }
}

const UNPINNED_MOST: usize = 50;
const PINNED_MOST: usize = 25;
const IMAGES_MOST: usize = 128 << 20; // the unpinned images' PNG bytes together
const PINNED_IMAGES_MOST: usize = 64 << 20; // the pinned images' PNG bytes together
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const TEXT_MOST: usize = 1 << 20; // UTF-8 bytes
const IMAGE_MOST: u64 = 16 << 20; // decoded RGBA bytes
const SIDE_MOST: u32 = 4096;
const DIB_EXTRA: usize = 64 * 1024; // a DIB's header, masks and palette on top of its pixels
                                    // How long a read waits for a clipboard another app holds (another clipboard manager reads it at once too)
const OPEN_WAIT: Duration = Duration::from_millis(500);
// A failed save of the pinned is tried again after SAVE_RETRY, doubling to SAVE_RETRY_MOST
const SAVE_RETRY: Duration = Duration::from_secs(1);
const SAVE_RETRY_MOST: Duration = Duration::from_secs(60);

const GONE: &str = "That copy is gone";
const FILES_GONE: &str = "Those files are gone";
const BUSY: &str = "The clipboard is busy";
const NO_IMAGE: &str = "Couldn't put that image on the clipboard";

static HOST: AtomicIsize = AtomicIsize::new(0);
static LISTENING: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false); // a read is started and hasn't begun yet
static SEEN: AtomicU32 = AtomicU32::new(0); // the clipboard sequence number read last
static HISTORY: Mutex<History> = Mutex::new(History::new());
static LOADED: OnceLock<()> = OnceLock::new();
static NO_SAVE: AtomicBool = AtomicBool::new(false); // the pinned file couldn't be read nor set aside: kept as it is

// The settings changed (and at start): the host window listens while some ring that's on holds a Clipboard history pill.
// Idempotent. Stopping drops the unpinned copies; the pinned stay.
pub fn sync(settings: &Value, host: HWND) {
    HOST.store(host.0 as isize, Ordering::Relaxed);
    let want = wanted(settings);
    if want == LISTENING.load(Ordering::Relaxed) {
        return;
    }
    if want {
        if unsafe { AddClipboardFormatListener(host) }.is_err() {
            crate::log("clipboard: couldn't listen");
            return;
        }
        LISTENING.store(true, Ordering::Relaxed);
        crate::log("clipboard: listening");
        // The pinned copies are read now, off the UI thread, so the first ring finds them (N1)
        spawn_job("clipboard", || {
            count();
        });
    } else {
        let _ = unsafe { RemoveClipboardFormatListener(host) };
        LISTENING.store(false, Ordering::Relaxed);
        history().clear(); // (not edit: the pinned file is never first read on the UI thread, N1; clearing doesn't need it)
        crate::log("clipboard: stopped listening");
    }
}

// Some ring that's on holds a pill with a clipboard step (its lanes too), or a library pill with a key is one
fn wanted(settings: &Value) -> bool {
    settings["rings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| !rings::is_off(r))
        .flat_map(|r| r["pills"].as_array().into_iter().flatten())
        .chain(rings::keyed_library(settings))
        .any(|p| engine::pill_steps(p).iter().any(|s| s["type"] == "clipboard"))
}

// WM_CLIPBOARDUPDATE (CoreMsg::ClipChanged): the clipboard is read on a worker; updates while one waits to start are its
pub fn changed() {
    if !LISTENING.load(Ordering::Relaxed) || PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = spawn_job("clipboard", || {
        PENDING.store(false, Ordering::Release);
        read();
    });
    if !started {
        PENDING.store(false, Ordering::Release);
    }
}

// A snapshot: the pinned first, then the rest, each newest first
pub fn list() -> Vec<Entry> {
    edit(|h| h.list())
}

pub fn count() -> usize {
    edit(|h| h.items.len())
}

// Pins or unpins a copy; false: no such copy (or the pinned file not read yet: the UI thread never reads it, N1), or
// PINNED_MOST or PINNED_IMAGES_MOST are pinned already
pub fn pin(id: u64, on: bool) -> bool {
    edit_loaded(|h| h.pin(id, on)).unwrap_or(false)
}

// Clear history: the unpinned copies go; how many
pub fn clear() -> usize {
    edit(History::clear)
}

// The clipboard panel's Delete: one copy goes, a pinned one from the pinned file too (edit saves it); false: no such copy.
// On a worker: the pinned file may be read first (N1)
pub fn remove(id: u64) -> bool {
    edit(|h| h.remove(id))
}

// Puts a copy on the clipboard, marked so the listener skips it, and moves it to the top. On a worker: it waits up to
// CLIPBOARD_WAIT for another app's hold and decodes images (N1)
pub fn put(id: u64) -> Result<(), &'static str> {
    let kind = edit(|h| h.items.iter().find(|e| e.id == id).map(|e| e.kind.clone())).ok_or(GONE)?;
    let formats = formats_of(&kind)?;
    let host = HOST.load(Ordering::Relaxed);
    if host == 0 || !write(HWND(host as _), &formats, &|| false) {
        return Err(BUSY);
    }
    edit(|h| h.touch(id));
    Ok(())
}

// A Copy action's picture (a PNG) as put writes an image, but unmarked: clipboard history and Windows' keep it as the
// user's copy (N113). On a worker: it waits up to CLIPBOARD_WAIT for another app's hold, unless `stop` says to give up
pub fn put_picture(owner: isize, png: &[u8], stop: &dyn Fn() -> bool) -> Result<(), String> {
    let formats = image_formats(png)?;
    if write(HWND(owner as _), &formats, stop) {
        Ok(())
    } else if stop() {
        Err("Stopped".into())
    } else {
        Err(BUSY.into())
    }
}

// What put writes for a copy
fn formats_of(kind: &Kind) -> Result<Vec<(u32, Cow<'_, [u8]>)>, &'static str> {
    let mut formats: Vec<(u32, Cow<[u8]>)> = match kind {
        Kind::Text(t) => vec![(CF_UNICODETEXT.0 as u32, Cow::Owned(t.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect()))],
        Kind::Image { png, .. } => image_formats(png)?,
        Kind::Files(paths) => {
            let there: Vec<PathBuf> = paths.iter().filter(|p| std::fs::symlink_metadata(p).is_ok()).cloned().collect();
            if there.is_empty() {
                return Err(FILES_GONE);
            }
            let effect = unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) };
            vec![(CF_HDROP.0 as u32, Cow::Owned(drop_list(&there))), (effect, Cow::Owned(DROPEFFECT_COPY.0.to_le_bytes().to_vec()))]
        }
    };
    // Not into Windows' clipboard history (as capture::put_back), nor its cloud sync: it's a copy from ours
    formats.push((unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) }, Cow::Owned(0u32.to_le_bytes().to_vec())));
    formats.push((unsafe { RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")) }, Cow::Owned(0u32.to_le_bytes().to_vec())));
    Ok(formats)
}

// An image's formats: CF_DIB of its pixels and the registered "PNG" as it is
pub(crate) fn image_formats(png: &[u8]) -> Result<Vec<(u32, Cow<'_, [u8]>)>, &'static str> {
    let (px, w, h) = with_com(|| unsafe { bgra(png) }).ok_or(NO_IMAGE)?;
    Ok(vec![(CF_DIB.0 as u32, Cow::Owned(dib(&px, w, h))), (unsafe { RegisterClipboardFormatW(w!("PNG")) }, Cow::Borrowed(png))])
}

// Runs `f` on the history, the pinned file read first if it wasn't yet; a change to the pinned (which, or their order)
// is saved on a worker
fn edit<T>(f: impl FnOnce(&mut History) -> T) -> T {
    LOADED.get_or_init(|| match read_pinned(&paths::clipboard_file()) {
        Some(pinned) => history().load(pinned),
        None => NO_SAVE.store(true, Ordering::Relaxed),
    });
    let mut h = history();
    let before = h.pinned_ids();
    let out = f(&mut h);
    let save = (h.pinned_ids() != before).then(|| h.pinned());
    drop(h);
    if let Some(pinned) = save {
        save_later(pinned);
    }
    out
}

// As edit, None while the pinned file isn't read yet (for the UI thread, which never reads it: N1)
fn edit_loaded<T>(f: impl FnOnce(&mut History) -> T) -> Option<T> {
    LOADED.get().is_some().then(|| edit(f))
}

fn history() -> MutexGuard<'static, History> {
    HISTORY.lock().unwrap_or_else(|e| e.into_inner())
}

// Only the newest save writes (two quick pins can't leave the older list); none over a file that couldn't be read
// (read_pinned). A failed write (a full disk, the file held) is tried again till it's written or a newer save is due.
fn save_later(pinned: Vec<Kind>) {
    static LATEST: AtomicU64 = AtomicU64::new(0);
    let gen = LATEST.fetch_add(1, Ordering::AcqRel) + 1;
    spawn_job("clipboard save", move || {
        let newest = || LATEST.load(Ordering::Acquire) == gen;
        if NO_SAVE.load(Ordering::Relaxed) {
            if newest() {
                crate::log("clipboard: pinned copies not saved");
            }
            return;
        }
        let file = paths::clipboard_file();
        save_retried(SAVE_RETRY, newest, || write_pinned(&file, &pinned));
    });
}

// `write` (one save at a time) while it's the `newest`, till it works; between tries the lock is let go, so a newer save
// writes at once
fn save_retried(first: Duration, newest: impl Fn() -> bool, mut write: impl FnMut() -> bool) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let mut wait = first;
    loop {
        {
            let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            if !newest() || write() {
                return;
            }
        }
        crate::log("clipboard: pinned copies not saved, trying again");
        std::thread::sleep(wait);
        wait = (wait * 2).min(SAVE_RETRY_MOST);
    }
}

// ---------- the history

struct History {
    items: Vec<Entry>, // newest first, pinned or not
    next: u64,
    cleared: u64, // how many times the unpinned went (Clear, a stop): a read begun before adds nothing
}

impl History {
    const fn new() -> Self {
        History { items: Vec::new(), next: 0, cleared: 0 }
    }

    // A read's copy, begun when `cleared` was this; nothing if they were cleared since. true: it was added
    fn add_read(&mut self, kind: Kind, cleared: u64) -> bool {
        let fresh = self.cleared == cleared;
        if fresh {
            self.add(kind);
        }
        fresh
    }

    // A copy: one already there (the same text, pixels or files) moves to the top, keeping its pin
    fn add(&mut self, kind: Kind) {
        let entry = match self.items.iter().position(|e| e.kind == kind) {
            Some(i) => self.items.remove(i),
            None => {
                self.next += 1;
                Entry { id: self.next, kind, pinned: false }
            }
        };
        self.items.insert(0, entry);
        self.trim();
    }

    // The oldest unpinned past UNPINNED_MOST go, and the oldest unpinned images past IMAGES_MOST
    fn trim(&mut self) {
        let (mut unpinned, mut bytes) = (0, 0);
        self.items.retain(|e| {
            let png = e.kind.png_len();
            let keep = e.pinned || (unpinned < UNPINNED_MOST && bytes + png <= IMAGES_MOST);
            if keep && !e.pinned {
                (unpinned, bytes) = (unpinned + 1, bytes + png);
            }
            keep
        });
    }

    fn list(&self) -> Vec<Entry> {
        self.items.iter().filter(|e| e.pinned).chain(self.items.iter().filter(|e| !e.pinned)).cloned().collect()
    }

    // An unpinned one goes to the top, so however old it is the trim keeps it
    fn pin(&mut self, id: u64, on: bool) -> bool {
        let (pinned, bytes) = self.items.iter().filter(|e| e.pinned).fold((0, 0), |(n, b), e| (n + 1, b + e.kind.png_len()));
        let Some(e) = self.items.iter_mut().find(|e| e.id == id) else { return false };
        if on && !e.pinned && (pinned >= PINNED_MOST || bytes + e.kind.png_len() > PINNED_IMAGES_MOST) {
            return false;
        }
        let unpinned = e.pinned && !on;
        e.pinned = on;
        if unpinned {
            self.touch(id);
        }
        self.trim();
        true
    }

    fn touch(&mut self, id: u64) {
        if let Some(i) = self.items.iter().position(|e| e.id == id) {
            let e = self.items.remove(i);
            self.items.insert(0, e);
        }
    }

    fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|e| e.id != id);
        self.items.len() < before
    }

    fn clear(&mut self) -> usize {
        self.cleared += 1;
        let before = self.items.len();
        self.items.retain(|e| e.pinned);
        before - self.items.len()
    }

    fn pinned_ids(&self) -> Vec<u64> {
        self.items.iter().filter(|e| e.pinned).map(|e| e.id).collect()
    }

    fn pinned(&self) -> Vec<Kind> {
        self.items.iter().filter(|e| e.pinned).map(|e| e.kind.clone()).collect()
    }

    // The pinned file's copies, newest first, after anything copied before it was read
    fn load(&mut self, pinned: Vec<Kind>) {
        for kind in pinned {
            if self.items.iter().filter(|e| e.pinned).count() >= PINNED_MOST {
                break;
            }
            match self.items.iter_mut().find(|e| e.kind == kind) {
                Some(e) => e.pinned = true,
                None => {
                    self.next += 1;
                    self.items.push(Entry { id: self.next, kind, pinned: true });
                }
            }
        }
    }
}

// ---------- reading the clipboard

enum Clip {
    Text(String),
    Files(Vec<PathBuf>),
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

// One read at a time; a sequence number already read is skipped. Its copy is dropped if listening stopped or the history
// was cleared while it read; one kept tells the core (an open clipboard panel lists it: CoreMsg::ClipAdded)
fn read() {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let seq = unsafe { GetClipboardSequenceNumber() };
    if SEEN.swap(seq, Ordering::Relaxed) == seq {
        return;
    }
    let cleared = edit(|h| h.cleared);
    let kind = match take() {
        Some(Clip::Text(t)) => Some(Kind::Text(t)),
        Some(Clip::Files(p)) => Some(Kind::Files(p)),
        Some(Clip::Png(png)) => with_com(|| unsafe { image_png(png) }),
        Some(Clip::Dib(dib)) => with_com(|| unsafe { image_dib(&dib) }),
        None => None,
    };
    if let Some(kind) = kind {
        if edit(|h| LISTENING.load(Ordering::Relaxed) && h.add_read(kind, cleared)) {
            send(CoreMsg::ClipAdded);
        }
    }
}

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn available(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

// What the clipboard holds for the history, copied out while it's open (N68). None: nothing to keep, more than the caps,
// an app or Rondell's temporary write asked monitors to skip it, or a press's Ctrl+C put the selection there (skipped).
// Files win over pixels and text over pixels (N76; Office puts both).
fn take() -> Option<Clip> {
    let _one = win::open_clipboard_within(None, OPEN_WAIT, &|| false)?;
    let _open = Open;
    unsafe {
        let (names, history) = formats();
        let pressed = super::capture::copying() && !GetClipboardOwner().is_ok_and(win::is_own);
        if skipped(&names, history, pressed) {
            return None;
        }
        if available(CF_HDROP.0 as u32) {
            return attach::clipboard_files().filter(|p| !p.is_empty()).map(Clip::Files);
        }
        if available(CF_UNICODETEXT.0 as u32) {
            return text().map(Clip::Text);
        }
        let png = RegisterClipboardFormatW(w!("PNG"));
        if available(png) {
            return bytes(png, IMAGE_MOST as usize).map(Clip::Png);
        }
        [CF_DIBV5.0 as u32, CF_DIB.0 as u32].into_iter().find(|f| available(*f)).and_then(|f| bytes(f, IMAGE_MOST as usize + DIB_EXTRA)).map(Clip::Dib)
    }
}

// The registered formats' names, and CanIncludeInClipboardHistory's DWORD when there (unreadable: 0); the clipboard is open
unsafe fn formats() -> (Vec<String>, Option<u32>) {
    let (mut names, mut history) = (Vec::new(), None);
    let mut f = 0;
    loop {
        f = EnumClipboardFormats(f);
        if f == 0 {
            break;
        }
        if f < 0xC000 {
            continue;
        }
        let name = format_name(f);
        if name == "CanIncludeInClipboardHistory" {
            history = Some(bytes(f, 64).as_deref().map_or(0, dword));
        }
        names.push(name);
    }
    (names, history)
}

// A registered format's name (no open clipboard needed)
fn format_name(f: u32) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClipboardFormatNameW(f, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

// CanIncludeInClipboardHistory's DWORD (too short: 0)
fn dword(b: &[u8]) -> u32 {
    b.get(..4).map_or(0, |d| u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
}

// An update the history leaves out: a password manager's or another app's mark for monitors and viewers to skip it, one
// kept out of Windows' own clipboard history (CanIncludeInClipboardHistory = 0: Rondell's temporary writes carry it), or
// another app's while a press's Ctrl+C runs (`pressed`: the selection, not a copy of the user's). Rondell's writes for
// the user (a Copy action, Copy buttons, Find files' Copy path / Copy file) carry no mark, so they're kept.
fn skipped(names: &[String], history: Option<u32>, pressed: bool) -> bool {
    pressed || history == Some(0) || names.iter().any(|n| n == "ExcludeClipboardContentFromMonitorProcessing" || n == "Clipboard Viewer Ignore")
}

// What the listener makes of a write of these formats: formats() and skipped() on the clipboard it would leave
#[cfg(test)]
pub(crate) fn write_skipped(formats: &[(u32, &[u8])]) -> bool {
    let names: Vec<String> = formats.iter().filter(|(f, _)| *f >= 0xC000).map(|(f, _)| format_name(*f)).collect();
    let history = formats.iter().find(|(f, _)| *f >= 0xC000 && format_name(*f) == "CanIncludeInClipboardHistory").map(|(_, b)| dword(b));
    skipped(&names, history, false)
}

// CF_UNICODETEXT up to its NUL; None when blank or over TEXT_MOST (a UTF-16 unit is at least one UTF-8 byte, so the
// read stops one past it)
unsafe fn text() -> Option<String> {
    let mem = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
    let p = GlobalLock(mem) as *const u16;
    if p.is_null() {
        return None;
    }
    let units = std::slice::from_raw_parts(p, (GlobalSize(mem) / 2).min(TEXT_MOST + 1));
    let len = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let text = (len <= TEXT_MOST).then(|| String::from_utf16_lossy(&units[..len]));
    let _ = GlobalUnlock(mem);
    text.filter(|t| text_fits(t))
}

fn text_fits(t: &str) -> bool {
    !t.trim().is_empty() && t.len() <= TEXT_MOST
}

// A format's bytes, None past `most` (the clipboard is open)
unsafe fn bytes(format: u32, most: usize) -> Option<Vec<u8>> {
    let mem = HGLOBAL(GetClipboardData(format).ok()?.0);
    let len = GlobalSize(mem);
    if len == 0 || len > most {
        return None;
    }
    let p = GlobalLock(mem) as *const u8;
    if p.is_null() {
        return None;
    }
    let out = std::slice::from_raw_parts(p, len).to_vec();
    let _ = GlobalUnlock(mem);
    Some(out)
}

// An image the history keeps: at most SIDE_MOST on its longest side and IMAGE_MOST decoded
fn image_fits(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && w.max(h) <= SIDE_MOST && w as u64 * h as u64 * 4 <= IMAGE_MOST
}

// A DIB header's width and height (a top-down one's height is negative)
fn dib_size(dib: &[u8]) -> Option<(u32, u32)> {
    let word = |i: usize| dib.get(i..i + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    Some((word(4)?.unsigned_abs(), word(8)?.unsigned_abs()))
}

// Only a PNG reaches WIC's decoders (whatever other codecs are installed never see a copy)
fn is_png(b: &[u8]) -> bool {
    b.starts_with(&PNG_SIGNATURE)
}

unsafe fn image_png(png: Vec<u8>) -> Option<Kind> {
    if !is_png(&png) {
        return None;
    }
    let f = notes_files::wic()?;
    let (w, h) = notes_files::with_frame(&f, &png, |fr| notes_files::size_of_frame(fr)).filter(|&(w, h)| image_fits(w, h))?;
    Some(Kind::Image { png: png.into(), w, h })
}

unsafe fn image_dib(dib: &[u8]) -> Option<Kind> {
    let (w, h) = dib_size(dib).filter(|&(w, h)| image_fits(w, h))?;
    let png = notes_files::dib_png(&notes_files::wic()?, dib).ok()?;
    Some(Kind::Image { png: png.into(), w, h })
}

fn with_com<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let out = f();
        if com {
            CoUninitialize();
        }
        out
    }
}

// ---------- writing the clipboard

// A PNG's pixels as 32-bit BGRA, top row first
unsafe fn bgra(png: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if !is_png(png) {
        return None;
    }
    let f = notes_files::wic()?;
    notes_files::with_frame(&f, png, |frame| {
        let (w, h) = notes_files::size_of_frame(frame)?;
        let conv = f.CreateFormatConverter().ok()?;
        conv.Initialize(frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut px = vec![0u8; w as usize * h as usize * 4];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some((px, w, h))
    })
}

// CF_DIB of BGRA pixels (top row first): a BITMAPINFOHEADER, then the rows bottom-up, as most apps read it best
fn dib(px: &[u8], w: u32, h: u32) -> Vec<u8> {
    let row = w as usize * 4;
    let mut out = Vec::with_capacity(40 + px.len());
    for v in [40u32, w, h] {
        out.extend(v.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes()); // planes
    out.extend(32u16.to_le_bytes()); // bits
    out.extend(0u32.to_le_bytes()); // BI_RGB
    out.extend((px.len() as u32).to_le_bytes());
    out.extend([0u8; 16]); // resolution, colours used and important
    for r in px.chunks_exact(row).rev() {
        out.extend_from_slice(r);
    }
    out
}

// CF_HDROP for these paths: DROPFILES (wide), each path with its NUL, one more NUL
fn drop_list(paths: &[PathBuf]) -> Vec<u8> {
    let mut b = vec![0u8; 20];
    b[..4].copy_from_slice(&20u32.to_le_bytes());
    b[16..].copy_from_slice(&1u32.to_le_bytes()); // fWide
    for p in paths {
        b.extend(p.as_os_str().encode_wide().chain([0]).flat_map(u16::to_le_bytes));
    }
    b.extend([0, 0]);
    b
}

// The formats as one write, owned by our host window; `stop`: given up while another app holds it
fn write(owner: HWND, formats: &[(u32, Cow<[u8]>)], stop: &dyn Fn() -> bool) -> bool {
    let Some(_one) = win::open_clipboard_within(Some(owner), win::CLIPBOARD_WAIT, stop) else { return false };
    let _open = Open;
    unsafe { EmptyClipboard().is_ok() && formats.iter().all(|(f, b)| set(*f, b)) }
}

// The clipboard is open; once set, it owns the memory
unsafe fn set(format: u32, bytes: &[u8]) -> bool {
    let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return false };
    let p = GlobalLock(mem) as *mut u8;
    if p.is_null() {
        let _ = GlobalFree(Some(mem));
        return false;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    let _ = GlobalUnlock(mem);
    let ok = SetClipboardData(format, Some(HANDLE(mem.0))).is_ok();
    if !ok {
        let _ = GlobalFree(Some(mem));
    }
    ok
}

// ---------- the pinned file

const MAGIC: &[u8] = b"RCLIP1";

// The pinned copies sealed with DPAPI (only this Windows user opens them), written through a temporary file and a rename;
// none: the file goes
fn write_pinned(file: &Path, pinned: &[Kind]) -> bool {
    if pinned.is_empty() {
        return match std::fs::remove_file(file) {
            Ok(()) => true,
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
    }
    let Some(sealed) = crate::settings::seal(&encode(pinned)) else { return false };
    file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && store::write_atomic(file, &sealed).is_ok()
}

// No file: none pinned. One that won't read or open (in use, another user's or PC's, cut short, edited) is never saved
// over: it's set aside as <file>.bad (once: one there already stays) and holds none; else None, nothing is saved this
// session (edit's NO_SAVE). The log says which, never what's in it
fn read_pinned(file: &Path) -> Option<Vec<Kind>> {
    let pinned = match std::fs::read(file) {
        Ok(sealed) => crate::settings::unseal(&sealed).and_then(|b| decode(&b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => None,
    };
    if let Some(mut pinned) = pinned {
        pinned.truncate(PINNED_MOST);
        return Some(pinned);
    }
    let mut bad = file.as_os_str().to_owned();
    bad.push(".bad");
    let bad = PathBuf::from(bad);
    if !bad.exists() && std::fs::rename(file, &bad).is_ok() {
        crate::log("clipboard: pinned copies unreadable, set aside");
        return Some(Vec::new());
    }
    crate::log("clipboard: pinned copies unreadable, not saved this session");
    None
}

// MAGIC, a count, then each copy: 0 text (UTF-8), 1 image (w, h, PNG), 2 files (each path's UTF-16 units); lengths u32 LE
fn encode(pinned: &[Kind]) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    let num = |b: &mut Vec<u8>, n: usize| b.extend((n as u32).to_le_bytes());
    num(&mut b, pinned.len());
    for kind in pinned {
        match kind {
            Kind::Text(t) => {
                b.push(0);
                num(&mut b, t.len());
                b.extend(t.as_bytes());
            }
            Kind::Image { png, w, h } => {
                b.push(1);
                num(&mut b, *w as usize);
                num(&mut b, *h as usize);
                num(&mut b, png.len());
                b.extend_from_slice(png);
            }
            Kind::Files(paths) => {
                b.push(2);
                num(&mut b, paths.len());
                for p in paths {
                    let units: Vec<u16> = p.as_os_str().encode_wide().collect();
                    num(&mut b, units.len());
                    b.extend(units.iter().flat_map(|u| u.to_le_bytes()));
                }
            }
        }
    }
    b
}

fn decode(b: &[u8]) -> Option<Vec<Kind>> {
    let mut at = MAGIC.len();
    if b.get(..at)? != MAGIC {
        return None;
    }
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = b.get(at..at.checked_add(n)?)?;
        at += n;
        Some(s)
    };
    fn num(s: &[u8]) -> usize {
        u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize
    }
    let count = num(take(4)?);
    let mut out = Vec::new();
    for _ in 0..count {
        let kind = match take(1)?[0] {
            0 => {
                let n = num(take(4)?);
                Kind::Text(String::from_utf8(take(n)?.to_vec()).ok()?)
            }
            1 => {
                let (w, h, n) = (num(take(4)?) as u32, num(take(4)?) as u32, num(take(4)?));
                Kind::Image { png: take(n)?.into(), w, h }
            }
            2 => {
                let mut paths = Vec::new();
                for _ in 0..num(take(4)?) {
                    let n = num(take(4)?);
                    let units: Vec<u16> = take(n.checked_mul(2)?)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                    paths.push(PathBuf::from(std::ffi::OsString::from_wide(&units)));
                }
                Kind::Files(paths)
            }
            _ => return None,
        };
        out.push(kind);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn text(t: &str) -> Kind {
        Kind::Text(t.into())
    }

    fn texts(h: &History) -> Vec<String> {
        h.list()
            .iter()
            .map(|e| match &e.kind {
                Kind::Text(t) => format!("{t}{}", if e.pinned { "*" } else { "" }),
                _ => "?".into(),
            })
            .collect()
    }

    // Newest first; the same text again moves to the top with its id (and pin), never a second row
    #[test]
    fn a_copy_again_moves_to_the_top() {
        let mut h = History::new();
        for t in ["a", "b", "c"] {
            h.add(text(t));
        }
        assert_eq!(texts(&h), ["c", "b", "a"]);
        let a = h.list()[2].id;
        h.add(text("a"));
        assert_eq!(texts(&h), ["a", "c", "b"]);
        assert_eq!(h.list()[0].id, a, "the same entry");
        assert!(h.pin(a, true));
        h.add(text("b"));
        h.add(text("a"));
        assert_eq!(texts(&h), ["a*", "b", "c"], "pinned first, still pinned");
        h.touch(h.list()[2].id);
        assert_eq!(texts(&h), ["a*", "c", "b"], "put moves it to the top too");
    }

    // At most 50 unpinned (the oldest go) next to at most 25 pinned; a 26th pin is refused; Clear empties only the unpinned
    #[test]
    fn caps_pins_and_clear() {
        let mut h = History::new();
        for i in 0..80 {
            h.add(text(&i.to_string()));
        }
        assert_eq!(h.items.len(), UNPINNED_MOST);
        assert_eq!(texts(&h)[0], "79");
        assert_eq!(texts(&h).last().unwrap(), "30", "the oldest went");
        let ids: Vec<u64> = h.list().iter().map(|e| e.id).collect();
        for id in &ids[..PINNED_MOST] {
            assert!(h.pin(*id, true));
        }
        assert!(!h.pin(ids[PINNED_MOST], true), "a 26th pin");
        assert!(h.pin(ids[0], true), "pinning a pinned one again is fine");
        assert!(!h.pin(9999, true), "no such copy");
        for i in 80..200 {
            h.add(text(&i.to_string()));
        }
        assert_eq!(h.items.iter().filter(|e| e.pinned).count(), PINNED_MOST, "new copies never push a pinned one out");
        assert_eq!(h.items.iter().filter(|e| !e.pinned).count(), UNPINNED_MOST);
        assert_eq!(h.clear(), UNPINNED_MOST);
        assert_eq!(h.list().len(), PINNED_MOST);
        assert!(h.list().iter().all(|e| e.pinned));
        assert!(h.pin(ids[3], false) && h.list().len() == PINNED_MOST, "an unpinned one stays in the list");
    }

    // The pinned file's copies come after anything copied before it was read; one copied already just gets its pin
    #[test]
    fn the_pinned_load_after_this_sessions_copies() {
        let mut h = History::new();
        h.add(text("new"));
        h.add(text("both"));
        h.load(vec![text("both"), text("old"), Kind::Files(vec![PathBuf::from(r"C:\Ю\a.txt")])]);
        assert_eq!(texts(&h), ["both*", "old*", "?", "new"]);
        let mut full = History::new();
        full.load((0..40).map(|i| text(&i.to_string())).collect());
        assert_eq!(full.pinned().len(), PINNED_MOST);
    }

    // Skipped: a password manager's or another app's marks for monitors and viewers, or kept out of Windows' history
    #[test]
    fn which_updates_are_skipped() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!skipped(&names(&["HTML Format", "Rich Text Format"]), None, false));
        assert!(skipped(&names(&["ExcludeClipboardContentFromMonitorProcessing"]), None, false));
        assert!(skipped(&names(&["HTML Format", "Clipboard Viewer Ignore"]), None, false));
        assert!(skipped(&names(&["CanIncludeInClipboardHistory"]), Some(0), false));
        assert!(!skipped(&names(&["CanIncludeInClipboardHistory"]), Some(1), false), "allowed in Windows' history");
        assert!(skipped(&names(&["HTML Format"]), None, true), "another app's write while a press's Ctrl+C runs");
    }

    // Rondell's writes for the user carry no mark, so they're kept: a Copy action's, Copy buttons' and Copy path's text
    // (win::set_clipboard_text: CF_UNICODETEXT alone) and Copy file's (engine::rowacts::copy_file: CF_HDROP and
    // Preferred DropEffect). Clipboard history's own put is marked, as every temporary write is (capture's tests).
    #[test]
    fn writes_for_the_user_are_kept_and_puts_are_not() {
        let text: Vec<u8> = "Привет 你好".encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
        assert!(!write_skipped(&[(CF_UNICODETEXT.0 as u32, &text)]));
        let effect = unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) };
        let files = drop_list(&[PathBuf::from(r"C:\Ю\a.txt")]);
        assert!(!write_skipped(&[(CF_HDROP.0 as u32, &files), (effect, &DROPEFFECT_COPY.0.to_le_bytes())]));
        for kind in [Kind::Text("a".into()), Kind::Files(vec![std::env::temp_dir()])] {
            let formats = formats_of(&kind).unwrap();
            let formats: Vec<(u32, &[u8])> = formats.iter().map(|(f, b)| (*f, &b[..])).collect();
            assert!(write_skipped(&formats), "put is marked");
        }
    }

    // A Copy action's picture (put_picture): CF_DIB of its pixels and the PNG as it is, unmarked so the history keeps it;
    // bytes that aren't a PNG put nothing
    #[test]
    fn a_copy_actions_picture_is_a_dib_and_a_png() {
        let png = with_com(|| unsafe { crate::core::files::thumbs::png(&notes_files::wic().unwrap(), &[200u8; 3 * 2 * 4], 3, 2) }).unwrap();
        let formats = image_formats(&png).unwrap();
        let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        assert_eq!(formats.iter().map(|(f, _)| *f).collect::<Vec<_>>(), [CF_DIB.0 as u32, png_format]);
        assert_eq!((dib_size(&formats[0].1), &formats[1].1[..]), (Some((3, 2)), &png[..]));
        let formats: Vec<(u32, &[u8])> = formats.iter().map(|(f, b)| (*f, &b[..])).collect();
        assert!(!write_skipped(&formats), "kept, as a Copy action's text is");
        assert_eq!(image_formats(b"\xFF\xD8\xFF a JPEG").err(), Some(NO_IMAGE));
    }

    #[test]
    fn caps_for_text_and_images() {
        assert!(text_fits("Привет 你好") && !text_fits("  \r\n") && !text_fits(""));
        assert!(text_fits(&"x".repeat(TEXT_MOST)) && !text_fits(&"x".repeat(TEXT_MOST + 1)));
        assert!(image_fits(2048, 2048) && image_fits(4096, 1024));
        assert!(!image_fits(4097, 10), "longest side");
        assert!(!image_fits(4096, 1025), "16 MB decoded");
        assert!(!image_fits(0, 10));
    }

    // Only a ring that's on, with a clipboard step in one of its pills (a lane too)
    #[test]
    fn listens_only_for_a_clipboard_pill_in_a_ring_on() {
        let pill = |steps: Value| json!({"id": "p", "steps": steps});
        let clip = pill(json!([{"type": "clipboard"}]));
        assert!(wanted(&json!({"rings": [{"id": "a", "pills": [pill(json!([{"type": "copy"}])), clip]}]})));
        assert!(!wanted(&json!({"rings": [{"id": "a", "off": true, "pills": [clip]}]})), "off");
        assert!(!wanted(&json!({"rings": [{"id": "a", "pills": [pill(json!([{"type": "paste"}]))]}]})));
        let lane = pill(json!([{"type": "if", "yesSteps": [{"type": "clipboard"}], "noSteps": []}]));
        assert!(wanted(&json!({"rings": [{"id": "a", "pills": [lane]}]})), "in a lane");
        assert!(!wanted(&json!({})));
        let mut keyed = clip.clone();
        keyed["hotkey"] = "^!c".into();
        assert!(wanted(&json!({"library": {"pills": [keyed]}})), "a library pill with a key");
        assert!(!wanted(&json!({"library": {"pills": [clip]}})), "a library pill without one");
    }

    #[test]
    fn a_dib_is_bottom_up_and_reads_back() {
        let px: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect(); // 2 wide, 3 high
        let d = dib(&px, 2, 3);
        assert_eq!(dib_size(&d), Some((2, 3)));
        assert_eq!(d.len(), 40 + px.len());
        assert_eq!(&d[40..48], &px[16..24], "the bottom row first");
        assert_eq!(&d[56..64], &px[0..8]);
        assert_eq!(u16::from_le_bytes([d[14], d[15]]), 32);
        let mut top_down = d.clone();
        top_down[8..12].copy_from_slice(&(-3i32).to_le_bytes());
        assert_eq!(dib_size(&top_down), Some((2, 3)));
    }

    #[test]
    fn a_drop_list_names_every_file() {
        let b = drop_list(&[PathBuf::from(r"C:\a.txt"), PathBuf::from(r"D:\Ю\b")]);
        assert_eq!(u32::from_le_bytes([b[0], b[1], b[2], b[3]]), 20);
        assert_eq!(u32::from_le_bytes([b[16], b[17], b[18], b[19]]), 1, "wide");
        let units: Vec<u16> = b[20..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(String::from_utf16_lossy(&units), "C:\\a.txt\0D:\\Ю\\b\0\0");
    }

    // The pinned copies go through DPAPI and back; the file never holds them plain; none pinned: no file
    #[test]
    fn the_pinned_file_round_trips_sealed() {
        let dir = std::env::temp_dir().join(format!("rondell-clip-test-{}", std::process::id()));
        let file = dir.join("Rondell").join("Rondell.clipboard.dev.dat");
        let pinned = vec![
            text("secret Привет 你好"),
            Kind::Image { png: vec![0x89, b'P', b'N', b'G', 1, 2, 3].into(), w: 3, h: 1 },
            Kind::Files(vec![PathBuf::from(r"C:\Users\Ю\notes.txt"), PathBuf::from(r"D:\a")]),
        ];
        assert_eq!(read_pinned(&file), Some(Vec::new()), "no file: none");
        assert!(write_pinned(&file, &pinned));
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret") && !raw.starts_with(MAGIC), "sealed");
        assert_eq!(read_pinned(&file), Some(pinned.clone()));
        assert!(!file.with_extension("dat.tmp").exists(), "no temporary left");
        assert!(write_pinned(&file, &[]) && !file.exists(), "none pinned: no file");
        assert!(write_pinned(&file, &[]), "and none again is fine");
        assert_eq!(decode(&encode(&pinned)), Some(pinned.clone()));
        let full = encode(&pinned);
        assert_eq!(decode(&full[..full.len() - 1]), None, "cut short");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A file that won't open is set aside (never saved over or removed); with one set aside already it stays where it is
    // and read_pinned says None (nothing saved this session)
    #[test]
    fn an_unreadable_pinned_file_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("rondell-clip-bad-test-{}", std::process::id()));
        let file = dir.join("Rondell").join("Rondell.clipboard.dev.dat");
        let bad = dir.join("Rondell").join("Rondell.clipboard.dev.dat.bad");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"not sealed").unwrap();
        assert_eq!(read_pinned(&file), Some(Vec::new()), "unreadable: none");
        assert!(!file.exists() && std::fs::read(&bad).unwrap() == b"not sealed", "set aside as it was");
        assert!(write_pinned(&file, &[text("new")]) && read_pinned(&file) == Some(vec![text("new")]), "a new file beside it");
        let sealed = std::fs::read(&file).unwrap();
        std::fs::write(&file, &sealed[..sealed.len() - 1]).unwrap();
        assert_eq!(read_pinned(&file), None, "cut short, one set aside already");
        assert_eq!(std::fs::read(&file).unwrap(), &sealed[..sealed.len() - 1], "left as it was");
        assert_eq!(std::fs::read(&bad).unwrap(), b"not sealed", "the first one kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A failed save is tried again till it's written; a newer save due ends an older one's tries
    #[test]
    fn a_failed_pinned_save_is_tried_again() {
        let dir = std::env::temp_dir().join(format!("rondell-clip-retry-test-{}", std::process::id()));
        let file = dir.join("Rondell.clipboard.dev.dat");
        std::fs::create_dir_all(&file).unwrap(); // a folder where the file goes: the write fails
        let mut tries = 0;
        save_retried(
            Duration::from_millis(1),
            || true,
            || {
                tries += 1;
                if tries == 3 {
                    std::fs::remove_dir(&file).unwrap();
                }
                write_pinned(&file, &[text("kept")])
            },
        );
        assert_eq!((tries, read_pinned(&file)), (3, Some(vec![text("kept")])));
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(&file).unwrap();
        let (mut tries, newer) = (0, std::cell::Cell::new(false));
        save_retried(
            Duration::from_millis(1),
            || !newer.get(),
            || {
                tries += 1;
                newer.set(tries == 2);
                write_pinned(&file, &[text("old")])
            },
        );
        assert_eq!(tries, 2, "the newer save writes, not this one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Unpinning an old copy (one from the pinned file is last) puts it at the top, so 50 newer ones don't push it out
    #[test]
    fn an_unpinned_copy_stays() {
        let mut h = History::new();
        for i in 0..UNPINNED_MOST {
            h.add(text(&i.to_string()));
        }
        h.load(vec![text("pinned")]);
        assert!(h.pin(h.items.last().unwrap().id, false));
        assert_eq!(texts(&h)[0], "pinned");
        assert_eq!((h.items.len(), texts(&h).last().unwrap().as_str()), (UNPINNED_MOST, "1"), "the oldest other went");
    }

    // Unpinned images past IMAGES_MOST of PNG go, the oldest first (texts stay); a pin past PINNED_IMAGES_MOST is refused
    // as a 26th is
    #[test]
    fn image_budgets() {
        let big: Arc<[u8]> = vec![0u8; 30 << 20].into();
        let image = |w| Kind::Image { png: big.clone(), w, h: 1 }; // (the same bytes: one buffer, five copies)
        let mut h = History::new();
        h.add(text("old"));
        for w in 1..=5 {
            h.add(image(w));
        }
        let widths: Vec<u32> = h.items.iter().filter_map(|e| if let Kind::Image { w, .. } = e.kind { Some(w) } else { None }).collect();
        assert_eq!(widths, [5, 4, 3, 2], "4 × 30 MB fit, the oldest went");
        assert_eq!(texts(&h).last().unwrap(), "old");
        let ids: Vec<u64> = h.items.iter().filter(|e| e.kind.png_len() > 0).map(|e| e.id).collect();
        assert!(h.pin(ids[0], true) && h.pin(ids[1], true), "60 MB pinned");
        assert!(!h.pin(ids[2], true), "past 64 MB");
        let old = h.items.iter().find(|e| e.kind == text("old")).unwrap().id;
        assert!(h.pin(old, true), "a text still pins");
    }

    // A read's copy is dropped when the history was cleared (Clear, a stop) after the read began
    #[test]
    fn a_read_from_before_a_clear_adds_nothing() {
        let mut h = History::new();
        let began = h.cleared;
        h.clear();
        assert!(!h.add_read(text("late"), began));
        assert!(h.items.is_empty());
        assert!(h.add_read(text("after"), h.cleared));
        assert_eq!(texts(&h), ["after"]);
    }

    // The panel's Delete: one copy goes, pinned or not; a pinned one's going changes the pinned list (edit saves it); its
    // id is never given again
    #[test]
    fn remove_takes_one_copy() {
        let mut h = History::new();
        for t in ["a", "b", "c"] {
            h.add(text(t));
        }
        let ids: Vec<u64> = h.list().iter().map(|e| e.id).collect();
        assert!(h.pin(ids[1], true));
        assert!(h.remove(ids[0]));
        assert_eq!(texts(&h), ["b*", "a"]);
        let before = h.pinned_ids();
        assert!(h.remove(ids[1]));
        assert_eq!((texts(&h), before.len(), h.pinned_ids().len()), (vec!["a".to_string()], 1, 0), "the pinned one went");
        assert!(!h.remove(ids[1]) && !h.remove(9999), "gone already, no such copy");
        h.add(text("b"));
        assert!(!ids.contains(&h.list()[0].id), "a new id");
    }

    // Only PNG bytes reach WIC: a BMP it would decode is refused
    #[test]
    fn only_a_png_is_decoded() {
        let d = dib(&[200u8; 2 * 2 * 4], 2, 2);
        let mut bmp = b"BM".to_vec();
        for v in [14 + d.len() as u32, 0, 54] {
            bmp.extend(v.to_le_bytes());
        }
        bmp.extend(&d);
        with_com(|| unsafe {
            let f = notes_files::wic().unwrap();
            assert_eq!(notes_files::with_frame(&f, &bmp, |fr| notes_files::size_of_frame(fr)), Some((2, 2)), "WIC reads it");
            assert!(image_png(bmp.clone()).is_none() && bgra(&bmp).is_none());
            let png = crate::core::files::thumbs::png(&f, &[200u8; 2 * 2 * 4], 2, 2).unwrap();
            assert!(is_png(&png) && bgra(&png).is_some_and(|(_, w, h)| (w, h) == (2, 2)));
            assert!(matches!(image_png(png), Some(Kind::Image { w: 2, h: 2, .. })));
        });
        assert!(!is_png(b"\x89PNG") && !is_png(b"GIF89a\0\0\0\0"));
    }
}
