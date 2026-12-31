// The Screenshot step (docs/jev-and-find-on-screen.md): the monitor under the cursor, the active window, every screen
// or a region dragged in the screen picker (grab_screens, shot_of), copied with GDI and scaled with WIC into a JPEG in
// memory, on the pill's worker, kept in the run (StepCtx::shot) for the steps after it. Rondell never writes it to disk,
// except in a step that saves it (a note, Save as a file): an ai step sends it from memory (N42), and the Antigravity CLI
// keeps a copy of what it gets until `wipe` (N130). Read text's copied picture too (clipboard_picture), and Save as a
// file's and Convert images' pictures (clipboard_png, convert), which those steps write.
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::{
    Foundation::{GENERIC_READ, HGLOBAL, HWND, POINT, RECT},
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Gdi::{
            BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC,
            SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HMONITOR, HPALETTE, MONITORINFO, MONITOR_DEFAULTTONEAREST,
            SRCCOPY,
        },
        Imaging::{
            CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR,
            GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICBitmapFrameDecode, IWICBitmapFrameEncode, IWICBitmapSource, IWICImagingFactory,
            IWICPalette, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapIgnoreAlpha, WICBitmapInterpolationModeFant,
            WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom, WICBitmapTransformFlipHorizontal, WICBitmapTransformFlipVertical,
            WICBitmapTransformOptions, WICBitmapTransformRotate180, WICBitmapTransformRotate270, WICBitmapTransformRotate90, WICDecodeMetadataCacheOnDemand,
            WICRect,
        },
    },
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize,
        StructuredStorage::{CreateStreamOnHGlobal, PropVariantClear, PROPBAG2, PROPVARIANT},
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
    },
    System::Variant::{VARIANT, VT_R4, VT_UI2},
    System::{
        DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard},
        Ole::CF_BITMAP,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            GetSystemMetrics, GetWindowRect, IsIconic, IsWindow, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        },
    },
};

use crate::{pure, win};

// The screen, a window or every screen as Jev gets it
pub struct Shot {
    pub jpeg: Vec<u8>, // in Jev's limits; a dragged region's of a shape they can't hold is outside them (region_of); a thin window's kept only for Read text is empty
    pub area: [i32; 4], // what it shows, in screen px: left, top, right, bottom (the box's fractions are of this)
    // the pixels at their own size as a PNG, for Read text (the JPEG is scaled down and lossy, which loses small text)
    // and Copy to clipboard; kept only when the pill reads text or copies the picture
    pub bmp: Option<Vec<u8>>,
}

// What a Screenshot step captures (its "capture"): the monitor under the cursor (the default), a window (the one that was
// active at the press) cut to its monitor, or every screen (the virtual screen: the monitors' bounding box)
pub enum Area {
    Cursor,
    Window(isize),
    All,
}

// The monitor nearest this point (screen px): its whole rectangle (left, top, right, bottom, the taskbar included) and
// its DPI / 96
pub fn monitor_at(x: i32, y: i32) -> Option<([i32; 4], f32)> {
    unsafe { monitor_rect(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)) }
}

unsafe fn monitor_rect(mon: HMONITOR) -> Option<([i32; 4], f32)> {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !GetMonitorInfoW(mon, &mut mi).as_bool() {
        return None;
    }
    let (mut dx, mut dy) = (96u32, 96u32);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let r = mi.rcMonitor;
    Some(([r.left, r.top, r.right, r.bottom], dx as f32 / 96.0))
}

// A window as it shows (DWM's frame bounds, without the invisible resize border; screen px, as Rondell is per-monitor DPI
// aware), cut to the monitor it's mostly on. None: gone, minimized or off every screen.
fn window_rect(hwnd: isize) -> Option<[i32; 4]> {
    let h = HWND(hwnd as _);
    unsafe {
        if hwnd == 0 || !IsWindow(Some(h)).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as _, std::mem::size_of::<RECT>() as u32).is_err() {
            GetWindowRect(h, &mut r).ok()?;
        }
        let (mon, _) = monitor_rect(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST))?;
        pure::clip_rect([r.left, r.top, r.right, r.bottom], mon)
    }
}

// The area as it shows, the taskbar included. Rondell's own status pill and red box must be gone first (the Screenshot
// step hides them); other programs' windows are captured as they show, layered ones too (CAPTUREBLT). `keep`: keep
// the BMP too (Shot::bmp).
pub fn capture(area: Area, keep: bool) -> Result<Shot, String> {
    let area = match area {
        Area::Cursor => {
            let (x, y) = win::cursor();
            monitor_at(x, y).ok_or("no screen under the cursor")?.0
        }
        Area::Window(h) => window_rect(h).ok_or("no active window")?,
        Area::All => unsafe {
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            [x, y, x + GetSystemMetrics(SM_CXVIRTUALSCREEN), y + GetSystemMetrics(SM_CYVIRTUALSCREEN)]
        },
    };
    let [left, top, right, bottom] = area;
    let pixels = unsafe { grab(left, top, (right - left) as u32, (bottom - top) as u32) }.ok_or("the screen couldn't be copied")?;
    shot_of(area, &pixels, keep)
}

// Every screen as it shows (the virtual screen), for the screen picker, which shows this frame and picks from it: copied
// straight into the DIB the picker paints from, on the step's worker
pub fn grab_screens() -> Option<crate::picker::Frame> {
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        grab_dib(x, y, w as u32, h as u32).map(|(dib, bits)| crate::picker::Frame::new([x, y, x + w, y + h], dib, bits))
    }
}

