// Keys as AutoHotkey v2 names them, the hotkeys stored in settings ("!0", "^F8", "<^>!a", "XButton1", "$~*sc029") and
// the keys step's Send strings ("^c", "{Tab 3}", "+{F10}", "{Text}…"). Parsing only: hook.rs matches the hotkeys,
// capture.rs turns a Send string into SendInput events.
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, MapVirtualKeyW, VkKeyScanExW, HKL, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC_EX, MAPVK_VSC_TO_VK_EX,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Key {
    pub vk: u16,
    pub sc: u16,           // a hotkey named by scan code ("sc029"): matched on it (0x100 = extended); 0 = by vk
    pub ext: Option<bool>, // the numpad's keys share vks with the dedicated ones: Some(false) = numpad's, Some(true) = not
}

impl Key {
    const fn vk(vk: u16) -> Self {
        Key { vk, sc: 0, ext: None }
    }
    const fn ext(vk: u16, ext: bool) -> Self {
        Key { vk, sc: 0, ext: Some(ext) }
    }
}

pub const VK_SHIFT: u16 = 0x10;
pub const VK_CONTROL: u16 = 0x11;
pub const VK_MENU: u16 = 0x12;
pub const VK_LWIN: u16 = 0x5B;
pub const VK_RWIN: u16 = 0x5C;
pub const VK_LSHIFT: u16 = 0xA0;
pub const VK_RSHIFT: u16 = 0xA1;
pub const VK_LCONTROL: u16 = 0xA2;
pub const VK_RCONTROL: u16 = 0xA3;
pub const VK_LMENU: u16 = 0xA4;
pub const VK_RMENU: u16 = 0xA5;
// The menu mask key: an unassigned vk tapped so a lone Alt / Win release opens no menu
pub const VK_MASK: u16 = 0xE8;

pub fn is_modifier(vk: u16) -> bool {
    matches!(vk, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_LSHIFT..=VK_RMENU)
}

pub fn is_mouse(vk: u16) -> bool {
    matches!(vk, 1 | 2 | 4 | 5 | 6)
}

const NAMES: &[(&str, Key)] = &[
    ("lbutton", Key::vk(0x01)),
    ("rbutton", Key::vk(0x02)),
    ("mbutton", Key::vk(0x04)),
    ("xbutton1", Key::vk(0x05)),
    ("xbutton2", Key::vk(0x06)),
    ("capslock", Key::vk(0x14)),
    ("space", Key::vk(0x20)),
    ("tab", Key::vk(0x09)),
    ("enter", Key::ext(0x0D, false)),
    ("return", Key::ext(0x0D, false)),
    ("escape", Key::vk(0x1B)),
    ("esc", Key::vk(0x1B)),
    ("backspace", Key::vk(0x08)),
    ("bs", Key::vk(0x08)),
    ("scrolllock", Key::vk(0x91)),
    ("delete", Key::ext(0x2E, true)),
    ("del", Key::ext(0x2E, true)),
    ("insert", Key::ext(0x2D, true)),
    ("ins", Key::ext(0x2D, true)),
    ("home", Key::ext(0x24, true)),
    ("end", Key::ext(0x23, true)),
    ("pgup", Key::ext(0x21, true)),
    ("pgdn", Key::ext(0x22, true)),
    ("up", Key::ext(0x26, true)),
    ("down", Key::ext(0x28, true)),
    ("left", Key::ext(0x25, true)),
    ("right", Key::ext(0x27, true)),
    ("numpaddot", Key::vk(0x6E)),
    ("numpadins", Key::ext(0x2D, false)),
    ("numpadend", Key::ext(0x23, false)),
    ("numpaddown", Key::ext(0x28, false)),
    ("numpadpgdn", Key::ext(0x22, false)),
    ("numpadleft", Key::ext(0x25, false)),
    ("numpadclear", Key::ext(0x0C, false)),
    ("numpadright", Key::ext(0x27, false)),
    ("numpadhome", Key::ext(0x24, false)),
    ("numpadup", Key::ext(0x26, false)),
    ("numpadpgup", Key::ext(0x21, false)),
    ("numpaddel", Key::ext(0x2E, false)),
    ("numlock", Key::vk(0x90)),
    ("numpaddiv", Key::vk(0x6F)),
    ("numpadmult", Key::vk(0x6A)),
    ("numpadadd", Key::vk(0x6B)),
    ("numpadsub", Key::vk(0x6D)),
    ("numpadenter", Key::ext(0x0D, true)),
    ("lwin", Key::vk(VK_LWIN)),
    ("rwin", Key::vk(VK_RWIN)),
    ("control", Key::vk(VK_CONTROL)),
    ("ctrl", Key::vk(VK_CONTROL)),
    ("alt", Key::vk(VK_MENU)),
    ("shift", Key::vk(VK_SHIFT)),
    ("lcontrol", Key::vk(VK_LCONTROL)),
    ("lctrl", Key::vk(VK_LCONTROL)),
    ("rcontrol", Key::vk(VK_RCONTROL)),
    ("rctrl", Key::vk(VK_RCONTROL)),
    ("lshift", Key::vk(VK_LSHIFT)),
    ("rshift", Key::vk(VK_RSHIFT)),
    ("lalt", Key::vk(VK_LMENU)),
    ("ralt", Key::vk(VK_RMENU)),
    ("browser_back", Key::vk(0xA6)),
    ("browser_forward", Key::vk(0xA7)),
    ("browser_refresh", Key::vk(0xA8)),
    ("browser_stop", Key::vk(0xA9)),
    ("browser_search", Key::vk(0xAA)),
    ("browser_favorites", Key::vk(0xAB)),
    ("browser_home", Key::vk(0xAC)),
    ("volume_mute", Key::vk(0xAD)),
    ("volume_down", Key::vk(0xAE)),
    ("volume_up", Key::vk(0xAF)),
    ("media_next", Key::vk(0xB0)),
    ("media_prev", Key::vk(0xB1)),
    ("media_stop", Key::vk(0xB2)),
    ("media_play_pause", Key::vk(0xB3)),
    ("launch_mail", Key::vk(0xB4)),
    ("launch_media", Key::vk(0xB5)),
    ("launch_app1", Key::vk(0xB6)),
    ("launch_app2", Key::vk(0xB7)),
    ("appskey", Key::vk(0x5D)),
    ("printscreen", Key::vk(0x2C)),
    ("ctrlbreak", Key::vk(0x03)),
    ("pause", Key::vk(0x13)),
    ("help", Key::vk(0x2F)),
    ("sleep", Key::vk(0x5F)),
];

// The vk a character's key has on the current keyboard layout, and the shift state it needs (bit 1 Shift, 2 Ctrl, 4 Alt)
pub fn char_vk(c: char) -> Option<(u16, u8)> {
    // A test's current layout is the table's US one, whatever this PC's is
    #[cfg(test)]
    if (' '..='~').contains(&c) {
        return char_vk_on(c, tests::layout("00000409"));
    }
    char_vk_on(c, unsafe { GetKeyboardLayout(0) })
}

// The same on layout `hkl`
pub fn char_vk_on(c: char, hkl: HKL) -> Option<(u16, u8)> {
    let mut units = [0u16; 2];
    if c.encode_utf16(&mut units).len() != 1 {
        return None;
    }
    let r = key_scan(units[0], hkl) as u16;
    (r != 0xFFFF).then_some((r & 0xFF, (r >> 8) as u8))
}

// Layout `hkl`'s key for a UTF-16 unit (-1: none). A test's layout answers from the committed table: loading a real one
// is session-wide.
fn key_scan(unit: u16, hkl: HKL) -> i16 {
    #[cfg(test)]
    if let Some(layout) = tests::Layout::of(hkl) {
        return layout.key_scan(unit);
    }
    unsafe { VkKeyScanExW(unit, hkl) }
}

