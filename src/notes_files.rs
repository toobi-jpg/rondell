// Files in notes (docs/notes.md): what a drop or a paste brings (shortcuts to files and folders on disk, saved
// copies of pasted or browser-dragged images), a file's facts for its row, opening one, sweeping copies no note names.
// Everything here touches the file system, the shell or the clipboard, so it runs on workers only (N1); a file's name or
// path is never logged (N52, N71).
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

use windows::{
    core::{w, Interface, GUID, HSTRING},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HGLOBAL, PROPERTYKEY},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameDecode, IWICImagingFactory, IWICPalette, WICBitmapDitherTypeNone,
            WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
        },
        Storage::FileSystem::{
            CreateFileW, ExtendedFileIdType, FileIdInfo, GetDriveTypeW, GetFileAttributesW, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
            GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, OpenFileById, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_128, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0, FILE_ID_INFO, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, INVALID_FILE_ATTRIBUTES, OPEN_EXISTING,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
            DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW},
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP},
        },
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
};

use crate::{
    attach,
    core::{
        builtin,
        engine::launch,
        files::{query, rules, thumbs},
    },
    paths,
    pure::{self, ClipFiles, FileSrc, NoteFile},
    win,
};

const DRIVE_REMOTE: u32 = 4;
const DIRECTORY: u32 = 0x10;
// System.Media.Duration (100 ns), System.Image.HorizontalSize / VerticalSize
const DURATION: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03), pid: 3 };
const WIDTH: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03), pid: 3 };
const HEIGHT: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03), pid: 4 };

// What a file's row shows besides its name: its kind (the glyph), whether it's there, the quiet line
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub kind: &'static str,  // image | video | pdf | folder | file
    pub state: &'static str, // ok | missing | offline
    pub meta: String,
}

impl Fact {
    // Before a worker looked: from the name alone
    pub fn guess(f: &NoteFile) -> Self {
        Fact { kind: kind_of(&f.name, &f.src), state: "ok", meta: String::new() }
    }
}

// A file a drop or paste made, before the note gives it an id
#[derive(Debug, PartialEq)]
pub struct Made {
    pub name: String,
    pub src: FileSrc,
    pub fact: Fact,
}

// A file looked at again (on show, on open): its facts, and where it is now when it moved
pub struct Checked {
    pub id: String,
    pub moved: Option<(String, FileSrc)>, // its name and place now
    pub fact: Fact,
}

pub fn kind_of(name: &str, src: &FileSrc) -> &'static str {
    let ext = rules::ext(name);
    match src {
        FileSrc::Copy { blob, .. } if !pure::MADE_EXTS.contains(&rules::ext(blob).as_str()) => "image",
        FileSrc::Ref { dir: true, .. } => "folder",
        _ if ext == "pdf" => "pdf",
        _ => match rules::kind(&ext) {
            "image" => "image",
            "video" => "video",
            _ => "file",
        },
    }
}

// N77: a click opens a note's file in its app only when it's a document, spreadsheet, presentation, PDF, picture, sound
// or video; anything else (programs, shortcuts, scripts, installers, disk images, macro-enabled Office files, web pages
// and SVGs, types this list doesn't know) is shown in its folder. An allowlist, unlike Find files' rules::runs_when_opened.
pub fn shown_in_folder(name: &str) -> bool {
    !matches!(
        rules::ext(name).as_str(),
        "pdf"
            | "doc"
            | "docx"
            | "odt"
            | "rtf"
            | "txt"
            | "md"
            | "markdown"
            | "log"
            | "epub"
            | "xps"
            | "oxps"
            | "xls"
            | "xlsx"
            | "ods"
            | "csv"
            | "tsv"
            | "ppt"
            | "pptx"
            | "pps"
            | "ppsx"
            | "odp"
            | "jpg"
            | "jpeg"
            | "png"
            | "gif"
            | "webp"
            | "bmp"
            | "heic"
            | "heif"
            | "avif"
            | "jxl"
            | "tif"
            | "tiff"
            | "ico"
            | "psd"
            | "raw"
            | "cr2"
            | "nef"
            | "arw"
            | "dng"
            | "mp3"
            | "wav"
            | "flac"
            | "ogg"
            | "m4a"
            | "aac"
            | "wma"
            | "opus"
            | "mp4"
            | "mov"
            | "mkv"
            | "avi"
            | "webm"
            | "wmv"
            | "m4v"
    )
}

// A folder named "name.{CLSID}": Explorer opens the shell object that class names (Control Panel, a handler's own
// view), not the folder
fn junction(name: &str) -> bool {
    let ext = rules::ext(name);
    ext.len() > 2 && ext.starts_with('{') && ext.ends_with('}')
}

// A network path or a mapped network drive: only looked at when it's clicked (it can wait on the network)
fn remote(p: &str) -> bool {
    pure::unc_path(p) || pure::drive_root(p).is_some_and(|r| unsafe { GetDriveTypeW(&HSTRING::from(r)) } == DRIVE_REMOTE)
}

fn attrs(p: &str) -> Option<u32> {
    let a = unsafe { GetFileAttributesW(&HSTRING::from(p)) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a)
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// A link or other reparse point that isn't a cloud provider's file: not followed until it's clicked (it may lead to a
// share)
fn link(p: &str) -> bool {
    thumbs::stat(p).is_some_and(|s| s.0 & rules::REPARSE != 0 && !rules::cloud_tag(s.3))
}

// A handle for its attributes only: nothing is read (a cloud placeholder stays one), a folder opens too, and a link is
// opened itself, never followed
fn open_attrs(p: &str) -> Option<Handle> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT;
    unsafe { CreateFileW(&HSTRING::from(p), FILE_READ_ATTRIBUTES.0, share, None, OPEN_EXISTING, flags, None) }.ok().map(Handle)
}

// Its 128-bit file id (FileIdInfo), as hex
fn file_id(h: &Handle) -> Option<String> {
    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    unsafe { GetFileInformationByHandleEx(h.0, FileIdInfo, &mut info as *mut _ as *mut c_void, size_of::<FILE_ID_INFO>() as u32) }.ok()?;
    Some(info.FileId.Identifier.iter().map(|b| format!("{b:02x}")).collect())
}

fn from_wide(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

// Its volume's GUID path and the path below that volume's mount point: ("\\?\Volume{…}\", "Users\me\a.txt")
fn volume_of(p: &str) -> Option<(String, String)> {
    let mut mount = vec![0u16; p.len() + 2];
    unsafe { GetVolumePathNameW(&HSTRING::from(p), &mut mount) }.ok()?;
    let mount = from_wide(&mount);
    let mut vol = [0u16; 64];
    unsafe { GetVolumeNameForVolumeMountPointW(&HSTRING::from(mount.as_str()), &mut vol) }.ok()?;
    let rel = p.get(..mount.len()).filter(|head| head.eq_ignore_ascii_case(&mount)).map(|_| &p[mount.len()..])?;
    Some((from_wide(&vol), rel.to_string()))
}

// A dropped or pasted path as a shortcut; None: it isn't there
fn refer(p: &str) -> Option<FileSrc> {
    let dir = attrs(p)? & DIRECTORY != 0;
    if remote(p) {
        return Some(FileSrc::Ref { path: p.to_string(), vol: String::new(), rel: String::new(), fid: String::new(), dir });
    }
    let (vol, rel) = volume_of(p).unwrap_or_default();
    let fid = open_attrs(p).and_then(|h| file_id(&h)).unwrap_or_default();
    Some(FileSrc::Ref { path: p.to_string(), vol, rel, fid, dir })
}

fn name_of(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.trim_end_matches(['\\', '/']).to_string())
}

