// A picture a model made, from the page's data to what Slint draws
use slint::{Rgba8Pixel, SharedPixelBuffer};
use windows::{
    core::Interface,
    Win32::Graphics::Imaging::{
        GUID_WICPixelFormat32bppPRGBA, IWICBitmapSource, WICBitmapDitherTypeNone, WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom,
    },
};

use crate::{core::screen, qsguard};

const MAX_W: u32 = 1600; // the widest a panel draws one, in px

// base64 of any image WIC reads. Call it on a worker
pub fn read(data: &str) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let bytes = qsguard::base64_decode(data)?;
    unsafe {
        screen::with_wic(|f| {
            let frame = screen::decode(f, &bytes)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let k = (MAX_W as f64 / w.max(1) as f64).min(1.0);
            let (w, h) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
            let scaler = f.CreateBitmapScaler()?;
            scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeHighQualityCubic)?;
            let rgba = f.CreateFormatConverter()?;
            let source: IWICBitmapSource = scaler.cast()?;
            rgba.Initialize(&source, &GUID_WICPixelFormat32bppPRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut px = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
            rgba.CopyPixels(std::ptr::null(), w * 4, px.make_mut_bytes())?;
            Ok(px)
        })
    }
    .ok()
}
