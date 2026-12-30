// The installed apps as the Start menu has them: the shell's Apps folder (FOLDERID_AppsFolder: Start menu shortcuts and
// Store apps), each with its name in Windows' display language and its parsing name (an AUMID or a path), which
// "shell:AppsFolder\<id>" opens. Aliases only, never more entries: the Start menu shortcuts' file names (often English
// where the menu shows a translated name), the target's exe name, App Paths names, and the English names of Windows'
// own Store apps (INBOX). Entries with the same target and arguments, or the same id, are one. Runs on an STA worker.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Instant, SystemTime},
};

use windows::{
    core::{Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{ERROR_SUCCESS, PROPERTYKEY},
        System::{
            Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
            Registry::{RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ},
        },
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_CommonPrograms, FOLDERID_Programs, FOLDERID_Recent, IEnumShellItems, IShellItem, IShellItem2,
            SHCreateItemFromParsingName, SHGetKnownFolderItem, SHGetKnownFolderPath, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
        },
    },
};

// propkey.h's, without the EnhancedStorage feature for three keys
pub(crate) const PKEY_APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
pub(super) const PKEY_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
const PKEY_ARGS: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };

// Windows' own Store apps by package family, with their English names: the shell gives a Store app's name only in the
// user's languages (SHLoadIndirectString ignores the thread's for a package), so "calculator" would find nothing on a
// German Windows. Desktop apps get theirs from their shortcuts' file names.
const INBOX: [(&str, &str); 26] = [
    ("Microsoft.WindowsCalculator_8wekyb3d8bbwe", "Calculator"),
    ("Microsoft.Windows.Photos_8wekyb3d8bbwe", "Photos"),
    ("Microsoft.WindowsNotepad_8wekyb3d8bbwe", "Notepad"),
    ("Microsoft.Paint_8wekyb3d8bbwe", "Paint"),
    ("Microsoft.ScreenSketch_8wekyb3d8bbwe", "Snipping Tool"),
    ("Microsoft.WindowsAlarms_8wekyb3d8bbwe", "Clock"),
    ("Microsoft.WindowsCamera_8wekyb3d8bbwe", "Camera"),
    ("windows.immersivecontrolpanel_cw5n1h2txyewy", "Settings"),
    ("Microsoft.SecHealthUI_8wekyb3d8bbwe", "Windows Security"),
    ("Microsoft.WindowsStore_8wekyb3d8bbwe", "Microsoft Store"),
    ("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe", "Sound Recorder"),
    ("Microsoft.ZuneMusic_8wekyb3d8bbwe", "Media Player"),
    ("Microsoft.ZuneVideo_8wekyb3d8bbwe", "Movies & TV"),
    ("Microsoft.WindowsTerminal_8wekyb3d8bbwe", "Terminal"),
    ("Microsoft.WindowsFeedbackHub_8wekyb3d8bbwe", "Feedback Hub"),
    ("Microsoft.GetHelp_8wekyb3d8bbwe", "Get Help"),
    ("Microsoft.Getstarted_8wekyb3d8bbwe", "Tips"),
    ("Microsoft.WindowsMaps_8wekyb3d8bbwe", "Maps"),
    ("Microsoft.BingWeather_8wekyb3d8bbwe", "Weather"),
    ("Microsoft.BingNews_8wekyb3d8bbwe", "News"),
    ("Microsoft.Todos_8wekyb3d8bbwe", "Microsoft To Do"),
    ("Microsoft.MicrosoftStickyNotes_8wekyb3d8bbwe", "Sticky Notes"),
    ("Microsoft.YourPhone_8wekyb3d8bbwe", "Phone Link"),
    ("Microsoft.XboxGamingOverlay_8wekyb3d8bbwe", "Game Bar"),
    ("MicrosoftCorporationII.QuickAssist_8wekyb3d8bbwe", "Quick Assist"),
    ("Microsoft.Windows.DevHome_8wekyb3d8bbwe", "Dev Home"),
];

pub struct App {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub path: String, // the shortcut's target and arguments as written ("" without one: a Store app)
    pub args: String,
    target: String, // lowercase: the shortcut's target and arguments, else the id
}

// What one enumeration found and how long its parts took, for the log (counts only)
#[derive(Default, Debug)]
pub struct Counts {
    pub apps: usize,
    pub merged: usize,
    pub english: usize,
    pub shortcuts: usize,
    pub folder_ms: u128,
    pub shortcuts_ms: u128,
}

fn take(p: PWSTR) -> String {
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s
}

