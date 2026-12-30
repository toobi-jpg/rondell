// Built-in models: small open models Rondell runs itself, with llama.cpp's llama-server (docs/manual.md, Built-in models). The
// catalog (assets/Rondell.models.json) pins the runtime's release and lists the models by role, with each
// file's sha256 and size, so swapping a model is editing the catalog. Both download on demand (fetch.rs): the runtime
// into %LOCALAPPDATA%\Rondell\runtime\<tag>, the models into builtin.modelsDir or %LOCALAPPDATA%\Rondell\models. A model
// file whose size and sha256 match the catalog counts as installed wherever it came from (an offline copy); its check is
// remembered by size and time (models.verified.json). The server (server.rs) starts on a model's first use.
mod fetch;
mod server;
mod tarbz2;
pub(crate) mod zip;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, MutexGuard, OnceLock,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

use serde_json::{json, Map, Value};
use windows::{
    core::{Interface, HSTRING, PWSTR},
    Win32::{
        Foundation::{CloseHandle, LocalFree, ERROR_SUCCESS, HANDLE, HLOCAL},
        Graphics::Dxgi::{CreateDXGIFactory1, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE},
        Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_CONNECTIVITY_IPV4_NOTRAFFIC, NLM_CONNECTIVITY_IPV6_NOTRAFFIC},
        Security::{
            Authorization::{ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT},
            GetAce, GetTokenInformation, TokenUser, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
};

pub use fetch::{random_hex, sha256_file, Sha256};
pub(crate) use server::{clean_env, job, physical_cores, resume, tie};
pub use server::{listeners, Lease};

use super::{engine, provider, reply_later, rings, route, send, spawn_job, CancelToken, CoreMsg};
use crate::{http, paths, pure, store};

// The roles of models that chat (presets can use these); "embed" is the embedding model (EMBED_ROLE), "rerank" file
// search's reranker (RERANK_ROLE), "voice" voice input's (VOICE_ROLE)
pub const CHAT_ROLES: [&str; 3] = ["general", "general-light", "minimal"];

// --- The catalog ---

#[derive(Clone, Debug, PartialEq)]
pub struct CatFile {
    pub kind: String, // model | mmproj (the vision file) | zip (llama.cpp's runtime) | runtime (a model's own, an archive)
    pub name: String, // its name in the folder
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    pub keep: Vec<String>, // an archive's (pure::ARCHIVE): the files it unpacks into its folder (unpacked); else none
}

#[derive(Clone, Debug)]
pub struct CatModel {
    pub id: String,
    pub name: String,
    pub role: String,
    pub license: String,
    pub license_url: String,
    pub min_ram_gb: f64,
    pub vision: bool,
    pub args: Vec<String>, // llama-server's, from the entry's "server"
    pub files: Vec<CatFile>,
    pub runtime: Option<Runtime>, // its own (voice input's sherpa-onnx): never llama-server's model
}

#[derive(Clone, Debug)]
pub struct Runtime {
    pub name: String,
    pub tag: String,
    pub file: CatFile,
    pub license: String,
    pub license_url: String,
}

pub struct Catalog {
    pub runtime: Runtime, // llama.cpp's
    pub models: Vec<CatModel>,
}

impl Catalog {
    // llama.cpp's and the models' own
    fn runtimes(&self) -> impl Iterator<Item = &Runtime> {
        std::iter::once(&self.runtime).chain(self.models.iter().filter_map(|m| m.runtime.as_ref()))
    }
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

// A file entry, or why it can't be one: https only, a plain name, a sha256 and a size; an archive (a model's
// ".tar.bz2", a model's own runtime) lists the plain names it keeps ("keep")
fn cat_file(v: &Value, kind: &str) -> Result<CatFile, String> {
    let mut f = CatFile {
        kind: kind.into(),
        name: s(v, "name"),
        url: s(v, "url"),
        sha256: s(v, "sha256").to_ascii_lowercase(),
        bytes: v["bytes"].as_u64().unwrap_or(0),
        keep: Vec::new(),
    };
    let archive = kind != "zip" && pure::archive_dir(&f.name).is_some();
    if archive {
        f.keep = v["keep"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    }
    let name_ok = archive || kind != "runtime" && pure::download_name_ok(&f.name, if kind == "zip" { ".zip" } else { ".gguf" });
    let keep_ok = !archive || !f.keep.is_empty() && f.keep.iter().all(|k| !k.is_empty() && pure::download_name_ok(k, ""));
    if !name_ok || !keep_ok || !f.url.starts_with("https://") || f.sha256.len() != 64 || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit()) || f.bytes == 0 {
        return Err(format!("a file of the catalog isn't valid: {}", f.name));
    }
    Ok(f)
}

// llama-server's arguments from an entry's "server" block: only the settings Rondell knows, never where it listens
fn server_args(v: &Value) -> Vec<String> {
    let mut a = vec!["-c".to_string(), v["ctx"].as_u64().unwrap_or(8192).clamp(512, 32_768).to_string()];
    if let Some(p) = v["pooling"].as_str().filter(|p| ["none", "mean", "cls", "last", "rank"].contains(p)) {
        a.extend(["--pooling".into(), p.into()]);
    }
    if v["embedding"] == true {
        a.push("--embedding".into());
    }
    if v["rerank"] == true {
        a.push("--rerank".into());
    }
    if let Some(k) = v.get("chatTemplateKwargs").filter(|k| k.is_object()) {
        a.extend(["--chat-template-kwargs".into(), k.to_string()]);
    }
    a
}

// A runtime entry: llama.cpp's release zip (kind "zip"), or a model's own runtime, an archive (kind "runtime")
fn runtime_of(r: &Value, kind: &str) -> Result<Runtime, String> {
    let tag = s(r, "tag");
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return Err("the catalog names no runtime".into());
    }
    // The download's own name is "file" ("name" is the runtime's)
    let mut file = r.clone();
    file["name"] = r["file"].clone();
    Ok(Runtime { name: s(r, "name"), tag, file: cat_file(&file, kind)?, license: s(r, "license"), license_url: s(r, "licenseUrl") })
}

pub fn parse(v: &Value) -> Result<Catalog, String> {
    let runtime = runtime_of(&v["runtime"], "zip")?;
    let mut models = Vec::new();
    for m in v["models"].as_array().into_iter().flatten() {
        let id = s(m, "id");
        let files: Result<Vec<CatFile>, String> =
            m["files"].as_array().into_iter().flatten().map(|f| cat_file(f, if f["kind"] == "mmproj" { "mmproj" } else { "model" })).collect();
        let own = m.get("runtime").map(|r| runtime_of(r, "runtime")).transpose();
        // An entry that isn't whole is left out, not the catalog
        let (Ok(files), Ok(own)) = (files, own) else {
            crate::log(&format!("built-in: catalog entry {id} left out (a file isn't valid)"));
            continue;
        };
        // Its own runtime unpacks into a folder of its own (runtime\<tag>), never llama.cpp's
        let shared_tag = own.as_ref().is_some_and(|r| r.tag == runtime.tag);
        if id.is_empty() || shared_tag || files.iter().filter(|f| f.kind == "model").count() != 1 || models.iter().any(|x: &CatModel| x.id == id) {
            crate::log(&format!("built-in: catalog entry {id} left out"));
            continue;
        }
        models.push(CatModel {
            name: if s(m, "name").is_empty() { id.clone() } else { s(m, "name") },
            id,
            role: s(m, "role"),
            license: s(m, "license"),
            license_url: s(m, "licenseUrl"),
            min_ram_gb: m["minRamGb"].as_f64().unwrap_or(0.0),
            vision: m["capabilities"]["vision"] == true && files.iter().any(|f| f.kind == "mmproj"),
            args: server_args(&m["server"]),
            files,
            runtime: own,
        });
    }
    Ok(Catalog { runtime, models })
}

// The catalog built into the exe (assets.rs), never a file beside it: an update's bundled model is checked against it
// (update.rs), and an edit needs a rebuild
pub fn load() -> Result<Catalog, String> {
    let v: Value = serde_json::from_str(crate::assets::MODELS_JSON).map_err(|e| format!("Rondell.models.json: {e}"))?;
    parse(&v)
}

// --- Where the files are ---

// Settings' folder (an absolute path) or the default
pub fn models_dir(settings: &Value) -> PathBuf {
    let d = settings["builtin"]["modelsDir"].as_str().unwrap_or("").trim();
    if !d.is_empty() && Path::new(d).is_absolute() {
        PathBuf::from(d)
    } else {
        paths::default_models_dir()
    }
}

// A folder on another computer (a share, a mapped network drive): its files load only as checked copies here (local_copy)
fn remote(dir: &Path) -> bool {
    const DRIVE_REMOTE: u32 = 4;
    let d = dir.to_string_lossy();
    pure::unc_path(&d) || pure::drive_root(&d).is_some_and(|r| unsafe { GetDriveTypeW(&HSTRING::from(r)) } == DRIVE_REMOTE)
}

// A network folder's file as its copy in this PC's folder, hashed as it's copied: what loads is what was checked, so a
// file swapped on the share after its check never runs (as install_runtime's offline zip). The share stays the source:
// a file gone from it doesn't load from an old copy. None: not there, or not the catalog's.
fn local_copy(src: &Path, here: &Path, f: &CatFile, cancel: &CancelToken) -> Result<Option<PathBuf>, String> {
    if stamp(src).is_none_or(|(len, _)| len != f.bytes) {
        return Ok(None);
    }
    let local = here.join(&f.name);
    if have(&local, f) == Have::Ok {
        return Ok(Some(local));
    }
    // Two loads of one file copy it once; a load of another file never waits for it, and a wait can be cancelled
    static COPYING: Mutex<Vec<String>> = Mutex::new(Vec::new());
    struct Copying(String);
    impl Drop for Copying {
        fn drop(&mut self) {
            COPYING.lock().unwrap_or_else(|e| e.into_inner()).retain(|k| *k != self.0);
        }
    }
    let _copying = loop {
        let mut c = COPYING.lock().unwrap_or_else(|e| e.into_inner());
        if !c.contains(&key(&local)) {
            c.push(key(&local));
            break Copying(key(&local));
        }
        drop(c);
        if !cancel.sleep(Duration::from_millis(200)) {
            return Err(http::Error::Cancelled.to_string());
        }
    };
    match have(&local, f) {
        Have::Ok => return Ok(Some(local)),
        Have::Unchecked | Have::Failed(_) if check(&local, f, cancel, &mut |_| {})? => return Ok(Some(local)),
        _ => {}
    }
    std::fs::create_dir_all(here).map_err(|e| format!("{}: {e}", here.display()))?;
    let part = fetch::part(&local);
    let sum = fetch::copy_sha256(src, &part, cancel);
    if sum.as_deref() != Ok(f.sha256.as_str()) {
        let _ = std::fs::remove_file(&part);
        if sum.is_ok() {
            crate::log(&format!("built-in: {} doesn't match the catalog", f.name));
        }
        return sum.map(|_| None);
    }
    if let Err(e) = std::fs::rename(&part, &local) {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{}: {e}", local.display()));
    }
    remember(&local, Some(Ok(f.sha256.clone())));
    Ok(Some(local))
}

fn runtime_exe(rt: &Runtime) -> PathBuf {
    paths::runtime_dir().join(&rt.tag).join("llama-server.exe")
}

// A runtime's folder has what runs: llama-server.exe, or every file an archive runtime keeps
fn runtime_installed(rt: &Runtime) -> bool {
    let dir = paths::runtime_dir().join(&rt.tag);
    match rt.file.keep.is_empty() {
        true => runtime_exe(rt).is_file(),
        false => rt.file.keep.iter().all(|k| dir.join(k).is_file()),
    }
}

// The tag of the llama.cpp that runs the models: the catalog's, else an older release's still in runtime\ (the pin moved
// and its download hasn't come yet: the models keep working meanwhile). None: neither is here.
fn llama_runtime(cat: &Catalog) -> Option<String> {
    if runtime_installed(&cat.runtime) {
        return Some(cat.runtime.tag.clone());
    }
    older_runtime(&paths::runtime_dir(), &cat.runtimes().map(|r| r.tag.as_str()).collect::<Vec<_>>())
}

// A folder in dir no catalog runtime (tags) names, whole (not a .part being unpacked, nor a .gone being cleared) and
// with llama-server.exe and its record (never one without: its files are checked against that before it runs); the
// highest tag of several
fn older_runtime(dir: &Path, tags: &[&str]) -> Option<String> {
    let whole = |n: &str| !tags.contains(&n) && !n.ends_with(".part") && !n.ends_with(".gone");
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| whole(n) && dir.join(n).join("llama-server.exe").is_file() && dir.join(n).join(RECORD).is_file())
        .max_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
}

// An older llama.cpp serves: the pinned one downloads in the background, once a session (install_runtime: checked before
// it's renamed into place, N39). No row shows it; the status after it names the new release.
fn update_runtime(models: &Path) {
    static TRIED: AtomicBool = AtomicBool::new(false);
    if TRIED.swap(true, Ordering::Relaxed) {
        return;
    }
    let models = models.to_path_buf();
    spawn_job("built-in runtime", move || {
        let Ok(cat) = load() else { return };
        match install_runtime(&cat, &cat.runtime, &models, &CancelToken::new(), &mut |_, _| {}) {
            Err(e) => crate::log(&format!("built-in: runtime {} didn't download ({e})", cat.runtime.tag)),
            Ok(()) => {
                let mut st = status(&store::snapshot(), false);
                st["id"] = Value::Null;
                send(CoreMsg::Reply(st));
            }
        }
    });
}

#[derive(Debug, PartialEq)]
enum Have {
    Ok,
    Unchecked,      // the right size, its sum not checked yet (an offline copy, a shared folder this session, a lost cache)
    Failed(String), // its check couldn't read it: not checked again on its own until it changes ("": an older cancelled one)
    Packed,         // an archive that matches, not unpacked yet (a Download unpacks it)
    Partial(u64),
    Missing,
}

// The folder an archive unpacks into, beside it; None: not an archive
fn unpacked(path: &Path, f: &CatFile) -> Option<PathBuf> {
    pure::archive_dir(&f.name).filter(|_| !f.keep.is_empty()).map(|d| path.with_file_name(d))
}

// What a check found for a file of the catalog's size, at that size and time: its sum, or why it couldn't be read
struct Seen {
    len: u64,
    t: u64,
    sum: Result<String, String>,
}

// Checks by path. Only sums of files in the default folder are kept on disk (models.verified.json): a file in a folder
// Settings names (a share others may write to) is hashed again in each session before it's first loaded.
fn seen() -> MutexGuard<'static, Option<HashMap<String, Seen>>> {
    static V: Mutex<Option<HashMap<String, Seen>>> = Mutex::new(None);
    let mut g = V.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let text = std::fs::read_to_string(verified_file()).unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        let map =
            v.as_object().into_iter().flatten().filter(|(k, _)| kept(k)).filter_map(|(k, e)| {
                Some((k.clone(), Seen { len: e["bytes"].as_u64()?, t: e["modified"].as_u64()?, sum: Ok(e["sha256"].as_str()?.to_string()) }))
            });
        *g = Some(map.collect());
    }
    g
}

fn verified_file() -> PathBuf {
    // A test's checks (models in a folder of its own) never rewrite the installed Rondell's record
    if cfg!(test) {
        return std::env::temp_dir().join("rondell-test-models.verified.json");
    }
    paths::local_dir().join("models.verified.json")
}

// A path (key) in the default folder, whose check may be remembered across sessions
fn kept(key: &str) -> bool {
    Path::new(key).parent().is_some_and(|p| p.to_string_lossy() == self::key(&paths::default_models_dir()))
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some((m.len(), t))
}

fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

