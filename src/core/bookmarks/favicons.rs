// The bookmarks' site icons from the browser's own store, never the web: Chromium's `Favicons` and Firefox's
// favicons.sqlite, each read from a copy (the browser keeps it locked). Only PNG data is kept, written once into a cache
// folder under Rondell's local data (test builds their own) and named by its bytes' hash, for the ring item's iconFile.
// What a source's urls found is kept for KEEP, then until its store's files change; one read of a store at a time (Turn).
// Nothing is logged.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
    time::{Duration, Instant, SystemTime},
};

use rusqlite::{Connection, OpenFlags};

use super::{
    firefox::{copy, err, Scratch},
    holds, stamp, Browser, Error, Source, Stamp, Turn,
};
use crate::{paths, pure};

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

// The size looked for: 16 px beside a label at 200 % (Look::of decodes the file at the size it's drawn)
const PX: i64 = 32;

// A source's store, its write-ahead log after it, and the query for one page's icons (data, width)
fn store(browser: Browser) -> ([&'static str; 2], &'static str) {
    match browser {
        Browser::Firefox => (
            ["favicons.sqlite", "favicons.sqlite-wal"],
            "SELECT i.data, i.width FROM moz_pages_w_icons p JOIN moz_icons_to_pages t ON t.page_id = p.id JOIN moz_icons i ON i.id = t.icon_id WHERE p.page_url = ?1",
        ),
        _ => (["Favicons", "Favicons-wal"], "SELECT b.image_data, b.width FROM icon_mapping m JOIN favicon_bitmaps b ON b.icon_id = m.icon_id WHERE m.page_url = ?1"),
    }
}

// What a store gave is used this long whatever its files say: the browser writes them on every visit, and an icon is
// only a look
const KEEP: Duration = Duration::from_secs(600);

// Per source folder: the store's stamp, when it was first read, and each url asked about since, with its icon's file
// (None: it has none)
type Found = HashMap<String, Option<PathBuf>>;
static CACHE: Mutex<Option<HashMap<PathBuf, (Stamp, Instant, Found)>>> = Mutex::new(None);

// Each url's icon file, in order (None: the store has no PNG for it, or it can't be read)
pub(super) fn of(src: &Source, urls: &[&str]) -> Vec<Option<PathBuf>> {
    let (names, query) = store(src.browser);
    let files: Vec<PathBuf> = names.iter().map(|n| src.dir.join(n)).collect();
    let kept = || {
        let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let (s, at, found) = c.as_ref()?.get(&src.dir)?;
        holds(*at, KEEP, Instant::now(), || *s == stamp(&files)).then(|| (*at, found.clone()))
    };
    let lacks = |found: &Found| urls.iter().any(|u| !found.contains_key(*u));
    let mut found = kept().map(|k| k.1).unwrap_or_default();
    if lacks(&found) {
        // (another thread's read of this store, waited for, is used)
        let _turn = Turn::take(src.dir.join(names[0]));
        let (at, was) = kept().map_or((None, Found::new()), |(at, f)| (Some(at), f));
        found = was;
        let missing: Vec<&str> = urls.iter().copied().filter(|u| !found.contains_key(*u)).collect();
        // Taken before the read, as load's
        let now = stamp(&files);
        if !missing.is_empty() && now[0].is_some() {
            let at = at.unwrap_or_else(Instant::now);
            let pngs = read(&files, query, &missing).unwrap_or_else(|_| vec![None; missing.len()]);
            for (url, png) in missing.iter().zip(pngs) {
                found.insert(url.to_string(), png.and_then(|p| keep(&p)));
            }
            CACHE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(src.dir.clone(), (now, at, found.clone()));
        }
    }
    // (a cache file removed since: the initial)
    urls.iter().map(|u| found.get(*u).cloned().flatten().filter(|p| p.is_file())).collect()
}

// Each url's PNG from a copy of the store
fn read(files: &[PathBuf], query: &str, urls: &[&str]) -> Result<Vec<Option<Vec<u8>>>, Error> {
    let scratch = Scratch::new("favicons")?;
    let name = |f: &Path| scratch.0.join(f.file_name().unwrap_or_default());
    copy(&files[0], &name(&files[0]))?;
    if files[1].is_file() {
        copy(&files[1], &name(&files[1]))?;
    }
    let c = Connection::open_with_flags(name(&files[0]), OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(err)?;
    let mut q = c.prepare(query).map_err(err)?;
    let mut out = Vec::new();
    for url in urls {
        let icons = q.query_map([url], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?))).map_err(err)?.flatten().collect();
        out.push(nearest(icons));
    }
    Ok(out)
}

// Of a page's icons (data, width), the PNG nearest PX: the smallest at least that big, else the biggest. Any other
// format (an ICO, an SVG) is left out.
fn nearest(icons: Vec<(Vec<u8>, i64)>) -> Option<Vec<u8>> {
    icons.into_iter().filter(|(b, _)| b.starts_with(&PNG)).min_by_key(|(_, w)| if *w >= PX { (0, *w) } else { (1, -*w) }).map(|(b, _)| b)
}

