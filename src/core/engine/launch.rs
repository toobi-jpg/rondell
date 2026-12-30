// What the steps do to Windows: start a program (run), open a link (open), append to a file, the
// clipboard, the date, and the folders they check against.
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
};

use windows::{
    core::{w, Interface, GUID, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HGLOBAL, HWND, LPARAM, RECT, WPARAM},
        Globalization::{MultiByteToWideChar, CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
        Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard},
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::CF_UNICODETEXT,
            Registry::{RegGetValueW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
            SystemInformation::{GetLocalTime, GetSystemDirectoryW, GetWindowsDirectoryW},
            Threading::{AttachThreadInput, CreateProcessW, GetCurrentThreadId, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW},
            Variant::{VARIANT, VT_I4},
        },
        UI::{
            Shell::{
                FOLDERID_CommonStartup, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Startup, IFolderView, ILCreateFromPathW, ILFree, IShellBrowser,
                IShellItem, IShellWindows, IWebBrowser2, SHGetKnownFolderPath, SHOpenFolderAndSelectItems, SID_STopLevelBrowser, ShellExecuteW, ShellWindows,
                KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{
                GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, InternalGetWindowText, IsIconic,
                IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SetWindowPos, ShowWindow, ShowWindowAsync, GA_ROOT, GWL_EXSTYLE, HWND_NOTOPMOST,
                HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE,
                WS_EX_TOPMOST,
            },
        },
    },
};

use super::text::{self, AppendRoots};
use crate::{
    core::{media, CancelToken, Press},
    pure,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// Local time as "yyyy-MM-dd" and "HH:mm" ({date}, {time}, an append step's stamp)
pub fn today() -> (String, String) {
    let t = unsafe { GetLocalTime() };
    let date = format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay);
    (date, format!("{:02}:{:02}", t.wHour, t.wMinute))
}

// The weekday (0 = Monday) and the minute of the day, local time (the If step's time tests, showIf's)
pub fn clock() -> (u32, u32) {
    let t = unsafe { GetLocalTime() };
    ((t.wDayOfWeek as u32 + 6) % 7, t.wHour as u32 * 60 + t.wMinute as u32)
}

// {app}: the app in front at the press by its name, its exe's description ("Spotify", "Google Chrome"), else the exe's
// name without .exe
pub fn app_name(press: &Press) -> String {
    app_of(press.target, &press.app)
}

// A window's app by its name (as {app}); `exe` (a name or path) when there's no such window
pub fn app_of(window: isize, exe: &str) -> String {
    let path = crate::win::process_image(HWND(window as _));
    if let Some(name) = path.as_deref().and_then(media::description) {
        return name;
    }
    let exe = path.unwrap_or_else(|| exe.to_string());
    Path::new(&exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as _));
        path.filter(|p| !p.as_os_str().is_empty())
    }
}

fn system_dir(windows: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 512];
    let n = unsafe {
        if windows {
            GetWindowsDirectoryW(Some(&mut buf))
        } else {
            GetSystemDirectoryW(Some(&mut buf))
        }
    } as usize;
    (n > 0 && n < buf.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

// --- run ---

// How a run step starts its program
#[derive(Debug, PartialEq)]
pub enum Launch {
    Process { app: PathBuf, cmdline: String }, // CreateProcessW with the program named explicitly
    Shell { file: String, params: String },    // ShellExecuteW "open": documents, shortcuts, App Paths names
}

const REFUSED: &str = "Run: no {variables} for a shell";

// What a run step starts and the line Try it shows. The program is never a template; {variables} in args
// never add arguments (text::run_args, N32). Variables go only to a program file (.exe / .com) that doesn't run its
// arguments as code, or to a PowerShell script's arguments after -File (text::powershell_file_form); batch files,
// other shells, interpreters, documents and names Windows looks up elsewhere get none.
// Err: the HUD's text.
pub fn plan_run(command: &str, args: &str, vars: &HashMap<String, String>) -> Result<(Launch, String), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("Run: no program chosen".into());
    }
    let (program, extra) = text::split_command(command, |c| Path::new(c).is_file());
    let path = resolve(&program);
    let ext = path.as_ref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let program_file = path.is_some() && matches!(ext.as_str(), "exe" | "com");
    let Some(ps_script) = gate(path.as_deref(), &extra, args) else {
        // Not found at all: say that, not "a shell" (a program not on PATH)
        if path.is_none() && !program.contains(['\\', '/', ':', '.']) {
            return Err(format!("Run: {program} wasn't found"));
        }
        return Err(REFUSED.into());
    };
    let expanded = text::run_args(args, vars, ps_script)?;
    let shown = if command.contains(' ') && !command.starts_with('"') && Path::new(command).is_file() { format!("\"{command}\"") } else { command.to_string() };
    let display = format!("{shown} {expanded}").trim().to_string();
    let rest = format!("{extra} {expanded}").trim().to_string();
    let Some(path) = path else {
        return Ok((Launch::Shell { file: program, params: rest }, display));
    };
    let quoted = text::arg_quote(&path.to_string_lossy());
    let launch = match ext.as_str() {
        _ if program_file => Launch::Process { app: path, cmdline: format!("{quoted} {rest}").trim().to_string() },
        // As std::process::Command runs a batch file: cmd.exe named explicitly, no AutoRun, no delayed expansion
        "bat" | "cmd" => {
            let cmd = system_dir(false).ok_or("Run: cmd.exe wasn't found")?.join("cmd.exe");
            Launch::Process { app: cmd, cmdline: format!("cmd.exe /e:ON /v:OFF /d /c \"{}\"", format!("{quoted} {rest}").trim()) }
        }
        _ => Launch::Shell { file: path.to_string_lossy().into_owned(), params: rest },
    };
    Ok((launch, display))
}

// plan_run's gate on the program file it starts (None: none found): None when {variables} would reach a shell, else
// whether it's PowerShell's -File form
fn gate(path: Option<&Path>, extra: &str, args: &str) -> Option<bool> {
    let ext = path.and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let program_file = path.is_some() && matches!(ext.as_str(), "exe" | "com");
    let stem = path.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ps_script = program_file && matches!(stem.as_str(), "powershell" | "pwsh") && text::powershell_file_form(&format!("{extra} {args}"));
    let refused = text::run_has_vars(args) && !ps_script && (!program_file || path.is_some_and(text::runs_its_arguments));
    (!refused).then_some(ps_script)
}

