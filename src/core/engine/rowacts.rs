// A Find files row's actions on its file (the list Ctrl+K or a right click opens): Open with…, Copy file, Rename, Delete
// to the Recycle Bin and its undo, Windows' own menu (shellmenu.rs). Each runs on a worker (core/mod.rs) on the path App
// resolved itself (N55) and answers the bar with the `row-act` command: {cmd, act, path, ok: true, …} or {…, ok: false,
// why}. Open with… and the menu never run for a program (row_acts, N54); nothing here logs a name or a path (N52).
use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};

use serde_json::{json, Value};
use windows::{
    core::{implement, ComObject, Ref, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Foundation::{GlobalFree, ERROR_CANCELLED, HANDLE, HWND},
        Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetDriveTypeW, GetFinalPathNameByHandleW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, MoveFileExW,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE, GETFINALPATHNAMEBYHANDLE_FLAGS, MOVE_FILE_FLAGS, VOLUME_NAME_DOS,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_HDROP, DROPEFFECT_COPY},
            Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD},
        },
        UI::Shell::{
            BHID_EnumItems, FOLDERID_RecycleBinFolder, FileOperation, IEnumShellItems, IFileOperation, IFileOperationProgressSink,
            IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName, SHGetKnownFolderItem, SHOpenWithDialog, CFSTR_PREFERREDDROPEFFECT,
            DROPFILES, FILEOPERATION_FLAGS, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_NOERRORUI, FOF_RENAMEONCOLLISION,
            FOF_SILENT, FOF_WANTNUKEWARNING, KF_FLAG_DEFAULT, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OAIF_REGISTER_EXT, OPENASINFO, SIGDN_DESKTOPABSOLUTEPARSING,
        },
    },
};

use crate::core::{
    files::{self, rules},
    send, spawn_job, CoreMsg,
};

pub const PROGRAM: &str = "Not for a program";
const GONE: &str = "It's no longer there";
const EXISTS: &str = "A file with that name exists";
const BUSY: &str = "The clipboard is busy";
const NO_BIN: &str = "No Recycle Bin here: not deleted";
// GetDriveTypeW's fixed drive (Win32_System_WindowsProgramming isn't a feature)
const DRIVE_FIXED: u32 = 3;
// How Restore moves the file back: no progress, error or confirmation window (the bin's own Restore verb opens its
// progress window, which takes the foreground and so closes the bar), never over another file: one that took its place
// meanwhile keeps it, the restored one comes back beside it
const RESTORE_FLAGS: FILEOPERATION_FLAGS =
    FILEOPERATION_FLAGS(FOF_SILENT.0 | FOF_NOCONFIRMATION.0 | FOF_NOCONFIRMMKDIR.0 | FOF_NOERRORUI.0 | FOF_RENAMEONCOLLISION.0);

// Which of a row's actions may run on its file: Open with… and Windows' menu (its Open, Run as administrator) would start
// a program, shortcut, installer or script, so not for one (N54; rules::name_runs has .lnk and .url, and reads .exe as
// one); rename, delete, the copies and Show in folder always. The bar hides what's false; open_with and shellmenu::show
// refuse it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowActs {
    pub open_with: bool,
    pub menu: bool,
}

pub fn row_acts(path: &Path) -> RowActs {
    let starts = path.file_name().is_some_and(|n| rules::name_runs(&n.to_string_lossy()));
    RowActs { open_with: !starts, menu: !starts }
}

// Runs an act on a worker and answers the bar; `act` names it in the answer ("open-with", "copy-file", "rename",
// "delete", "menu")
pub fn later(act: &'static str, path: PathBuf, f: impl FnOnce(&Path) -> Result<Value, String> + Send + 'static) {
    let p = path.clone();
    if !spawn_job(act, move || answer(act, &p, f(&p))) {
        answer(act, &path, Err("Couldn't start".into()));
    }
}

