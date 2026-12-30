// Files attached in the prompt bar. What a pill's model can read comes with each ring.
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::Value;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use windows::{
    core::{Interface, Result, PCWSTR},
    Win32::{
        Foundation::{GENERIC_READ, GENERIC_WRITE, HWND},
        Graphics::{
            Gdi::{HBITMAP, HPALETTE},
            Imaging::{
                CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppRGBA, IWICBitmapSource, IWICFormatConverter, IWICImagingFactory,
                IWICPalette, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapIgnoreAlpha, WICBitmapInterpolationModeHighQualityCubic,
                WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
            },
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, StructuredStorage::IPropertyBag2, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
            },
            DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard},
            Ole::{CF_BITMAP, CF_HDROP, CF_UNICODETEXT},
        },
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, DragQueryFileW, FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, HDROP, SIGDN_FILESYSPATH,
        },
    },
};

use crate::{
    app::{post, Msg},
    pure,
};

const MB: f64 = 1_000_000.0;

// What a pill's model can read: kinds of file, the largest image (0 = no limit of its own) and the largest request
// (files counted as base64), in MB; audio: the only audio extensions it takes (empty = any)
#[derive(Clone)]
pub struct Accept {
    pub name: String,
    pub kinds: Vec<String>,
    pub image_mb: f64,
    pub total_mb: f64,
    pub audio: Vec<String>,
}

impl Accept {
    // None for null: the pill has no AI step, so nothing can be attached
    pub fn from_json(v: &Value) -> Option<Self> {
        v.as_object()?;
        Some(Self {
            name: v["name"].as_str().unwrap_or("").to_string(),
            kinds: v["kinds"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect()).unwrap_or_default(),
            image_mb: v["imageMb"].as_f64().unwrap_or(0.0),
            total_mb: v["totalMb"].as_f64().unwrap_or(0.0),
            audio: v["audio"].as_array().map(|a| a.iter().filter_map(|e| e.as_str().map(str::to_lowercase)).collect()).unwrap_or_default(),
        })
    }

    // The extensions to offer in the file picker
    pub fn extensions(&self, kinds: &HashMap<String, String>) -> Vec<String> {
        let mut exts: Vec<String> = kinds
            .iter()
            .filter(|(e, k)| self.kinds.contains(k) && (*k != "audio" || self.audio.is_empty() || self.audio.contains(e)))
            .map(|(e, _)| e.clone())
            .collect();
        exts.sort();
        exts
    }
}

pub struct File {
    pub path: PathBuf,
    pub name: String,
    ext: String,
    kind: String,
    size: u64,
    pub thumb: Option<Image>,
    pub thumb_pending: bool, // an image whose thumbnail is still being decoded (thumbnails())
}

impl File {
    // kinds: extension -> "image" / "pdf" / "text" / "audio" / "video" (anything else is "other").
    // None for a folder or a file that's gone.
    pub fn new(path: PathBuf, kinds: &HashMap<String, String>) -> Option<Self> {
        let meta = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
        let name = path.file_name()?.to_string_lossy().into_owned();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = kinds.get(&ext).cloned().unwrap_or_else(|| "other".into());
        let thumb_pending = kind == "image";
        Some(Self { path, name, ext, kind, size: meta.len(), thumb: None, thumb_pending })
    }

    pub fn set_thumb(&mut self, pixels: Option<SharedPixelBuffer<Rgba8Pixel>>) {
        self.thumb = pixels.map(Image::from_rgba8);
        self.thumb_pending = false;
    }

    // "PDF · 120 KB"
    pub fn detail(&self) -> String {
        let size = if self.size >= 1_000_000 { format!("{:.1} MB", self.size as f64 / MB) } else { format!("{} KB", self.size.div_ceil(1000)) };
        let kind = match self.kind.as_str() {
            "image" => "Image".to_string(),
            "pdf" => "PDF".into(),
            "text" => "Text".into(),
            "audio" => "Audio".into(),
            "video" => "Video".into(),
            _ => self.ext.to_uppercase(),
        };
        if kind.is_empty() {
            size
        } else {
            format!("{kind} · {size}")
        }
    }

