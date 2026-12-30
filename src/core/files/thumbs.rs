// Find files' icons (docs/find-files.md, The rows' icons): each row's file as Explorer shows it, made by the shell on THREADS
// workers of their own (STA, COM set up once each), never the UI thread. The bar asks for a list's files in row order,
// so the rows in view come first; a newer list drops what still waits for an older one. Each comes back as
// CoreMsg::FindIcon for its list (gen) and replaces the kind's glyph; a file without one keeps the glyph.
// - A file whose type has a thumbnail handler (photos, videos, documents that have one) asks for a thumbnail only
//   (SIIGBF_THUMBNAILONLY): it fills the tile, square, its corners cut round here. None: its type's icon.
// - A type whose icon comes from inside each file (programs, icon files: pure::icon_per_file) gets that file's icon.
// - Everything else, and what the above couldn't make, gets its type's icon, from the extension alone (SHGetFileInfo
//   with SHGFI_USEFILEATTRIBUTES), once per extension: no file's own icon handler runs for it, so a shortcut or .scf
//   naming a share on another PC never makes Windows contact it.
// - A cloud placeholder, an offline file, a link (any reparse point but a cloud provider's file that's here) or a file
//   on a network share or drive gets only its type's icon: a thumbnail or the file's own icon could fetch it.
// Shell extensions run in this process, as in Explorer: a worker busy on one file for STUCK counts as hung and the next
// list starts another, MOST alive at most. Nothing about a file is logged.
// The note window's file rows use the same workers (cards: Owner::Note, a thumbnail only, whole, as a PNG data URL); each
// owner's newer request replaces only its own jobs, so a Find files list never drops a note's.
use std::{
    collections::{HashMap, VecDeque},
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Condvar, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

use serde_json::json;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Foundation::SIZE,
        Graphics::{
            Gdi::{CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP},
            Imaging::{
                CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPRGBA, GUID_WICPixelFormat32bppRGBA, IWICBitmapSource,
                IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom,
            },
        },
        Storage::FileSystem::{
            FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, GetDriveTypeW, FILE_ATTRIBUTE_NORMAL, FIND_FIRST_EX_FLAGS, WIN32_FIND_DATAW,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, IBindCtx, StructuredStorage::IPropertyBag2, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            COINIT_DISABLE_OLE1DDE, STREAM_SEEK_END, STREAM_SEEK_SET,
        },
        UI::{
            Shell::{
                AssocQueryStringW, IShellItemImageFactory, SHCreateItemFromParsingName, SHCreateMemStream, SHGetFileInfoW, ASSOCF_NONE,
                ASSOCSTR_SHELLEXTENSION, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES, SIIGBF, SIIGBF_BIGGERSIZEOK, SIIGBF_CROPTOSQUARE,
                SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
            },
            WindowsAndMessaging::DestroyIcon,
        },
    },
};

use super::{rules, send, spawn_job, CoreMsg};
use crate::{
    core::answers::base64,
    pure::{self, IconKey},
};

const THREADS: usize = 3; // a slow first thumbnail (a long video) doesn't hold the rest back
const MOST: usize = 6; // workers alive, hung ones included
const STUCK: Duration = Duration::from_secs(10);
const TILE: f32 = 32.0; // overlay.slint's tile, logical px: a thumbnail fills it
const ICON: f32 = 24.0; // an icon inside it
const CARD: f32 = 430.0; // the notes panel's hover preview, logical px wide
const KEPT: usize = 256; // files' own images (and that they have none) kept, the least recently used going first
const LARGEST: u32 = 2048; // a bitmap side the shell may hand back, at most
const DRIVE_REMOTE: u32 = 4;
const DIRECTORY: u32 = 0x10;
// The shell extensions that make thumbnails: IThumbnailProvider, and the older IExtractImage
const THUMBNAILERS: [&str; 2] = ["{e357fccd-a995-4576-b01f-234630154e96}", "{BB2E617C-0920-11d1-9A0B-00C04FC2D6C1}"];

