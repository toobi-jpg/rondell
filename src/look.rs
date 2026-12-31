// RustyFiles' look (docs/native-ui.md, "RustyFiles' look"): in the copy of its store Rondell wears that file manager's
// theme, colours, accent, font, text size and glass, as its look.json says, and follows each change of it. Every other copy
// reads and watches nothing (file()). A worker waits for changes of the file's folder and sends each new look to the UI
// thread (CoreMsg::Look); App::relook puts it on the native windows and the open pages, whose look.css is css().
use std::{
    cell::OnceCell,
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
};

use serde_json::{json, Map, Value};
use slint::{Color, ComponentHandle, Global};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, RECT, WAIT_OBJECT_0},
        Storage::FileSystem::{
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        },
        System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE},
    },
};

use crate::{
    core::{self, CoreMsg},
    fonts, paths,
    pure::{self, palette::Rgb},
    rustyfiles, Ink, Type,
};

type Rgba = [u8; 4];

const MAX_BYTES: u64 = 64 * 1024;
// What text keeps on its ground (WCAG AA)
const READABLE: f32 = 4.5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Material {
    Acrylic,
    Mica, // mica_alt too
    Solid,
    Glass { frost: f64, tint: f64, saturation: f64 }, // 0 to 100
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub light: bool,
    font: String,  // an installed or bundled family's name (fonts::valid)
    pub text: f32, // text_percent as a factor
    material: Material,
    window: Rgba,
    card: Rgba,
    text1: Rgba,
    text2: Rgba,
    text3: Rgba,
    border: Rgba,
    divider: Rgba,
    accent: Rgba,
    accent_text: Rgba,
    hover: Rgba,
    pressed: Rgba,
    selection: Rgba,
    danger: Rgba,
    base: Rgb, // the window colour, opaque: over the theme's own ground
}

// --- Reading the file ---

// #RRGGBB, or #RRGGBBAA with its alpha last
fn hex(v: &Value) -> Option<Rgba> {
    let h = v.as_str()?.strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()) && (h.len() == 6 || h.len() == 8))?;
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?, if h.len() == 8 { byte(6)? } else { 255 }])
}

fn clamped(v: &Value, lo: f64, hi: f64, missing: f64) -> f64 {
    v.as_f64().unwrap_or(missing).clamp(lo, hi)
}

// None: not a version 1 look file, or one with a part that can't be read. Keys it doesn't know are skipped. `font`: the
// family Rondell draws in for the one the file names
fn parse(bytes: &[u8], font: impl Fn(&str) -> String) -> Option<Look> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    if v["version"] != 1 {
        return None;
    }
    let (light, black) = match v["theme"].as_str()? {
        "light" => (true, false),
        "dark" => (false, false),
        "black" => (false, true),
        _ => return None,
    };
    let glass = |k: &str| clamped(&v["glass"][k], 0.0, 100.0, 50.0);
    let material = match v["material"].as_str()? {
        _ if black => Material::Solid,
        "acrylic" => Material::Acrylic,
        "mica" | "mica_alt" => Material::Mica,
        "solid" => Material::Solid,
        "glass" => Material::Glass { frost: glass("frost"), tint: glass("tint"), saturation: glass("saturation") },
        _ => return None,
    };
    let color = |k: &str| hex(&v["colors"][k]);
    let window = color("window")?;
    let ground = if black {
        [0; 3]
    } else if light {
        [0xF3; 3]
    } else {
        [0x20; 3]
    };
    Some(Look {
        light,
        font: font(v["font"].as_str().unwrap_or("")),
        text: clamped(&v["text_percent"], 87.0, 125.0, 100.0) as f32 / 100.0,
        material,
        window,
        card: color("card")?,
        text1: color("text")?,
        text2: color("text_secondary")?,
        text3: color("text_tertiary")?,
        border: color("border")?,
        divider: color("divider")?,
        accent: color("accent")?,
        accent_text: color("accent_text")?,
        hover: color("hover")?,
        pressed: color("pressed")?,
        selection: color("selection")?,
        danger: color("danger")?,
        base: over(window, ground.into()),
    })
}

// The log never gets the file's text, only that it can't be read
fn read(file: &Path) -> Option<Look> {
    let mut bytes = Vec::new();
    std::fs::File::open(file).ok()?.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    let look = if bytes.len() as u64 > MAX_BYTES { None } else { parse(&bytes, fonts::valid) };
    if look.is_none() {
        crate::log("look: the file can't be read, the look stays as it is");
    }
    look
}

// The look file, for the store's copy only: RUSTYFILES_LOOK, else look.json in the store's folder. An installed Rondell may
// inherit the variable from a program that RustyFiles started, so there it counts for nothing; a test build takes it
fn file_of(home: Option<&Path>, var: Option<OsString>, test_build: bool) -> Option<PathBuf> {
    let var = var.filter(|v| !v.is_empty()).map(PathBuf::from).filter(|_| home.is_some() || test_build);
    var.or_else(|| Some(home?.parent()?.join("look.json")))
}