// A Screenshot of `area` (screen px) from its pixels (top-down 4-byte BGR): scaled into Jev's limits, a JPEG; `keep`:
// the pixels too, a 24-bit PNG (lossless; two 4K screens as a BMP took the text helper to its 512 MB, a PNG ~220), and
// a shape Jev can't take (a thin window) is kept with no JPEG
pub fn shot_of(area: [i32; 4], pixels: &[u8], keep: bool) -> Result<Shot, String> {
    let (w, h) = ((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
    let size = pure::shot_size(w, h);
    if size.is_none() && !(keep && w > 0 && h > 0) {
        return Err("its shape can't be sent".into());
    }
    shot_sized(area, pixels, size, keep)
}

// A region dragged in the screen picker, as shot_of, but any shape has its JPEG (pure::region_size): only Jev has that limit,
// and a step asking Jev about it says so (Exec::ai_input)
pub fn region_of(area: [i32; 4], pixels: &[u8], keep: bool) -> Result<Shot, String> {
    let size = pure::region_size((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
    shot_sized(area, pixels, Some(size), keep)
}

fn shot_sized(area: [i32; 4], pixels: &[u8], size: Option<(u32, u32)>, keep: bool) -> Result<Shot, String> {
    let (w, h) = ((area[2] - area[0]) as u32, (area[3] - area[1]) as u32);
    let (jpeg, bmp) = unsafe {
        with_wic(|f| {
            let bitmap: IWICBitmapSource = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, pixels)?.into();
            let jpeg = match size {
                Some((tw, th)) => jpeg(f, &bitmap, tw, th, None)?,
                None => Vec::new(),
            };
            let kept = keep.then(|| {
                let bgr = f.CreateFormatConverter()?;
                bgr.Initialize(&bitmap, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
                encode(f, w, h, &GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, None, |frame| frame.WriteSource(&bgr, std::ptr::null()))
            });
            Ok((jpeg, kept.transpose()?))
        })
    }
    .map_err(|_| "the screenshot couldn't be made")?;
    Ok(Shot { jpeg, area, bmp })
}

// The picture on the clipboard (a copied image or screenshot) at its own size, a JPEG in memory: never written to disk
pub fn clipboard_picture() -> Result<Vec<u8>, String> {
    copied_picture(false)
}

// The same as a PNG, for Save as a file to write
pub fn clipboard_png() -> Result<Vec<u8>, String> {
    copied_picture(true)
}

// The clipboard holds a picture
pub fn has_clipboard_picture() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_BITMAP.0 as u32).is_ok() }
}

fn copied_picture(png: bool) -> Result<Vec<u8>, String> {
    let _one = win::clipboard_lock();
    unsafe {
        if IsClipboardFormatAvailable(CF_BITMAP.0 as u32).is_err() {
            return Err("no picture is copied".into());
        }
        // Another app may hold the clipboard for a moment
        let open = (0..10).any(|_| {
            OpenClipboard(None).is_ok() || {
                std::thread::sleep(std::time::Duration::from_millis(10));
                false
            }
        });
        if !open {
            return Err("the clipboard is busy".into());
        }
        let made = GetClipboardData(CF_BITMAP.0 as u32).and_then(|h| {
            with_wic(|f| {
                let bitmap = f.CreateBitmapFromHBITMAP(HBITMAP(h.0), HPALETTE::default(), WICBitmapIgnoreAlpha)?;
                let (mut w, mut h) = (0, 0);
                bitmap.GetSize(&mut w, &mut h)?;
                if png {
                    self::png(f, &bitmap.into(), w, h)
                } else {
                    jpeg(f, &bitmap.into(), w, h, Some(CLIP_QUALITY))
                }
            })
        });
        let _ = CloseClipboard();
        made.map_err(|_| "the copied picture couldn't be read".into())
    }
}

const CLIP_QUALITY: f32 = 0.95;

// An image file (one attached in the prompt bar or copied in Explorer) as Jev takes it: scaled into its limits, a JPEG
pub fn image_jpeg(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut size_ok = true;
    let made = unsafe {
        with_wic(|f| {
            let frame = f.CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let Some((tw, th)) = pure::shot_size(w, h) else {
                size_ok = false;
                return Err(windows::core::Error::empty());
            };
            jpeg(f, &frame.into(), tw, th, None)
        })
    };
    made.map_err(|_| if size_ok { format!("{name} couldn't be read") } else { format!("{name} is too narrow to send") })
}

// A picture in memory (any image WIC reads, any size) as Jev takes it: scaled into its limits, a JPEG (Ask AI's input and
// the pictures in its questions)
pub fn fit_picture(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut size_ok = true;
    let made = unsafe {
        with_wic(|f| {
            let frame = decode(f, bytes)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let Some((tw, th)) = pure::shot_size(w, h) else {
                size_ok = false;
                return Err(windows::core::Error::empty());
            };
            jpeg(f, &frame.into(), tw, th, None)
        })
    };
    made.map_err(|_| if size_ok { "the picture couldn't be read".into() } else { "the picture is too narrow to send".into() })
}

// A picture in memory (any image WIC reads) at its own size as a PNG, or a JPEG on white: what a model made, for Save as a
// file and the steps after it
pub fn to_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        with_wic(|f| {
            let frame = decode(f, bytes)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            png(f, &frame.into(), w, h)
        })
    }
    .map_err(|_| "the picture couldn't be read".into())
}

pub fn to_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        with_wic(|f| {
            let frame = decode(f, bytes)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            jpeg_on_white(f, &frame.into(), w, h, CLIP_QUALITY)
        })
    }
    .map_err(|_| "the picture couldn't be read".into())
}

// A picture's size in px (any image WIC reads): Find on screen by text's word boxes are in its px
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    unsafe {
        with_wic(|f| {
            let (mut w, mut h) = (0, 0);
            decode(f, bytes)?.GetSize(&mut w, &mut h)?;
            Ok((w, h))
        })
    }
    .ok()
    .filter(|&(w, h)| w > 0 && h > 0)
}

// Try it's look at a Screenshot (its trace line's `out.thumb`): at most 480 px wide (pure::thumb_size) at quality 0.7, so
// the page's reply stays small. In memory only, as the shot is.
pub fn thumb(jpeg_bytes: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        with_wic(|f| {
            let frame = decode(f, jpeg_bytes)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let (tw, th) = pure::thumb_size(w, h);
            jpeg(f, &frame.into(), tw, th, Some(THUMB_QUALITY))
        })
    }
    .map_err(|_| "the thumbnail couldn't be made".into())
}