#[link(name = "kernel32")]
extern "system" {
    pub(crate) fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
}
pub(crate) const SEM_FAILCRITICALERRORS: u32 = 1; // no "insert a disk" box for a drive that's gone

// An image for a row: premultiplied RGBA, and whether it's a thumbnail (fills the tile) or an icon (inside it)
pub type Img = (SharedPixelBuffer<Rgba8Pixel>, bool);

// Whose image a job makes: a Find files list's row (its list's gen) or a note's file row (its file id)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Owner {
    Find,
    Note,
}

#[derive(Debug, PartialEq)]
struct Job {
    owner: Owner,
    gen: i32,
    id: String,
    path: PathBuf,
    px: (u32, u32), // Find: tile and icon; Note: the card's side
}

// What waits: each owner's latest files, in row order (the note's: of the note `note`); each busy worker's file and
// since when; the files a shell extension hung on (never asked for again this session)
struct Queue {
    jobs: VecDeque<Job>,
    note: String,
    busy: Vec<(usize, Instant, PathBuf)>,
    hung: Vec<PathBuf>,
}

impl Queue {
    // An owner's new files in place of what waited for it (keep: after it, but a file waiting already isn't asked twice),
    // less the files a worker has been stuck on for STUCK (from now on hung, so a file that hangs its handler can't take
    // worker after worker); how many workers are stuck
    fn put(&mut self, owner: Owner, jobs: Vec<Job>, keep: bool, now: Instant) -> usize {
        let mut stuck = 0;
        for (_, since, path) in &self.busy {
            if now.saturating_duration_since(*since) >= STUCK {
                stuck += 1;
                if !self.hung.contains(path) {
                    self.hung.push(path.clone());
                }
            }
        }
        if !keep {
            self.jobs.retain(|j| j.owner != owner);
        }
        for j in jobs {
            if !self.hung.contains(&j.path) && !self.jobs.iter().any(|w| w.owner == owner && w.id == j.id && w.path == j.path) {
                self.jobs.push_back(j);
            }
        }
        stuck
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue { jobs: VecDeque::new(), note: String::new(), busy: Vec::new(), hung: Vec::new() });
static READY: Condvar = Condvar::new();
static ALIVE: AtomicUsize = AtomicUsize::new(0);
static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
struct Cache {
    types: HashMap<IconKey, Option<Img>>,        // a type's icon (None: it has none)
    files: HashMap<IconKey, (Option<Img>, u64)>, // a file's own image (None: it has none), when last used
    thumbnailers: HashMap<String, bool>,         // whether an extension has a thumbnail handler
    tick: u64,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn queue() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

fn cache<T>(f: impl FnOnce(&mut Cache) -> T) -> T {
    f(CACHE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Cache::default))
}

// A list on screen (UI thread): its files' icons are made in row order, at the monitor's scale; what waited for an older
// list is dropped (one being made still comes, for that list, and is ignored)
pub fn request(gen: i32, paths: Vec<PathBuf>, scale: f32) {
    if paths.is_empty() {
        forget();
        return;
    }
    let px = (pure::physical_px(TILE, scale), pure::physical_px(ICON, scale));
    let stuck =
        queue().put(Owner::Find, paths.into_iter().map(|path| Job { owner: Owner::Find, gen, id: String::new(), path, px }).collect(), false, Instant::now());
    start(stuck);
}

// More rows of list `gen` (rows added under it): asked after what waits for it, not in its place
pub fn request_more(gen: i32, paths: Vec<PathBuf>, scale: f32) {
    let px = (pure::physical_px(TILE, scale), pure::physical_px(ICON, scale));
    let stuck =
        queue().put(Owner::Find, paths.into_iter().map(|path| Job { owner: Owner::Find, gen, id: String::new(), path, px }).collect(), true, Instant::now());
    start(stuck);
}

// A note's files' previews (any thread), (file id, path) in row order, at the note's monitor's scale; each comes back
// as the App command {"cmd": "notes-thumb", id, url}. More for the same note wait after its others; what waited for
// another note is dropped.
pub fn cards(note: &str, files: Vec<(String, PathBuf)>, scale: f32) {
    let px = (pure::physical_px(CARD, scale), 0);
    let jobs = files.into_iter().map(|(id, path)| Job { owner: Owner::Note, gen: 0, id, path, px }).collect();
    let stuck = {
        let mut q = queue();
        let keep = q.note == note;
        q.note = note.to_string();
        q.put(Owner::Note, jobs, keep, Instant::now())
    };
    start(stuck);
}

fn start(stuck: usize) {
    READY.notify_all();
    // A worker that ended (a panic outside a file's own catch) or hangs in a shell extension is replaced
    for _ in 0..pure::workers_to_start(ALIVE.load(Ordering::SeqCst), stuck, THREADS, MOST) {
        ALIVE.fetch_add(1, Ordering::SeqCst);
        if !spawn_job("file icons", worker) {
            ALIVE.fetch_sub(1, Ordering::SeqCst);
            break;
        }
    }
}

// The bar closed or shows no files: nothing more is made for it
pub fn forget() {
    queue().jobs.retain(|j| j.owner != Owner::Find);
}

fn worker() {
    struct Alive(usize);
    impl Drop for Alive {
        fn drop(&mut self) {
            queue().busy.retain(|(id, ..)| *id != self.0);
            ALIVE.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let me = Alive(NEXT_ID.fetch_add(1, Ordering::SeqCst));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut());
    }
    let mut wic = None;
    loop {
        let job = {
            let mut q = queue();
            q.busy.retain(|(id, ..)| *id != me.0);
            loop {
                if let Some(j) = q.jobs.pop_front() {
                    q.busy.push((me.0, Instant::now(), j.path.clone()));
                    break j;
                }
                q = READY.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        // A file that panics a shell extension costs its icon only: the row keeps its glyph
        match job.owner {
            Owner::Find => {
                if let Ok(Some((pixels, thumb))) = catch_unwind(AssertUnwindSafe(|| image(&mut wic, &job.path, job.px.0, job.px.1))) {
                    send(CoreMsg::FindIcon { gen: job.gen, path: job.path, pixels, thumb });
                }
            }
            Owner::Note => {
                if let Ok(Some(url)) = catch_unwind(AssertUnwindSafe(|| unsafe { card(&mut wic, &job.path, job.px.0) })) {
                    send(CoreMsg::Command(json!({"cmd": "notes-thumb", "id": job.id, "url": url})));
                }
            }
        }
    }
}

// A note's file row's preview: the shell's thumbnail only, whole (no crop) and side px at most, as a PNG data URL. None
// for a type without a thumbnail handler, a folder, and what gets only its type's icon here (N57: network, cloud,
// offline, links): the row keeps its glyph.
unsafe fn card(wic: &mut Option<IWICImagingFactory>, path: &Path, side: u32) -> Option<String> {
    let p = path.to_string_lossy();
    if !path.is_absolute() || pure::unc_path(&p) || pure::drive_root(&p).is_some_and(|r| GetDriveTypeW(&HSTRING::from(r)) == DRIVE_REMOTE) {
        return None;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (attrs, _, _, tag) = stat(&p)?;
    if attrs & DIRECTORY != 0 || pure::icon_type_only(&p, Some(attrs), rules::cloud_tag(tag)) || !thumbnailer(&ext) {
        return None;
    }
    let (px, w, h) = shell_image(path, side, SIIGBF_THUMBNAILONLY)?;
    let (px, w, h) = pure::fit_box(&px, w, h, side, false);
    let png = png(factory(wic)?, &px, w, h)?;
    Some(format!("data:image/png;base64,{}", base64(&png)))
}

unsafe fn factory(wic: &mut Option<IWICImagingFactory>) -> Option<&IWICImagingFactory> {
    if wic.is_none() {
        *wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
    }
    wic.as_ref()
}

// Premultiplied RGBA as a PNG file's bytes
pub unsafe fn png(f: &IWICImagingFactory, rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let bitmap = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPRGBA, w * 4, rgba).ok()?;
    let straight = f.CreateFormatConverter().ok()?;
    straight.Initialize(&bitmap, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    encode_png(f, &straight.cast().ok()?)
}

// An image as a PNG file's bytes, made in memory
pub unsafe fn encode_png(f: &IWICImagingFactory, source: &IWICBitmapSource) -> Option<Vec<u8>> {
    let stream = SHCreateMemStream(None)?;
    let encoder = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).ok()?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
    let mut frame = None;
    encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
    let frame = frame?;
    frame.Initialize(None::<&IPropertyBag2>).ok()?;
    frame.WriteSource(source, std::ptr::null()).ok()?;
    frame.Commit().ok()?;
    encoder.Commit().ok()?;
    let mut len = 0u64;
    stream.Seek(0, STREAM_SEEK_END, Some(&mut len)).ok()?;
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut out = vec![0u8; len as usize];
    let mut read = 0u32;
    stream.Read(out.as_mut_ptr().cast(), len as u32, Some(&mut read)).ok().ok()?;
    (read as u64 == len).then_some(out)
}

// The row's image (see the top), from the cache when it can
fn image(wic: &mut Option<IWICImagingFactory>, path: &Path, tile: u32, icon: u32) -> Option<Img> {
    let p = path.to_string_lossy();
    // An app's row (shell:AppsFolder\…) or a Control Panel page's (shell:::{…}): the shell item's icon. A settings link
    // (ms-settings:, control …) has none: its glyph stays.
    if p.starts_with("shell:") {
        let key = pure::icon_key(&p, "", 0, 0, icon, true);
        if let Some((img, _)) = cache(|c| c.files.get(&key).cloned()) {
            return img;
        }
        let made = unsafe { file_icon(path, icon) };
        keep(key, made.clone());
        return made;
    }
    if !path.is_absolute() {
        return None;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (stat, type_only) = fetch_check(&p);
    let per_file = pure::icon_per_file(&ext);
    if let Some((_, modified, size, _)) = stat.filter(|_| !type_only) {
        if per_file || thumbnailer(&ext) {
            let key = pure::icon_key(&p, &ext, modified, size, tile, true);
            let own = cache(|c| {
                c.tick += 1;
                let tick = c.tick;
                c.files.get_mut(&key).map(|(img, used)| {
                    *used = tick;
                    img.clone()
                })
            });
            let own = own.unwrap_or_else(|| {
                let made = unsafe {
                    if per_file {
                        file_icon(path, icon)
                    } else {
                        thumbnail(path, tile)
                    }
                };
                keep(key, made.clone());
                made
            });
            if own.is_some() {
                return own;
            }
        }
    }
    // Its type's, from the extension alone: never a file's own icon handler (it could follow the file elsewhere)
    let key = pure::icon_key(&p, &ext, 0, 0, icon, false);
    if let Some(hit) = cache(|c| c.types.get(&key).cloned()) {
        return hit;
    }
    let made = unsafe { type_icon(wic, &ext, icon) };
    cache(|c| {
        if c.types.len() >= 512 {
            c.types.clear();
        }
        c.types.insert(key, made.clone());
    });
    made
}

// A file's own image, kept: the least recently used goes once KEPT are
fn keep(key: IconKey, img: Option<Img>) {
    cache(|c| {
        if c.files.len() >= KEPT {
            if let Some(old) = c.files.iter().min_by_key(|(_, (_, used))| *used).map(|(k, _)| k.clone()) {
                c.files.remove(&old);
            }
        }
        c.tick += 1;
        let tick = c.tick;
        c.files.insert(key, (img, tick));
    })
}

// Whether the extension's type has a thumbnail handler (photos and videos are always tried); never a type that names
// another file or place (a shortcut's thumbnail is its target's)
pub(crate) fn thumbnailer(ext: &str) -> bool {
    if ext.is_empty() || pure::points_elsewhere(ext) {
        return false;
    }
    if let Some(known) = cache(|c| c.thumbnailers.get(ext).copied()) {
        return known;
    }
    let assoc = HSTRING::from(format!(".{ext}"));
    let has = matches!(rules::kind(ext), "image" | "video")
        || THUMBNAILERS.iter().any(|iid| {
            let mut len = 0u32;
            unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_SHELLEXTENSION, &assoc, &HSTRING::from(*iid), None, &mut len).is_ok() }
        });
    cache(|c| c.thumbnailers.insert(ext.to_string(), has));
    has
}

// The file's stat (None on a network share: not even its attributes, that can wait on the network) and whether using
// its content could make Windows fetch it (pure::icon_type_only: a cloud placeholder, an offline file, a link, a network
// file, attributes that can't be read). The file isn't opened.
fn fetch_check(p: &str) -> (Option<(u32, u64, u64, u32)>, bool) {
    let stat = if remote(p) { None } else { stat(p) };
    (stat, pure::icon_type_only(p, stat.map(|s| s.0), stat.is_some_and(|s| rules::cloud_tag(s.3))))
}

// On a network share or a mapped network drive (nothing on the disk is touched to tell)
pub(crate) fn remote(p: &str) -> bool {
    pure::unc_path(p) || pure::drive_root(p).is_some_and(|r| unsafe { GetDriveTypeW(&HSTRING::from(r)) } == DRIVE_REMOTE)
}

// Would reading this file fetch it (the OCR's check before each picture, as an icon's; a Run pill's program icon)?
pub(crate) fn may_fetch(path: &str) -> bool {
    fetch_check(path).1
}

// (attributes, last write time, size, reparse tag), from the file's folder entry: the file isn't opened (opening a
// placeholder can fetch it) and a link isn't followed
pub(crate) fn stat(path: &str) -> Option<(u32, u64, u64, u32)> {
    // A wildcard would make it a search
    if path.rsplit(['\\', '/']).next().is_some_and(|name| name.contains(['*', '?'])) {
        return None;
    }
    // Past MAX_PATH only with the long-path prefix (as walk::read lists it)
    let path = match path {
        p if p.len() < 240 || p.starts_with("\\\\?\\") => p.to_string(),
        p if p.starts_with("\\\\") => format!("\\\\?\\UNC\\{}", &p[2..]),
        p => format!("\\\\?\\{p}"),
    };
    let mut d = WIN32_FIND_DATAW::default();
    let h = unsafe {
        FindFirstFileExW(&HSTRING::from(path.as_str()), FindExInfoBasic, &mut d as *mut _ as *mut c_void, FindExSearchNameMatch, None, FIND_FIRST_EX_FLAGS(0))
    }
    .ok()?;
    unsafe {
        let _ = FindClose(h);
    }
    let time = (d.ftLastWriteTime.dwHighDateTime as u64) << 32 | d.ftLastWriteTime.dwLowDateTime as u64;
    let tag = if d.dwFileAttributes & rules::REPARSE != 0 { d.dwReserved0 } else { 0 };
    Some((d.dwFileAttributes, time, (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64, tag))
}

// The shell's image of the file at about px (a bigger one is fine: it's made smaller here), as premultiplied RGBA
pub(crate) unsafe fn shell_image(path: &Path, px: u32, flags: SIIGBF) -> Option<(Vec<u8>, u32, u32)> {
    let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>).ok()?;
    let side = px as i32;
    let bmp = item.GetImage(SIZE { cx: side, cy: side }, flags | SIIGBF_BIGGERSIZEOK).ok()?;
    let mut pixels = read_bitmap(bmp)?;
    pure::shell_pixels(&mut pixels.0);
    Some(pixels)
}

// A thumbnail filling the tile: square, its corners cut round as the tile's (radius 10 of 32)
unsafe fn thumbnail(path: &Path, tile: u32) -> Option<Img> {
    let (px, w, h) = shell_image(path, tile, SIIGBF_THUMBNAILONLY | SIIGBF_CROPTOSQUARE)?;
    let (mut px, w, h) = pure::fit_box(&px, w, h, tile, true);
    pure::round_corners(&mut px, w, h, w as f32 * 10.0 / 32.0);
    Some((SharedPixelBuffer::clone_from_slice(&px, w, h), true))
}

// The file's own icon, as Explorer shows it
unsafe fn file_icon(path: &Path, icon: u32) -> Option<Img> {
    let (px, w, h) = shell_image(path, icon, SIIGBF_ICONONLY)?;
    let (px, w, h) = pure::fit_box(&px, w, h, icon, false);
    Some((SharedPixelBuffer::clone_from_slice(&px, w, h), false))
}

// A type's icon from its extension alone: the file is never touched. The system's large icon (32 px at 100 %), through
// WIC for its alpha or mask.
pub(crate) unsafe fn type_icon(wic: &mut Option<IWICImagingFactory>, ext: &str, icon: u32) -> Option<Img> {
    let name = HSTRING::from(if ext.is_empty() { "file".to_string() } else { format!("file.{ext}") });
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES;
    if SHGetFileInfoW(&name, FILE_ATTRIBUTE_NORMAL, Some(&mut info as *mut _), size_of::<SHFILEINFOW>() as u32, flags) == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let pixels = (|| {
        if wic.is_none() {
            *wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
        }
        let f = wic.as_ref()?;
        let bitmap = f.CreateBitmapFromHICON(info.hIcon).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        bitmap.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > LARGEST || h > LARGEST {
            return None;
        }
        let rgba = f.CreateFormatConverter().ok()?;
        rgba.Initialize(&bitmap, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        rgba.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some(pure::fit_box(&px, w, h, icon, false))
    })();
    let _ = DestroyIcon(info.hIcon);
    let (px, w, h) = pixels?;
    Some((SharedPixelBuffer::clone_from_slice(&px, w, h), false))
}

// The bitmap's pixels as 32-bit BGRA rows from the top, and the bitmap deleted
unsafe fn read_bitmap(bmp: HBITMAP) -> Option<(Vec<u8>, u32, u32)> {
    let mut info = BITMAP::default();
    let got = GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut c_void));
    let (w, h) = (info.bmWidth.unsigned_abs(), info.bmHeight.unsigned_abs());
    let pixels = (got != 0 && w > 0 && h > 0 && w <= LARGEST && h <= LARGEST).then(|| {
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, bmp, 0, h, Some(px.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        (lines == h as i32).then_some((px, w, h))
    });
    let _ = DeleteObject(bmp.into());
    pixels.flatten()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // A file a worker has been stuck on for STUCK is never queued again; one still within it is, as are the rest
    #[test]
    fn hung_files_are_left_out() {
        let t0 = Instant::now();
        let (a, b, c, d) = (PathBuf::from(r"C:\a.mp4"), PathBuf::from(r"C:\b.mp4"), PathBuf::from(r"C:\c.jpg"), PathBuf::from(r"C:\写真.jpg"));
        let find = |gen, paths: &[&PathBuf]| {
            paths.iter().map(|p| Job { owner: Owner::Find, gen, id: String::new(), path: (*p).clone(), px: (48, 36) }).collect::<Vec<_>>()
        };
        let waiting = |q: &Queue| q.jobs.iter().map(|j| (j.owner, j.path.clone(), j.gen)).collect::<Vec<_>>();
        let mut q =
            Queue { jobs: VecDeque::new(), note: String::new(), busy: vec![(1, t0, a.clone()), (2, t0 + Duration::from_secs(5), b.clone())], hung: Vec::new() };
        let now = t0 + STUCK + Duration::from_secs(1);
        assert_eq!(q.put(Owner::Find, find(4, &[&a, &b, &c]), false, now), 1, "one worker stuck");
        assert_eq!(waiting(&q), [(Owner::Find, b.clone(), 4), (Owner::Find, c.clone(), 4)]);
        q.busy.clear(); // the stuck worker came back: its file stays left out
        q.put(Owner::Find, find(5, &[&a, &c]), false, now);
        assert_eq!(waiting(&q), [(Owner::Find, c.clone(), 5)]);
        // A newer Find list leaves a note's jobs waiting, and a newer note leaves the list's
        let card = |id: &str, path: &PathBuf| Job { owner: Owner::Note, gen: 0, id: id.into(), path: path.clone(), px: (645, 0) };
        q.put(Owner::Note, vec![card("00000000000000f1", &d)], false, now);
        q.put(Owner::Find, find(6, &[&b]), false, now);
        assert_eq!(waiting(&q), [(Owner::Note, d.clone(), 0), (Owner::Find, b.clone(), 6)]);
        // More for the same note wait after its others (one already waiting isn't asked twice)
        q.put(Owner::Note, vec![card("00000000000000f2", &c), card("00000000000000f1", &d)], true, now);
        assert_eq!(waiting(&q), [(Owner::Note, d.clone(), 0), (Owner::Find, b.clone(), 6), (Owner::Note, c.clone(), 0)]);
        q.put(Owner::Note, Vec::new(), false, now);
        assert_eq!(waiting(&q), [(Owner::Find, b.clone(), 6)]);
    }

    // A file past MAX_PATH that the walk listed is stat'ed too (else the readers' check leaves it name-only)
    #[test]
    fn a_long_paths_attributes() {
        let root = std::env::temp_dir().join(format!("rondell-long-stat-{}", std::process::id()));
        let dir = (0..6).fold(root.clone(), |d, i| d.join(format!("{i}-{}", "x".repeat(40))));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notes.txt");
        std::fs::write(&file, "hi").unwrap();
        let path = file.to_str().unwrap();
        assert!(path.len() > 260);
        assert_eq!(stat(path).map(|s| s.2), Some(2));
        let _ = std::fs::remove_dir_all(&root);
    }

    // A note's preview: the thumbnail whole (a wide image stays wide), at most the card's side, as a PNG data URL; none
    // for a folder or a shortcut
    #[test]
    fn note_cards() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut wic = None;
            let dir = std::env::temp_dir().join(format!("rondell-cards-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let wide = dir.join("широкий.png");
            let px: Vec<u8> = (0..400 * 100).flat_map(|i| [(i % 251) as u8, 90, 200, 255]).collect();
            std::fs::write(&wide, png(factory(&mut wic).unwrap(), &px, 400, 100).unwrap()).unwrap();
            let url = card(&mut wic, &wide, 300).expect("a PNG's preview");
            let bytes = crate::qsguard::base64_decode(url.strip_prefix("data:image/png;base64,").unwrap()).unwrap();
            assert_eq!(&bytes[1..4], b"PNG");
            let (w, h) = (u32::from_be_bytes(bytes[16..20].try_into().unwrap()), u32::from_be_bytes(bytes[20..24].try_into().unwrap()));
            assert!(w <= 300 && w >= 4 * h - 4 && w <= 4 * h + 4, "{w}x{h}: not cropped to a square");
            std::fs::write(dir.join("a.lnk"), b"L").unwrap();
            assert!(card(&mut wic, &dir.join("a.lnk"), 300).is_none() && card(&mut wic, &dir, 300).is_none());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // A file that's here may be read; one Windows would fetch (offline, as a freed-up cloud file is), a network file or
    // a missing one may not: their attributes say so without opening them
    #[test]
    fn what_reading_would_fetch() {
        use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_OFFLINE};
        let f = std::env::temp_dir().join(format!("rondell-files-fetch-{}.png", std::process::id()));
        std::fs::write(&f, b"picture").unwrap();
        let p = f.to_string_lossy().to_string();
        assert!(!may_fetch(&p), "a file that's here");
        unsafe { SetFileAttributesW(&HSTRING::from(p.as_str()), FILE_ATTRIBUTE_OFFLINE) }.unwrap();
        assert!(may_fetch(&p), "offline");
        assert!(may_fetch(r"\\rondell-no-such-host\share\shot.png") && may_fetch(r"C:\no such folder\shot.png"));
        let _ = std::fs::remove_file(&f);
    }

    // The shell's images of real files, as a worker makes them: a photo's thumbnail (square, the tile's size, its corners
    // cut), a program's own icon, a text file's type icon (kept per extension), a network file's from its extension
    // alone; all premultiplied
    // The shell's image factory can fail a program's icon while another thread asks it for one: the tests that use it
    // take turns
    pub(crate) static SHELL: Mutex<()> = Mutex::new(());

    #[test]
    fn shell_images() {
        let _turn = SHELL.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let premultiplied = |img: &Img| img.0.as_slice().iter().all(|p| p.r <= p.a && p.g <= p.a && p.b <= p.a);
        let mut wic = None;
        let png = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("rondell.png");
        let thumb = image(&mut wic, &png, 48, 36).expect("a PNG's thumbnail");
        assert!(thumb.1 && (thumb.0.width(), thumb.0.height()) == (48, 48), "{}x{}", thumb.0.width(), thumb.0.height());
        assert_eq!(thumb.0.as_slice()[0].a, 0, "a cut corner");
        assert!(premultiplied(&thumb));
        let windir = std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".into());
        let exe = image(&mut wic, &Path::new(&windir).join("explorer.exe"), 48, 36).expect("a program's icon");
        assert!(!exe.1 && exe.0.width() <= 36 && exe.0.width() >= 24 && premultiplied(&exe));
        assert!(exe.0.as_slice().iter().any(|p| p.a == 255) && exe.0.as_slice().iter().any(|p| p.a == 0), "drawn with its alpha");
        let txt = std::env::temp_dir().join(format!("rondell-icon-{}.txt", std::process::id()));
        std::fs::write(&txt, "x").unwrap();
        let icon = image(&mut wic, &txt, 48, 36);
        let _ = std::fs::remove_file(&txt);
        assert!(icon.is_some_and(|i| !i.1 && premultiplied(&i)), "a text file's type icon");
        assert!(cache(|c| c.types.contains_key(&IconKey::Type("txt".into(), 36))), "kept for every .txt");
        let far = image(&mut wic, Path::new(r"\\rondell-no-such-host\share\photo.jpg"), 48, 30).expect("a network photo's type icon");
        assert!(!far.1, "never its thumbnail");
        // A file whose own icon names a share: its type's icon, and no file of the type ever gets its own
        let scf = std::env::temp_dir().join(format!("rondell-icon-{}.scf", std::process::id()));
        std::fs::write(&scf, "[Shell]\r\nCommand=2\r\nIconFile=\\\\rondell-no-such-host\\share\\i.ico\r\n").unwrap();
        let started = Instant::now();
        let icon = image(&mut wic, &scf, 48, 36);
        let _ = std::fs::remove_file(&scf);
        assert!(icon.is_none_or(|i| !i.1) && started.elapsed() < Duration::from_secs(2), "its type's icon, at once");
        assert!(cache(|c| c.files.keys().all(|k| !matches!(k, IconKey::File(p, ..) if p.ends_with(".scf")))));
    }
}
