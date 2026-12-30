// Where a panel's glass sits, shared by the chat panel (answer.rs) and the notes panel (notes.rs): the monitor work area
// its acrylic layer covers, the panel's rect in it, and the move and edge resize. While dragged the layer spans every
// monitor's work area, so the glass follows onto another screen; dropped, it goes back to the monitor under the panel.
// Where each panel was last left is kept across restarts (`keep`, paths::panels_file).
use std::{collections::BTreeMap, sync::Mutex};

use serde_json::{json, Map, Value};
use windows::Win32::Foundation::RECT;

use crate::{
    app::MARGIN,
    comp::{Comp, Layer, Shape, R},
    core, look, paths, pure, store, win,
};

pub struct Frame {
    pub layer: Layer,
    pub origin: (i32, i32), // the panel monitor's work area, in screen px
    pub size: (f32, f32),
    pub scale: f32,                 // the monitor's, times `zoom`
    zoom: f32,                      // look::zoom, where the panel grows with its page (set_zoom), else 1
    pub spread: Option<(i32, i32)>, // while dragged the layer spans every monitor: its top-left, in screen px
    pub rect: R,                    // the panel, in px from the work area's top-left
}

impl Frame {
    pub fn new(layer: Layer) -> Self {
        Self { layer, origin: (0, 0), size: (0.0, 0.0), scale: 1.0, zoom: 1.0, spread: None, rect: R::default() }
    }

    pub fn px(&self, logical: f32) -> f32 {
        logical * self.scale
    }

    // The layer over a monitor's work area (`scale`: that monitor's)
    pub fn place(&mut self, work: RECT, scale: f32) {
        self.origin = (work.left, work.top);
        self.size = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
        self.scale = scale * self.zoom;
        self.spread = None;
        win::place(self.layer.hwnd, &work);
    }

    // The layer is over this work area at this scale
    pub fn is_on(&self, work: RECT, scale: f32) -> bool {
        (work.left, work.top) == self.origin
            && ((work.right - work.left) as f32, (work.bottom - work.top) as f32) == self.size
            && (scale * self.zoom - self.scale).abs() < 0.001 // (set_zoom's rounding)
    }

    // The pages' zoom changed (look::zoom): a panel on screen (`shape`) keeps its logical size and its top-left corner
    pub fn set_zoom(&mut self, comp: &Comp, shape: Option<&Shape>, radius: f32) {
        let k = look::zoom() / self.zoom;
        if k == 1.0 {
            return;
        }
        self.zoom = look::zoom();
        self.scale *= k;
        if let Some(shape) = shape {
            let at = self.screen_rect(self.rect);
            self.rect = self.inside(at.left as f32, at.top as f32, (self.rect.w * k).min(self.size.0), (self.rect.h * k).min(self.size.1));
            self.land(comp, shape, radius);
        }
    }

    // A panel rect in the layer's own coordinates (they differ from the monitor's while the layer spans them all)
    pub fn glass(&self, r: R) -> R {
        let (lx, ly) = self.spread.unwrap_or(self.origin);
        R { x: r.x + (self.origin.0 - lx) as f32, y: r.y + (self.origin.1 - ly) as f32, ..r }
    }

    pub fn screen_rect(&self, r: R) -> RECT {
        let (x, y) = (self.origin.0 + r.x.round() as i32, self.origin.1 + r.y.round() as i32);
        RECT { left: x, top: y, right: x + r.w.round() as i32, bottom: y + r.h.round() as i32 }
    }

    // A logical size in this monitor's px, no larger than its work area within the margin
    pub fn fit(&self, logical: (f32, f32)) -> (f32, f32) {
        fit(logical, self.scale, self.size, self.px(MARGIN))
    }

    // A w x h px panel with its top-left at screen px (x, y), kept inside the work area
    pub fn inside(&self, x: f32, y: f32, w: f32, h: f32) -> R {
        let (l, t) = self.origin;
        let (x, y) = pure::clamp_into(x, y, w, h, (l, t, l + self.size.0 as i32, t + self.size.1 as i32));
        R::new(x - l as f32, y - t as f32, w, h)
    }

