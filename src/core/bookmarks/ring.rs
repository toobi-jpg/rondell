// The Bookmarks pill's rings: a folder read on a worker (read), shown as a ring of its bookmarks in the browser's order
// (Live::build) in the look of the ring the pill is in. Their ids are made here and are never a ring's or pill's (they
// have a colon, as engine::ASK's): the pill's own folder is ":bm:<pill id>" (rings::folder_of), each thing in a ring
// ":bm:<pill id>:<n>" (a folder's is its ring's id too). Core keeps them (Core.bookmarks) until another ring opens or
// the ring goes, so a pick opens what it names and a way back sends its ring again as built. A folder bigger than one
// ring shows in pages (pages), turned in place by its Previous and Next pills, the first led by Search (find).
use std::{collections::HashMap, ops::Range, path::PathBuf};

use serde_json::{json, Value};

use super::{child, favicons, folder, which, Error, Folder, Node, Source};
use crate::{
    core::{engine, files::rank::folded, rings},
    pure,
};

pub const BM: &str = ":bm:";

pub fn is_bm(id: &str) -> bool {
    id.starts_with(BM)
}

// The ring a Bookmarks pill opens
pub fn pill_ring(pill: &str) -> String {
    format!("{BM}{pill}")
}

// The pill a ring or item id of ours belongs to
fn pill_of(id: &str) -> Option<&str> {
    id.strip_prefix(BM).map(|rest| rest.split(':').next().unwrap_or(rest)).filter(|p| !p.is_empty())
}

// A pill whose one step shows bookmarks: that step's browser and folder
pub fn step_of(pill: &Value) -> Option<(String, String)> {
    match engine::pill_steps(pill).as_slice() {
        [st] if st["type"] == "bookmarks" => Some((field(&st["browser"]), field(&st["folder"]))),
        _ => None,
    }
}

// A Bookmarks pill's own ring (its id, pill_ring): what its step reads, the pill as `settings` have it
pub fn pill_where(settings: &Value, id: &str) -> Option<Where> {
    let pill = pill_of(id).filter(|p| pill_ring(p) == id)?;
    let (browser, folder) = step_of(&engine::find_pill(settings, pill)?)?;
    Some(Where::Step { browser, folder })
}

fn field(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

// Why there's no ring to show (the status pill's text)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Miss {
    NoBrowser,
    Gone,
    Empty,
    Unread,
}

impl Miss {
    pub fn text(self) -> &'static str {
        match self {
            Miss::NoBrowser => "Show bookmarks: no browser found",
            Miss::Gone => "Show bookmarks: that folder is gone",
            Miss::Empty => "Show bookmarks: no bookmarks here",
            Miss::Unread => "Show bookmarks: they couldn't be read",
        }
    }
}

// A folder as read for its ring: its source, path and items, and an icon file for each item (a folder's and an icon-less
// page's None)
#[derive(Debug)]
pub struct Read {
    pub src: Source,
    pub path: String,
    pub folder: Folder,
    pub icons: Vec<Option<PathBuf>>,
}

// What a ring of ours reads: a pill's step (its browser resolved on the worker), or a folder in a source already known
#[derive(Clone)]
pub enum Where {
    Step { browser: String, folder: String },
    In(Source, String),
}

impl Where {
    // On a worker: `front_exe` the app in front (a step's "front"), `favicons` off: none read
    pub fn read(self, front_exe: &str, favicons: bool) -> Result<Read, Miss> {
        match self {
            Where::Step { browser, folder } => read_in(which(&browser, front_exe).ok_or(Miss::NoBrowser)?, &folder, favicons),
            Where::In(src, path) => read_in(src, &path, favicons),
        }
    }
}

pub fn read_in(src: Source, path: &str, favicons: bool) -> Result<Read, Miss> {
    let f = folder(&src, path).map_err(|e| if e == Error::NotFound { Miss::Gone } else { Miss::Unread })?;
    if f.items.is_empty() {
        return Err(Miss::Empty);
    }
    // (every page's: a page turns in place, with no read between)
    let urls: Vec<&str> = f.items.iter().filter_map(|n| if let Node::Page { url, .. } = n { Some(url.as_str()) } else { None }).collect();
    let mut found = if favicons { favicons::of(&src, &urls) } else { vec![None; urls.len()] }.into_iter();
    let icons = f.items.iter().map(|n| if matches!(n, Node::Page { .. }) { found.next().flatten() } else { None }).collect();
    Ok(Read { src, path: path.to_string(), folder: f, icons })
}

// A page of a folder too big for one ring shows this many of its bookmarks: with Previous, Next and (on the first)
// Search each page stays within pure::SLOTS
pub const PAGE: usize = 8;

// The bookmarks each page of a folder of `n` shows, in the browser's order: one ring for up to pure::SLOTS.len(), else
// PAGE a page (the last the rest)
pub fn pages(n: usize) -> Vec<Range<usize>> {
    if n <= pure::SLOTS.len() {
        return vec![0..n];
    }
    (0..n).step_by(PAGE).map(|a| a..(a + PAGE).min(n)).collect()
}