const THUMB_QUALITY: f32 = 0.7;

// What Convert images writes
#[derive(Clone, Copy)]
pub enum Encoding {
    Png,
    Jpeg(f32), // its quality, 0-1
}

// A file WIC reads as a picture
pub fn is_picture(path: &std::path::Path) -> bool {
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    unsafe {
        with_wic(|f| f.CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0).map(|_| ())).is_ok()
    }
}

// What Convert images made of a file
#[derive(Debug, PartialEq)]
pub enum Converted {
    Bytes(Vec<u8>),
    NotPicture,
    TooBig, // over CONVERT_MAX pixels
}

// The most pixels Convert images writes (a picture this big would take 400 MB as 32bpp)
pub const CONVERT_MAX: u64 = 100_000_000;

// Convert images: a picture file's first frame turned upright (its EXIF orientation), sized by `size` (its w x h → the
// new one; Fant) and encoded in memory: a PNG keeps its transparency, a JPEG has it on white. A size over CONVERT_MAX
// is refused before anything is made.
pub fn convert(path: &std::path::Path, encoding: Encoding, size: impl FnOnce(u32, u32) -> (u32, u32)) -> Result<Converted, String> {
    convert_file(path, encoding, size, false)
}

// The same at exactly tw x th, its edges cut rather than stretched (covered)
pub fn convert_cover(path: &std::path::Path, encoding: Encoding, (tw, th): (u32, u32)) -> Result<Converted, String> {
    convert_file(path, encoding, |_, _| (tw, th), true)
}

fn convert_file(path: &std::path::Path, encoding: Encoding, size: impl FnOnce(u32, u32) -> (u32, u32), cover: bool) -> Result<Converted, String> {
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let mut not = None;
    let made = unsafe {
        with_wic(|f| {
            let frame = f.CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).and_then(|d| d.GetFrame(0));
            let Ok(frame) = frame else {
                not = Some(Converted::NotPicture);
                return Err(windows::core::Error::empty());
            };
            let source = upright(f, &frame)?;
            let (mut w, mut h) = (0, 0);
            source.GetSize(&mut w, &mut h)?;
            let (tw, th) = size(w, h);
            if tw == 0 || th == 0 || tw as u64 * th as u64 > CONVERT_MAX {
                not = Some(Converted::TooBig);
                return Err(windows::core::Error::empty());
            }
            let source = if cover { covered(f, &source, w, h, tw, th)? } else { source };
            match encoding {
                Encoding::Png => png(f, &source, tw, th),
                Encoding::Jpeg(q) => jpeg_on_white(f, &source, tw, th, q),
            }
        })
    };
    match (made, not) {
        (Ok(bytes), _) => Ok(Converted::Bytes(bytes)),
        (Err(_), Some(not)) => Ok(not),
        (Err(_), None) => Err("the picture couldn't be converted".into()),
    }
}

// Convert images of a picture in memory, as `r` sizes it: a PNG in memory, never a file (N42). A size past pure::pixels_fit
// is refused before anything is made, as every reader of the picture would.
pub fn convert_picture(bytes: &[u8], r: pure::Resize) -> Result<Converted, String> {
    let mut big = false;
    let made = unsafe {
        with_wic(|f| {
            let frame = decode(f, bytes)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let (tw, th) = pure::resized(w, h, r);
            if !pure::pixels_fit(tw, th) {
                big = true;
                return Err(windows::core::Error::empty());
            }
            let source: IWICBitmapSource = frame.into();
            let source = if matches!(r, pure::Resize::Cover(..)) { covered(f, &source, w, h, tw, th)? } else { source };
            png(f, &source, tw, th)
        })
    };
    match made {
        Ok(bytes) => Ok(Converted::Bytes(bytes)),
        Err(_) if big => Ok(Converted::TooBig),
        Err(_) => Err("the picture couldn't be converted".into()),
    }
}

// The w x h source's middle (pure::cover_crop) scaled to tw x th by WIC's high-quality filter, which also suits enlarging;
// premultiplied, so a clear edge doesn't darken. Its readers' own scaler at this size changes nothing.
unsafe fn covered(f: &IWICImagingFactory, source: &IWICBitmapSource, w: u32, h: u32, tw: u32, th: u32) -> windows::core::Result<IWICBitmapSource> {
    let [left, top, keep_w, keep_h] = pure::cover_crop(w, h, tw, th);
    let clip = f.CreateBitmapClipper()?;
    clip.Initialize(source, &WICRect { X: left as i32, Y: top as i32, Width: keep_w as i32, Height: keep_h as i32 })?;
    let pixels = f.CreateFormatConverter()?;
    pixels.Initialize(&clip, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
    let scaler = f.CreateBitmapScaler()?;
    scaler.Initialize(&pixels, tw, th, WICBitmapInterpolationModeHighQualityCubic)?;
    Ok(scaler.into())
}

// A frame turned as its EXIF orientation says (a phone's photo), else as it is
unsafe fn upright(f: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> windows::core::Result<IWICBitmapSource> {
    let orientation = frame.GetMetadataQueryReader().ok().and_then(|r| {
        ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}"].iter().find_map(|q| {
            let name: Vec<u16> = q.encode_utf16().chain(Some(0)).collect();
            let mut v = PROPVARIANT::default();
            r.GetMetadataByName(PCWSTR(name.as_ptr()), &mut v).ok()?;
            let inner = &v.Anonymous.Anonymous;
            let o = (inner.vt == VT_UI2).then(|| inner.Anonymous.uiVal);
            let _ = PropVariantClear(&mut v);
            o
        })
    });
    match orientation.and_then(upright_turn) {
        Some(turn) => {
            let turned = f.CreateBitmapFlipRotator()?;
            turned.Initialize(frame, turn)?;
            Ok(turned.into())
        }
        None => Ok(frame.clone().into()),
    }
}