    // `from` with its edges (any of l, r, b) dragged dx, dy screen CSS px (screenX, which a page's zoom doesn't change), no
    // smaller than `min` logical px and inside the work area
    pub fn resized(&self, from: R, edges: &str, dx: f32, dy: f32, min: (f32, f32)) -> R {
        let screen = self.scale / self.zoom;
        resize(from, edges, (dx * screen, dy * screen), (self.px(min.0), self.px(min.1)), self.size, self.px(MARGIN))
    }

    // Dragged to screen px (x, y), its top-left: its top `h` px stay inside the work area of the monitor under them, and
    // the glass follows at once. The layer is clipped to its monitor: the first move spreads it over them all, so the
    // glass goes along onto another.
    pub fn drag(&mut self, comp: &Comp, shape: &Shape, x: f32, y: f32, h: f32) {
        if self.spread.is_none() {
            let all = win::work_areas().iter().fold(self.screen_rect(R::new(0.0, 0.0, self.size.0, self.size.1)), |u, (w, _)| RECT {
                left: u.left.min(w.left),
                top: u.top.min(w.top),
                right: u.right.max(w.right),
                bottom: u.bottom.max(w.bottom),
            });
            self.spread = Some((all.left, all.top));
            win::move_to(self.layer.hwnd, &all);
        }
        let (work, _) = win::monitor_at((x + self.rect.w / 2.0) as i32, (y + h / 2.0) as i32);
        let (x, y) = pure::clamp_into(x, y, self.rect.w, h, (work.left, work.top, work.right, work.bottom));
        self.rect.x = x - self.origin.0 as f32;
        self.rect.y = y - self.origin.1 as f32;
        let _ = comp.rect(shape, self.glass(self.rect), 0);
    }

    // Dropped: the layer goes back to one monitor, the one under the panel's top `h` px. None: the monitor it was on, the
    // glass back in its coordinates. Some(where it was dropped, screen px): another monitor (or its work area or scale
    // changed), whose origin, size and scale the frame has now; the owner sizes `rect` there from its logical size (a
    // smaller screen's clamp isn't kept), then `land`s.
    pub fn release(&mut self, comp: &Comp, shape: &Shape, h: f32) -> Option<RECT> {
        let screen = self.screen_rect(self.rect);
        let (work, scale) = win::monitor_at((screen.left + screen.right) / 2, screen.top + (h / 2.0) as i32);
        let size = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
        let spread = self.spread.take().is_some();
        if self.is_on(work, scale) {
            if spread {
                win::move_to(self.layer.hwnd, &work);
                let _ = comp.rect(shape, self.rect, 0);
            }
            return None;
        }
        self.origin = (work.left, work.top);
        self.size = size;
        self.scale = scale * self.zoom;
        win::move_to(self.layer.hwnd, &work);
        Some(screen)
    }

    // After a drop onto another monitor: the glass at `rect`, its corners (`radius` logical px) at this monitor's scale
    pub fn land(&self, comp: &Comp, shape: &Shape, radius: f32) {
        let _ = comp.max_radius(shape, self.px(radius));
        let _ = comp.rect(shape, self.rect, 0);
    }
}

// Where a panel was last left: its top-left in screen px, its width and a dragged height in logical px (none: the
// height follows the content)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    pub x: i32,
    pub y: i32,
    pub w: f32,
    pub h: Option<f32>,
}

// By panel name ("chat", …)
static KEPT: Mutex<BTreeMap<String, Kept>> = Mutex::new(BTreeMap::new());
// Held for the startup read and for a whole write, which serialises the map as it is then: writes never overlap, the last
// holds the newest, and none goes out before the file was read (true once it was)
static WRITING: Mutex<bool> = Mutex::new(false);

pub fn kept(name: &str) -> Option<Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(name).copied()
}

// A panel was moved or resized: kept, and the file written on a worker (N1) when it changed
pub fn keep(name: &str, k: Kept) {
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if all.get(name) == Some(&k) {
        return;
    }
    all.insert(name.to_string(), k);
    drop(all);
    core::spawn_job("panels save", || {
        let mut read = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        read_once(&mut read);
        let text = kept_json(&KEPT.lock().unwrap_or_else(|e| e.into_inner()));
        if let Err(e) = store::write_atomic(&paths::panels_file(), text.as_bytes()) {
            crate::log(&format!("panels: couldn't save where they were left ({e})"));
        }
    });
}