// Try it's line for a folder read
pub fn found(f: &Folder) -> String {
    let pages = f.items.iter().filter(|n| matches!(n, Node::Page { .. })).count();
    let folders = f.items.len() - pages;
    let n = |k: usize, one: &str| format!("{k} {one}{}", if k == 1 { "" } else { "s" });
    let what = if folders == 0 { n(pages, "bookmark") } else { format!("{} and {}", n(pages, "bookmark"), n(folders, "folder")) };
    format!("Found {what} in {}", f.title)
}

// A page without its site's icon shows the site's initial: the host's first letter or digit without "www.", else the
// title's (a file, an IDN host's punycode), uppercase
pub fn initial(url: &str, title: &str) -> String {
    let host = host(url).to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let from = if host.starts_with("xn--") { "" } else { host };
    [from, title].iter().find_map(|s| s.chars().find(|c| c.is_alphanumeric())).map_or(String::new(), |c| c.to_uppercase().collect())
}

// A url's host, without a user or port ("" for none: a file, about:blank)
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    host.split(':').next().unwrap_or(host)
}

// A bookmark Search can find: in the folder or any folder in it
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub icon: Option<PathBuf>,
}

// Search's matches after its field: at most this many (with the field, a full ring)
pub const MATCHES: usize = 9;