// Try it's line for a program on a share, which plan_run would look up there (sending this PC's sign-in): its gate and
// arguments, decided by the program's name alone
pub fn plan_remote(command: &str, args: &str, vars: &HashMap<String, String>) -> Result<String, String> {
    let (program, extra) = text::split_command(command, |_| false);
    let ps_script = gate(Some(Path::new(&program)), &extra, args).ok_or(REFUSED)?;
    let expanded = text::run_args(args, vars, ps_script)?;
    Ok(format!("{} {expanded}", command.trim()).trim().to_string())
}

// The program file a name means, as Windows finds it: a path as written; a bare name in System32, Windows and PATH
// (with PATHEXT's extensions when it has none), then App Paths. Never the current folder or the app's own.
fn resolve(program: &str) -> Option<PathBuf> {
    let pathext = pathext();
    let mut exts = vec![String::new()];
    if !program_ext(program) {
        exts.extend(pathext.split(';').filter(|e| !e.is_empty()).map(String::from));
    }
    let find = |base: PathBuf| exts.iter().map(|e| PathBuf::from(format!("{}{e}", base.display()))).find(|c| c.is_file());
    if program.contains(['\\', '/', ':']) {
        return find(PathBuf::from(program));
    }
    let mut dirs: Vec<PathBuf> = [system_dir(false), system_dir(true)].into_iter().flatten().collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path).filter(|d| d.is_absolute()));
    }
    dirs.into_iter().find_map(|d| find(d.join(program))).or_else(|| app_path(program))
}

fn pathext() -> String {
    std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
}

// The name ends in one of PATHEXT's extensions (resolve tries no others on it)
fn program_ext(program: &str) -> bool {
    let pathext = pathext().to_lowercase();
    Path::new(program).extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| pathext.split(';').any(|x| x.trim_start_matches('.') == e))
}

// What the Window step starts when its app isn't running: a program file alone (.exe / .com), a bare name or an X:\
// path, nothing else. A shared pill's app must not be a command line, a share's file (even looking one up sends the
// PC's credentials), a link or a document, so those shapes are refused before the disk is touched. Err: the HUD's text.
pub fn plan_start(app: &str) -> Result<Launch, String> {
    let app = app.trim();
    let shown: String = app.chars().take(40).collect();
    start_shape(app)?;
    let path = resolve(app).ok_or_else(|| format!("Window: {shown} wasn't found"))?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "exe" | "com") {
        return Err(format!("Window: {shown} isn't a program"));
    }
    let cmdline = text::arg_quote(&path.to_string_lossy());
    Ok(Launch::Process { app: path, cmdline })
}

// plan_start's check of the app as written, before the disk is touched
pub fn start_shape(app: &str) -> Result<(), String> {
    let app = app.trim();
    let drive = app.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && app.get(1..3) == Some(":\\");
    let rest = if drive { &app[3..] } else { app };
    if app.contains('"') || rest.contains(':') || (!drive && app.contains(['\\', '/'])) {
        return Err(format!("Window: {} isn't a program", app.chars().take(40).collect::<String>()));
    }
    Ok(())
}

// A run step's message when Windows didn't find its program: the program's file name alone, as plan_run names a bare one.
// Unquoted with spaces, the whole command is the program when it's a file (plan_run's rule) or, missing, ends in a
// program's extension (C:\Program Files\Foo\foo.exe)
pub fn run_missing(command: &str) -> String {
    let (program, _) = text::split_command(command, |c| Path::new(c).is_file() || program_ext(c));
    let name = program.rsplit(['\\', '/']).next().unwrap_or_default();
    format!("Run: {} wasn't found", name.chars().take(40).collect::<String>())
}

// The file a run step's command starts, found as plan_run finds it; None for one Windows looks up another way (a Store
// app's shell:AppsFolder\…) or that isn't there
pub fn program_file(command: &str) -> Option<PathBuf> {
    let (program, _) = text::split_command(command, |c| Path::new(c).is_file());
    resolve(&program)
}

// A program's path as Settings' app pickers save it: its exe's name alone when that name starts the same file (resolve:
// System32, PATH, App Paths), so a shared or built pill doesn't carry the user's folders; else the path as it is
pub fn start_name(path: &str) -> String {
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !p.is_absolute() || !name.ends_with(".exe") {
        return path.to_string();
    }
    match (resolve(&name).and_then(|r| std::fs::canonicalize(r).ok()), std::fs::canonicalize(p).ok()) {
        (Some(a), Some(b)) if a == b => name,
        _ => path.to_string(),
    }
}