// An unpacked archive's record (tarbz2::unpack writes it): the archive's sha256 and each kept file's bytes, modified
// time and sha256. None: the record or a kept file is missing, or it's another archive's (the catalog pins another)
fn unpacked_record(dir: &Path, f: &CatFile) -> Option<Value> {
    let rec: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(RECORD)).ok()?).ok()?;
    let whole = rec["archive"] == f.sha256.as_str() && f.keep.iter().all(|k| rec["files"][k.as_str()]["sha256"].is_string() && dir.join(k).is_file());
    whole.then_some(rec)
}

// The kept files whose size or time isn't the record's
fn changed<'a>(dir: &Path, f: &'a CatFile, rec: &Value) -> Vec<&'a str> {
    let differs = |k: &str| stamp(&dir.join(k)).is_none_or(|(len, t)| rec["files"][k]["bytes"] != len || rec["files"][k]["modified"] != t);
    f.keep.iter().map(String::as_str).filter(|k| differs(k)).collect()
}

// An archive is there once its folder has every kept file and its record: it gets its name only whole
// (tarbz2::unpack), and the archive goes then. A kept file changed since is hashed against the record (check).
fn have(path: &Path, f: &CatFile) -> Have {
    let dir = unpacked(path, f);
    if let Some((d, rec)) = dir.as_ref().and_then(|d| Some((d, unpacked_record(d, f)?))) {
        return if changed(d, f, &rec).is_empty() { Have::Ok } else { Have::Unchecked };
    }
    match stamp(path) {
        Some((len, t)) if len == f.bytes => {
            let g = seen();
            match g.as_ref().and_then(|m| m.get(&key(path))).filter(|s| s.len == len && s.t == t).map(|s| &s.sum) {
                None => Have::Unchecked,
                Some(Ok(sum)) if *sum == f.sha256 && dir.is_some() => Have::Packed,
                Some(Ok(sum)) if *sum == f.sha256 => Have::Ok,
                // Checked, and another file: a download replaces it
                Some(Ok(_)) => Have::Missing,
                Some(Err(e)) => Have::Failed(e.clone()),
            }
        }
        _ => match std::fs::metadata(fetch::part(path)) {
            Ok(m) => Have::Partial(m.len().min(f.bytes)),
            Err(_) => Have::Missing,
        },
    }
}

// Hashed before a server loads it? Not checked at this size and time, or others can change it (a same-length file with
// its time put back would pass as checked)
fn must_hash(checked: bool, shared: bool) -> bool {
    !checked || shared
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    Me,
    Trusted, // SYSTEM, Administrators, TrustedInstaller, CREATOR OWNER (inherited only: whoever makes the file)
    Other,
}

fn who(sid: &str, me: &str) -> Who {
    const TRUSTED: [&str; 4] = ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464", "S-1-3-0"];
    if sid == me {
        Who::Me
    } else if TRUSTED.contains(&sid) {
        Who::Trusted
    } else {
        Who::Other
    }
}

// Does an allow ACE let another account change the file, or the folder's files? An inherit-only one applies only to
// what's made in the folder later (whose own ACEs are read then).
fn lets_write(who: Who, mask: u32, flags: u32) -> bool {
    // GENERIC_ALL, GENERIC_WRITE, WRITE_OWNER, WRITE_DAC, DELETE, FILE_DELETE_CHILD, FILE_APPEND_DATA (a folder's
    // FILE_ADD_SUBDIRECTORY), FILE_WRITE_DATA (FILE_ADD_FILE)
    const WRITES: u32 = 0x1000_0000 | 0x4000_0000 | 0x8_0000 | 0x4_0000 | 0x1_0000 | 0x40 | 0x4 | 0x2;
    who == Who::Other && flags & INHERIT_ONLY_ACE.0 == 0 && mask & WRITES != 0
}

// Can someone other than us (or the system's own accounts) change the file or its folder? An owner counts as allowed
// WRITE_DAC. Security that can't be read counts as shared. The default folder (under %LOCALAPPDATA%) is ours: not read.
fn shared(path: &Path) -> bool {
    if kept(&key(path)) {
        return false;
    }
    let Some(me) = own_sid() else { return true };
    [path.parent().unwrap_or(path), path].iter().any(|p| others_write(p, me).unwrap_or(true))
}

fn own_sid() -> Option<&'static str> {
    static ME: OnceLock<Option<String>> = OnceLock::new();
    ME.get_or_init(|| unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        // u64s: TOKEN_USER holds a pointer
        let mut buf = [0u64; 64];
        let mut len = 0u32;
        let got = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as _), std::mem::size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        got.ok()?;
        sid_string((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid)
    })
    .as_deref()
}

unsafe fn sid_string(sid: PSID) -> Option<String> {
    let mut s = PWSTR::null();
    ConvertSidToStringSidW(sid, &mut s).ok()?;
    let out = s.to_string().ok();
    LocalFree(Some(HLOCAL(s.0 as _)));
    out
}

// Whether its owner or an allow ACE lets another account change it; None: its security couldn't be read
fn others_write(path: &Path, me: &str) -> Option<bool> {
    let (mut owner, mut dacl, mut sd) = (PSID::default(), std::ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default());
    let info = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let e = unsafe { GetNamedSecurityInfoW(&HSTRING::from(path), SE_FILE_OBJECT, info, Some(&mut owner), None, Some(&mut dacl), None, &mut sd) };
    if e != ERROR_SUCCESS {
        return None;
    }
    let found = (|| unsafe {
        // No DACL: anyone may do anything
        if dacl.is_null() {
            return Some(true);
        }
        let mut aces = vec![(who(&sid_string(owner)?, me), 0x4_0000, 0)];
        for i in 0..(*dacl).AceCount as u32 {
            let mut ace = std::ptr::null_mut();
            GetAce(dacl, i, &mut ace).ok()?;
            let h = &*(ace as *const ACE_HEADER);
            // ACCESS_ALLOWED_ACE_TYPE; a deny ACE only takes away
            if h.AceType == 0 {
                let a = &*(ace as *const ACCESS_ALLOWED_ACE);
                aces.push((who(&sid_string(PSID(&a.SidStart as *const u32 as _))?, me), a.Mask, h.AceFlags as u32));
            }
        }
        Some(aces.into_iter().any(|(w, mask, flags)| lets_write(w, mask, flags)))
    })();
    unsafe { LocalFree(Some(HLOCAL(sd.0))) };
    found
}

// What a check found (None: forget the file), so it isn't hashed again until it changes
fn remember(path: &Path, sum: Option<Result<String, String>>) {
    let mut g = seen();
    let Some(map) = g.as_mut() else { return };
    match stamp(path).zip(sum) {
        Some(((len, t), sum)) => map.insert(key(path), Seen { len, t, sum }),
        None => map.remove(&key(path)),
    };
    let keep: Map<String, Value> = map
        .iter()
        .filter(|(k, _)| kept(k))
        .filter_map(|(k, s)| Some((k.clone(), json!({"bytes": s.len, "modified": s.t, "sha256": s.sum.as_ref().ok()?}))))
        .collect();
    if let Err(e) = std::fs::write(verified_file(), Value::Object(keep).to_string()) {
        crate::log(&format!("built-in: {}: {e}", verified_file().display()));
    }
}

// Is the file the catalog's? Seconds for a big one. A check that can't read the file is remembered too (it would only
// fail again); a cancelled one records nothing, so what an earlier check found stays (a cancelled check that ended
// after a good one would otherwise make the file look broken for the session, and drop its sum from disk).
fn check(path: &Path, f: &CatFile, cancel: &CancelToken, progress: &mut dyn FnMut(u64)) -> Result<bool, String> {
    if let Some(dir) = unpacked(path, f).filter(|d| unpacked_record(d, f).is_some()) {
        return check_unpacked(&dir, f, cancel);
    }
    match fetch::sha256_file(path, cancel, progress) {
        Ok(sum) => {
            let ok = sum == f.sha256;
            remember(path, Some(Ok(sum)));
            if !ok {
                crate::log(&format!("built-in: {} doesn't match the catalog", f.name));
            }
            Ok(ok)
        }
        Err(e) => {
            if !cancel.is_cancelled() {
                remember(path, Some(Err(e.clone())));
            }
            Err(e)
        }
    }
}

// An unpacked archive's changed files hashed against its record: the same bytes, and the record takes their new size
// and time; another file, and the record goes, so the folder counts as missing (a download replaces it)
fn check_unpacked(dir: &Path, f: &CatFile, cancel: &CancelToken) -> Result<bool, String> {
    let mut rec = unpacked_record(dir, f).ok_or_else(|| format!("{}: no record of its files", dir.display()))?;
    for k in changed(dir, f, &rec) {
        let path = dir.join(k);
        if fetch::sha256_file(&path, cancel, &mut |_| {})? != rec["files"][k]["sha256"] {
            crate::log(&format!("built-in: {k} isn't the file {} unpacked", f.name));
            let _ = std::fs::remove_file(dir.join(RECORD));
            return Ok(false);
        }
        let (len, t) = stamp(&path).ok_or_else(|| format!("{}: can't be read", path.display()))?;
        (rec["files"][k]["bytes"], rec["files"][k]["modified"]) = (len.into(), t.into());
    }
    // Whole or not at all: a record cut short would make the folder missing
    let tmp = fetch::part(&dir.join(RECORD));
    std::fs::write(&tmp, rec.to_string()).and_then(|_| std::fs::rename(&tmp, dir.join(RECORD))).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(true)
}

// --- Downloads (Settings: Download, Cancel, Remove) ---

struct Job {
    cancel: CancelToken,
    fetch: bool,         // a download; false: only a check of the files that are there
    phase: &'static str, // runtime | model | checking | unpacking
    got: u64,
    total: u64,
    auto: Option<Uses>, // Rondell's own (fetch_missing) and what it's for; None: a click's
}

fn jobs() -> MutexGuard<'static, HashMap<String, Job>> {
    static J: OnceLock<Mutex<HashMap<String, Job>>> = OnceLock::new();
    J.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// The last download's error per model, until the next try
fn errors() -> MutexGuard<'static, HashMap<String, String>> {
    static E: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    E.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// Downloads a model (and the runtime, the first time), or with fetch false only checks the files that are there. auto:
// started by Rondell for these uses (fetch_missing), not by a click
fn start_job(model: &str, fetch: bool, auto: Option<Uses>) {
    let cancel = CancelToken::new();
    {
        let mut j = jobs();
        if j.contains_key(model) {
            return;
        }
        j.insert(model.into(), Job { cancel: cancel.clone(), fetch, phase: if fetch { "model" } else { "checking" }, got: 0, total: 0, auto });
    }
    errors().remove(model);
    // However the job ends (a panic too), the page hears of it; that status starts no check of its own
    fn done(model: &str) {
        jobs().remove(model);
        let mut st = status(&store::snapshot(), false);
        st["id"] = Value::Null;
        send(CoreMsg::Reply(st));
    }
    struct Done(String);
    impl Drop for Done {
        fn drop(&mut self) {
            done(&self.0);
        }
    }
    let id = model.to_string();
    let started = spawn_job("built-in download", move || {
        let _done = Done(id.clone());
        let r = install(&store::snapshot(), &id, fetch, &cancel);
        match r {
            Err(e) if cancel.is_cancelled() => crate::log(&format!("built-in: {id}: stopped ({e})")),
            Err(e) => {
                crate::log(&format!("built-in: {id}: {e}"));
                errors().insert(id.clone(), e);
            }
            Ok(()) => crate::log(&format!("built-in: {id} {}", if fetch { "downloaded" } else { "checked" })),
        }
    });
    if !started {
        errors().insert(model.into(), "Couldn't start the download".into());
        done(model);
    }
}

// A model's files as its download has them: the embedding model's include the reranker's while file search is on (file
// search's one download; Settings shows them as one, size and state)
fn files_of<'a>(cat: &'a Catalog, m: &'a CatModel, settings: &Value) -> Vec<&'a CatFile> {
    let rerank = cat.models.iter().filter(|r| m.role == EMBED_ROLE && settings["files"]["on"] == true && r.role == RERANK_ROLE);
    m.files.iter().chain(rerank.flat_map(|r| &r.files)).collect()
}

fn install(settings: &Value, id: &str, fetch_files: bool, cancel: &CancelToken) -> Result<(), String> {
    let cat = load()?;
    let m = cat.models.iter().find(|m| m.id == id).ok_or_else(|| format!("{id} isn't in the catalog"))?;
    let dir = models_dir(settings);
    let rt = m.runtime.as_ref().unwrap_or(&cat.runtime);
    let rt_needed = fetch_files && !runtime_installed(rt);
    // With file search on, the embedding model's download brings the reranker too: file search's one download
    let rerank: Vec<&CatFile> = files_of(&cat, m, settings).into_iter().skip(m.files.len()).collect();
    let todo: Vec<&CatFile> = m.files.iter().chain(rerank.iter().copied()).filter(|f| have(&dir.join(&f.name), f) != Have::Ok).collect();
    // A reranker file's failure says so (under the embedding model, and on the File search card)
    let why = |f: &CatFile, e: String| if rerank.iter().any(|r| r.name == f.name) { format!("File search's reranker: {e}") } else { e };
    let total = todo.iter().map(|f| f.bytes).sum::<u64>() + if rt_needed { rt.file.bytes } else { 0 };
    let mut base = 0u64;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut report = |phase: &'static str, got: u64, force: bool| {
        if let Some(j) = jobs().get_mut(id) {
            (j.phase, j.got, j.total) = (phase, got, total);
        }
        // At most four times a second
        if force || last.elapsed() >= Duration::from_millis(250) {
            last = Instant::now();
            send(CoreMsg::Reply(json!({"op": "builtinProgress", "model": id, "phase": phase, "got": got, "total": total})));
        }
    };
    if rt_needed {
        install_runtime(&cat, rt, &dir, cancel, &mut |p, n| report(if p == fetch::Phase::Checking { "checking" } else { "runtime" }, n, false))?;
        base += rt.file.bytes;
    }
    if !todo.is_empty() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    for f in todo {
        install_file(&dir.join(&f.name), f, fetch_files, cancel, &mut |phase, n, force| report(phase, base + n, force)).map_err(|e| why(f, e))?;
        base += f.bytes;
        report("model", base, true);
    }
    Ok(())
}