pub fn blob_path(blob: &str) -> PathBuf {
    paths::notes_files_dir().join(blob)
}

// Where a file's preview is made from: a shortcut's file (not a folder), a copy's blob
pub fn path_of(src: &FileSrc) -> Option<PathBuf> {
    match src {
        FileSrc::Ref { dir: true, .. } => None,
        FileSrc::Ref { path, .. } => Some(PathBuf::from(path)),
        FileSrc::Copy { blob, .. } => Some(blob_path(blob)),
    }
}

unsafe fn shell_item(p: &str) -> Option<IShellItem2> {
    SHCreateItemFromParsingName(&HSTRING::from(p), None::<&IBindCtx>).ok()
}

// Shell property handlers are other programs' code in this process and can hang. As in thumbs.rs: a file a read has been
// busy on for STUCK is never read again this session, and while PROPS_MOST reads are stuck none starts.
const STUCK: Duration = Duration::from_secs(10);
const PROPS_MOST: usize = 4;

struct Reads {
    next: u64,
    busy: Vec<(u64, Instant, String)>,
    hung: Vec<String>,
}

impl Reads {
    // A read of path may start (Some: its ticket), or not: the path hung before, or too many reads are stuck
    fn start(&mut self, path: &str, now: Instant) -> Option<u64> {
        for (_, since, p) in &self.busy {
            if now.saturating_duration_since(*since) >= STUCK && !self.hung.contains(p) {
                self.hung.push(p.clone());
            }
        }
        let stuck = self.busy.iter().filter(|(_, since, _)| now.saturating_duration_since(*since) >= STUCK).count();
        if stuck >= PROPS_MOST || self.hung.iter().any(|h| h == path) {
            return None;
        }
        self.next += 1;
        self.busy.push((self.next, now, path.to_string()));
        Some(self.next)
    }
}

static READS: Mutex<Reads> = Mutex::new(Reads { next: 0, busy: Vec::new(), hung: Vec::new() });

fn guarded<T>(path: &str, f: impl FnOnce() -> Option<T>) -> Option<T> {
    let me = READS.lock().unwrap_or_else(|e| e.into_inner()).start(path, Instant::now())?;
    let out = f();
    READS.lock().unwrap_or_else(|e| e.into_inner()).busy.retain(|(id, ..)| *id != me);
    out
}

// The quiet line of a file that's here (pure::file_meta): the last two names of its folder, then a folder's item count,
// a video's length or an image's size in px (props: the shell's property handlers, which may hang, so only on a worker
// of their own after the first answer) or else the file's size. Nothing is read of a network file, nor of one Windows
// would have to fetch (a cloud placeholder, an offline file, a link: N57's rule).
fn meta_of(name: &str, src: &FileSrc, home: Option<&str>, props: bool) -> String {
    let path = match src {
        // a made sound or video has no size in px
        FileSrc::Copy { w: 0, bytes, .. } => return query::size(*bytes as i64),
        FileSrc::Copy { w, h, .. } => return pure::dims_text(*w, *h),
        FileSrc::Ref { path, .. } => path.as_str(),
    };
    let parent = Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let label = if parent.is_empty() { String::new() } else { pure::last_two(&query::folder_label(&parent, home)) };
    if remote(path) {
        return label;
    }
    let stat = thumbs::stat(path);
    let fetched = pure::icon_type_only(path, stat.map(|s| s.0), stat.is_some_and(|s| rules::cloud_tag(s.3)));
    let size = || stat.map(|s| query::size(s.2 as i64)).unwrap_or_default();
    let extra = match kind_of(name, src) {
        "folder" if fetched => String::new(),
        "folder" => pure::items_text(std::fs::read_dir(path).map(|d| d.take(pure::ITEMS_MAX + 1).count()).unwrap_or(0)),
        "video" if props && !fetched => guarded(path, || unsafe { shell_item(path)?.GetUInt64(&DURATION).ok() })
            .filter(|&t| t > 0)
            .map(|t| pure::duration_text((t + 5_000_000) / 10_000_000))
            .unwrap_or_else(size),
        "image" if props && !fetched => guarded(path, || unsafe {
            let i = shell_item(path)?;
            Some((i.GetUInt32(&WIDTH).ok()?, i.GetUInt32(&HEIGHT).ok()?))
        })
        .map(|(w, h)| pure::dims_text(w, h))
        .filter(|d| !d.is_empty())
        .unwrap_or_else(size),
        _ => size(),
    };
    pure::file_meta(&[&label, &extra])
}

// A worker that asks the shell: COM for it, and no "insert a disk" box for a drive that's gone
fn on_worker<T>(f: impl FnOnce() -> T) -> T {
    let com = unsafe {
        thumbs::SetThreadErrorMode(thumbs::SEM_FAILCRITICALERRORS, std::ptr::null_mut());
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok()
    };
    let out = f();
    if com {
        unsafe { CoUninitialize() };
    }
    out
}

fn home() -> Option<String> {
    paths::home_dir().map(|h| h.to_string_lossy().into_owned())
}

// Where a note's file is now (state ok: Some(its place) when it moved), else missing or offline (its drive is gone)
#[derive(Debug, PartialEq)]
enum Found {
    Here(Option<FileSrc>),
    Missing,
    Offline,
}

// A shortcut found again: at its path when that is still its volume and its file; else on its volume (by GUID, so a
// drive letter that changed doesn't matter) at the same place, else by its file id (moved or renamed on that volume:
// OpenFileById, then GetFinalPathNameByHandle). One in a recycle bin is missing; a volume that isn't here is offline. A
// network path, and a link at its path (link), is checked only when clicked.
fn refind(src: &FileSrc, click: bool) -> Found {
    let (path, vol, rel, fid, dir) = match src {
        FileSrc::Copy { blob, .. } => return if blob_path(blob).is_file() { Found::Here(None) } else { Found::Missing },
        FileSrc::Ref { path, vol, rel, fid, dir } => (path, vol, rel, fid, *dir),
    };
    if remote(path) {
        return if !click || attrs(path).is_some() { Found::Here(None) } else { Found::Missing };
    }
    if !click && link(path) {
        return Found::Here(None);
    }
    if attrs(path).is_some() {
        if pure::recycled(path) {
            return Found::Missing;
        }
        // Another volume at its drive letter (another USB disk) isn't it: go on to its own volume
        if vol.is_empty() || volume_of(path).is_some_and(|(v, _)| v.eq_ignore_ascii_case(vol)) {
            let now = open_attrs(path).and_then(|h| file_id(&h));
            let Some(now) = now.filter(|now| !fid.is_empty() && now != fid) else { return Found::Here(None) };
            // Another file at its path: the original moved on (its id finds it elsewhere), or it was saved anew under its
            // name (most apps write a new file and rename it over the old, so the old id is gone): the new id is kept
            let elsewhere = open_attrs(vol).and_then(|v| by_id(&v, fid)).filter(|(_, p)| !pure::recycled(p));
            return Found::Here(Some(match elsewhere {
                Some((h, p)) => moved_to(&h, p, vol, rel, fid, dir),
                None => FileSrc::Ref { path: path.clone(), vol: vol.clone(), rel: rel.clone(), fid: now, dir },
            }));
        }
    }
    let Some(volume) = Some(vol).filter(|v| !v.is_empty()).and_then(|v| open_attrs(v)) else {
        // Without its volume known, its drive's root says whether the drive is here
        let drive = pure::drive_root(path).is_some_and(|r| attrs(&r).is_some());
        return if vol.is_empty() && drive { Found::Missing } else { Found::Offline };
    };
    let at = open_attrs(&format!("{vol}{rel}")).and_then(|h| final_path(&h).map(|p| (h, p)));
    let Some((h, p)) = at.or_else(|| by_id(&volume, fid)) else { return Found::Missing };
    if pure::recycled(&p) {
        return Found::Missing;
    }
    Found::Here(Some(moved_to(&h, p, vol, rel, fid, dir)))
}