pub fn file() -> Option<PathBuf> {
    file_of(rustyfiles::home(), std::env::var_os("RUSTYFILES_LOOK"), !paths::is_install())
}

// --- Following it ---

static LOOK: RwLock<Option<Arc<Look>>> = RwLock::new(None);
static WATCH: Mutex<Option<Arc<Handle>>> = Mutex::new(None);

struct Handle(HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// The look Rondell wears; None: its own
pub fn current() -> Option<Arc<Look>> {
    LOOK.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(look: Option<Arc<Look>>) {
    *LOOK.write().unwrap_or_else(|e| e.into_inner()) = look;
}

// settings rustyfilesLook at the start and on each change of the settings: follows the file or lets it go. true when that
// changed the look (App::relook). The file is under 64 KB, so it is read here, before the first window shows (N1)
pub fn sync(settings: &Value) -> bool {
    let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    let file = file().filter(|_| settings["rustyfilesLook"] != false);
    if file.is_some() == watch.is_some() {
        return false;
    }
    let was = current();
    if let Some(stop) = watch.take() {
        end(&stop);
    }
    set(file.as_deref().and_then(read).map(Arc::new));
    if let (Some(file), Ok(stop)) = (file, unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) {
        let stop = Arc::new(Handle(stop));
        *watch = Some(stop.clone());
        core::spawn_job("rustyfiles look", move || follow(&file, &stop, |look| core::send(CoreMsg::Look(look))));
    }
    was != current()
}

// A new look from the worker (CoreMsg::Look). false: the setting went off meanwhile
pub fn arrived(look: Arc<Look>) -> bool {
    let on = WATCH.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    if on {
        set(Some(look));
    }
    on
}

// Rondell quits: the worker ends
pub fn stop() {
    if let Some(stop) = WATCH.lock().unwrap_or_else(|e| e.into_inner()).take() {
        end(&stop);
    }
}

fn end(stop: &Handle) {
    unsafe {
        let _ = SetEvent(stop.0);
    }
}

// Waits for changes of the file's folder (RustyFiles writes look.json.tmp and renames it) and sends each new look, until
// `stop` is set. A file that's gone or broken changes nothing
fn follow(file: &Path, stop: &Handle, send: impl Fn(Arc<Look>)) {
    fonts::list(); // so the font named in the file is known (fonts::valid)
    let Some(dir) = file.parent() else { return };
    let changed = unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir), false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) };
    let Ok(changed) = changed else { return crate::log("look: its folder can't be watched") };
    let mut last = current();
    loop {
        if let Some(look) = read(file).map(Arc::new).filter(|l| last.as_ref() != Some(l)) {
            last = Some(look.clone());
            send(look);
        }
        let woke = unsafe { WaitForMultipleObjects(&[stop.0, changed], false, INFINITE) };
        if woke.0 != WAIT_OBJECT_0.0 + 1 || unsafe { FindNextChangeNotification(changed) }.is_err() {
            break;
        }
    }
    unsafe {
        let _ = FindCloseChangeNotification(changed);
    }
}

// --- Colours ---

fn rgb([r, g, b, _]: Rgba) -> Rgb {
    (r, g, b)
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

// A colour with its alpha over an opaque one
fn over(top: Rgba, ground: Rgb) -> Rgb {
    mix(ground, rgb(top), top[3] as f32 / 255.0)
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    let lin = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = |(r, g, b): Rgb| 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b) + 0.05;
    let (a, b) = (lum(a), lum(b));
    a.max(b) / a.min(b)
}

const WHITE: Rgb = (255, 255, 255);
const BLACK: Rgb = (0, 0, 0);

impl Look {
    fn accent(&self) -> Rgb {
        over(self.accent, self.base)
    }

    // A pressed or hovered accent fill: a step towards its own ink's other side, so the ink on it stays readable
    fn accent_step(&self, k: f32) -> Rgb {
        let away = if contrast(self.on_accent(), BLACK) > contrast(self.on_accent(), WHITE) { BLACK } else { WHITE };
        mix(self.accent(), away, k)
    }

    // Text on the accent: the file's, or black or white where that one can't be read
    fn on_accent(&self) -> Rgb {
        let (accent, own) = (self.accent(), over(self.accent_text, self.accent()));
        if contrast(own, accent) >= READABLE {
            own
        } else if contrast(BLACK, accent) > contrast(WHITE, accent) {
            BLACK
        } else {
            WHITE
        }
    }

    // The accent as text on the window: moved towards the text colour until it can be read
    fn accent_ink(&self) -> Rgb {
        let text = over(self.text1, self.base);
        (0..=10).map(|k| mix(self.accent(), text, k as f32 / 10.0)).find(|c| contrast(*c, self.base) >= READABLE).unwrap_or(text)
    }

    // The accent in place of a pill's hover colour: where no AI gives one, and for white, which a light pill wouldn't show
    // (settings/state.js autoColor does the same)
    pub fn hover_color(&self, family: &str, color: &str) -> Option<String> {
        (family == "none" || self.light && color.eq_ignore_ascii_case("#ffffff")).then(|| self.accent_hex())
    }