// One file of a download: checked if it's there unchecked, fetched unless it's the catalog's, an archive unpacked.
// report: (phase, this file's bytes so far, force).
fn install_file(path: &Path, f: &CatFile, fetch_files: bool, cancel: &CancelToken, report: &mut dyn FnMut(&'static str, u64, bool)) -> Result<(), String> {
    let h = have(path, f);
    // The archive itself matched in this pass (checked before, hashed now or just downloaded): only that one is
    // unpacked (N39), never one beside an unpacked folder that checked out
    let mut archive_ok = h == Have::Packed;
    let mut ok = archive_ok;
    if matches!(h, Have::Unchecked | Have::Failed(_)) {
        let folder = unpacked(path, f).is_some_and(|d| unpacked_record(&d, f).is_some());
        report("checking", 0, true);
        match check(path, f, cancel, &mut |n| report("checking", n, false)) {
            Ok(same) => (ok, archive_ok) = (same, same && !folder),
            Err(e) if cancel.is_cancelled() || !fetch_files => return Err(e),
            Err(_) => {} // unreadable: the download replaces it
        }
        if !ok && !fetch_files {
            return Err(format!("{} doesn't match the catalog", f.name));
        }
    }
    if !ok && fetch_files {
        let src = fetch::Source { url: &f.url, sha256: &f.sha256, bytes: f.bytes };
        fetch::download(&src, path, cancel, &mut |p, n| match p {
            fetch::Phase::Fetching => report("model", n, false),
            fetch::Phase::Checking => report("checking", f.bytes, false),
        })
        .map_err(mismatch)?;
        remember(path, Some(Ok(f.sha256.clone())));
        archive_ok = true;
    }
    // An archive unpacks into its folder, then goes; a check alone leaves it packed
    if let Some(to) = unpacked(path, f).filter(|_| fetch_files && archive_ok) {
        report("unpacking", 0, true);
        tarbz2::unpack(path, &to, &f.keep, &f.sha256, cancel, &mut |n| report("unpacking", n, false))?;
        let _ = std::fs::remove_file(path);
        remember(path, None);
    }
    Ok(())
}

// The release zip (or a model's own runtime's archive): fetched (or copied from the models' folder, an offline copy),
// checked, unpacked into runtime\<tag>.part, which then becomes runtime\<tag> (so a folder with that name is always
// whole); the download and folders of runtimes the catalog doesn't name go. An offline copy is checked and unpacked
// only as its copy in Rondell's own folder, so a file swapped on a share in between never runs.
// Held while runtime\ changes: an install, a clear (never one while another unpacks into a .part)
static RUNTIMES: Mutex<()> = Mutex::new(());

fn install_runtime(cat: &Catalog, rt: &Runtime, models: &Path, cancel: &CancelToken, progress: &mut dyn FnMut(fetch::Phase, u64)) -> Result<(), String> {
    // Two downloads at once install it once; the second can still be cancelled while it waits
    let _one = loop {
        match RUNTIMES.try_lock() {
            Ok(g) => break g,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) if !cancel.sleep(Duration::from_millis(200)) => return Err(http::Error::Cancelled.to_string()),
            Err(std::sync::TryLockError::WouldBlock) => {}
        }
    };
    if runtime_installed(rt) {
        return Ok(());
    }
    // llama.cpp's, installed since Rondell started and gone again (an antivirus takes its program as it first runs): that
    // download was no use either
    static CAME: AtomicBool = AtomicBool::new(false);
    let llama = rt.tag == cat.runtime.tag;
    if llama && CAME.swap(false, Ordering::Relaxed) {
        fetch_state().spoiled += 1;
    }
    let dir = paths::runtime_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let zip = dir.join(&rt.file.name);
    let copy = models.join(&rt.file.name);
    let copied = stamp(&copy).is_some_and(|(len, _)| len == rt.file.bytes) && std::fs::copy(&copy, &zip).is_ok();
    // (else what an earlier try downloaded and couldn't unpack)
    let here = zip.is_file() && fetch::sha256_file(&zip, cancel, &mut |n| progress(fetch::Phase::Checking, n))? == rt.file.sha256;
    if !here {
        let _ = std::fs::remove_file(&zip);
        fetch::download(&fetch::Source { url: &rt.file.url, sha256: &rt.file.sha256, bytes: rt.file.bytes }, &zip, cancel, progress).map_err(mismatch)?;
    }
    let to = dir.join(&rt.tag);
    if rt.file.keep.is_empty() {
        let tmp = dir.join(format!("{}.part", rt.tag));
        let _ = std::fs::remove_dir_all(&tmp);
        unpack_runtime(&zip, &tmp).map_err(spoiled)?;
        // One that lost its program (an antivirus took it) is in the way of the rename
        let _ = std::fs::remove_dir_all(&to);
        std::fs::rename(&tmp, &to).map_err(|e| spoiled(format!("{}: {e}", to.display())))?;
    } else {
        // An archive's kept files, with their record (runtime_intact reads it), through the same .part
        tarbz2::unpack(&zip, &to, &rt.file.keep, &rt.file.sha256, cancel, &mut |_| {})?;
    }
    let _ = std::fs::remove_file(&zip);
    CAME.fetch_or(llama, Ordering::Relaxed);
    clear_runtimes(&dir, &cat.runtimes().map(|r| r.tag.as_str()).collect::<Vec<_>>(), &cat.runtime.tag);
    crate::log(&format!("built-in: runtime {} installed{}", rt.tag, if copied && here { " from the models folder's copy" } else { "" }));
    Ok(())
}

// llama.cpp's zip (its release's, or a packager's copy of it with signed programs) into an empty folder,
// with its record: what the server needs and the licences; none of the other tools (llama-cli.exe, llama-bench-impl.dll, …)
fn unpack_runtime(zip: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let want = |n: &str| {
        let n = n.to_ascii_lowercase();
        let other_tool = n.starts_with("llama-") && n.ends_with("-impl.dll") && n != "llama-server-impl.dll";
        n == "llama-server.exe" || n.ends_with(".dll") && !other_tool || n.starts_with("license")
    };
    zip::extract(zip, to, want)?;
    if !to.join("llama-server.exe").is_file() {
        return Err("The runtime's zip has no llama-server.exe".into());
    }
    record_runtime(to)
}

// Every folder in runtime\ but those of the catalog's runtimes (tags): older releases', a .part left behind; not the
// older llama.cpp that serves while llama.cpp's (llama) isn't here (older_runtime). A folder is renamed to <name>.gone
// before it's removed: one still running can't be, so it stays whole (never half-deleted under a name that serves)
// until a later clear.
fn clear_runtimes(dir: &Path, tags: &[&str], llama: &str) {
    let serving = if dir.join(llama).join("llama-server.exe").is_file() { None } else { older_runtime(dir, tags) };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_dir() || tags.contains(&name.as_str()) || serving.as_deref() == Some(name.as_str()) {
            continue;
        }
        let gone = if name.ends_with(".gone") { e.path() } else { dir.join(format!("{name}.gone")) };
        if gone == e.path() || std::fs::rename(e.path(), &gone).is_ok() {
            let _ = std::fs::remove_dir_all(&gone);
        }
    }
}

// A folder's files and their sha256, written as it's unpacked: a zip runtime's ({name: sha256}) and an archive's
// (tarbz2::unpack: {archive, files: {name: {bytes, modified, sha256}}})
const RECORD: &str = "rondel.files.json";

fn runtime_sums(dir: &Path) -> Result<Map<String, Value>, String> {
    let never = CancelToken::new();
    let mut sums = Map::new();
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name != RECORD {
            sums.insert(name, fetch::sha256_file(&e.path(), &never, &mut |_| {})?.into());
        }
    }
    Ok(sums)
}

fn record_runtime(dir: &Path) -> Result<(), String> {
    let file = dir.join(RECORD);
    std::fs::write(&file, Value::Object(runtime_sums(dir)?).to_string()).map_err(|e| format!("{}: {e}", file.display()))
}

// Are the runtime's files the ones it was unpacked with: none changed, none added (a DLL dropped beside
// llama-server.exe would load into it), none gone? archive: an archive runtime's pinned sha256, which its record must
// name (it always has one: none is not intact). A zip runtime unpacked before the record existed gets one now.
fn runtime_intact(dir: &Path, archive: Option<&str>) -> Result<bool, String> {
    let Ok(text) = std::fs::read_to_string(dir.join(RECORD)) else {
        if archive.is_some() {
            return Ok(false);
        }
        crate::log("built-in: the runtime's files recorded");
        return record_runtime(dir).map(|_| true);
    };
    let recorded: Value = serde_json::from_str(&text).unwrap_or_default();
    let files = match archive {
        Some(sha) if recorded["archive"] == sha => &recorded["files"],
        Some(_) => return Ok(false),
        None => &recorded,
    };
    let sum = |v: &Value| v.as_str().or_else(|| v["sha256"].as_str()).map(str::to_owned);
    let now = runtime_sums(dir).unwrap_or_default();
    Ok(files.as_object().is_some_and(|r| r.len() == now.len() && r.iter().all(|(k, v)| sum(v).is_some() && now.get(k).and_then(sum) == sum(v))))
}

// runtime_intact once a session per runtime (tag): an intact one isn't hashed again
fn intact_once(tag: &str, dir: &Path, archive: Option<&str>) -> Result<bool, String> {
    static CHECKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut checked = CHECKED.lock().unwrap_or_else(|e| e.into_inner());
    if checked.iter().any(|t| t == tag) {
        return Ok(true);
    }
    let intact = runtime_intact(dir, archive)?;
    if intact {
        checked.push(tag.to_string());
    }
    Ok(intact)
}

// Checked once a session (per runtime) before it runs: a runtime whose files changed is installed again from the
// pinned download (install_runtime), never run
fn runtime_ready(cat: &Catalog, rt: &Runtime, models: &Path, cancel: &CancelToken) -> Result<(), String> {
    let dir = paths::runtime_dir().join(&rt.tag);
    let archive = Some(rt.file.sha256.as_str()).filter(|_| !rt.file.keep.is_empty());
    if intact_once(&rt.tag, &dir, archive)? {
        // An older llama.cpp that still ran when this one landed goes once this one first runs in a session
        static CLEARED: AtomicBool = AtomicBool::new(false);
        if rt.tag == cat.runtime.tag && !CLEARED.swap(true, Ordering::Relaxed) {
            let tags: Vec<String> = cat.runtimes().map(|r| r.tag.clone()).collect();
            let llama = rt.tag.clone();
            spawn_job("built-in runtime clear", move || {
                let _one = RUNTIMES.lock().unwrap_or_else(|e| e.into_inner());
                clear_runtimes(&paths::runtime_dir(), &tags.iter().map(String::as_str).collect::<Vec<_>>(), &llama)
            });
        }
        return Ok(());
    }
    crate::log(&format!("built-in: runtime {}'s files changed since it was installed; installing it again", rt.tag));
    std::fs::remove_dir_all(&dir).map_err(|e| format!("The model runtime's files changed, and it couldn't be replaced: {e}"))?;
    install_runtime(cat, rt, models, cancel, &mut |_, _| {}).map_err(|e| format!("The model runtime's files changed; installing it again failed: {e}"))?;
    if !intact_once(&rt.tag, &dir, archive)? {
        return Err("The model runtime's files changed and don't match after installing it again".into());
    }
    Ok(())
}

// A model switched off in Settings (builtin.off holds its id): nothing loads or uses it, its files stay (Settings'
// Delete removes them). The reranker has no row of its own: it's off with the embedding model.
fn is_off(settings: &Value, cat: &Catalog, m: &CatModel) -> bool {
    let off = |id: &str| settings["builtin"]["off"].as_array().is_some_and(|a| a.iter().any(|x| x == id));
    off(&m.id) || m.role == RERANK_ROLE && cat.models.iter().any(|e| e.role == EMBED_ROLE && off(&e.id))
}

// Settings changed: a model switched off stops if its server runs (one a request still uses stops at its idle time;
// no new request gets it, spec_of); the running ones' idle times follow builtin.unload
pub fn sync(settings: &Value) {
    server::wake_all();
    if !settings["builtin"]["off"].as_array().is_some_and(|a| !a.is_empty()) {
        return;
    }
    let settings = settings.clone();
    spawn_job("built-in off", move || {
        let Ok(cat) = load() else { return };
        for m in cat.models.iter().filter(|m| m.runtime.is_none() && is_off(&settings, &cat, m)) {
            let _ = server::stop_model(&m.id);
        }
    });
}

fn remove(settings: &Value, id: &str) -> Result<(), String> {
    let cat = load()?;
    let m = cat.models.iter().find(|m| m.id == id).ok_or_else(|| format!("{id} isn't in the catalog"))?;
    if jobs().contains_key(id) {
        return Err("Cancel the download first".into());
    }
    let dir = models_dir(settings);
    // A folder Settings names may be shared: its files are for whoever manages it to remove
    if dir != paths::default_models_dir() {
        return Err(format!("Its files are in {}. Remove them there.", dir.display()));
    }
    // The reranker downloads with the embedding model (its download is the embedding model's job) and has no row of its
    // own: it goes with it
    let rerank: Vec<&CatModel> = cat.models.iter().filter(|r| m.role == EMBED_ROLE && r.role == RERANK_ROLE).collect();
    server::stop_model(id)?;
    for r in &rerank {
        server::stop_model(&r.id)?;
    }
    // Voice input's helper has its DLLs and model open
    if m.role == VOICE_ROLE {
        super::voice::stop_now();
    }
    // Its own runtime goes with it (only it uses that one): first, so files in use leave the model as it is
    if let Some(rt) = &m.runtime {
        let (to, file) = (paths::runtime_dir().join(&rt.tag), paths::runtime_dir().join(&rt.file.name));
        let gone =
            [std::fs::remove_dir_all(&to), std::fs::remove_dir_all(fetch::part(&to)), std::fs::remove_file(&file), std::fs::remove_file(fetch::part(&file))];
        if let Some(e) = gone.into_iter().filter_map(Result::err).find(|e| e.kind() != std::io::ErrorKind::NotFound) {
            return Err(format!("{}: {e}", to.display()));
        }
    }
    for f in m.files.iter().chain(rerank.iter().flat_map(|r| &r.files)) {
        let path = dir.join(&f.name);
        for p in [path.clone(), fetch::part(&path)] {
            match std::fs::remove_file(&p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", p.display())),
                _ => {}
            }
        }
        // An archive's folder, and one it was being unpacked into
        for d in unpacked(&path, f).into_iter().flat_map(|d| [fetch::part(&d), d]) {
            match std::fs::remove_dir_all(&d) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", d.display())),
                _ => {}
            }
        }
        remember(&path, None);
    }
    errors().remove(id);
    crate::log(&format!("built-in: {id} removed"));
    Ok(())
}

// --- This PC ---

pub struct Hardware {
    pub ram_gb: f64,
    pub gpu: String,
    pub vram_gb: f64, // the largest dedicated memory of a hardware GPU
    pub avx2: bool,
}

pub fn hardware() -> &'static Hardware {
    static HW: OnceLock<Hardware> = OnceLock::new();
    HW.get_or_init(|| {
        let mut mem = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let ram = if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() { mem.ullTotalPhys as f64 / (1u64 << 30) as f64 } else { 0.0 };
        let (mut gpu, mut vram) = (String::new(), 0.0);
        if let Ok(f) = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
            for i in 0.. {
                let Ok(a) = (unsafe { f.EnumAdapters1(i) }) else { break };
                let Ok(d) = (unsafe { a.GetDesc1() }) else { continue };
                let v = d.DedicatedVideoMemory as f64 / (1u64 << 30) as f64;
                if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 && v > vram {
                    let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
                    (gpu, vram) = (String::from_utf16_lossy(&d.Description[..len]).trim().to_string(), v);
                }
            }
        }
        Hardware { ram_gb: ram, gpu, vram_gb: vram, avx2: std::arch::is_x86_feature_detected!("avx2") }
    })
}

// The processor's name (CPUID's brand string): the self-tests' results, which
// time the CPU, are kept until it changes
pub fn cpu_name() -> &'static str {
    static CPU: OnceLock<String> = OnceLock::new();
    CPU.get_or_init(|| {
        #[cfg(target_arch = "x86_64")]
        {
            use std::arch::x86_64::__cpuid;
            // The brand string's leaves are there when the extended maximum says so
            if __cpuid(0x8000_0000).eax >= 0x8000_0004 {
                let bytes: Vec<u8> = (0x8000_0002u32..=0x8000_0004)
                    .flat_map(|leaf| {
                        let r = __cpuid(leaf);
                        [r.eax, r.ebx, r.ecx, r.edx].into_iter().flat_map(u32::to_le_bytes)
                    })
                    .take_while(|&b| b != 0)
                    .collect();
                return String::from_utf8_lossy(&bytes).trim().to_string();
            }
        }
        String::new()
    })
}