// The bar's answer: {cmd: "row-act", act, path (none when there's no file), ok: true and what the act adds} or ok false
// with a short `why`
fn answer(act: &str, path: &Path, done: Result<Value, String>) {
    // Before the bar hears (a restore searches again): its folder's kept listing is gone, done or not (a restore that
    // failed may have put it back beside another; Windows' menu may have renamed or deleted it)
    if matches!(act, "rename" | "delete" | "restore" | "menu") {
        files::forget_listing();
    }
    let mut v = json!({"cmd": "row-act", "act": act});
    if !path.as_os_str().is_empty() {
        v["path"] = path.to_string_lossy().into();
    }
    match done {
        Ok(more) => {
            v["ok"] = true.into();
            for (k, x) in more.as_object().into_iter().flatten() {
                v[k] = x.clone();
            }
        }
        Err(why) => {
            v["ok"] = false.into();
            v["why"] = why.into();
        }
    }
    send(CoreMsg::Command(v));
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

// A worker's COM apartment for the shell, left when dropped (declared first, so the shell's objects go before it)
struct Com(bool);

impl Com {
    fn new() -> Self {
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

// A short reason for a failed act; its code goes to the log, never the file (N52)
fn why(act: &str, e: &windows::core::Error) -> String {
    let code = e.code().0 as u32;
    crate::log(&format!("row acts: {act} failed (0x{code:08X})"));
    match code {
        0x8007_0002 | 0x8007_0003 => GONE.into(),
        0x8007_0005 => "Access denied".into(),
        0x8007_0020 | 0x8007_0021 => "It's in use".into(),
        0x8007_0050 | 0x8007_00B7 => EXISTS.into(),
        _ => format!("Windows refused (0x{code:08X})"),
    }
}

// --- Open with… ---

// Windows' "How do you want to open this file?" for it; the app picked opens it (OAIF_EXEC). {picked}: false when closed
// without one.
pub fn open_with(path: &Path) -> Result<Value, String> {
    if !row_acts(path).open_with {
        return Err(PROGRAM.into());
    }
    let file = wide(path);
    let _com = Com::new();
    let info = OPENASINFO { pcszFile: PCWSTR(file.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC };
    match unsafe { SHOpenWithDialog(None, &info) } {
        Ok(()) => Ok(json!({"picked": true})),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(json!({"picked": false})),
        Err(e) => Err(why("open with", &e)),
    }
}

// --- Copy file ---

// The CF_HDROP block for one file: a DROPFILES header (its list right after it, wide) and the path, ended by two NULs
pub fn drop_files(path: &Path) -> Vec<u8> {
    let head = std::mem::size_of::<DROPFILES>();
    let mut b = vec![0u8; head];
    b[..4].copy_from_slice(&(head as u32).to_le_bytes());
    b[head - 4..].copy_from_slice(&1u32.to_le_bytes()); // fWide
    for u in path.as_os_str().encode_wide().chain([0, 0]) {
        b.extend(u.to_le_bytes());
    }
    b
}

// The formats of a file as Explorer's Copy puts it, for a Paste's own clipboard write (capture::paste_made)
pub fn file_formats(path: &Path) -> Vec<(u32, Vec<u8>)> {
    vec![(CF_HDROP.0 as u32, drop_files(path)), (unsafe { RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) }, DROPEFFECT_COPY.0.to_le_bytes().to_vec())]
}

// The file on the clipboard as Explorer's Copy puts it (a paste in Explorer copies it), owned by the app's host window
pub fn copy_file(owner: isize, path: &Path) -> Result<Value, String> {
    if std::fs::symlink_metadata(path).is_err() {
        return Err(GONE.into());
    }
    let files = drop_files(path);
    let _one = crate::win::clipboard_lock();
    unsafe {
        // Another app may hold the clipboard for a moment
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(Some(HWND(owner as _))).is_ok();
            if open {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !open {
            return Err(BUSY.into());
        }
        let set = EmptyClipboard().is_ok()
            && put(CF_HDROP.0 as u32, &files)
            && put(RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT), &DROPEFFECT_COPY.0.to_le_bytes());
        let _ = CloseClipboard();
        if set {
            Ok(json!({}))
        } else {
            Err(BUSY.into())
        }
    }
}

// Bytes as one format's clipboard data (the clipboard is open; once set, it owns the memory)
unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
    let p = GlobalLock(mem) as *mut u8;
    if p.is_null() {
        let _ = GlobalFree(Some(mem));
        return false;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    let _ = GlobalUnlock(mem);
    let ok = SetClipboardData(format, Some(HANDLE(mem.0))).is_ok();
    if !ok {
        let _ = GlobalFree(Some(mem));
    }
    ok
}

// --- Rename ---

// Why a new name can't be a file's name as typed (None: it can): Windows drops a dot or space at the end, so that name
// would be another one
pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        return Some("The name is empty");
    }
    if name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c)) {
        return Some("A name can't hold < > : \" / \\ | ? *");
    }
    if name.ends_with(['.', ' ']) {
        return Some("A name can't end in a dot or a space");
    }
    if name.encode_utf16().count() > 255 {
        return Some("The name is too long");
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let numbered = |s: &str| ["COM", "LPT"].iter().any(|p| s.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n)));
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered(&stem) {
        return Some("Windows keeps that name for itself");
    }
    None
}

// Renames it in its folder, never over another file (a change of case only is the same file). {to: the new path, name}
pub fn rename(path: &Path, name: &str) -> Result<Value, String> {
    if let Some(p) = name_problem(name) {
        return Err(p.into());
    }
    let (Some(dir), Some(old)) = (path.parent(), path.file_name()) else { return Err(GONE.into()) };
    let to = dir.join(name);
    let done = json!({"to": to.to_string_lossy(), "name": name});
    if old.to_string_lossy() == name {
        return Ok(done);
    }
    if old.to_string_lossy().to_lowercase() != name.to_lowercase() && std::fs::symlink_metadata(&to).is_ok() {
        return Err(EXISTS.into());
    }
    let (from, new) = (wide(path), wide(&to));
    unsafe { MoveFileExW(PCWSTR(from.as_ptr()), PCWSTR(new.as_ptr()), MOVE_FILE_FLAGS(0)) }.map_err(|e| why("rename", &e))?;
    Ok(done)
}

// --- Delete to the Recycle Bin, and back ---

// The last file Delete sent to the Recycle Bin this session: where it was and its item in the bin (its parsing name)
#[derive(Debug, PartialEq)]
struct Deleted {
    path: PathBuf,
    item: String,
}