    // SVG path commands in a 24 x 24 box, drawn as strokes
    pub fn glyph(&self) -> &'static str {
        match self.kind.as_str() {
            "image" => "M 4 5 L 20 5 L 20 19 L 4 19 Z M 4 16 L 9 11 L 13 15 L 15 13 L 20 18",
            "audio" => "M 9 17 L 9 6 L 19 4 L 19 15 M 9 17 A 2.5 2.5 0 1 1 4 17 A 2.5 2.5 0 1 1 9 17 M 19 15 A 2.5 2.5 0 1 1 14 15 A 2.5 2.5 0 1 1 19 15",
            "video" => "M 3 6 L 15 6 L 15 18 L 3 18 Z M 15 10 L 21 7 L 21 17 L 15 14",
            "text" => "M 6 3 L 14 3 L 19 8 L 19 21 L 6 21 Z M 14 3 L 14 8 L 19 8 M 9 13 L 16 13 M 9 17 L 16 17",
            _ => "M 6 3 L 14 3 L 19 8 L 19 21 L 6 21 Z M 14 3 L 14 8 L 19 8",
        }
    }
}

// Why the model can't take each file ("" = it can); engine/model.rs attach_problem says the same before a call
pub fn problems(files: &[File], acc: &Accept) -> Vec<String> {
    let mut total = 0u64;
    files
        .iter()
        .map(|f| {
            if !acc.kinds.contains(&f.kind) {
                let what = match f.kind.as_str() {
                    "image" => "images".to_string(),
                    "pdf" => "PDFs".into(),
                    "text" => "text files".into(),
                    "audio" | "video" => f.kind.clone(),
                    _ if !f.ext.is_empty() => format!(".{} files", f.ext),
                    _ => f.name.clone(),
                };
                return format!("{} can't read {what}", acc.name);
            }
            if f.kind == "audio" && !acc.audio.is_empty() && !acc.audio.contains(&f.ext) {
                let exts: Vec<String> = acc.audio.iter().map(|e| e.to_uppercase()).collect();
                return format!("{} takes {} audio", acc.name, exts.join(" or "));
            }
            if f.kind == "image" && acc.image_mb > 0.0 && f.size as f64 > acc.image_mb * MB {
                return format!("{} takes images up to {} MB", acc.name, acc.image_mb);
            }
            total += f.size.div_ceil(3) * 4;
            if total as f64 > acc.total_mb * MB {
                return format!("{} takes up to {} MB of files", acc.name, acc.total_mb);
            }
            String::new()
        })
        .collect()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn wic() -> Option<IWICImagingFactory> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // winit already did (OLE drag and drop) on this thread
    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
}

// Decoding 20 photos takes a second or two: it runs on its own thread and each thumbnail comes back as Msg::Thumb
pub fn thumbnails(files: &[File], px: u32) {
    let paths: Vec<PathBuf> = files.iter().filter(|f| f.thumb_pending).map(|f| f.path.clone()).collect();
    if paths.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new().name("thumbnails".into()).spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        // WIC's factory is free-threaded; it's dropped before COM is let go
        if let Ok(f) = CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) {
            for path in paths {
                let pixels = thumbnail(&f, &path, px);
                let _ = slint::invoke_from_event_loop(move || post(Msg::Thumb(path, pixels)));
            }
        } else {
            for path in paths {
                let _ = slint::invoke_from_event_loop(move || post(Msg::Thumb(path, None)));
            }
        }
        if com {
            CoUninitialize();
        }
    });
    if let Err(e) = spawned {
        crate::log(&format!("thumbnails: {e}"));
    }
}

