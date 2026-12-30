// The text in a picture, by Windows' own OCR (Windows.Media.Ocr), in the extraction helper only (text.rs: a picture
// that trips the decoder takes the helper down, never Rondell). A picture is decoded by WIC (BitmapDecoder), scaled down
// to the most the recognizer takes; one under MIN_SHORT x MIN_LONG pixels isn't read (an icon, a sprite). A scanned PDF's
// first PDF_PAGES pages are rendered by Windows.Data.Pdf and read the same way. The recognizer: the first of the user's
// languages that has one installed, else Windows' own languages'.
use std::sync::Mutex;

use windows::{
    core::{Interface, PCWSTR},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Globalization::Language,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
    },
    Media::Ocr::{OcrEngine, OcrResult},
    Storage::{
        FileAccessMode,
        Streams::{DataWriter, IRandomAccessStream, InMemoryRandomAccessStream},
    },
    Win32::System::WinRT::CreateRandomAccessStreamOnFile,
};

use crate::pure::OcrWord;

// A picture smaller than this is an icon or a sprite: not read
pub const MIN_SHORT: u32 = 200;
pub const MIN_LONG: u32 = 500;
// A scanned PDF's pages read, and the resolution they're rendered at (a PDF page's size is in 1/96 inch)
const PDF_PAGES: u32 = 3;
const PDF_DPI: f32 = 200.0;

fn open(path: &str) -> Option<IRandomAccessStream> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    unsafe { CreateRandomAccessStreamOnFile(PCWSTR(wide.as_ptr()), FileAccessMode::Read.0 as u32) }.ok()
}

// The recognizer for these languages (ISO 639-1, the user's first), made once per list
fn engine(langs: &[String]) -> Option<OcrEngine> {
    static ONE: Mutex<Option<(Vec<String>, OcrEngine)>> = Mutex::new(None);
    let mut one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, e)) = one.as_ref().filter(|(l, _)| l == langs) {
        return Some(e.clone());
    }
    let installed: Vec<Language> = OcrEngine::AvailableRecognizerLanguages().ok()?.into_iter().collect();
    let primary = |l: &Language| l.LanguageTag().map(|t| t.to_string().split('-').next().unwrap_or("").to_ascii_lowercase()).unwrap_or_default();
    let e = langs
        .iter()
        .find_map(|code| installed.iter().find(|l| primary(l) == *code))
        .and_then(|l| OcrEngine::TryCreateFromLanguage(l).ok())
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())?;
    *one = Some((langs.to_vec(), e.clone()));
    Some(e)
}

// Is a recognizer installed for these languages or Windows' own? (A missing one isn't remembered: one installed later
// is found)
pub fn has_engine(langs: &[String]) -> bool {
    engine(langs).is_some()
}

// What the recognizer read, one picture at a time: the engine is shared, and two readings at once on it fail
fn recognize(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Option<OcrResult> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    engine.RecognizeAsync(bitmap).ok()?.join().ok()
}