// What Ctrl+Z restores, and the ticket of the delete that last set it
struct Last {
    seq: u64,
    deleted: Option<Deleted>,
}

static LAST: Mutex<Last> = Mutex::new(Last { seq: 0, deleted: None });
static TICKETS: AtomicU64 = AtomicU64::new(1);

// A delete's place in the order the user asked for them, taken as the request comes (core thread), before its worker
// starts
pub fn ticket() -> u64 {
    TICKETS.fetch_add(1, Ordering::Relaxed)
}

// A finished delete reaches Ctrl+Z only when no later-asked one has finished yet: two on their own workers can finish
// in either order. It sets what Ctrl+Z restores, or clears it when it failed (Ctrl+Z never brings back an older file).
fn settle(last: &mut Last, seq: u64, done: Option<Deleted>) {
    if seq > last.seq {
        *last = Last { seq, deleted: done };
    }
}

// The root of a path as written, when it's a drive letter's or a volume's (`\\?\Volume{…}\`, a mount point's target);
// None for a share, a device or a relative path, which have no Recycle Bin. Asked before anything reads the path.
fn root_of(path: &Path) -> Option<String> {
    let Some(Component::Prefix(p)) = path.components().next() else { return None };
    if !path.has_root() {
        return None;
    }
    match p.kind() {
        Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some(format!("{}:\\", d as char)),
        Prefix::Verbatim(v) if v.to_string_lossy().starts_with("Volume{") => Some(format!("\\\\?\\{}\\", v.to_string_lossy())),
        _ => None,
    }
}

// Links followed at most from a path to its place (Windows stops at 63)
const HOPS: u32 = 16;

// Whether every part of the way to the path is on a fixed drive, read from its root down so no link is followed before
// its target is known: each link on the way (a junction, a symbolic link, a mount point) is read without following it
// (read_link) and its target walked the same way. A share is never reached: a target on one (only a symbolic link can
// point there), on a removable drive, relative or past HOPS refuses the delete. A part that isn't there ends the walk
// (the size read says it's gone); one that can't be read otherwise refuses it (it may be a link to a share).
fn local_all_the_way(path: &Path, hops: &mut u32) -> bool {
    let Some(root) = root_of(path) else { return false };
    let root: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
    if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
        return false;
    }
    let mut at = PathBuf::new();
    for part in path.components() {
        at.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        let m = match std::fs::symlink_metadata(&at) {
            Ok(m) => m,
            Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
        };
        if m.file_type().is_symlink() {
            *hops += 1;
            let Ok(to) = std::fs::read_link(&at) else { return false };
            if *hops > HOPS || !local_all_the_way(&to, hops) {
                return false;
            }
        }
    }
    true
}

// The file's place as Windows has it (GetFinalPathNameByHandleW: every link on the way followed), the file itself
// opened for its attributes only and not followed when it's a link (Delete takes the link, not what it points to)
fn final_path(path: &Path) -> Option<PathBuf> {
    let f = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)
        .ok()?;
    let mut buf = vec![0u16; 32_768];
    let n =
        unsafe { GetFinalPathNameByHandleW(HANDLE(f.as_raw_handle()), &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0)) }
            as usize;
    (n > 0 && n < buf.len()).then(|| PathBuf::from(OsString::from_wide(&buf[..n])))
}

// Where the bin rules and the shell are asked about a file: its final path when that's on a drive, written plainly
// (`\\?\E:\a` → `E:\a`); on a share (`\\?\UNC\…`) or of any other form there's no Recycle Bin: None
fn real_place(final_path: &Path) -> Option<PathBuf> {
    let Some(Component::Prefix(p)) = final_path.components().next() else { return None };
    let w: Vec<u16> = final_path.as_os_str().encode_wide().collect();
    match p.kind() {
        Prefix::VerbatimDisk(_) if final_path.has_root() => Some(PathBuf::from(OsString::from_wide(&w[4..]))),
        Prefix::Disk(_) if final_path.has_root() => Some(final_path.to_path_buf()),
        _ => None,
    }
}

// Whether the Recycle Bin takes a file of `size` bytes there. The shell's own decision can't be stopped: told "no
// confirmation", a file the bin won't take is deleted for good, and IFileOperationProgressSink::PreDeleteItem gets the
// same flags either way. So its rule is checked first, from what it reads: a fixed drive's volume with a bin
// (BitBucket\Volume\{guid}: none for one the bin hasn't set up), not set to delete at once (NukeOnDelete, the
// NoRecycleFiles policy), the file within the bin's size (MaxCapacity, MB; the RecycleBinSize policy's percent of the
// volume if lower)
fn bin_takes(path: &Path, size: u64) -> bool {
    let file = wide(path);
    let mut root = [0u16; 261];
    let mut volume = [0u16; 64];
    unsafe {
        if GetVolumePathNameW(PCWSTR(file.as_ptr()), &mut root).is_err() || GetDriveTypeW(PCWSTR(root.as_ptr())) != DRIVE_FIXED {
            return false;
        }
        if GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut volume).is_err() {
            return false;
        }
        let volume = String::from_utf16_lossy(&volume[..volume.iter().position(|&c| c == 0).unwrap_or(0)]);
        let Some(guid) = volume.find('{').map(|i| volume[i..].trim_end_matches('\\')) else { return false };
        let key = format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\{guid}");
        let Some(max_mb) = dword(HKEY_CURRENT_USER, &key, "MaxCapacity") else { return false };
        let policy = "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer";
        let off = dword(HKEY_CURRENT_USER, &key, "NukeOnDelete").is_some_and(|n| n != 0)
            || [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|&r| dword(r, policy, "NoRecycleFiles").is_some_and(|n| n != 0));
        let percent = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().find_map(|&r| dword(r, policy, "RecycleBinSize"));
        let mut total = 0u64;
        let _ = GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), None);
        !off && size <= bin_size(max_mb, percent, total)
    }
}

