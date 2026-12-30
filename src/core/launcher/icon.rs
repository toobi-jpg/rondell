// A Run pill's icon while its icon is Auto (docs/rings-and-pills.md, Pill icons): its program's own, as the
// shell shows it (a shortcut: its IconLocation's, else its target's; a Store app, shell:AppsFolder\…: its shell item's,
// as Start and the taskbar show it; a desktop app's Start entry: its target's), made on a worker and kept as a PNG in %LOCALAPPDATA%\Rondell\program-icons\
// named by its source and a stamp (a file's last write time, a Store app's package full name), so an updated program
// gets its new icon. The ring (UI thread) only reads what a worker found (file); a program not looked up yet is queued
// and its pill wears app-window until then. Programs and apps that aren't found and files the shell has no icon for keep
// app-window. An Auto-icon pill that opens a plain web link wears the default browser's program's icon the same way (the
// globe until then). A worker's lookups run at background priority. Nothing about a program is logged.
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, MutexGuard,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

use serde_json::{json, Value};
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::PROPERTYKEY,
        Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            STGM_READ,
        },
        UI::{
            Shell::{IShellItem2, IShellLinkW, SHCreateItemFromParsingName, SHDefExtractIconW, ShellLink, SIIGBF_ICONONLY},
            WindowsAndMessaging::{DestroyIcon, HICON},
        },
    },
};

use super::{
    super::{
        engine::{launch, text},
        files::{thumbs, Background},
        rings, spawn_job,
    },
    apps,
};
use crate::{paths, pure};

const PX: u32 = 64; // the ring draws it 16 px next to a label (a third of the circle alone), times the screen's scale
const FRESH: Duration = Duration::from_secs(60); // looked up longer ago: looked up again (the program may have changed)

// What the workers found, by program (lowercase): when, and its PNG (None: none); the programs waiting; a worker runs;
// the default browser's program as a worker last read it and when (None: not read yet), and whether it is to be read again
struct Icons {
    known: Vec<(String, Instant, Option<PathBuf>)>,
    queue: Vec<String>,
    running: bool,
    browser: Option<(Instant, Option<String>)>,
    browser_due: bool,
}

static ICONS: Mutex<Icons> = Mutex::new(Icons { known: Vec::new(), queue: Vec::new(), running: false, browser: None, browser_due: false });

fn lock() -> MutexGuard<'static, Icons> {
    ICONS.lock().unwrap_or_else(|e| e.into_inner())
}

fn key(command: &str) -> String {
    command.trim().to_lowercase()
}

// The ring's (UI thread): the program's PNG once a worker made it, else None (app-window), and a lookup queued when none
// is fresh
pub fn file(command: &str) -> Option<String> {
    let k = key(command);
    if k.is_empty() {
        return None;
    }
    let found = {
        let mut s = lock();
        let found = s.known.iter().find(|e| e.0 == k).map(|e| (e.1, e.2.clone()));
        if found.as_ref().is_none_or(|(at, _)| at.elapsed() > FRESH) {
            want(&mut s, command);
        }
        found
    };
    found?.1.filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

// The default browser's program once a worker read it (the ring's: memory only), else None (the globe); read again when
// none is fresh, so a browser switched in Windows shows on a later open
pub fn browser() -> Option<String> {
    let mut s = lock();
    if s.browser.as_ref().is_none_or(|(at, _)| at.elapsed() > FRESH) {
        s.browser_due = true;
        start(&mut s);
    }
    s.browser.as_ref().and_then(|b| b.1.clone())
}

// Every Auto-icon Run pill's program, and the default browser when a pill opens a web link, looked up at start, after a
// save and as the welcome practice's rings come, so the ring has their icons on its first press
pub fn sync(settings: &Value) {
    let pills: Vec<&Value> = settings["rings"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|r| r["pills"].as_array().into_iter().flatten())
        .chain(rings::keyed_library(settings))
        .collect();
    let commands: Vec<String> = pills.iter().filter_map(|p| rings::auto_program(settings, p)).collect();
    let browser = pills.iter().any(|p| rings::auto_browser(settings, p));
    let mut s = lock();
    for c in commands {
        if stale(&s, &c) {
            want(&mut s, &c);
        }
    }
    if browser {
        s.browser_due = true;
        start(&mut s);
    }
}

fn stale(s: &Icons, command: &str) -> bool {
    !s.known.iter().any(|e| e.0 == key(command) && e.1.elapsed() <= FRESH)
}

fn want(s: &mut Icons, command: &str) {
    if s.queue.iter().any(|q| key(q) == key(command)) {
        return;
    }
    s.queue.push(command.trim().to_string());
    start(s);
}

fn start(s: &mut Icons) {
    if !s.running {
        s.running = true;
        if !spawn_job("program icons", work) {
            s.running = false;
            s.queue.clear();
            s.browser_due = false;
        }
    }
}

fn work() {
    // A panic still lets the next lookup start a worker (an empty queue says so itself, under the lock: a worker the next
    // lookup started meanwhile keeps its flag)
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            if std::thread::panicking() {
                lock().running = false;
            }
        }
    }
    let _done = Done;
    with_com(|| loop {
        let (due, command) = {
            let mut s = lock();
            let due = std::mem::take(&mut s.browser_due);
            let command = (!s.queue.is_empty()).then(|| s.queue.remove(0));
            if !due && command.is_none() {
                s.running = false;
                break;
            }
            (due, command)
        };
        if due {
            let exe = low(launch::default_browser).map(|p| p.to_string_lossy().into_owned());
            let mut s = lock();
            s.browser = Some((Instant::now(), exe.clone()));
            if let Some(exe) = exe.filter(|e| stale(&s, e)) {
                want(&mut s, &exe);
            }
        }
        if let Some(command) = command {
            let icon = low(|| make(&command));
            keep(&command, icon);
        }
    });
}