pub(super) fn dir() -> PathBuf {
    paths::local_dir().join(if paths::is_install() { "bookmark-icons" } else { "bookmark-icons.dev" })
}

// A cache file kept again gets a new modified time once it's this old, so sweep never takes an icon in use; not each time,
// as attach::icon decodes a file anew when its modified time changes
const TOUCH: Duration = Duration::from_secs(86_400);

// The PNG's cache file, written whole and then named (launcher/icon.rs make), so a ring never reads half a file
fn keep(png: &[u8]) -> Option<PathBuf> {
    let dir = dir();
    let file = dir.join(format!("{:016x}.png", pure::fnv1a(png)));
    if file.is_file() {
        let old = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d >= TOUCH);
        if old {
            let _ = std::fs::OpenOptions::new().write(true).open(&file).and_then(|f| f.set_modified(SystemTime::now()));
        }
        return Some(file);
    }
    std::fs::create_dir_all(&dir).ok()?;
    static TMP: AtomicU32 = AtomicU32::new(0);
    let tmp = dir.join(format!("{}-{}.tmp", std::process::id(), TMP.fetch_add(1, Ordering::Relaxed)));
    if std::fs::write(&tmp, png).and_then(|_| std::fs::rename(&tmp, &file)).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return file.is_file().then_some(file);
    }
    Some(file)
}