    fn accent_hex(&self) -> String {
        let (r, g, b) = self.accent();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    // Popups are opaque: a card over the window
    fn popup(&self) -> Rgb {
        over(self.card, self.base)
    }

    // The colour tokens.slint's Ink takes for `name`, `own` its Rondell colour: from the file where it has one, else own;
    // on a light window own's white alphas turn black and the status colours are settings.css's light ones
    fn ink(&self, name: &str, own: Rgba) -> Rgba {
        let with = |(r, g, b): Rgb, a: u8| [r, g, b, a];
        match name.strip_prefix("light_").unwrap_or(name) {
            "t1" | "hot" => self.text1,
            "t2" => self.text2,
            "t3" => self.text3,
            "accent" => with(self.accent(), 255),
            "accent_h" => with(self.accent_step(0.12), 255),
            "accent_p" => with(self.accent_step(0.24), 255),
            "on_accent" => with(self.on_accent(), 255),
            "accent_sel" | "dial" | "dial_hot" | "dial_line" => with(self.accent(), own[3]),
            "hover" => self.hover,
            "press" => self.pressed,
            "sel" => self.selection,
            "line" => self.border,
            "off_ink" => with(rgb(self.text1), own[3]),
            "pop" => with(self.popup(), 255),
            "panel_ring" => with(self.base, 255),
            "danger" | "danger_ink" => self.danger,
            "danger_soft" => with(rgb(self.danger), own[3]),
            "ok" | "ok_ink" | "ok_soft" if self.light => with((0x25, 0x66, 0x3C), own[3]),
            "warn" if self.light => [0x94, 0x62, 0x00, 255],
            "err_ink" | "err_glyph" if self.light => [0xA2, 0x25, 0x1A, 255],
            "over_thumb" | "over_thumb_h" if self.light => with(WHITE, own[3]),
            "sheen" => own, // on the accent
            _ if self.light && rgb(own) == WHITE => with(BLACK, own[3]),
            _ => own,
        }
    }

    // The glass (pure::Theme): the material's numbers over the window colour. The glass's refraction isn't drawn: Composition
    // has no displacement (pure::THEMES)
    pub fn theme(&self) -> pure::Theme {
        let border = (self.border[3] as f64 / 2.55).round();
        let (name, tint, pill, blur, sat) = match self.material {
            Material::Solid => ("flat", 0.0, 0.0, 30.0, 100.0),
            Material::Acrylic => ("acrylic", 70.0, 55.0, 30.0, 110.0),
            Material::Mica => ("acrylic", 85.0, 80.0, 30.0, 110.0),
            Material::Glass { frost, tint, saturation } => ("liquid", 30.0 + 0.5 * tint, 25.0 + 0.5 * tint, 30.0 + 0.3 * frost, 100.0 + 1.15 * saturation),
        };
        let edge = |k: &str| (k == "border").then_some(border);
        let mut theme = pure::Theme::parse(name, |k| match k {
            "tint" => Some(tint),
            "pillTint" => Some(pill),
            "blur" => Some(blur),
            "sat" => Some(sat),
            _ => edge(k).filter(|_| name != "liquid"), // (Liquid's own hairline)
        })
        .with_flat(edge);
        theme.base = Some(self.base());
        theme
    }

    // What every glass stands on, a named look's too: Rondell's text is this look's, so it must be readable there
    pub fn base(&self) -> pure::Base {
        let [r, g, b, _] = self.window;
        pure::Base { rgb: [r, g, b], light: self.light }
    }

    // The same for Settings' previews (settings/rings.js ringGlass): a settings theme object and the base
    pub fn page_json(&self) -> Value {
        let theme = self.theme();
        let values = |t: pure::Theme| {
            let row = pure::THEMES[t.name as usize];
            let mut v: Map<String, Value> = row.1.iter().map(|r| (r.0.to_string(), t.get(r.0).into())).collect();
            v.insert("pillsInherit".into(), false.into());
            (row.0.to_string(), Value::Object(v))
        };
        let mut t = Map::from_iter([values(theme.as_flat()), values(theme)]);
        t.insert("name".into(), pure::THEMES[theme.name as usize].0.into());
        json!({"theme": t, "base": self.base().rgb, "light": self.light, "accent": self.accent_hex()})
    }
}

// --- The native windows ---

fn to_slint([r, g, b, a]: Rgba) -> Color {
    Color::from_argb_u8(a, r, g, b)
}

macro_rules! inks {
    ($($get:ident $set:ident $name:literal)*) => {
        fn paint_ink(ink: &Ink, look: Option<&Look>) {
            thread_local!(static OWN: OnceCell<Vec<Color>> = const { OnceCell::new() });
            // Rondell's own colours, as tokens.slint has them, read before the first change
            let own = OWN.with(|o| o.get_or_init(|| vec![$(ink.$get()),*]).clone());
            let mut own = own.into_iter();
            $(if let Some(c) = own.next() {
                ink.$set(look.map_or(c, |l| to_slint(l.ink($name, [c.red(), c.green(), c.blue(), c.alpha()]))));
            })*
        }
        #[cfg(test)]
        const INKS: &[&str] = &[$($name),*];
    };
}

inks! {
    get_t1 set_t1 "t1"
    get_t2 set_t2 "t2"
    get_t3 set_t3 "t3"
    get_hot set_hot "hot"
    get_accent set_accent "accent"
    get_accent_h set_accent_h "accent_h"
    get_accent_p set_accent_p "accent_p"
    get_on_accent set_on_accent "on_accent"
    get_accent_sel set_accent_sel "accent_sel"
    get_dial set_dial "dial"
    get_dial_hot set_dial_hot "dial_hot"
    get_dial_line set_dial_line "dial_line"
    get_s0 set_s0 "s0"
    get_s1 set_s1 "s1"
    get_s2 set_s2 "s2"
    get_s3 set_s3 "s3"
    get_s4 set_s4 "s4"
    get_hover set_hover "hover"
    get_press set_press "press"
    get_sel set_sel "sel"
    get_line set_line "line"
    get_lift set_lift "lift"
    get_muted set_muted "muted"
    get_sheen set_sheen "sheen"
    get_line_hi set_line_hi "line_hi"
    get_off_ink set_off_ink "off_ink"
    get_faded set_faded "faded"
    get_switch_off set_switch_off "switch_off"
    get_pop set_pop "pop"
    get_over_thumb set_over_thumb "over_thumb"
    get_over_thumb_h set_over_thumb_h "over_thumb_h"
    get_ok set_ok "ok"
    get_danger set_danger "danger"
    get_warn set_warn "warn"
    get_ok_ink set_ok_ink "ok_ink"
    get_danger_ink set_danger_ink "danger_ink"
    get_ok_soft set_ok_soft "ok_soft"
    get_danger_soft set_danger_soft "danger_soft"
    get_box_red set_box_red "box_red"
    get_err_fill set_err_fill "err_fill"
    get_err_rim set_err_rim "err_rim"
    get_err_tile set_err_tile "err_tile"
    get_err_ink set_err_ink "err_ink"
    get_err_glyph set_err_glyph "err_glyph"
    get_light_t1 set_light_t1 "light_t1"
    get_light_t2 set_light_t2 "light_t2"
    get_light_t3 set_light_t3 "light_t3"
    get_light_off_ink set_light_off_ink "light_off_ink"
    get_light_sel set_light_sel "light_sel"
    get_light_press set_light_press "light_press"
    get_light_disabled set_light_disabled "light_disabled"
    get_panel_ring set_panel_ring "panel_ring"
    get_light_panel_ring set_light_panel_ring "light_panel_ring"
}

// The current look's colours, font and text size on a native window (the Overlay, the PanelHeader: each has its own globals)
pub fn paint<'a, W: ComponentHandle>(ui: &'a W)
where
    Ink<'a>: Global<'a, W>,
    Type<'a>: Global<'a, W>,
{
    let look = current();
    paint_ink(&ui.global::<Ink>(), look.as_deref());
    let font = look.as_ref().map_or(fonts::DEFAULT, |l| &l.font);
    ui.global::<Type>().set_family(font.into());
    ui.global::<Type>().set_k(if font == fonts::DEFAULT { 0.96 } else { 1.0 } * zoom());
}