// At startup, on a worker. A missing, unreadable or non-JSON file keeps nothing and is written over (it's only a cache
// of positions); a place kept before the read finished stays.
pub fn load_kept() {
    core::spawn_job("panels", || read_once(&mut WRITING.lock().unwrap_or_else(|e| e.into_inner())));
}

// Under WRITING: the file's places fill the names not kept yet, once (a save that runs first reads it too)
fn read_once(read: &mut bool) {
    if std::mem::replace(read, true) {
        return;
    }
    let file = std::fs::read_to_string(paths::panels_file()).map(|t| parse_kept(&t)).unwrap_or_default();
    let mut all = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    for (name, k) in file {
        all.entry(name).or_insert(k);
    }
}

// {"chat": {"x", "y", "w", "h": number or null}}: an entry with a missing or bad field is dropped
fn parse_kept(text: &str) -> BTreeMap<String, Kept> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let at = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
    let size = |v: &Value| v.as_f64().map(|f| f as f32).filter(|f| f.is_finite() && *f > 0.0);
    let entry = |e: &Value| {
        let h = if e["h"].is_null() { None } else { Some(size(&e["h"])?) };
        Some(Kept { x: at(&e["x"])?, y: at(&e["y"])?, w: size(&e["w"])?, h })
    };
    v.as_object().into_iter().flatten().filter_map(|(name, e)| Some((name.clone(), entry(e)?))).collect()
}

fn kept_json(all: &BTreeMap<String, Kept>) -> String {
    let m: Map<String, Value> = all.iter().map(|(name, k)| (name.clone(), json!({"x": k.x, "y": k.y, "w": k.w, "h": k.h}))).collect();
    Value::Object(m).to_string()
}

// A page's "resize:<edges>:<dx>:<dy>" after its prefix: the edges and the CSS px moved since the press
pub fn edges_of(msg: &str) -> Option<(&str, f32, f32)> {
    let mut parts = msg.split(':');
    let (Some(edges), Some(dx), Some(dy)) = (parts.next(), parts.next(), parts.next()) else { return None };
    Some((edges, dx.parse().ok()?, dy.parse().ok()?))
}

// A logical size at `scale`, no larger than the work area (`size`, px) within the margin `m` (px)
fn fit((w, h): (f32, f32), scale: f32, size: (f32, f32), m: f32) -> (f32, f32) {
    ((w * scale).min(size.0 - 2.0 * m), (h * scale).min(size.1 - 2.0 * m))
}