// The recognizer's words, a line at a time
fn read(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Option<String> {
    let result = recognize(engine, bitmap)?;
    let mut out = String::new();
    for line in result.Lines().ok()? {
        out.push_str(&line.Text().ok()?.to_string());
        out.push('\n');
    }
    Some(out)
}

// A decoded picture, scaled down to fit `max` pixels a side; None: it can't be decoded, or `small` says it's too small
fn bitmap(decoder: &BitmapDecoder, max: u32, small: impl Fn(u32, u32) -> bool) -> Option<SoftwareBitmap> {
    let (w, h) = (decoder.OrientedPixelWidth().ok()?, decoder.OrientedPixelHeight().ok()?);
    if w == 0 || h == 0 || small(w, h) {
        return None;
    }
    let scale = (max as f64 / w.max(h) as f64).min(1.0);
    let t = BitmapTransform::new().ok()?;
    if scale < 1.0 {
        // (the transform's size is before the orientation is applied)
        let (pw, ph) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
        t.SetScaledWidth(((pw as f64 * scale) as u32).max(1)).ok()?;
        t.SetScaledHeight(((ph as f64 * scale) as u32).max(1)).ok()?;
        t.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    }
    decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()
}

// Too small to hold text worth reading: under MIN_SHORT on its short side or MIN_LONG on its long one
pub fn small(w: u32, h: u32) -> bool {
    w.min(h) < MIN_SHORT || w.max(h) < MIN_LONG
}

// A picture's text ("" when it has none); None: it can't be decoded, it's too small, or there's no recognizer
pub fn image_text(path: &str, langs: &[String]) -> Option<String> {
    let engine = engine(langs)?;
    let max = OcrEngine::MaxImageDimension().ok()?;
    let decoder = BitmapDecoder::CreateAsync(&open(path)?).ok()?.join().ok()?;
    read(&engine, &bitmap(&decoder, max, small)?)
}

// Read text's picture (bytes handed over the helper's pipe, never a file: a screenshot is never saved): its text, ""
// when it has none; None: it can't be decoded or there's no recognizer. Any size: a small one (a dragged region of a
// line or two) is scaled up to READ_LONG on its long side, at most READ_GROW times, as the recognizer reads small text
// poorly.
pub fn picture_text(bytes: &[u8], langs: &[String]) -> Option<String> {
    let engine = engine(langs)?;
    read(&engine, &picture(bytes)?.0)
}

// Find on screen by text's picture, decoded and scaled as picture_text's: each word read, with its line (the
// recognizer's count from 0) and its box in the picture's own px; None: it can't be decoded or there's no recognizer
pub fn picture_words(bytes: &[u8], langs: &[String]) -> Option<Vec<OcrWord>> {
    let engine = engine(langs)?;
    let (bitmap, k) = picture(bytes)?;
    let result = recognize(&engine, &bitmap)?;
    let mut out = Vec::new();
    for (n, line) in result.Lines().ok()?.into_iter().enumerate() {
        for word in line.Words().ok()? {
            let r = word.BoundingRect().ok()?;
            out.push(OcrWord { text: word.Text().ok()?.to_string(), line: n as u32, x: r.X / k, y: r.Y / k, w: r.Width / k, h: r.Height / k });
        }
    }
    Some(out)
}

// A picture from its bytes, scaled for the recognizer, and the scale: up as picture_text says, never down but to the
// recognizer's most (10,000 px: a 4K screenshot is read whole, its small text kept)
fn picture(bytes: &[u8]) -> Option<(SoftwareBitmap, f32)> {
    let max = OcrEngine::MaxImageDimension().ok()?;
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&stream).ok()?;
    writer.WriteBytes(bytes).ok()?;
    writer.StoreAsync().ok()?.join().ok()?;
    writer.DetachStream().ok()?;
    stream.Seek(0).ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let long = decoder.PixelWidth().ok()?.max(decoder.PixelHeight().ok()?).max(1);
    let grow = (READ_LONG as f64 / long as f64).clamp(1.0, READ_GROW);
    let bitmap = scaled(&decoder, (grow * long as f64).min(max as f64) as u32)?;
    let k = bitmap.PixelWidth().ok()?.max(bitmap.PixelHeight().ok()?) as f32 / long as f32;
    Some((bitmap, k))
}

const READ_LONG: u32 = 1600;
const READ_GROW: f64 = 3.0;

// A decoded picture with its long side `long` px (up or down)
fn scaled(decoder: &BitmapDecoder, long: u32) -> Option<SoftwareBitmap> {
    let (pw, ph) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
    if pw == 0 || ph == 0 {
        return None;
    }
    let k = long as f64 / pw.max(ph) as f64;
    let t = BitmapTransform::new().ok()?;
    t.SetScaledWidth(((pw as f64 * k) as u32).max(1)).ok()?;
    t.SetScaledHeight(((ph as f64 * k) as u32).max(1)).ok()?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()
}

// A scanned PDF's first pages' text; None: it can't be opened (encrypted, broken) or there's no recognizer
pub fn pdf_text(path: &str, langs: &[String]) -> Option<String> {
    let engine = engine(langs)?;
    let max = OcrEngine::MaxImageDimension().ok()?;
    let doc = PdfDocument::LoadFromStreamAsync(&open(path)?).ok()?.join().ok()?;
    let mut out = String::new();
    for i in 0..doc.PageCount().ok()?.min(PDF_PAGES) {
        let Ok(page) = doc.GetPage(i) else { break };
        let Ok(size) = page.Size() else { break };
        // At PDF_DPI, at most `max` a side
        let scale = (PDF_DPI / 96.0).min(max as f32 / size.Width.max(size.Height).max(1.0));
        let opts = PdfPageRenderOptions::new().ok()?;
        opts.SetDestinationWidth((size.Width * scale) as u32).ok()?;
        opts.SetDestinationHeight((size.Height * scale) as u32).ok()?;
        let png = InMemoryRandomAccessStream::new().ok()?;
        if page.RenderWithOptionsToStreamAsync(&png, &opts).ok()?.join().is_err() {
            break;
        }
        let stream: IRandomAccessStream = png.cast().ok()?;
        stream.Seek(0).ok()?;
        let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
        if let Some(t) = bitmap(&decoder, max, |_, _| false).and_then(|b| read(&engine, &b)) {
            out.push_str(&t);
        }
    }
    Some(out)
}