// Rust's own inks (pure::palette): the look's in its place
pub fn t1() -> Color {
    current().map_or_else(|| to_color(pure::palette::T1), |l| to_slint(l.text1))
}

pub fn t2() -> Color {
    current().map_or_else(|| to_color(pure::palette::T2), |l| to_slint(l.text2))
}

// A hovered pill without a colour of its own
pub fn accent() -> Rgb {
    current().map_or(pure::palette::ACCENT, |l| l.accent())
}

// A provider's mark: a white one in the text colour, so a light look shows it too
pub fn mark(color: Color) -> Color {
    let white = to_color(WHITE);
    current().filter(|_| color == white).map_or(color, |l| to_slint(l.text1))
}

fn to_color((r, g, b): Rgb) -> Color {
    Color::from_rgb_u8(r, g, b)
}

// The light build's own windows (light/shell.rs): whether they are light, and their ground
#[cfg(not(feature = "full"))]
pub fn is_light() -> bool {
    current().is_some_and(|l| l.light)
}

#[cfg(not(feature = "full"))]
pub fn window_color() -> Color {
    current().map_or_else(|| Color::from_rgb_u8(0x1b, 0x1b, 0x1b), |l| to_color(l.base))
}

// text_percent as a factor: the native text's, and the zoom of Settings', the notes' and the clipboard panel's pages, whose
// windows grow with it
pub fn zoom() -> f32 {
    current().map_or(1.0, |l| l.text)
}

// A monitor's work area and scale (win::monitor_at) for a window that grows with its page
pub fn zoomed((work, scale): (RECT, f32)) -> (RECT, f32) {
    (work, scale * zoom())
}

// --- The pages ---

// A family's name as a CSS string: every character that isn't a letter, a digit, a space or a dash is escaped, so it can't
// end the string
fn css_string(name: &str) -> String {
    let c = |c: char| if c.is_alphanumeric() || c == ' ' || c == '-' { c.to_string() } else { format!("\\{:x} ", c as u32) };
    format!("\"{}\"", name.chars().map(c).collect::<String>())
}