// Low priority for a worker's slow work (one shell extraction per program, the registry) only, never while holding
// ICONS: the ring's lookups wait on that lock, and a starved holder would stall them
fn low<T>(f: impl FnOnce() -> T) -> T {
    let _low = Background::begin();
    f()
}

fn keep(command: &str, icon: Option<PathBuf>) {
    let k = key(command);
    let mut s = lock();
    s.known.retain(|e| e.0 != k);
    s.known.push((k, Instant::now(), icon));
}

fn with_com<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let r = f();
        if com {
            CoUninitialize();
        }
        r
    }
}

// Settings' programIcon {id: a Run step's program} (a worker): {id, url}, its icon as a PNG data URL, null for none (the
// page keeps app-window)
pub fn page_url(id: Value) -> Value {
    let command = id.as_str().unwrap_or("").to_string();
    let icon = with_com(|| low(|| make(&command)));
    keep(&command, icon.clone());
    let url = icon.and_then(|p| std::fs::read(p).ok()).and_then(|png| crate::settings::b64_encode(&png)).map(|b| format!("data:image/png;base64,{b}"));
    json!({"op": "programIcon", "id": id, "url": url})
}

fn dir() -> PathBuf {
    paths::local_dir().join("program-icons")
}

// Where an icon comes from: the shell's image of a file or a Start menu app, or an icon resource (a file and its index,
// as a shortcut's IconLocation names it)
enum Source {
    Shell(PathBuf),
    Icon(PathBuf, i32),
}

// The program's PNG: the one made for its source and stamp, else made now (the source's older ones go). COM is up.
// Nothing that Windows would have to fetch is looked at (N57): a program, shortcut, shortcut target or icon file on a
// network share or drive, offline or a cloud placeholder keeps app-window, so a shared pill naming \\host\share\x.exe
// opens no connection (only the steps' own run does).
fn make(command: &str) -> Option<PathBuf> {
    if thumbs::remote(command.trim().trim_start_matches('"')) {
        return None;
    }
    let (program, _) = text::split_command(command, |c| Path::new(c).is_file());
    let app = program.get(..APPS.len()).is_some_and(|p| p.eq_ignore_ascii_case(APPS));
    let (source, key, stamp) = if app { unsafe { app_source(&program) } } else { file_source(command) }?;
    let stem = format!("{:016x}", pure::fnv1a(key.to_lowercase().as_bytes()));
    let (dir, name) = (dir(), format!("{stem}-{stamp:x}.png"));
    let file = dir.join(&name);
    if file.is_file() {
        return Some(file);
    }
    let png = unsafe { png_of(&source) }?;
    std::fs::create_dir_all(&dir).ok()?;
    for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let n = old.file_name().to_string_lossy().into_owned();
        if n.starts_with(&format!("{stem}-")) && n != name {
            let _ = std::fs::remove_file(old.path());
        }
    }
    // Written whole, then named: a ring never reads half a file (the page's lookup and the worker may make it at once)
    static TMP: AtomicU32 = AtomicU32::new(0);
    let tmp = dir.join(format!("{stem}.{}-{}.tmp", std::process::id(), TMP.fetch_add(1, Ordering::Relaxed)));
    if std::fs::write(&tmp, &png).and_then(|_| std::fs::rename(&tmp, &file)).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return file.is_file().then_some(file);
    }
    Some(file)
}