// The recognizer's language for these languages (a test says which one read)
#[cfg(test)]
pub fn engine_language(langs: &[String]) -> Option<String> {
    engine(langs)?.RecognizerLanguage().ok()?.LanguageTag().ok().map(|t| t.to_string())
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;

    use windows::Win32::{
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GdiFlush, PatBlt, SelectObject, TextOutW, BITMAPINFO, BITMAPINFOHEADER,
            BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, OUT_DEFAULT_PRECIS, WHITENESS,
        },
        System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
    };

    use super::*;

    // A picture of a line of text, drawn by GDI (black 40 px Segoe UI on white): an uncompressed 1000 x 400 BMP, well
    // over rules::OCR_SIZE. Not a rendered PDF page: Windows.Data.Pdf renders on the graphics card, and its driver can
    // crash the process as it exits (the helper never exits by itself: it's ended), which fails the whole test run.
    pub fn picture_of(line: &str, bmp: &Path) {
        let (w, h) = (1000i32, 400i32);
        let info = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut pixels = unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let dib = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: info, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, dib.into());
            let _ = PatBlt(dc, 0, 0, w, h, WHITENESS);
            let face: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
            let font =
                CreateFontW(40, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, PCWSTR(face.as_ptr()));
            let old_font = SelectObject(dc, font.into());
            let _ = TextOutW(dc, 40, 160, &line.encode_utf16().collect::<Vec<_>>());
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
            SelectObject(dc, old_font);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(dc);
            px
        };
        // GDI leaves the alpha byte 0: opaque
        pixels.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        let mut file = b"BM".to_vec();
        file.extend((54 + pixels.len() as u32).to_le_bytes());
        file.extend([0; 4]);
        file.extend(54u32.to_le_bytes());
        file.extend(40u32.to_le_bytes());
        file.extend(w.to_le_bytes());
        file.extend((-h).to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend([0; 24]);
        file.extend(pixels);
        std::fs::write(bmp, file).unwrap();
    }

    // Whether Windows has its English recognizer: without it another language's reads the tests' line, or none does
    pub fn reads_english() -> bool {
        engine_language(&["en".to_string()]).is_some_and(|l| l.starts_with("en"))
    }

    fn com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    // Windows' OCR, as the helper runs it: a picture's text, in the first of the languages that has a recognizer
    #[test]
    fn the_text_in_a_picture() {
        com();
        if !reads_english() {
            println!("the_text_in_a_picture: no English recognizer on this PC, not run");
            return;
        }
        let bmp = std::env::temp_dir().join(format!("rondell-files-ocr-{}.bmp", std::process::id()));
        picture_of("Invoice for the electrician", &bmp);
        let en = vec!["en".to_string()];
        let text = super::super::rank::clean(&image_text(bmp.to_str().unwrap(), &en).unwrap_or_default(), 1000).to_lowercase();
        assert!(text.contains("invoice for the electrician"), "{text}");
        assert_eq!(image_text("C:\\no such picture.png", &en), None);
        assert!(engine_language(&["xx".into(), "en".into()]).is_some_and(|l| l.starts_with("en")), "the first with a recognizer");
        assert!(engine_language(&["xx".into()]).is_some(), "none: Windows' own");
        assert!(small(199, 1000) && small(1000, 199) && small(400, 499) && !small(200, 500));
        let _ = std::fs::remove_file(&bmp);
    }

    // Find on screen by text's words: each with its box in the picture's px (the 1000 px picture is read at 1600), the
    // text drawn at 40, 160 in a 40 px font
    #[test]
    fn the_words_in_a_picture() {
        com();
        let en = vec!["en".to_string()];
        if !reads_english() {
            println!("the_words_in_a_picture: no English recognizer on this PC, not run");
            return;
        }
        let bmp = std::env::temp_dir().join(format!("rondell-files-words-{}.bmp", std::process::id()));
        picture_of("Invoice electrician", &bmp);
        let words = picture_words(&std::fs::read(&bmp).unwrap(), &en).unwrap();
        let _ = std::fs::remove_file(&bmp);
        assert_eq!(words.iter().map(|w| (w.text.to_lowercase(), w.line)).collect::<Vec<_>>(), [("invoice".into(), 0), ("electrician".to_string(), 0)]);
        let (a, b) = (&words[0], &words[1]);
        assert!((35.0..50.0).contains(&a.x) && (155.0..185.0).contains(&a.y) && (15.0..45.0).contains(&a.h), "{a:?}");
        assert!((50.0..150.0).contains(&a.w) && b.x > a.x + a.w && b.x + b.w < 500.0 && (a.y - b.y).abs() < 10.0, "{b:?}");
        assert_eq!(crate::pure::find_words(&words, "ELECTRICIAN"), Some([b.x, b.y, b.w, b.h]));
        assert_eq!(picture_words(b"not a picture", &en), None);
    }

    // A scanned PDF's page, rendered by Windows.Data.Pdf and read. Run by hand (cargo test a_scanned_pdf -- --ignored):
    // the graphics driver may crash the test process as it exits, after the test passed (see picture_of).
    #[test]
    #[ignore]
    fn a_scanned_pdf() {
        com();
        let pdf = std::env::temp_dir().join(format!("rondell-files-scan-{}.pdf", std::process::id()));
        std::fs::write(&pdf, super::super::text::tests::one_page_pdf("Invoice for the electrician")).unwrap();
        let text = super::super::rank::clean(&pdf_text(pdf.to_str().unwrap(), &["en".to_string()]).unwrap_or_default(), 1000).to_lowercase();
        assert!(text.contains("invoice for the electrician"), "{text}");
        let _ = std::fs::remove_file(&pdf);
    }
}