pub(super) fn prop(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    unsafe { item.GetString(key) }.ok().map(take).filter(|s| !s.is_empty())
}

// The target and arguments a shortcut or app item points at, as written ("" without a target)
fn target_parts(item: &IShellItem2) -> (String, String) {
    let Some(t) = prop(item, &PKEY_TARGET) else { return Default::default() };
    (t, prop(item, &PKEY_ARGS).unwrap_or_default().trim().to_string())
}

// The same, lowercase, as one key ("" without a target)
fn target_key((t, args): &(String, String)) -> String {
    if t.is_empty() {
        return String::new();
    }
    format!("{}\u{1}{}", t.to_lowercase(), args.to_lowercase())
}

fn target_of(item: &IShellItem2) -> String {
    target_key(&target_parts(item))
}

fn exe_stem(target: &str) -> Option<String> {
    let path = target.split('\u{1}').next()?;
    let p = Path::new(path);
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")).then(|| p.file_stem()?.to_str().map(String::from))?
}

// A Store app's English name when it's one of Windows' own
pub fn inbox_name(aumid: &str) -> Option<&'static str> {
    let family = aumid.split_once('!')?.0;
    INBOX.iter().find(|(f, _)| f.eq_ignore_ascii_case(family)).map(|(_, n)| *n)
}

struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn enumerate() -> Result<(Vec<App>, Counts), String> {
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok());
    let mut counts = Counts::default();
    let mut apps: Vec<App> = Vec::new();
    let mut by_target: HashMap<String, usize> = HashMap::new();
    let t = Instant::now();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).map_err(|e| e.message())?;
        let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems).map_err(|e| e.message())?;
        loop {
            let mut one = [None];
            let mut n = 0u32;
            if items.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take).unwrap_or_default();
            let item2 = item.cast::<IShellItem2>().ok();
            let id = item2
                .as_ref()
                .and_then(|i| prop(i, &PKEY_APP_ID))
                .or_else(|| item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok().map(take))
                .unwrap_or_default();
            if name.trim().is_empty() || id.is_empty() {
                continue;
            }
            let (path, args) = item2.as_ref().map(target_parts).unwrap_or_default();
            let target = Some(target_key(&(path.clone(), args.clone()))).filter(|t| !t.is_empty()).unwrap_or_else(|| id.to_lowercase());
            if let Some(&k) = by_target.get(&target).or_else(|| by_target.get(&id.to_lowercase())) {
                // Merged: its name finds the first one too
                counts.merged += 1;
                apps[k].aliases.push(name);
                continue;
            }
            by_target.insert(target.clone(), apps.len());
            by_target.insert(id.to_lowercase(), apps.len());
            let mut aliases: Vec<String> = exe_stem(&target).into_iter().collect();
            if let Some(en) = inbox_name(&id) {
                counts.english += 1;
                aliases.push(en.into());
            }
            apps.push(App { id, name, aliases, path, args, target });
        }
    }
    counts.folder_ms = t.elapsed().as_millis();
    // Start menu shortcuts' file names, by target
    let t = Instant::now();
    for root in [FOLDERID_CommonPrograms, FOLDERID_Programs] {
        if let Some(dir) = known_folder(&root) {
            for (stem, target) in shortcuts(&dir) {
                counts.shortcuts += 1;
                if let Some(&k) = by_target.get(&target) {
                    apps[k].aliases.push(stem);
                }
            }
        }
    }
    counts.shortcuts_ms = t.elapsed().as_millis();
    // App Paths names ("winword" → WINWORD.EXE's app)
    for (name, path) in app_paths() {
        let path = path.to_lowercase();
        if let Some(app) = apps.iter_mut().find(|a| a.target.split('\u{1}').next() == Some(path.as_str())) {
            app.aliases.push(name);
        }
    }
    for app in &mut apps {
        let mut seen = vec![app.name.to_lowercase()];
        app.aliases.retain(|a| {
            let a = a.trim().to_lowercase();
            !a.is_empty() && !seen.contains(&a) && {
                seen.push(a);
                true
            }
        });
    }
    counts.apps = apps.len();
    Ok((apps, counts))
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    let p = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    Some(PathBuf::from(take(p))).filter(|p| !p.as_os_str().is_empty())
}

// Shortcuts' targets by path and modified time: reading one through the shell is most of an enumeration's time (~1 s
// for 270 of them), and they rarely change
static TARGETS: Mutex<Option<HashMap<PathBuf, (SystemTime, String)>>> = Mutex::new(None);