// The graphics card's driver version ("31.0.101.2111"; "" when no card has this name): indexing's self-test on the
// card runs again when it changes
pub fn gpu_driver(name: &str) -> String {
    let Ok(f) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return String::new() };
    for i in 0.. {
        let Ok(a) = (unsafe { f.EnumAdapters1(i) }) else { break };
        let Ok(d) = (unsafe { a.GetDesc1() }) else { continue };
        let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
        if !String::from_utf16_lossy(&d.Description[..len]).trim().eq_ignore_ascii_case(name.trim()) {
            continue;
        }
        if let Ok(v) = unsafe { a.CheckInterfaceSupport(&IDXGIDevice::IID) } {
            let v = v as u64;
            return format!("{}.{}.{}.{}", v >> 48, (v >> 32) & 0xFFFF, (v >> 16) & 0xFFFF, v & 0xFFFF);
        }
    }
    String::new()
}

// --- For Settings ---

// The bytes files take on disk, by their sizes (nothing hashed): each file, an archive's unpacked folder, and a
// model's own runtime folder. Both folders are flat.
fn on_disk(dir: &Path, files: &[&CatFile], runtime: Option<PathBuf>) -> u64 {
    let len = |p: &Path| std::fs::metadata(p).ok().filter(|m| m.is_file()).map_or(0, |m| m.len());
    let folder = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| len(&e.path())).sum::<u64>();
    let files: u64 = files.iter().map(|f| (dir.join(&f.name), f)).map(|(p, f)| len(&p) + unpacked(&p, f).map_or(0, |d| folder(&d))).sum();
    files + runtime.map_or(0, |d| folder(&d))
}

// Everything the Built-in models area shows: {op: "builtinStatus", ok, runtime, models, recommended, hw, dir, defaultDir,
// shared, notices} or {ok: false, error}. check: files of the right size that weren't checked yet start a check (the
// page asked; never the status a job sends when it ends). The files are looked at before any lock is taken: a share
// can take long to answer, and the UI thread takes those locks.
pub fn status(settings: &Value, check: bool) -> Value {
    let cat = match load() {
        Ok(c) => c,
        Err(e) => return json!({"op": "builtinStatus", "ok": false, "error": e}),
    };
    let dir = models_dir(settings);
    let hw = hardware();
    let role = pure::builtin_role(hw.ram_gb, hw.vram_gb, hw.avx2);
    let running = server::running();
    // llama.cpp's tag, or an older release's that serves until it's here
    let serving = llama_runtime(&cat);
    let rt_installed = serving.is_some();
    // The embedding model's row is file search's download while it's on: its files and the reranker's
    let files: Vec<Vec<&CatFile>> = cat.models.iter().map(|m| files_of(&cat, m, settings)).collect();
    let haves: Vec<Vec<Have>> = files.iter().map(|fs| fs.iter().map(|f| have(&dir.join(&f.name), f)).collect()).collect();
    // Only the runtime's release changed: it comes in the background, never as a model's download
    let llama_used = cat.models.iter().zip(&haves).any(|(m, h)| m.runtime.is_none() && !is_off(settings, &cat, m) && h.iter().all(|h| *h == Have::Ok));
    if llama_used && serving.as_ref().is_some_and(|t| *t != cat.runtime.tag) {
        update_runtime(&dir);
    }
    let (jobs, errors) = {
        let (j, e) = (jobs(), errors());
        (j.iter().map(|(k, j)| (k.clone(), (j.phase, j.got, j.total))).collect::<HashMap<_, _>>(), e.clone())
    };
    let mut to_check = Vec::new();
    let models: Vec<Value> = cat
        .models
        .iter()
        .zip(haves.iter().zip(&files))
        .map(|(m, (haves, files))| {
            // A model's own runtime has no row of its own: the model's counts it while it's missing (Download brings it)
            let rt_installed = m.runtime.as_ref().map_or(rt_installed, runtime_installed);
            let own_rt = m.runtime.as_ref().filter(|_| !rt_installed).map_or(0, |r| r.file.bytes);
            let bytes: u64 = files.iter().map(|f| f.bytes).sum::<u64>() + own_rt;
            // A check that didn't finish says why (a cancelled one says nothing)
            let failed = haves.iter().find_map(|h| if let Have::Failed(e) = h { Some(e.clone()) } else { None }).unwrap_or_default();
            let (state, got, total) = match jobs.get(&m.id) {
                Some((phase, got, total)) => (if matches!(*phase, "checking" | "unpacking") { *phase } else { "downloading" }, *got, *total),
                // Its files without the runtime (an offline copy): Download fetches only the runtime
                None if haves.iter().all(|h| *h == Have::Ok) => (if rt_installed { "installed" } else { "none" }, if rt_installed { bytes } else { 0 }, bytes),
                None if check && haves.iter().all(|h| matches!(h, Have::Ok | Have::Unchecked)) => {
                    to_check.push(m.id.clone());
                    ("checking", 0, bytes)
                }
                None => {
                    let got = files
                        .iter()
                        .zip(haves)
                        .map(|(f, h)| {
                            if let Have::Partial(n) = h {
                                *n
                            } else if matches!(h, Have::Ok | Have::Packed) {
                                f.bytes
                            } else {
                                0
                            }
                        })
                        .sum();
                    (if got > 0 { "partial" } else { "none" }, got, bytes)
                }
            };
            let mut row = json!({
                "id": m.id, "name": m.name, "role": m.role, "bytes": bytes, "license": m.license, "licenseUrl": m.license_url,
                "minRamGb": m.min_ram_gb, "vision": m.vision, "state": state, "got": got, "total": total,
                "error": errors.get(&m.id).cloned().filter(|e| !e.is_empty()).unwrap_or(failed),
                "running": server::state_of(&m.id).is_some(),
            });
            // What Delete frees (remove: the reranker's files and its own runtime go with it)
            if state == "installed" {
                let rerank = cat.models.iter().filter(|r| m.role == EMBED_ROLE && r.role == RERANK_ROLE);
                let gone: Vec<&CatFile> = m.files.iter().chain(rerank.flat_map(|r| &r.files)).collect();
                row["disk"] = on_disk(&dir, &gone, m.runtime.as_ref().map(|rt| paths::runtime_dir().join(&rt.tag))).into();
            }
            // Voice input's: which of the user's languages it hears ({covered, missing})
            if m.role == VOICE_ROLE {
                row["languages"] = super::voice::languages(settings);
            }
            row
        })
        .collect();
    for id in to_check {
        start_job(&id, false, None);
    }
    // The small model Rondell's own jobs use on this PC (titles, routing): its pick, or the other one when only that is
    // downloaded and on (small_model); while neither is, the pick (what Settings offers to download or turn on)
    let small = pure::small_role(hw.ram_gb, hw.vram_gb, hw.avx2).and_then(|pick| {
        let of = |role: &str| cat.models.iter().find(|m| m.role == role);
        let usable = |m: &CatModel| model_here(&dir, m) && !is_off(settings, &cat, m);
        let other = of(pure::small_other(pick.0).0).filter(|m| usable(m));
        match of(pick.0) {
            Some(m) if !usable(m) && other.is_some() => other,
            m => m,
        }
    });
    let rt = &cat.runtime;
    json!({
        "op": "builtinStatus", "ok": true,
        "runtime": {"name": rt.name, "tag": serving.as_deref().unwrap_or(&rt.tag), "bytes": rt.file.bytes, "installed": rt_installed, "license": rt.license,
                    "licenseUrl": rt.license_url, "running": running.map(|(m, ready)| json!({"model": m, "ready": ready}))},
        "models": models,
        "recommended": cat.models.iter().find(|m| m.role == role).map(|m| m.id.clone()),
        "small": small.map(|m| m.id.clone()),
        "hw": {"ramGb": (hw.ram_gb * 10.0).round() / 10.0, "gpu": hw.gpu, "vramGb": (hw.vram_gb * 10.0).round() / 10.0, "avx2": hw.avx2},
        "dir": dir.to_string_lossy(), "defaultDir": paths::default_models_dir().to_string_lossy(), "shared": dir != paths::default_models_dir(),
        "notices": crate::assets::NOTICES_TXT,
    })
}

// The Settings page's ops: builtinStatus {id}, builtinDownload {model}, builtinCancel {model}, builtinRemove {id, model}.
// Each answers with builtinStatus (Download and Cancel once the job ends, builtinProgress meanwhile).
pub fn page_op(v: Value) {
    let model = v["model"].as_str().unwrap_or("").to_string();
    let id = v["id"].clone();
    match v["op"].as_str().unwrap_or("") {
        "builtinStatus" => reply_later("built-in status", "builtinStatus", id.clone(), move || with_id(status(&store::snapshot(), true), id)),
        "builtinDownload" => {
            set_stopped(&model, false);
            fetch_state().spoiled = 0;
            start_job(&model, true, None);
            // One that fails goes on by itself later, as Rondell's own does
            look_again(fetch_state());
        }
        "builtinCancel" => {
            if let Some(j) = jobs().get(&model) {
                j.cancel.cancel();
                // Someone stopped a download: fetch_missing doesn't start it again (Download does, and a feature turned on anew)
                if j.fetch {
                    set_stopped(&model, true);
                }
            }
        }
        "builtinRemove" => reply_later("built-in remove", "builtinStatus", id.clone(), move || {
            let settings = store::snapshot();
            let removed = remove(&settings, &model);
            let mut st = status(&settings, false);
            if let Err(e) = removed {
                st["removeError"] = json!({"model": model, "error": e});
            }
            with_id(st, id)
        }),
        _ => {}
    }
}

fn with_id(mut v: Value, id: Value) -> Value {
    v["id"] = id;
    v
}

// --- For a request ---

// Will a request to this preset wait for its model to load? (The busy pill says "Loading model..." then.)
pub fn cold(preset: &Value) -> bool {
    provider::provider_of(preset) == "builtin" && server::running().is_none_or(|(m, ready)| !ready || m != preset["model"].as_str().unwrap_or(""))
}

// A built-in model's server for one request (on its worker), started and loaded if need be; vision: the request has
// images. loading: called once when the request waits for the model to load. The Lease keeps the server from being
// replaced or stopped until the request is done.
pub fn ready(settings: &Value, model: &str, vision: bool, cancel: Option<&CancelToken>, deadline: Instant, loading: &mut dyn FnMut()) -> Result<Lease, String> {
    let cat = load()?;
    let m = cat.models.iter().find(|m| m.id == model && CHAT_ROLES.contains(&m.role.as_str())).ok_or_else(|| format!("{model} isn't a built-in model"))?;
    serve(settings, &cat, m, vision, false, cancel, deadline, loading)
}

// The server for a catalog model, its files checked first (ready, embed). index: file search's indexing server.
#[allow(clippy::too_many_arguments)]
fn serve(
    settings: &Value,
    cat: &Catalog,
    m: &CatModel,
    vision: bool,
    index: bool,
    cancel: Option<&CancelToken>,
    deadline: Instant,
    loading: &mut dyn FnMut(),
) -> Result<Lease, String> {
    let spec = spec_of(settings, cat, m, vision, index, cancel)?;
    server::acquire(&spec, cancel, deadline, loading)
}

// What runs a catalog model, its files checked first (an unchecked one is hashed now)
fn spec_of(settings: &Value, cat: &Catalog, m: &CatModel, vision: bool, index: bool, cancel: Option<&CancelToken>) -> Result<server::Spec, String> {
    if is_off(settings, cat, m) {
        return Err(format!("{} is off (Settings → Models)", m.name));
    }
    // A model with its own runtime (voice input) isn't llama-server's
    if m.runtime.is_some() {
        return Err(format!("{} isn't a built-in model", m.name));
    }
    let missing = || format!("{} isn't downloaded (Settings → Models)", m.name);
    let tag = llama_runtime(cat).ok_or_else(missing)?;
    let rt_dir = paths::runtime_dir().join(&tag);
    let dir = models_dir(settings);
    let never = CancelToken::new();
    let cancel_or = cancel.unwrap_or(&never);
    if tag == cat.runtime.tag {
        runtime_ready(cat, &cat.runtime, &dir, cancel_or)?;
    } else {
        // An older release serves meanwhile, never waiting for the pinned one's download (N40); there's nothing to
        // install it again from, so one whose files changed doesn't run
        update_runtime(&dir);
        if !(rt_dir.join(RECORD).is_file() && intact_once(&tag, &rt_dir, None)?) {
            return Err(missing());
        }
    }
    let exe = rt_dir.join("llama-server.exe");
    let remote = remote(&dir);
    // A file's path, and whether its check is good for its size and time (a network folder's: its checked copy here)
    let installed = |f: &CatFile| -> Result<Option<(PathBuf, bool)>, String> {
        let path = dir.join(&f.name);
        if remote {
            return Ok(local_copy(&path, &paths::default_models_dir(), f, cancel_or)?.map(|p| (p, true)));
        }
        Ok(match have(&path, f) {
            Have::Ok => Some((path, true)),
            // Not checked yet this session (or its check didn't finish)
            Have::Unchecked | Have::Failed(_) => Some((path, false)),
            _ => None,
        })
    };
    let gguf_f = m.files.iter().find(|f| f.kind == "model").ok_or_else(missing)?;
    let gguf = installed(gguf_f)?.ok_or_else(missing)?;
    let mmproj = match vision {
        false => None,
        true => {
            let f = m.files.iter().find(|f| f.kind == "mmproj").filter(|_| m.vision).ok_or_else(|| format!("{} can't read images", m.name))?;
            Some((f, installed(f)?.ok_or_else(missing)?))
        }
    };
    let (sha256, mm) = (gguf_f.sha256.clone(), mmproj.as_ref().map(|(_, (p, _))| p.clone()));
    let spec = server::Spec {
        model: m.id.clone(),
        name: m.name.clone(),
        exe,
        gguf: gguf.0.clone(),
        sha256,
        mmproj: mm,
        args: m.args.clone(),
        embed: m.role == EMBED_ROLE,
        index,
        rerank: m.role == RERANK_ROLE,
    };
    // Checked before it's loaded; one others can change before each server start (a running one loads nothing)
    let starts = !server::serves(&spec);
    for (f, (path, checked)) in std::iter::once((gguf_f, &gguf)).chain(mmproj.as_ref().map(|(f, g)| (*f, g))) {
        if must_hash(*checked, starts && shared(path)) && !check(path, f, cancel_or, &mut |_| {})? {
            return Err(missing());
        }
    }
    Ok(spec)
}

// --- Voice input (core/voice) ---

// The catalog's role for voice input's speech model, which runs on its own runtime (sherpa-onnx), not llama-server
pub const VOICE_ROLE: &str = "voice";

// Voice input's runtime folder and model folder, its files checked first (a changed one is hashed; the runtime once a
// session). Err: no catalog entry, off, not downloaded, in a network folder (it would load in place: local_copy is
// for single files), or its runtime's files changed and couldn't be installed again. Reads the files: a worker's.
pub fn voice_files(settings: &Value) -> Result<(PathBuf, PathBuf), String> {
    let cat = load()?;
    let m = cat.models.iter().find(|m| m.role == VOICE_ROLE).ok_or("The catalog has no voice model")?;
    let rt = m.runtime.as_ref().ok_or("The catalog's voice model has no runtime")?;
    if is_off(settings, &cat, m) {
        return Err(format!("{} is off (Settings → Models)", m.name));
    }
    let dir = models_dir(settings);
    if remote(&dir) {
        return Err(format!("{} can't run from a network folder", m.name));
    }
    let missing = || format!("{} isn't downloaded (Settings → Models)", m.name);
    let f = m.files.iter().find(|f| f.kind == "model").ok_or_else(missing)?;
    let path = dir.join(&f.name);
    let model = unpacked(&path, f).ok_or_else(missing)?;
    let never = CancelToken::new();
    // Its folder, a file of it changed since: hashed against the record (an archive not unpacked yet isn't hashed)
    if have(&path, f) == Have::Unchecked && unpacked_record(&model, f).is_some() {
        check_unpacked(&model, f, &never)?;
    }
    if have(&path, f) != Have::Ok || !runtime_installed(rt) {
        return Err(missing());
    }
    runtime_ready(&cat, rt, &dir, &never)?;
    Ok((paths::runtime_dir().join(&rt.tag), model))
}

