// Clipboard history's ring: the copies a Clipboard history pill shows, read on a worker as it opens (read: the history's
// snapshot, each picture's thumbnail and each file type's icon) and built in the look of the ring the pill is in, paged
// and searched as a ring of bookmarks is (bookmarks::ring's pages, items and Search field). Ids have a colon, so no ring
// or pill is found by them: the pill's ring is ":clip:<pill id>" (rings::folder_of), each thing in it ":clip:<pill
// id>:<n>". Core keeps them (Core.clips) until another ring opens or the ring goes. A pick goes on the clipboard and into
// the window the press was over (paste); a right click pins or unpins (Live::pin). Never logged: a copy's text, pixels
// or file names (N3).
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, Prefix},
    sync::atomic::Ordering,
};

use serde_json::{json, Value};
use windows::Win32::{
    Graphics::Imaging::{
        GUID_WICPixelFormat32bppPRGBA, IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone, WICBitmapInterpolationModeHighQualityCubic,
        WICBitmapPaletteTypeCustom,
    },
    System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
};

use super::{Entry, Kind};
use crate::{
    attach::{self, MemIcon},
    core::{
        answers::base64,
        bookmarks::ring::{field_item, item, label, look, pages, ring_of, Sent, MATCHES},
        capture,
        files::{rank::folded, thumbs},
    },
    notes_files, pure,
};

pub const CLIP: &str = ":clip:";

pub fn is_clip(id: &str) -> bool {
    id.starts_with(CLIP)
}

// The ring a Clipboard history pill opens
pub fn pill_ring(pill: &str) -> String {
    format!("{CLIP}{pill}")
}

// How a Clipboard history step shows the copies (its `show`): "ring" a ring, anything else the clipboard panel (as
// store::norm_clipboard writes it)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    Panel,
    Ring,
}

pub fn show_of(step: &Value) -> Show {
    if step["show"] == "ring" {
        Show::Ring
    } else {
        Show::Panel
    }
}

// A pill with a step that shows the clipboard panel (Core::clip_arm)
pub fn opens_panel(pill: &Value) -> bool {
    pill["steps"].as_array().is_some_and(|s| s.iter().any(|st| st["type"] == "clipboard" && show_of(st) == Show::Panel))
}

// The pill a ring or item id of ours belongs to
fn pill_of(id: &str) -> Option<&str> {
    id.strip_prefix(CLIP).map(|rest| rest.split(':').next().unwrap_or(rest)).filter(|p| !p.is_empty())
}

// Why there's no ring to show (the status pill's text)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Miss {
    Off,
    Empty,
}

impl Miss {
    pub fn text(self) -> &'static str {
        match self {
            Miss::Off => "Clipboard history is off",
            Miss::Empty => "No copies yet",
        }
    }
}

// (25 pins, or 64 MB of pinned pictures)
const PINS_FULL: &str = "No room to pin more";
// A picture's thumbnail and a file type's icon, px (Look::of fits it to the pill)
const THUMB: u32 = 64;
// A pill's name at most, in characters (bookmarks::ring::label's)
const NAME_MOST: usize = 18;
// The panel's page gets a text's first PANEL_TEXT characters, a longer one's first PANEL_FIND folded for its search, and
// the first PANEL_NAMES file names (panel_item)
const PANEL_TEXT: usize = 400;
const PANEL_FIND: usize = 4000;
const PANEL_NAMES: usize = 5;

// A copy as its ring shows it
pub struct Clip {
    id: u64,
    pinned: bool,
    label: String,
    icon: &'static str,   // a library icon: a copy's kind (and a picture or file whose icon couldn't be made)
    mem: Option<MemIcon>, // a picture's thumbnail or the first file's type icon, till the build keeps it (iconMem)
    kept: bool,           // kept by the build (attach::keep_mem_icon, mem_key)
    find: String,         // what Search matches, folded: the text or the file names ("": a picture, never found)
}

pub struct Read {
    clips: Vec<Clip>,
}

// How many copies a ring or the panel would show (Try it's count); listening, the pinned file read on first use (a
// worker's: N1)
pub fn ready(show: Show) -> Result<usize, Miss> {
    can_show(super::LISTENING.load(Ordering::Relaxed), show, super::count)
}

// The panel opens on an empty history too (its page says "Nothing copied yet"); a ring needs a copy
fn can_show(listening: bool, show: Show, count: impl FnOnce() -> usize) -> Result<usize, Miss> {
    if !listening {
        return Err(Miss::Off);
    }
    match (count(), show) {
        (0, Show::Ring) => Err(Miss::Empty),
        (n, _) => Ok(n),
    }
}

// On a worker: the copies in the history's order (the pinned first, then the rest, each newest first), with their
// pictures' thumbnails and file types' icons; a PNG is decoded here, never on the UI thread (N1)
pub fn read() -> Result<Read, Miss> {
    ready(Show::Ring)?;
    let list = super::list();
    if list.is_empty() {
        return Err(Miss::Empty);
    }
    Ok(read_of(list))
}

// These copies as their ring shows them (a worker's: read)
pub(crate) fn read_of(list: Vec<Entry>) -> Read {
    let clips = in_sta(|| unsafe {
        let mut wic = notes_files::wic();
        list.into_iter().map(|e| clip_of(e, &mut wic)).collect()
    });
    Read { clips }
}

// The shell's type icons want a single-threaded apartment (as files::thumbs' workers have it); WIC works in either
fn in_sta<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let out = f();
        if com {
            CoUninitialize();
        }
        out
    }
}