// look.css, the last sheet of every page (panel.rs serve): the look's values for the tokens of settings.css (with notes.css
// and clip.css) and QuickSearch/template.html; empty when Rondell wears its own. Tokens it leaves out take their light or
// dark side by color-scheme. The selector repeats :root to win over each page's own blocks
pub fn css() -> String {
    current().map_or(String::new(), |l| css_of(&l))
}

fn css_of(l: &Look) -> String {
    let c = |[r, g, b, a]: Rgba| if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") };
    let with = |(r, g, b): Rgb, a: u8| c([r, g, b, a]);
    let solid = |x: Rgb| with(x, 255);
    let (base, pop, accent) = (solid(l.base), solid(l.popup()), l.accent());
    let tokens: Vec<(&str, String)> = vec![
        ("t1", c(l.text1)),
        ("t2", c(l.text2)),
        ("t3", c(l.text3)),
        ("note-t2", c(l.text2)),
        ("note-t3", c(l.text3)),
        ("hot", c(l.text1)),
        ("accent", solid(accent)),
        ("accent-h", solid(l.accent_step(0.12))),
        ("accent-p", solid(l.accent_step(0.24))),
        ("on-accent", solid(l.on_accent())),
        ("accent-soft", with(accent, 0x1F)),
        ("accent-text", solid(l.accent_ink())),
        ("teal-sel", with(accent, 0x2E)),
        ("teal-rim", with(accent, 0x99)),
        ("s0", c(l.card)),
        ("s1", c(l.card)),
        ("s2", c(l.card)),
        ("s3", c(l.hover)),
        ("s4", c(l.selection)),
        ("hover", c(l.hover)),
        ("sel", c(l.selection)),
        ("hair", c(l.divider)),
        ("line", c(l.border)),
        ("rim", c(l.border)),
        ("pill-edge", c(l.border)),
        ("grp-rim", c(l.divider)),
        ("insp-bg", c(l.hover)),
        ("chip", pop.clone()),
        ("pop", pop.clone()),
        ("sheet-bg", pop.clone()),
        ("bar-base", base.clone()),
        ("win-tint", base.clone()),
        ("sky-veil", base.clone()),
        ("sky-bg", base.clone()),
        ("canvas-glass", with(l.base, 0xB3)),
        ("danger", c(l.danger)),
        ("danger-ink", c(l.danger)),
        // template.html's names
        ("bg", base.clone()),
        ("ring", base),
        ("surface", c(l.hover)),
        ("surface-2", c(l.pressed)),
        ("border", c(l.border)),
        ("text", c(l.text1)),
        ("text-2", c(l.text2)),
        ("text-3", c(l.text3)),
        ("placeholder", c(l.text3)),
        ("accent-hover", solid(l.accent_step(0.12))),
        ("accent-press", solid(l.accent_step(0.24))),
        ("field", c(l.hover)),
        ("composer", with(l.popup(), 0xE6)),
    ];
    let font = css_string(&l.font);
    let scheme = if l.light { "light" } else { "dark" };
    let mut css = format!(":root:root:root {{\n  color-scheme: {scheme};\n");
    for (name, value) in tokens {
        css += &format!("  --{name}: {value};\n");
    }
    // CJK in Windows' own UI fonts, as notes.css
    css += &format!("  --font: {font}, \"Geist\", \"Segoe UI Variable Text\", \"Segoe UI\", \"Yu Gothic UI\", \"Microsoft YaHei UI\", \"Malgun Gothic\", system-ui, sans-serif;\n");
    css += &format!("  --sans: {font}, \"Geist\", system-ui, sans-serif;\n");
    // The answer page is set in rem: its text size times this one's (template.html --fs)
    css += &format!("  --look-size: {};\n}}\n", l.text);
    // The previews of Rondell's own surfaces are dark in its own look only
    css += &format!(".rpill, .gl, .lk-stage, .name-tag, .sph-cap, .mode-card > span:has(> svg.art.on-dark) {{ color-scheme: {scheme}; }}\n");
    css
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::pure::{Surface, ThemeName};

    // The looks of app.rs noblur_shots: put on for the whole process, so only a test that runs alone may call it
    pub fn wear(name: &str) -> pure::Theme {
        let l = look(match name {
            "light" => light(),
            "black" => black(),
            _ => json!({}),
        });
        let theme = l.theme();
        set(Some(Arc::new(l)));
        theme
    }

    // A look file as RustyFiles writes one, its parts replaced by `over`
    fn sample(over: Value) -> Value {
        let mut v = json!({
            "version": 1, "theme": "dark", "theme_setting": "system", "language": "en", "accent": "#DB9FE5", "font": "Segoe UI Variable Text",
            "text_percent": 100, "material": "acrylic", "glass": null, "later": {"x": 1},
            "colors": {
                "window": "#20202066", "sidebar": "#00000000", "content": "#14141473", "card": "#2C2C2C", "text": "#FFFFFFF0",
                "text_secondary": "#FFFFFFB3", "text_tertiary": "#FFFFFF75", "border": "#FFFFFF14", "divider": "#FFFFFF12", "accent": "#DB9FE5",
                "accent_text": "#000000E6", "hover": "#FFFFFF0F", "pressed": "#FFFFFF1A", "selection": "#FFFFFF16", "danger": "#FF99A4"
            }
        });
        for (k, x) in over.as_object().unwrap() {
            match (k.as_str(), x) {
                ("colors", Value::Object(cs)) => cs.iter().for_each(|(c, x)| v["colors"][c] = x.clone()),
                _ => v[k] = x.clone(),
            }
        }
        v
    }

    fn try_look(over: Value) -> Option<Look> {
        parse(sample(over).to_string().as_bytes(), |f| f.to_string())
    }

    fn look(over: Value) -> Look {
        try_look(over).unwrap()
    }

    fn light() -> Value {
        json!({"theme": "light", "material": "mica", "colors": {
            "window": "#F3F3F380", "card": "#FFFFFFB3", "text": "#000000E4", "text_secondary": "#0000009E", "text_tertiary": "#00000072", "border": "#0000000F",
            "divider": "#0000000F", "accent": "#0067C0", "accent_text": "#FFFFFF", "hover": "#00000009", "pressed": "#00000006", "selection": "#0000000F", "danger": "#C42B1C"
        }})
    }

    fn black() -> Value {
        json!({"theme": "black", "material": "solid", "colors": {"window": "#000000", "card": "#101010"}})
    }

    #[test]
    fn a_look_file_is_read() {
        let l = look(json!({}));
        assert_eq!((l.window, l.card, l.text1), ([0x20, 0x20, 0x20, 0x66], [0x2C, 0x2C, 0x2C, 255], [255, 255, 255, 0xF0]), "alpha last, none is opaque");
        assert_eq!((l.light, l.material, l.text, l.font.as_str()), (false, Material::Acrylic, 1.0, "Segoe UI Variable Text"));
        assert_eq!(look(black()).material, Material::Solid);
        assert_eq!(look(json!({"theme": "black", "material": "acrylic"})).material, Material::Solid, "black is always solid");
        assert_eq!(look(light()).base, (0xF3, 0xF3, 0xF3));
        assert_eq!(look(json!({"colors": {"window": "#FF000080"}})).base, (0x90, 0x10, 0x10), "over the dark ground");
    }

    #[test]
    fn a_broken_look_file_is_refused() {
        let text = sample(json!({})).to_string();
        for cut in [0, 1, text.len() / 2, text.len() - 1] {
            assert_eq!(parse(&text.as_bytes()[..cut], |f| f.to_string()), None, "cut at {cut}");
        }
        for bad in [
            json!({"version": 2}),
            json!({"version": "1"}),
            json!({"version": null}),
            json!({"theme": "sepia"}),
            json!({"material": "wood"}),
            json!({"colors": {"text": "white"}}),
            json!({"colors": {"text": "#FFF"}}),
            json!({"colors": {"accent": "#ÅÅÅ"}}),
            json!({"colors": {"accent": "#+1+1+1"}}),
            json!({"colors": {"card": null}}),
        ] {
            assert_eq!(try_look(bad.clone()), None, "{bad}");
        }
    }

    #[test]
    fn numbers_out_of_range_are_clamped() {
        for (percent, want) in [(json!(10), 0.87), (json!(112), 1.12), (json!(9e9), 1.25), (json!("big"), 1.0), (json!(null), 1.0)] {
            assert_eq!(look(json!({"text_percent": percent})).text, want as f32);
        }
        let l = look(json!({"material": "glass", "glass": {"frost": -5, "tint": 500, "refraction": 1e300}}));
        assert_eq!(l.material, Material::Glass { frost: 0.0, tint: 100.0, saturation: 50.0 });
    }

    #[test]
    fn only_the_stores_copy_has_a_look_file() {
        let home = Path::new(r"C:\a\rustyfiles-addons\rondell");
        let var = || Some(OsString::from(r"D:\look.json"));
        assert_eq!(file_of(Some(home), None, false), Some(r"C:\a\rustyfiles-addons\look.json".into()));
        assert_eq!(file_of(Some(home), Some("".into()), false), Some(r"C:\a\rustyfiles-addons\look.json".into()));
        assert_eq!(file_of(Some(home), var(), false), Some(r"D:\look.json".into()));
        assert_eq!(file_of(None, var(), false), None, "an installed Rondell inherits the variable from another program");
        assert_eq!(file_of(None, var(), true), Some(r"D:\look.json".into()), "a test build");
        assert_eq!(file_of(None, None, true), None);
    }

    #[test]
    fn each_material_has_its_glass() {
        let glass = |v: Value, s: Surface| look(v).theme().glass(s, 1.0);
        let pct = |p: f32| (p * 2.55).round() as u8;
        for (material, panel, pill) in [("acrylic", 70.0, 55.0), ("mica", 85.0, 80.0), ("mica_alt", 85.0, 80.0)] {
            let g = |s| glass(json!({"material": material}), s);
            assert_eq!(g(Surface::Panel).tint, [pct(panel), 0x20, 0x20, 0x20], "{material}");
            assert_eq!(g(Surface::Pill).tint, [pct(pill), 0x20, 0x20, 0x20], "{material}");
            assert_eq!(g(Surface::Panel).frost, (1.0, 0.0), "{material}: the system's blur");
        }
        let g = glass(json!({"material": "solid"}), Surface::Panel);
        assert_eq!((g.tint, g.frost.0, g.border), ([255, 0x20, 0x20, 0x20], 0.0, [pct(8.0), 255, 255, 255]), "opaque, no backdrop");
        assert_eq!(glass(black(), Surface::Pill).tint, [255, 0, 0, 0]);
        let liquid = look(json!({"material": "glass", "glass": {"frost": 52, "tint": 50, "refraction": 67, "saturation": 62, "surface": 50}})).theme();
        assert_eq!(liquid.name, ThemeName::Liquid);
        assert_eq!(["tint", "pillTint", "blur", "sat"].map(|k| (liquid.get(k) * 10.0).round()), [550.0, 500.0, 456.0, 1713.0]);
        assert_eq!(["rim", "highlight", "border", "shadow"].map(|k| liquid.get(k)), [45.0, 18.0, 5.0, 25.0], "Liquid's own edges");
        // Where Windows can't blur: Flat in the window colour
        assert_eq!(liquid.as_flat().glass(Surface::Panel, 1.0).tint, [255, 0x20, 0x20, 0x20]);
    }

    #[test]
    fn a_light_look_has_light_glass() {
        let t = look(light()).theme();
        let (panel, light) = (t.glass(Surface::Panel, 1.0), t.glass(Surface::LightPanel, 1.0));
        assert_eq!(panel, light, "one panel, whatever the chat panel's own theme");
        assert_eq!((panel.tint, panel.border), ([217, 0xF3, 0xF3, 0xF3], [15, 0, 0, 0]));
        // The note over a black desktop is never darker than 1 - NOTE_LEVEL, over a white one never lighter than NOTE_LEVEL
        for material in ["acrylic", "mica", "solid", "glass"] {
            let mut v = light_with(material);
            let g = look(v.clone()).theme().glass(Surface::Note, 1.0);
            let a = g.tint[0] as f32 / 255.0;
            assert!(a * g.tint[1] as f32 / 255.0 >= 1.0 - pure::NOTE_LEVEL - 0.004, "{material}: {g:?}");
            v = json!({"material": material});
            let g = look(v).theme().glass(Surface::Note, 1.0);
            let a = g.tint[0] as f32 / 255.0;
            let white = (1.0 - g.highlight) * (1.0 - a * (1.0 - g.tint[1] as f32 / 255.0)) + g.highlight;
            assert!(white <= pure::NOTE_LEVEL + 0.004, "{material}: {white}");
        }
    }

    fn light_with(material: &str) -> Value {
        let mut v = light();
        v["material"] = material.into();
        v
    }

    #[test]
    fn text_on_the_accent_can_be_read() {
        for accent in ["#FFFFFF", "#000000", "#FF99FF", "#29F7FF", "#0067C0", "#808080", "#7F7F00", "#FF0000"] {
            for own in ["#000000E6", "#FFFFFF", "#80808080"] {
                for mut v in [json!({"colors": {}}), light()] {
                    (v["colors"]["accent"], v["colors"]["accent_text"]) = (accent.into(), own.into());
                    let l = look(v);
                    for ground in [l.accent(), l.accent_step(0.12), l.accent_step(0.24)] {
                        assert!(contrast(l.on_accent(), ground) >= READABLE, "{accent} {own}: {:?} on {ground:?}", l.on_accent());
                    }
                    assert!(contrast(l.accent_ink(), l.base) >= READABLE, "{accent} as text");
                }
            }
        }
    }

    #[test]
    fn a_light_look_turns_the_native_inks() {
        let (dark, light) = (look(json!({})), look(light()));
        let white = |a| [255, 255, 255, a];
        assert_eq!(dark.ink("s3", white(0x14)), white(0x14));
        assert_eq!(light.ink("s3", white(0x14)), [0, 0, 0, 0x14]);
        assert_eq!((light.ink("t1", white(255)), light.ink("light_t1", white(255))), ([0, 0, 0, 0xE4], [0, 0, 0, 0xE4]));
        assert_eq!(light.ink("dial", [1, 2, 3, 0x4D]), [0, 0x67, 0xC0, 0x4D], "the accent with the token's alpha");
        assert_eq!(dark.ink("ok", [1, 2, 3, 255]), [1, 2, 3, 255]);
        assert_ne!(light.ink("ok", [1, 2, 3, 255]), [1, 2, 3, 255]);
        // Every colour of tokens.slint is painted
        let tokens = include_str!("../ui/tokens.slint");
        let all: Vec<String> = tokens.split("property <color> ").skip(1).map(|t| t.split(':').next().unwrap().replace('-', "_")).collect();
        assert_eq!(all, INKS);
    }

    #[test]
    fn a_pill_hovers_in_the_accent_or_its_models_colour() {
        let (dark, light) = (look(json!({})), look(light()));
        assert_eq!(dark.hover_color("none", "#eeeae3").as_deref(), Some("#db9fe5"));
        assert_eq!((dark.hover_color("claude", "#d97757"), dark.hover_color("openai", "#ffffff")), (None, None));
        assert_eq!((light.hover_color("claude", "#d97757"), light.hover_color("openai", "#ffffff").as_deref()), (None, Some("#0067c0")));
    }

    #[test]
    fn a_font_name_cannot_leave_its_declaration() {
        let bad = "A\"; } body { background: url(http://e) } \\ \n x";
        let css = css_of(&look(json!({"font": bad})));
        let line = css.lines().find(|l| l.trim_start().starts_with("--font:")).unwrap();
        let name = line.split('"').nth(1).unwrap();
        assert!(name.starts_with("A\\22 \\3b  \\7d  body \\7b "), "{name}");
        assert_eq!(css.matches('}').count(), 2, "{css}");
        assert!(!css.contains("url("), "{css}");
        assert_eq!(css_string("Segoe UI Variable Text"), "\"Segoe UI Variable Text\"");
        assert_eq!(css_string("游ゴシック"), "\"游ゴシック\"");
    }

    #[test]
    fn the_pages_get_the_look() {
        let sheet = css_of(&look(json!({"text_percent": 112})));
        for want in [
            "color-scheme: dark;",
            "--t1: #fffffff0;",
            "--accent: #db9fe5;",
            "--pop: #2c2c2c;",
            "--sky-bg: #202020;",
            "--danger: #ff99a4;",
            "--font: \"Segoe UI Variable Text\", \"Geist\"",
            "--look-size: 1.12;",
        ] {
            assert!(sheet.contains(want), "{want} in {sheet}");
        }
        assert!(css_of(&look(light())).contains("color-scheme: light;"));
        // No look (every other copy, or the setting off): nothing changes
        assert_eq!((css(), zoom(), accent()), (String::new(), 1.0, pure::palette::ACCENT));
        assert_eq!((t1(), t2()), (to_color(pure::palette::T1), to_color(pure::palette::T2)));
        assert_eq!(mark(to_color(WHITE)), to_color(WHITE));
    }

    // tests/rustyfiles-look.test.js puts these sheets on the pages. Changed: RONDELL_FIXTURES=1 cargo test page_tests writes them
    #[test]
    fn the_page_tests_have_todays_sheets() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rustyfiles-look.json");
        let of = |v: Value| {
            let l = look(v);
            json!({"css": css_of(&l), "look": l.page_json()})
        };
        let now = serde_json::to_string_pretty(&json!({"dark": of(json!({})), "light": of(light()), "black": of(black())})).unwrap() + "\n";
        if std::env::var_os("RONDELL_FIXTURES").is_some() {
            std::fs::write(&file, &now).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n"), now);
    }

    // Settings' previews take the theme as a settings object
    #[test]
    fn settings_gets_the_theme_it_can_draw() {
        let v = look(json!({"material": "mica"})).page_json();
        assert_eq!((&v["theme"]["name"], &v["theme"]["acrylic"]["tint"], &v["base"]), (&json!("acrylic"), &json!(85.0), &json!([32, 32, 32])));
        assert!(v["theme"]["flat"]["shadow"].is_number(), "for a PC that can't blur");
        assert_eq!(look(black()).page_json()["theme"]["name"], "flat");
    }

    #[test]
    fn a_new_file_is_followed_until_the_stop() {
        let dir = std::env::temp_dir().join(format!("rondell-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("look.json");
        assert_eq!(read(&file), None);
        std::fs::write(&file, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert_eq!(read(&file), None, "too big");
        std::fs::write(&file, sample(json!({"font": "No Such Font 9f3"})).to_string()).unwrap();
        assert_eq!(read(&file).unwrap().font, fonts::DEFAULT, "a font that isn't installed");
        let stop = Arc::new(Handle(unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.unwrap()));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = {
            let (file, stop) = (file.clone(), stop.clone());
            std::thread::spawn(move || follow(&file, &stop, |look| tx.send(look).unwrap()))
        };
        let next = || rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert!(!next().light);
        // As RustyFiles writes it: beside the file, then renamed; a broken one in between changes nothing
        for (text, renamed) in [("{".to_string(), true), (sample(light()).to_string(), true), (sample(black()).to_string(), false)] {
            let to = if renamed { dir.join("look.json.tmp") } else { file.clone() };
            std::fs::write(&to, &text).unwrap();
            if renamed {
                std::fs::rename(&to, &file).unwrap();
            }
            if text != "{" {
                assert_eq!(*next(), parse(text.as_bytes(), fonts::valid).unwrap());
            }
        }
        end(&stop);
        worker.join().unwrap();
        assert!(rx.try_recv().is_err(), "each look once");
        let _ = std::fs::remove_dir_all(dir);
    }
}