fn shortcut_target(p: &Path) -> Option<String> {
    let modified = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
    let mut cache = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some((m, t)) = cache.get(p) {
        if *m == modified {
            return Some(t.clone());
        }
    }
    let item: Option<IShellItem2> = unsafe { SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None::<&IBindCtx>) }.ok();
    let t = item.as_ref().map(target_of).unwrap_or_default();
    cache.insert(p.to_path_buf(), (modified, t.clone()));
    Some(t)
}

// Every .lnk under a Start menu folder: its file name without .lnk and its target (as target_of)
fn shortcuts(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
                if let Some(t) = shortcut_target(&p).filter(|t| !t.is_empty()) {
                    out.push((stem, t));
                }
            }
        }
    }
    out
}

// The shell's Recent folder for file search's usage: each shortcut's target (lowercase, as the index's keys) and when
// it was written (Windows writes it again each time that file is opened). Starts COM: a worker's.
pub fn recent_files() -> Vec<(String, SystemTime)> {
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok());
    let Some(rd) = known_folder(&FOLDERID_Recent).and_then(|d| std::fs::read_dir(d).ok()) else { return Vec::new() };
    rd.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| {
            let at = e.metadata().and_then(|m| m.modified()).ok()?;
            let t = shortcut_target(&e.path())?;
            let path = t.split('\u{1}').next().filter(|p| !p.is_empty())?;
            Some((path.to_string(), at))
        })
        .collect()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// A registry string (None: the key's default value), REG_EXPAND_SZ expanded
pub fn reg_string(root: HKEY, key: &str, value: Option<&str>) -> Option<String> {
    let key = wide(key);
    let value = value.map(wide);
    let name = value.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    unsafe {
        let mut size = 0u32;
        if RegGetValueW(root, PCWSTR(key.as_ptr()), name, RRF_RT_REG_SZ, None, None, Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; size as usize / 2 + 1];
        size = (buf.len() * 2) as u32;
        if RegGetValueW(root, PCWSTR(key.as_ptr()), name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

const APP_PATHS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths";

// HKCU / HKLM App Paths: each name without .exe and the program it names
fn app_paths() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut key = HKEY::default();
        if unsafe { RegOpenKeyExW(root, &HSTRING::from(APP_PATHS), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
            continue;
        }
        for i in 0.. {
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            if unsafe { RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) } != ERROR_SUCCESS {
                break;
            }
            let sub = String::from_utf16_lossy(&buf[..len as usize]);
            let Some(path) = reg_string(root, &format!("{APP_PATHS}\\{sub}"), None) else { continue };
            let name = if sub.to_lowercase().ends_with(".exe") { &sub[..sub.len() - 4] } else { &sub };
            out.push((name.to_string(), path.trim().trim_matches('"').to_string()));
        }
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbox_names() {
        assert_eq!(inbox_name("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), Some("Calculator"));
        assert_eq!(inbox_name("microsoft.windowscalculator_8wekyb3d8bbwe!App"), Some("Calculator"));
        assert_eq!(inbox_name("Microsoft.WindowsCalculator_8wekyb3d8bbwe"), None, "an AUMID has its app after !");
        assert_eq!(inbox_name("{6D809377-6AF0-444B-8957-A3773F02200E}\\x.exe"), None);
        let mut families: Vec<&str> = INBOX.iter().map(|i| i.0).collect();
        families.sort();
        families.dedup();
        assert_eq!(families.len(), INBOX.len());
        assert!(INBOX.iter().all(|(f, n)| f.contains('_') && !n.is_empty()));
    }

    // This PC's apps: enumerated and timed, with the English names a shortcut's file or Windows' own Store apps give
    #[test]
    fn enumerates_this_pc() {
        let t = std::time::Instant::now();
        let (apps, counts) = enumerate().unwrap();
        println!("{counts:?} in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let (_, again) = enumerate().unwrap();
        println!("again: {again:?} in {:?}", t.elapsed());
        assert!(apps.len() > 10);
        let mut ids = std::collections::HashSet::new();
        assert!(apps.iter().all(|a| ids.insert(a.id.to_lowercase())), "ids once each");
        let named = |en: &str| apps.iter().any(|a| a.name.eq_ignore_ascii_case(en) || a.aliases.iter().any(|x| x.eq_ignore_ascii_case(en)));
        assert!(named("Command Prompt") || named("cmd"), "a shortcut's file name or exe name");
        if apps.iter().any(|a| a.id.starts_with("Microsoft.WindowsCalculator_")) {
            assert!(named("Calculator"));
        }
    }
}