// A vk's scan code on layout `hkl`, with its extended prefix
pub fn scan_on(vk: u16, hkl: HKL) -> u32 {
    #[cfg(test)]
    if let Some(layout) = tests::Layout::of(hkl) {
        return layout.scan(vk);
    }
    unsafe { MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC_EX, Some(hkl)) }
}

// What an ASCII letter or digit pressed as a key sends: its own vk (VK_A-Z, VK_0-9 are their ASCII) and the modifiers
// asked for, whatever the layout types there: apps read shortcuts by vk, and the layout's key can be another shortcut
// (Thai's 1 is Numpad 1, Blender's Front view). A capital asks for Shift. None for any other character.
pub fn step_key(c: char, mods: Mods) -> Option<(u16, Mods)> {
    if !c.is_ascii_alphanumeric() {
        return None;
    }
    let mut asked = mods;
    if c.is_ascii_uppercase() && asked.shift == Side::No {
        asked.shift = Side::Any;
    }
    Some((c.to_ascii_uppercase() as u16, asked))
}

// What the key at a scan code types on this thread's layout, as its key cap shows it (a dead key's accent, uppercase):
// the label of a symbol key the recorder named by scan code (pure::SYMBOL_KEYS), its US symbol where the layout types
// nothing there (sc029 on a Japanese keyboard); None: another key that types nothing
pub fn sc_label(sc: u16) -> Option<String> {
    let vk = unsafe { MapVirtualKeyW(sc as u32, MAPVK_VSC_TO_VK_EX) };
    // (a dead key's has the top bit set)
    let typed = char::from_u32(unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) } & 0xFFFF).filter(|c| !c.is_control() && !c.is_whitespace());
    cap_label(sc, typed)
}

fn cap_label(sc: u16, typed: Option<char>) -> Option<String> {
    let c = typed.or_else(|| crate::pure::SYMBOL_KEYS.iter().find(|k| k.0 == sc).map(|k| k.2))?;
    let mut up = c.to_uppercase();
    Some(
        match (up.next(), up.next()) {
            (Some(u), None) => u,
            _ => c, // ß stays ß, not SS
        }
        .to_string(),
    )
}

// A key by its AutoHotkey name (any case): a name from the list, Numpad0-9, F1-F24, vkNN / scNNN / vkNNscNNN, or one character
pub fn key_named(name: &str) -> Option<Key> {
    let lower = name.to_ascii_lowercase();
    if let Some((_, k)) = NAMES.iter().find(|(n, _)| *n == lower) {
        return Some(*k);
    }
    if let Some(n) = lower.strip_prefix("numpad").and_then(|d| d.parse::<u16>().ok()).filter(|n| *n <= 9 && lower.len() == 7) {
        return Some(Key::vk(0x60 + n));
    }
    if let Some(n) = lower.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()).filter(|n| (1..=24).contains(n) && !lower[1..].starts_with('0')) {
        return Some(Key::vk(0x6F + n));
    }
    if let Some(k) = vk_sc(&lower) {
        return Some(k);
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => char_vk(c).map(|(vk, _)| Key::vk(vk)),
        _ => None,
    }
}