// The most the bin takes, in bytes: MaxCapacity in MB (counted as 10^6, the smaller reading), or the policy's percent of
// the volume when that's less
fn bin_size(max_mb: u32, percent: Option<u32>, volume: u64) -> u64 {
    let max = max_mb as u64 * 1_000_000;
    percent.map_or(max, |p| max.min(volume / 100 * p as u64))
}

fn dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name): (Vec<u16>, Vec<u16>) = (key.encode_utf16().chain(Some(0)).collect(), name.encode_utf16().chain(Some(0)).collect());
    let mut v = 0u32;
    let mut size = 4u32;
    unsafe { RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut size)) }
        .is_ok()
        .then_some(v)
}

fn take(p: PWSTR) -> String {
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s
}

fn parsing(item: &IShellItem) -> Option<String> {
    unsafe { item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }.ok().map(take)
}

// The operation's watch: the item a delete made in the Recycle Bin (none: the file was deleted for good), or the file a
// restore's move made
#[implement(IFileOperationProgressSink)]
struct BinItem(RefCell<Option<String>>);

impl IFileOperationProgressSink_Impl for BinItem_Impl {
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, done: HRESULT, recycled: Ref<IShellItem>) -> windows::core::Result<()> {
        if done.is_ok() {
            *self.0.borrow_mut() = recycled.as_ref().and_then(parsing);
        }
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, done: HRESULT, made: Ref<IShellItem>) -> windows::core::Result<()> {
        if done.is_ok() {
            *self.0.borrow_mut() = made.as_ref().and_then(parsing);
        }
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

// Sends it to the Recycle Bin at once, with no confirmation or shell UI, only when the bin of the drive it really is on
// takes it (local_all_the_way, real_place, bin_takes): never deleted for good. Should the shell still mean to,
// FOF_WANTNUKEWARNING makes it ask first, owned by the app's host window (`owner`, as copy_file's clipboard). Kept as
// the one Restore brings back when it's the last asked for (`seq`: ticket).
pub fn recycle(owner: isize, seq: u64, path: &Path) -> Result<Value, String> {
    let done = to_the_bin(owner, path);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match done {
        Ok(d) => {
            settle(&mut last, seq, Some(d));
            Ok(json!({}))
        }
        Err(e) => {
            settle(&mut last, seq, None);
            Err(e)
        }
    }
}

fn to_the_bin(owner: isize, path: &Path) -> Result<Deleted, String> {
    if !local_all_the_way(path, &mut 0) {
        return Err(NO_BIN.into());
    }
    let size = std::fs::symlink_metadata(path)
        .map_err(|e| {
            crate::log(&format!("row acts: delete: the file can't be read ({:?})", e.kind()));
            GONE.to_string()
        })?
        .len();
    let Some(real) = final_path(path).and_then(|f| real_place(&f)) else { return Err(NO_BIN.into()) };
    if !bin_takes(&real, size) {
        return Err(NO_BIN.into());
    }
    let file = wide(&real);
    let _com = Com::new();
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(file.as_ptr()), None::<&IBindCtx>).map_err(|_| GONE.to_string())?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(|e| why("delete", &e))?;
        let flags = FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT | FOF_NOERRORUI;
        op.SetOperationFlags(flags).map_err(|e| why("delete", &e))?;
        if owner != 0 {
            op.SetOwnerWindow(HWND(owner as _)).map_err(|e| why("delete", &e))?;
        }
        let watch = ComObject::new(BinItem(RefCell::new(None)));
        let sink: IFileOperationProgressSink = watch.to_interface();
        op.DeleteItem(&item, &sink).map_err(|e| why("delete", &e))?;
        op.PerformOperations().map_err(|e| why("delete", &e))?;
        let Some(item) = watch.0.borrow_mut().take() else {
            if std::fs::symlink_metadata(path).is_ok() {
                return Err("Not deleted".into());
            }
            crate::log("row acts: a delete went past the Recycle Bin");
            return Err("Deleted for good: the Recycle Bin didn't take it".into());
        };
        Ok(Deleted { path: path.to_path_buf(), item })
    }
}

// Ctrl+Z in the bar: the last file Delete sent to the Recycle Bin this session goes back where it was, unless something
// has its place now. On a worker, owned by the app's host window as recycle is; answers "restore" with that path.
pub fn restore_later(owner: isize) {
    if !spawn_job("restore", move || {
        let (path, done) = restore(owner);
        answer("restore", &path, done);
    }) {
        answer("restore", Path::new(""), Err("Couldn't start".into()));
    }
}