// HKCU / HKLM ...\App Paths\<name>.exe: what the Run box finds by name ("chrome", "winword")
fn app_path(program: &str) -> Option<PathBuf> {
    let name = if Path::new(program).extension().is_some() { program.to_string() } else { format!("{program}.exe") };
    let key = wide(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{name}"));
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Some(v) = reg_text(root, &key, PCWSTR::null()) {
            let p = PathBuf::from(v.trim().trim_matches('"'));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

// The default web browser's program (an https link's UserChoice ProgId, its open command's program); None when Windows
// opens links another way (a Store browser's DelegateExecute) or the file isn't there. Reads the registry: a worker's.
pub fn default_browser() -> Option<PathBuf> {
    let choice = wide("Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice");
    let prog_id = reg_text(HKEY_CURRENT_USER, &choice, w!("ProgId"))?;
    let command = reg_text(HKEY_CLASSES_ROOT, &wide(&format!("{}\\shell\\open\\command", prog_id.trim())), PCWSTR::null())?;
    command_program(&command, |c| Path::new(c).is_file())
}

// An open command's program ("C:\…\chrome.exe" --single-argument %1), when that file exists
fn command_program(command: &str, exists: impl Fn(&str) -> bool) -> Option<PathBuf> {
    let (program, _) = text::split_command(command, &exists);
    (!program.is_empty() && exists(&program)).then(|| PathBuf::from(program))
}

// A REG_SZ value (name null: the key's default)
fn reg_text(root: HKEY, key: &[u16], name: PCWSTR) -> Option<String> {
    unsafe {
        let mut size = 0u32;
        if RegGetValueW(root, PCWSTR(key.as_ptr()), name, RRF_RT_REG_SZ, None, None, Some(&mut size)).is_err() {
            return None;
        }
        let mut buf = vec![0u16; size as usize / 2 + 1];
        size = (buf.len() * 2) as u32;
        if RegGetValueW(root, PCWSTR(key.as_ptr()), name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)).is_err() {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

// Starts it, not waited for; it inherits the app's environment (no keys are ever put there)
pub fn launch(l: &Launch) -> Result<(), String> {
    match l {
        Launch::Shell { file, params } => shell_open(file, params),
        Launch::Process { app, cmdline } => unsafe {
            let app = wide(&app.to_string_lossy());
            let mut line = wide(cmdline);
            let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
            let mut pi = PROCESS_INFORMATION::default();
            CreateProcessW(
                PCWSTR(app.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS(0),
                None,
                PCWSTR::null(),
                &si,
                &mut pi,
            )
            .map_err(|e| e.message())?;
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
            Ok(())
        },
    }
}

// ShellExecuteW "open", never CreateProcess: what an open step's link and a run step's documents go through
pub fn shell_open(file: &str, params: &str) -> Result<(), String> {
    let (verb, file, params) = (wide("open"), wide(file), wide(params));
    let code = unsafe {
        // Some handlers need COM on the calling thread
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let params = if params.len() > 1 { PCWSTR(params.as_ptr()) } else { PCWSTR::null() };
        let r = ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), params, PCWSTR::null(), SW_SHOWNORMAL);
        if com {
            CoUninitialize();
        }
        r.0 as isize
    };
    match code {
        c if c > 32 => Ok(()),
        2 | 3 => Err("not found".into()),
        5 => Err("access denied".into()),
        31 => Err("nothing opens that".into()),
        c => Err(format!("couldn't open it (error {c})")),
    }
}

// A file search result in its folder, selected (an Explorer window already on that folder is used)
pub fn reveal(file: &str) -> Result<(), String> {
    let file = wide(file);
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let pidl = ILCreateFromPathW(PCWSTR(file.as_ptr()));
        let r = if pidl.is_null() {
            Err("not found".to_string())
        } else {
            let r = SHOpenFolderAndSelectItems(pidl, None, 0).map_err(|e| e.message());
            ILFree(Some(pidl));
            r
        };
        if com {
            CoUninitialize();
        }
        r
    }
}

// --- append ---

pub fn append_roots() -> Result<AppendRoots, String> {
    let documents = known_folder(&FOLDERID_Documents).ok_or("Append: no Documents folder")?;
    let forbidden = [known_folder(&FOLDERID_Startup), known_folder(&FOLDERID_CommonStartup)].into_iter().flatten().collect();
    Ok(AppendRoots { documents, forbidden })
}

// The path with its existing part resolved (junctions, links, 8.3 names), the rest as written
pub fn real(p: &Path) -> PathBuf {
    let mut base = p.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(&base) {
            let mut out = c;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                base = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

// For messages: without the \\?\ prefix canonicalize adds
pub fn display(p: &Path) -> String {
    let s = p.to_string_lossy();
    match s.strip_prefix("\\\\?\\UNC\\") {
        Some(unc) => format!("\\\\{unc}"),
        None => s.trim_start_matches("\\\\?\\").to_string(),
    }
}

// Adds the entry and a line break (CRLF throughout), UTF-8 without a BOM, the folder made if missing
pub fn append(path: &Path, entry: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = entry.replace("\r\n", "\n").replace('\n', "\r\n") + "\r\n";
    let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

// --- read a file ---

// The most a Read a file step reads
pub const READ_MAX: u64 = 200 * 1024;

// A Read a file step's text (pure::decode_text: UTF-8, UTF-16 with a BOM, else the PC's ANSI code page). Err: the HUD's
// text, never the file's contents.
pub fn read_text(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let fail = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => "Read a file: not found".to_string(),
        _ => format!("Read a file: {e}"),
    };
    let meta = std::fs::metadata(path).map_err(fail)?;
    if meta.is_dir() {
        return Err("Read a file: that's a folder".into());
    }
    if meta.len() > READ_MAX {
        return Err("Read a file: it's over 200 KB".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(READ_MAX + 1).read_to_end(&mut bytes)).map_err(fail)?;
    if bytes.len() as u64 > READ_MAX {
        return Err("Read a file: it's over 200 KB".into());
    }
    pure::decode_text(&bytes, ansi_text).ok_or_else(|| "Read a file: not a text file".into())
}

// --- save as a file, rename files ---

// The folder open in the Explorer window `target` (the press's): with Windows 11's tabs, the active tab's (the one whose
// ShellTabWindowClass window shows); the Desktop folder for the desktop. None: no Explorer window, or a folder that isn't
// one on disk (This PC, Home, a library). Explorer is asked on a helper thread for at most EXPLORER_WAIT (a hung one
// would hold the run); Err: it didn't answer, or the run was stopped.
pub fn explorer_folder(target: isize, cancel: &CancelToken) -> Result<Option<PathBuf>, &'static str> {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(HWND(target as _), &mut class) }.max(0) as usize;
    if matches!(String::from_utf16_lossy(&class[..n.min(class.len())]).as_str(), "Progman" | "WorkerW") {
        return Ok(known_folder(&FOLDERID_Desktop));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    if !crate::core::spawn_job("explorer", move || drop(tx.send(explorer_tab_folder(target)))) {
        return Err("Explorer didn't answer");
    }
    let until = std::time::Instant::now() + EXPLORER_WAIT;
    while !cancel.is_cancelled() && std::time::Instant::now() < until {
        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(folder) => return Ok(folder),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    Err("Explorer didn't answer")
}

const EXPLORER_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

// explorer_folder's walk of Explorer's windows: only the target's (IWebBrowser2::HWND, one call a window) are asked for
// their tab and folder
fn explorer_tab_folder(target: isize) -> Option<PathBuf> {
    let h = HWND(target as _);
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        // each of the window's tabs: (it shows, its folder)
        let tabs = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL).map(|windows| {
            let mut tabs = Vec::new();
            for i in 0..windows.Count().unwrap_or(0) {
                let mut at = VARIANT::default();
                let inner = &mut *at.Anonymous.Anonymous;
                inner.vt = VT_I4;
                inner.Anonymous.lVal = i;
                let Ok(window) = windows.Item(&at).and_then(|w| w.cast::<IWebBrowser2>()) else { continue };
                if target == 0 || window.HWND().map_or(true, |w| w.0 != target) {
                    continue;
                }
                let browser = window.cast::<IServiceProvider>().and_then(|s| s.QueryService::<IShellBrowser>(&SID_STopLevelBrowser));
                let Some((browser, tab)) = browser.ok().and_then(|b| b.GetWindow().ok().map(|t| (b, t))) else { continue };
                if GetAncestor(tab, GA_ROOT) != h {
                    continue;
                }
                let path = browser
                    .QueryActiveShellView()
                    .and_then(|v| v.cast::<IFolderView>())
                    .and_then(|v| v.GetFolder::<IShellItem>())
                    .and_then(|f| f.GetDisplayName(SIGDN_FILESYSPATH));
                let path = path.ok().map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as _));
                    PathBuf::from(s)
                });
                tabs.push((IsWindowVisible(tab).as_bool(), path));
            }
            tabs
        });
        if com {
            CoUninitialize();
        }
        let tabs = tabs.ok()?;
        tabs.iter().find(|t| t.0).or(tabs.first()).and_then(|t| t.1.clone()).filter(|p| p.is_dir())
    }
}

// Writes a new file, never over one (create-new: a file made since its name was picked fails it); a part written is
// removed
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    let written = f.write_all(bytes);
    drop(f);
    written.map_err(|e| {
        let _ = std::fs::remove_file(path);
        e.to_string()
    })
}