// The file with this id on the volume, and its path now
fn by_id(volume: &Handle, fid: &str) -> Option<(Handle, String)> {
    let h = open_by_id(volume, fid_bytes(fid)?)?;
    let p = final_path(&h)?;
    Some((h, p))
}

// A shortcut's new place: path p, the volume and id it has there
fn moved_to(h: &Handle, p: String, vol: &str, rel: &str, fid: &str, dir: bool) -> FileSrc {
    let (vol, rel) = volume_of(&p).unwrap_or_else(|| (vol.to_string(), rel.to_string()));
    let fid = file_id(h).unwrap_or_else(|| fid.to_string());
    FileSrc::Ref { path: p, vol, rel, fid, dir }
}

fn fid_bytes(hex: &str) -> Option<[u8; 16]> {
    let mut id = [0u8; 16];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    (hex.len() == 32).then_some(id)
}

fn open_by_id(volume: &Handle, id: [u8; 16]) -> Option<Handle> {
    let desc = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 { ExtendedFileId: FILE_ID_128 { Identifier: id } },
    };
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT;
    unsafe { OpenFileById(volume.0, &desc, FILE_READ_ATTRIBUTES.0, share, None, flags) }.ok().map(Handle)
}

// The path a handle's file has now, as it's shown (C:\…, \\server\…)
fn final_path(h: &Handle) -> Option<String> {
    let mut buf = vec![0u16; 512];
    loop {
        let n = unsafe { GetFinalPathNameByHandleW(h.0, &mut buf, FILE_NAME_NORMALIZED) } as usize;
        if n == 0 {
            return None;
        }
        if n < buf.len() {
            return Some(pure::plain_path(&String::from_utf16_lossy(&buf[..n])));
        }
        buf.resize(n + 1, 0);
    }
}

fn checked(f: &NoteFile, found: Found, home: Option<&str>) -> Checked {
    let kind = |f: &NoteFile| kind_of(&f.name, &f.src);
    match found {
        Found::Here(moved) => {
            let moved = moved.map(|src| (if let FileSrc::Ref { path, .. } = &src { name_of(path) } else { f.name.clone() }, src));
            let (name, src) = moved.as_ref().map_or((f.name.as_str(), &f.src), |(n, s)| (n.as_str(), s));
            let fact = Fact { kind: kind_of(name, src), state: "ok", meta: meta_of(name, src, home, false) };
            Checked { id: f.id.clone(), moved, fact }
        }
        Found::Missing => Checked { id: f.id.clone(), moved: None, fact: Fact { kind: kind(f), state: "missing", meta: String::new() } },
        Found::Offline => Checked { id: f.id.clone(), moved: None, fact: Fact { kind: kind(f), state: "offline", meta: String::new() } },
    }
}

// A note being shown: where each of its files is and its facts (without the property handlers' part: props)
pub fn check(files: Vec<NoteFile>) -> Vec<Checked> {
    on_worker(|| {
        let home = home();
        files.iter().map(|f| checked(f, refind(&f.src, false), home.as_deref())).collect()
    })
}

// The shortcuts' lines with a video's length or an image's size in px, each handed to `each` as it's read (a property
// handler that hangs holds back only the files after it); the files must be where `src` says (after check or take)
pub fn props(files: Vec<NoteFile>, mut each: impl FnMut(Checked)) {
    on_worker(|| {
        let home = home();
        for f in files.iter().filter(|f| matches!(f.src, FileSrc::Ref { .. }) && matches!(kind_of(&f.name, &f.src), "video" | "image")) {
            let fact = Fact { kind: kind_of(&f.name, &f.src), state: "ok", meta: meta_of(&f.name, &f.src, home.as_deref(), true) };
            each(Checked { id: f.id.clone(), moved: None, fact });
        }
    })
}

// N77 for a file at path: a folder (as it is now, not as it was dropped) opens, unless any of its names is a shell
// namespace junction's (junction); a file opens only when both the name it's shown with and the name it really has (its
// long name: an 8.3 name hides the extension's end) are types that open, and is shown in its folder when that name
// can't be read
fn shown_at(name: &str, path: &str) -> bool {
    if attrs(path).is_some_and(|a| a & DIRECTORY != 0) {
        let real = open_attrs(path).and_then(|h| final_path(&h));
        return junction(name) || junction(&name_of(path)) || real.is_some_and(|r| junction(&name_of(&r)));
    }
    shown_in_folder(name) || open_attrs(path).and_then(|h| final_path(&h)).is_none_or(|real| shown_in_folder(&name_of(&real)))
}

// A click on a file's row (reveal: its Show in folder): found again first; only a folder or a type that opens in its
// app is opened, anything else is shown in its folder (N77); a copy opens in its app. Err: what the HUD says.
pub fn open(f: NoteFile, reveal: bool) -> (Checked, Result<(), String>) {
    on_worker(|| {
        let home = home();
        let found = refind(&f.src, true);
        let c = checked(&f, found, home.as_deref());
        if c.fact.state != "ok" {
            return (c, Ok(()));
        }
        let (name, src) = c.moved.as_ref().map_or((f.name.as_str(), &f.src), |(n, s)| (n.as_str(), s));
        let done = match src {
            FileSrc::Copy { blob, .. } => launch::open_or_show(&blob_path(blob)),
            FileSrc::Ref { path, .. } if reveal || shown_at(name, path) => launch::reveal(path),
            FileSrc::Ref { path, .. } => launch::shell_open(path, ""),
        };
        (c, done.map_err(|e| format!("Open: {e}")))
    })
}

const TOO_BIG: &str = "Files over 25 MB can't be added";
const NOT_ADDED: &str = "Couldn't add that file";
const PASTED: &str = "Pasted image.png";
const SHOT: &str = "Screenshot.jpg";
const TAKE_MOST: usize = 64; // files one drop or paste adds
const FIRST_ONLY: &str = "Only the first 64 were added";

// A drop's or a paste's paths, in order: a shortcut each, except that one inside %TEMP% or WebView2's profile (an image
// dragged from a browser arrives as such a file, soon gone) is saved as a copy. One that isn't there is left out;
// Some: what the HUD says about one that couldn't be added.
pub fn take(paths: Vec<PathBuf>) -> (Vec<Made>, Option<String>) {
    on_worker(|| take_here(paths))
}