// Voice input may show its mic: on, downloaded, its runtime installed (voice_files checks the sums as the helper
// starts). Looks at the folder: a worker's.
pub fn voice_here(settings: &Value) -> bool {
    let Ok(cat) = load() else { return false };
    let Some(m) = cat.models.iter().find(|m| m.role == VOICE_ROLE) else { return false };
    !is_off(settings, &cat, m) && m.runtime.as_ref().is_some_and(runtime_installed) && model_here(&models_dir(settings), m)
}

// --- Embeddings (core/route, core/files) ---

// The catalog's role for the model that embeds
pub const EMBED_ROLE: &str = "embed";
// The characters of a text that are embedded: the model reads 512 tokens (a token is a character or more), and the
// start of a text says what it is
const EMBED_CHARS: usize = 480;
// File search's texts come cut to the model's length by the indexer (its chunks by their tokens: files::rank::chunks);
// this only bounds a request
const INDEX_CHARS: usize = 4000;

// What a text is to the embedding model (multilingual-e5 is trained with these prefixes): a query is what's searched
// with, and also what's classified; a passage what's searched in
#[derive(Clone, Copy)]
pub enum Prefix {
    Query,
    Passage,
}

// The embedding model's catalog entry and the key a cache of its vectors is good for: its file's sha256, the release of
// the runtime that serves (an older one while the pinned one downloads) and the server's settings (a change to any of
// them can change the vectors)
pub fn embedder() -> Result<(CatModel, String), String> {
    let cat = load()?;
    let tag = llama_runtime(&cat).unwrap_or_else(|| cat.runtime.tag.clone());
    let m = cat.models.into_iter().find(|m| m.role == EMBED_ROLE).ok_or("The catalog has no embedding model")?;
    let sum = m.files.iter().find(|f| f.kind == "model").map(|f| f.sha256.as_str()).unwrap_or_default();
    let key = format!("{sum} {tag} {}", m.args.join(" "));
    Ok((m, key))
}

// The embedding model as Settings' file search shows it: (id, name, bytes, its files are here and it's on, its files
// are here and it's off); None: no catalog entry
// A file that counts as there for file search: checked, not checked yet, or a check that was only cancelled (it's
// checked when the model loads)
fn usable(h: &Have) -> bool {
    matches!(h, Have::Ok | Have::Unchecked) || *h == Have::Failed(String::new())
}

pub fn embed_model(settings: &Value) -> Option<(String, String, u64, bool, bool)> {
    let cat = load().ok()?;
    let m = cat.models.iter().find(|m| m.role == EMBED_ROLE)?;
    let dir = models_dir(settings);
    let here = m.files.iter().all(|f| usable(&have(&dir.join(&f.name), f))) && llama_runtime(&cat).is_some();
    let off = is_off(settings, &cat, m);
    Some((m.id.clone(), m.name.clone(), m.files.iter().map(|f| f.bytes).sum(), here && !off, here && off))
}

// Is a built-in model loaded right now (a request won't wait for its server to start, or for another model to go)?
pub fn loaded(model: &str) -> bool {
    server::state_of(model) == Some(true)
}

// The small model for Rondell's own quick jobs (answer titles, which conversation a prompt continues): the one
// pure::small_role picks for this PC, with its yes threshold
#[derive(Clone, Debug)]
pub struct Small {
    pub id: String,
    pub name: String,
    pub yes_at: f64,
}

// None while neither small model's file, or the runtime, is here, or the one that is is off: it's never downloaded
// for these jobs (Settings' Download is the user's). The PC's pick, else the other one when only that is downloaded
// and on. Looks at the files: a worker's.
pub fn small_model(settings: &Value) -> Option<Small> {
    let hw = hardware();
    let pick = pure::small_role(hw.ram_gb, hw.vram_gb, hw.avx2)?;
    let cat = load().ok()?;
    llama_runtime(&cat)?;
    let dir = models_dir(settings);
    [pick, pure::small_other(pick.0)].into_iter().find_map(|(role, yes_at)| {
        let m = cat.models.iter().find(|m| m.role == role && !is_off(settings, &cat, m) && model_here(&dir, m))?;
        Some(Small { id: m.id.clone(), name: m.name.clone(), yes_at })
    })
}

// The chat server for model, only if it's loaded now: never started, waited for or put in another's place. Rondell's own
// jobs give way: a request for another model cancels `yields` (the job's request) instead of waiting for it. A use of a
// standby server keeps it from its idle stop only through touch.
pub fn lease_loaded(model: &str, yields: &CancelToken) -> Option<Lease> {
    server::lease_ready(model, Some(yields))
}

// A lease's use was worth it (a title, a yes/no that came back): its server's idle time starts again
pub fn touch(lease: &Lease) {
    server::touch(lease);
}

// A model's file is here (checked, not checked yet, or only its check was cancelled; it's checked when it loads)
fn model_here(dir: &Path, m: &CatModel) -> bool {
    m.files.iter().filter(|f| f.kind == "model").all(|f| usable(&have(&dir.join(&f.name), f)))
}

// Whether file search's indexing server runs on a graphics card (false until it first started)
pub fn index_on_gpu() -> bool {
    server::index_gpu()
}

// File search's pace (low: the PC is in use): indexing's server on the CPU takes one thread then
pub fn index_pace(low: bool) {
    server::index_pace(low)
}

// Whether file search's indexing server runs and has loaded
pub fn index_server_up() -> bool {
    server::index_up()
}

// The CPU time file search's indexing server has used (100 ns); None: it isn't running
pub fn index_cpu() -> Option<u64> {
    server::index_cpu()
}

// Embeddings of texts (each cut to EMBED_CHARS, after its prefix), unit length, in order. The embedding model's server
// is started and loaded if need be. Err: not downloaded, or the server's error.
pub fn embed(settings: &Value, texts: &[&str], prefix: Prefix, cancel: Option<&CancelToken>, deadline: Instant) -> Result<Vec<Vec<f32>>, String> {
    embed_on(settings, texts, prefix, false, cancel, deadline)
}

// File search's documents (passages), on indexing's own low-priority server
pub fn embed_for_index(settings: &Value, texts: &[&str], cancel: Option<&CancelToken>, deadline: Instant) -> Result<Vec<Vec<f32>>, String> {
    embed_on(settings, texts, Prefix::Passage, true, cancel, deadline)
}

fn embed_on(settings: &Value, texts: &[&str], prefix: Prefix, index: bool, cancel: Option<&CancelToken>, deadline: Instant) -> Result<Vec<Vec<f32>>, String> {
    let cat = load()?;
    let m = cat.models.iter().find(|m| m.role == EMBED_ROLE).ok_or("The catalog has no embedding model")?;
    let lease = serve(settings, &cat, m, false, index, cancel, deadline, &mut || {})?;
    post(&lease.base, &lease.key, &m.id, &m.name, texts, prefix, if index { INDEX_CHARS } else { EMBED_CHARS }, cancel, deadline)
}

// One embeddings request to a server (base: its /v1)
#[allow(clippy::too_many_arguments)]
fn post(
    base: &str,
    key: &str,
    model: &str,
    name: &str,
    texts: &[&str],
    prefix: Prefix,
    chars: usize,
    cancel: Option<&CancelToken>,
    deadline: Instant,
) -> Result<Vec<Vec<f32>>, String> {
    let pre = match prefix {
        Prefix::Query => "query: ",
        Prefix::Passage => "passage: ",
    };
    let input: Vec<String> = texts.iter().map(|t| format!("{pre}{}", pure::cut_chars(t.trim(), chars))).collect();
    let body = json!({"model": model, "input": input});
    let v = call(&format!("{base}/embeddings"), key, &body, name, cancel, deadline)?;
    let mut out = vec![Vec::new(); texts.len()];
    for d in v["data"].as_array().into_iter().flatten() {
        let i = d["index"].as_u64().unwrap_or(u64::MAX) as usize;
        if let Some(slot) = out.get_mut(i) {
            *slot = d["embedding"].as_array().into_iter().flatten().filter_map(Value::as_f64).map(|x| x as f32).collect();
            pure::unit(slot);
        }
    }
    if out.iter().any(Vec::is_empty) {
        return Err(format!("{name}: the server's reply had no embeddings"));
    }
    Ok(out)
}

// A POST of JSON to one of our servers; its reply's JSON, or why not (the server's message, else the status)
fn call(url: &str, key: &str, body: &Value, name: &str, cancel: Option<&CancelToken>, deadline: Instant) -> Result<Value, String> {
    let body = body.to_string();
    let auth = format!("Bearer {key}");
    let headers = [("Authorization", auth.as_str()), ("content-type", "application/json")];
    let wait = deadline.saturating_duration_since(Instant::now()).as_millis().clamp(1, u32::MAX as u128) as u32;
    let req = http::Request {
        method: "POST",
        url,
        headers: &headers,
        body: body.as_bytes(),
        timeouts: http::Timeouts { resolve: 1000, connect: 1000, send: wait, receive: wait },
        deadline: Some(deadline),
        cancel,
        max_body: http::MAX_BODY,
    };
    let res = http::send(&req, None).map_err(|e| format!("{name}: {e}"))?;
    let v: Value = serde_json::from_str(&res.text()).unwrap_or_default();
    if res.status != 200 {
        let why = v["error"]["message"].as_str().map_or_else(|| format!("HTTP {}", res.status), String::from);
        return Err(format!("{name}: {why}"));
    }
    Ok(v)
}

// --- File search's reranker (core/files) ---

// The catalog's role for file search's reranker: downloaded with the embedding model when file search is on (install),
// never a model of its own in Settings
pub const RERANK_ROLE: &str = "rerank";

// The reranker's size and whether its files (and the runtime) are here and it's on; None: no catalog entry
pub fn rerank_model(settings: &Value) -> Option<(u64, bool)> {
    let cat = load().ok()?;
    let m = cat.models.iter().find(|m| m.role == RERANK_ROLE)?;
    let dir = models_dir(settings);
    let here = m.files.iter().all(|f| usable(&have(&dir.join(&f.name), f))) && llama_runtime(&cat).is_some();
    Some((m.files.iter().map(|f| f.bytes).sum(), here && !is_off(settings, &cat, m)))
}

// --- Rondell's own download of what a feature needs ---

// What works with the embedding model and llama.cpp's runtime: file search (which has the reranker too), a ring rule "the
// selection is …", and Follow up recent answers once there's an answer a question may continue (session.rs asks)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Uses {
    files: bool,
    rules: bool,
    follow: bool,
}

impl Uses {
    fn any(&self) -> bool {
        self.files || self.rules || self.follow
    }

    // Someone turned a feature on since `was`
    fn more(&self, was: Uses) -> bool {
        self.files && !was.files || self.rules && !was.rules
    }

    // A download for these is for nothing that's on now
    fn over(&self, now: Uses) -> bool {
        !now.any() || self.files && !now.files
    }
}

// follow: an answer to follow up came this session; it counts while a pill has that on
fn uses_of(settings: &Value, follow: bool) -> Uses {
    let kind = |r: &Value| {
        r["when"] == "kind"
            && r["kind"].as_str().is_some_and(|k| route::KINDS.contains(&k))
            && rings::find_ring(settings, r["ring"].as_str().unwrap_or("")).is_some()
    };
    Uses {
        files: settings["files"]["on"] == true,
        rules: settings["rules"].as_array().is_some_and(|a| a.iter().any(kind)),
        follow: follow && engine::any_continues(settings),
    }
}

// The three files, each here or not
#[derive(Clone, Copy, Debug)]
struct Here {
    runtime: bool,
    embed: bool,
    rerank: bool,
}

#[derive(Debug, PartialEq)]
enum Next {
    Nothing, // all here, nothing uses them, or the user said no: no look until the settings change
    Later,   // a download runs (a click's too), or the PC is offline: looked at again
    Fetch,
}

// Whether Rondell downloads what's missing now. off: the embedding model is switched off (deleted or not); stopped: its
// download was cancelled, or came SPOILED times for nothing; running: it downloads or is checked; offline: asked only when it matters.
fn fetch_next(uses: Uses, here: Here, off: bool, stopped: bool, running: bool, offline: impl FnOnce() -> bool) -> Next {
    let missing = uses.any() && !(here.runtime && here.embed) || uses.files && !here.rerank;
    if !missing || off || stopped {
        Next::Nothing
    } else if running || offline() {
        Next::Later
    } else {
        Next::Fetch
    }
}

// The wait before the next look: a minute, twice as long after each download it starts, up to an hour
fn fetch_wait(next: &Next, wait: Duration) -> Duration {
    let twice = if *next == Next::Fetch { wait * 2 } else { wait };
    twice.clamp(Duration::from_secs(60), Duration::from_secs(3600))
}

// No network at all, as Windows sees it. One without internet isn't offline: a proxy may still answer.
fn offline() -> bool {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let now = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL).and_then(|m| m.GetConnectivity());
        if com {
            CoUninitialize();
        }
        now.is_ok_and(|c| c.0 & !(NLM_CONNECTIVITY_IPV4_NOTRAFFIC.0 | NLM_CONNECTIVITY_IPV6_NOTRAFFIC.0) == 0)
    }
}

// fetch_missing's state: what it last saw (the uses, Settings' builtin), whether a worker looks (or waits to look again),
// what changed since its look, and how many downloads came and were no use since the last change (spoiled)
struct Fetch {
    uses: Uses,
    builtin: Value,
    looking: bool,
    changed: bool,
    spoiled: u32,
}

fn fetch_state() -> MutexGuard<'static, Fetch> {
    static F: Mutex<Fetch> =
        Mutex::new(Fetch { uses: Uses { files: false, rules: false, follow: false }, builtin: Value::Null, looking: false, changed: false, spoiled: 0 });
    F.lock().unwrap_or_else(|e| e.into_inner())
}

static FETCH_CHANGED: Condvar = Condvar::new();

// The models whose download someone cancelled, an id a line: kept on this PC, so a restart doesn't begin one again
fn stopped_file() -> PathBuf {
    paths::local_dir().join("models.stopped")
}

fn stopped() -> Vec<String> {
    std::fs::read_to_string(stopped_file()).unwrap_or_default().lines().map(String::from).collect()
}

fn set_stopped(model: &str, on: bool) {
    let mut ids = stopped();
    ids.retain(|m| m != model);
    ids.extend(on.then(|| model.to_string()));
    let _ = if ids.is_empty() { std::fs::remove_file(stopped_file()) } else { std::fs::write(stopped_file(), ids.join("\n")) };
}

// The error of a download that came whole and is no use: not the catalog's (mismatch), or a runtime that doesn't unpack
// (say an antivirus takes its program; install_runtime counts one it takes later). After SPOILED of them fetch_look
// stops, or it would go on for ever.
fn spoiled(e: String) -> String {
    fetch_state().spoiled += 1;
    e
}

fn mismatch(e: String) -> String {
    if e == fetch::MISMATCH {
        spoiled(e)
    } else {
        e
    }
}

const SPOILED: u32 = 3;

// The settings now (startup, every save): what a feature that's on lacks downloads by itself, as the embedding model's one
// download (install: the runtime, the model and, for file search, the reranker), which its row and the File search card
// show with Cancel. A download of Rondell's own for something that went off stops; a click's goes on. (Downloads have no
// battery or metered-network rule; nor does this.)
pub fn fetch_missing(settings: &Value) {
    let mut f = fetch_state();
    let uses = uses_of(settings, f.uses.follow);
    if (f.uses, &f.builtin) == (uses, &settings["builtin"]) {
        return;
    }
    // A feature turned on (not at startup: it was on) asks for its download again, cancelled before or not
    if !f.builtin.is_null() && uses.more(f.uses) {
        let _ = std::fs::remove_file(stopped_file());
    }
    (f.uses, f.builtin, f.spoiled) = (uses, settings["builtin"].clone(), 0);
    let looks = uses.any() || f.looking;
    if looks {
        look_again(f);
    } else {
        drop(f);
    }
    for j in jobs().values().filter(|j| j.auto.is_some_and(|was| was.over(uses))) {
        j.cancel.cancel();
    }
}