// Try it's line: a count only (N3)
pub fn found(n: usize) -> String {
    format!("Would show {n} {}", if n == 1 { "copy" } else { "copies" })
}

// A copy's pill: a text's first line that isn't blank, a picture's thumbnail, the first file's name (+ how many more)
// with its type's icon (a name without an extension: a folder's)
unsafe fn clip_of(e: Entry, wic: &mut Option<IWICImagingFactory>) -> Clip {
    let (label, icon, mem, find) = match e.kind {
        Kind::Text(t) => (label(t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("")), "text", None, folded(&t)),
        Kind::Image { png, .. } => ("Image".to_string(), "media-image", wic.as_ref().and_then(|f| thumb(f, &png)), String::new()),
        Kind::Files(paths) => {
            let names: Vec<String> = paths.iter().map(|p| name_of(p)).collect();
            let ext = paths.first().and_then(|p| p.extension()).map_or(String::new(), |x| x.to_string_lossy().to_lowercase());
            let mem = if ext.is_empty() { None } else { thumbs::type_icon(wic, &ext, THUMB) };
            let mem = mem.map(|(b, _)| MemIcon { px: b.as_bytes().to_vec(), w: b.width(), h: b.height(), round: false });
            (files_label(&names), if ext.is_empty() { "folder" } else { "page" }, mem, folded(&names.join("\n")))
        }
    };
    Clip { id: e.id, pinned: e.pinned, label, icon, mem, kept: false, find }
}

// A path's last part; a root's, its drive ("D:") or share ("private" of \\nas\private): never the whole path (N116)
fn name_of(p: &Path) -> String {
    if let Some(n) = p.file_name() {
        return n.to_string_lossy().into_owned();
    }
    let Some(Component::Prefix(pre)) = p.components().next() else { return String::new() };
    match pre.kind() {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", d as char),
        Prefix::UNC(_, n) | Prefix::VerbatimUNC(_, n) | Prefix::Verbatim(n) | Prefix::DeviceNS(n) => n.to_string_lossy().into_owned(),
    }
}

// The first file's name, cut with … so " +N" (the others) still fits
fn files_label(names: &[String]) -> String {
    let first = names.first().map_or("", String::as_str);
    let more = if names.len() > 1 { format!(" +{}", names.len() - 1) } else { String::new() };
    let room = NAME_MOST - more.chars().count();
    let name = if first.chars().count() > room { format!("{}…", pure::cut_chars(first, room - 1).trim_end()) } else { first.to_string() };
    name + &more
}

// A picture's middle square, THUMB px (never enlarged), premultiplied; decoded through a scaler, so a big one is never
// held whole. A PNG only (super::is_png)
pub(crate) unsafe fn thumb(f: &IWICImagingFactory, png: &[u8]) -> Option<MemIcon> {
    if !super::is_png(png) {
        return None;
    }
    notes_files::with_frame(f, png, |frame| {
        let (w, h) = notes_files::size_of_frame(frame)?;
        let k = (THUMB as f64 / w.min(h) as f64).min(1.0);
        let (tw, th) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
        let scaler = f.CreateBitmapScaler().ok()?;
        scaler.Initialize(frame, tw, th, WICBitmapInterpolationModeHighQualityCubic).ok()?;
        let conv = f.CreateFormatConverter().ok()?;
        conv.Initialize(&scaler, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut px = vec![0u8; tw as usize * th as usize * 4];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut px).ok()?;
        let (px, w, h) = pure::fit_box(&px, tw, th, THUMB, true);
        Some(MemIcon { px, w, h, round: true })
    })
}

// A kept icon's key (an item's iconMem)
fn mem_key(copy: u64) -> String {
    format!("clip:{copy}")
}

// The copies whose text or file names hold every word typed (case and accents aside), in the ring's order, MATCHES at
// most; a picture never (nothing typed: none)
fn find(clips: &[Clip], text: &str) -> Vec<usize> {
    let words: Vec<String> = text.split_whitespace().map(folded).collect();
    if words.is_empty() {
        return Vec::new();
    }
    clips.iter().enumerate().filter(|(_, c)| words.iter().all(|w| c.find.contains(w.as_str()))).map(|(i, _)| i).take(MATCHES).collect()
}

// The copies' ids in the ring's order and their pins (list's, nothing cloned); on the UI thread, so none before the
// pinned file was read (N1)
fn order() -> Vec<(u64, bool)> {
    super::edit_loaded(|h| h.items.iter().filter(|e| e.pinned).chain(h.items.iter().filter(|e| !e.pinned)).map(|e| (e.id, e.pinned)).collect())
        .unwrap_or_default()
}