// "vk41", "sc01E", "vk41sc01E" (hex)
fn vk_sc(lower: &str) -> Option<Key> {
    let hex = |s: &str| (!s.is_empty() && s.len() <= 4).then(|| u16::from_str_radix(s, 16).ok()).flatten();
    if let Some(rest) = lower.strip_prefix("vk") {
        let (v, sc) = match rest.find("sc") {
            Some(i) => (&rest[..i], hex(&rest[i + 2..])?),
            None => (rest, 0),
        };
        let vk = hex(v).filter(|v| *v > 0 && *v < 0x100)?;
        return Some(Key { vk, sc, ext: None });
    }
    let sc = hex(lower.strip_prefix("sc")?).filter(|s| *s > 0 && *s < 0x200)?;
    Some(Key { vk: 0, sc, ext: None })
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub enum Side {
    #[default]
    No,
    Any,
    Left,
    Right,
}

// Which modifiers a hotkey (or a Send key) asks for
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub struct Mods {
    pub ctrl: Side,
    pub alt: Side,
    pub shift: Side,
    pub win: Side,
}

impl Mods {
    pub fn is_empty(&self) -> bool {
        *self == Mods::default()
    }

    fn slot(&mut self, c: char) -> Option<&mut Side> {
        Some(match c {
            '^' => &mut self.ctrl,
            '!' => &mut self.alt,
            '+' => &mut self.shift,
            '#' => &mut self.win,
            _ => return None,
        })
    }

    // (side, left vk, right vk) for each modifier
    pub fn each(&self) -> [(Side, u16, u16); 4] {
        [(self.ctrl, VK_LCONTROL, VK_RCONTROL), (self.alt, VK_LMENU, VK_RMENU), (self.shift, VK_LSHIFT, VK_RSHIFT), (self.win, VK_LWIN, VK_RWIN)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Trigger {
    Key(Key),
    Wheel(Wheel),
    // A pen's buttons, hovering or touching (raw input: pure::pen_state), held as pure::PEN_BUTTON / PEN_BUTTON2 /
    // PEN_ERASER; a touch press-and-hold, a right button the hook sees marked as a finger's (pure::pointer_source), held
    // as pure::TOUCH_HOLD. No RegisterHotKey or Send names them
    PenButton,
    PenButton2,
    PenEraser,
    TouchHold,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Wheel {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hotkey {
    pub trigger: Trigger,
    pub mods: Mods,
    pub pass: bool,     // "~": the key still reaches the app
    pub wildcard: bool, // "*": fires with other modifiers held too
}

impl Hotkey {
    // Two hotkeys are the same when they are the same key with the same modifiers, however they're written
    pub fn same(&self, other: &Hotkey) -> bool {
        self.trigger == other.trigger && self.mods == other.mods
    }
}

// An AutoHotkey v2 hotkey as stored in settings. Err for what can't be held like a trigger: custom combos ("a & b"), key-up
// hotkeys ("F8 up"), unknown keys.
pub fn parse_hotkey(hk: &str) -> Result<Hotkey, ()> {
    let lower = hk.to_ascii_lowercase();
    if hk.contains('&') || lower.ends_with(" up") || lower.ends_with("\tup") {
        return Err(());
    }
    let mut rest = hk;
    let (mut pass, mut wildcard) = (false, false);
    while let Some(c) = rest.chars().next().filter(|c| "$~*".contains(*c)) {
        pass |= c == '~';
        wildcard |= c == '*';
        rest = &rest[1..];
    }
    let mut mods = Mods::default();
    loop {
        let mut chars = rest.chars();
        let (side, sym) = match chars.next() {
            Some('<') => (Side::Left, chars.next()),
            Some('>') => (Side::Right, chars.next()),
            first => (Side::Any, first),
        };
        let used = if side == Side::Any { 1 } else { 2 };
        // A modifier symbol is the key itself when nothing follows it ("^+" = Ctrl and the + key)
        match sym {
            Some(c) if "^!+#".contains(c) && rest.len() > used => {
                let slot = mods.slot(c).ok_or(())?;
                *slot = if *slot == Side::No || *slot == side { side } else { Side::Any };
                rest = &rest[used..];
            }
            _ => break,
        }
    }
    let trigger = match rest.to_ascii_lowercase().as_str() {
        "wheelup" => Trigger::Wheel(Wheel::Up),
        "wheeldown" => Trigger::Wheel(Wheel::Down),
        "wheelleft" => Trigger::Wheel(Wheel::Left),
        "wheelright" => Trigger::Wheel(Wheel::Right),
        "penbutton" => Trigger::PenButton,
        "penbutton2" => Trigger::PenButton2,
        "peneraser" => Trigger::PenEraser,
        "touchhold" => Trigger::TouchHold,
        "" => return Err(()),
        // (vk0E / vk0F are the hook's pen button and touch hold)
        _ => Trigger::Key(key_named(rest).filter(|k| !crate::pure::pointer_key(k.vk)).ok_or(())?),
    };
    Ok(Hotkey { trigger, mods, pass, wildcard })
}

// One thing a Send string does
#[derive(Clone, PartialEq, Debug)]
pub enum SendItem {
    // A key (count times, or only down / only up), with ^!+# held around it
    Key { key: Key, mods: Mods, count: u32, down: bool, up: bool },
    // A keys step's letter or digit (step_key), with its scan code on the layout it goes to
    StepKey { vk: u16, scan: u16, mods: Mods, count: u32, down: bool, up: bool },
    // A character typed with the layout's key for it (Shift etc. as the layout needs), or as Unicode when it has none
    Char { c: char, mods: Mods, count: u32 },
    // A character typed as Unicode whatever the layout ({Text}, {U+XXXX})
    Unicode(char),
    // {Click …}: button 0 left, 1 right, 2 middle, 3 X1, 4 X2; at (x, y) in the active window's client area, or
    // relative to the cursor (rel), or where the cursor is
    Click { button: u8, at: Option<(i32, i32)>, rel: bool, count: u32, down: bool, up: bool },
    Wheel { dir: Wheel, count: u32, mods: Mods },
    // {ASC nnn}: Alt + the digits on the numpad (a leading 0 picks the ANSI code page)
    Asc(String),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct SendSpec {
    pub blind: bool, // {Blind}: the modifiers the user holds stay down
    pub items: Vec<SendItem>,
}

// An AutoHotkey v2 Send string. Unknown {names} are typed as they are written.
pub fn parse_send(s: &str) -> SendSpec {
    parse(s, None, false)
}

// A Send string of keys for a window on layout `hkl`: a letter or digit with a modifier or alone is a key (step_key).
// Symbols, words, {Raw}, {Text} and unknown {names} stay as parse_send makes them, for capture to type on `hkl`.
pub fn parse_keys(s: &str, hkl: HKL) -> SendSpec {
    parse(s, Some(hkl), true)
}

// Record and replay's recorded typing: as parse_keys, but a bare character was typed, so it's text even alone
pub fn parse_typing(s: &str, hkl: HKL) -> SendSpec {
    parse(s, Some(hkl), false)
}

fn parse(s: &str, layout: Option<HKL>, alone_is_key: bool) -> SendSpec {
    let mut spec = SendSpec::default();
    let mut mods = Mods::default();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut first = true;
    while i < chars.len() {
        let c = chars[i];
        let at_start = std::mem::replace(&mut first, false);
        if let Some(slot) = mods.slot(c) {
            // A trailing symbol is typed
            if i + 1 < chars.len() {
                *slot = Side::Any;
                i += 1;
                continue;
            }
        }
        if c == '{' {
            if let Some((name, arg, end)) = brace(&chars, i) {
                i = end;
                let lname = name.to_ascii_lowercase();
                match lname.as_str() {
                    "blind" if at_start && arg.is_empty() => {
                        spec.blind = true;
                        first = true;
                        continue;
                    }
                    "raw" | "text" if arg.is_empty() => {
                        let text: String = chars[i..].iter().collect();
                        typed(&mut spec.items, &text, lname == "text");
                        return spec;
                    }
                    _ => {}
                }
                if let Some(item) = brace_item(&name, &arg, std::mem::take(&mut mods), layout) {
                    spec.items.push(item);
                } else {
                    let literal = format!("{{{name}{}{arg}}}", if arg.is_empty() { "" } else { " " });
                    typed(&mut spec.items, &literal, false);
                }
                continue;
            }
        }
        // \r\n is one Enter
        if c == '\r' && chars.get(i + 1) == Some(&'\n') {
            i += 1;
            continue;
        }
        let asked = std::mem::take(&mut mods);
        let key = layout.filter(|_| !asked.is_empty() || (alone_is_key && !in_text(&chars, i))).and_then(|hkl| step_item(c, asked, 1, true, true, hkl));
        spec.items.push(key.unwrap_or_else(|| char_item(c, asked)));
        i += 1;
    }
    spec
}

// A Send string as the keys step's card shows it (settings/controls.js parseCombos + comboLabelParts + keyLabel):
// "^v{Tab}" → "Ctrl + V, Tab"
pub fn send_label(s: &str) -> String {
    const MODS: [(char, &str); 4] = [('^', "Ctrl"), ('!', "Alt"), ('+', "Shift"), ('#', "Win")];
    let chars: Vec<char> = s.chars().collect();
    let mut combos = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let mut end = i;
        while end < chars.len() && MODS.iter().any(|(c, _)| *c == chars[end]) {
            end += 1;
        }
        // a trailing modifier symbol is the key
        let at = if end == chars.len() { end - 1 } else { end };
        let close = (chars[at] == '{').then(|| chars[at + 1..].iter().position(|c| *c == '}')).flatten().filter(|&n| n > 0);
        let (key, next): (String, usize) = match close {
            Some(n) => (chars[at + 1..at + 1 + n].iter().collect(), at + n + 2),
            None => (chars[at].to_string(), at + 1),
        };
        let mut parts: Vec<String> = MODS.iter().filter(|(c, _)| chars[i..at].contains(c)).map(|(_, n)| n.to_string()).collect();
        // a symbol key by its scan code: what it types here (keyLabel's keyLabels)
        let symbol = vk_sc(&key.to_ascii_lowercase()).filter(|k| k.vk == 0).and_then(|k| sc_label(k.sc));
        parts.push(symbol.unwrap_or_else(|| match key.as_str() {
            k if k.len() == 7 && k.starts_with("Numpad") && k.ends_with(|c: char| c.is_ascii_digit()) => format!("Numpad {}", &k[6..]),
            "NumpadAdd" => "Numpad +".into(),
            "NumpadSub" => "Numpad −".into(),
            "NumpadMult" => "Numpad ×".into(),
            "NumpadDiv" => "Numpad ÷".into(),
            "NumpadDot" => "Numpad .".into(),
            "NumpadEnter" => "Numpad Enter".into(),
            "PgUp" => "Page Up".into(),
            "PgDn" => "Page Down".into(),
            "XButton1" => "Mouse back".into(),
            "XButton2" => "Mouse forward".into(),
            k if k.chars().count() == 1 => k.to_uppercase(),
            k => k.to_string(),
        }));
        combos.push(parts.join(" + "));
        i = next;
    }
    combos.join(", ")
}

// "{name arg}" starting at chars[i] == '{': (name, arg, index after '}'); "{}}" and "{{}" name the braces
fn brace(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let start = i + 1;
    let first = *chars.get(start)?;
    let from = if first == '}' { start + 1 } else { start };
    let close = from + chars[from..].iter().position(|c| *c == '}')?;
    let inner: String = chars[start..close].iter().collect();
    let inner = inner.trim_start();
    let (name, arg) = match inner.char_indices().skip(1).find(|(_, c)| *c == ' ' || *c == '\t') {
        Some((n, _)) => (inner[..n].to_string(), inner[n..].trim().to_string()),
        None => (inner.trim_end().to_string(), String::new()),
    };
    (!name.is_empty()).then_some((name, arg, close + 1))
}

// A bare character is a key only alone: each side is the string's end or a combo ("a", "^ca", "a^c"). Beside a {…}, a space
// or another typed character it's text ("a{Enter}", "a b", "hello"); a last ^ ! + # is typed too, not a combo ("C#").
fn in_text(chars: &[char], i: usize) -> bool {
    let is_mod = |c: char| "^!+#".contains(c);
    let combo_after = i + 2 < chars.len() && is_mod(chars[i + 1]);
    let combo_before = i > 1 && chars[i - 1] != '}' && is_mod(chars[i - 2]);
    !((i + 1 == chars.len() || combo_after) && (i == 0 || combo_before))
}

// Apps reading scan codes (Chromium's KeyboardEvent.code) need the one of `hkl`: VK_A is another key on AZERTY. {A down}
// holds the key alone, as key_named's does.
fn step_item(c: char, mods: Mods, count: u32, down: bool, up: bool, hkl: HKL) -> Option<SendItem> {
    let (vk, with) = step_key(c, mods)?;
    Some(key_on(vk, if down && up { with } else { mods }, count, down, up, hkl))
}

fn key_on(vk: u16, mods: Mods, count: u32, down: bool, up: bool, hkl: HKL) -> SendItem {
    let scan = scan_on(vk, hkl) as u16 & 0xFF;
    SendItem::StepKey { vk, scan, mods, count, down, up }
}

fn brace_item(name: &str, arg: &str, mods: Mods, layout: Option<HKL>) -> Option<SendItem> {
    let lname = name.to_ascii_lowercase();
    if let Some(hex) = lname.strip_prefix("u+") {
        let c = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)?;
        return arg.is_empty().then_some(SendItem::Unicode(c));
    }
    match lname.as_str() {
        "click" => return Some(click(arg)),
        "asc" => return (!arg.is_empty() && arg.len() <= 5 && arg.bytes().all(|b| b.is_ascii_digit())).then(|| SendItem::Asc(arg.to_string())),
        _ => {}
    }
    let (count, down, up) = match arg.to_ascii_lowercase().as_str() {
        "" => (1, true, true),
        "down" | "downr" | "downtemp" => (1, true, false),
        "up" => (1, false, true),
        n => (n.parse::<u32>().ok()?, true, true),
    };
    match lname.as_str() {
        "wheelup" | "wheeldown" | "wheelleft" | "wheelright" => {
            let dir = match lname.as_str() {
                "wheelup" => Wheel::Up,
                "wheeldown" => Wheel::Down,
                "wheelleft" => Wheel::Left,
                _ => Wheel::Right,
            };
            return Some(SendItem::Wheel { dir, count, mods });
        }
        _ => {}
    }
    let mut cs = name.chars();
    if let (Some(c), None) = (cs.next(), cs.next()) {
        if let Some(item) = layout.and_then(|hkl| step_item(c, mods, count, down, up, hkl)) {
            return Some(item);
        }
        if down && up {
            return Some(SendItem::Char { c, mods, count });
        }
        // {; down}: the key alone, as key_named's, but the one on the layout it goes to
        if let Some(hkl) = layout {
            let (vk, _) = char_vk_on(c, hkl)?;
            return Some(key_on(vk, mods, count, down, up, hkl));
        }
    }
    let key = key_named(name)?;
    if key.vk == 0 && key.sc == 0 {
        return None;
    }
    if is_mouse(key.vk) {
        let button = match key.vk {
            1 => 0,
            2 => 1,
            4 => 2,
            5 => 3,
            _ => 4,
        };
        return Some(SendItem::Click { button, at: None, rel: false, count, down, up });
    }
    Some(SendItem::Key { key, mods, count, down, up })
}

// {Click [x y] [Left|Right|Middle|X1|X2] [count] [Down|Up] [Rel]}
fn click(arg: &str) -> SendItem {
    let (mut button, mut nums, mut down, mut up, mut rel) = (0u8, Vec::new(), true, true, false);
    for w in arg.split([' ', ',', '\t']).filter(|w| !w.is_empty()) {
        match w.to_ascii_lowercase().as_str() {
            "left" | "l" => button = 0,
            "right" | "r" => button = 1,
            "middle" | "m" => button = 2,
            "x1" => button = 3,
            "x2" => button = 4,
            "down" | "d" => (down, up) = (true, false),
            "up" | "u" => (down, up) = (false, true),
            "rel" | "relative" => rel = true,
            n => {
                if let Ok(n) = n.parse::<i32>() {
                    nums.push(n);
                }
            }
        }
    }
    let (at, count) = match nums[..] {
        [x, y, n, ..] => (Some((x, y)), n.max(0) as u32),
        [x, y] => (Some((x, y)), 1),
        [n] => (None, n.max(0) as u32),
        _ => (None, 1),
    };
    SendItem::Click { button, at, rel, count, down, up }
}

fn char_item(c: char, mods: Mods) -> SendItem {
    match c {
        '\n' | '\r' => SendItem::Key { key: Key::ext(0x0D, false), mods, count: 1, down: true, up: true },
        '\t' => SendItem::Key { key: Key::vk(0x09), mods, count: 1, down: true, up: true },
        _ => SendItem::Char { c, mods, count: 1 },
    }
}

// {Raw} (keys for the characters) and {Text} (Unicode) modes: everything after is literal; line breaks, tab and
// backspace are their keys
fn typed(items: &mut Vec<SendItem>, text: &str, unicode: bool) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' && chars.peek() == Some(&'\n') {
            continue;
        }
        items.push(match c {
            '\u{8}' => SendItem::Key { key: Key::vk(0x08), mods: Mods::default(), count: 1, down: true, up: true },
            '\n' | '\r' | '\t' => char_item(c, Mods::default()),
            _ if unicode => SendItem::Unicode(c),
            _ => SendItem::Char { c, mods: Mods::default(), count: 1 },
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::{collections::HashMap, sync::OnceLock};
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
            System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
            UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, LoadKeyboardLayoutW, UnloadKeyboardLayout, KLF_NOTELLSHELL},
        },
    };

    fn hk(s: &str) -> Hotkey {
        parse_hotkey(s).unwrap_or_else(|_| panic!("{s} should parse"))
    }

    #[test]
    fn hotkeys() {
        let h = hk("!0");
        assert_eq!(h.trigger, Trigger::Key(Key::vk(0x30)));
        assert_eq!(h.mods, Mods { alt: Side::Any, ..Default::default() });
        assert!(!h.pass && !h.wildcard);
        assert_eq!(hk("!Numpad0").trigger, Trigger::Key(Key::vk(0x60)));
        assert_eq!(hk("^F8").trigger, Trigger::Key(Key::vk(0x77)));
        assert_eq!(hk("^F8").mods.ctrl, Side::Any);
        assert_eq!(hk("F24").trigger, Trigger::Key(Key::vk(0x87)));
        assert!(parse_hotkey("F25").is_err() && parse_hotkey("F0").is_err() && parse_hotkey("F01").is_err());
        assert_eq!(hk("XButton1").trigger, Trigger::Key(Key::vk(5)));
        assert_eq!(hk("$~*XButton2"), Hotkey { trigger: Trigger::Key(Key::vk(6)), mods: Mods::default(), pass: true, wildcard: true });
        let altgr = hk("<^>!a");
        assert_eq!((altgr.mods.ctrl, altgr.mods.alt), (Side::Left, Side::Right));
        assert_eq!(hk("#+s").mods, Mods { win: Side::Any, shift: Side::Any, ..Default::default() });
        assert_eq!(hk("NumpadEnter").trigger, Trigger::Key(Key::ext(0x0D, true)));
        assert_eq!(hk("NumpadIns").trigger, Trigger::Key(Key::ext(0x2D, false)));
        assert_eq!(hk("Media_Play_Pause").trigger, Trigger::Key(Key::vk(0xB3)));
        assert_eq!(hk("vk41").trigger, Trigger::Key(Key::vk(0x41)));
        assert_eq!(hk("sc029").trigger, Trigger::Key(Key { vk: 0, sc: 0x29, ext: None }));
        assert_eq!(hk("vk41sc01E").trigger, Trigger::Key(Key { vk: 0x41, sc: 0x1E, ext: None }));
        assert_eq!(hk("^WheelUp").trigger, Trigger::Wheel(Wheel::Up));
        // a modifier symbol with nothing after it is the key
        assert_eq!(hk("^+").mods, Mods { ctrl: Side::Any, ..Default::default() });
        // a pen's barrel button and a touch hold, with modifiers too; Send never types them
        assert_eq!(hk("PenButton").trigger, Trigger::PenButton);
        assert_eq!((hk("^PenButton2").trigger, hk("~peneraser").trigger), (Trigger::PenButton2, Trigger::PenEraser));
        assert!(key_named("PenButton2").is_none() && key_named("PenEraser").is_none() && parse_hotkey("vk0A").is_err() && parse_hotkey("vk0B").is_err());
        assert_eq!(
            hk("~^touchhold"),
            Hotkey { trigger: Trigger::TouchHold, mods: Mods { ctrl: Side::Any, ..Default::default() }, pass: true, wildcard: false }
        );
        assert!(key_named("PenButton").is_none() && key_named("TouchHold").is_none());
    }

    #[test]
    fn bad_hotkeys() {
        for bad in ["a & b", "F8 up", "", "$", "^Nope", "vk", "sc", "vk100", "vk0E", "^vk0f", "vk0Esc01E", "vk0Fsc000"] {
            assert!(parse_hotkey(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn same_hotkey_however_written() {
        // The key and its modifiers decide, not the text
        assert!(hk("!o").same(&hk("!O")));
        assert!(hk("$!0").same(&hk("~!0")));
        assert!(hk("^!x").same(&hk("!^x")));
        assert!(!hk("!0").same(&hk("<!0")));
        assert!(!hk("!0").same(&hk("!Numpad0")));
        assert!(hk("^Esc").same(&hk("^Escape")));
        assert!(hk("+PenButton").same(&hk("$+penbutton")) && !hk("PenButton").same(&hk("+PenButton")));
        assert!(!hk("PenButton").same(&hk("TouchHold")) && !hk("PenButton").same(&hk("RButton")) && !hk("PenButton").same(&hk("PenButton2")));
    }

    fn key(vk: u16) -> Key {
        Key::vk(vk)
    }

    #[test]
    fn send_strings() {
        let ctrl = Mods { ctrl: Side::Any, ..Default::default() };
        let shift = Mods { shift: Side::Any, ..Default::default() };
        assert_eq!(parse_send("^c").items, vec![SendItem::Char { c: 'c', mods: ctrl, count: 1 }]);
        assert_eq!(parse_send("^{Insert}").items, vec![SendItem::Key { key: Key::ext(0x2D, true), mods: ctrl, count: 1, down: true, up: true }]);
        assert_eq!(parse_send("{Tab 3}").items, vec![SendItem::Key { key: key(9), mods: Mods::default(), count: 3, down: true, up: true }]);
        assert_eq!(parse_send("+{F10}").items, vec![SendItem::Key { key: key(0x79), mods: shift, count: 1, down: true, up: true }]);
        assert_eq!(
            parse_send("{Ctrl down}x{Ctrl up}").items,
            vec![
                SendItem::Key { key: key(VK_CONTROL), mods: Mods::default(), count: 1, down: true, up: false },
                SendItem::Char { c: 'x', mods: Mods::default(), count: 1 },
                SendItem::Key { key: key(VK_CONTROL), mods: Mods::default(), count: 1, down: false, up: true },
            ]
        );
        assert_eq!(
            parse_send("{{}{}}").items,
            vec![SendItem::Char { c: '{', mods: Mods::default(), count: 1 }, SendItem::Char { c: '}', mods: Mods::default(), count: 1 }]
        );
        assert_eq!(parse_send("{} 2}").items, vec![SendItem::Char { c: '}', mods: Mods::default(), count: 2 }]);
        assert_eq!(parse_send("{U+20AC}").items, vec![SendItem::Unicode('€')]);
        assert_eq!(parse_send("{!}").items, vec![SendItem::Char { c: '!', mods: Mods::default(), count: 1 }]);
        let blind = parse_send("{Blind}^v");
        assert!(blind.blind && blind.items == vec![SendItem::Char { c: 'v', mods: ctrl, count: 1 }]);
        assert!(!parse_send("a{Blind}").blind);
    }

    // As the keys step's card shows them (controls.js comboLabelParts)
    #[test]
    fn send_labels() {
        assert_eq!(send_label("^v"), "Ctrl + V");
        assert_eq!(send_label("+^{Tab}a"), "Ctrl + Shift + Tab, A");
        assert_eq!(send_label("#!{Numpad5}{NumpadAdd}{PgDn}"), "Alt + Win + Numpad 5, Numpad +, Page Down");
        assert_eq!(send_label("{Tab 3}{F10}"), "Tab 3, F10");
        assert_eq!(send_label("^{XButton1}{XButton2}"), "Ctrl + Mouse back, Mouse forward");
        assert_eq!(send_label("^+"), "Ctrl + +", "a trailing modifier symbol is the key");
        assert_eq!(send_label("{}}{a"), "{, }, }, {, A");
        assert_eq!(send_label(""), "");
    }

    // The recorder's symbol keys (pure::SYMBOL_KEYS) are keys by scan code whatever the layout: as a hotkey, sent, labelled
    #[test]
    fn symbol_keys_by_scan_code() {
        let alt = Mods { alt: Side::Any, ..Default::default() };
        for (sc, name, _, _) in crate::pure::SYMBOL_KEYS {
            let key = Key { vk: 0, sc, ext: None };
            assert_eq!(key_named(name), Some(key), "{name}");
            assert_eq!(hk(&format!("!{name}")), Hotkey { trigger: Trigger::Key(key), mods: alt, pass: false, wildcard: false });
            assert_eq!(parse_send(&format!("!{{{name}}}")).items, vec![SendItem::Key { key, mods: alt, count: 1, down: true, up: true }]);
            // what it types on this PC's layout or its US symbol, whatever the layout: never the name
            let label = send_label(&format!("!{{{name}}}"));
            assert!(label.starts_with("Alt + ") && label.chars().count() == "Alt + X".len(), "{name}: {label}");
        }
        // a layout typing nothing there (sc029 on a Japanese keyboard): a symbol key shows its US symbol, another nothing
        assert_eq!((cap_label(0x29, None), cap_label(0x56, None), cap_label(0x1E, None)), (Some("`".into()), Some("\\".into()), None));
        assert_eq!(
            (cap_label(0x27, Some('ö')), cap_label(0x0C, Some('ß')), cap_label(0x0D, Some('´'))),
            (Some("Ö".into()), Some("ß".into()), Some("´".into()))
        );
        assert_eq!(send_label("^{sc1FF}"), "Ctrl + sc1FF");
    }

    #[test]
    fn raw_and_text() {
        let s = parse_send("^a{Text}^{x}\r\nok");
        assert_eq!(s.items[0], SendItem::Char { c: 'a', mods: Mods { ctrl: Side::Any, ..Default::default() }, count: 1 });
        assert_eq!(&s.items[1..4], &[SendItem::Unicode('^'), SendItem::Unicode('{'), SendItem::Unicode('x')]);
        assert_eq!(s.items[5], SendItem::Key { key: Key::ext(0x0D, false), mods: Mods::default(), count: 1, down: true, up: true });
        assert_eq!(s.items.len(), 8);
        let r = parse_send("{Raw}+a");
        assert_eq!(r.items, vec![SendItem::Char { c: '+', mods: Mods::default(), count: 1 }, SendItem::Char { c: 'a', mods: Mods::default(), count: 1 }]);
        // a line break is one Enter, a trailing modifier symbol is typed
        assert_eq!(parse_send("a\r\nb").items.len(), 3);
        assert_eq!(parse_send("50%+").items.last(), Some(&SendItem::Char { c: '+', mods: Mods::default(), count: 1 }));
    }

    #[test]
    fn click_and_unknown() {
        assert_eq!(parse_send("{Click}").items, vec![SendItem::Click { button: 0, at: None, rel: false, count: 1, down: true, up: true }]);
        assert_eq!(
            parse_send("{Click 10 20 Right}").items,
            vec![SendItem::Click { button: 1, at: Some((10, 20)), rel: false, count: 1, down: true, up: true }]
        );
        assert_eq!(parse_send("{RButton}").items, vec![SendItem::Click { button: 1, at: None, rel: false, count: 1, down: true, up: true }]);
        assert_eq!(parse_send("{WheelDown 2}").items, vec![SendItem::Wheel { dir: Wheel::Down, count: 2, mods: Mods::default() }]);
        assert_eq!(parse_send("{ASC 0233}").items, vec![SendItem::Asc("0233".into())]);
        // unknown names are typed as written
        let unknown = parse_send("{Nope}");
        assert_eq!(unknown.items.len(), 6);
        assert_eq!(unknown.items[0], SendItem::Char { c: '{', mods: Mods::default(), count: 1 });
    }

    // What Windows answers on each layout, from tests/fixtures/keyboard-layouts.json. Loading a real layout is session-wide,
    // so no ordinary test run does: regenerate_layout_table writes the file by hand.
    pub(super) struct Layout {
        id: String,
        lang: usize,
        key_scan: HashMap<u16, i16>,
        scan: HashMap<u16, u32>,
    }

    impl Layout {
        fn table() -> &'static [Layout] {
            static TABLE: OnceLock<Vec<Layout>> = OnceLock::new();
            TABLE.get_or_init(|| {
                let rows: Vec<Value> = serde_json::from_str(include_str!("../../tests/fixtures/keyboard-layouts.json")).unwrap();
                rows.iter()
                    .map(|l| Layout {
                        id: l["id"].as_str().unwrap().to_string(),
                        lang: l["lang"].as_u64().unwrap() as usize,
                        key_scan: l["keyScan"]
                            .as_object()
                            .unwrap()
                            .iter()
                            .map(|(c, v)| (c.encode_utf16().next().unwrap(), v.as_i64().unwrap() as i16))
                            .collect(),
                        scan: l["scan"].as_object().unwrap().iter().map(|(vk, v)| (vk.parse().unwrap(), v.as_u64().unwrap() as u32)).collect(),
                    })
                    .collect()
            })
        }

        // The table's layout a test's HKL stands for (layout); a real one has 0 or all ones in its pointer's top half
        pub(super) fn of(hkl: HKL) -> Option<&'static Layout> {
            (hkl.0 as usize >> 32).checked_sub(1).and_then(|i| Self::table().get(i))
        }

        pub(super) fn key_scan(&self, unit: u16) -> i16 {
            *self.key_scan.get(&unit).unwrap_or_else(|| panic!("U+{unit:04X} isn't in {}'s table", self.id))
        }

        pub(super) fn scan(&self, vk: u16) -> u32 {
            *self.scan.get(&vk).unwrap_or_else(|| panic!("vk {vk:#X} isn't in {}'s table", self.id))
        }
    }

    // A layout of the table, as the HKL parse_keys and keys_built take
    pub(crate) fn layout(id: &str) -> HKL {
        let i = Layout::table().iter().position(|l| l.id == id).unwrap_or_else(|| panic!("{id} isn't in the table"));
        HKL((((i + 1) << 32) | Layout::table()[i].lang) as *mut _)
    }

    // Every layout in the table: (its id, its language id, a name)
    const LAYOUT_IDS: [(&str, usize, &str); 20] = [
        ("00000409", 0x0409, "US"),
        ("0000040C", 0x040C, "French AZERTY"),
        ("00000419", 0x0419, "Russian"),
        ("00000408", 0x0408, "Greek"),
        ("00000411", 0x0411, "Japanese"),
        ("00000804", 0x0804, "Chinese"),
        ("00000405", 0x0405, "Czech"),
        ("0000041D", 0x041D, "Swedish"),
        ("0000041E", 0x041E, "Thai"),
        ("0000043F", 0x043F, "Kazakh"),
        ("00050429", 0x0429, "Persian (Standard)"),
        ("0000042A", 0x042A, "Vietnamese"),
        ("0001041F", 0x041F, "Turkish F"),
        ("0000041F", 0x041F, "Turkish Q"),
        ("00020427", 0x0427, "Lithuanian Standard"),
        ("0001042C", 0x042C, "Azerbaijani (Standard)"),
        ("00000426", 0x0426, "Latvian"),
        ("0000042C", 0x042C, "Azeri Latin"),
        ("00000442", 0x0442, "Turkmen"),
        ("0000040D", 0x040D, "Hebrew"),
    ];

    fn loaded_layouts() -> Vec<HKL> {
        let mut list = vec![HKL::default(); unsafe { GetKeyboardLayoutList(None) } as usize];
        unsafe { GetKeyboardLayoutList(Some(&mut list)) };
        list
    }

    // The session's layout list is shared with any other test run on this PC: without this, a run would count another's
    // layouts as the PC's own, or unload one the other is reading. A crashed run's mutex comes back abandoned.
    struct LayoutLock(HANDLE);

    impl LayoutLock {
        fn take(wait_ms: u32) -> Option<Self> {
            let mutex = unsafe { CreateMutexW(None, false, w!("Local\\Rondell.TestLayouts")) }.expect("a named mutex");
            if matches!(unsafe { WaitForSingleObject(mutex, wait_ms) }, WAIT_OBJECT_0 | WAIT_ABANDONED) {
                return Some(LayoutLock(mutex));
            }
            let _ = unsafe { CloseHandle(mutex) };
            None
        }
    }

    impl Drop for LayoutLock {
        fn drop(&mut self) {
            let _ = unsafe { ReleaseMutex(self.0) };
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    // Keyboard layouts loaded to read their tables: never activated or told to the shell. Only those a test added are
    // unloaded, on a failed assert too: unloading one the PC already has would take it from its user.
    struct Layouts {
        had: Vec<HKL>,
        added: Vec<HKL>,
        _lock: LayoutLock, // dropped after the unloads
    }

    impl Layouts {
        fn new() -> Self {
            Self::within(60_000)
        }

        // A time limit: a frozen run must not hang every run after it
        fn within(wait_ms: u32) -> Self {
            let lock = LayoutLock::take(wait_ms)
                .unwrap_or_else(|| panic!("no layout lock in {wait_ms} ms: another test run holds it and may be frozen; end that run and try again"));
            Layouts { had: loaded_layouts(), added: Vec::new(), _lock: lock }
        }

        // `lang`: its language id, so another layout handed back fails here
        fn load(&mut self, id: &str, lang: usize) -> HKL {
            let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
            let hkl = unsafe { LoadKeyboardLayoutW(PCWSTR(wide.as_ptr()), KLF_NOTELLSHELL) }.expect("Windows ships this layout");
            if !self.had.contains(&hkl) && !self.added.contains(&hkl) {
                self.added.push(hkl);
            }
            assert_eq!(hkl.0 as usize & 0xFFFF, lang);
            hkl
        }

        fn unload(&mut self) {
            for hkl in self.added.drain(..) {
                let _ = unsafe { UnloadKeyboardLayout(hkl) };
            }
        }
    }

    impl Drop for Layouts {
        fn drop(&mut self) {
            self.unload();
        }
    }

    // Writes the table from Windows' own answers. It loads every layout (session-wide), so by hand only, then read the diff:
    // cargo test regenerate_layout_table -- --ignored
    #[test]
    #[ignore]
    fn regenerate_layout_table() {
        let mut layouts = Layouts::new();
        // A run asking by the mutex's name, as another process does, finds it held and gives up saying why
        let refused = std::thread::spawn(|| drop(Layouts::within(1))).join().expect_err("the layout lock is held");
        assert!(refused.downcast_ref::<String>().is_some_and(|m| m.contains("another test run holds it")), "a clear message");
        let rows: Vec<String> = LAYOUT_IDS
            .iter()
            .map(|&(id, lang, name)| {
                let hkl = layouts.load(id, lang);
                let key_scan = |c: u16| unsafe { VkKeyScanExW(c, hkl) };
                let chars = 0x20..0x7Fu16;
                // The vks those keys are on, and every letter and digit: step_key sends them on any layout
                let vks: std::collections::BTreeSet<u16> =
                    chars.clone().map(|c| key_scan(c) as u16 & 0xFF).filter(|vk| *vk != 0xFF).chain(0x30..=0x39).chain(0x41..=0x5A).collect();
                let keys: serde_json::Map<String, Value> = chars.map(|c| (char::from(c as u8).to_string(), json!(key_scan(c)))).collect();
                let scans: serde_json::Map<String, Value> =
                    vks.iter().map(|vk| (vk.to_string(), json!(unsafe { MapVirtualKeyExW(*vk as u32, MAPVK_VK_TO_VSC_EX, Some(hkl)) }))).collect();
                json!({"id": id, "name": name, "lang": lang, "keyScan": keys, "scan": scans}).to_string()
            })
            .collect();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/keyboard-layouts.json");
        std::fs::write(path, format!("[\n{}\n]\n", rows.join(",\n"))).unwrap();
        // One the PC had is never down to be unloaded
        for &(id, lang, _) in &LAYOUT_IDS {
            let hkl = layouts.load(id, lang);
            assert_eq!(layouts.added.contains(&hkl), !layouts.had.contains(&hkl));
        }
        let added = layouts.added.clone();
        layouts.unload();
        let left = loaded_layouts();
        assert!(layouts.had.iter().all(|h| left.contains(h)), "the PC's own layouts stay");
        assert!(!added.iter().any(|h| left.contains(h)), "nothing the test added is left");
    }

    // What a string of keys sends: each one's vk and modifiers
    fn sent(s: &str, hkl: HKL) -> Vec<(u16, Mods)> {
        parse_keys(s, hkl)
            .items
            .iter()
            .map(|item| match item {
                SendItem::StepKey { vk, mods, .. } => (*vk, *mods),
                other => panic!("{s}: {other:?}"),
            })
            .collect()
    }

    // What Press keys sends on each layout: the real parse and SendInput building on the table's answers
    #[test]
    fn step_keys_on_layouts() {
        let none = Mods::default();
        let ctrl = Mods { ctrl: Side::Any, ..Default::default() };
        let shift = Mods { shift: Side::Any, ..Default::default() };
        let both = Mods { ctrl: Side::Any, shift: Side::Any, ..Default::default() };
        let (us, azerty, russian) = (layout("00000409"), layout("0000040C"), layout("00000419"));
        // (layout, has Latin letters, the shift state its 1 needs)
        for (hkl, name, latin, one) in [
            (us, "US", true, 0),
            (layout("0000041F"), "Turkish Q", true, 0),
            (azerty, "French AZERTY", true, 1),
            (russian, "Russian", false, 0),
            (layout("00000408"), "Greek", false, 0),
            (layout("00000411"), "Japanese", true, 0),
            (layout("00000804"), "Chinese", true, 0),
        ] {
            // The tables hold the reported bugs: no p to type, or a 1 behind Shift
            let table = |c: char| key_scan(c as u16, hkl) as u16;
            assert_eq!((table('p') == 0xFFFF, table('1') >> 8), (!latin, one), "{name}");

            // With a modifier: its own key and just the modifiers asked for
            assert_eq!(sent("^+p", hkl), [(0x50, both)], "{name}");
            assert_eq!(sent("^1", hkl), [(0x31, ctrl)], "{name}");
            assert_eq!(sent("+1", hkl), [(0x31, shift)], "{name}");
            // Bare: no modifier added
            assert_eq!(sent("p", hkl), [(0x50, none)], "{name}");
            assert_eq!(sent("1", hkl), [(0x31, none)], "{name}");
            // A capital asks for Shift
            assert_eq!(sent("P", hkl), [(0x50, shift)], "{name}");
            assert_eq!(sent("^P", hkl), [(0x50, both)], "{name}");

            // A whole string: keys, in order, each with its modifiers
            assert_eq!(sent("^+p^k^c1", hkl), [(0x50, both), (0x4B, ctrl), (0x43, ctrl), (0x31, none)], "{name}");
            assert_eq!(sent("{1}{2 3}", hkl), [(0x31, none), (0x32, none)], "{name}");

            // Named keys, markers, symbols and text stay as parse_send makes them
            for s in [
                "^{PgDn}",
                "{F5}",
                "!{Enter}",
                "+{Space}",
                "{NumpadDot}",
                "{Delete}",
                "{sc029}",
                "^{sc027}",
                "{vk41}",
                "{vk41sc01E}",
                "{Raw}p1",
                "{Text}p1",
                "{U+20AC}",
                "{ASC 0233}",
                "{Nope}",
                "^/",
                "=",
                "^п",
                "{Click}",
                "{WheelUp}",
                "{Ctrl down}{Ctrl up}",
                "{Blind}^{Tab}",
            ] {
                assert_eq!(parse_keys(s, hkl), parse_send(s), "{name} {s}");
            }
            // A held key is its own too (on Russian, parse_send's is the text "{w down}"), with no Shift for a capital
            assert!(
                matches!(parse_keys("{w down}", hkl).items[..], [SendItem::StepKey { vk: 0x57, mods, down: true, up: false, .. }] if mods == none),
                "{name}"
            );
            assert!(
                matches!(parse_keys("^{P up}", hkl).items[..], [SendItem::StepKey { vk: 0x50, mods, down: false, up: true, .. }] if mods == ctrl),
                "{name}"
            );
        }

        // Rondell's own keys (capture::copy, paste_keys, the abbreviation's erase) are keys on a layout with no Latin letters
        for (s, vk, mods) in [("^c", 0x43, ctrl), ("^+c", 0x43, both), ("^v", 0x56, ctrl), ("^+v", 0x56, both)] {
            assert_eq!(sent(s, russian), [(vk, mods)], "{s}");
        }
        for s in ["^{Insert}", "+{Insert}", "{Backspace 3}"] {
            assert!(matches!(parse_keys(s, russian).items[..], [SendItem::Key { .. }]), "{s}");
        }

        // Beside a {…}, a space or a typed character, a bare letter or digit stays as parse_send makes it: forms and words type
        // what they say. A trailing ^ ! + # is a typed character ("C#"), and {+} a {…} ("1{+}1").
        for hkl in [us, azerty, russian] {
            for s in [
                "hello",
                "Hi",
                "h1",
                "héllo",
                "gx",
                "a b",
                "I am",
                "x=y",
                "hello{Enter}",
                "{Tab}hello",
                "{Blind}hi",
                "hi\r\n",
                "1{Tab}2{Enter}",
                "i{Enter}",
                "y{Enter}",
                "x{Enter}",
                "{Tab}a",
                "a{Tab}b",
                "{Blind}a",
                "^{Tab}x",
                "C#",
                "5+",
                "a!",
                "b^",
                "1{+}1",
            ] {
                assert_eq!(parse_keys(s, hkl), parse_send(s), "{s}");
            }
        }
        let char_of = |c, mods| SendItem::Char { c, mods, count: 1 };
        assert_eq!(parse_keys("ab^c", russian).items[..2], [char_of('a', none), char_of('b', none)]);
        assert!(matches!(parse_keys("ab^c", russian).items[2], SendItem::StepKey { vk: 0x43, .. }));
        // Each side the string's end or a combo: a key
        for (s, keys) in [
            ("1", vec![(0x31, none)]),
            ("f", vec![(0x46, none)]),
            ("^k^c", vec![(0x4B, ctrl), (0x43, ctrl)]),
            ("^kx", vec![(0x4B, ctrl), (0x58, none)]),
            ("^ab", vec![(0x41, ctrl), (0x42, none)]),
            ("a^c", vec![(0x41, none), (0x43, ctrl)]),
            ("x+y", vec![(0x58, none), (0x59, shift)]),
            // Braces name the key whatever stands beside them
            ("{g}{x}", vec![(0x47, none), (0x58, none)]),
        ] {
            for hkl in [us, azerty, russian] {
                assert_eq!(sent(s, hkl), keys, "{s}");
            }
        }
        assert!(matches!(parse_keys("x^{Tab}", russian).items[..], [SendItem::StepKey { vk: 0x58, .. }, SendItem::Key { .. }]));
        assert_eq!(parse_keys("^k#", russian).items[1], char_of('#', none));

        // Record and replay's recorded typing: a combo's letter is its key, a bare one was typed, so it stays text even
        // alone. Here parse_send's ^l is the text "l" without its Ctrl.
        let typing = parse_typing("hi^l{Backspace 2}a^+c", russian).items;
        assert_eq!(typing[..2], [char_of('h', none), char_of('i', none)]);
        assert!(matches!(typing[2], SendItem::StepKey { vk: 0x4C, mods, .. } if mods == ctrl));
        assert!(matches!(typing[3], SendItem::Key { count: 2, .. }));
        assert_eq!(typing[4], char_of('a', none));
        assert!(matches!(typing[5], SendItem::StepKey { vk: 0x43, mods, .. } if mods == both));
        assert_eq!(parse_typing("a", russian).items, [char_of('a', none)]);

        // Symbols and typed words go by the layout they're sent to, whatever this thread's is: the vks built (0: Unicode)
        let turkish = layout("0000041F");
        let built = crate::core::capture::keys_built;
        let vks = |spec: &str, hkl: HKL| built(spec, hkl).iter().map(|k| k.0).collect::<Vec<_>>();
        let (c, a, s) = (VK_LCONTROL, VK_LMENU, VK_LSHIFT);
        assert_eq!(vks("@", us), [s, 0x32, 0x32, s]);
        assert_eq!(vks("@", turkish), [c, a, 0x51, 0x51, a, c]);
        assert_eq!(vks("@", azerty), [c, a, 0x30, 0x30, a, c]);
        assert_eq!(vks("@", russian), [0, 0]);
        assert_eq!(vks("^/", us), [c, 0xBF, 0xBF, c]);
        assert_eq!(vks("^/", russian), [c, s, 0xDC, 0xDC, s, c]);
        assert_eq!(vks("hi", us), [0x48, 0x48, 0x49, 0x49]);
        assert_eq!(vks("hi", russian), [0, 0, 0, 0]);
        assert_eq!(vks("{Raw}hi", us), [0x48, 0x48, 0x49, 0x49]);
        assert_eq!(vks("{Raw}hi", russian), [0, 0, 0, 0]);
        assert_eq!((vks("{; down}", us), vks("{; down}", turkish), vks("{; down}", russian)), (vec![0xBA], vec![0xBC], vec![0x34]));
        // Their scan codes are that layout's too: VK_OEM_PERIOD is another key on Turkish Q than on US, on any thread
        assert_eq!(built(".", us), [(0xBE, 0x34), (0xBE, 0x34)]);
        assert_eq!(built(".", turkish), [(0xBE, 0x35), (0xBE, 0x35)]);
        assert_eq!(built("{. down}", us), [(0xBE, 0x34)]);
        assert_eq!(built("{. down}", turkish), [(0xBE, 0x35)]);
        assert_eq!(built("{; up}", russian), [(0x34, 0x05)]);
        // Markers and {Text} don't ask
        assert_eq!(vks("{Text}hi", us), [0, 0, 0, 0]);
        assert_eq!(vks("{vk41}", russian), [0x41, 0x41]);
        // A lone digit is its key on both; a form or a word, what the layout types
        assert_eq!((vks("1", russian), vks("1", azerty)), (vec![0x31, 0x31], vec![0x31, 0x31]));
        assert_eq!(vks("1{Tab}2{Enter}", russian), [0x31, 0x31, 9, 9, 0x32, 0x32, 13, 13]);
        assert_eq!(vks("1{Tab}2{Enter}", azerty), [s, 0x31, 0x31, s, 9, 9, s, 0x32, 0x32, s, 13, 13]);
        assert_eq!((vks("gx", russian), vks("gx", azerty)), (vec![0, 0, 0, 0], vec![0x47, 0x47, 0x58, 0x58]));
        assert_eq!((vks("C#", russian), vks("C#", azerty)), (vec![0, 0, 0, 0], vec![s, 0x43, 0x43, s, c, a, 0x33, 0x33, a, c]));

        // The layout's scan code goes with the key: VK_A sits elsewhere on AZERTY, VK_Z elsewhere on Czech
        let scan_of = |s: &str, hkl: HKL| match parse_keys(s, hkl).items[..] {
            [SendItem::StepKey { scan, .. }] => scan,
            ref other => panic!("{other:?}"),
        };
        let czech = layout("00000405");
        assert_eq!((scan_of("^a", us), scan_of("^a", azerty), scan_of("^z", us), scan_of("^z", czech)), (0x1E, 0x10, 0x2C, 0x15));

        // Alone or in a shortcut, a letter or digit is its own key wherever the layout puts it (the table: its state and vk
        // there; 0xFFFF none): digits on the numpad, which apps read as other shortcuts (Blender's Numpad 1 is Front view),
        // letters on other keys, behind AltGr or missing
        for (id, c, table) in [
            ("0000041E", '1', 0x0061), // Thai
            ("0000043F", '1', 0x0061), // Kazakh
            ("00050429", '1', 0x0061), // Persian (Standard)
            ("0000042A", '1', 0x0631), // Vietnamese
            ("0001041F", 'i', 0x00DB), // Turkish F
            ("0000041F", 'i', 0x0649), // Turkish Q
            ("00020427", 'w', 0x00BA), // Lithuanian Standard
            ("00020427", 'f', 0x00BE),
            ("0001042C", 'a', 0x0046), // Azerbaijani (Standard)
            ("00000426", 'w', 0x064D), // Latvian
            ("0000042C", 'w', 0xFFFF), // Azeri Latin
            ("00000442", 'c', 0xFFFF), // Turkmen
        ] {
            let hkl = layout(id);
            assert_eq!(key_scan(c as u16, hkl) as u16, table, "{c} {id}");
            let own = c.to_ascii_uppercase() as u16;
            assert_eq!(sent(&c.to_string(), hkl), [(own, none)], "{c} {id}");
            assert_eq!(sent(&format!("^{c}"), hkl), [(own, ctrl)], "^{c} {id}");
            assert_eq!(sent(&c.to_ascii_uppercase().to_string(), hkl), [(own, if c.is_ascii_digit() { none } else { shift })], "{c} {id}");
        }
        // Hebrew has capitals but no lowercase
        let hebrew = layout("0000040D");
        assert_eq!((sent("P", hebrew), sent("p", hebrew)), (vec![(0x50, shift)], vec![(0x50, none)]));
    }
}