// Follow up recent answers has an answer to follow up, and no model to tell with
pub fn fetch_for_follow_up() {
    let mut f = fetch_state();
    if !f.uses.follow {
        f.uses.follow = true;
        look_again(f);
    }
}

fn look_again(mut f: MutexGuard<Fetch>) {
    f.changed = true;
    let start = !std::mem::replace(&mut f.looking, true);
    drop(f);
    FETCH_CHANGED.notify_all();
    if start && !spawn_job("built-in needs", fetch_worker) {
        fetch_state().looking = false;
    }
}

// Looks, starts the download, and looks again (fetch_wait, or at once on a change) until nothing is missing
fn fetch_worker() {
    struct Ended;
    impl Drop for Ended {
        fn drop(&mut self) {
            if std::thread::panicking() {
                fetch_state().looking = false;
            }
        }
    }
    let _ended = Ended;
    let mut wait = Duration::ZERO;
    loop {
        let uses = {
            let mut f = fetch_state();
            f.changed = false;
            f.uses
        };
        let next = fetch_look(uses);
        wait = fetch_wait(&next, wait);
        let mut f = fetch_state();
        if next == Next::Nothing && !f.changed {
            f.looking = false;
            return;
        }
        f = FETCH_CHANGED.wait_timeout_while(f, wait, |f| !f.changed).unwrap_or_else(|e| e.into_inner()).0;
        if f.changed {
            wait = Duration::ZERO;
        }
    }
}

fn fetch_look(uses: Uses) -> Next {
    let settings = store::snapshot();
    let Ok(cat) = load() else { return Next::Nothing };
    let (Some(e5), Some(r)) = (cat.models.iter().find(|m| m.role == EMBED_ROLE), cat.models.iter().find(|m| m.role == RERANK_ROLE)) else {
        return Next::Nothing;
    };
    let dir = models_dir(&settings);
    let here = |m: &CatModel| m.files.iter().all(|f| usable(&have(&dir.join(&f.name), f)));
    let here = Here { runtime: llama_runtime(&cat).is_some(), embed: here(e5), rerank: here(r) };
    // Another computer's folder is filled only by a click: other PCs may use it too
    if remote(&dir) && !here.embed {
        return Next::Nothing;
    }
    // (running first: a Cancel in between has written its stop before its job goes)
    let running = jobs().contains_key(&e5.id);
    let stopped = stopped().contains(&e5.id) || fetch_state().spoiled >= SPOILED;
    let next = fetch_next(uses, here, is_off(&settings, &cat, e5), stopped, running, offline);
    if next == Next::Fetch {
        // An open page says so at once, not only when the first bytes are in
        send(CoreMsg::Reply(json!({"op": "builtinProgress", "model": e5.id, "phase": "model", "got": 0, "total": 0})));
        start_job(&e5.id, true, Some(uses));
        // What it's for went off during this look: fetch_missing found no download to stop yet
        let now = fetch_state().uses;
        if let Some(j) = jobs().get(&e5.id).filter(|j| j.auto.is_some_and(|was| was.over(now))) {
            j.cancel.cancel();
        }
    }
    next
}

// The embedding model's download as the File search card shows it: its progress ({phase, got, total}; Null: none
// runs) and its last error ("": none)
pub fn download_of(model: &str) -> (Value, String) {
    let progress = jobs().get(model).map_or(Value::Null, |j| json!({"phase": j.phase, "got": j.got, "total": j.total}));
    (progress, errors().get(model).cloned().unwrap_or_default())
}

// A find bar searches: the reranker's server starts if it isn't running (the first time in a session after its
// self-test), so the searches' reranks don't wait for it to load. On a worker, one at a time; after a failure not
// again for a minute. Reads the catalog and the files: a worker's.
pub fn rerank_warm(settings: &Value) {
    static WARM: Mutex<(bool, Option<Instant>)> = Mutex::new((false, None)); // one runs; the last failure
    let lock = || WARM.lock().unwrap_or_else(|e| e.into_inner());
    if server::rerank_running() || !rerank_model(settings).is_some_and(|m| m.1) {
        return;
    }
    {
        let mut w = lock();
        if w.0 || w.1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        w.0 = true;
    }
    let settings = settings.clone();
    let started = spawn_job("reranker warm-up", move || {
        let up = load().and_then(|cat| {
            let m = cat.models.iter().find(|m| m.role == RERANK_ROLE).ok_or("The catalog has no reranker")?;
            serve(&settings, &cat, m, false, false, None, Instant::now() + Duration::from_secs(180), &mut || {}).map(drop)
        });
        let mut w = lock();
        w.0 = false;
        if let Err(e) = up {
            // Not the request's words: a server or file problem
            crate::log(&format!("file search: the reranker didn't start ({e})"));
            w.1 = Some(Instant::now());
        }
    });
    if !started {
        lock().0 = false;
    }
}

// How the reranker runs here: (on a graphics card, the CPU's ms per file); None: not known yet (its first warm-up)
pub fn rerank_device() -> Option<(bool, f64)> {
    server::rerank_known()
}

// Scores of documents for a query, higher is better, on the reranker's server. Only once a warm-up has run its
// self-test (rerank_device): a search never waits for that. Err: not downloaded, not ready in time, the server's error.
pub fn rerank(settings: &Value, query: &str, docs: &[String], deadline: Instant) -> Result<Vec<f32>, String> {
    if server::rerank_known().is_none() {
        return Err("The reranker isn't ready".into());
    }
    let cat = load()?;
    let m = cat.models.iter().find(|m| m.role == RERANK_ROLE).ok_or("The catalog has no reranker")?;
    let lease = serve(settings, &cat, m, false, false, None, deadline, &mut || {})?;
    post_rerank(&lease.base, &lease.key, &m.name, query, docs, None, deadline)
}

// One rerank request (llama-server's /v1/rerank: the model's raw score per document)
fn post_rerank(base: &str, key: &str, name: &str, query: &str, docs: &[String], cancel: Option<&CancelToken>, deadline: Instant) -> Result<Vec<f32>, String> {
    let body = json!({"query": query, "documents": docs, "top_n": docs.len()});
    let v = call(&format!("{base}/rerank"), key, &body, name, cancel, deadline)?;
    let mut out = vec![f32::NAN; docs.len()];
    for r in v["results"].as_array().into_iter().flatten() {
        let i = r["index"].as_u64().unwrap_or(u64::MAX) as usize;
        if let (Some(slot), Some(s)) = (out.get_mut(i), r["relevance_score"].as_f64()) {
            *slot = s as f32;
        }
    }
    if out.iter().any(|s| s.is_nan()) {
        return Err(format!("{name}: the server's reply had no scores"));
    }
    Ok(out)
}

// --- File search's translations (core/files) ---

// The chat models a search may be translated with, smallest first: Qwen3.5 2B and 4B (0.8B's translations were mostly
// wrong)
const TRANSLATE_ROLES: [&str; 2] = ["general-light", "general"];
// What's translated of a query, and the most a translation says
const TRANSLATE_CHARS: usize = 200;
const TRANSLATE_TOKENS: u32 = 40;

// The chat model that's loaded now with a lease on its server, if it's one that translates and is on; None while
// another one runs, one loads or none does (a search never starts or waits for a model, nor replaces one:
// server::lease_ready)
fn translator<'a>(settings: &Value, cat: &'a Catalog) -> Option<(&'a CatModel, Lease)> {
    let (id, _) = server::running()?;
    let m = cat.models.iter().find(|m| m.id == id && TRANSLATE_ROLES.contains(&m.role.as_str()) && !is_off(settings, cat, m))?;
    Some((m, server::lease_ready(&id, None)?))
}

// A find bar searches and no chat model runs: the smallest that translates, if it's downloaded, starts in the
// background for the searches to come (standby_warm; it stops after a standby server's short idle time unless
// translations use it). Reads the catalog and the files: a worker's.
pub fn translate_warm(settings: &Value) {
    if server::running().is_some() {
        return;
    }
    let Ok(cat) = load() else { return };
    let dir = models_dir(settings);
    if let Some(m) = TRANSLATE_ROLES.iter().find_map(|r| cat.models.iter().filter(|m| m.role == *r).find(|m| !is_off(settings, &cat, m) && model_here(&dir, m)))
    {
        standby_warm(settings, &m.id);
    }
}

// A chat model started in the background for Rondell's own jobs to come (server::start_standby): only into an empty
// chat slot, never in another's place; a request for another model replaces it at once, even while it loads. On a
// worker, one at a time (its files are checked first); after a failure not again for a minute (as rerank_warm). true:
// it runs, loads or is being started; false: another model has the slot, it isn't downloaded, or it failed just now.
// Reads the catalog and the files: a worker's.
pub fn standby_warm(settings: &Value, model: &str) -> bool {
    static WARM: Mutex<(Option<String>, Option<Instant>)> = Mutex::new((None, None)); // the one being started; the last failure
    let lock = || WARM.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((m, _)) = server::running() {
        return m == model;
    }
    let Ok(cat) = load() else { return false };
    let dir = models_dir(settings);
    let Some(m) =
        cat.models.iter().find(|m| m.id == model && CHAT_ROLES.contains(&m.role.as_str()) && !is_off(settings, &cat, m) && model_here(&dir, m)).cloned()
    else {
        return false;
    };
    if llama_runtime(&cat).is_none() {
        return false;
    }
    {
        let mut w = lock();
        if let Some(starting) = &w.0 {
            return starting == model;
        }
        if w.1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return false;
        }
        w.0 = Some(model.to_string());
    }
    let settings = settings.clone();
    let started = spawn_job("model warm-up", move || {
        let up = spec_of(&settings, &cat, &m, false, false, None).and_then(|spec| server::start_standby(&spec));
        let mut w = lock();
        w.0 = None;
        if let Err(e) = up {
            // A server or file problem
            crate::log(&format!("built-in: {} didn't start in the background ({e})", m.id));
            w.1 = Some(Instant::now());
        }
    });
    if !started {
        lock().0 = None;
    }
    started
}

// A file search's words in each of `languages` (English names: "German"), by the loaded chat model (translator), the
// languages at once, thinking off. Err: no model for it now, the server's error or the deadline.
pub fn translate(text: &str, languages: &[&str], deadline: Instant) -> Result<Vec<String>, String> {
    let cat = load()?;
    let (m, lease) = translator(&store::snapshot(), &cat).ok_or("No chat model is loaded to translate with")?;
    let text = pure::cut_chars(text.trim(), TRANSLATE_CHARS);
    let out: Result<Vec<String>, String> = std::thread::scope(|s| {
        let asks: Vec<_> = languages
            .iter()
            .map(|lang| {
                let body = json!({
                    "model": m.id, "max_tokens": TRANSLATE_TOKENS, "temperature": 0, "chat_template_kwargs": {"enable_thinking": false},
                    "messages": [{"role": "user", "content": format!("Translate this file search into {lang}. Reply with the translation only.\n\n{text}")}],
                });
                let (base, key, name) = (&lease.base, &lease.key, &m.name);
                s.spawn(move || call(&format!("{base}/chat/completions"), key, &body, name, None, deadline))
            })
            .collect();
        asks.into_iter()
            .map(|a| {
                let v = a.join().map_err(|_| "A translation failed".to_string())??;
                Ok(v["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string())
            })
            .collect()
    });
    // Only a translation that came keeps a model that translations alone use from its idle stop
    if out.is_ok() {
        server::touch(&lease);
    }
    out
}

// The reranker's self-test (server::rerank_device): file-like candidates for three queries scored on the CPU, timed
// (its time per file decides how many files it reranks there), then on the card (dev, when there is one), each on a
// server of its own, after a first request. The card is used only when every score is within RERANK_TOL of the CPU's
// (tried once more with fp16 off, as gpu_check) and it's faster; one that doesn't load, crashes or gives NaN fails.
// {gpu, noF16, gpuMs, cpuMs, cpuDocMs, diff, error}; Err: the CPU's side failed.
fn rerank_check(spec: &server::Spec, dev: Option<&str>, cancel: Option<&CancelToken>) -> Result<Value, String> {
    // bge's scores are raw logits (about -11 to +8 for files); Q4_K_M on a graphics card differed from the CPU's by
    // 0.14 on average and 0.6 at most, the same file first for every query (a wrong driver: far more, or NaN)
    const RERANK_TOL: f32 = 1.0;
    const QUERIES: [&str; 3] = ["the invoice from the electrician", "Quittung vom Baumarkt", "meeting notes about the budget"];
    const NAMES: [&str; 10] = [
        "Invoice 4471.pdf",
        "quittung_2024-03.jpg",
        "Budget 2025.xlsx",
        "meeting notes.docx",
        "README.md",
        "facture électricien.pdf",
        "IMG_2291.jpg",
        "main.rs",
        "Mietvertrag.pdf",
        "notes.txt",
    ];
    const FOLDERS: [&str; 5] =
        ["Documents / Finance / 2025 / Invoices", "Downloads", "Pictures / 2024 / Paris", "Documents / code / app / src / core", "Desktop / Work"];
    const WORDS: [&str; 12] =
        ["invoice", "electrician", "total due", "Quittung", "Baumarkt", "budget", "meeting", "agenda", "fn main() {", "EUR 1.250,00", "contract", "notes"];
    // 30 files (the Find files bar's list) as the reranker reads them (files::rank::rerank_text): name, folder, type
    // and date, and the most of their text it reads, so the CPU's time per file is a real list's at the most
    let mut x: u32 = 11;
    let mut next = |n: usize| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 8) as usize % n
    };
    let docs: Vec<String> = (0..30)
        .map(|_| {
            let mut d =
                format!("{}\nfolder: {}\ntype: Document, modified 2025-0{}-1{}", NAMES[next(NAMES.len())], FOLDERS[next(FOLDERS.len())], 1 + next(9), next(10));
            let words: Vec<&str> = (0..40).map(|_| WORDS[next(WORDS.len())]).collect();
            d.push('\n');
            d.push_str(pure::cut_chars(&words.join(" "), 150));
            d
        })
        .collect();
    let run = |device: Option<&server::Gpu>| -> Result<(f64, Vec<f32>), String> {
        let p = server::probe(spec, device, cancel)?;
        let until = Instant::now() + Duration::from_secs(120);
        post_rerank(&p.base, &p.key, &spec.name, QUERIES[0], &docs, cancel, until)?;
        let (mut best, mut scores) = (f64::MAX, Vec::new());
        for q in QUERIES {
            let t = Instant::now();
            scores.extend(post_rerank(&p.base, &p.key, &spec.name, q, &docs, cancel, until)?);
            best = best.min(t.elapsed().as_secs_f64());
        }
        Ok((best, scores))
    };
    let (cpu_s, cpu) = run(None)?;
    let ms = |s: f64| (s * 1000.0).round();
    let doc_ms = (cpu_s * 1000.0 / docs.len() as f64 * 10.0).round() / 10.0;
    let Some(dev) = dev else {
        return Ok(json!({"gpu": false, "noF16": false, "gpuMs": null, "cpuMs": ms(cpu_s), "cpuDocMs": doc_ms, "diff": null, "error": "no graphics card"}));
    };
    let mut last = Value::Null;
    for no_f16 in [false, true] {
        let got = run(Some(&server::Gpu { dev: dev.to_string(), no_f16 }));
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(http::Error::Cancelled.to_string());
        }
        // The largest difference from the CPU's scores; a missing or NaN one is infinite
        let (gpu_s, diff, error) = match got {
            Ok((s, gpu)) if gpu.len() == cpu.len() => {
                (s, cpu.iter().zip(&gpu).map(|(a, b)| (a - b).abs()).fold(0.0f32, |m, d| if d.is_nan() { f32::INFINITY } else { m.max(d) }), Value::Null)
            }
            Ok(_) => (0.0, f32::INFINITY, "scores missing".into()),
            Err(e) => (0.0, f32::INFINITY, e.into()),
        };
        last = json!({"gpu": diff <= RERANK_TOL && gpu_s < cpu_s, "noF16": no_f16, "gpuMs": ms(gpu_s), "cpuMs": ms(cpu_s), "cpuDocMs": doc_ms,
            "diff": if diff.is_finite() { json!((diff as f64 * 1000.0).round() / 1000.0) } else { Value::Null }, "error": error});
        if diff <= RERANK_TOL {
            break;
        }
    }
    Ok(last)
}