fn take_here(mut paths: Vec<PathBuf>) -> (Vec<Made>, Option<String>) {
    let home = home();
    let temps: Vec<String> = [std::env::temp_dir(), paths::webview_data()].iter().map(|d| canonical(d)).collect();
    let mut hud = (paths.len() > TAKE_MOST).then(|| FIRST_ONLY.to_string());
    paths.truncate(TAKE_MOST);
    let mut made = Vec::new();
    for p in &paths {
        let name = name_of(&p.to_string_lossy());
        if pure::inside(&canonical(p), &temps) {
            match copy_file(p, &name) {
                Ok(m) => made.push(m),
                Err(e) => hud = hud.or(Some(e.to_string())),
            }
            continue;
        }
        let p = p.to_string_lossy();
        let Some(src) = refer(&p) else { continue };
        let fact = Fact { kind: kind_of(&name, &src), state: "ok", meta: meta_of(&name, &src, home.as_deref(), false) };
        made.push(Made { name, src, fact });
    }
    (made, hud)
}

// Its full, long path (8.3 names and links resolved) as it's compared
fn canonical(p: &Path) -> String {
    std::fs::canonicalize(p).map(|c| pure::plain_path(&c.to_string_lossy())).unwrap_or_else(|_| p.to_string_lossy().into_owned())
}

// A temporary file as a copy: an image (pure::COPY_EXTS that WIC reads), its bytes as they are, COPY_MAX at most
fn copy_file(p: &Path, name: &str) -> Result<Made, &'static str> {
    let ext = rules::ext(name);
    if !pure::COPY_EXTS.contains(&ext.as_str()) {
        return Err(NOT_ADDED);
    }
    if !pure::copy_fits(std::fs::metadata(p).map_err(|_| NOT_ADDED)?.len()) {
        return Err(TOO_BIG);
    }
    let bytes = std::fs::read(p).map_err(|_| NOT_ADDED)?;
    copy_bytes(&bytes, name, &ext)
}

// An image's bytes as they are as a copy named `name`: WIC must read them, within COPY_MAX and PIXELS_MOST
fn copy_bytes(bytes: &[u8], name: &str, ext: &str) -> Result<Made, &'static str> {
    if !pure::copy_fits(bytes.len() as u64) {
        return Err(TOO_BIG);
    }
    let (w, h) = unsafe { wic().and_then(|f| with_frame(&f, bytes, |fr| size_of_frame(fr))) }.ok_or(NOT_ADDED)?;
    if !pure::pixels_fit(w, h) {
        return Err(TOO_BIG);
    }
    let src = save_copy(bytes, ext, w, h).ok_or(NOT_ADDED)?;
    Ok(Made { name: name.to_string(), src, fact: Fact { kind: "image", state: "ok", meta: pure::dims_text(w, h) } })
}

// A note step's Screenshot picture (its JPEG): a saved copy; Some: what the HUD says when it couldn't be added
pub fn picture(jpeg: &[u8]) -> (Vec<Made>, Option<String>) {
    picture_as(jpeg, SHOT, "jpg")
}

// The same for a picture of this name and extension (a generated one's PNG)
pub fn picture_as(bytes: &[u8], name: &str, ext: &str) -> (Vec<Made>, Option<String>) {
    on_worker(|| match copy_bytes(bytes, name, ext) {
        Ok(m) => (vec![m], None),
        Err(e) => (Vec::new(), Some(e.into())),
    })
}

// A note step's file a model made (a sound, a video, an SVG): a copy, not a shortcut, as the file it came from goes with the
// run; COPY_MAX at most. N76 is about the user's files; the page gets only its id (N74).
pub fn made_file(path: &Path, name: &str) -> (Vec<Made>, Option<String>) {
    on_worker(|| match copy_made(path, name) {
        Ok(m) => (vec![m], None),
        Err(e) => (Vec::new(), Some(e.into())),
    })
}

fn copy_made(path: &Path, name: &str) -> Result<Made, &'static str> {
    let ext = rules::ext(name);
    if !pure::MADE_EXTS.contains(&ext.as_str()) {
        return Err(NOT_ADDED);
    }
    if !pure::copy_fits(std::fs::metadata(path).map_err(|_| NOT_ADDED)?.len()) {
        return Err(TOO_BIG);
    }
    let bytes = std::fs::read(path).map_err(|_| NOT_ADDED)?;
    let src = save_copy(&bytes, &ext, 0, 0).ok_or(NOT_ADDED)?;
    let kind = kind_of(name, &src);
    Ok(Made { name: name.to_string(), fact: Fact { kind, state: "ok", meta: query::size(bytes.len() as i64) }, src })
}

// A copy's blob in notes-files, named by its sha256, written whole before the notes file can name it (the page's save
// comes only after the attach)
fn save_copy(bytes: &[u8], ext: &str, w: u32, h: u32) -> Option<FileSrc> {
    let mut sha = builtin::Sha256::new().ok()?;
    sha.update(bytes);
    let blob = format!("{}.{ext}", sha.hex());
    if !write_blob(&blob_path(&blob), bytes) {
        crate::log("notes: couldn't save a copy of an image");
        return None;
    }
    Some(FileSrc::Copy { blob, bytes: bytes.len() as u64, w, h })
}