// Cache files in `dir` not kept for `age` go (bookmarks::sweep, at startup: a read since gives the icon back); only
// plain files named as keep names them ("<fnv>.png", or the "<process id>-<n>.tmp" a crash left), never through a link
pub(super) fn sweep(dir: &Path, age: Duration) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    for e in list.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let png = name.strip_suffix(".png").is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        let tmp = name.strip_suffix(".tmp").and_then(|n| n.split_once('-')).is_some_and(|(p, n)| digits(p) && digits(n));
        let file = e.file_type().is_ok_and(|t| t.is_file() && !t.is_symlink());
        let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|d| d >= age);
        if (png || tmp) && file && old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(tag: u8) -> Vec<u8> {
        let mut b = PNG.to_vec();
        b.extend([tag; 12]);
        b
    }

    fn fixture(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rondell-favicons-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn source(browser: Browser, dir: &Path) -> Source {
        Source { id: "x".into(), browser, profile: String::new(), dir: dir.to_path_buf(), name: "X".into(), last_used: true }
    }

    #[test]
    fn picks_the_png_nearest_32_px() {
        let ico = (b"\0\0\x01\0icon".to_vec(), 32);
        assert_eq!(nearest(vec![(png(1), 16), (png(2), 64), ico.clone(), (png(3), 32)]), Some(png(3)));
        assert_eq!(nearest(vec![(png(1), 16), (png(2), 64)]), Some(png(2)), "the smallest at least 32");
        assert_eq!(nearest(vec![(png(1), 16), (png(2), 24)]), Some(png(2)), "else the biggest");
        assert_eq!(nearest(vec![ico]), None, "PNG only");
        assert_eq!(nearest(vec![]), None);
    }

    // Chromium's Favicons as Chrome shapes it (the columns read here): a page with three PNGs and an ICO, one without
    #[test]
    fn chromium_icons_from_a_copy() {
        let dir = fixture("chromium");
        let c = Connection::open(dir.join("Favicons")).unwrap();
        c.execute_batch(
            "CREATE TABLE icon_mapping (id INTEGER PRIMARY KEY, page_url LONGVARCHAR NOT NULL, icon_id INTEGER);
             CREATE TABLE favicon_bitmaps (id INTEGER PRIMARY KEY, icon_id INTEGER NOT NULL, last_updated INTEGER DEFAULT 0, image_data BLOB, width INTEGER DEFAULT 0, height INTEGER DEFAULT 0);
             INSERT INTO icon_mapping (page_url, icon_id) VALUES ('https://a.example/', 1), ('https://b.example/x', 2);",
        )
        .unwrap();
        for (icon, data, w) in [(1, png(16), 16), (1, png(32), 32), (1, png(64), 64), (2, b"\0\0\x01\0ico".to_vec(), 32)] {
            c.execute("INSERT INTO favicon_bitmaps (icon_id, image_data, width, height) VALUES (?1, ?2, ?3, ?3)", rusqlite::params![icon, data, w]).unwrap();
        }
        drop(c);
        let src = source(Browser::Chrome, &dir);
        let got = of(&src, &["https://a.example/", "https://b.example/x", "https://none.example/"]);
        assert_eq!(got.len(), 3);
        let file = got[0].clone().expect("a's PNG");
        assert_eq!(std::fs::read(&file).unwrap(), png(32));
        assert!(file.starts_with(super::dir()), "in the test build's cache folder");
        assert_eq!((&got[1], &got[2]), (&None, &None), "an ICO only; no icon at all");
        // Asked again with the store unchanged: the same file, from the cache
        assert_eq!(of(&src, &["https://a.example/"]), vec![Some(file.clone())]);
        assert_eq!(of(&source(Browser::Chrome, &dir.join("none")), &["https://a.example/"]), vec![None], "no store");
        // The store changed: what it gave stays for KEEP; after that the store is read again
        let c = Connection::open(dir.join("Favicons")).unwrap();
        c.execute("DELETE FROM favicon_bitmaps WHERE icon_id = 1 AND width = 32", []).unwrap();
        drop(c);
        assert_eq!(of(&src, &["https://a.example/"]), vec![Some(file)], "kept");
        if let Some((_, at, _)) = CACHE.lock().unwrap().as_mut().unwrap().get_mut(&dir) {
            *at = at.checked_sub(KEEP).unwrap();
        }
        let again = of(&src, &["https://a.example/"])[0].clone().expect("a's PNG");
        assert_eq!(std::fs::read(again).unwrap(), png(64), "read again: the 32 px one is gone");
    }

    // Firefox's favicons.sqlite (moz_pages_w_icons, moz_icons_to_pages, moz_icons)
    #[test]
    fn firefox_icons_from_a_copy() {
        let dir = fixture("firefox");
        let c = Connection::open(dir.join("favicons.sqlite")).unwrap();
        c.execute_batch(
            "CREATE TABLE moz_pages_w_icons (id INTEGER PRIMARY KEY, page_url TEXT NOT NULL, page_url_hash INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE moz_icons (id INTEGER PRIMARY KEY, icon_url TEXT NOT NULL, fixed_icon_url_hash INTEGER NOT NULL DEFAULT 0, width INTEGER NOT NULL DEFAULT 0, root INTEGER NOT NULL DEFAULT 0, color INTEGER, expire_ms INTEGER NOT NULL DEFAULT 0, data BLOB);
             CREATE TABLE moz_icons_to_pages (page_id INTEGER NOT NULL, icon_id INTEGER NOT NULL, expire_ms INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (page_id, icon_id));
             INSERT INTO moz_pages_w_icons (id, page_url) VALUES (1, 'https://ff.example/'), (2, 'https://svg.example/');
             INSERT INTO moz_icons_to_pages (page_id, icon_id) VALUES (1, 10), (1, 11), (2, 12);",
        )
        .unwrap();
        for (id, data, w) in [(10, png(7), 16), (11, png(8), 48), (12, b"<svg/>".to_vec(), 32)] {
            c.execute("INSERT INTO moz_icons (id, icon_url, width, data) VALUES (?1, 'x', ?3, ?2)", rusqlite::params![id, data, w]).unwrap();
        }
        drop(c);
        let got = of(&source(Browser::Firefox, &dir), &["https://ff.example/", "https://svg.example/"]);
        assert_eq!(got[0].as_ref().map(|f| std::fs::read(f).unwrap()), Some(png(8)));
        assert_eq!(got[1], None, "an SVG is no PNG");
    }

    fn age(file: &Path, days: u64) {
        let f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(days * 86_400)).unwrap();
    }

    // Cache files older than the age go; younger ones, other names and folders stay
    #[test]
    fn sweeps_icons_not_kept_for_its_age() {
        let dir = fixture("sweep");
        let old = ["0123456789abcdef.png", "12-3.tmp"];
        let young = "fedcba9876543210.png";
        let other = ["0123456789abcde.png", "0123456789abcdef.png.bak", "icon.png", "x-1.tmp", "12-.tmp"];
        for n in old.iter().chain(&other).chain([&young]) {
            std::fs::write(dir.join(n), "x").unwrap();
        }
        for n in old.iter().chain(&other) {
            age(&dir.join(n), 40);
        }
        std::fs::create_dir(dir.join("aaaaaaaaaaaaaaaa.png")).unwrap();
        let month = Duration::from_secs(30 * 86_400);
        sweep(&dir, month);
        assert!(old.iter().all(|n| !dir.join(n).exists()), "older than 30 days");
        assert!(dir.join(young).is_file(), "younger");
        sweep(&dir, Duration::ZERO);
        assert!(!dir.join(young).exists());
        assert!(other.iter().all(|n| dir.join(n).is_file()), "not keep's names");
        assert!(dir.join("aaaaaaaaaaaaaaaa.png").is_dir(), "files only");
    }

    // An icon kept again is young again, so sweep leaves it
    #[test]
    fn keep_refreshes_an_old_icon() {
        let file = keep(&png(200)).unwrap();
        age(&file, 40);
        assert_eq!(keep(&png(200)), Some(file.clone()));
        let since = std::fs::metadata(&file).unwrap().modified().unwrap().elapsed().unwrap_or_default();
        assert!(since < TOUCH, "modified {since:?} ago");
        sweep(&super::dir(), Duration::from_secs(30 * 86_400));
        assert!(file.is_file());
    }
}