// Indexing's self-test on a graphics card (server::index_device): the same texts embedded there and on the CPU, each on
// a server of its own, timed after a first request. The card is used only when its vectors match the CPU's (cosine
// CHECK_COS or more for every text: some drivers give wrong ones, Intel's Vulkan with fp16 for one, so it's tried once
// more with fp16 off) and it's faster. The card failing (it doesn't load, crashes, or its numbers come back NaN, so
// none) fails the test too. {gpu, noF16, gpuMs, cpuMs, cosine, error}; Err: the CPU's side failed or the indexer
// stopped (it runs again).
fn gpu_check(spec: &server::Spec, dev: &str, cancel: Option<&CancelToken>) -> Result<Value, String> {
    const CHECK_COS: f32 = 0.99;
    // File-like texts from a few words to the model's limit, in the languages files are in
    const WORDS: [&str; 24] = [
        "invoice",
        "factura",
        "Rechnung",
        "électricien",
        "Mietvertrag",
        "reçu d'achat",
        "report",
        "budget 2023",
        "meeting notes",
        "contract",
        "summer trip photos",
        "fn main() {",
        "return Ok(x);",
        "SELECT * FROM",
        "договор аренды",
        "résumé",
        "Q1 1 250,00 €",
        "€ 99.95",
        "folder: Documents / Taxes",
        "type: PDF document",
        "modified 2024-03-05",
        "README install steps",
        "Überweisung",
        "#include <stdio.h>",
    ];
    let mut x: u32 = 7;
    let texts: Vec<String> = (0..128)
        .map(|i| {
            (0..2 + i % 64)
                .map(|_| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    WORDS[(x >> 8) as usize % WORDS.len()]
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let run = |device: Option<&server::Gpu>| -> Result<(f64, Vec<Vec<f32>>), String> {
        let p = server::probe(spec, device, cancel)?;
        let until = Instant::now() + Duration::from_secs(120);
        let post = |t: &[&str]| post(&p.base, &p.key, &spec.model, &spec.name, t, Prefix::Passage, EMBED_CHARS, cancel, until);
        post(&refs[..1])?;
        let t = Instant::now();
        let mut out = Vec::new();
        for chunk in refs.chunks(32) {
            out.extend(post(chunk)?);
        }
        Ok((t.elapsed().as_secs_f64(), out))
    };
    let (cpu_s, cpu) = run(None)?;
    let mut last = Value::Null;
    for no_f16 in [false, true] {
        let got = run(Some(&server::Gpu { dev: dev.to_string(), no_f16 }));
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(http::Error::Cancelled.to_string());
        }
        // The worst text's cosine; a missing or NaN vector is -1
        let (gpu_s, cosine, error) = match got {
            Ok((s, gpu)) if gpu.len() == cpu.len() => {
                (s, cpu.iter().zip(&gpu).map(|(a, b)| pure::dot(a, b)).fold(1.0f32, |m, c| if c.is_nan() { -1.0 } else { m.min(c) }), Value::Null)
            }
            Ok(_) => (0.0, -1.0, "vectors missing".into()),
            Err(e) => (0.0, -1.0, e.into()),
        };
        last = json!({"gpu": cosine >= CHECK_COS && gpu_s < cpu_s, "noF16": no_f16, "gpuMs": (gpu_s * 1000.0).round(), "cpuMs": (cpu_s * 1000.0).round(),
            "cosine": (cosine as f64 * 10000.0).round() / 10000.0, "error": error});
        if cosine >= CHECK_COS {
            break;
        }
    }
    Ok(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The catalog shipped next to the defaults: every entry whole, the runtime pinned, roles for the tiers
    #[test]
    fn the_shipped_catalog() {
        let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Rondell.models.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let cat = parse(&v).unwrap();
        assert_eq!(cat.models.len(), v["models"].as_array().unwrap().len(), "no entry left out");
        assert!(cat.runtime.file.url.contains(&cat.runtime.tag) && cat.runtime.file.name.contains(&cat.runtime.tag), "the zip is the pinned release's");
        for role in ["general", "general-light", "minimal", "embed", "rerank"] {
            assert!(cat.models.iter().any(|m| m.role == role), "a model for {role}");
        }
        let rerank = cat.models.iter().find(|m| m.role == RERANK_ROLE).unwrap();
        assert!(["--rerank", "--pooling", "rank"].iter().all(|a| rerank.args.iter().any(|x| x == a)), "the GGUF names no pooling: the server is told");
        // While file search is on, the embedding model's download is file search's: its files and the reranker's
        let e5 = cat.models.iter().find(|m| m.role == EMBED_ROLE).unwrap();
        let names = |s: Value| files_of(&cat, e5, &s).iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(json!({"files": {"on": true}})), [e5.files[0].name.clone(), rerank.files[0].name.clone()]);
        assert_eq!(names(json!({"files": {"on": false}})), [e5.files[0].name.clone()]);
        assert_eq!(files_of(&cat, rerank, &json!({"files": {"on": true}})).len(), 1, "only the embedding model's brings it");
        assert!(cfg!(not(target_arch = "x86_64")) || !cpu_name().is_empty(), "the self-tests' key names the processor");
        let names: Vec<&str> = cat.models.iter().flat_map(|m| m.files.iter().map(|f| f.name.as_str())).collect();
        assert!(names.iter().enumerate().all(|(i, n)| !names[..i].contains(n)), "each file has a name of its own: {names:?}");
        assert!(cat.models.iter().filter(|m| CHAT_ROLES.contains(&m.role.as_str())).all(|m| m.vision), "the chat models can see");
        // Voice input: its own runtime (an archive), and the only model with one
        let voice = cat.models.iter().find(|m| m.role == VOICE_ROLE).unwrap();
        let rt = voice.runtime.as_ref().unwrap();
        assert!(
            rt.file.keep.contains(&"sherpa-onnx-c-api.dll".to_string())
                && rt.file.url.contains(&format!("/download/v{}/", rt.tag.trim_start_matches("sherpa-onnx-")))
        );
        assert_eq!(voice.files[0].keep.len(), 4);
        assert!(cat.models.iter().all(|m| m.runtime.is_none() || m.role == VOICE_ROLE));
        assert_eq!(cat.runtimes().map(|r| r.tag.as_str()).collect::<Vec<_>>(), [cat.runtime.tag.as_str(), rt.tag.as_str()]);
        // Every download has a path of its own on the mirror
        let all: Vec<&CatFile> = cat.runtimes().map(|r| &r.file).chain(cat.models.iter().flat_map(|m| &m.files)).collect();
        let urls: Vec<String> = all.iter().map(|f| fetch::source_url(&f.url, &f.sha256, Some("https://dl.example")).unwrap()).collect();
        assert!(urls.iter().enumerate().all(|(i, u)| !urls[..i].contains(u)), "{urls:?}");
    }

    // A cancelled check keeps what an earlier one found (writes nothing: the file isn't in the default folder and the
    // earlier result goes into memory only); one left by an older Rondell still counts as there
    #[test]
    fn a_cancelled_check_records_nothing() {
        let dir = std::env::temp_dir().join(format!("rondell-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.gguf");
        std::fs::write(&path, b"model").unwrap();
        let f = CatFile { kind: "model".into(), name: "m.gguf".into(), url: String::new(), sha256: "a".repeat(64), bytes: 5, keep: Vec::new() };
        let (len, t) = stamp(&path).unwrap();
        seen().as_mut().unwrap().insert(key(&path), Seen { len, t, sum: Ok(f.sha256.clone()) });
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(check(&path, &f, &cancel, &mut |_| {}).is_err());
        assert_eq!(have(&path, &f), Have::Ok, "the good check stays");
        seen().as_mut().unwrap().remove(&key(&path));
        assert!(usable(&Have::Ok) && usable(&Have::Unchecked) && usable(&Have::Failed(String::new())));
        assert!(!usable(&Have::Failed("unreadable".into())) && !usable(&Have::Missing) && !usable(&Have::Partial(1)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A file others can change is hashed before each start even when its size and time are its last good check's (a
    // same-length file with its time put back); one only we can change is trusted by them
    #[test]
    fn a_file_others_can_change_is_hashed_each_start() {
        assert!(must_hash(true, true), "checked at this size and time, but shared");
        assert!(!must_hash(true, false));
        assert!(must_hash(false, false) && must_hash(false, true));
        let me = "S-1-5-21-1-2-3-1001";
        const WRITE_DATA: u32 = 0x2;
        assert!(lets_write(who("S-1-5-11", me), WRITE_DATA, 0), "Authenticated Users may write");
        assert!(lets_write(who("S-1-5-32-545", me), 0x1000_0000, 0), "Users, GENERIC_ALL");
        assert!(!lets_write(who("S-1-5-32-545", me), 0x1200a9, 0), "Users, read and run only");
        assert!(!lets_write(who("S-1-5-11", me), WRITE_DATA, INHERIT_ONLY_ACE.0 | 0x3), "inherit-only: for files made later");
        assert!(!lets_write(who(me, me), 0x1f01ff, 0), "ours");
        for sid in ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464", "S-1-3-0"] {
            assert!(!lets_write(who(sid, me), 0x1f01ff, 0), "{sid}");
        }
        // The system's own files: only TrustedInstaller writes; what can't be read counts as shared
        let sys = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("kernel32.dll");
        assert!(!shared(&sys));
        assert!(shared(&std::env::temp_dir().join("rondell-no-such-dir").join("m.gguf")));
    }

    // A network folder's file loads as its checked copy here, so a swap on the share after the check never loads; one
    // that isn't the catalog's leaves no copy, and one gone from the share doesn't load from an old copy
    #[test]
    fn a_network_file_loads_as_its_checked_copy() {
        let root = std::env::temp_dir().join(format!("rondell-copy-{}", std::process::id()));
        let (share, here) = (root.join("share"), root.join("here"));
        std::fs::create_dir_all(&share).unwrap();
        let mut h = Sha256::new().unwrap();
        h.update(b"model");
        let f = CatFile { kind: "model".into(), name: "m.gguf".into(), url: String::new(), sha256: h.hex(), bytes: 5, keep: Vec::new() };
        let bad = CatFile { name: "b.gguf".into(), ..f.clone() };
        let (src, never) = (share.join("m.gguf"), CancelToken::new());
        std::fs::write(&src, b"model").unwrap();
        assert_eq!(local_copy(&src, &here, &f, &never).unwrap(), Some(here.join("m.gguf")));
        std::fs::write(&src, b"evil!").unwrap();
        assert_eq!(local_copy(&src, &here, &f, &never).unwrap(), Some(here.join("m.gguf")));
        assert_eq!(std::fs::read(here.join("m.gguf")).unwrap(), b"model", "the checked copy loads, not the swapped file");
        std::fs::write(share.join("b.gguf"), b"other").unwrap();
        assert_eq!(local_copy(&share.join("b.gguf"), &here, &bad, &never).unwrap(), None);
        assert!(!here.join("b.gguf").exists() && !fetch::part(&here.join("b.gguf")).exists(), "no copy of another file");
        std::fs::remove_file(&src).unwrap();
        assert_eq!(local_copy(&src, &here, &f, &never).unwrap(), None, "gone from the share");
        seen().as_mut().unwrap().remove(&key(&here.join("m.gguf")));
        let _ = std::fs::remove_dir_all(&root);
        assert!(remote(Path::new(r"\\host\share\Models")) && remote(Path::new(r"\\?\UNC\host\share")) && !remote(&std::env::temp_dir()));
    }

    // The runtime as unpacked passes; a changed, added or missing file doesn't; one from before the record gets one
    #[test]
    fn the_runtime_is_checked_against_its_record() {
        let dir = std::env::temp_dir().join(format!("rondell-runtime-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("llama-server.exe"), b"exe").unwrap();
        std::fs::write(dir.join("ggml.dll"), b"dll").unwrap();
        assert!(runtime_intact(&dir, None).unwrap(), "no record yet: recorded now");
        assert!(dir.join(RECORD).is_file() && runtime_intact(&dir, None).unwrap());
        std::fs::write(dir.join("ggml.dll"), b"DLL").unwrap();
        assert!(!runtime_intact(&dir, None).unwrap(), "a changed file");
        record_runtime(&dir).unwrap();
        std::fs::write(dir.join("version.dll"), b"planted").unwrap();
        assert!(!runtime_intact(&dir, None).unwrap(), "an added file");
        std::fs::remove_file(dir.join("version.dll")).unwrap();
        assert!(runtime_intact(&dir, None).unwrap());
        std::fs::remove_file(dir.join("ggml.dll")).unwrap();
        assert!(!runtime_intact(&dir, None).unwrap(), "a missing file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // What Rondell downloads by itself: whatever a feature that's on lacks, never what's off, cancelled or running
    #[test]
    fn what_is_missing_is_fetched() {
        let (none, files) = (Uses::default(), Uses { files: true, ..Default::default() });
        let (rules, follow) = (Uses { rules: true, ..Default::default() }, Uses { follow: true, ..Default::default() });
        let here = |runtime, embed, rerank| Here { runtime, embed, rerank };
        let (fresh, whole) = (here(false, false, false), here(true, true, true));
        // (what's on, what's here, off, stopped, running, offline) → next
        let cases = [
            (none, fresh, false, false, false, false, Next::Nothing),
            (files, fresh, false, false, false, false, Next::Fetch),
            (rules, fresh, false, false, false, false, Next::Fetch),
            (follow, fresh, false, false, false, false, Next::Fetch),
            (files, whole, false, false, false, false, Next::Nothing),
            (files, here(false, true, true), false, false, false, false, Next::Fetch),
            (files, here(true, false, true), false, false, false, false, Next::Fetch),
            (files, here(true, true, false), false, false, false, false, Next::Fetch),
            // Only file search has the reranker
            (rules, here(true, true, false), false, false, false, false, Next::Nothing),
            (rules, here(false, true, true), false, false, false, false, Next::Fetch),
            (follow, here(true, false, true), false, false, false, false, Next::Fetch),
            // The user said no: it stays gone, and no later look asks again
            (files, fresh, true, false, false, false, Next::Nothing),
            (files, fresh, false, true, false, false, Next::Nothing),
            (rules, fresh, true, false, false, true, Next::Nothing),
            // Not now
            (files, fresh, false, false, true, false, Next::Later),
            (files, fresh, false, false, false, true, Next::Later),
            (files, whole, false, false, true, true, Next::Nothing),
        ];
        for (i, (uses, here, off, stopped, running, offline, want)) in cases.into_iter().enumerate() {
            assert_eq!(fetch_next(uses, here, off, stopped, running, || offline), want, "case {i}: {uses:?} {here:?}");
        }
        assert_eq!(fetch_next(files, whole, false, false, false, || panic!("asked for nothing")), Next::Nothing);
        // A running one stops once it's for nothing that's on, or for file search gone off (its reranker)
        assert!(files.over(none) && files.over(rules) && follow.over(none));
        assert!(!files.over(files) && !rules.over(files) && !follow.over(rules));
        // A cancel holds over a restart (the file), till Download or a feature turned on
        set_stopped("a", true);
        set_stopped("b", true);
        set_stopped("a", true);
        assert_eq!(stopped(), ["b", "a"]);
        set_stopped("b", false);
        assert_eq!(stopped(), ["a"]);
        set_stopped("a", false);
        assert!(stopped().is_empty() && !stopped_file().exists());
        assert!(files.more(none) && files.more(rules) && rules.more(none));
        assert!(!files.more(files) && !none.more(files) && !follow.more(none));
        // A minute, doubled by each try that didn't bring it, up to an hour; waiting for a network costs nothing
        let mut wait = Duration::ZERO;
        let mut secs = |next: Next| {
            wait = fetch_wait(&next, wait);
            wait.as_secs()
        };
        assert_eq!([secs(Next::Later), secs(Next::Fetch), secs(Next::Later), secs(Next::Fetch)], [60, 120, 120, 240]);
        assert_eq!((0..8).map(|_| secs(Next::Fetch)).last(), Some(3600));
    }

    // What's on, from the settings; the stock ones use nothing, and a model switched off and deleted is never fetched
    #[test]
    fn what_uses_the_embedding_model() {
        let mut s: Value = serde_json::from_str(crate::assets::DEFAULTS_JSON).unwrap();
        assert_eq!(uses_of(&s, false), Uses::default(), "a fresh install downloads nothing before a feature needs it");
        s["rules"].as_array_mut().unwrap().push(json!({"id": "k", "when": "kind", "kind": "address", "ring": "text"}));
        assert_eq!(uses_of(&s, false), Uses { rules: true, ..Default::default() });
        s["rules"].as_array_mut().unwrap().last_mut().unwrap()["ring"] = "gone".into();
        assert!(!uses_of(&s, false).any(), "a ring that's gone or off never asks");
        s["files"]["on"] = true.into();
        assert_eq!(uses_of(&s, true), Uses { files: true, rules: false, follow: true });
        let cat = load().unwrap();
        let e5 = cat.models.iter().find(|m| m.role == EMBED_ROLE).unwrap();
        let gone = Here { runtime: true, embed: false, rerank: false };
        let next = |s: &Value| fetch_next(uses_of(s, true), gone, is_off(s, &cat, e5), false, false, || false);
        assert_eq!(next(&s), Next::Fetch);
        s["builtin"]["off"] = json!([e5.id]);
        assert_eq!(next(&s), Next::Nothing, "off and deleted: it stays gone");
        for st in
            s["rings"].as_array_mut().unwrap().iter_mut().flat_map(|r| r["pills"].as_array_mut().unwrap()).flat_map(|p| p["steps"].as_array_mut().unwrap())
        {
            st.as_object_mut().unwrap().remove("continue");
        }
        assert!(!uses_of(&s, true).follow, "no pill follows up any more");
    }

    // A llama.cpp zip packed again, unpacked as an install does it: every file of it kept, and its record holds
    //   RONDELL_RUNTIME_ZIP=<path to the zip> cargo test a_repacked_runtime_unpacks -- --ignored
    #[test]
    #[ignore]
    fn a_repacked_runtime_unpacks() {
        let zip = PathBuf::from(std::env::var("RONDELL_RUNTIME_ZIP").expect("RONDELL_RUNTIME_ZIP"));
        let dir = std::env::temp_dir().join(format!("rondell-repacked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unpack_runtime(&zip, &dir).unwrap();
        assert!(runtime_intact(&dir, None).unwrap());
        let mut names: Vec<String> =
            zip::entries(&mut std::fs::File::open(&zip).unwrap()).unwrap().into_iter().map(|e| e.name).chain([RECORD.to_string()]).collect();
        names.sort();
        assert_eq!(folders(&dir), names, "nothing in the zip is left out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A runtime whose program is gone (an antivirus took it) is replaced, and a zip an earlier try couldn't unpack is
    // tried again, not downloaded again: no address here answers. One that can't unpack counts as no use.
    #[test]
    fn a_broken_runtime_is_installed_again() {
        let dir = paths::runtime_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b1")).unwrap();
        std::fs::write(dir.join("b1").join("ggml.dll"), b"old").unwrap();
        let zip = dir.join("rt.zip");
        let install = |files: &[(&str, &[u8], bool)]| {
            std::fs::write(&zip, zip::tests::zip(files)).unwrap();
            let sha256 = fetch::sha256_file(&zip, &CancelToken::new(), &mut |_| {}).unwrap();
            let file = CatFile {
                kind: "zip".into(),
                name: "rt.zip".into(),
                url: "https://127.0.0.1:1/rt.zip".into(),
                sha256,
                bytes: std::fs::metadata(&zip).unwrap().len(),
                keep: Vec::new(),
            };
            let cat = Catalog {
                runtime: Runtime { name: "llama.cpp".into(), tag: "b1".into(), file, license: "MIT".into(), license_url: String::new() },
                models: Vec::new(),
            };
            install_runtime(&cat, &cat.runtime, &dir.join("no models"), &CancelToken::new(), &mut |_, _| {})
        };
        let before = fetch_state().spoiled;
        assert!(install(&[("ggml.dll", b"dll", false)]).unwrap_err().contains("no llama-server.exe"));
        assert!(zip.is_file() && fetch_state().spoiled > before, "kept for the next try, and counted");
        install(&[("llama-server.exe", b"exe", true), ("ggml.dll", b"dll", false)]).unwrap();
        assert!(runtime_intact(&dir.join("b1"), None).unwrap() && std::fs::read(dir.join("b1").join("ggml.dll")).unwrap() == b"dll");
        assert!(!zip.exists());
        // Its program is gone after that good install: the next one counts, once
        std::fs::remove_file(dir.join("b1").join("llama-server.exe")).unwrap();
        let before = fetch_state().spoiled;
        install(&[("llama-server.exe", b"exe", true)]).unwrap();
        install(&[("llama-server.exe", b"exe", true)]).unwrap();
        assert_eq!(fetch_state().spoiled, before + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Installing a runtime clears older ones' folders but keeps every runtime the catalog names (llama.cpp's and voice
    // input's), and files
    #[test]
    fn a_runtime_install_keeps_the_others() {
        let dir = std::env::temp_dir().join(format!("rondell-runtimes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["b1", "sherpa-onnx-1.13.8", "b0", "b1.part"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("rt.zip"), b"zip").unwrap();
        clear_runtimes(&dir, &["b1", "sherpa-onnx-1.13.8"], "b1");
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["b1", "rt.zip", "sherpa-onnx-1.13.8"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn runtime_folder(dir: &Path, name: &str, record: bool) {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(dir.join(name).join("llama-server.exe"), b"exe").unwrap();
        if record {
            record_runtime(&dir.join(name)).unwrap();
        }
    }

    fn folders(dir: &Path) -> Vec<String> {
        let mut left: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        left
    }

    // The pin moved and the models are here: an older llama.cpp with its record serves (the highest of several; none
    // without a record, being unpacked or being cleared), and a clear keeps it until the pinned one is here
    #[test]
    fn an_older_runtime_serves_until_the_pinned_one_is_here() {
        let dir = std::env::temp_dir().join(format!("rondell-older-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tags = ["b1", "sherpa-onnx-1.13.8"];
        assert_eq!(older_runtime(&dir, &tags), None, "no runtime folder");
        for (d, record) in [("b9", true), ("b11617", true), ("b20000", false), ("b30000.part", true), ("b40000.gone", true), ("sherpa-onnx-1.13.8", true)] {
            runtime_folder(&dir, d, record);
        }
        std::fs::write(dir.join("rt.zip"), b"zip").unwrap();
        assert_eq!(older_runtime(&dir, &tags).as_deref(), Some("b11617"));
        clear_runtimes(&dir, &tags, "b1");
        assert_eq!(folders(&dir), ["b11617", "rt.zip", "sherpa-onnx-1.13.8"], "llama.cpp's isn't here: the one that serves stays");
        runtime_folder(&dir, "b1", true);
        clear_runtimes(&dir, &tags, "b1");
        assert_eq!(folders(&dir), ["b1", "rt.zip", "sherpa-onnx-1.13.8"], "llama.cpp's is here: the older one goes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A runtime whose llama-server.exe runs (open, not shared for delete) can't be renamed: it stays whole, not
    // half-deleted, and a later clear removes it
    #[test]
    fn a_running_runtime_is_left_whole() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("rondell-running-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        runtime_folder(&dir, "b0", false);
        std::fs::write(dir.join("b0").join("ggml.dll"), b"dll").unwrap();
        const FILE_SHARE_READ: u32 = 1;
        let running = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(dir.join("b0").join("llama-server.exe")).unwrap();
        clear_runtimes(&dir, &["b1"], "b1");
        assert_eq!(folders(&dir), ["b0"]);
        assert!(dir.join("b0").join("ggml.dll").is_file(), "nothing of it deleted");
        drop(running);
        clear_runtimes(&dir, &["b1"], "b1");
        assert!(folders(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // An archive that matches is packed until its folder has every kept file; then it's there (the archive gone)
    #[test]
    fn an_archive_is_there_once_unpacked() {
        let dir = std::env::temp_dir().join(format!("rondell-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("v.tar.bz2");
        std::fs::write(&path, b"archive").unwrap();
        let f = CatFile {
            kind: "model".into(),
            name: "v.tar.bz2".into(),
            url: String::new(),
            sha256: "e".repeat(64),
            bytes: 7,
            keep: vec!["a.onnx".into(), "b.txt".into()],
        };
        assert_eq!(unpacked(&path, &f), Some(dir.join("v")));
        assert_eq!(have(&path, &f), Have::Unchecked);
        remember(&path, Some(Ok(f.sha256.clone())));
        assert_eq!(have(&path, &f), Have::Packed, "checked, not unpacked");
        std::fs::create_dir_all(dir.join("v")).unwrap();
        std::fs::write(dir.join("v").join("a.onnx"), b"a").unwrap();
        assert_eq!(have(&path, &f), Have::Packed, "a kept file missing");
        std::fs::write(dir.join("v").join("b.txt"), b"b").unwrap();
        assert_eq!(have(&path, &f), Have::Packed, "no record: not unpacked whole");
        let rec: Map<String, Value> =
            f.keep.iter().map(|k| (k.clone(), json!({"bytes": 1, "modified": stamp(&dir.join("v").join(k)).unwrap().1, "sha256": "0".repeat(64)}))).collect();
        std::fs::write(dir.join("v").join(RECORD), json!({"archive": f.sha256, "files": rec}).to_string()).unwrap();
        std::fs::remove_file(&path).unwrap();
        remember(&path, None);
        assert_eq!(have(&path, &f), Have::Ok, "its folder is whole, with its record");
        let repinned = CatFile { sha256: "d".repeat(64), ..f.clone() };
        assert_eq!(have(&path, &repinned), Have::Missing, "the catalog pins another archive: not this folder");
        assert_eq!(unpacked(&dir.join("m.gguf"), &CatFile { name: "m.gguf".into(), keep: Vec::new(), ..f.clone() }), None);
        // What Delete frees: the unpacked folder's files (its record too) and a runtime folder's, by their sizes
        let rt = dir.join("rt");
        std::fs::create_dir_all(&rt).unwrap();
        std::fs::write(rt.join("x.dll"), b"dll").unwrap();
        let rec = std::fs::metadata(dir.join("v").join(RECORD)).unwrap().len();
        assert_eq!(on_disk(&dir, &[&f], Some(rt)), 2 + rec + 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_entries_are_checked() {
        let file = |name: &str, url: &str| json!({"name": name, "url": url, "sha256": "a".repeat(64), "bytes": 5});
        let v = json!({"runtime": {"tag": "b1", "name": "llama.cpp", "file": "rt.zip", "url": "https://x/rt.zip", "sha256": "b".repeat(64), "bytes": 9}, "models": [
            {"id": "ok", "role": "general", "capabilities": {"vision": true}, "server": {"ctx": 999_999, "pooling": "mean", "embedding": true, "host": "0.0.0.0"},
             "files": [file("ok.gguf", "https://h/ok.gguf"), {"kind": "mmproj", "name": "ok-mm.gguf", "url": "https://h/mm", "sha256": "c".repeat(64), "bytes": 1}]},
            {"id": "http", "files": [file("a.gguf", "http://h/a.gguf")]},
            {"id": "path", "files": [file("..\\a.gguf", "https://h/a.gguf")]},
            {"id": "two", "files": [file("a.gguf", "https://h/a"), file("b.gguf", "https://h/b")]},
            {"id": "ok", "files": [file("c.gguf", "https://h/c")]},
        ]});
        let cat = parse(&v).unwrap();
        assert_eq!(cat.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["ok"], "http, a path, two models and a second id are left out");
        let m = &cat.models[0];
        assert!(m.vision && m.name == "ok");
        assert_eq!(m.args, ["-c", "32768", "--pooling", "mean", "--embedding"], "only what Rondell knows, never where it listens");
        assert!(parse(&json!({"runtime": {"tag": "..\\x"}})).is_err());
        // An archive names the files it keeps, each a plain name
        let arch = |keep: Value| json!({"name": "v.tar.bz2", "url": "https://h/v.tar.bz2", "sha256": "d".repeat(64), "bytes": 9, "keep": keep});
        let v = json!({"runtime": v["runtime"].clone(), "models": [
            {"id": "voice", "files": [arch(json!(["encoder.onnx", "tokens.txt"]))]}, {"id": "none", "files": [arch(json!([]))]},
            {"id": "path", "files": [arch(json!(["..\\x.dll"]))]}, {"id": "empty", "files": [arch(json!([""]))]},
        ]});
        let cat = parse(&v).unwrap();
        assert_eq!(cat.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["voice"], "no keep, a path or an empty name: left out");
        assert_eq!(cat.models[0].files[0].keep, ["encoder.onnx", "tokens.txt"]);
        // A model's own runtime is an archive that keeps its files, in a folder of its own
        let rt = |file: &str, tag: &str, keep: Value| json!({"name": "sherpa-onnx", "tag": tag, "file": file, "url": "https://h/rt", "sha256": "f".repeat(64), "bytes": 9, "keep": keep});
        let model = |id: &str, runtime: Value| json!({"id": id, "role": "voice", "runtime": runtime, "files": [arch(json!(["tokens.txt"]))]});
        let v = json!({"runtime": v["runtime"].clone(), "models": [
            model("voice", rt("s.tar.bz2", "s1", json!(["c-api.dll", "onnxruntime.dll"]))), model("nokeep", rt("s.tar.bz2", "s1", json!([]))),
            model("zip", rt("s.zip", "s1", json!(["c-api.dll"]))), model("llama", rt("s.tar.bz2", "b1", json!(["c-api.dll"]))),
            model("notag", rt("s.tar.bz2", "", json!(["c-api.dll"]))),
        ]});
        let cat = parse(&v).unwrap();
        assert_eq!(cat.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["voice"], "no keep, a zip, llama.cpp's tag or none: left out");
        let own = cat.models[0].runtime.as_ref().unwrap();
        assert_eq!((own.tag.as_str(), own.file.name.as_str(), own.file.kind.as_str()), ("s1", "s.tar.bz2", "runtime"));
        assert_eq!(own.file.keep, ["c-api.dll", "onnxruntime.dll"]);
        assert!(cat.runtime.file.keep.is_empty());
        assert_eq!(models_dir(&json!({"builtin": {"modelsDir": "relative\\x"}})), paths::default_models_dir());
        assert_eq!(models_dir(&json!({"builtin": {"modelsDir": "D:\\Models"}})), PathBuf::from("D:\\Models"));
    }
}