// On a worker: the copy on the clipboard as Rondell's own write, then into `target` as the paste step's text goes
// (capture::paste_clipboard); the clipboard isn't put back. Err: the status pill's text.
pub fn paste(copy: u64, target: isize) -> Result<(), String> {
    let breaks = super::edit(|h| h.items.iter().any(|e| e.id == copy && matches!(&e.kind, Kind::Text(t) if t.contains(['\r', '\n']))));
    super::put(copy)?;
    capture::paste_clipboard(target, breaks).map_err(|_| "Copied to Clipboard".to_string())
}

// What the clipboard panel's page gets of a copy (clip_panel.rs, N116): its id as text, a text's first PANEL_TEXT
// characters (a longer one's first PANEL_FIND folded as `find`, what its search matches), a picture's size, the first
// PANEL_NAMES file names and how many more; never a path or a whole long text
pub fn panel_item(e: &Entry) -> Value {
    let mut it = json!({"id": e.id.to_string(), "pinned": e.pinned});
    match &e.kind {
        Kind::Text(t) => {
            it["kind"] = "text".into();
            let text = pure::cut_chars(t, PANEL_TEXT);
            it["text"] = text.into();
            if text.len() < t.len() {
                // (folding can lengthen it: cut again)
                it["find"] = pure::cut_chars(&folded(pure::cut_chars(t, PANEL_FIND)), PANEL_FIND).into();
            }
        }
        Kind::Image { w, h, .. } => {
            it["kind"] = "image".into();
            (it["w"], it["h"]) = ((*w).into(), (*h).into());
        }
        Kind::Files(paths) => {
            it["kind"] = "files".into();
            it["names"] = paths.iter().take(PANEL_NAMES).map(|p| name_of(p)).collect::<Vec<_>>().into();
            if paths.len() > PANEL_NAMES {
                it["more"] = (paths.len() - PANEL_NAMES).into();
            }
        }
    }
    it
}

// On a worker: each picture's thumbnail and each file list's first type icon not in `have`, as a PNG data: URL for the
// panel's page (`got`, as each is made, in list order); nothing for a text, a folder or one that couldn't be made
pub fn panel_icons(list: &[Entry], have: &HashSet<u64>, mut got: impl FnMut(u64, String)) {
    panel_mems(list, have, |wic, id, m| {
        if let Some(png) = wic.and_then(|f| unsafe { thumbs::png(f, &m.px, m.w, m.h) }) {
            got(id, format!("data:image/png;base64,{}", base64(&png)));
        }
    });
}

// panel_icons' pictures as pixels, with the worker's WIC factory
pub fn panel_mems(list: &[Entry], have: &HashSet<u64>, mut got: impl FnMut(Option<&IWICImagingFactory>, u64, MemIcon)) {
    in_sta(|| unsafe {
        let mut wic = notes_files::wic();
        for e in list.iter().filter(|e| !have.contains(&e.id)) {
            let mem = match &e.kind {
                Kind::Text(_) => None,
                Kind::Image { png, .. } => wic.as_ref().and_then(|f| thumb(f, png)),
                Kind::Files(paths) => {
                    let ext = paths.first().and_then(|p| p.extension()).map_or(String::new(), |x| x.to_string_lossy().to_lowercase());
                    let icon = if ext.is_empty() { None } else { thumbs::type_icon(&mut wic, &ext, THUMB) };
                    icon.map(|(b, _)| MemIcon { px: b.as_bytes().to_vec(), w: b.width(), h: b.height(), round: false })
                }
            };
            if let Some(m) = mem {
                got(wic.as_ref(), e.id, m);
            }
        }
    });
}

// On a worker: the panel's Pin or Unpin. Err: the status pill's text (the copy is gone, no room for another pin)
pub fn pin_copy(copy: u64, on: bool) -> Result<(), &'static str> {
    if !super::edit(|h| h.items.iter().any(|e| e.id == copy)) {
        return Err(super::GONE);
    }
    if !super::pin(copy, on) {
        return Err(PINS_FULL);
    }
    Ok(())
}

// A ring of ours: its copies, its pages' commands, the page on screen and, paged, its Search
struct Shown {
    clips: Vec<Clip>,
    pages: Vec<Value>,
    page: usize,
    search: Option<Search>,
}

// A paged ring's Search: its field's id, what the open field holds (None: closed) and what the ring on screen shows for it
#[derive(Default)]
struct Search {
    field: String,
    text: Option<String>,
    sent: Option<Sent>,
}

// The rings, copies and page turns the rings on screen hold, by id (Core.clips)
#[derive(Default)]
pub struct Live {
    rings: HashMap<String, Shown>,
    copies: HashMap<String, (u64, bool)>,    // an item: its copy's id and pin
    turns: HashMap<String, (String, usize)>, // a Previous or Next pill: its ring and the page it shows
    next: u64,
    pub asked: Option<String>, // the ring a worker reads for (only the latest asked opens)
}

impl Live {
    // The thumbnails go with them
    pub fn clear(&mut self) {
        self.rings.clear();
        self.copies.clear();
        self.turns.clear();
        self.asked = None;
        attach::forget_mem_icons();
    }