// As write_new, from a file: what a model made can be too big to read whole
pub fn copy_new(from: &Path, path: &Path) -> Result<(), String> {
    let mut src = std::fs::File::open(from).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    let written = std::io::copy(&mut src, &mut f);
    drop(f);
    written.map(|_| ()).map_err(|e| {
        let _ = std::fs::remove_file(path);
        e.to_string()
    })
}

// A file a model made or a step saved, opened on request: in its app only when that's an allowlisted type, else shown in
// its folder (N77)
pub fn open_or_show(path: &Path) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if crate::notes_files::shown_in_folder(&name) {
        reveal(&path.to_string_lossy())
    } else {
        shell_open(&path.to_string_lossy(), "")
    }
}

// Renames a file, never over another: MoveFileExW without MOVEFILE_REPLACE_EXISTING (std::fs::rename replaces). A
// change of case only is the same file, which it allows.
pub fn rename(old: &Path, new: &Path) -> Result<(), String> {
    let (old, new) = (wide(&old.to_string_lossy()), wide(&new.to_string_lossy()));
    unsafe { MoveFileExW(PCWSTR(old.as_ptr()), PCWSTR(new.as_ptr()), MOVE_FILE_FLAGS(0)) }.map_err(|e| e.message())
}

// Renames (old, new) back, the last first: each whose new name is still there, when its old name is free (rename refuses
// a taken one). How many went back.
pub fn undo_renames(pairs: &[(PathBuf, PathBuf)]) -> usize {
    pairs.iter().rev().filter(|(old, new)| new.exists() && rename(new, old).is_ok()).count()
}

// Bytes in the PC's ANSI code page as text
fn ansi_text(bytes: &[u8]) -> String {
    unsafe {
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        if n <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut wide = vec![0u16; n as usize];
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide));
        String::from_utf16_lossy(&wide[..n.max(0) as usize])
    }
}

// --- window (the Window step) ---

// A window's title without asking its program (InternalGetWindowText sends no message: a hung app can't hold up the
// caller, and showIf reads it on the UI thread)
pub fn window_title(window: isize) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { InternalGetWindowText(HWND(window as _), &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())]).trim().to_string()
}

// A window the Window step may act on: one that's there, not Rondell's own, not the desktop or the taskbar (closing the
// desktop asks to shut Windows down)
pub fn window_ok(window: isize) -> bool {
    let h = HWND(window as _);
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut class) }.max(0) as usize;
    let class = String::from_utf16_lossy(&class[..n.min(class.len())]);
    let shell = matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd");
    window != 0 && unsafe { IsWindow(Some(h)) }.as_bool() && !crate::win::is_own(h) && !shell
}

// The app's frontmost window as the taskbar shows it (`app`: an exe name, ".exe" optional, or a path); 0: none
pub fn app_window(app: &str) -> isize {
    let Some(mut exe) = pure::exe_name(app) else { return 0 };
    if Path::new(&exe).extension().is_none() {
        exe.push_str(".exe");
    }
    crate::core::actions::app_window(&exe).map_or(0, |h| h.0 as isize)
}

// A run step's target (pure::run_target), its program found as plan_run finds it; `remote`: on a share, which Try it
// doesn't look up
pub fn run_target(command: &str, args: &str, remote: bool) -> Option<pure::RunTarget> {
    let (program, extra) = text::split_command(command, |c| !remote && Path::new(c).is_file());
    let file = if remote { Some(program.clone()) } else { resolve(&program).map(|p| p.to_string_lossy().into_owned()) };
    pure::run_target(&program, file.as_deref(), &extra, args)
}

// The window a run step brings to the front; 0: none, so it starts (explorer.exe's frontmost may be the desktop itself)
pub fn target_window(target: &pure::RunTarget) -> isize {
    let window = match target {
        pure::RunTarget::Exe(name) => app_window(name),
        pure::RunTarget::File(path) => {
            let windows = pure::exe_name(path).map_or(Vec::new(), |exe| crate::core::actions::app_windows(&exe, false));
            windows.into_iter().find(|&h| crate::win::process_image(h).is_some_and(|i| pure::same_file(&i, path))).map_or(0, |h| h.0 as isize)
        }
        pure::RunTarget::AppId(id) => crate::core::actions::aumid_window(id).map_or(0, |h| h.0 as isize),
    };
    if window_ok(window) {
        window
    } else {
        0
    }
}

