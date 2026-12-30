// The Render element step's frame (docs/jev-and-find-on-screen.md): a rounded-rect stroke on a composition layer of its
// own (a click-through, never activated, topmost tool window, comp::Layer) around its spot, drawn in on the compositor
// (Comp::frame). One at a time; it goes after its step's `stays` (a Pick one right after it: when that's answered, hold),
// at Esc (the key's state, polled: the window never takes the focus) or when the next pill runs (core::spawn_run). UI
// thread; nothing runs per frame.
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use slint::{Timer, TimerMode};
use windows::{
    Win32::{
        Foundation::RECT,
        UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE},
    },
    UI::Color,
};

use crate::{
    comp::{Comp, Layer, R},
    pure::{self, BoxStyle},
    win,
};

const POLL: Duration = Duration::from_millis(40); // Esc: a press is down for longer than this
pub const MIN: f32 = 16.0; // logical px: a smaller box grows to this about its centre

struct Mark {
    layer: Layer,
    timer: Timer,
    until: Instant,
}

thread_local! {
    static MARK: RefCell<Option<Mark>> = const { RefCell::new(None) };
}

// The frame around `outer` (screen px: the target grown by the stroke's width, pure::box_frame), in `style` with its
// thickness and radius in device px
pub fn show(comp: &Comp, outer: [i32; 4], style: BoxStyle) {
    let (window, [x, y, w, h], radius) = pure::box_frame(outer, style.thickness, style.radius);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    MARK.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else { return };
        if m.is_none() {
            *m = comp.layer().ok().map(|layer| Mark { layer, timer: Timer::default(), until: Instant::now() });
        }
        let Some(mark) = m.as_mut() else { return };
        let (r, g, b) = style.color;
        if comp.frame(&mark.layer, R::new(x, y, w, h), radius, style.thickness, Color { A: 255, R: r, G: g, B: b }, style.anim).is_err() {
            return;
        }
        win::place(mark.layer.hwnd, &RECT { left: window[0], top: window[1], right: window[2], bottom: window[3] });
        win::show(mark.layer.hwnd, true);
        mark.until = Instant::now() + Duration::from_millis(style.stays_ms);
        mark.timer.start(TimerMode::Repeated, POLL, tick);
    });
}

// The box stays this long from now, whatever its `stays` (a Pick one right after it, which then hides it); one gone stays gone
pub fn hold(ms: u64) {
    MARK.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else { return };
        if let Some(mark) = m.as_mut() {
            mark.until = Instant::now() + Duration::from_millis(ms);
        }
    });
}

// Exit (main.rs): its composition layer goes before the compositor does
pub fn close() {
    drop(MARK.with(|m| m.borrow_mut().take()));
}

pub fn hide() {
    MARK.with(|m| {
        let Ok(m) = m.try_borrow() else { return };
        if let Some(mark) = m.as_ref() {
            mark.timer.stop();
            win::show(mark.layer.hwnd, false);
        }
    });
}

fn tick() {
    let over = MARK.with(|m| m.try_borrow().is_ok_and(|m| m.as_ref().is_some_and(|mark| Instant::now() >= mark.until)));
    if over || unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0 {
        hide();
    }
}

#[cfg(test)]
mod tests {
    use windows::{
        core::Interface,
        Win32::{
            Graphics::{
                Direct2D::{
                    Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F},
                    D2D1CreateFactory, ID2D1Factory, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINE_JOIN_ROUND,
                    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
                },
                Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
                Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapCacheOnLoad},
            },
            System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        },
    };

    use crate::pure::{self, BOX_DRAW_EASE};

    // The draw-in's look without a live run, at 2x: Direct2D strokes the same rounded rect (the default look: 3 px, 8 px
    // corners, #e5484d, outside a target) as far as the animation has traced it at 0, 20, 40, 60 and 100 % of its time
    // (a dash that long, round caps), side by side over a dark desktop. The compositor trims its own path the same way
    // (its rounded rect is Direct2D's), so this is the shape it draws, not a capture of it:
    //   RONDELL_SHOTS=<dir> cargo test show_box_frames -- --ignored
    #[test]
    #[ignore]
    fn show_box_frames() {
        let dir = std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS=<dir>");
        let (cell_w, cell_h, times) = (360.0f32, 200.0f32, [0.0f32, 0.2, 0.4, 0.6, 1.0]);
        let (w, h) = ((cell_w * times.len() as f32) as u32, cell_h as u32);
        let (thickness, radius) = (6.0f32, 16.0f32);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let bitmap = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                ..Default::default()
            };
            let rt = d2d.CreateWicBitmapRenderTarget(&bitmap, &props).unwrap();
            let rgb = |r: u8, g: u8, b: u8| D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 };
            let (red, target) = (pure::BOX_COLOR, rgb(0x4a, 0x47, 0x42));
            let red = rt.CreateSolidColorBrush(&rgb(red.0, red.1, red.2), None).unwrap();
            let target = rt.CreateSolidColorBrush(&target, None).unwrap();
            rt.BeginDraw();
            rt.Clear(Some(&rgb(0x1e, 0x1d, 0x1c)));
            for (i, &t) in times.iter().enumerate() {
                let x0 = i as f32 * cell_w;
                // A 200 x 60 target in the middle of its cell, and the frame around it as Render element places it
                let (tl, tt) = (x0 + (cell_w - 200.0) / 2.0, (cell_h - 60.0) / 2.0);
                let rect = |l: f32, t: f32, r: f32, b: f32| D2D_RECT_F { left: l, top: t, right: r, bottom: b };
                rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(tl, tt, tl + 200.0, tt + 60.0), radiusX: 12.0, radiusY: 12.0 }, &target);
                let g = thickness.ceil() as i32;
                let outer = [tl as i32 - g, tt as i32 - g, tl as i32 + 200 + g, tt as i32 + 60 + g];
                let (window, [lx, ly, lw, lh], r) = pure::box_frame(outer, thickness, radius);
                let (ox, oy) = (window[0] as f32 + lx, window[1] as f32 + ly);
                let path = d2d.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: rect(ox, oy, ox + lw, oy + lh), radiusX: r, radiusY: r }).unwrap();
                let length = path.ComputeLength(None, 0.25).unwrap();
                let traced = pure::bezier(BOX_DRAW_EASE, t) * length;
                if traced <= 0.0 {
                    continue; // nothing drawn yet
                }
                // Dashes are in stroke widths: the traced part, then a gap past the end
                let style = D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    dashOffset: 0.0,
                };
                let dashes = [traced / thickness, (length + thickness) / thickness];
                let stroke = d2d.CreateStrokeStyle(&style, Some(&dashes)).unwrap();
                rt.DrawGeometry(&path, &red, thickness, &stroke);
            }
            rt.EndDraw(None, None).unwrap();
            let out = std::path::Path::new(&dir).join("show-box-draw-frames.png");
            crate::attach::save_png(&wic, &bitmap.cast().unwrap(), &out).unwrap();
            println!("{}", out.display());
        }
    }
}