// The image's first frame, scaled to the size fit(w, h) picks, as 32-bit RGBA
unsafe fn decode(f: &IWICImagingFactory, path: &Path, fit: impl FnOnce(u32, u32) -> (u32, u32)) -> Option<(IWICFormatConverter, u32, u32)> {
    let name = wide(&path.to_string_lossy());
    let frame = f.CreateDecoderFromFilename(PCWSTR(name.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    let (mut w, mut h) = (0u32, 0u32);
    frame.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    let (tw, th) = fit(w, h);
    let (tw, th) = (tw.max(1), th.max(1));
    let scaler = f.CreateBitmapScaler().ok()?;
    scaler.Initialize(&frame, tw, th, WICBitmapInterpolationModeHighQualityCubic).ok()?;
    let rgba = f.CreateFormatConverter().ok()?;
    rgba.Initialize(&scaler, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
    Some((rgba, tw, th))
}

// A square from the middle of the image, px wide (never enlarged), with the chip's rounded corners cut out: the
// software renderer can't clip to rounded corners
fn thumbnail(f: &IWICImagingFactory, path: &Path, px: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    unsafe {
        let (rgba, tw, th) = decode(f, path, |w, h| {
            let s = (px as f64 / w.min(h) as f64).min(1.0);
            ((w as f64 * s).round() as u32, (h as f64 * s).round() as u32)
        })?;
        let side = tw.min(th);
        let rect = WICRect { X: ((tw - side) / 2) as i32, Y: ((th - side) / 2) as i32, Width: side as i32, Height: side as i32 };
        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
        rgba.CopyPixels(&rect, side * 4, buf.make_mut_bytes()).ok()?;
        let r = side as f32 * 0.25; // CHIP_H 48 : border-radius 12
        for (n, p) in buf.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = ((n as u32 % side) as f32 + 0.5, (n as u32 / side) as f32 + 0.5);
            let (dx, dy) = ((r - x).max(x - (side as f32 - r)), (r - y).max(y - (side as f32 - r)));
            if dx > 0.0 && dy > 0.0 {
                let cover = (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
                p.a = (p.a as f32 * cover) as u8;
            }
        }
        Some(buf)
    }
}

thread_local! {
    // Reopening the ring doesn't decode the same icon again; a changed file (modified time) is decoded anew
    static ICONS: RefCell<HashMap<(PathBuf, u32), (SystemTime, Image)>> = RefCell::new(HashMap::new());
}

// A pill's own PNG icon (Icons\<name>.png), fitted into px x px (never enlarged). Small files, so it's decoded
// right here on the UI thread. None: missing or not an image.
pub fn icon(path: &Path, px: u32) -> Option<Image> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let key = (path.to_path_buf(), px);
    if let Some(img) = ICONS.with(|c| c.borrow().get(&key).filter(|(t, _)| *t == modified).map(|(_, i)| i.clone())) {
        return Some(img);
    }
    let img = unsafe {
        let f = wic()?;
        let (rgba, w, h) = decode(&f, path, |w, h| {
            let s = (px as f64 / w.max(h) as f64).min(1.0);
            ((w as f64 * s).round() as u32, (h as f64 * s).round() as u32)
        })?;
        let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
        rgba.CopyPixels(std::ptr::null(), w * 4, buf.make_mut_bytes()).ok()?;
        Image::from_rgba8(buf)
    };
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= 64 {
            c.clear(); // icons that come and go (renamed, deleted): the next rings decode what they use
        }
        c.insert(key, (modified, img.clone()));
    });
    Some(img)
}

// An icon held in memory only (a ring item's iconMem: clipboard history's pictures and file types), never a file: a
// worker's premultiplied RGBA, `round` a picture (its corners cut as it's drawn)
pub struct MemIcon {
    pub px: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub round: bool,
}

thread_local! {
    // By key; the UI thread's (the core's ring builds keep them, Look::of draws them)
    static MEM_ICONS: RefCell<HashMap<String, MemIcon>> = RefCell::new(HashMap::new());
}

pub fn keep_mem_icon(key: String, icon: MemIcon) {
    MEM_ICONS.with(|m| m.borrow_mut().insert(key, icon));
}

// Gone with the ring that showed them (core clipboard::ring::Live::clear)
pub fn forget_mem_icons() {
    MEM_ICONS.with(|m| m.borrow_mut().clear());
}

// A kept icon fitted into px x px (never enlarged)
pub fn mem_icon(key: &str, px: u32) -> Option<Image> {
    MEM_ICONS.with(|m| {
        let m = m.borrow();
        let icon = m.get(key)?;
        let (mut rgba, w, h) = pure::fit_box(&icon.px, icon.w, icon.h, px.max(1), false);
        if icon.round {
            pure::round_corners(&mut rgba, w, h, w as f32 * 10.0 / 32.0); // as Find files' thumbnails
        }
        Some(Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(&rgba, w, h)))
    })
}