    // A ring's command as built, at the page it was left on (a way back returns there)
    pub fn cmd(&self, id: &str) -> Option<Value> {
        let s = self.rings.get(id)?;
        s.pages.get(s.page).cloned()
    }

    // A Previous or Next pill: its ring is on that page now (its Search closed), and this is its command
    pub fn turn(&mut self, id: &str) -> Option<Value> {
        let (ring, page) = self.turns.get(id)?;
        let s = self.rings.get_mut(ring)?;
        s.page = *page;
        if let Some(q) = s.search.as_mut() {
            (q.text, q.sent) = (None, None);
        }
        s.pages.get(*page).cloned()
    }

    // A copy a ring shows: its id in the history
    pub fn copy(&self, id: &str) -> Option<u64> {
        self.copies.get(id).map(|c| c.0)
    }

    fn id(&mut self, pill: &str) -> String {
        self.next += 1;
        format!("{CLIP}{pill}:{}", self.next)
    }

    // A copy's item, kept by its id: its kept icon (iconMem), else its kind's; pinned: the badge (overlay.slint)
    fn clip_item(&mut self, pill: &str, c: &Clip, only: bool, color: &str) -> Value {
        let t = self.id(pill);
        let mut it = item(&t, &c.label, only, color);
        it["icon"] = c.icon.into();
        if c.kept {
            it["iconMem"] = mem_key(c.id).into();
        }
        it["pinned"] = c.pinned.into();
        self.copies.insert(t, (c.id, c.pinned));
        it
    }

    // Ring `id`'s pages for these copies in order, as a ring of bookmarks' (bookmarks::ring Live::build): up to 10 one
    // ring, else 8 a page between Previous and Next (folder items of their own id, "turn": true), the first led by Search
    // (`field`); in the look of the ring the pill is in
    fn lay_out(&mut self, settings: &Value, id: &str, clips: &[Clip], field: Option<&str>) -> Vec<Value> {
        let (pill_id, ring, only, color) = look(settings, pill_of(id).unwrap_or(""));
        let turn = |live: &mut Live, to: usize, title: &str, icon: &str| {
            let t = live.id(&pill_id);
            live.turns.insert(t.clone(), (id.to_string(), to));
            let mut it = item(&t, title, only, &color);
            (it["icon"], it["folder"], it["turn"]) = (icon.into(), t.into(), true.into());
            it
        };
        let ranges = pages(clips.len());
        let mut cmds = Vec::new();
        for (k, range) in ranges.iter().enumerate() {
            let mut items = Vec::new();
            if let Some(f) = field.filter(|_| k == 0) {
                items.push(field_item(f, false, only, &color));
            }
            if k > 0 {
                items.push(turn(self, k - 1, "Previous", "nav-arrow-up"));
            }
            for c in &clips[range.clone()] {
                items.push(self.clip_item(&pill_id, c, only, &color));
            }
            if k + 1 < ranges.len() {
                items.push(turn(self, k + 1, "Next", "nav-arrow-down"));
            }
            cmds.push(ring_of(settings, ring, id, items));
        }
        cmds
    }

    // The ring `id` for what was read, its first page's command; the icons made on the worker are kept for Look::of
    pub fn build(&mut self, settings: &Value, id: &str, read: Read) -> Value {
        let mut clips = read.clips;
        for c in &mut clips {
            if let Some(m) = c.mem.take() {
                attach::keep_mem_icon(mem_key(c.id), m);
                c.kept = true;
            }
        }
        let search = (pages(clips.len()).len() > 1).then(|| Search { field: self.id(pill_of(id).unwrap_or("")), ..Default::default() });
        let pages = self.lay_out(settings, id, &clips, search.as_ref().map(|q| q.field.as_str()));
        let first = pages.first().cloned().unwrap_or_default();
        self.rings.insert(id.to_string(), Shown { clips, pages, page: 0, search });
        first
    }

    // Search opened on ring `id` (on its first page, the field empty)
    pub fn search_open(&mut self, id: &str) {
        if let Some(q) = self.rings.get_mut(id).and_then(|s| s.search.as_mut()) {
            (q.text, q.sent) = (Some(String::new()), Some(Sent::First));
        }
    }

    // The Search field on ring `id` holds `text`: the ring for it, if it isn't on screen already: nothing typed, its first
    // page; else the field and the matches (find), kept by their ids
    pub fn typed(&mut self, settings: &Value, id: &str, text: &str) -> Option<Value> {
        let mut s = self.rings.remove(id)?;
        let cmd = self.typed_in(settings, id, &mut s, text);
        self.rings.insert(id.to_string(), s);
        cmd
    }