// (where the icon comes from, the cache's name for that source, a stamp that changes with it)
type Found = (Source, String, u64);

// A program file as plan_run finds it; a shortcut wears its IconLocation's icon, else its target's, else its own
fn file_source(command: &str) -> Option<Found> {
    let program = launch::program_file(command)?;
    if thumbs::may_fetch(&program.to_string_lossy()) {
        return None;
    }
    let shortcut = program.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    let (target, icon) = if shortcut { unsafe { link(&program) } } else { (None, None) };
    // exists() only after remote(): looking at a share's file is a connection
    let fetches = |f: &Path| {
        let s = f.to_string_lossy();
        thumbs::remote(&s) || (f.exists() && thumbs::may_fetch(&s))
    };
    if icon.iter().map(|i| i.0.as_path()).chain(target.as_deref()).any(fetches) {
        return None;
    }
    let (source, key, file) = match (icon, target) {
        (Some((f, i)), _) if f.is_file() => (Source::Icon(f.clone(), i), format!("{},{i}", f.display()), f),
        (_, Some(t)) if t.exists() => (Source::Shell(t.clone()), t.to_string_lossy().into_owned(), t),
        _ => (Source::Shell(program.clone()), program.to_string_lossy().into_owned(), program),
    };
    let stamp = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some((source, key, stamp))
}

const APPS: &str = r"shell:AppsFolder\";
// System.AppUserModel.PackageFullName (propkey.h has no constant for it): a Store app's name, version and platform
const PKEY_PACKAGE: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 21 };

// A Start menu app (shell:AppsFolder\<id>). A Store app: its shell item, whose image is the icon Start and the taskbar
// show, stamped with its package's full name (its version) so an update gets the new icon. A desktop app: its target's
// icon as a Run of that file wears it (its Start shortcut's IconLocation can name a share, and the item's image would
// read it: N57); none without a target.
unsafe fn app_source(program: &str) -> Option<Found> {
    if thumbs::remote(&program[APPS.len()..]) {
        return None;
    }
    let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(program), None::<&IBindCtx>).ok()?;
    if let Some(package) = apps::prop(&item, &PKEY_PACKAGE) {
        return Some((Source::Shell(PathBuf::from(program)), program.to_string(), pure::fnv1a(package.to_lowercase().as_bytes())));
    }
    let target = apps::prop(&item, &apps::PKEY_TARGET).filter(|t| !thumbs::remote(t))?;
    file_source(&format!("\"{target}\""))
}

// The source's icon at PX, as a PNG: the shell's image, else (the shell can fail one while it's busy) the file's icon
// resource, which an IconLocation names directly
unsafe fn png_of(source: &Source) -> Option<Vec<u8>> {
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let (path, index) = match source {
        Source::Shell(path) => {
            if let Some((px, w, h)) = thumbs::shell_image(path, PX, SIIGBF_ICONONLY) {
                let (px, w, h) = pure::fit_box(&px, w, h, PX, false);
                if let Some(png) = thumbs::png(&f, &px, w, h) {
                    return Some(png);
                }
            }
            (path, 0)
        }
        Source::Icon(path, index) => (path, *index),
    };
    let mut icon = HICON::default();
    SHDefExtractIconW(&HSTRING::from(path.as_os_str()), index, 0, Some(&mut icon), None, PX).ok().ok()?;
    if icon.is_invalid() {
        return None;
    }
    let png = f.CreateBitmapFromHICON(icon).ok().and_then(|b| thumbs::encode_png(&f, &b.cast().ok()?));
    let _ = DestroyIcon(icon);
    png
}