// The turn that shows a picture of this EXIF orientation upright (WIC flips, then turns clockwise); None: none
fn upright_turn(orientation: u16) -> Option<WICBitmapTransformOptions> {
    let both = |a: WICBitmapTransformOptions, b: WICBitmapTransformOptions| WICBitmapTransformOptions(a.0 | b.0);
    Some(match orientation {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 => both(WICBitmapTransformRotate270, WICBitmapTransformFlipHorizontal),
        6 => WICBitmapTransformRotate90,
        7 => both(WICBitmapTransformRotate90, WICBitmapTransformFlipHorizontal),
        8 => WICBitmapTransformRotate270,
        _ => return None,
    })
}

// The image at tw x th as a JPEG at `quality`, over white: any picture goes through premultiplied BGRA (a palette's or a
// GIF's transparency too, which WIC doesn't call transparent), written in strips of about STRIP bytes so nothing the
// size of the picture is held
unsafe fn jpeg_on_white(f: &IWICImagingFactory, source: &IWICBitmapSource, tw: u32, th: u32, quality: f32) -> windows::core::Result<Vec<u8>> {
    let scaler = f.CreateBitmapScaler()?;
    scaler.Initialize(source, tw, th, WICBitmapInterpolationModeFant)?;
    let premultiplied = f.CreateFormatConverter()?;
    premultiplied.Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
    let rows = (STRIP / (tw as usize * 4)).clamp(1, th as usize) as u32;
    encode(f, tw, th, &GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, Some(quality), |frame| {
        let (mut bgra, mut bgr) = (vec![0u8; (rows * tw * 4) as usize], vec![0u8; (rows * tw * 3) as usize]);
        for y in (0..th).step_by(rows as usize) {
            let n = rows.min(th - y);
            let rect = windows::Win32::Graphics::Imaging::WICRect { X: 0, Y: y as i32, Width: tw as i32, Height: n as i32 };
            premultiplied.CopyPixels(&rect, tw * 4, &mut bgra[..(n * tw * 4) as usize])?;
            for (p, out) in bgra.chunks_exact(4).zip(bgr.chunks_exact_mut(3)).take((n * tw) as usize) {
                let white = 255 - p[3];
                out.iter_mut().zip(p).for_each(|(o, c)| *o = c.saturating_add(white));
            }
            frame.WritePixels(n, tw * 3, &bgr[..(n * tw * 3) as usize])?;
        }
        Ok(())
    })
}

const STRIP: usize = 16 << 20;

// An image in memory, its first frame (the bytes must outlive it)
pub(crate) unsafe fn decode(f: &IWICImagingFactory, bytes: &[u8]) -> windows::core::Result<IWICBitmapFrameDecode> {
    let stream = f.CreateStream()?;
    stream.InitializeFromMemory(bytes)?;
    f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)
}

// The screen that holds all of this area (screen px): its place in Windows' list of monitors, from 1; 0 when it spans
// more than one (an All screens shot of several)
pub fn number(area: [i32; 4]) -> u32 {
    let [left, top, right, bottom] = area;
    let inside = |r: &RECT| r.left <= left && r.top <= top && r.right >= right && r.bottom >= bottom;
    win::monitors().iter().position(|(_, r, _)| inside(r)).map_or(0, |i| i as u32 + 1)
}

// WIC's factory on this worker (COM for the call's length)
pub(crate) unsafe fn with_wic<T>(f: impl FnOnce(&IWICImagingFactory) -> windows::core::Result<T>) -> windows::core::Result<T> {
    let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
    let out = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).and_then(|factory: IWICImagingFactory| f(&factory));
    if com {
        CoUninitialize();
    }
    out
}

// The screen's pixels in this rectangle (screen px, top-down 32-bit BGR, the 4th byte unused)
pub(crate) unsafe fn grab(left: i32, top: i32, w: u32, h: u32) -> Option<Vec<u8>> {
    let (dib, bits) = grab_dib(left, top, w, h)?;
    let pixels = std::slice::from_raw_parts(bits, (w * h * 4) as usize).to_vec();
    let _ = DeleteObject(dib.into());
    Some(pixels)
}

// The same in a new DIB (the caller deletes it) and its bits
unsafe fn grab_dib(left: i32, top: i32, w: u32, h: u32) -> Option<(HBITMAP, *const u8)> {
    let (dib, bits) = self::dib(w as i32, h as i32)?;
    let screen = GetDC(None);
    if screen.is_invalid() {
        let _ = DeleteObject(dib.into());
        return None;
    }
    let mem = CreateCompatibleDC(Some(screen));
    let old = SelectObject(mem, dib.into());
    let copied = BitBlt(mem, 0, 0, w as i32, h as i32, Some(screen), left, top, SRCCOPY | CAPTUREBLT).is_ok();
    SelectObject(mem, old);
    let _ = DeleteDC(mem);
    ReleaseDC(None, screen);
    if !copied {
        let _ = DeleteObject(dib.into());
        return None;
    }
    Some((dib, bits))
}

// A new top-down 32-bit DIB, w x h, zeroed (black), and its bits
pub unsafe fn dib(w: i32, h: i32) -> Option<(HBITMAP, *const u8)> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let dib = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    if bits.is_null() {
        let _ = DeleteObject(dib.into());
        return None;
    }
    Some((dib, bits as *const u8))
}

// The image scaled to tw x th (Fant: WIC's resampling for shrinking, which keeps small text legible) as a baseline JPEG at WIC's default
// quality, 0.9, as TypeSafe's guide prepares images: a screenshot's text survives it, and a busy screen is much less to
// send than as a PNG. `quality` (0-1): another one (Try it's thumbnail).
pub unsafe fn jpeg(f: &IWICImagingFactory, source: &IWICBitmapSource, tw: u32, th: u32, quality: Option<f32>) -> windows::core::Result<Vec<u8>> {
    scaled(f, source, tw, th, &GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, quality)
}