    fn typed_in(&mut self, settings: &Value, id: &str, s: &mut Shown, text: &str) -> Option<Value> {
        let (pill_id, ring, only, color) = look(settings, pill_of(id).unwrap_or(""));
        let q = s.search.as_mut().filter(|q| q.text.is_some())?; // (open: search_open)
        q.text = Some(text.to_string());
        let want = if text.trim().is_empty() { Sent::First } else { Sent::Found(find(&s.clips, text)) };
        if q.sent.as_ref() == Some(&want) {
            return None;
        }
        let field = field_item(&q.field, true, only, &color);
        let cmd = match &want {
            Sent::First => {
                let mut cmd = s.pages.first()?.clone();
                (cmd["items"][0]["label"], cmd["items"][0]["icon"]) = (field["label"].clone(), field["icon"].clone());
                cmd
            }
            Sent::Found(found) => {
                let mut items = vec![field];
                for &i in found {
                    items.push(self.clip_item(&pill_id, &s.clips[i], only, &color));
                }
                ring_of(settings, ring, id, items)
            }
        };
        if let Some(q) = s.search.as_mut() {
            q.sent = Some(want);
        }
        Some(cmd)
    }

    // Enter in the Search field on ring `id`: the first match's copy
    pub fn enter(&self, id: &str, text: &str) -> Option<u64> {
        let s = self.rings.get(id)?;
        find(&s.clips, text).first().map(|&i| s.clips[i].id)
    }

    // A right click on `item`: its copy pinned or unpinned, and its ring's command again for in place, the pinned first (the
    // page it was on; Search open: for what the field holds). None: not a copy (Search, Previous, Next) or no ring. Err: the
    // status pill's text (the copy is gone, no room for another pin).
    pub fn pin(&mut self, settings: &Value, item: &str) -> Result<Option<Value>, &'static str> {
        let Some(&(copy, pinned)) = self.copies.get(item) else { return Ok(None) };
        if !order().iter().any(|o| o.0 == copy) {
            return Err(super::GONE);
        }
        if !super::pin(copy, !pinned) {
            return Err(PINS_FULL);
        }
        let id = pill_ring(pill_of(item).unwrap_or(""));
        let Some(mut s) = self.rings.remove(&id) else { return Ok(None) };
        let mut by_id: HashMap<u64, Clip> = s.clips.drain(..).map(|c| (c.id, c)).collect();
        s.clips = order().into_iter().filter_map(|(i, p)| by_id.remove(&i).map(|c| Clip { pinned: p, ..c })).collect();
        let field = s.search.as_ref().map(|q| q.field.clone());
        s.pages = self.lay_out(settings, &id, &s.clips, field.as_deref());
        s.page = s.page.min(s.pages.len().saturating_sub(1));
        let text = s.search.as_mut().and_then(|q| {
            q.sent = None;
            q.text.clone()
        });
        let cmd = match text {
            Some(t) => self.typed_in(settings, &id, &mut s, &t),
            None => s.pages.get(s.page).cloned(),
        };
        self.rings.insert(id, s);
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;
    use crate::core::{engine, rings};

    fn settings() -> Value {
        json!({"panel": {"theme": "dark"}, "ringPick": {"sub": "hover", "hoverMs": 400},
            "rings": [{"id": "main", "pick": {"sub": "release", "beside": false}, "look": {"formation": "circle"}, "pills": [
                {"id": "clip", "slot": "top", "color": "#123456", "steps": [{"type": "clipboard", "show": "ring"}]}]}]})
    }

    fn clip(id: u64, pinned: bool, kind: Kind) -> Clip {
        in_sta(|| unsafe { clip_of(Entry { id, kind, pinned }, &mut notes_files::wic()) })
    }

    fn text(id: u64, t: &str) -> Clip {
        clip(id, false, Kind::Text(t.into()))
    }