// Atomically, through a temporary name of this write's own (two pastes of one image at once each write theirs); the
// blob being there already, from another write of the same bytes, is as good
fn write_blob(path: &Path, bytes: &[u8]) -> bool {
    use std::io::Write;
    static N: AtomicU64 = AtomicU64::new(0);
    if path.is_file() {
        return true;
    }
    let tmp = path.with_extension(format!("{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let written = std::fs::create_dir_all(paths::notes_files_dir())
        .and_then(|_| std::fs::File::create(&tmp))
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|_| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.is_ok() || path.is_file()
}

// A paste without text (pure::clip_files): the clipboard's file list as shortcuts (take), else its image's pixels as a
// copy: the registered "PNG" as it is, else CF_DIBV5 / CF_DIB made a PNG
pub fn paste() -> (Vec<Made>, Option<String>) {
    on_worker(|| match clipboard() {
        Clip::Paths(paths) => take_here(paths),
        Clip::Png(bytes) => copy_pixels(&bytes, true),
        Clip::Dib(bytes) => copy_pixels(&bytes, false),
        Clip::Nothing => (Vec::new(), None),
    })
}

fn copy_pixels(bytes: &[u8], png: bool) -> (Vec<Made>, Option<String>) {
    if png && !pure::copy_fits(bytes.len() as u64) {
        return (Vec::new(), Some(TOO_BIG.into()));
    }
    let made = unsafe {
        wic().ok_or(NOT_ADDED).and_then(|f| {
            let png = if png { bytes.to_vec() } else { dib_png(&f, bytes)? };
            let (w, h) = with_frame(&f, &png, |fr| size_of_frame(fr)).ok_or(NOT_ADDED)?;
            if !pure::copy_fits(png.len() as u64) || !pure::pixels_fit(w, h) {
                return Err(TOO_BIG);
            }
            Ok((png, w, h))
        })
    };
    let (png, w, h) = match made {
        Ok(m) => m,
        Err(e) => return (Vec::new(), Some(e.into())),
    };
    match save_copy(&png, "png", w, h) {
        Some(src) => (vec![Made { name: PASTED.into(), src, fact: Fact { kind: "image", state: "ok", meta: pure::dims_text(w, h) } }], None),
        None => (Vec::new(), Some(NOT_ADDED.into())),
    }
}

enum Clip {
    Paths(Vec<PathBuf>),
    Png(Vec<u8>),
    Dib(Vec<u8>),
    Nothing,
}

const CLIP_MOST: usize = 512 * 1024 * 1024; // a clipboard image's bytes read at most (a DIB is larger than its PNG)

// What the clipboard holds for a paste without text, copied out while it's open (under win::clipboard_lock, N68)
fn clipboard() -> Clip {
    unsafe {
        let png = RegisterClipboardFormatW(w!("PNG"));
        let has = |f: u32| f != 0 && IsClipboardFormatAvailable(f).is_ok();
        let formats = [(png, true), (CF_DIBV5.0 as u32, false), (CF_DIB.0 as u32, false)];
        let what = pure::clip_files(has(CF_HDROP.0 as u32), formats.iter().any(|(f, _)| has(*f)));
        if what == ClipFiles::Nothing {
            return Clip::Nothing;
        }
        let _one = win::clipboard_lock();
        // Another app may hold the clipboard for a moment
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(None).is_ok();
            if open {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !open {
            return Clip::Nothing;
        }
        let got = match what {
            ClipFiles::Shortcuts => attach::clipboard_files().filter(|p| !p.is_empty()).map(Clip::Paths),
            _ => formats.iter().filter(|(f, _)| has(*f)).find_map(|&(f, is_png)| global_bytes(f).map(|b| if is_png { Clip::Png(b) } else { Clip::Dib(b) })),
        };
        let _ = CloseClipboard();
        got.unwrap_or(Clip::Nothing)
    }
}

// A clipboard format's bytes (the clipboard is open)
unsafe fn global_bytes(format: u32) -> Option<Vec<u8>> {
    let mem = HGLOBAL(GetClipboardData(format).ok()?.0);
    let len = GlobalSize(mem);
    if len == 0 || len > CLIP_MOST {
        return None;
    }
    let p = GlobalLock(mem) as *const u8;
    if p.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(p, len).to_vec();
    let _ = GlobalUnlock(mem);
    Some(bytes)
}

pub(crate) unsafe fn wic() -> Option<IWICImagingFactory> {
    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
}

// The first frame of an encoded image in memory (the stream reads `bytes` while f runs)
pub(crate) unsafe fn with_frame<T>(f: &IWICImagingFactory, bytes: &[u8], g: impl FnOnce(&IWICBitmapFrameDecode) -> Option<T>) -> Option<T> {
    let stream = f.CreateStream().ok()?;
    stream.InitializeFromMemory(bytes).ok()?;
    let frame = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
    g(&frame)
}

pub(crate) unsafe fn size_of_frame(frame: &IWICBitmapFrameDecode) -> Option<(u32, u32)> {
    let (mut w, mut h) = (0u32, 0u32);
    frame.GetSize(&mut w, &mut h).ok()?;
    (w > 0 && h > 0).then_some((w, h))
}

// A clipboard DIB as a PNG: WIC's BMP decoder reads it behind a file header; 32-bit pixels whose alpha is 0 everywhere
// (what most apps put there) are opaque. Its header is checked before anything is made of it: uncompressed only (an RLE
// or embedded JPEG/PNG one could claim any size), at most pure::PIXELS_MOST, its rows all there.
pub(crate) unsafe fn dib_png(f: &IWICImagingFactory, dib: &[u8]) -> Result<Vec<u8>, &'static str> {
    let word = |i: usize| dib.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(header), Some(width), Some(height), Some(compression), Some(used)) = (word(0), word(4), word(8), word(16), word(32)) else {
        return Err(NOT_ADDED);
    };
    let (header, used) = (header as usize, used as u64);
    let (w, h) = ((width as i32).unsigned_abs(), (height as i32).unsigned_abs());
    let bits = dib.get(14..16).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    if !matches!(compression, 0 | 3 | 6) {
        return Err(TOO_BIG);
    }
    if w == 0 || h == 0 || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) || header < 40 || used > 256 {
        return Err(NOT_ADDED);
    }
    if !pure::pixels_fit(w, h) {
        return Err(TOO_BIG);
    }
    let masks = match (header, compression) {
        (40, 3) => 12, // BI_BITFIELDS: three masks after a BITMAPINFOHEADER
        (40, 6) => 16, // BI_ALPHABITFIELDS: four
        _ => 0,
    };
    let colors = if used > 0 {
        used
    } else if bits <= 8 {
        1u64 << bits
    } else {
        0
    };
    let start = header as u64 + masks + colors * 4;
    let stride = (w as u64 * bits as u64).div_ceil(32) * 4;
    if start + stride * h as u64 > dib.len() as u64 {
        return Err(NOT_ADDED);
    }
    let mut bmp = Vec::with_capacity(14 + dib.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&((14 + start) as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    let (mut px, w, h) = with_frame(f, &bmp, |frame| {
        let (fw, fh) = size_of_frame(frame).filter(|&s| s == (w, h))?;
        let rgba = f.CreateFormatConverter().ok()?;
        rgba.Initialize(frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut px = vec![0u8; (fw as usize) * (fh as usize) * 4];
        rgba.CopyPixels(std::ptr::null(), fw * 4, &mut px).ok()?;
        Some((px, fw, fh))
    })
    .ok_or(NOT_ADDED)?;
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
    let bitmap = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppRGBA, w * 4, &px).map_err(|_| NOT_ADDED)?;
    thumbs::encode_png(f, &bitmap.cast().map_err(|_| NOT_ADDED)?).ok_or(NOT_ADDED)
}

// Blobs no note names that are older than an hour go (pure::sweep_pick); `done`: the notes file was read whole, so
// `kept` is every blob a note names (after a failed or refused read nothing goes)
pub fn sweep(done: bool, kept: Vec<String>) {
    if !done {
        return;
    }
    let Ok(dir) = std::fs::read_dir(paths::notes_files_dir()) else { return };
    let blobs: Vec<(String, Duration)> =
        dir.flatten().filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.metadata().ok()?.modified().ok()?.elapsed().unwrap_or_default()))).collect();
    for name in pure::sweep_pick(done, &blobs, &kept) {
        let _ = std::fs::remove_file(blob_path(&name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // N77: only documents, sheets, slides, pictures, sound and video open; everything else, known or not, is shown in its
    // folder
    #[test]
    fn programs_and_links_are_shown_in_their_folder() {
        for name in ["setup.exe", "Rondell.lnk", "site.url", "tool.ps1", "run.BAT", "x.cmd", "script.ahk", "a.vbs", "app.msi", "x.py"] {
            assert!(shown_in_folder(name), "{name}");
        }
        for name in [
            "a.pyz",
            "b.sh",
            "c.rdp",
            "d.library-ms",
            "e.search-ms",
            "f.theme",
            "g.iso",
            "h.vhdx",
            "i.appxbundle",
            "j.msu",
            "k.xll",
            "l.wsb",
            "m.jnlp",
            "n.img",
            "o.vhd",
            "p.docm",
            "q.xlsm",
            "r.html",
            "s.svg",
            "archive.zip",
            "README",
            "x.unknownext",
        ] {
            assert!(shown_in_folder(name), "{name}");
        }
        for name in [
            "Отчёт.pdf",
            "写真.jpg",
            "notes.txt",
            "a.MD",
            "b.docx",
            "c.odt",
            "d.rtf",
            "e.xlsx",
            "f.csv",
            "g.pptx",
            "h.heic",
            "i.mp3",
            "j.flac",
            "k.mp4",
            "l.MKV",
        ] {
            assert!(!shown_in_folder(name), "{name}");
        }
        let r = |dir| FileSrc::Ref { path: String::new(), vol: String::new(), rel: String::new(), fid: String::new(), dir };
        assert_eq!(
            [
                kind_of("a.MP4", &r(false)),
                kind_of("b.pdf", &r(false)),
                kind_of("c.heic", &r(false)),
                kind_of("Trips.2024", &r(true)),
                kind_of("d.lnk", &r(false))
            ],
            ["video", "pdf", "image", "folder", "file"]
        );
        assert_eq!(kind_of("Pasted image.png", &FileSrc::Copy { blob: String::new(), bytes: 0, w: 0, h: 0 }), "image");
    }

    // Real files: a shortcut's place on its volume and its id; the row's line for a file, a folder (counted up to 999+),
    // a gone file
    #[test]
    fn shortcuts_and_their_lines() {
        // Outside %TEMP%, where a drop is a copy
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("rondell-notes-files-{}", std::process::id())).join("Документы").join("写真");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Отчёт.txt");
        std::fs::write(&file, vec![b'x'; 2048]).unwrap();
        let (made, hud) = take(vec![file.clone(), dir.clone(), dir.join("gone.txt")]);
        assert!(hud.is_none());
        assert_eq!(made.iter().map(|m| (m.name.as_str(), m.fact.kind)).collect::<Vec<_>>(), [("Отчёт.txt", "file"), ("写真", "folder")]);
        let FileSrc::Ref { path, vol, rel, fid, dir: false } = &made[0].src else { panic!("a shortcut") };
        assert_eq!(path, &file.to_string_lossy());
        assert!(vol.starts_with(r"\\?\Volume{") && vol.ends_with('\\') && path.ends_with(rel.as_str()) && !rel.starts_with('\\'), "{vol} {rel}");
        assert_eq!(fid.len(), 32);
        assert_eq!(made[0].fact.meta, "Документы › 写真 · 2 KB");
        assert_eq!(made[1].fact.meta, "rondell-notes-files-".to_string() + &std::process::id().to_string() + " › Документы · 1 item");
        for i in 0..1000 {
            std::fs::write(dir.join(format!("{i}.txt")), "").unwrap();
        }
        let f = NoteFile { id: "00000000000000a1".into(), name: "写真".into(), src: made[1].src.clone() };
        assert!(check(vec![f.clone()])[0].fact.meta.ends_with(" · 999+ items"));
        std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap()).unwrap();
        let gone = &check(vec![f])[0];
        assert_eq!((gone.fact.state, gone.fact.meta.as_str()), ("missing", ""));
        // An image's line: its size in bytes at once, in px once the shell's System.Image properties are read (props)
        let png = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("rondell.png");
        let (made, _) = take(vec![png]);
        assert!(made[0].fact.kind == "image" && made[0].fact.meta.ends_with(" KB"), "{}", made[0].fact.meta);
        assert!(matches!(made[0].src, FileSrc::Ref { .. }), "a file outside %TEMP% is a shortcut");
        let mut lines = Vec::new();
        let f = NoteFile { id: "00000000000000b1".into(), name: made[0].name.clone(), src: made[0].src.clone() };
        props(vec![f.clone(), NoteFile { id: "00000000000000b2".into(), ..f }], |c| lines.push(c.fact.meta));
        assert!(lines.len() == 2 && lines[0].contains(" × "), "{lines:?}");
    }

    // A property read busy on a file for STUCK hangs it: never read again, and with PROPS_MOST stuck none starts
    #[test]
    fn hung_property_reads_are_left_out() {
        let t0 = Instant::now();
        let mut r = Reads { next: 0, busy: Vec::new(), hung: Vec::new() };
        assert!(r.start(r"C:\a.mp4", t0).is_some());
        let later = t0 + STUCK + Duration::from_secs(1);
        assert!(r.start(r"C:\a.mp4", later).is_none(), "the file it hung on");
        assert!(r.start(r"C:\b.mp4", later).is_some(), "another file still");
        for (i, p) in ["c", "d", "e"].iter().enumerate() {
            r.start(p, t0 + Duration::from_secs(i as u64)).unwrap();
        }
        let much_later = t0 + STUCK * 3;
        assert!(r.start(r"C:\new.jpg", much_later).is_none(), "{PROPS_MOST} reads stuck: none starts");
        r.busy.clear();
        assert!(r.start(r"C:\new.jpg", much_later).is_some(), "they came back");
    }

    // One drop or paste adds at most TAKE_MOST files; the HUD says so
    #[test]
    fn a_drop_adds_at_most_64() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("rondell-notes-many-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths: Vec<PathBuf> = (0..70).map(|i| dir.join(format!("{i}.txt"))).collect();
        for p in &paths {
            std::fs::write(p, "x").unwrap();
        }
        let (made, hud) = take(paths.clone());
        assert_eq!((made.len(), hud.as_deref()), (TAKE_MOST, Some(FIRST_ONLY)));
        assert_eq!(made[63].name, "63.txt");
        assert_eq!(take(paths[..64].to_vec()).1, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // N77 by the file's real name: an 8.3 name (REPORT~1.PDF for Report.pdfx) still shows it in its folder; a folder
    // opens whatever its name, a file whose name can't be read is shown
    #[test]
    fn short_names_are_shown_in_their_folder() {
        use windows::Win32::Storage::FileSystem::GetShortPathNameW;
        for name in ["fix.msp", "help.chm", "x.diagcab", "app.appinstaller", "a.wsc", "b.sct"] {
            assert!(shown_in_folder(name), "{name}");
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("rondell-notes-short-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let short_of = |long: &Path| {
            let mut buf = vec![0u16; 1024];
            let n = unsafe { GetShortPathNameW(&HSTRING::from(long.as_os_str()), Some(&mut buf)) } as usize;
            assert!(n > 0);
            String::from_utf16_lossy(&buf[..n])
        };
        for long in ["installer package.appinstaller", "Report.pdfx"] {
            std::fs::write(dir.join(long), "<x/>").unwrap();
            let short = short_of(&dir.join(long));
            assert!(shown_at(&name_of(&short), &short), "{short}");
        }
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert!(!shown_at("notes.txt", &dir.join("notes.txt").to_string_lossy()));
        assert!(shown_at("notes.txt", &dir.join("missing.txt").to_string_lossy()), "its real name unknown");
        let folder = dir.join("Tools.exe");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!shown_at("Tools.exe", &folder.to_string_lossy()), "a folder opens");
        // A folder named like a shell namespace junction (name.{CLSID}) opens a shell object, not itself: shown in its folder
        let clsid = "Tools.{0A1B2C3D-0000-4000-8000-00000000BEEF}";
        let shell = dir.join(clsid);
        std::fs::create_dir_all(&shell).unwrap();
        assert!(shown_at(clsid, &shell.to_string_lossy()));
        assert!(shown_at("Tools", &shell.to_string_lossy()), "by its real name too");
        assert!(junction("x.{645ff040-5081-101b-9f08-00aa002f954e}") && !junction("Trips.2024") && !junction("a.{}") && !junction("{abc}"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // A link at a note's file's path isn't followed as the note shows: a symlink to a share is never contacted unasked (a
    // junction stands in when symlinks need rights the test hasn't)
    #[test]
    fn links_are_not_followed_on_show() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("rondell-notes-links-{}", std::process::id()));
        let (target, joined) = (root.join("real"), root.join("joined"));
        std::fs::create_dir_all(&target).unwrap();
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&joined).arg(&target).output().unwrap().status.success());
        let at = |p: &Path, dir| FileSrc::Ref { path: p.to_string_lossy().into_owned(), vol: String::new(), rel: String::new(), fid: "0".repeat(32), dir };
        assert!(link(&joined.to_string_lossy()) && !link(&target.to_string_lossy()));
        assert_eq!(on_worker(|| refind(&at(&joined, true), false)), Found::Here(None));
        let share = root.join("share.txt");
        if std::os::windows::fs::symlink_file(r"\\rondell-no-such-host\share\a.txt", &share).is_ok() {
            let t = Instant::now();
            assert!(link(&share.to_string_lossy()) && open_attrs(&share.to_string_lossy()).is_some(), "the link itself, not its target");
            assert_eq!(on_worker(|| refind(&at(&share, false), false)), Found::Here(None));
            assert!(t.elapsed() < Duration::from_secs(1), "not looked at");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    // A Note step's made file: a copy that outlives the temp file it came from, listed by its own kind and size; what isn't a
    // made type, or is over the limit, adds nothing
    #[test]
    fn made_file_is_a_copy() {
        let from = std::env::temp_dir().join(format!("rondell-made-note-{}.mp3", std::process::id()));
        std::fs::write(&from, b"ID3 made-file-is-a-copy").unwrap();
        let (made, why) = made_file(&from, "Generated.mp3");
        assert_eq!((made.len(), why), (1, None));
        std::fs::remove_file(&from).unwrap();
        let m = &made[0];
        let FileSrc::Copy { blob, .. } = &m.src else { panic!("a copy") };
        assert!(pure::blob_ok(blob) && blob.ends_with(".mp3"), "{blob}");
        assert_eq!(std::fs::read(blob_path(blob)).unwrap(), b"ID3 made-file-is-a-copy");
        assert_eq!((m.name.as_str(), m.fact.kind), ("Generated.mp3", kind_of("Generated.mp3", &m.src)));
        assert_ne!(m.fact.kind, "image", "a sound isn't an image row");
        let _ = std::fs::remove_file(blob_path(blob));
        assert_eq!(copy_made(&from, "Generated.exe").err(), Some(NOT_ADDED));
        assert_eq!(copy_made(&from, "Generated.mp3").err(), Some(NOT_ADDED), "gone");
    }

    // Two writes of one new blob at once: each through its own temporary name, both succeed, one blob, nothing left over
    #[test]
    fn one_blob_written_twice_at_once() {
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i * 7) as u8).collect();
        let saved: Vec<Option<FileSrc>> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..6).map(|_| s.spawn(|| save_copy(&bytes, "png", 1, 1))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        assert!(saved.iter().all(|s| s.is_some() && *s == saved[0]));
        let Some(FileSrc::Copy { blob, .. }) = &saved[0] else { panic!() };
        assert_eq!(std::fs::read(blob_path(blob)).unwrap(), bytes);
        let stem = blob.trim_end_matches(".png").to_string();
        let left: Vec<_> = std::fs::read_dir(paths::notes_files_dir())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&stem) && e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(left.is_empty());
        let _ = std::fs::remove_file(blob_path(blob));
    }

    fn png_bytes(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        on_worker(|| unsafe { thumbs::png(&wic().unwrap(), &vec![alpha; (w * h * 4) as usize], w, h).unwrap() })
    }

    // A file dropped from %TEMP% (a browser's dragged image) is copied, its bytes as they are; one that isn't an image,
    // or is over 25 MB, isn't added and the HUD says why
    #[test]
    fn temp_drops_are_copied() {
        let tag = format!("rondell-temp-drop-{}", std::process::id());
        let png = std::env::temp_dir().join(format!("{tag}-猫.png"));
        let bytes = png_bytes(3, 2, 255);
        std::fs::write(&png, &bytes).unwrap();
        let (made, hud) = take(vec![png.clone()]);
        let FileSrc::Copy { blob, bytes: n, w: 3, h: 2 } = &made[0].src else { panic!("a copy") };
        assert!(hud.is_none() && pure::blob_ok(blob) && blob.ends_with(".png") && *n == bytes.len() as u64);
        assert_eq!((made[0].name.as_str(), made[0].fact.meta.as_str()), (format!("{tag}-猫.png").as_str(), "3 × 2"));
        assert_eq!(std::fs::read(blob_path(blob)).unwrap(), bytes, "the blob is written when the attach is made");
        let txt = std::env::temp_dir().join(format!("{tag}.txt"));
        std::fs::write(&txt, "x").unwrap();
        let big = std::env::temp_dir().join(format!("{tag}-big.png"));
        std::fs::File::create(&big).unwrap().set_len(pure::COPY_MAX + 1).unwrap();
        assert_eq!(take(vec![txt.clone()]), (Vec::new(), Some(NOT_ADDED.into())));
        let (made, hud) = take(vec![big.clone(), png.clone()]);
        assert_eq!((made.len(), hud.as_deref()), (1, Some(TOO_BIG)), "the others still come");
        for f in [&png, &txt, &big] {
            let _ = std::fs::remove_file(f);
        }
        let _ = std::fs::remove_file(blob_path(blob));
    }

    // Pasted pixels: the clipboard's PNG kept as it is, a DIB made a PNG (all-zero alpha is opaque), each one blob by
    // its sha256
    #[test]
    fn pasted_pixels_are_copied() {
        let png = png_bytes(4, 4, 128);
        let (a, _) = on_worker(|| copy_pixels(&png, true));
        let (b, _) = on_worker(|| copy_pixels(&png, true));
        let (FileSrc::Copy { blob, w: 4, h: 4, .. }, FileSrc::Copy { blob: again, .. }) = (&a[0].src, &b[0].src) else { panic!("copies") };
        assert_eq!((blob, a[0].name.as_str()), (again, PASTED));
        assert_eq!(std::fs::read(blob_path(blob)).unwrap(), png);
        // A BITMAPINFOHEADER (w, h, bits, compression) and its pixels
        let header = |w: u32, h: u32, bits: u16, compression: u32| {
            let mut d = Vec::new();
            for v in [40u32, w, h] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            d.extend_from_slice(&1u16.to_le_bytes());
            d.extend_from_slice(&bits.to_le_bytes());
            d.extend_from_slice(&compression.to_le_bytes());
            d.extend_from_slice(&[0; 20]);
            d
        };
        // Refused before anything is made of it: more pixels than PIXELS_MOST (u32 sides that overflow a u32 product),
        // an RLE one (it could claim any size), one whose rows aren't all there
        for (dib, why) in [
            (header(100_000, 100_000, 32, 0), TOO_BIG),
            (header(u32::MAX >> 1, 3, 32, 0), TOO_BIG),
            (header(2, 1, 8, 1), TOO_BIG),
            (header(100, 100, 32, 0), NOT_ADDED),
        ] {
            let dib = [dib, vec![0; 64]].concat();
            assert_eq!(on_worker(|| copy_pixels(&dib, false)), (Vec::new(), Some(why.to_string())));
        }
        // A 2 x 1 BI_RGB 32-bit DIB, bottom-up, alpha 0
        let mut dib = header(2, 1, 32, 0);
        dib.extend_from_slice(&[255, 0, 0, 0, 0, 0, 255, 0]);
        let (c, hud) = on_worker(|| copy_pixels(&dib, false));
        let FileSrc::Copy { blob: made, w: 2, h: 1, .. } = &c[0].src else { panic!("a copy: {hud:?}") };
        let px = on_worker(|| unsafe {
            let f = wic().unwrap();
            let bytes = std::fs::read(blob_path(made)).unwrap();
            with_frame(&f, &bytes, |frame| {
                let rgba = f.CreateFormatConverter().ok()?;
                rgba.Initialize(frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None::<&IWICPalette>, 0.0, WICBitmapPaletteTypeCustom).ok()?;
                let mut px = vec![0u8; 8];
                rgba.CopyPixels(std::ptr::null(), 8, &mut px).ok()?;
                Some(px)
            })
        });
        assert_eq!(px, Some(vec![0, 0, 255, 255, 255, 0, 0, 255]), "blue then red, opaque");
        assert_eq!(on_worker(|| copy_pixels(b"not an image", false)).1.as_deref(), Some(NOT_ADDED));
        for f in [blob, made] {
            let _ = std::fs::remove_file(blob_path(f));
        }
    }

    // A real file renamed and moved within its volume is found by its id and its new place kept; one in a recycle bin is
    // missing, one whose volume isn't here offline, a network path isn't looked at until clicked
    #[test]
    fn moved_files_are_found_again() {
        let root = std::env::temp_dir().join(format!("rondell-refind-{}", std::process::id()));
        let (here, there) = (root.join("Документы"), root.join("b").join("深い"));
        std::fs::create_dir_all(&here).unwrap();
        std::fs::create_dir_all(&there).unwrap();
        let first = here.join("Отчёт.txt");
        std::fs::write(&first, "x").unwrap();
        let src = on_worker(|| refer(&first.to_string_lossy())).unwrap();
        assert_eq!(on_worker(|| refind(&src, false)), Found::Here(None), "where it was");
        let moved = there.join("Отчёт 2.txt");
        std::fs::rename(&first, &moved).unwrap();
        let Found::Here(Some(FileSrc::Ref { path, rel, fid, .. })) = on_worker(|| refind(&src, false)) else { panic!("found by its id") };
        assert!(path.eq_ignore_ascii_case(&canonical(&moved)) && path.ends_with(rel.as_str()), "{path} {rel}");
        assert!(matches!(&src, FileSrc::Ref { fid: was, .. } if *was == fid));
        // check(): the note keeps its new place and name
        let f = NoteFile { id: "00000000000000a1".into(), name: "Отчёт.txt".into(), src: src.clone() };
        let c = check(vec![f]).remove(0);
        assert_eq!((c.fact.state, c.moved.as_ref().map(|(name, _)| name.as_str())), ("ok", Some("Отчёт 2.txt")));
        // Another file now at its old path isn't it: the original is followed by its id
        std::fs::write(&first, "another").unwrap();
        let Found::Here(Some(FileSrc::Ref { path, .. })) = on_worker(|| refind(&src, false)) else { panic!("followed") };
        assert!(path.eq_ignore_ascii_case(&canonical(&moved)), "{path}");
        // Its path on another volume (another disk at its drive letter) isn't it either
        let FileSrc::Ref { path: at, rel, fid, dir, .. } = src.clone() else { unreachable!() };
        let elsewhere = FileSrc::Ref { path: at, vol: r"\\?\Volume{00000000-0000-0000-0000-000000000000}\".into(), rel, fid, dir };
        assert_eq!(on_worker(|| refind(&elsewhere, false)), Found::Offline);
        // Saved anew under its name (the old id gone): the file there, with its new id
        let saved = here.join("Saved.txt");
        std::fs::write(&saved, "v1").unwrap();
        let first_save = on_worker(|| refer(&saved.to_string_lossy())).unwrap();
        std::fs::remove_file(&saved).unwrap();
        std::fs::write(&saved, "v2").unwrap();
        let Found::Here(Some(FileSrc::Ref { path, fid: new_fid, .. })) = on_worker(|| refind(&first_save, false)) else { panic!("saved anew") };
        assert!(path == saved.to_string_lossy() && matches!(&first_save, FileSrc::Ref { fid, .. } if *fid != new_fid));
        std::fs::remove_file(&first).unwrap();
        // In a recycle bin: deleted, though its id still finds it
        let bin = root.join("$Recycle.Bin").join("S-1-5-21");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::rename(&moved, bin.join("$R1AB2.txt")).unwrap();
        assert_eq!(on_worker(|| refind(&src, false)), Found::Missing);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(on_worker(|| refind(&src, true)), Found::Missing, "gone");
        // A volume that isn't here (a USB disk unplugged)
        let r = |path: &str, vol: &str| FileSrc::Ref { path: path.into(), vol: vol.into(), rel: r"Photos\a.jpg".into(), fid: "0".repeat(32), dir: false };
        let away = r(r"C:\rondell-no-such-folder\a.jpg", r"\\?\Volume{00000000-0000-0000-0000-000000000000}\");
        assert_eq!(on_worker(|| refind(&away, false)), Found::Offline);
        assert_eq!(on_worker(|| refind(&r(r"C:\rondell-no-such-folder\a.jpg", ""), false)), Found::Missing, "its drive is here");
        let t = std::time::Instant::now();
        assert_eq!(on_worker(|| refind(&r(r"\\rondell-no-such-host\share\a.jpg", ""), false)), Found::Here(None));
        assert!(t.elapsed() < Duration::from_secs(1), "not looked at");
    }

    // Blobs no note names that are an hour old go, after a read that was done only
    #[test]
    fn unnamed_blobs_are_swept() {
        std::fs::create_dir_all(paths::notes_files_dir()).unwrap();
        let blob = |c: char| format!("{}.png", c.to_string().repeat(64));
        let (old, named, young) = (blob('1'), blob('2'), blob('3'));
        let hours_ago = |h: u64| std::time::SystemTime::now() - Duration::from_secs(3600 * h);
        for (name, at) in [(&old, hours_ago(2)), (&named, hours_ago(9)), (&young, std::time::SystemTime::now())] {
            let f = std::fs::File::create(blob_path(name)).unwrap();
            f.set_modified(at).unwrap();
        }
        sweep(false, Vec::new());
        assert!([&old, &named, &young].iter().all(|b| blob_path(b).exists()), "nothing after a failed read");
        sweep(true, vec![named.clone()]);
        assert_eq!([&old, &named, &young].map(|b| blob_path(b).exists()), [false, true, true]);
        for b in [&named, &young] {
            let _ = std::fs::remove_file(blob_path(b));
        }
    }
}