// The edge resize, all in px: the left edge keeps the right one where it was, none passes the margin `m` of the work
// area (`size`); the bottom grows below the top. A work area too small for `min` gives it the room there is. An edge
// already past the margin (dragged flush to the screen's edge) may stay where it is: pressing a grip never shrinks it.
fn resize(from: R, edges: &str, (dx, dy): (f32, f32), (min_w, min_h): (f32, f32), size: (f32, f32), m: f32) -> R {
    let max_w = (size.0 - 2.0 * m).max(from.w);
    let mut r = from;
    if edges.contains('l') {
        r.w = (from.w - dx).max(min_w).min(max_w);
        r.x = (from.x + from.w - r.w).max(m.min(from.x));
        r.w = from.x + from.w - r.x;
    }
    if edges.contains('r') {
        r.w = (from.w + dx).max(min_w).min(max_w).min((size.0 - m - r.x).max(from.x + from.w - r.x));
    }
    if edges.contains('b') {
        r.h = (from.h + dy).max(min_h).min((size.1 - m - from.y).max(from.h));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_resize_inside_the_work_area() {
        let (size, m, min) = ((1920.0, 1040.0), 12.0, (360.0, 240.0));
        let from = R::new(600.0, 100.0, 520.0, 352.0);
        let at = |edges: &str, dx: f32, dy: f32| resize(from, edges, (dx, dy), min, size, m);
        assert_eq!(at("r", 80.0, 0.0), R { w: 600.0, ..from });
        assert_eq!(at("b", 0.0, 48.0), R { h: 400.0, ..from });
        // Dragged flush to the bottom and left edges (past the margin): pressing a grip keeps it as it is
        let flush = R::new(0.0, 1040.0 - 352.0, 520.0, 352.0);
        assert_eq!(resize(flush, "bl", (0.0, 0.0), min, size, m), flush);
        assert_eq!(resize(flush, "b", (0.0, 30.0), min, size, m), flush, "no growing past the screen's edge");
        // The left edge moves x and keeps the right edge
        assert_eq!(at("l", -100.0, 0.0), R { x: 500.0, w: 620.0, ..from });
        assert_eq!(at("lb", 60.0, -20.0), R { x: 660.0, w: 460.0, h: 332.0, ..from });
        // Never below the minimum
        assert_eq!(at("r", -400.0, 0.0), R { w: 360.0, ..from });
        assert_eq!(at("l", 400.0, 0.0), R { x: 760.0, w: 360.0, ..from });
        assert_eq!(at("b", 0.0, -300.0), R { h: 240.0, ..from });
        // Never past the margin
        assert_eq!(at("r", 2000.0, 0.0), R { w: 1920.0 - 12.0 - 600.0, ..from });
        assert_eq!(at("l", -2000.0, 0.0), R { x: 12.0, w: 1108.0, ..from });
        assert_eq!(at("b", 0.0, 2000.0), R { h: 1040.0 - 12.0 - 100.0, ..from });
        // Other letters and no letters change nothing
        assert_eq!(at("", 50.0, 50.0), from);
        // A work area smaller than the minimum: the room there is, no panic
        let low = R::new(12.0, 900.0, 520.0, 128.0);
        assert_eq!(resize(low, "b", (0.0, 10.0), min, size, m).h, 128.0);
    }

    #[test]
    fn a_logical_size_fits_the_work_area() {
        assert_eq!(fit((520.0, 352.0), 1.5, (2560.0, 1400.0), 18.0), (780.0, 528.0));
        // A smaller screen clamps it within the margin
        assert_eq!(fit((1200.0, 900.0), 1.0, (1280.0, 680.0), 12.0), (1200.0, 656.0));
        assert_eq!(fit((1400.0, 300.0), 1.0, (1280.0, 680.0), 12.0), (1256.0, 300.0));
    }

    #[test]
    fn resize_messages_parse() {
        assert_eq!(edges_of("lb:-12.5:30"), Some(("lb", -12.5, 30.0)));
        assert_eq!(edges_of("r:4:0"), Some(("r", 4.0, 0.0)));
        assert_eq!(edges_of("r:4"), None);
        assert_eq!(edges_of("r:x:0"), None);
    }

    #[test]
    fn kept_places_read_back() {
        let all = BTreeMap::from([
            ("chat".to_string(), Kept { x: -1910, y: 40, w: 641.5, h: None }),
            ("notes".to_string(), Kept { x: 12, y: 12, w: 360.0, h: Some(480.25) }),
        ]);
        assert_eq!(parse_kept(&kept_json(&all)), all);
        assert_eq!(parse_kept(&format!("\u{feff}{}", kept_json(&all))), all, "a BOM");
        // Not JSON or not an object: nothing kept
        for bad in ["", "{not json", "[1, 2]", "null", "\"chat\""] {
            assert!(parse_kept(bad).is_empty(), "{bad}");
        }
        // A bad entry is dropped, the others stay
        let text = r#"{"chat": {"x": 10, "y": 20, "w": 500}, "a": {"x": 1, "y": 2}, "b": {"x": 1.5, "y": 2, "w": 400},
            "c": {"x": 1, "y": 2, "w": 0}, "d": {"x": 1, "y": 2, "w": -3}, "e": {"x": 1, "y": 2, "w": 400, "h": 0},
            "f": {"x": 1, "y": 2, "w": 1e300}, "g": {"x": 1, "y": 2, "w": 400, "h": "tall"}, "h": 5,
            "i": {"x": 99999999999, "y": 2, "w": 400}, "j": {"x": 1, "y": 2, "w": 400, "h": 1e300}}"#;
        assert_eq!(parse_kept(text), BTreeMap::from([("chat".to_string(), Kept { x: 10, y: 20, w: 500.0, h: None })]));
    }
}