// On a worker: every bookmark in the folder and the folders in it, in the browser's order (a folder's at its place), with
// their icons; DEEP folders down and MOST bookmarks at most (a folder that can't be read is left out)
pub fn read_all(src: &Source, path: &str, favicons: bool) -> Vec<Hit> {
    const DEEP: usize = 16;
    const MOST: usize = 5000;
    fn walk(src: &Source, path: &str, depth: usize, out: &mut Vec<Hit>) {
        if depth > DEEP {
            return;
        }
        let Ok(f) = folder(src, path) else { return };
        for (i, n) in f.items.into_iter().enumerate() {
            match n {
                _ if out.len() >= MOST => return,
                Node::Page { title, url } => out.push(Hit { title, url, icon: None }),
                // (by its place: a sibling with the same title is a folder of its own)
                Node::Folder { .. } => walk(src, &child(path, i), depth + 1, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(src, path, 0, &mut out);
    if favicons {
        let urls: Vec<&str> = out.iter().map(|h| h.url.as_str()).collect();
        let icons = favicons::of(src, &urls);
        for (h, icon) in out.iter_mut().zip(icons) {
            h.icon = icon;
        }
    }
    out
}

// The bookmarks whose title or host holds every word typed (case and accents aside), in order, MATCHES at most (nothing
// typed: none)
pub fn find(hits: &[Hit], text: &str) -> Vec<usize> {
    let words: Vec<String> = text.split_whitespace().map(folded).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let found = |h: &Hit| {
        let (title, host) = (folded(&h.title), folded(host(&h.url)));
        words.iter().all(|w| title.contains(w.as_str()) || host.contains(w.as_str()))
    };
    hits.iter().enumerate().filter(|(_, h)| found(h)).map(|(i, _)| i).take(MATCHES).collect()
}

// What the Search field did (UiEvent::BookmarkSearch): opened, typed in (its text), Enter (open the first match), Escape
pub enum Typed {
    Open,
    Text(String),
    Enter(String),
    Esc,
}

// A title cut to fit a pill (150 px, 13 px type, its icon beside it)
pub(crate) fn label(title: &str) -> String {
    const MAX: usize = 18;
    if title.chars().count() > MAX {
        format!("{}…", pure::cut_chars(title, MAX - 1).trim_end())
    } else {
        title.to_string()
    }
}

// What a bookmark's address may be given to (None: nothing). Its browser's command line: an address with a scheme of its
// own, so never an option ("-…"), a bare path ("/…", "C:\…") or anything without one. Without that browser, Windows'
// default (ShellExecute): only a web page (text::web_url), since a file:, drive or share link would run programs.
pub fn target(url: &str, browser: bool) -> Option<String> {
    let schemed = url.starts_with(|c: char| c.is_ascii_alphabetic()) && url::Url::parse(url).is_ok_and(|u| u.scheme().len() > 1);
    match schemed {
        false => None,
        true if browser => Some(url.to_string()),
        true => engine::text::web_url(url),
    }
}

// On a worker: the page in the browser and profile it came from (open_args), else (that browser's program not found) in
// the default browser. Never logged (N3).
pub fn open(src: &Source, url: &str) -> Result<(), String> {
    use engine::launch::{launch, shell_open, Launch};
    let exe = super::exe(src.browser);
    let Some(url) = target(url, exe.is_some()) else { return Err("not a web page".into()) };
    let Some(exe) = exe else { return shell_open(&url, "") };
    let mut cmdline = engine::text::arg_quote(&exe.to_string_lossy());
    for a in super::open_args(src, &url) {
        cmdline.push(' ');
        cmdline.push_str(&engine::text::arg_quote(&a));
    }
    launch(&Launch::Process { app: exe, cmdline })
}

// A ring of ours: where its folder is, its pages' commands once built (a folder in a ring shown: none till it's read),
// the page on screen and, paged, its Search
struct Shown {
    at: (Source, String),
    pages: Vec<Value>,
    page: usize,
    search: Option<Search>,
}

// A paged ring's Search: its field's id, the bookmarks it finds once read (`reading`: the read a worker is at, by number),
// what the open field holds (None: closed), an Enter waiting for the read, and what the ring on screen shows for it
#[derive(Default)]
struct Search {
    field: String,
    hits: Option<Vec<Hit>>,
    reading: Option<u64>,
    text: Option<String>,
    enter: bool,
    sent: Option<Sent>,
}

#[derive(PartialEq)]
pub(crate) enum Sent {
    First,             // the first page, the field empty
    Found(Vec<usize>), // the field and these matches
}

// Enter in the Search field: the first match (its source and address), nothing (no match), or after the read
pub enum Go {
    Open(Source, String),
    Nothing,
    Wait,
}

// The rings, links and page turns the rings on screen hold, by id (Core.bookmarks)
#[derive(Default)]
pub struct Live {
    rings: HashMap<String, Shown>,
    links: HashMap<String, (Source, String)>,
    turns: HashMap<String, (String, usize)>, // a Previous or Next pill: its ring and the page it shows
    next: u64,
    pub asked: Option<String>, // the ring a worker reads for (only the latest asked opens)
}

// A pill (a ring of ours belongs to it), the ring that pill is in, and that ring's icons-only and the pill's colour
pub(crate) fn look<'a>(settings: &'a Value, pill_id: &str) -> (String, &'a Value, bool, String) {
    let pill_id = pill_id.to_string();
    let pill = engine::find_pill(settings, &pill_id).unwrap_or_default();
    let ring = rings::ring_of_pill(settings, &pill_id).unwrap_or(&Value::Null);
    (pill_id, ring, rings::icons_only(settings, ring), rings::pill_color(settings, &pill))
}

pub(crate) fn item(id: &str, title: &str, only: bool, color: &str) -> Value {
    json!({"id": id, "label": label(title), "slot": "", "prompt": "", "search": false, "find": false, "media": false,
        "icon": "", "iconFile": "", "initial": "", "iconOnly": only, "iconColor": "", "color": color, "accept": null,
        "files": [], "jev": false, "route": false, "folder": "", "folderPick": null, "dial": false,
        // a title too long for the pill is cut with …, inside the pill's own room (App: Pill.elide)
        "elide": true})
}

// The Search pill: a folder item of its own (held, a dwell or drag past opens it) that App turns into the prompt bar in its
// place ("field": App::field_open); open, its name and icon give way to what's typed
pub(crate) fn field_item(id: &str, open: bool, only: bool, color: &str) -> Value {
    let mut it = item(id, if open { "" } else { "Search" }, only, color);
    (it["icon"], it["folder"], it["field"]) = ((if open { "" } else { "search" }).into(), id.into(), true.into());
    it
}

// The ring `id` of these items: on the slots in order, in the look of `ring` (rings::ring_command), its folders opening
// as that ring's pick says
pub(crate) fn ring_of(settings: &Value, ring: &Value, id: &str, mut items: Vec<Value>) -> Value {
    for (it, slot) in items.iter_mut().zip(pure::SLOTS) {
        it["slot"] = slot.into();
    }
    let mut cmd = rings::ring_command(settings, ring, items);
    cmd["ring"] = id.into();
    // (Open beside is that ring's own as a sub ring, not its bookmarks': theirs is the default)
    if let Some(p) = cmd["pick"].as_object_mut() {
        p.remove("beside");
    }
    let pick = cmd["pick"].clone();
    for it in cmd["items"].as_array_mut().into_iter().flatten().filter(|it| it["folder"] != "") {
        it["folderPick"] = pick.clone();
    }
    cmd
}

impl Live {
    pub fn clear(&mut self) {
        self.rings.clear();
        self.links.clear();
        self.turns.clear();
        self.asked = None;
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
            (q.text, q.enter, q.sent) = (None, false, None);
        }
        s.pages.get(*page).cloned()
    }

    // What a ring of ours reads: a folder in a ring shown, or a Bookmarks pill's own
    pub fn where_of(&self, settings: &Value, id: &str) -> Option<Where> {
        match self.rings.get(id) {
            Some(s) => Some(Where::In(s.at.0.clone(), s.at.1.clone())),
            None => pill_where(settings, id),
        }
    }

    // A bookmark a ring shows: its source and address
    pub fn link(&self, id: &str) -> Option<&(Source, String)> {
        self.links.get(id)
    }

    pub fn is_ring(&self, id: &str) -> bool {
        self.rings.contains_key(id)
    }

    fn id(&mut self, pill: &str) -> String {
        self.next += 1;
        format!("{BM}{pill}:{}", self.next)
    }

    // A bookmark's item, kept by its id: its site's icon, else its initial
    fn link_item(&mut self, pill: &str, src: &Source, (title, url, icon): (&str, &str, Option<&PathBuf>), only: bool, color: &str) -> Value {
        let t = self.id(pill);
        let mut it = item(&t, title, only, color);
        match icon {
            Some(p) => it["iconFile"] = p.to_string_lossy().into(),
            None => it["initial"] = initial(url, title).into(),
        }
        self.links.insert(t, (src.clone(), url.to_string()));
        it
    }

    // The ring `id` for what was read, its first page's command: its bookmarks in the browser's order on the slots, a
    // folder with the folder icon and its ring's id, a page with its site's icon (else its initial), each kept by its id;
    // past one ring's worth in pages (pages), each after the first led by Previous and each but the last ended by Next,
    // which open as folders do (their id is their folder; "turn": a click turns the page, App PillClicked), the first led
    // by Search (field_item); in the look of the ring the pill is in (ring_of)
    pub fn build(&mut self, settings: &Value, id: &str, read: Read) -> Value {
        let (pill_id, ring, only, color) = look(settings, pill_of(id).unwrap_or(""));
        let turn = |live: &mut Live, to: usize, title: &str, icon: &str| {
            let t = live.id(&pill_id);
            live.turns.insert(t.clone(), (id.to_string(), to));
            let mut it = item(&t, title, only, &color);
            (it["icon"], it["folder"], it["turn"]) = (icon.into(), t.into(), true.into());
            it
        };
        let ranges = pages(read.folder.items.len());
        let search = (ranges.len() > 1).then(|| Search { field: self.id(&pill_id), ..Default::default() });
        let mut cmds = Vec::new();
        for (k, range) in ranges.iter().enumerate() {
            let mut items = Vec::new();
            if let Some(q) = search.as_ref().filter(|_| k == 0) {
                items.push(field_item(&q.field, false, only, &color));
            }
            if k > 0 {
                items.push(turn(self, k - 1, "Previous", "nav-arrow-up"));
            }
            for ((i, n), icon) in read.folder.items.iter().enumerate().skip(range.start).take(range.len()).zip(&read.icons[range.clone()]) {
                items.push(match n {
                    // (by its place: a sibling with the same title is a folder of its own)
                    Node::Folder { title, .. } => {
                        let t = self.id(&pill_id);
                        let mut it = item(&t, title, only, &color);
                        self.rings.insert(t.clone(), Shown { at: (read.src.clone(), child(&read.path, i)), pages: Vec::new(), page: 0, search: None });
                        (it["icon"], it["folder"]) = ("folder".into(), t.into());
                        it
                    }
                    Node::Page { title, url } => self.link_item(&pill_id, &read.src, (title, url, icon.as_ref()), only, &color),
                });
            }
            if k + 1 < ranges.len() {
                items.push(turn(self, k + 1, "Next", "nav-arrow-down"));
            }
            cmds.push(ring_of(settings, ring, id, items));
        }
        let first = cmds.first().cloned().unwrap_or_default();
        self.rings.insert(id.to_string(), Shown { at: (read.src, read.path), pages: cmds, page: 0, search });
        first
    }

    // Search opened on ring `id` (on its first page, the field empty)
    pub fn search_open(&mut self, id: &str) {
        if let Some(q) = self.rings.get_mut(id).and_then(|s| s.search.as_mut()) {
            (q.text, q.enter, q.sent) = (Some(String::new()), false, Some(Sent::First));
        }
    }

    // Where ring `id`'s Search is to read its bookmarks and the read's number, unless they are read or a worker is at it
    pub fn search_wants(&mut self, id: &str) -> Option<(Source, String, u64)> {
        self.next += 1;
        let n = self.next;
        let s = self.rings.get_mut(id)?;
        let q = s.search.as_mut().filter(|q| q.hits.is_none() && q.reading.is_none())?;
        q.reading = Some(n);
        Some((s.at.0.clone(), s.at.1.clone(), n))
    }

    // Read `n` of ring `id`'s Search came back (None: it failed, so the next keystroke reads again; an Enter waiting is
    // dropped): what the field holds now (and whether Enter waits), to be done again. Another read's or a gone ring's: None.
    pub fn search_read(&mut self, id: &str, n: u64, hits: Option<Vec<Hit>>) -> Option<(String, bool)> {
        let q = self.rings.get_mut(id)?.search.as_mut().filter(|q| q.reading == Some(n))?;
        q.reading = None;
        let enter = std::mem::take(&mut q.enter);
        q.hits = Some(hits?);
        Some((q.text.clone()?, enter))
    }

    // The Search field on ring `id` holds `text`: the ring for it, if it isn't on screen already: nothing typed, its first
    // page; else the field and the matches (find), kept by their ids. None too while the bookmarks are being read.
    pub fn typed(&mut self, settings: &Value, id: &str, text: &str) -> Option<Value> {
        let (pill_id, ring, only, color) = look(settings, pill_of(id).unwrap_or(""));
        let s = self.rings.get_mut(id)?;
        let q = s.search.as_mut()?;
        q.text = Some(text.to_string());
        let want = if text.trim().is_empty() { Sent::First } else { Sent::Found(find(q.hits.as_ref()?, text)) };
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
                let hits: Vec<Hit> = found.iter().filter_map(|&i| q.hits.as_ref()?.get(i).cloned()).collect();
                let src = s.at.0.clone();
                let mut items = vec![field];
                for h in &hits {
                    items.push(self.link_item(&pill_id, &src, (&h.title, &h.url, h.icon.as_ref()), only, &color));
                }
                ring_of(settings, ring, id, items)
            }
        };
        if let Some(q) = self.rings.get_mut(id).and_then(|s| s.search.as_mut()) {
            q.sent = Some(want);
        }
        Some(cmd)
    }

    // Enter in the Search field on ring `id`
    pub fn enter(&mut self, id: &str, text: &str) -> Go {
        let Some(s) = self.rings.get_mut(id) else { return Go::Nothing };
        let Some(q) = s.search.as_mut() else { return Go::Nothing };
        let Some(hits) = q.hits.as_ref() else {
            (q.text, q.enter) = (Some(text.to_string()), true);
            return Go::Wait;
        };
        match find(hits, text).first() {
            Some(&i) => Go::Open(s.at.0.clone(), hits[i].url.clone()),
            None => Go::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn src() -> Source {
        Source {
            id: "chrome:Default".into(),
            browser: super::super::Browser::Chrome,
            profile: "Default".into(),
            dir: PathBuf::from("x"),
            name: "Chrome".into(),
            last_used: true,
        }
    }

    fn page(title: &str, url: &str) -> Node {
        Node::Page { title: title.into(), url: url.into() }
    }

    fn settings() -> Value {
        json!({"panel": {"theme": "dark"}, "ringPick": {"sub": "hover", "hoverMs": 400},
            "rings": [{"id": "main", "pick": {"sub": "release", "beside": false}, "look": {"formation": "circle"}, "pills": [
                {"id": "bm", "slot": "top", "color": "#123456", "steps": [{"type": "bookmarks", "browser": "", "folder": "bar/Recipes"}]}]}]})
    }

    #[test]
    fn ids() {
        assert_eq!(pill_ring("bm"), ":bm:bm");
        assert!(is_bm(":bm:bm:3") && !is_bm("bm") && !is_bm(":ask:1"));
        assert_eq!((pill_of(":bm:bm"), pill_of(":bm:bm:12"), pill_of("bm"), pill_of(":bm:")), (Some("bm"), Some("bm"), None, None));
        assert_eq!(step_of(&settings()["rings"][0]["pills"][0]), Some((String::new(), "bar/Recipes".into())));
        assert_eq!(step_of(&json!({"steps": [{"type": "bookmarks"}, {"type": "copy"}]})), None, "the one step only");
        // Neither a ring nor a pill is found by our ids
        assert!(rings::find_ring(&settings(), ":bm:bm").is_none() && engine::find_pill(&settings(), ":bm:bm:1").is_none());
    }

    // Items in the browser's order on the slots, at most 10: folders open their own ring (kept with their path), pages
    // are kept with their address, with their icon file or else their initial; the ring keeps its command
    #[test]
    fn builds_a_ring() {
        let s = settings();
        let mut items: Vec<Node> = vec![
            page("A very long recipe title indeed", "https://www.alpha.example/x"),
            Node::Folder { title: "Work".into(), path: "bar/Recipes/Work".into() },
        ];
        items.extend((0..8).map(|i| page(&format!("P{i}"), &format!("https://p{i}.example/"))));
        let mut icons = vec![None; 10];
        icons[2] = Some(PathBuf::from("C:\\cache\\p0.png"));
        let read = Read { src: src(), path: "bar/Recipes".into(), folder: Folder { title: "Recipes".into(), items }, icons };
        let mut live = Live::default();
        let cmd = live.build(&s, ":bm:bm", read);
        assert_eq!(
            (cmd["cmd"].as_str(), cmd["ring"].as_str(), &cmd["pick"]),
            (Some("ring"), Some(":bm:bm"), &json!({"sub": "release"})),
            "the pill's ring's look, not its Open beside"
        );
        let items = cmd["items"].as_array().unwrap();
        assert_eq!(items.len(), 10, "10: one ring, no pages");
        assert!(items.iter().all(|i| i["turn"].is_null()));
        let slots: Vec<&str> = items.iter().map(|i| i["slot"].as_str().unwrap()).collect();
        assert_eq!(slots, pure::SLOTS);
        let ids: Vec<&str> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
        assert_eq!(&ids[..3], [":bm:bm:1", ":bm:bm:2", ":bm:bm:3"]);
        let f = &items[1];
        assert_eq!(
            (f["label"].as_str(), f["icon"].as_str(), f["folder"].as_str(), &f["folderPick"]),
            (Some("Work"), Some("folder"), Some(":bm:bm:2"), &json!({"sub": "release"}))
        );
        let p = &items[0];
        assert_eq!(
            (p["label"].as_str(), p["initial"].as_str(), p["iconFile"].as_str(), p["folder"].as_str()),
            (Some("A very long recip…"), Some("A"), Some(""), Some(""))
        );
        assert_eq!((items[2]["iconFile"].as_str(), items[2]["initial"].as_str()), (Some("C:\\cache\\p0.png"), Some("")), "its icon: no initial");
        assert!(items.iter().all(|i| i["color"] == "#123456" && i["iconOnly"] == false));
        assert!(items.iter().all(|i| i["elide"] == true), "a long title is cut inside the pill");
        // What each id names
        assert_eq!(live.link(":bm:bm:1").map(|(s, u)| (s.id.as_str(), u.as_str())), Some(("chrome:Default", "https://www.alpha.example/x")));
        assert!(live.link(":bm:bm:2").is_none() && live.is_ring(":bm:bm:2") && !live.is_ring(":bm:bm:1"));
        match live.where_of(&s, ":bm:bm:2") {
            Some(Where::In(src, path)) => assert_eq!((src.id.as_str(), path.as_str()), ("chrome:Default", "bar/Recipes/%#1")),
            _ => panic!("a folder in a ring shown"),
        }
        assert_eq!(live.cmd(":bm:bm"), Some(cmd.clone()), "kept for the way back");
        assert!(live.cmd(":bm:bm:2").is_none(), "not read yet");
        // A second ring's ids go on from there
        let read = Read {
            src: src(),
            path: "bar/Recipes/Work".into(),
            folder: Folder { title: "Work".into(), items: vec![page("Q", "https://q.example/")] },
            icons: vec![None],
        };
        assert_eq!(live.build(&s, ":bm:bm:2", read)["items"][0]["id"], ":bm:bm:11");
        live.clear();
        assert!(live.cmd(":bm:bm").is_none() && live.link(":bm:bm:1").is_none() && live.asked.is_none());
    }

    #[test]
    fn splits_into_pages() {
        assert_eq!(pages(0), [0..0]);
        assert_eq!(pages(10), [0..10], "one ring's worth: no pages");
        assert_eq!(pages(11), [0..8, 8..11]);
        assert_eq!(pages(17), [0..8, 8..16, 16..17]);
        assert_eq!(pages(26), [0..8, 8..16, 16..24, 24..26]);
    }

    // A folder of 26 (a sub folder 10th): pages of 8 in the browser's order, Next ending each but the last and Previous
    // leading each but the first, both opening as folders; a turn puts the ring on its page, which a way back returns to
    #[test]
    fn pages_a_big_folder() {
        let s = settings();
        let mut items: Vec<Node> = (0..26).map(|i| page(&format!("P{i}"), &format!("https://p{i}.example/"))).collect();
        items[9] = Node::Folder { title: "Work".into(), path: "bar/Recipes/Work".into() };
        let read = Read { src: src(), path: "bar/Recipes".into(), folder: Folder { title: "Recipes".into(), items }, icons: vec![None; 26] };
        let mut live = Live::default();
        let first = live.build(&s, ":bm:bm", read);
        let labels = |cmd: &Value| cmd["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let turns = |cmd: &Value| {
            cmd["items"].as_array().unwrap().iter().filter(|i| i["turn"] == true).map(|i| i["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(labels(&first), ["Search", "P0", "P1", "P2", "P3", "P4", "P5", "P6", "P7", "Next"], "Search first: 10");
        let search = &first["items"][0];
        assert_eq!(
            (search["icon"].as_str(), search["field"].as_bool(), search["folder"].as_str(), search["slot"].as_str()),
            (Some("search"), Some(true), search["id"].as_str(), Some(pure::SLOTS[0]))
        );
        let next = &first["items"][9];
        assert_eq!(
            (next["icon"].as_str(), next["folder"].as_str(), &next["folderPick"], next["slot"].as_str()),
            (Some("nav-arrow-down"), next["id"].as_str(), &json!({"sub": "release"}), Some(pure::SLOTS[9]))
        );
        assert!(is_bm(next["id"].as_str().unwrap()) && !live.is_ring(next["id"].as_str().unwrap()) && live.link(next["id"].as_str().unwrap()).is_none());
        // Next, Next: the middle page, then the last
        let two = live.turn(&turns(&first)[0]).unwrap();
        assert_eq!(labels(&two), ["Previous", "P8", "Work", "P10", "P11", "P12", "P13", "P14", "P15", "Next"]);
        assert_eq!((two["ring"].as_str(), two["items"][0]["icon"].as_str()), (Some(":bm:bm"), Some("nav-arrow-up")), "the same ring");
        let slots: Vec<&str> = two["items"].as_array().unwrap().iter().map(|i| i["slot"].as_str().unwrap()).collect();
        assert_eq!(slots, pure::SLOTS);
        assert_eq!(live.cmd(":bm:bm"), Some(two.clone()), "a way back returns to the page left");
        let work = two["items"][2]["id"].as_str().unwrap().to_string();
        assert!(live.is_ring(&work) && two["items"][2]["folder"] == work.as_str());
        let [back, on] = <[String; 2]>::try_from(turns(&two)).unwrap();
        let three = live.turn(&on).unwrap();
        assert_eq!(labels(&three)[1..], ["P16", "P17", "P18", "P19", "P20", "P21", "P22", "P23", "Next"]);
        let last = live.turn(&turns(&three)[1]).unwrap();
        assert_eq!(labels(&last), ["Previous", "P24", "P25"]);
        assert_eq!(live.cmd(":bm:bm"), Some(last.clone()));
        // Previous from the last page and from the second: back to where they were, as built (the same ids)
        assert_eq!(live.turn(&turns(&last)[0]), Some(three.clone()));
        assert_eq!(live.turn(&back), Some(first.clone()));
        assert_eq!(live.cmd(":bm:bm"), Some(first));
        assert_eq!(live.turn(":bm:bm:999"), None);
        live.clear();
        assert_eq!(live.turn(&on), None);
    }

    fn hit(title: &str, url: &str) -> Hit {
        Hit { title: title.into(), url: url.into(), icon: None }
    }

    // Every word in the title or the host (not the path), case and accents aside, in order, 9 at most
    #[test]
    fn finds_by_every_word() {
        let hits = vec![
            hit("Pasta e fagioli", "https://www.pastaefagioli.example.com/"),
            hit("Crème brûlée", "https://dessert.example.com/creme"),
            hit("Recipes", "https://example.com/pasta/carbonara"),
            hit("Fresh pasta dough", "https://freshpasta.example.com/"),
            hit("Weeknight dinners", "https://pasta.example.org/quick"),
            hit("Café", "https://cafe.example.com/"),
        ];
        assert_eq!(find(&hits, "pasta"), [0, 3, 4], "title or host, never the path");
        assert_eq!(find(&hits, "PASTA dough"), [3], "every word");
        assert_eq!(find(&hits, "creme brulee"), [1], "accents aside");
        assert_eq!(find(&hits, "café"), [5]);
        assert_eq!(find(&hits, "  "), Vec::<usize>::new(), "nothing typed");
        assert_eq!(find(&hits, "pizza"), Vec::<usize>::new());
        let many: Vec<Hit> = (0..20).map(|i| hit(&format!("Pasta {i}"), "https://x.example/")).collect();
        assert_eq!(find(&many, "pasta"), (0..9).collect::<Vec<_>>(), "the first 9");
    }

    // A folder's bookmarks and its folders', in the browser's order (a folder's at its place)
    #[test]
    fn reads_folders_in_it() {
        let dir = std::env::temp_dir().join(format!("rondell-bookmark-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"roots": {"bookmark_bar": {"type": "folder", "children": [
            {"type": "url", "name": "A", "url": "https://a.example/"},
            {"type": "folder", "name": "Sub", "children": [{"type": "url", "name": "B", "url": "https://b.example/"},
                {"type": "folder", "name": "Deeper", "children": [{"type": "url", "name": "C", "url": "https://c.example/"}]}]},
            {"type": "url", "name": "D", "url": "https://d.example/"},
            {"type": "folder", "name": "Sub", "children": [{"type": "url", "name": "E", "url": "https://e.example/"}]}]}}}"#;
        std::fs::write(dir.join("Bookmarks"), text).unwrap();
        let s = Source { dir, ..src() };
        let titles: Vec<String> = read_all(&s, "", true).into_iter().map(|h| h.title).collect();
        assert_eq!(titles, ["A", "B", "C", "D", "E"], "a second Sub is a folder of its own");
        assert_eq!(read_all(&s, "bar/Sub", false).len(), 2);
        assert!(read_all(&s, "bar/Nope", false).is_empty());
    }

    // Search on a paged ring: opened, its read asked once; typed, the field (blank) and the matches as links, the same
    // text not sent twice; nothing typed, the first page again; Enter, the first match, or after the read
    #[test]
    fn searches_a_paged_ring() {
        let s = settings();
        let items: Vec<Node> = (0..12).map(|i| page(&format!("Pasta {i}"), &format!("https://p{i}.example/"))).collect();
        let read = Read { src: src(), path: "bar/Recipes".into(), folder: Folder { title: "Recipes".into(), items }, icons: vec![None; 12] };
        let mut live = Live::default();
        let first = live.build(&s, ":bm:bm", read);
        assert_eq!(live.typed(&s, ":bm:bm", "pasta"), None, "not open");
        live.search_open(":bm:bm");
        let Some((at, path, n)) = live.search_wants(":bm:bm") else { panic!("a read") };
        assert_eq!((at.id.as_str(), path.as_str()), ("chrome:Default", "bar/Recipes"));
        assert!(live.search_wants(":bm:bm").is_none(), "one read at a time");
        assert!(matches!(live.enter(":bm:bm", "pasta 1"), Go::Wait));
        // A read that failed: the waiting Enter dropped, read again; an older read's answer is ignored
        assert_eq!(live.search_read(":bm:bm", n, None), None);
        let Some((_, _, m)) = live.search_wants(":bm:bm") else { panic!("read again") };
        let hits: Vec<Hit> = (0..12).map(|i| hit(&format!("Pasta {i}"), &format!("https://p{i}.example/"))).collect();
        assert_eq!(live.search_read(":bm:bm", n, Some(hits.clone())), None, "not this read's");
        assert_eq!(live.typed(&s, ":bm:bm", "pasta 1"), None, "not read yet");
        assert!(matches!(live.enter(":bm:bm", "pasta 1"), Go::Wait));
        assert_eq!(live.search_read(":bm:bm", m, Some(hits)), Some(("pasta 1".to_string(), true)), "the Enter that waited");
        assert!(live.search_wants(":bm:bm").is_none(), "read once");
        let cmd = live.typed(&s, ":bm:bm", "pasta 1").unwrap();
        let items = cmd["items"].as_array().unwrap();
        assert_eq!((cmd["ring"].as_str(), items.len()), (Some(":bm:bm"), 4), "the field, Pasta 1, 10, 11");
        assert_eq!(
            (items[0]["field"].as_bool(), items[0]["label"].as_str(), items[0]["icon"].as_str(), items[0]["id"].as_str()),
            (Some(true), Some(""), Some(""), first["items"][0]["id"].as_str())
        );
        assert_eq!(items[1]["label"], "Pasta 1");
        assert_eq!(live.link(items[3]["id"].as_str().unwrap()).map(|l| l.1.as_str()), Some("https://p11.example/"));
        assert_eq!(live.typed(&s, ":bm:bm", "pasta  1 "), None, "the same matches: nothing to redraw");
        let none = live.typed(&s, ":bm:bm", "pizza").unwrap();
        assert_eq!(none["items"].as_array().unwrap().len(), 1, "just the field");
        let again = live.typed(&s, ":bm:bm", "").unwrap();
        assert_eq!(again["items"].as_array().unwrap().len(), 10);
        assert_eq!(
            (again["items"][0]["label"].as_str(), again["items"][1]["id"].as_str()),
            (Some(""), first["items"][1]["id"].as_str()),
            "the first page, the field blank"
        );
        assert!(matches!(live.enter(":bm:bm", "pasta 11"), Go::Open(src, url) if src.id == "chrome:Default" && url == "https://p11.example/"));
        assert!(matches!(live.enter(":bm:bm", "pizza"), Go::Nothing));
        // An unpaged ring has no Search
        let read =
            Read { src: src(), path: "bar".into(), folder: Folder { title: "Bar".into(), items: vec![page("A", "https://a.example/")] }, icons: vec![None] };
        assert!(live.build(&s, ":bm:bm:9", read)["items"].as_array().unwrap().iter().all(|i| i["field"].is_null()));
        assert!(live.search_wants(":bm:bm:9").is_none());
    }

    // What a bookmark's address may be given to: its browser any address with a scheme, Windows only a web page
    #[test]
    fn what_opens() {
        assert_eq!(target("https://a.example/", true).as_deref(), Some("https://a.example/"));
        assert_eq!(target("chrome://settings", true).as_deref(), Some("chrome://settings"));
        assert_eq!(target("file:///C:/x.exe", true).as_deref(), Some("file:///C:/x.exe"));
        for not in ["-incognito", "--app=x", "/x", "C:\\x.exe", "\\\\host\\share", "", "a.example"] {
            assert_eq!(target(not, true), None, "{not}");
        }
        assert!(target("https://a.example/", false).is_some());
        for not in ["file:///C:/x.exe", "chrome://settings", "ms-settings:", "C:\\x.exe"] {
            assert_eq!(target(not, false), None, "{not}");
        }
    }

    // The pill's own ring before it's read: its step, from the settings; anything else of ours unknown is nothing
    #[test]
    fn where_a_pill_reads() {
        let live = Live::default();
        assert!(matches!(live.where_of(&settings(), ":bm:bm"), Some(Where::Step { browser, folder }) if browser.is_empty() && folder == "bar/Recipes"));
        assert!(live.where_of(&settings(), ":bm:bm:4").is_none(), "a folder no ring shows");
        assert!(live.where_of(&settings(), ":bm:gone").is_none());
    }

    #[test]
    fn initials() {
        let cases = [
            ("https://www.youtube.com/watch?v=1", "YouTube", "Y"),
            ("https://github.com/", "GitHub", "G"),
            ("http://user@example.org:8080/x", "", "E"),
            ("https://10.0.0.1/", "Router", "1"),
            ("https://xn--bcher-kva.example/", "Bücher", "B"),
            ("file:///C:/notes.txt", "notes", "N"),
            ("https://ёлка.рф/", "", "Ё"),
            ("about:blank", "日本", "日"),
            ("", "", ""),
        ];
        for (url, title, want) in cases {
            assert_eq!(initial(url, title), want, "{url}");
        }
    }

    #[test]
    fn try_it_lines() {
        let f = |items: Vec<Node>| found(&Folder { title: "Recipes".into(), items });
        assert_eq!(f(vec![page("a", "u")]), "Found 1 bookmark in Recipes");
        assert_eq!(f(vec![page("a", "u"), page("b", "u"), Node::Folder { title: "W".into(), path: "p".into() }]), "Found 2 bookmarks and 1 folder in Recipes");
    }

    // Read from a fixture: the folder, its items' icons aligned with the 10 shown, and why there's none
    #[test]
    fn reads_a_folder() {
        let dir = std::env::temp_dir().join(format!("rondell-bookmark-ring-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pages: Vec<String> = (0..12).map(|i| format!(r#"{{"type": "url", "name": "P{i}", "url": "https://p{i}.example/"}}"#)).collect();
        let text = format!(
            r#"{{"roots": {{"bookmark_bar": {{"type": "folder", "children": [{{"type": "folder", "name": "Empty", "children": []}}, {}]}}}}}}"#,
            pages.join(",")
        );
        std::fs::write(dir.join("Bookmarks"), text).unwrap();
        let s = Source { dir: dir.clone(), ..src() };
        let r = read_in(s.clone(), "", true).unwrap();
        assert_eq!((r.folder.items.len(), r.icons.len(), r.path.as_str()), (13, 13, ""), "every page's icons");
        assert!(r.icons.iter().all(Option::is_none), "no Favicons file");
        assert_eq!(read_in(s.clone(), "bar/Empty", false).unwrap_err(), Miss::Empty);
        assert_eq!(read_in(s.clone(), "bar/Nope", false).unwrap_err(), Miss::Gone);
        assert_eq!(read_in(Source { dir: Path::new("C:\\rondell-none").into(), ..s }, "", false).unwrap_err(), Miss::Unread);
    }
}