// A shortcut's target and IconLocation (its %variables% expanded, and its index) as written, not looked at (None: it
// names no file; a target such as an installer's advertised shortcut's: the shortcut's own icon then)
unsafe fn link(link: &Path) -> (Option<PathBuf>, Option<(PathBuf, i32)>) {
    let Some(sl) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER).ok() else { return (None, None) };
    let name: Vec<u16> = link.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
    if sl.cast::<IPersistFile>().and_then(|f| f.Load(PCWSTR(name.as_ptr()), STGM_READ)).is_err() {
        return (None, None);
    }
    let wstr = |buf: &[u16]| String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]);
    let file = |p: String| Some(PathBuf::from(p)).filter(|p| p.is_absolute());
    let mut target = [0u16; 1024];
    let target = sl.GetPath(&mut target, std::ptr::null_mut(), 0).ok().and_then(|_| file(wstr(&target)));
    let (mut icon, mut index) = ([0u16; 1024], 0);
    let icon = sl.GetIconLocation(&mut icon, &mut index).ok().and_then(|_| file(text::expand_env(&wstr(&icon), &|n| std::env::var(n).ok())));
    (target, icon.map(|i| (i, index)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A program's icon is made once per path and write time, a shortcut wears its IconLocation's or its target's, a Store
    // app its shell item's, and what has none (a missing program or app) gets none
    #[test]
    fn program_icons() {
        let _turn = thumbs::tests::SHELL.lock().unwrap_or_else(|e| e.into_inner());
        with_com(|| unsafe {
            let cmd = make("cmd.exe").expect("cmd.exe's icon");
            let png = std::fs::read(&cmd).unwrap();
            assert_eq!(&png[1..4], b"PNG");
            let made = std::fs::metadata(&cmd).unwrap().modified().unwrap();
            assert_eq!(make("CMD.EXE").as_ref(), Some(&cmd), "the same file, not made again");
            assert_eq!(std::fs::metadata(&cmd).unwrap().modified().unwrap(), made);
            // a shortcut to it: its target's icon file
            let system = launch::program_file("cmd.exe").unwrap();
            let link = std::env::temp_dir().join(format!("rondell-icon-test-{}.lnk", std::process::id()));
            let save = |icon: Option<&str>| {
                let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                sl.SetPath(&HSTRING::from(system.as_os_str())).unwrap();
                if let Some(icon) = icon {
                    sl.SetIconLocation(&HSTRING::from(icon), 0).unwrap();
                }
                sl.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(link.as_os_str()), true).unwrap();
                link.to_string_lossy().into_owned()
            };
            assert_eq!(make(&save(None)).as_ref(), Some(&cmd), "a shortcut wears its target's icon");
            // its IconLocation's, when it names one (%variables% expanded)
            let notepad = launch::program_file("notepad.exe").unwrap();
            let own = make(&save(Some(r"%SystemRoot%\notepad.exe"))).expect("the IconLocation's icon");
            assert_ne!(own, cmd);
            assert_eq!(std::fs::read(&own).unwrap(), png_of(&Source::Icon(notepad.clone(), 0)).unwrap(), "notepad's icon");
            assert_ne!(std::fs::read(&own).unwrap(), png, "not cmd's");
            assert_eq!(make(&save(Some(r"C:\rondell-no-such-dir\x.ico"))).as_ref(), Some(&cmd), "a missing icon file: the target's");
            // A Start menu app: its shell item's icon, as Windows shows it, however the page cases the id
            let calc = r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
            // (a PC can be without it: Windows Server, or uninstalled)
            if let Some(made) = make(calc) {
                assert_eq!(&std::fs::read(&made).unwrap()[1..4], b"PNG");
                assert_eq!(make(&calc.to_lowercase()), Some(made), "the same file");
            }
            // a desktop app's Start entry: its target's (its shortcut's IconLocation isn't read: it could name a share)
            assert_eq!(make(r"shell:AppsFolder\{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe").as_ref(), Some(&cmd), "Command Prompt: cmd.exe's");
            assert_eq!(make(r"shell:AppsFolder\Rondell.NoSuchApp_0000000000000!App"), None);
            assert_eq!(make("no-such-program-rondell.exe"), None);
            // A program, an icon file or an app's target on a share: no icon, and nothing is asked of the network (a shared
            // pill can name any host)
            let t = Instant::now();
            assert_eq!(make(r"\\rondell-no-such-host\share\x.exe"), None);
            assert_eq!(make(r#""\\rondell-no-such-host\share\my tool.exe" -a"#), None);
            assert_eq!(make(r"\\rondell-no-such-host\share\my tool.exe"), None);
            assert_eq!(make(&save(Some(r"\\rondell-no-such-host\share\x.ico"))), None);
            assert_eq!(make(r"shell:AppsFolder\\\rondell-no-such-host\share\x.exe"), None);
            // By the clock, not CPU time: a lookup only waits. Well under what one takes, and over any wait for a core
            assert!(t.elapsed() < Duration::from_secs(2), "looked at the network: {:?}", t.elapsed());
            let _ = std::fs::remove_file(&link);
            assert_eq!(make(""), None);
        });
        // The page's op: a data URL, null for none
        let r = page_url(json!("cmd.exe"));
        assert!(r["url"].as_str().is_some_and(|u| u.starts_with("data:image/png;base64,")), "{r}");
        assert_eq!(page_url(json!("no-such-program-rondell.exe"))["url"], Value::Null);
        // The ring's lookup never makes one itself: what the page's op found is there
        assert!(file("cmd.exe").is_some_and(|f| f.ends_with(".png")));
    }

    // The welcome practice's Programs ring: sync looks up its Run pills' programs and the default browser (its Browser
    // pill opens a web link) before the ring's first press; that pill wears the browser's icon, and a globe the user
    // picked or an Open step on no web link keeps the globe
    #[test]
    fn practice_icons_are_warmed() {
        let _turn = thumbs::tests::SHELL.lock().unwrap_or_else(|e| e.into_inner());
        let stock = serde_json::from_str(include_str!("../../../Rondell.defaults.json")).unwrap();
        let s = crate::core::practice_settings(&json!({}), &stock);
        let pills = s["rings"].as_array().unwrap().iter().find(|r| r["id"] == "programs").unwrap()["pills"].as_array().unwrap();
        let wanted: Vec<String> = pills.iter().filter_map(|p| rings::auto_program(&s, p)).collect();
        assert_eq!(wanted, ["explorer.exe", "notepad.exe", "calc.exe"]);
        sync(&s);
        let t = Instant::now();
        while {
            let s = lock();
            s.running || wanted.iter().any(|c| stale(&s, c))
        } {
            assert!(t.elapsed() < Duration::from_secs(30), "not looked up");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(wanted.iter().all(|c| file(c).is_some()), "{wanted:?}");
        let found = launch::default_browser().map(|p| p.to_string_lossy().into_owned());
        assert_eq!(browser(), found);
        let item = |p: &Value| rings::pill_item(&s, p, &crate::core::Press::empty(1), "top", false);
        let pill = pills.iter().find(|p| p["id"] == "prog_browser").unwrap();
        let shown = found.as_deref().and_then(file).unwrap_or_default();
        assert_eq!((item(pill)["icon"].as_str(), item(pill)["iconFile"].as_str()), (Some("globe"), Some(shown.as_str())));
        // the branch on a browser of the test's own
        keep("cmd.exe", with_com(|| make("cmd.exe")));
        lock().browser = Some((Instant::now(), Some("cmd.exe".into())));
        assert_eq!(item(pill)["iconFile"].as_str(), file("cmd.exe").as_deref());
        let open = |icon: &str, url: &str| item(&json!({"icon": icon, "steps": [{"type": "open", "url": url}]}))["iconFile"].clone();
        assert_eq!(
            (open("auto", "www.example.com"), open("globe", "https://example.com"), open("auto", "mailto:a@example.com")),
            (json!(file("cmd.exe")), json!(""), json!(""))
        );
        assert_eq!(open("auto", "https://www.google.com/search?q={selection}"), json!(""), "a templated link keeps the globe");
        lock().browser = Some((Instant::now(), found));
    }

    // The browser read longer ago than FRESH: the ring's next lookup keeps the old one and has a worker read it again
    // (a browser switched in Windows shows on a later open)
    #[test]
    fn browser_is_read_again() {
        let _turn = thumbs::tests::SHELL.lock().unwrap_or_else(|e| e.into_inner());
        let old = Instant::now().checked_sub(FRESH * 2).unwrap();
        lock().browser = Some((old, Some("rondell-old-browser.exe".into())));
        assert_eq!(browser().as_deref(), Some("rondell-old-browser.exe"), "the old one meanwhile");
        let t = Instant::now();
        while {
            let s = lock();
            s.running || s.browser.as_ref().is_none_or(|b| b.0 == old)
        } {
            assert!(t.elapsed() < Duration::from_secs(30), "not read again");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(browser(), launch::default_browser().map(|p| p.to_string_lossy().into_owned()));
    }
}