fn restore(owner: isize) -> (PathBuf, Result<Value, String>) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(d) = last.deleted.as_ref() else { return (PathBuf::new(), Err("Nothing to restore".into())) };
    let path = d.path.clone();
    if std::fs::symlink_metadata(&path).is_ok() {
        return (path, Err("Something has its place now".into()));
    }
    let _com = Com::new();
    let Some(item) = bin_item(&d.item) else {
        last.deleted = None;
        return (path, Err("It's no longer in the Recycle Bin".into()));
    };
    let back = move_back(owner, &item, &path);
    if back.is_ok() {
        last.deleted = None;
    }
    // Under another name: a file took its place after the check above
    match back {
        Ok(made) if made.file_name().map(|n| n.to_string_lossy().to_lowercase()) != path.file_name().map(|n| n.to_string_lossy().to_lowercase()) => {
            (path, Err("Something has its place now: it's back beside it".into()))
        }
        Ok(_) => (path, Ok(json!({}))),
        Err(e) => (path, Err(e)),
    }
}

// The Recycle Bin's item with this parsing name (every drive's bin, as the shell lists them)
fn bin_item(name: &str) -> Option<IShellItem> {
    unsafe {
        let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None).ok()?;
        let items: IEnumShellItems = bin.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems).ok()?;
        loop {
            let mut one = [None];
            let mut n = 0u32;
            if items.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return None;
            }
            let item = one[0].take()?;
            if parsing(&item).as_deref() == Some(name) {
                return Some(item);
            }
        }
    }
}

// The bin's item (its `$R…` file) moved out to `path` with RESTORE_FLAGS, its folder made again if it went, and the
// bin's record of it (`$I…` beside it) deleted, which the move leaves (as the bin's own verb did); the path it came back
// to
fn move_back(owner: isize, item: &IShellItem, path: &Path) -> Result<PathBuf, String> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return Err(GONE.into()) };
    std::fs::create_dir_all(dir).map_err(|e| {
        crate::log(&format!("row acts: restore: its folder can't be made ({:?})", e.kind()));
        "Its folder can't be made again".to_string()
    })?;
    let (folder, name) = (wide(dir), wide(Path::new(name)));
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(PCWSTR(folder.as_ptr()), None::<&IBindCtx>).map_err(|e| why("restore", &e))?;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(|e| why("restore", &e))?;
        op.SetOperationFlags(RESTORE_FLAGS).map_err(|e| why("restore", &e))?;
        if owner != 0 {
            op.SetOwnerWindow(HWND(owner as _)).map_err(|e| why("restore", &e))?;
        }
        let watch = ComObject::new(BinItem(RefCell::new(None)));
        let sink: IFileOperationProgressSink = watch.to_interface();
        op.MoveItem(item, &folder, PCWSTR(name.as_ptr()), &sink).map_err(|e| why("restore", &e))?;
        let record = parsing(item).map(PathBuf::from);
        op.PerformOperations().map_err(|e| why("restore", &e))?;
        let made = watch.0.borrow_mut().take().map(PathBuf::from);
        let (made, info) = moved_out(record.as_deref(), made, path, |r| std::fs::symlink_metadata(r).is_ok())?;
        if let Some(Err(e)) = info.map(std::fs::remove_file) {
            crate::log(&format!("row acts: restore: the bin's record stays ({:?})", e.kind()));
        }
        Ok(made)
    }
}