    fn labels(cmd: &Value) -> Vec<String> {
        cmd["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn ids() {
        assert_eq!(pill_ring("clip"), ":clip:clip");
        assert!(is_clip(":clip:clip:3") && !is_clip("clip") && !is_clip(":bm:clip"));
        assert_eq!((pill_of(":clip:clip"), pill_of(":clip:clip:12"), pill_of("clip"), pill_of(":clip:")), (Some("clip"), Some("clip"), None, None));
        // Neither a ring nor a pill is found by our ids, nor an Ask me pick
        assert!(rings::find_ring(&settings(), ":clip:clip").is_none() && engine::find_pill(&settings(), ":clip:clip:1").is_none());
        assert!(engine::ask_pick(":clip:clip:1").is_none());
        assert_eq!((found(1), found(7)), ("Would show 1 copy".to_string(), "Would show 7 copies".to_string()));
    }

    // The step (engine::clipboard_step) and the folder (rings::folder_of) show a ring only for "ring"; missing or
    // unknown: the panel
    #[test]
    fn the_panel_unless_ring() {
        assert_eq!(show_of(&json!({"type": "clipboard", "show": "ring"})), Show::Ring);
        for show in [json!("panel"), json!("Ring"), json!(""), json!(true), json!(null)] {
            assert_eq!(show_of(&json!({"type": "clipboard", "show": show})), Show::Panel, "{show}");
        }
        assert_eq!(show_of(&json!({"type": "clipboard"})), Show::Panel);
        assert!(
            opens_panel(&json!({"steps": [{"type": "clipboard"}]}))
                && opens_panel(&json!({"steps": [{"type": "copy"}, {"type": "clipboard", "show": "panel"}]}))
        );
        assert!(
            !opens_panel(&json!({"steps": [{"type": "clipboard", "show": "ring"}]}))
                && !opens_panel(&json!({"steps": [{"type": "paste"}]}))
                && !opens_panel(&json!({}))
        );
    }

    // After a restart with nothing copied the panel still opens (an empty list); a ring of nothing doesn't; not
    // listening, neither
    #[test]
    fn the_panel_opens_on_an_empty_history() {
        assert_eq!(can_show(true, Show::Panel, || 0), Ok(0));
        assert_eq!(can_show(true, Show::Ring, || 0), Err(Miss::Empty));
        assert_eq!((can_show(true, Show::Panel, || 3), can_show(true, Show::Ring, || 3)), (Ok(3), Ok(3)));
        assert_eq!((can_show(false, Show::Panel, || 3), can_show(false, Show::Ring, || 3)), (Err(Miss::Off), Err(Miss::Off)));
    }

    // A text's first line that isn't blank, cut as a bookmark's title; files: the first name and how many more, its
    // type's icon (a name without an extension: a folder's); a picture: its thumbnail, square, round-cornered
    #[test]
    fn labels_each_kind() {
        let t = text(1, "\n   \n\t A very long first line of text here  \nsecond");
        assert_eq!((t.label.as_str(), t.icon, t.mem.is_none()), ("A very long first…", "text", true));
        assert_eq!(text(2, "Привет, мир").label, "Привет, мир");
        let files = |p: &[&str]| clip(3, false, Kind::Files(p.iter().map(PathBuf::from).collect()));
        let many = files(&[r"C:\Docs\quarterly-report-final.pdf", r"C:\b.txt", r"C:\c.txt"]);
        assert_eq!((many.label.as_str(), many.icon), ("quarterly-repo… +2", "page"));
        // (the shell may give no type icon under a parallel test load: then none)
        assert!(many.mem.as_ref().is_none_or(|m| !m.round && m.w <= THUMB && m.h <= THUMB), "the type's icon");
        assert_eq!(many.find, "quarterly-report-final.pdf\nb.txt\nc.txt", "the names, not the folders");
        let folder = files(&[r"D:\Фото\Отпуск"]);
        assert_eq!((folder.label.as_str(), folder.icon, folder.mem.is_none()), ("Отпуск", "folder", true));
        assert_eq!(files(&[r"C:\"]).label, "C:");
        let png = in_sta(|| unsafe {
            let f = notes_files::wic().unwrap();
            let px: Vec<u8> = (0..200 * 100).flat_map(|i| [(i % 200) as u8, 90, 160, 255]).collect();
            thumbs::png(&f, &px, 200, 100).unwrap()
        });
        let pic = clip(4, true, Kind::Image { png: png.into(), w: 200, h: 100 });
        assert_eq!((pic.label.as_str(), pic.icon, pic.pinned, pic.find.as_str()), ("Image", "media-image", true, ""));
        assert!(pic.mem.as_ref().is_some_and(|m| m.round && (m.w, m.h) == (THUMB, THUMB)), "its middle square");
        let broken = clip(5, false, Kind::Image { png: vec![1, 2, 3].into(), w: 1, h: 1 });
        assert!(broken.mem.is_none() && broken.icon == "media-image", "no thumbnail: the picture icon");
    }

    // Copies in the history's order on the slots, the pinned with their badge; a picture's thumbnail kept for Look::of
    // (iconMem) until the ring goes
    #[test]
    fn builds_a_ring() {
        let s = settings();
        let mut clips = vec![clip(9, true, Kind::Text("pinned".into())), text(8, "one")];
        clips[1].mem = Some(MemIcon { px: vec![255; 16], w: 2, h: 2, round: true });
        clips.push(clip(7, false, Kind::Files(vec![PathBuf::from(r"C:\a.txt")])));
        let mut live = Live::default();
        let cmd = live.build(&s, ":clip:clip", Read { clips });
        assert_eq!((cmd["cmd"].as_str(), cmd["ring"].as_str(), &cmd["pick"]), (Some("ring"), Some(":clip:clip"), &json!({"sub": "release"})));
        let items = cmd["items"].as_array().unwrap();
        assert_eq!(labels(&cmd), ["pinned", "one", "a.txt"], "no Search, no pages");
        assert_eq!(items.iter().map(|i| i["pinned"] == true).collect::<Vec<_>>(), [true, false, false]);
        assert_eq!((items[1]["iconMem"].as_str(), items[1]["icon"].as_str()), (Some("clip:8"), Some("text")));
        assert!(items[0]["iconMem"].is_null() && items.iter().all(|i| i["color"] == "#123456" && i["elide"] == true && i["folder"] == ""));
        assert!(attach::mem_icon("clip:8", 16).is_some());
        let ids: Vec<&str> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
        assert_eq!(ids, [":clip:clip:1", ":clip:clip:2", ":clip:clip:3"]);
        assert_eq!((live.copy(ids[0]), live.copy(ids[2]), live.copy(":clip:clip:9")), (Some(9), Some(7), None));
        assert_eq!(live.cmd(":clip:clip"), Some(cmd.clone()), "kept for the way back");
        live.clear();
        assert!(live.cmd(":clip:clip").is_none() && live.copy(ids[0]).is_none() && attach::mem_icon("clip:8", 16).is_none(), "the thumbnails go with it");
    }

    // 30 copies: pages of 8, Search first, Previous and Next turning in place
    #[test]
    fn pages_thirty() {
        let s = settings();
        let clips: Vec<Clip> = (0..30).map(|i| text(100 - i, &format!("T{i}"))).collect();
        let mut live = Live::default();
        let first = live.build(&s, ":clip:clip", Read { clips });
        assert_eq!(labels(&first), ["Search", "T0", "T1", "T2", "T3", "T4", "T5", "T6", "T7", "Next"]);
        assert_eq!((first["items"][0]["field"].as_bool(), first["items"][0]["pinned"].is_null()), (Some(true), true));
        let next = first["items"][9]["id"].as_str().unwrap().to_string();
        assert!(live.copy(&next).is_none() && first["items"][9]["turn"] == true && first["items"][9]["folder"] == next.as_str());
        let two = live.turn(&next).unwrap();
        assert_eq!(labels(&two), ["Previous", "T8", "T9", "T10", "T11", "T12", "T13", "T14", "T15", "Next"]);
        let three = live.turn(two["items"][9]["id"].as_str().unwrap()).unwrap();
        let last = live.turn(three["items"][9]["id"].as_str().unwrap()).unwrap();
        assert_eq!(labels(&last), ["Previous", "T24", "T25", "T26", "T27", "T28", "T29"]);
        assert_eq!(live.cmd(":clip:clip"), Some(last.clone()));
        assert_eq!(live.turn(two["items"][0]["id"].as_str().unwrap()), Some(first));
    }

    // Every word in a text or a file's name (case and accents aside), in the ring's order; never a picture
    #[test]
    fn searches_texts_and_file_names() {
        let s = settings();
        let mut clips = vec![
            text(20, "Crème brûlée recipe"),
            clip(19, false, Kind::Files(vec![PathBuf::from(r"C:\Recipes\creme.docx"), PathBuf::from(r"C:\Recipes\x.txt")])),
            clip(18, false, Kind::Image { png: Vec::new().into(), w: 1, h: 1 }),
            text(17, "meeting notes\nthe crème of it"),
        ];
        clips.extend((0..10).map(|i| text(i, &format!("other {i}"))));
        assert_eq!(find(&clips, "creme"), [0, 1, 3]);
        assert_eq!(find(&clips, "CRÈME recipe"), [0], "every word");
        assert_eq!(find(&clips, "recipes"), Vec::<usize>::new(), "a file's name, not its folder");
        assert_eq!(find(&clips, "image"), Vec::<usize>::new(), "never a picture");
        assert_eq!(find(&clips, "  "), Vec::<usize>::new());
        assert_eq!(find(&clips, "other"), (4..13).collect::<Vec<_>>(), "9 at most");
        let mut live = Live::default();
        let first = live.build(&s, ":clip:clip", Read { clips });
        assert_eq!(live.typed(&s, ":clip:clip", "creme"), None, "not open");
        live.search_open(":clip:clip");
        let cmd = live.typed(&s, ":clip:clip", "creme").unwrap();
        assert_eq!(labels(&cmd), ["", "Crème brûlée reci…", "creme.docx +1", "meeting notes"]);
        assert_eq!(cmd["items"][0]["id"], first["items"][0]["id"], "the field");
        assert_eq!(live.copy(cmd["items"][3]["id"].as_str().unwrap()), Some(17));
        assert_eq!(live.typed(&s, ":clip:clip", " creme "), None, "the same matches");
        let again = live.typed(&s, ":clip:clip", "").unwrap();
        assert_eq!((again["items"][0]["label"].as_str(), again["items"].as_array().unwrap().len()), (Some(""), 10), "the first page, the field blank");
        assert_eq!((live.enter(":clip:clip", "notes"), live.enter(":clip:clip", "pizza")), (Some(17), None));
    }

    // The panel's page gets an id as text, a text's first 400 characters, a picture's size, five file names and how many
    // more: never a path (N116); a picture's thumbnail and a file type's icon only as PNG data: URLs, a text none
    #[test]
    fn panel_items_hold_no_path() {
        let e = |id: u64, pinned: bool, kind: Kind| Entry { id, kind, pinned };
        let long = "Привет 你好 ".repeat(100);
        let t = panel_item(&e(7, true, Kind::Text(long.clone())));
        assert_eq!((&t["id"], &t["kind"], &t["pinned"]), (&json!("7"), &json!("text"), &json!(true)));
        assert_eq!(t["text"].as_str().unwrap().chars().count(), 400);
        assert!(long.starts_with(t["text"].as_str().unwrap()));
        // A longer text's search: its start folded, PANEL_FIND characters at most
        assert_eq!(t["find"].as_str(), Some(folded(&long).as_str()), "1,000 characters: all of it");
        let huge = panel_item(&e(12, false, Kind::Text(format!("{} needle", "ÀB ".repeat(2000)))));
        assert_eq!(huge["find"].as_str().unwrap().chars().count(), PANEL_FIND);
        assert!(huge["find"].as_str().unwrap().starts_with("ab ab ") && !huge["find"].as_str().unwrap().contains("needle"));
        let short = panel_item(&e(8, false, Kind::Text("short".into())));
        assert!(short["text"] == "short" && short.get("find").is_none(), "the preview is all of it");
        assert!(panel_item(&e(13, false, Kind::Text("x".repeat(400))))["find"].is_null());
        let png: std::sync::Arc<[u8]> = vec![0x89, b'P', b'N', b'G'].into();
        assert_eq!(panel_item(&e(9, false, Kind::Image { png, w: 320, h: 200 })), json!({"id": "9", "kind": "image", "pinned": false, "w": 320, "h": 200}));
        let paths: Vec<PathBuf> = (0..8).map(|i| PathBuf::from(format!(r"C:\Users\Ю\Docs\file {i}.txt"))).collect();
        let f = panel_item(&e(10, false, Kind::Files(paths)));
        assert_eq!(
            (&f["kind"], &f["names"], &f["more"]),
            (&json!("files"), &json!(["file 0.txt", "file 1.txt", "file 2.txt", "file 3.txt", "file 4.txt"]), &json!(3))
        );
        let one = panel_item(&e(11, false, Kind::Files(vec![PathBuf::from(r"D:\Фото\Отпуск")])));
        assert!(one["names"] == json!(["Отпуск"]) && one.get("more").is_none());
        // A root: its drive or share's name, never the path
        let roots = ["D:\\", r"\\nas\private", r"\\nas\private\", r"\\?\E:\", r"\\?\UNC\nas\home"];
        let roots = panel_item(&e(14, false, Kind::Files(roots.iter().map(PathBuf::from).collect())));
        assert_eq!(roots["names"], json!(["D:", "private", "private", "E:", "home"]));
        for it in [&t, &f, &one, &roots] {
            let s = it.to_string();
            assert!(!s.contains("Users") && !s.contains("Docs") && !s.contains("Фото") && !s.contains("nas") && !s.contains("\\\\"), "no path: {s}");
        }
        // (a picture's PNG made here; the shell may give no type icon under a parallel test load)
        let pic = in_sta(|| unsafe { thumbs::png(&notes_files::wic().unwrap(), &[200u8; 80 * 40 * 4], 80, 40).unwrap() });
        let list = vec![
            e(1, false, Kind::Text("a".into())),
            e(2, false, Kind::Image { png: pic.into(), w: 80, h: 40 }),
            e(3, false, Kind::Files(vec![PathBuf::from(r"C:\a.pdf")])),
        ];
        let mut got = Vec::new();
        panel_icons(&list, &HashSet::new(), |id, url| got.push((id, url)));
        assert_eq!(got.first().map(|g| g.0), Some(2), "the picture's, first; never a text's");
        assert!(got.iter().all(|(id, url)| *id != 1 && url.starts_with("data:image/png;base64,")));
        let png = crate::qsguard::base64_decode(got[0].1.strip_prefix("data:image/png;base64,").unwrap()).unwrap();
        assert_eq!((u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap())), (40, 40), "the middle square");
        let mut again = Vec::new();
        panel_icons(&list, &HashSet::from([2, 3]), |id, _| again.push(id));
        assert!(again.is_empty(), "those the panel has aren't made again");
    }

    // A right click pins or unpins the copy in the history and redraws its ring, the pinned first; Search, Previous and
    // Next aren't copies; a copy gone says so
    #[test]
    fn pins_and_redraws() {
        let s = settings();
        let add = |t: &str| {
            super::super::edit(|h| {
                h.add(Kind::Text(t.to_string()));
                h.items[0].id
            })
        };
        let ids: Vec<u64> = ["ring pin a", "ring pin b", "ring pin c"].into_iter().map(add).collect();
        let (c, b) = (ids[2], ids[1]); // newest first: c, b, a
        let clips = vec![text(c, "ring pin c"), text(b, "ring pin b"), text(ids[0], "ring pin a")];
        let mut live = Live::default();
        let cmd = live.build(&s, ":clip:clip", Read { clips });
        let b_item = cmd["items"][1]["id"].as_str().unwrap().to_string();
        let again = live.pin(&s, &b_item).unwrap().unwrap();
        assert_eq!(labels(&again)[0], "ring pin b", "pinned first");
        assert_eq!(again["items"][0]["pinned"], true);
        assert!(super::super::list().iter().any(|e| e.id == b && e.pinned));
        let unpin = live.pin(&s, again["items"][0]["id"].as_str().unwrap()).unwrap().unwrap();
        assert!(unpin["items"].as_array().unwrap().iter().all(|i| i["pinned"] == false));
        assert!(super::super::list().iter().any(|e| e.id == b && !e.pinned));
        assert_eq!(live.pin(&s, ":clip:clip:999"), Ok(None), "not a copy");
        super::super::edit(|h| h.items.retain(|e| e.id != c));
        assert_eq!(
            live.pin(&s, unpin["items"][labels(&unpin).iter().position(|l| l == "ring pin c").unwrap()]["id"].as_str().unwrap()),
            Err(super::super::GONE)
        );
        super::super::edit(|h| h.items.retain(|e| !ids.contains(&e.id)));
    }
}