// Ctrl+V in the prompt bar: the files of a copied file list, or a copied bitmap saved as a PNG in %TEMP%.
// None = Ctrl+V pastes text as usual, also when the clipboard holds text next to a bitmap (as Office apps do).
pub fn from_clipboard() -> Option<Vec<PathBuf>> {
    unsafe {
        let has = |format: u16| IsClipboardFormatAvailable(format as u32).is_ok();
        let files = has(CF_HDROP.0);
        if !files && (has(CF_UNICODETEXT.0) || !has(CF_BITMAP.0)) {
            return None;
        }
        let _one = crate::win::clipboard_lock();
        // Another app may hold the clipboard for a moment
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(None).is_ok();
            if open {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !open {
            return None;
        }
        let result = if files { clipboard_files() } else { clipboard_png() };
        let _ = CloseClipboard();
        result.filter(|p| !p.is_empty())
    }
}

pub(crate) unsafe fn clipboard_files() -> Option<Vec<PathBuf>> {
    let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
    let count = DragQueryFileW(drop, u32::MAX, None);
    Some(
        (0..count)
            .map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                PathBuf::from(String::from_utf16_lossy(&buf[..len]))
            })
            .collect(),
    )
}

unsafe fn clipboard_png() -> Option<Vec<PathBuf>> {
    let f = wic()?;
    let bitmap = f.CreateBitmapFromHBITMAP(HBITMAP(GetClipboardData(CF_BITMAP.0 as u32).ok()?.0), HPALETTE::default(), WICBitmapIgnoreAlpha).ok()?;
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("{}{ms}.png", pure::PASTE_PREFIX));
    save_png(&f, &bitmap.cast().ok()?, &path).ok()?;
    Some(vec![path])
}

pub(crate) unsafe fn save_png(f: &IWICImagingFactory, source: &IWICBitmapSource, path: &Path) -> Result<()> {
    let stream = f.CreateStream()?;
    let name = wide(&path.to_string_lossy());
    stream.InitializeFromFilename(PCWSTR(name.as_ptr()), GENERIC_WRITE.0)?;
    let encoder = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
    let mut frame = None;
    encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
    let frame = frame.ok_or_else(windows::core::Error::empty)?;
    frame.Initialize(None::<&IPropertyBag2>)?;
    frame.WriteSource(source, std::ptr::null())?;
    frame.Commit()?;
    encoder.Commit()
}

// A bitmap pasted into the bar (a PNG this app made in %TEMP%) is deleted once nothing will read it
pub fn discard_paste(path: &Path) {
    let ours = path.parent() == Some(std::env::temp_dir().as_path()) && path.file_name().is_some_and(|n| pure::is_paste_name(&n.to_string_lossy()));
    if ours {
        let _ = std::fs::remove_file(path);
    }
}

// At startup and hourly (main.rs): pasted bitmaps that were sent (a pill may still have been reading them) and are a
// day old
pub fn sweep_pastes() {
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in dir.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(86_400));
        if old && pure::is_paste_name(&e.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

// The Windows file picker, on its own thread so the overlay keeps running; the chosen files come back as Msg::Picked.
// One at a time: a second click while it's open does nothing.
pub fn pick(owner: HWND, title: String, exts: Vec<String>) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let owner = owner.0 as isize;
    let spawned = std::thread::Builder::new().name("file picker".into()).spawn(move || {
        let paths = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let paths = pick_files(HWND(owner as _), &title, &exts).unwrap_or_default();
            if com {
                CoUninitialize();
            }
            paths
        };
        OPEN.store(false, Ordering::Release);
        let _ = slint::invoke_from_event_loop(move || post(Msg::Picked(paths)));
    });
    if spawned.is_err() {
        OPEN.store(false, Ordering::Release);
        post(Msg::Picked(Vec::new()));
    }
}

unsafe fn pick_files(owner: HWND, title: &str, exts: &[String]) -> Result<Vec<PathBuf>> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    let (name, spec) = (wide(title), wide(&exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")));
    dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
    dialog.SetOptions(dialog.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST)?;
    if dialog.Show(Some(owner)).is_err() {
        return Ok(Vec::new()); // cancelled
    }
    let items = dialog.GetResults()?;
    let mut paths = Vec::new();
    for i in 0..items.GetCount()? {
        let path = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        paths.push(PathBuf::from(path.to_string().unwrap_or_default()));
        CoTaskMemFree(Some(path.0 as _));
    }
    Ok(paths)
}