// Whether the move out of the bin happened: its `$R` file (`record`, the bin item's own path) is gone, whether or not the
// sink reported the item made (else it came back to `path`); without a record, the sink decides. Then where it came
// back and the bin's record to delete: only the `$I` beside that `$R`, none for a name of another form
fn moved_out(record: Option<&Path>, made: Option<PathBuf>, path: &Path, there: impl Fn(&Path) -> bool) -> Result<(PathBuf, Option<PathBuf>), String> {
    let back = match record {
        Some(r) if there(r) => None,
        Some(_) => Some(made.unwrap_or_else(|| path.to_path_buf())),
        None => made,
    };
    let back = back.ok_or_else(|| "It didn't come back".to_string())?;
    let info = record.and_then(|r| Some(r.with_file_name(format!("$I{}", r.file_name()?.to_str()?.strip_prefix("$R")?))));
    Ok((back, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    // N54: Open with… and Windows' menu never for what opening would start; documents and pictures get them
    #[test]
    fn programs_get_no_open_with_or_menu() {
        for f in ["setup.exe", "run.bat", "tool.ps1", "Notepad.lnk", "site.url", "a.cmd", "x.msi", "y.vbs", "SCRIPT.PY", "Help.chm", "driver.INF", "fix.msp"] {
            assert_eq!(row_acts(Path::new(&format!(r"C:\Users\me\{f}"))), RowActs { open_with: false, menu: false }, "{f}");
            assert_eq!(open_with(Path::new(&format!(r"C:\nowhere-rondell\{f}"))), Err(PROGRAM.to_string()), "{f}: refused before the shell");
        }
        for f in ["Отчёт.docx", "報告.pdf", "photo.JPG", "notes.txt", "noext"] {
            assert_eq!(row_acts(Path::new(&format!(r"C:\Users\me\{f}"))), RowActs { open_with: true, menu: true }, "{f}");
        }
        // Windows takes the last dot, a leading one too: a file named .exe runs
        for f in [".exe", ".bat", ".lnk", ".PS1", "x.library-ms"] {
            assert_eq!(row_acts(Path::new(&format!(r"C:\x\{f}"))), RowActs { open_with: false, menu: false }, "{f}");
        }
        for f in [".gitignore", "a.pdf"] {
            assert_eq!(row_acts(Path::new(&format!(r"C:\x\{f}"))), RowActs { open_with: true, menu: true }, "{f}");
        }
    }

    #[test]
    fn rename_names() {
        for ok in ["Report 2024.pdf", "Отчёт.docx", "報告書.txt", ".gitignore", " lead.txt", "con2.txt", "COM10", "a.b.c", "émoji 😀.md"] {
            assert_eq!(name_problem(ok), None, "{ok}");
        }
        for (bad, why) in [
            ("", "The name is empty"),
            ("   ", "The name is empty"),
            ("a/b.txt", "A name can't hold < > : \" / \\ | ? *"),
            ("a\\b", "A name can't hold < > : \" / \\ | ? *"),
            ("what?.txt", "A name can't hold < > : \" / \\ | ? *"),
            ("C:x", "A name can't hold < > : \" / \\ | ? *"),
            ("tab\there", "A name can't hold < > : \" / \\ | ? *"),
            ("name.", "A name can't end in a dot or a space"),
            ("name ", "A name can't end in a dot or a space"),
            ("..", "A name can't end in a dot or a space"),
            ("CON", "Windows keeps that name for itself"),
            ("nul.txt", "Windows keeps that name for itself"),
            ("Com1.log", "Windows keeps that name for itself"),
            ("lpt9", "Windows keeps that name for itself"),
            ("COM¹.txt", "Windows keeps that name for itself"),
            ("aux .md", "Windows keeps that name for itself"),
        ] {
            assert_eq!(name_problem(bad), Some(why), "{bad:?}");
        }
        assert_eq!(name_problem(&"я".repeat(255)), None);
        assert_eq!(name_problem(&"я".repeat(256)), Some("The name is too long"));
    }

    // Rename for real in a folder of the test's own: a new name, never over another file, a change of case
    #[test]
    fn renames_in_place() {
        let dir = std::env::temp_dir().join(format!("rondell-rowacts-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Отчёт.txt");
        std::fs::write(&file, "x").unwrap();
        std::fs::write(dir.join("報告.txt"), "taken").unwrap();
        assert_eq!(rename(&file, "報告.txt"), Err(EXISTS.to_string()));
        assert_eq!(rename(&file, "bad|name.txt"), Err("A name can't hold < > : \" / \\ | ? *".to_string()));
        let done = rename(&file, "Report.txt").unwrap();
        assert_eq!((done["name"].as_str(), done["to"].as_str()), (Some("Report.txt"), Some(&*dir.join("Report.txt").to_string_lossy())));
        assert!(!file.exists() && std::fs::read_to_string(dir.join("Report.txt")).unwrap() == "x");
        rename(&dir.join("Report.txt"), "REPORT.txt").unwrap();
        assert!(std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name() == "REPORT.txt"), "a change of case");
        assert_eq!(rename(&dir.join("gone.txt"), "other.txt"), Err(GONE.to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The DROPFILES bytes: a 20-byte header (list at 20, wide) and the path in UTF-16, two NULs at the end
    #[test]
    fn drop_files_bytes() {
        for p in [r"C:\Users\me\Report.pdf", r"C:\Users\me\Отчёт.docx", r"D:\資料\報告書.txt"] {
            let b = drop_files(Path::new(p));
            assert_eq!(std::mem::size_of::<DROPFILES>(), 20);
            assert_eq!(b[..4], 20u32.to_le_bytes(), "pFiles");
            assert_eq!(b[4..16], [0; 12], "pt, fNC");
            assert_eq!(b[16..20], 1u32.to_le_bytes(), "fWide");
            let units: Vec<u16> = b[20..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let want: Vec<u16> = p.encode_utf16().chain([0, 0]).collect();
            assert_eq!(units, want, "{p}");
        }
    }

    // A share has no Recycle Bin: refused before anything reads the path, nothing deleted (to_the_bin: recycle would
    // clear what delete_and_restore's Ctrl+Z brings back)
    #[test]
    fn no_recycle_bin_no_delete() {
        for p in [r"\\rondell-no-such-host\share\Отчёт.txt", r"\\?\UNC\rondell-no-such-host\share\a.txt", r"\\.\pipe\x", r"C:relative.txt"] {
            assert_eq!(to_the_bin(0, Path::new(p)), Err(NO_BIN.to_string()), "{p}");
        }
        assert_eq!((root_of(Path::new(r"C:\Users\me\a.txt")).as_deref(), root_of(Path::new(r"\\?\d:\報告.txt")).as_deref()), (Some("C:\\"), Some("D:\\")));
        assert_eq!(root_of(Path::new(r"\\?\Volume{0b1c2d3e}\a.txt")).as_deref(), Some(r"\\?\Volume{0b1c2d3e}\"), "a mount point's target");
        for p in [r"\\nas\share\a.txt", r"\\?\UNC\nas\share\a.txt", r"\\.\C:\a.txt", r"\\?\GLOBALROOT\Device\x", r"a\b.txt", r"\a.txt"] {
            assert_eq!(root_of(Path::new(p)), None, "{p}");
        }
        // The system drive's bin takes no file past its size; a small one only where the bin is set up and on
        let here = std::env::temp_dir().join("x.txt");
        assert!(!bin_takes(&here, 8 << 40));
        if !bin_takes(&here, 10) {
            println!("no_recycle_bin_no_delete: no Recycle Bin set up on this drive, the small file not checked");
        }
        // A link to a share (a symbolic link: only where this PC lets a user make one, Developer Mode) is refused from
        // what the link says, the share never asked
        let dir = std::env::temp_dir().join(format!("rondell-rowacts-share-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        if std::os::windows::fs::symlink_dir(r"\\rondell-no-such-host\share", dir.join("NAS")).is_ok() {
            assert_eq!(to_the_bin(0, &dir.join("NAS").join("Отчёт.txt")), Err(NO_BIN.to_string()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A part of the way that isn't there lets the size read say the file is gone; one that can't be read for another
    // reason (here a name Windows won't open) refuses the delete: it could be a link to a share
    #[test]
    fn unreadable_parts_refuse_the_delete() {
        let gone = std::env::temp_dir().join(format!("rondell-rowacts-gone-{}", std::process::id())).join("Отчёт.txt");
        assert!(local_all_the_way(&gone, &mut 0));
        assert_eq!(to_the_bin(0, &gone), Err(GONE.to_string()));
        let bad = std::env::temp_dir().join("rondell<bad>").join("報告.txt");
        assert!(!local_all_the_way(&bad, &mut 0));
        assert_eq!(to_the_bin(0, &bad), Err(NO_BIN.to_string()));
    }

    // The bin is asked about a file's real place: a drive's, written plainly; a share's (where a link led) or any other
    // form has none
    #[test]
    fn real_places() {
        assert_eq!(real_place(Path::new(r"\\?\E:\Stick\Отчёт.txt")), Some(PathBuf::from(r"E:\Stick\Отчёт.txt")));
        assert_eq!(real_place(Path::new(r"C:\a\報告.txt")), Some(PathBuf::from(r"C:\a\報告.txt")));
        for p in [r"\\?\UNC\nas\share\a.txt", r"\\nas\share\a.txt", r"\\?\Volume{0b1c2d3e}\a.txt", r"\\.\C:\a.txt", r"C:a.txt", r"a\b.txt"] {
            assert_eq!(real_place(Path::new(p)), None, "{p}");
        }
    }

    // Two deletes on their own workers finish in either order: Ctrl+Z restores the one asked for last; a failed one
    // leaves nothing to restore, and an older one finishing after it changes nothing
    #[test]
    fn the_last_asked_delete_is_restored() {
        let d = |n: &str| Some(Deleted { path: PathBuf::from(n), item: n.into() });
        let mut last = Last { seq: 0, deleted: None };
        let (a, b) = (ticket(), ticket());
        settle(&mut last, b, d("b"));
        settle(&mut last, a, d("a"));
        assert_eq!(last.deleted, d("b"));
        let (c, e) = (ticket(), ticket());
        settle(&mut last, e, None);
        assert_eq!(last.deleted, None, "a failed delete clears it");
        settle(&mut last, c, d("c"));
        assert_eq!(last.deleted, None);
        let f = ticket();
        settle(&mut last, f, d("f"));
        assert_eq!(last.deleted, d("f"));
    }

    #[test]
    fn recycle_bin_sizes() {
        assert_eq!(bin_size(49705, None, 1 << 40), 49_705_000_000);
        assert_eq!(bin_size(49705, Some(1), 1_000_000_000_000), 10_000_000_000, "the policy's percent when lower");
        assert_eq!(bin_size(1535, Some(50), 1_000_000_000_000), 1_535_000_000);
        assert_eq!(bin_size(0, None, 1 << 40), 0);
    }

    // A file bigger than the Recycle Bin takes would be deleted for good: refused, still there. A sparse file of 8 TB
    // (no space used) is over any bin's size. The real Recycle Bin, and an antivirus may scan the file: by name only
    //   cargo test too_big_for_the_bin -- --ignored
    #[test]
    #[ignore]
    fn too_big_for_the_bin_is_not_deleted() {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::System::IO::DeviceIoControl;
        const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
        let dir = std::env::temp_dir().join(format!("rondell-rowacts-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Огромный 大.bin");
        let f = std::fs::File::create(&file).unwrap();
        unsafe { DeviceIoControl(HANDLE(f.as_raw_handle()), FSCTL_SET_SPARSE, None, 0, None, 0, None, None) }.unwrap();
        f.set_len(8 << 40).unwrap();
        drop(f);
        assert!(!bin_takes(&file, 8 << 40));
        assert_eq!(to_the_bin(0, &file), Err(NO_BIN.to_string()));
        assert!(file.exists(), "not deleted for good");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Delete and Ctrl+Z for real, on files of the test's own on the system drive (the user's real Recycle Bin, left as
    // it was): one goes to the bin and comes back where it was; a second Restore has nothing; one whose place is taken
    // stays in the bin until it's free. Through a junction to another folder on the drive too: its real place is asked.
    // The user's real Recycle Bin: by name only
    //   cargo test delete_and_restore -- --ignored
    #[test]
    #[ignore]
    fn delete_and_restore() {
        let dir = std::env::temp_dir().join(format!("rondell-rowacts-bin-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("real")).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(dir.join("via")).arg(dir.join("real")).output().unwrap();
        assert!(made.status.success(), "the junction");
        let deep = dir.join("via").join("Junction 結.txt");
        std::fs::write(&deep, "x").unwrap();
        assert_eq!(final_path(&deep), std::fs::canonicalize(dir.join("real").join("Junction 結.txt")).ok(), "its real place");
        let in_bin = || LAST.lock().unwrap().deleted.as_ref().map(|d| d.item.clone()).unwrap();
        for file in [dir.join("Report.txt"), dir.join("Отчёт.txt"), dir.join("報告書.txt"), deep] {
            let name = file.file_name().unwrap().to_string_lossy().to_string();
            std::fs::write(&file, &name).unwrap();
            assert_eq!(recycle(0, ticket(), &file), Ok(json!({})), "{name}");
            assert!(!file.exists(), "{name}: gone");
            let item = in_bin();
            let (back, done) = restore(0);
            assert_eq!((back.as_path(), done), (file.as_path(), Ok(json!({}))), "{name}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), name, "{name}: back as it was");
            // Out of the bin as its own Restore leaves it: no $R file, no $I record, not listed
            let info = Path::new(&item).with_file_name(Path::new(&item).file_name().unwrap().to_string_lossy().replacen("$R", "$I", 1));
            let _com = Com::new();
            assert_eq!((Path::new(&item).exists(), info.exists(), bin_item(&item).is_some()), (false, false, false), "{name}: the bin dropped it");
        }
        assert_eq!(restore(0).1, Err("Nothing to restore".to_string()));
        let file = dir.join("taken.txt");
        std::fs::write(&file, "old").unwrap();
        recycle(0, ticket(), &file).unwrap();
        std::fs::write(&file, "new").unwrap();
        assert_eq!(restore(0).1, Err("Something has its place now".to_string()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(restore(0).1, Ok(json!({})), "kept until it can go back");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
        // A file that takes its place after that check keeps it: the move never replaces, the restored one comes beside
        let file = dir.join("race.txt");
        std::fs::write(&file, "old").unwrap();
        recycle(0, ticket(), &file).unwrap();
        std::fs::write(&file, "new").unwrap();
        let _com = Com::new();
        let made = move_back(0, &bin_item(&in_bin()).unwrap(), &file).unwrap();
        assert_ne!(made.file_name(), file.file_name());
        assert_eq!((std::fs::read_to_string(&file).unwrap(), std::fs::read_to_string(&made).unwrap()), ("new".to_string(), "old".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A restore happened when the bin item's `$R` file is gone, the item made reported or not: then only the `$I`
    // beside it is deleted, nothing for a name of another form; with it still there, it didn't come back
    #[test]
    fn a_restore_is_its_bin_file_gone() {
        let r = Path::new(r"C:\$Recycle.Bin\S-1-5-21\$RX1Y2Z3.txt");
        let info = Some(PathBuf::from(r"C:\$Recycle.Bin\S-1-5-21\$IX1Y2Z3.txt"));
        let path = Path::new(r"C:\Users\me\Отчёт.txt");
        let beside = PathBuf::from(r"C:\Users\me\Отчёт (2).txt");
        let gone = |_: &Path| false;
        let failed = Err("It didn't come back".to_string());
        assert_eq!(moved_out(Some(r), None, path, gone), Ok((path.to_path_buf(), info.clone())), "no item reported");
        assert_eq!(moved_out(Some(r), Some(beside.clone()), path, gone), Ok((beside.clone(), info)));
        assert_eq!(moved_out(Some(r), Some(beside.clone()), path, |p| p == r), failed, "still in the bin");
        assert_eq!(moved_out(Some(r), None, path, |p| p == r), failed);
        let other = Path::new(r"C:\$Recycle.Bin\S-1-5-21\報告.txt");
        assert_eq!(moved_out(Some(other), None, path, gone), Ok((path.to_path_buf(), None)), "not a $R name: no record deleted");
        assert_eq!(moved_out(None, Some(beside.clone()), path, gone), Ok((beside, None)));
        assert_eq!(moved_out(None, None, path, gone), failed);
    }

    // Restore opens no window of the shell's (the bin's own Restore opens its progress, which takes the foreground and
    // closes the bar) and never replaces a file
    #[test]
    fn restore_shows_nothing_and_replaces_nothing() {
        for f in [FOF_SILENT, FOF_NOERRORUI, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_RENAMEONCOLLISION] {
            assert_eq!(RESTORE_FLAGS.0 & f.0, f.0, "{:x}", f.0);
        }
    }
}