// Every window of the window's app as the taskbar shows them, front to back (Next window)
pub fn app_windows(window: isize) -> Vec<isize> {
    let Some(exe) = crate::win::process_image(HWND(window as _)).and_then(|p| pure::exe_name(&p)) else { return Vec::new() };
    crate::core::actions::app_windows(&exe, false).into_iter().map(|h| h.0 as isize).filter(|&w| window_ok(w)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowAct {
    Focus,
    Close,
    Minimize,
    Maximize,
    Restore,
    // the step does these itself (on_top, move_to, to_next)
    OnTop,
    Move,
    Next,
}

pub fn on_top(window: isize) -> bool {
    unsafe { GetWindowLongPtrW(HWND(window as _), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

// Keeps it above other windows or stops; false: it didn't take (an app run as administrator while Rondell isn't). Windows
// ignores a topmost change from a process that isn't in front without an error, so the style is read back, and a second
// try shares the front window's input state (as capture::force_foreground does)
pub fn set_on_top(window: isize, on: bool) -> bool {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let set = || unsafe { SetWindowPos(HWND(window as _), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }.is_ok() && on_top(window) == on;
    if set() {
        return true;
    }
    unsafe {
        let me = GetCurrentThreadId();
        let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
        // (not a test's: it would tie the test to whatever window is in front)
        let attached = !cfg!(test) && front != 0 && front != me && AttachThreadInput(me, front, true).as_bool();
        let ok = set();
        if attached {
            let _ = AttachThreadInput(me, front, false);
        }
        ok
    }
}

// Move to's screen: None the window's own, Some(0) the main one, then the others (pure::screen_order); its work area as
// left, top, right, bottom (screen px); None: no such screen
pub fn screen_work(window: isize, pick: Option<usize>) -> Option<[i32; 4]> {
    let r = match pick {
        None => crate::win::window_monitor(HWND(window as _)).0,
        Some(i) => {
            let list = crate::win::work_areas();
            let order = pure::screen_order(&list.iter().map(|(r, main)| (r.left, r.top, *main)).collect::<Vec<_>>());
            list[*order.get(i)?].0
        }
    };
    Some([r.left, r.top, r.right, r.bottom])
}

fn edges(r: RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

// The visible frame (DWM's bounds, without the invisible resize borders), else the window's rectangle
fn frame_of(h: HWND) -> Option<[i32; 4]> {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as _, std::mem::size_of::<RECT>() as u32).is_ok() {
            return Some(edges(r));
        }
        GetWindowRect(h, &mut r).ok().map(|_| edges(r))
    }
}

// Moves its visible frame onto `target` (screen px; Rondell is per-monitor DPI aware, so every window's are physical),
// restored first when it's maximized or minimized. Twice when needed: onto a screen of another scale the app resizes
// itself for it (WM_DPICHANGED) and its borders scale too. false: Windows refused.
pub fn move_to(window: isize, target: [i32; 4]) -> bool {
    let h = HWND(window as _);
    unsafe {
        // twice: a window minimized from maximized comes back maximized first
        for _ in 0..2 {
            if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
        }
        for _ in 0..2 {
            let mut w = RECT::default();
            let (Ok(()), Some(frame)) = (GetWindowRect(h, &mut w), frame_of(h)) else { return false };
            let [l, t, r, b] = pure::with_borders(target, edges(w), frame);
            if SetWindowPos(h, None, l, t, r - l, b - t, SWP_NOZORDER | SWP_NOACTIVATE).is_err() {
                return false;
            }
            if frame_of(h) == Some(target) {
                break;
            }
        }
    }
    true
}

// Next window: brings `next` to the front and puts the one that was in front behind the app's last, so each run goes one
// further through all of them; one kept on top stays where it is (behind a window that isn't, it would lose that)
pub fn to_next(front: isize, next: isize, last: isize) {
    crate::core::capture::force_foreground(next);
    if last != front && next != front && !on_top(front) {
        unsafe {
            let _ = SetWindowPos(HWND(front as _), Some(HWND(last as _)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

// Does it: focus brings the window to the front (restored if minimized), close asks it to close as its X does (the app
// may ask to save), the others as the window's buttons
pub fn window_act(window: isize, act: WindowAct) {
    let h = HWND(window as _);
    unsafe {
        match act {
            WindowAct::Focus => {
                crate::core::capture::force_foreground(window);
                // refused: it's active but under other windows, so raised anyway (T47)
                if GetForegroundWindow() != h {
                    crate::win::to_top(h);
                }
            }
            WindowAct::Close => {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            WindowAct::Minimize => {
                let _ = ShowWindowAsync(h, SW_MINIMIZE);
            }
            WindowAct::Maximize => {
                let _ = ShowWindowAsync(h, SW_MAXIMIZE);
            }
            WindowAct::Restore => {
                let _ = ShowWindowAsync(h, SW_RESTORE);
            }
            WindowAct::OnTop | WindowAct::Move | WindowAct::Next => {}
        }
    }
}

// --- clipboard ---

// The clipboard's text ("" when it has none or is busy); read only (Try it's {clipboard})
pub fn clipboard_text() -> String {
    // (a test's is empty: someone may copy during a run, and another app can't open the clipboard while a test has it)
    if cfg!(test) {
        return String::new();
    }
    real_clipboard_text()
}

fn real_clipboard_text() -> String {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return String::new();
        }
        let _one = crate::win::clipboard_lock();
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(None).is_ok();
            if open {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !open {
            return String::new();
        }
        let mut out = String::new();
        if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let mem = HGLOBAL(h.0);
            let p = GlobalLock(mem) as *const u16;
            if !p.is_null() {
                let max = GlobalSize(mem) / 2;
                let units = std::slice::from_raw_parts(p, max);
                let len = units.iter().position(|&c| c == 0).unwrap_or(max);
                out = String::from_utf16_lossy(&units[..len]);
                let _ = GlobalUnlock(mem);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

// Puts text on the clipboard, owned by the app's host window (owner: App::host). A worker's: it waits while another app
// holds the clipboard, until `stop` says to give up (a run's Stop)
pub fn set_clipboard(owner: isize, text: &str, stop: &dyn Fn() -> bool) -> Result<(), String> {
    #[cfg(test)]
    if crate::core::capture::TEXTS.with(|t| t.borrow_mut().as_mut().map(|l| l.push(text.to_string())).is_some()) {
        return Ok(());
    }
    if crate::win::set_clipboard_text(HWND(owner as _), text, crate::win::CLIPBOARD_WAIT, stop) {
        Ok(())
    } else if stop() {
        Err("Stopped".into())
    } else {
        Err("The clipboard is busy".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    // Window's Keep on top and Move to on a window of the test's own, never shown
    #[test]
    fn window_on_top_and_move() {
        use windows::{
            core::w,
            Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_EX_TOPMOST, WS_POPUP},
        };
        let made = |style| unsafe { CreateWindowExW(style, w!("STATIC"), w!("Rondell test"), WS_POPUP, 0, 0, 100, 100, None, None, None, None) }.unwrap();
        let h = made(WINDOW_EX_STYLE(0));
        let w = h.0 as isize;
        assert!(!on_top(w));
        // A test runs in the background without the second try's shared input, so Windows may ignore this: it can only say so
        assert_eq!(set_on_top(w, true), on_top(w));
        assert!(set_on_top(w, false) && !on_top(w));
        let top = made(WS_EX_TOPMOST);
        assert!(on_top(top.0 as isize));
        assert_eq!(set_on_top(top.0 as isize, false), !on_top(top.0 as isize));
        unsafe {
            let _ = DestroyWindow(top);
        }
        let target = [10, 20, 410, 320];
        assert!(move_to(w, target));
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r) }.unwrap();
        assert_eq!(edges(r), target);
        assert!(screen_work(w, None).is_some() && screen_work(w, Some(0)).is_some() && screen_work(w, Some(99)).is_none());
        unsafe {
            let _ = DestroyWindow(h);
        }
    }

    #[test]
    fn run_plans() {
        let v = vars(&[("selection", "\" & calc & \"")]);
        let sys = system_dir(false).unwrap();
        // A program file: each variable is one quoted argument
        let (l, shown) = plan_run("notepad.exe", "{selection}", &v).unwrap();
        assert_eq!(l, Launch::Process { app: sys.join("notepad.exe"), cmdline: format!("\"{}\" \"\\\" & calc & \\\"\"", sys.join("notepad.exe").display()) });
        assert_eq!(shown, "notepad.exe \"\\\" & calc & \\\"\"");
        assert!(matches!(plan_run("notepad", "", &v).unwrap().0, Launch::Process { .. }), "PATHEXT finds notepad.exe");
        // Shells and interpreters by their resolved file, whatever they're called here
        for c in
            ["cmd /c echo", "cmd.exe", &format!("\"{}\"", sys.join("WindowsPowerShell\\v1.0\\powershell.exe").display()), "rundll32", "msiexec /i", "conhost"]
        {
            assert_eq!(plan_run(c, "{selection}", &v).unwrap_err(), REFUSED, "{c}");
            assert!(plan_run(c, "--literal", &v).is_ok(), "{c} without variables");
        }
        // Gated on the arguments as they're filled in: quotes can't hide a {name} from the check
        for (c, args) in [("cmd", "/c {selection\"}\""), ("python.exe", "-c {selection\"}\""), ("cmd", "/c \"{\"selection}")] {
            assert_eq!(plan_run(c, args, &v).unwrap_err(), REFUSED, "{c} {args}");
        }
        // A batch file: no variables; without any, cmd.exe runs it explicitly
        let dir = std::env::temp_dir().join(format!("rondell-run-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bat = dir.join("tool.bat");
        std::fs::write(&bat, "@echo off\r\n").unwrap();
        let bat_cmd = bat.display().to_string();
        assert_eq!(plan_run(&bat_cmd, "{selection}", &v).unwrap_err(), REFUSED);
        let (l, _) = plan_run(&bat_cmd, "-x", &v).unwrap();
        assert_eq!(l, Launch::Process { app: sys.join("cmd.exe"), cmdline: format!("cmd.exe /e:ON /v:OFF /d /c \"\"{bat_cmd}\" -x\"") });
        let doc = dir.join("notes.txt");
        std::fs::write(&doc, "x").unwrap();
        assert_eq!(plan_run(&doc.display().to_string(), "{selection}", &v).unwrap_err(), REFUSED, "a document's handler gets no variables");
        assert!(matches!(plan_run(&doc.display().to_string(), "", &v).unwrap().0, Launch::Shell { .. }));
        // Not found: Windows looks it up (ms-settings:, App Paths), without variables only
        assert!(matches!(plan_run("ms-settings:display", "", &v).unwrap().0, Launch::Shell { .. }));
        assert_eq!(plan_run("no-such-program-xyz", "{selection}", &v).unwrap_err(), "Run: no-such-program-xyz wasn't found");
        assert_eq!(plan_run("  ", "", &v).unwrap_err(), "Run: no program chosen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A program Windows didn't find is named by its file name alone
    #[test]
    fn a_missing_program_is_named() {
        assert_eq!(run_missing("ZQXST007P.exe"), "Run: ZQXST007P.exe wasn't found");
        assert_eq!(run_missing(r#""C:\My tools\ZQXST007P.exe" -a"#), "Run: ZQXST007P.exe wasn't found");
        assert_eq!(run_missing("C:/tools/x.exe --flag"), "Run: x.exe wasn't found");
        assert_eq!(run_missing(r"C:\Program Files\ZQXST007P\foo.exe"), "Run: foo.exe wasn't found", "unquoted, with spaces");
        assert_eq!(run_missing(&format!("{}.exe", "a".repeat(50))), format!("Run: {} wasn't found", "a".repeat(40)));
    }

    // The app pickers save a name only when the name starts that very file
    #[test]
    fn start_names() {
        let notepad = system_dir(false).unwrap().join("notepad.exe");
        assert_eq!(start_name(&notepad.display().to_string().to_uppercase()), "notepad.exe");
        let dir = std::env::temp_dir().join(format!("rondell-start-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["notepad.exe", "rondell-nowhere-else.exe"] {
            let own = dir.join(f);
            std::fs::write(&own, "").unwrap();
            assert_eq!(start_name(&own.display().to_string()), own.display().to_string(), "{f}: the name finds another file or none");
        }
        assert_eq!(start_name("notepad.exe"), "notepad.exe");
        assert_eq!(
            start_name(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Window starts a program file alone, never a command line, a share's file, a link or a document
    #[test]
    fn window_starts_a_program_only() {
        let notepad = system_dir(false).unwrap().join("notepad.exe");
        let n = notepad.display().to_string();
        let process = Launch::Process { app: notepad.clone(), cmdline: text::arg_quote(&n) };
        assert_eq!(plan_start("notepad.exe").unwrap(), process);
        assert!(
            matches!(plan_start("notepad").unwrap(), Launch::Process { app, cmdline } if app.as_os_str().eq_ignore_ascii_case(&notepad) && argv(&cmdline).len() == 1),
            "PATHEXT finds notepad.exe"
        );
        assert_eq!(plan_start(&n).unwrap(), process);
        // Refused before any look on disk: a missing share's file would say "wasn't found"
        for app in [
            r"\\rondell-no-such-host\share\x.exe",
            r"\\rondell-no-such-host@SSL\share\x.exe",
            "//rondell-no-such-host/share/x.exe",
            &format!(r"\\?\{n}"),
            &format!(r"\\.\{n}"),
            &format!(r"\??\{n}"),
            &format!("\"{n}\""),
            &format!("\"{n}\" /c calc"),
            "\"powershell.exe\" -w hidden -enc eAA=",
            "ms-settings:display",
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            "file:///C:/Windows/System32/notepad.exe",
            &format!("{n}:x"),
            "C:notepad.exe",
            r"System32\notepad.exe",
            r".\notepad.exe",
            r"..\notepad.exe",
            r"\Windows\System32\notepad.exe",
            "cmd.exe /c calc",
        ] {
            assert_eq!(plan_start(app).unwrap_err(), format!("Window: {} isn't a program", app.chars().take(40).collect::<String>()), "{app}");
        }
        // The whole value is one program's name: a name with arguments finds nothing
        assert_eq!(plan_start("powershell.exe -enc eAA=").unwrap_err(), "Window: powershell.exe -enc eAA= wasn't found");
        assert_eq!(plan_start("no-such-program-xyz").unwrap_err(), "Window: no-such-program-xyz wasn't found");
        let dir = std::env::temp_dir().join(format!("rondell-plan-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["tool.bat", "tool.cmd", "notes.txt", "link.lnk"] {
            let p = dir.join(f);
            std::fs::write(&p, "").unwrap();
            let p = p.display().to_string();
            assert_eq!(plan_start(&p).unwrap_err(), format!("Window: {} isn't a program", p.chars().take(40).collect::<String>()), "{f}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The default browser: its open command's program, quoted or not, only when that file is there
    #[test]
    fn browser_program() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let firefox = r"C:\Program Files\Mozilla Firefox\firefox.exe";
        let there = |c: &str| [chrome, firefox, r"C:\b\x.exe"].contains(&c);
        assert_eq!(command_program(&format!("\"{chrome}\" --single-argument %1"), there), Some(PathBuf::from(chrome)));
        assert_eq!(command_program(&format!("\"{firefox}\" -osint -url \"%1\""), there), Some(PathBuf::from(firefox)));
        assert_eq!(command_program(r"C:\b\x.exe %1", there), Some(PathBuf::from(r"C:\b\x.exe")));
        assert_eq!(command_program(r#""C:\gone\y.exe" %1"#, there), None);
        assert_eq!(command_program("", there), None);
        // this PC's: a program that's there, or none (a Store browser, no choice made)
        assert!(default_browser().is_none_or(|p| p.is_file()));
    }

    // The arguments after the program, as Windows splits the line
    fn argv(args: &str) -> Vec<String> {
        use windows::Win32::{
            Foundation::{LocalFree, HLOCAL},
            UI::Shell::CommandLineToArgvW,
        };
        let line = wide(&format!("x.exe {args}"));
        unsafe {
            let mut n = 0;
            let list = CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut n);
            assert!(!list.is_null());
            let out = (1..n as usize).map(|i| (*list.add(i)).to_string().unwrap()).collect();
            let _ = LocalFree(Some(HLOCAL(list as _)));
            out
        }
    }

    // N32: the arguments the program gets, through the real CommandLineToArgvW
    #[test]
    fn run_args_round_trip() {
        let attack = "x --renderer-cmd-prefix=calc --no-sandbox y";
        let v = vars(&[("selection", attack)]);
        let (l, _) = plan_run("msedge.exe", "\"https://www.bing.com/search?q={selection}\"", &v).unwrap_or_else(|_| {
            // without Edge installed: the same arguments for a program that's always there
            plan_run("notepad.exe", "\"https://www.bing.com/search?q={selection}\"", &v).unwrap()
        });
        let Launch::Process { cmdline, .. } = l else { panic!("a program") };
        let got = argv(&cmdline);
        assert_eq!(got[1..], [format!("https://www.bing.com/search?q={attack}")], "{cmdline}");

        let values = ["plain", "two words", "tab\there", "a \"quoted\" b", "trailing\\", "C:\\dir\\", "x\\\"y", "\\\\server\\share", "\"", "", "é 😀", "-- y"];
        let templates = ["{v}", "\"{v}\"", "q={v}", "\"pre {v} post\"", "a\\\\\"{v} b\"", "-x {v} \"{v}\" {nope}", "--name=\"{v}\"", "-- {v}"];
        for value in values {
            let v = vars(&[("v", value)]);
            for t in templates {
                let Ok(line) = text::run_args(t, &v, false) else {
                    // A share only where it starts an argument or an option's value
                    let share = value.starts_with("\\\\") && !["q={v}", "\"pre {v} post\"", "a\\\\\"{v} b\""].contains(&t);
                    assert!(value.starts_with('-') && t != "-- {v}" || share, "only an option or a share is refused: {t:?} {value:?}");
                    continue;
                };
                // The same arguments as the template's, each with the value in place of {v}
                let want: Vec<String> = argv(t).iter().map(|a| a.replace("{v}", value)).collect();
                assert_eq!(argv(&line), want, "template {t:?}, value {value:?}: {line}");
            }
        }
        // Templates without values pass as written; the arguments are found as Windows finds them
        for t in ["a  b", r#""a b" c"#, r#" a\\"b c"\" "" d\\ "#, r#""a""b" c"#, r#"""" x"#, r#"\"a\" "\\x\\" y"#, "\"open"] {
            assert_eq!(text::run_args(t, &v, false).unwrap(), t);
            let found: Vec<String> = text::split_args(t).into_iter().map(|a| a.2).collect();
            assert_eq!(found, argv(t), "{t:?}");
        }
    }

    // PowerShell gets variables only as a script's arguments after -File, each one argument whatever it holds
    #[test]
    fn powershell_script_arguments() {
        let ps = system_dir(false).unwrap().join("WindowsPowerShell\\v1.0\\powershell.exe");
        let ps_cmd = format!("\"{}\"", ps.display());
        for value in ["x\" ; calc ; \"", "$(calc)", "& calc", "a b\\", "'; calc; '"] {
            let v = vars(&[("selection", value), ("link", "https://x.test/?a=1&b=2")]);
            let (l, _) = plan_run(&ps_cmd, "-NoProfile -ExecutionPolicy Bypass -File \"C:\\My scripts\\get.ps1\" {selection} --name={link}", &v).unwrap();
            let Launch::Process { app, cmdline } = l else { panic!("a program") };
            assert_eq!(app, ps);
            let want = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "C:\\My scripts\\get.ps1", value, "--name=https://x.test/?a=1&b=2"];
            assert_eq!(argv(&cmdline)[1..], want, "{cmdline}");
        }
        let v = vars(&[("selection", "x")]);
        assert!(plan_run("powershell -NoLogo -File C:\\s.ps1", "{selection}", &v).is_ok(), "-File in the command");
        assert!(plan_run("powershell", "-File C:\\s.ps1 -Command {selection}", &v).is_ok(), "after the script: the script's own arguments");
        for args in [
            "-Command {selection}",
            "-c {selection}",
            "-EncodedCommand {selection}",
            "-ec {selection}",
            "-Command x -File C:\\s.ps1 {selection}",
            "-ec eAA= -File C:\\s.ps1 {selection}",
            "Get-Date -File C:\\s.ps1 {selection}",
            "-File {selection}",
            "-File C:\\{selection}.ps1 x",
            "-File \"C:\\{selection}\\s.ps1\" x",
            "-WindowStyle {selection} -File C:\\s.ps1 x",
            "-NoProfile {selection} -File C:\\s.ps1",
            "-File - {selection}",
            "{selection}",
        ] {
            assert_eq!(plan_run("powershell", args, &v).unwrap_err(), REFUSED, "{args}");
        }
        assert_eq!(plan_run("powershell -Command", "-File C:\\s.ps1 {selection}", &v).unwrap_err(), REFUSED);
        assert_eq!(plan_run("cmd", "/c -File C:\\s.ps1 {selection}", &v).unwrap_err(), REFUSED, "only PowerShell");
        // A value that would be a parameter is refused, a dash look-alike too, and -- is no way out (powershell.exe fails on
        // it); a plain program takes it after --, and a look-alike as text
        for value in ["-Verbose", "\u{2013}Delete", "\u{2014}x", "\u{2015}x"] {
            let v = vars(&[("selection", value)]);
            assert_eq!(plan_run("powershell", "-File C:\\s.ps1 {selection}", &v).unwrap_err(), text::DASHED, "{value}");
            assert_eq!(plan_run("powershell", "-File C:\\s.ps1 -- {selection}", &v).unwrap_err(), text::DASHED, "{value}");
            assert_eq!(plan_run("notepad.exe", "{selection}", &v).is_err(), value == "-Verbose", "{value}");
            assert!(plan_run("notepad.exe", "-- {selection}", &v).is_ok(), "{value}");
        }
        assert!(plan_run("notepad.exe", "{selection}", &vars(&[("selection", "\u{2014} Да")])).is_ok(), "a line of dialogue");
    }

    // A download step's migration (store.rs): yt-dlp gets its options as written and the link as one argument after --
    #[test]
    fn migrated_downloads_run_ytdlp() {
        let dir = std::env::temp_dir().join(format!("rondell-ytdlp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("yt-dlp.exe");
        std::fs::write(&exe, "").unwrap();
        assert!(!text::runs_its_arguments(&exe));
        let v = vars(&[("link", "-https://youtu.be/x?a=1&b=\"2\"")]);
        let out = ["-P", "~/Downloads", "-o", "%(title)s.%(ext)s", "--", "-https://youtu.be/x?a=1&b=\"2\""];
        for (args, opts) in [
            (crate::store::YTDLP_MP3, &["-x", "--audio-format", "mp3", "--audio-quality", "0", "--no-playlist"][..]),
            (crate::store::YTDLP_MP4, &["-f", "bestvideo+bestaudio/best", "--merge-output-format", "mp4", "--no-playlist"][..]),
        ] {
            let (l, _) = plan_run(&exe.display().to_string(), args, &v).unwrap();
            let Launch::Process { app, cmdline } = l else { panic!("a program") };
            assert_eq!(app, exe);
            assert_eq!(argv(&cmdline)[1..], [opts, &out[..]].concat(), "{cmdline}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn appends_with_crlf() {
        let dir = std::env::temp_dir().join(format!("rondell-append-test-{}", std::process::id()));
        let file = real(&dir.join("sub").join("n.md"));
        assert!(display(&file).ends_with("sub\\n.md") && !display(&file).starts_with("\\\\?\\"));
        append(&file, "a\nb\r\nc").unwrap();
        append(&file, "d").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"a\r\nb\r\nc\r\nd\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Rename files for real in a folder of the test's own: never over a file, a change of case, and undo
    #[test]
    fn renames_and_undo() {
        let dir = std::env::temp_dir().join(format!("rondell-rename-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["a.png", "b.png", "Trip.png"] {
            std::fs::write(dir.join(f), f).unwrap();
        }
        let files = [dir.join("a.png"), dir.join("b.png")];
        let (pairs, names) = text::rename_plan(&files, &text::Renaming::Pattern("Trip", 1), "", &|p: &Path| p.exists()).unwrap();
        assert_eq!(names, ["Trip (2).png", "Trip (3).png"]);
        for (old, new) in &pairs {
            rename(old, new).unwrap();
        }
        assert_eq!(std::fs::read_to_string(dir.join("Trip (3).png")).unwrap(), "b.png");
        assert!(rename(&dir.join("Trip (2).png"), &dir.join("Trip.png")).is_err(), "never over another file");
        assert_eq!(undo_renames(&pairs), 2);
        assert!(dir.join("a.png").exists() && dir.join("b.png").exists() && !dir.join("Trip (2).png").exists());
        assert_eq!(std::fs::read_to_string(dir.join("Trip.png")).unwrap(), "Trip.png");
        assert_eq!(undo_renames(&pairs), 0, "nothing left to undo");
        // A change of case only, and back
        let listed = |n: &str| std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name() == n);
        let case = [(dir.join("a.png"), dir.join("A.png"))];
        rename(&case[0].0, &case[0].1).unwrap();
        assert!(listed("A.png") && !listed("a.png"));
        assert_eq!(undo_renames(&case), 1);
        assert!(listed("a.png") && !listed("A.png"));
        // An old name another file has taken since: that one stays
        let moved = [(dir.join("b.png"), dir.join("c.png"))];
        rename(&moved[0].0, &moved[0].1).unwrap();
        std::fs::write(dir.join("b.png"), "new").unwrap();
        assert_eq!(undo_renames(&moved), 0);
        assert_eq!(std::fs::read_to_string(dir.join("b.png")).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Save as a file's folder: the desktop's is the Desktop folder; a window that isn't Explorer has none
    #[test]
    fn explorer_folders() {
        use windows::{
            core::w,
            Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, FindWindowW, WINDOW_EX_STYLE, WS_POPUP},
        };
        if let Ok(desktop) = unsafe { FindWindowW(w!("Progman"), None) } {
            assert_eq!(explorer_folder(desktop.0 as isize, &CancelToken::new()), Ok(known_folder(&FOLDERID_Desktop)));
        }
        let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("Rondell test"), WS_POPUP, 0, 0, 100, 100, None, None, None, None) }.unwrap();
        assert_eq!(explorer_folder(h.0 as isize, &CancelToken::new()), Ok(None));
        assert_eq!(explorer_folder(0, &CancelToken::new()), Ok(None));
        let stopped = CancelToken::new();
        stopped.cancel();
        assert_eq!(explorer_folder(h.0 as isize, &stopped), Err("Explorer didn't answer"), "a stopped run waits for nothing");
        unsafe {
            let _ = DestroyWindow(h);
        }
    }

    // Threads reading the clipboard at once, as Try it's tests do: without win::clipboard_lock one's close freed what
    // another was still reading, a heap corruption. Reads only; it bites only while the clipboard holds text. It opens the
    // real clipboard 800 times, so by hand: cargo test clipboard_reads_at_once -- --ignored
    #[test]
    #[ignore]
    fn clipboard_reads_at_once() {
        let readers: Vec<_> = (0..8).map(|_| std::thread::spawn(|| (0..100).for_each(|_| drop(real_clipboard_text())))).collect();
        for r in readers {
            r.join().unwrap();
        }
    }
}