// The same as a PNG, 32bpp BGRA (its transparency kept): Save as a file's copied picture, Convert images
pub unsafe fn png(f: &IWICImagingFactory, source: &IWICBitmapSource, tw: u32, th: u32) -> windows::core::Result<Vec<u8>> {
    scaled(f, source, tw, th, &GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, None)
}

// The image scaled to tw x th (Fant) in `format`, encoded by the `container`'s encoder in memory (`quality`: its
// ImageQuality, 0-1)
unsafe fn scaled(
    f: &IWICImagingFactory,
    source: &IWICBitmapSource,
    tw: u32,
    th: u32,
    container: &GUID,
    format: GUID,
    quality: Option<f32>,
) -> windows::core::Result<Vec<u8>> {
    let scaler = f.CreateBitmapScaler()?;
    scaler.Initialize(source, tw, th, WICBitmapInterpolationModeFant)?;
    let pixels = f.CreateFormatConverter()?;
    pixels.Initialize(&scaler, &format, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
    encode(f, tw, th, container, format, quality, |frame| frame.WriteSource(&pixels, std::ptr::null()))
}

// A tw x th frame in `format` written by `write`, encoded by the `container`'s encoder in memory (`quality`: its
// ImageQuality, 0-1)
unsafe fn encode(
    f: &IWICImagingFactory,
    tw: u32,
    th: u32,
    container: &GUID,
    format: GUID,
    quality: Option<f32>,
    write: impl FnOnce(&IWICBitmapFrameEncode) -> windows::core::Result<()>,
) -> windows::core::Result<Vec<u8>> {
    let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
    let encoder = f.CreateEncoder(container, std::ptr::null())?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
    let (mut frame, mut options) = (None, None);
    encoder.CreateNewFrame(&mut frame, &mut options)?;
    let frame = frame.ok_or_else(windows::core::Error::empty)?;
    if let (Some(q), Some(bag)) = (quality, &options) {
        let mut name: Vec<u16> = "ImageQuality".encode_utf16().chain(Some(0)).collect();
        let prop = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
        let mut value = VARIANT::default();
        let inner = &mut *value.Anonymous.Anonymous;
        inner.vt = VT_R4;
        inner.Anonymous.fltVal = q;
        bag.Write(1, &prop, &value)?;
    }
    frame.Initialize(options.as_ref())?;
    frame.SetSize(tw, th)?;
    let mut format = format;
    frame.SetPixelFormat(&mut format)?;
    write(&frame)?;
    frame.Commit()?;
    encoder.Commit()?;
    let mut stat = STATSTG::default();
    stream.Stat(&mut stat, STATFLAG_NONAME)?;
    stream.Seek(0, STREAM_SEEK_SET, None)?;
    let mut out = vec![0u8; stat.cbSize as usize];
    let mut read = 0u32;
    stream.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut read)).ok()?;
    out.truncate(read as usize);
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{path::PathBuf, time::Instant};

    use super::*;
    use crate::core::jev;

    fn fixture(name: &str) -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
    }

    // A screenshot as Jev would get it: scaled into Jev's limits, as a JPEG
    fn fixture_jpeg(name: &str) -> Vec<u8> {
        image_jpeg(&fixture(name)).unwrap()
    }

    #[test]
    fn images_are_jpegs_in_jevs_limits() {
        let jpeg = fixture_jpeg("settings.png");
        assert!(jpeg.starts_with(&[0xFF, 0xD8]) && jpeg.ends_with(&[0xFF, 0xD9]), "a whole JPEG");
        assert!(jpeg.len() < 16 << 20);
        assert_eq!(image_jpeg(&fixture("no-such.png")), Err("no-such.png couldn't be read".into()));
    }

    // Try it's thumbnail of a synthetic 1568 x 882 shot (a gradient): 480 px wide, the aspect kept, a small JPEG
    #[test]
    fn thumbs_are_small_jpegs() {
        let (w, h) = (1568u32, 882u32);
        let pixels: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 255 / w) as u8, (i / w * 255 / h) as u8, 128, 0]).collect();
        let shot = unsafe {
            with_wic(|f| {
                let bitmap = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, &pixels)?;
                jpeg(f, &bitmap.into(), w, h, None)
            })
        }
        .unwrap();
        let small = thumb(&shot).unwrap();
        let size = |bytes: &[u8]| unsafe {
            with_wic(|f| {
                let (mut w, mut h) = (0, 0);
                decode(f, bytes)?.GetSize(&mut w, &mut h)?;
                Ok((w, h))
            })
        };
        assert!(small.starts_with(&[0xFF, 0xD8]) && small.ends_with(&[0xFF, 0xD9]), "a whole JPEG");
        assert_eq!(size(&small).unwrap(), (480, 270));
        assert!(small.len() < 40_000 && small.len() < shot.len() / 4, "{} bytes, the shot {}", small.len(), shot.len());
        assert!(thumb(b"not a picture").is_err());
    }

    // A dragged region of any shape has a real JPEG, kept to its shape, with no pixels kept for it; a long one only smaller
    #[test]
    fn thin_regions_have_a_picture() {
        let shot = region_of([10, 20, 871, 91], &vec![200u8; 861 * 71 * 4], false).unwrap();
        assert_eq!((picture_size(&shot.jpeg), shot.bmp.is_none(), shot.area), (Some((861, 71)), true, [10, 20, 871, 91]));
        let tall = region_of([0, 0, 71, 861], &vec![200u8; 861 * 71 * 4], false).unwrap();
        assert_eq!(picture_size(&tall.jpeg), Some((71, 861)));
        let long = region_of([0, 0, 3136, 100], &vec![200u8; 3136 * 100 * 4], true).unwrap();
        assert_eq!(
            (picture_size(&long.jpeg), long.bmp.as_deref().and_then(picture_size)),
            (Some((1568, 50)), Some((3136, 100))),
            "the kept pixels at their own size"
        );
        let wide = region_of([0, 0, 1920, 1080], &vec![200u8; 1920 * 1080 * 4], false).unwrap();
        assert_eq!(picture_size(&wide.jpeg), Some((1568, 882)), "a shape Jev takes: as a Screenshot's");
    }

    // A thin window's line of text (400 x 30): too thin for Jev, kept for Read text as a PNG at its own size
    #[test]
    fn thin_windows_are_kept_for_read_text() {
        let pixels = vec![200u8; 400 * 30 * 4];
        assert_eq!(shot_of([10, 20, 410, 50], &pixels, false).err(), Some("its shape can't be sent".into()));
        let shot = shot_of([10, 20, 410, 50], &pixels, true).unwrap();
        assert!(shot.jpeg.is_empty());
        let bmp = shot.bmp.unwrap();
        assert!(bmp.starts_with(b"\x89PNG"));
        let size = unsafe {
            with_wic(|f| {
                let (mut w, mut h) = (0, 0);
                decode(f, &bmp)?.GetSize(&mut w, &mut h)?;
                Ok((w, h))
            })
        };
        assert_eq!(size.unwrap(), (400, 30));
        assert!(shot_of([0, 0, 1920, 1080], &vec![0u8; 1920 * 1080 * 4], false).is_ok_and(|s| !s.jpeg.is_empty() && s.bmp.is_none()));
        let pattern: Vec<u8> = (0..400 * 30 * 4).map(|i| (i * 7 % 251) as u8).collect();
        let png = shot_of([0, 0, 400, 30], &pattern, true).unwrap().bmp.unwrap();
        let mut got = vec![0u8; 400 * 30 * 3];
        unsafe { with_wic(|f| decode(f, &png)?.CopyPixels(std::ptr::null(), 400 * 3, &mut got)) }.unwrap();
        assert!(got == pattern.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>(), "every pixel as it was");
    }

    // Ask AI's pictures from memory: a PNG shrunk, a small JPEG grown, each into Jev's limits; too narrow or no picture refused
    #[test]
    fn pictures_fit_jevs_limits() {
        let size = |bytes: &[u8]| {
            unsafe {
                with_wic(|f| {
                    let (mut w, mut h) = (0, 0);
                    decode(f, bytes)?.GetSize(&mut w, &mut h)?;
                    Ok((w, h))
                })
            }
            .unwrap()
        };
        let made = |w: u32, h: u32| {
            unsafe {
                let pixels = vec![128u8; (w * h * 4) as usize];
                with_wic(|f| {
                    let bitmap = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, &pixels)?;
                    jpeg(f, &bitmap.into(), w, h, None)
                })
            }
            .unwrap()
        };
        let png = std::fs::read(fixture("settings.png")).unwrap();
        let fit = fit_picture(&png).unwrap();
        assert!(fit.starts_with(&[0xFF, 0xD8]) && fit.ends_with(&[0xFF, 0xD9]), "a whole JPEG");
        let (w, h) = size(&fit);
        assert!(w.max(h) <= pure::SHOT_MAX && w.min(h) >= pure::SHOT_MIN, "{w}x{h}");
        assert_eq!(size(&fit_picture(&made(100, 50)).unwrap()), (560, 280));
        assert_eq!(fit_picture(&made(2000, 100)), Err("the picture is too narrow to send".into()));
        assert_eq!(fit_picture(b"not a picture"), Err("the picture couldn't be read".into()));
    }

    // Convert images for real: a picture with a clear half, from a file in a folder of the test's own, to a PNG (sized, its
    // transparency kept) and a JPEG (on white); a file that isn't a picture is none
    #[test]
    fn converts_pictures() {
        let dir = std::env::temp_dir().join(format!("rondell-convert-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (40u32, 20u32);
        let pixels: Vec<u8> = (0..w * h).flat_map(|i| if i % w < 20 { [255, 0, 0, 255] } else { [0, 0, 0, 0] }).collect();
        let made = unsafe {
            with_wic(|f| {
                let bitmap = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &pixels)?;
                png(f, &bitmap.into(), w, h)
            })
        };
        let src = dir.join("a.png");
        std::fs::write(&src, made.unwrap()).unwrap();
        // its size and its last row (`last`) or top row as BGRA
        let read = |bytes: &[u8], last: bool| {
            unsafe {
                with_wic(|f| {
                    let frame = decode(f, bytes)?;
                    let (mut w, mut h) = (0, 0);
                    frame.GetSize(&mut w, &mut h)?;
                    let bgra = f.CreateFormatConverter()?;
                    bgra.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
                    let mut row = vec![0u8; w as usize * 4];
                    bgra.CopyPixels(
                        &windows::Win32::Graphics::Imaging::WICRect { X: 0, Y: if last { h as i32 - 1 } else { 0 }, Width: w as i32, Height: 1 },
                        w * 4,
                        &mut row,
                    )?;
                    Ok((w, h, row))
                })
            }
            .unwrap()
        };
        let bytes = |c: Result<Converted, String>| match c {
            Ok(Converted::Bytes(b)) => b,
            other => panic!("{other:?}"),
        };
        let half = bytes(convert(&src, Encoding::Png, |w, h| pure::resized(w, h, pure::Resize::Pct(50))));
        assert!(half.starts_with(b"\x89PNG"));
        let (w2, h2, row) = read(&half, false);
        assert_eq!((w2, h2), (20, 10));
        assert_eq!((&row[..4], row[19 * 4 + 3]), (&[255, 0, 0, 255][..], 0), "blue, and clear");
        let jpeg = bytes(convert(&src, Encoding::Jpeg(0.9), |w, h| (w, h)));
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        let (w2, h2, row) = read(&jpeg, false);
        assert_eq!((w2, h2), (40, 20));
        assert!(row[0] > 200 && row[1] < 60 && row[2] < 60, "blue: {:?}", &row[..3]);
        assert!(row[39 * 4..39 * 4 + 3].iter().all(|&c| c > 240), "clear is white: {:?}", &row[39 * 4..39 * 4 + 3]);
        let text = dir.join("n.txt");
        std::fs::write(&text, "hello").unwrap();
        assert_eq!(convert(&text, Encoding::Png, |w, h| (w, h)), Ok(Converted::NotPicture));
        // Over 100 megapixels: refused before anything is made, whichever format
        for e in [Encoding::Png, Encoding::Jpeg(0.9)] {
            assert_eq!(convert(&src, e, |_, _| (20_000, 5_001)), Ok(Converted::TooBig));
        }
        // A JPEG of several strips (16 MB of BGRA each): every row on white, the last strip's too
        let tall = bytes(convert(&src, Encoding::Jpeg(0.9), |_, _| (2100, 2100)));
        let (w2, h2, row) = read(&tall, true);
        assert_eq!((w2, h2, row[2099 * 4..2099 * 4 + 3].iter().all(|&c| c > 240)), (2100, 2100, true));
        assert!(is_picture(&src) && !is_picture(&text) && !is_picture(&dir.join("gone.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A real PNG of three vertical bands, each `band` px wide and h high: blue, green, red
    fn bands(band: u32, h: u32) -> Vec<u8> {
        let w = band * 3;
        let pixel = move |x: u32| {
            let mut p = [0, 0, 0, 255];
            p[(x / band) as usize] = 255;
            p
        };
        let pixels: Vec<u8> = (0..h).flat_map(|_| (0..w).flat_map(pixel)).collect();
        unsafe {
            with_wic(|f| {
                let bitmap = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &pixels)?;
                png(f, &bitmap.into(), w, h)
            })
        }
        .unwrap()
    }

    // A picture's size and every pixel, as BGRA
    pub(crate) fn pixels_of(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        unsafe {
            with_wic(|f| {
                let frame = decode(f, bytes)?;
                let (mut w, mut h) = (0, 0);
                frame.GetSize(&mut w, &mut h)?;
                let bgra = f.CreateFormatConverter()?;
                bgra.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom)?;
                let mut all = vec![0u8; (w * h * 4) as usize];
                bgra.CopyPixels(std::ptr::null(), w * 4, &mut all)?;
                Ok((w, h, all))
            })
        }
        .unwrap()
    }

    fn converted(c: Result<Converted, String>) -> Vec<u8> {
        match c {
            Ok(Converted::Bytes(b)) => b,
            other => panic!("{other:?}"),
        }
    }

    // A picture to a square: only its middle band is left, none of the cut edges bleeding in, at exactly that size, up or
    // down; never stretched (a stretch would show all three bands)
    #[test]
    fn covers_by_cutting_the_edges() {
        let wide = bands(100, 100);
        for size in [40, 100, 250] {
            let out = converted(convert_picture(&wide, pure::Resize::Cover(size, size)));
            assert!(out.starts_with(b"\x89PNG"));
            let (w, h, px) = pixels_of(&out);
            assert_eq!((w, h), (size, size));
            assert!(px.chunks_exact(4).all(|p| p[1] > 240 && p[0] < 15 && p[2] < 15 && p[3] == 255), "all green at {size}");
        }
        // A band kept whole: a shape near the source's keeps all three, scaled evenly
        let (w, h, px) = pixels_of(&converted(convert_picture(&wide, pure::Resize::Cover(150, 50))));
        assert_eq!((w, h), (150, 50));
        let at = |x: usize| &px[x * 4..x * 4 + 3];
        assert!(at(10)[0] > 240 && at(75)[1] > 240 && at(140)[2] > 240, "blue, green, red: {:?} {:?} {:?}", at(10), at(75), at(140));
        // 1467 x 1072 down to a 440 x 320 drag
        let big = shot_of([0, 0, 1467, 1072], &vec![180u8; 4 * 1467 * 1072], true).unwrap().bmp.unwrap();
        assert_eq!(picture_size(&converted(convert_picture(&big, pure::Resize::Cover(440, 320)))), Some((440, 320)));
    }

    // Long, Pct and Keep size a picture in memory as they do a file; a size past pixels_fit is refused; what WIC can't read errs
    #[test]
    fn converts_a_picture_in_memory() {
        let wide = bands(100, 100);
        for (r, size) in [(pure::Resize::Keep, (300, 100)), (pure::Resize::Long(150), (150, 50)), (pure::Resize::Pct(50), (150, 50))] {
            assert_eq!(picture_size(&converted(convert_picture(&wide, r))), Some(size), "{r:?}");
        }
        assert_eq!(convert_picture(&wide, pure::Resize::Cover(6000, 6000)), Ok(Converted::TooBig));
        assert_eq!(convert_picture(&wide, pure::Resize::Pct(400)).map(|c| matches!(c, Converted::Bytes(_))), Ok(true));
        assert!(convert_picture(b"not a picture", pure::Resize::Keep).is_err());
    }

    // A file to a size: PNG or JPEG, the middle band only
    #[test]
    fn covers_a_file() {
        let dir = std::env::temp_dir().join(format!("rondell-cover-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("bands.png");
        std::fs::write(&src, bands(100, 100)).unwrap();
        let (w, h, px) = pixels_of(&converted(convert_cover(&src, Encoding::Png, (60, 60))));
        assert_eq!((w, h), (60, 60));
        assert!(px.chunks_exact(4).all(|p| p[1] > 240 && p[0] < 15 && p[2] < 15));
        let jpeg = converted(convert_cover(&src, Encoding::Jpeg(0.9), (60, 30)));
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        assert_eq!(picture_size(&jpeg), Some((60, 30)));
        std::fs::write(dir.join("n.txt"), "hello").unwrap();
        assert_eq!(convert_cover(&dir.join("n.txt"), Encoding::Png, (60, 60)), Ok(Converted::NotPicture));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A phone's photo (orientation 6, a quarter turn clockwise) is cut as it shows, not as it's stored
    #[test]
    fn covers_a_turned_file() {
        let (w, h) = (400u32, 200u32);
        // stored left to right blue, green, red: shown top to bottom
        let pixels: Vec<u8> = (0..h)
            .flat_map(|_| {
                (0..w).flat_map(move |x| match x * 3 / w {
                    0 => [255, 0, 0, 255],
                    1 => [0, 255, 0, 255],
                    _ => [0, 0, 255, 255],
                })
            })
            .collect();
        let jpeg = shot_of([0, 0, w as i32, h as i32], &pixels, false).unwrap().jpeg;
        let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut turned = jpeg[..2].to_vec();
        turned.extend([0xFF, 0xE1, 0, (exif.len() + 2) as u8]);
        turned.extend(exif);
        turned.extend(&jpeg[2..]);
        let dir = std::env::temp_dir().join(format!("rondell-cover-turned-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("photo.jpg");
        std::fs::write(&src, turned).unwrap();
        // shown 200 x 400: the middle of its height, all green
        let (cw, ch, px) = pixels_of(&converted(convert_cover(&src, Encoding::Png, (100, 40))));
        assert_eq!((cw, ch), (100, 40));
        assert!(px.chunks_exact(4).all(|p| p[1] > 200 && p[0] < 60 && p[2] < 60), "the middle band only");
        // nothing cut: blue on top, red below
        let (cw, ch, px) = pixels_of(&converted(convert_cover(&src, Encoding::Png, (50, 100))));
        assert_eq!((cw, ch), (50, 100));
        let at = |y: u32| &px[((y * 50 + 25) * 4) as usize..][..3];
        assert!(at(5)[0] > 200 && at(50)[1] > 200 && at(95)[2] > 200, "{:?} {:?} {:?}", at(5), at(50), at(95));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Each EXIF orientation's turn shows the picture upright: every pixel of a 3 x 2 picture where EXIF says it shows
    #[test]
    fn exif_orientations_turn_upright() {
        let (w, h) = (3u32, 2u32);
        let stored = move |x: u32, y: u32| (10 + y * w + x) as u8;
        let pixels: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| [stored(x, y), 0, 0, 255])).collect();
        // where the upright picture's (x, y) is in the stored one
        let from = |o: u16, x: u32, y: u32| match o {
            2 => (w - 1 - x, y),
            3 => (w - 1 - x, h - 1 - y),
            4 => (x, h - 1 - y),
            5 => (y, x),
            6 => (y, h - 1 - x),
            7 => (w - 1 - y, h - 1 - x),
            8 => (w - 1 - y, x),
            _ => (x, y),
        };
        for o in 1..=8u16 {
            let (uw, uh) = if o >= 5 { (h, w) } else { (w, h) };
            let got = unsafe {
                with_wic(|f| {
                    let bitmap: IWICBitmapSource = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &pixels)?.into();
                    let source: IWICBitmapSource = match upright_turn(o) {
                        Some(turn) => {
                            let turned = f.CreateBitmapFlipRotator()?;
                            turned.Initialize(&bitmap, turn)?;
                            turned.into()
                        }
                        None => bitmap,
                    };
                    let (mut sw, mut sh) = (0, 0);
                    source.GetSize(&mut sw, &mut sh)?;
                    let mut out = vec![0u8; (sw * sh * 4) as usize];
                    source.CopyPixels(std::ptr::null(), sw * 4, &mut out)?;
                    Ok((sw, sh, out))
                })
            }
            .unwrap();
            assert_eq!((got.0, got.1), (uw, uh), "orientation {o}");
            for (y, x) in (0..uh).flat_map(|y| (0..uw).map(move |x| (y, x))) {
                let (sx, sy) = from(o, x, y);
                assert_eq!(got.2[((y * uw + x) * 4) as usize], stored(sx, sy), "orientation {o} at {x}, {y}");
            }
        }
    }

    // Can WIC encode WebP on this PC? Convert images offers only what stock Windows 11 encodes (it has a WebP decoder, no
    // encoder): cargo test webp_encoder -- --ignored --nocapture
    #[test]
    #[ignore]
    fn webp_encoder() {
        let made = unsafe { with_wic(|f| f.CreateEncoder(&windows::Win32::Graphics::Imaging::GUID_ContainerFormatWebp, std::ptr::null()).map(|_| ())) };
        println!("WebP encoder: {made:?}");
    }

    // One real Find request through Rondell's own request code (Ask AI's), with the key jev::key finds without a typesafe
    // provider in the settings, TYPESAFE_API_KEY (never printed):
    //   cargo test find_on_screen_for_real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn find_on_screen_for_real() {
        let settings = serde_json::json!({});
        let find = |what: &str| {
            let picture = jev::Picture { bytes: fixture_jpeg("settings.png"), format: jev::Format::Jpeg };
            let ask = jev::Ask {
                input: jev::Input::Picture(picture),
                questions: vec![jev::Question { id: "q1".into(), wording: what.into(), kind: jev::Kind::Find }],
                assets: vec![],
            };
            let started = Instant::now();
            let mut answers = jev::ask_ai(&settings, &ask, Instant::now() + jev::BOX_BUDGET, None).unwrap();
            println!("{what}: {:?} in {:?}", answers["q1"], started.elapsed());
            answers.remove("q1").unwrap().unwrap()
        };
        // It's at x 905-977, y 845-877 of the 1360 x 900 page
        let jev::Answer::Find { found: true, edges: Some([top, bottom, left, right]), .. } = find("Where is the Build button") else { panic!("not found") };
        let (cx, cy) = ((left + right) / 2.0, (top + bottom) / 2.0);
        assert!((0.62..0.76).contains(&cx) && (0.9..0.99).contains(&cy), "{cx}, {cy}");
        assert!(matches!(find("Where is the photo of a cat"), jev::Answer::Find { found: false, .. }));
    }
}
