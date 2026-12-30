// Downloads for the built-in models (on a worker): resumable into "<file>.part" with HTTP Range, checked against the
// catalog's sha256 before it takes the file's name. Hugging Face and GitHub answer with a redirect to their CDN, so a
// download follows up to MAX_HOPS redirects, https only; it adds no header but Range (WinHTTP's User-Agent is
// "Rondell"), never a key. The system's proxy applies (http.rs: anything but this PC). With services.json's
// downloadsUrl set, every file comes from that mirror instead (source_url), never from the catalog's address.
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use windows::{
    core::HSTRING,
    Win32::{
        Security::Cryptography::{
            BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptGenRandom, BCryptHashData, BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
    },
};

use crate::{core::CancelToken, http, pure, services};

const MAX_HOPS: usize = 5;
const READ: usize = 1 << 20;

// One file of the catalog: where it comes from, its sha256 (lowercase hex) and size
pub struct Source<'a> {
    pub url: &'a str,
    pub sha256: &'a str,
    pub bytes: u64,
}

// What a download is doing, for the page's progress bar
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Fetching,
    Checking,
}

pub fn part(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    file.with_file_name(name)
}

// It came whole and isn't the catalog's
pub const MISMATCH: &str = "The file didn't match its checksum, so it was deleted. Try again.";

// Fetches src into `to` (resuming a .part left by an earlier try), checks it, then gives it its name. progress: bytes
// so far of src.bytes.
pub fn download(src: &Source, to: &Path, cancel: &CancelToken, progress: &mut dyn FnMut(Phase, u64)) -> Result<(), String> {
    let part = part(to);
    let mut have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if have > src.bytes {
        let _ = std::fs::remove_file(&part);
        have = 0;
    }
    if have < src.bytes {
        room(to, src.bytes - have)?;
        let mirror = services::get("downloadsUrl");
        let url = source_url(src.url, src.sha256, mirror.as_deref())?;
        fetch(src, &url, mirror.is_some(), &part, have, cancel, progress)?;
    }
    let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if got != src.bytes {
        // Kept: the next try goes on from there
        return Err("The connection closed before the file was complete. Try again to resume.".into());
    }
    progress(Phase::Checking, 0);
    let sum = sha256_file(&part, cancel, &mut |n| progress(Phase::Checking, n))?;
    if !sum.eq_ignore_ascii_case(src.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(MISMATCH.into());
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

// What a download leaves free on its disk (the runtime's zip unpacks to under half of it)
const SPARE: u64 = 200 << 20;

// An error, before anything is written, when the disk of `to` can't take `bytes` more and keep SPARE (unknown: it goes on)
fn room(to: &Path, bytes: u64) -> Result<(), String> {
    let mut free = u64::MAX;
    if let Some(dir) = to.parent() {
        let _ = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None) };
    }
    if free < bytes.saturating_add(SPARE) {
        return Err(format!("Not enough space on the disk: this needs {} MB.", bytes.saturating_add(SPARE).div_ceil(1_000_000)));
    }
    Ok(())
}

// Where a catalog file is fetched from: with a mirror, <mirror>/models/<sha256>/<the address's last segment> (the sum
// keeps apart two files of one name, as the mmproj-F16.gguf files) and never the catalog's address; without one, the
// catalog's address
pub fn source_url(original: &str, sha256: &str, mirror: Option<&str>) -> Result<String, String> {
    let Some(mirror) = mirror else { return Ok(original.to_string()) };
    if !mirror.starts_with("https://") {
        return Err(format!("Not a secure address: {}", host_of(mirror)));
    }
    let name = original.rsplit('/').next().unwrap_or("");
    if !pure::download_name_ok(name, "") || sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("No download address for {original}"));
    }
    Ok(format!("{}/models/{}/{name}", mirror.trim_end_matches('/'), sha256.to_ascii_lowercase()))
}

// `mirrored`: a redirect may not leave the mirror's host (no third-party fetch)
fn fetch(src: &Source, url: &str, mirrored: bool, part: &Path, have: u64, cancel: &CancelToken, progress: &mut dyn FnMut(Phase, u64)) -> Result<(), String> {
    let mut url = url.to_string();
    for _ in 0..=MAX_HOPS {
        if !url.starts_with("https://") {
            return Err(format!("Not a secure address: {}", host_of(&url)));
        }
        let range = format!("bytes={have}-");
        let headers: Vec<(&str, &str)> = if have > 0 { vec![("Range", range.as_str())] } else { vec![] };
        // The request's own token: Cancel stops it, and so does a write that fails (a full disk), which is then an
        // error, not a cancel
        let abort = CancelToken::new();
        let stop = abort.clone();
        let Some(hook) = cancel.on_cancel(move || stop.cancel()) else { return Err(http::Error::Cancelled.to_string()) };
        let req = http::Request { headers: &headers, cancel: Some(&abort), ..http::Request::new("GET", &url) };
        let mut w = Writer { part, have, size: src.bytes, file: None, done: have, failed: None };
        let mut sink = |r: &http::Response, bytes: &[u8]| {
            if w.take(r.status, r.header("content-range"), bytes) {
                progress(Phase::Fetching, w.done);
            } else {
                abort.cancel(); // ends the request at once
            }
        };
        let res = http::send_to(&req, &mut sink);
        cancel.remove(hook);
        if let Some(f) = w.file.take() {
            let _ = f.sync_all();
        }
        if let Some(e) = w.failed {
            return Err(e);
        }
        let res = res.map_err(|e| net_error(&e, &url))?;
        match res.status {
            200 | 206 => return Ok(()),
            301 | 302 | 303 | 307 | 308 => {
                let next = res.header("location").and_then(|l| url::Url::parse(&url).ok()?.join(l).ok()).ok_or("A redirect without an address")?;
                if mirrored && !same_host(&url, next.as_str()) {
                    return Err(format!("{} sent the download elsewhere", host_of(&url)));
                }
                url = next.to_string();
            }
            416 => {
                // What's there doesn't fit this file any more: start over next time
                let _ = std::fs::remove_file(part);
                return Err("The download couldn't resume. Try again.".into());
            }
            s => return Err(format!("{} answered HTTP {s}", host_of(&url))),
        }
    }
    Err("Too many redirects".into())
}

// Where a reply's body goes: a 206 after what's there (only if it starts where that ends), a 200 over it (the server
// ignored Range); never more than the file's size. A failure is kept (and ends the request), never taken for a cancel.
struct Writer<'a> {
    part: &'a Path,
    have: u64,
    size: u64,
    file: Option<File>,
    done: u64,
    failed: Option<String>,
}

impl Writer<'_> {
    // false: it failed (failed says why), the rest isn't wanted
    fn take(&mut self, status: u16, content_range: Option<&str>, bytes: &[u8]) -> bool {
        if self.failed.is_some() {
            return false;
        }
        if let Err(e) = self.write(status, content_range, bytes) {
            self.failed = Some(e);
            return false;
        }
        true
    }

    fn write(&mut self, status: u16, content_range: Option<&str>, bytes: &[u8]) -> Result<(), String> {
        if self.file.is_none() {
            let resumed = status == 206;
            if resumed && content_range.and_then(pure::content_range_start) != Some(self.have) {
                return Err("The server didn't resume where the download stopped. Try again.".into());
            }
            if !resumed {
                self.done = 0;
            }
            let f = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(self.part);
            self.file = Some(f.map_err(|e| format!("{}: {e}", self.part.display()))?);
        }
        if self.done + bytes.len() as u64 > self.size {
            return Err("The server sent more than the file's size".into());
        }
        if let Some(f) = self.file.as_mut() {
            f.write_all(bytes).map_err(|e| format!("{}: {e}", self.part.display()))?;
        }
        self.done += bytes.len() as u64;
        Ok(())
    }
}

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
}

fn same_host(a: &str, b: &str) -> bool {
    let a = host_of(a);
    !a.is_empty() && a.eq_ignore_ascii_case(&host_of(b))
}

// http.rs's sentences speak of a provider; a download names the host
fn net_error(e: &http::Error, url: &str) -> String {
    match e {
        http::Error::Cancelled => "Stopped".into(),
        http::Error::Net { code, .. } if *code == windows::Win32::Networking::WinHttp::ERROR_WINHTTP_NAME_NOT_RESOLVED || e.cannot_connect() => {
            format!("Couldn't reach {}. Are you online?", host_of(url))
        }
        e => e.to_string(),
    }
}

// SHA-256 with Windows' CNG, lowercase hex
pub struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    pub fn new() -> Result<Self, String> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        let st = unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0) };
        if st.is_err() {
            return Err(format!("SHA-256 isn't available ({:#x})", st.0));
        }
        Ok(Sha256(h))
    }

    pub fn update(&mut self, bytes: &[u8]) {
        unsafe {
            let _ = BCryptHashData(self.0, bytes, 0);
        }
    }

    pub fn hex(self) -> String {
        let mut out = [0u8; 32];
        unsafe {
            let _ = BCryptFinishHash(self.0, &mut out, 0);
        }
        out.iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}

// A file's sha256; progress: bytes read so far
pub fn sha256_file(path: &Path, cancel: &CancelToken, progress: &mut dyn FnMut(u64)) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new()?;
    let mut buf = vec![0u8; READ];
    let mut done = 0u64;
    loop {
        if cancel.is_cancelled() {
            return Err("Stopped".into());
        }
        let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            return Ok(h.hex());
        }
        h.update(&buf[..n]);
        done += n as u64;
        progress(done);
    }
}

// Copies a file, hashing the bytes as they're written: the copy's sha256 (one read of a file on a share)
pub fn copy_sha256(from: &Path, to: &Path, cancel: &CancelToken) -> Result<String, String> {
    let mut f = File::open(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let mut out = File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut h = Sha256::new()?;
    let mut buf = vec![0u8; READ];
    loop {
        if cancel.is_cancelled() {
            return Err("Stopped".into());
        }
        let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", from.display()))?;
        if n == 0 {
            return Ok(h.hex());
        }
        out.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", to.display()))?;
        h.update(&buf[..n]);
    }
}

// n random bytes as hex, from the system's generator (the server's key). Err: it failed, and the buffer's zeros would be
// a key anyone could guess, so no server starts with it
pub fn random_hex(n: usize) -> Result<String, String> {
    let mut buf = vec![0u8; n];
    let st = unsafe { BCryptGenRandom(None, &mut buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if st.is_err() {
        return Err(format!("The system's random number generator failed (0x{:08x})", st.0));
    }
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use std::{net::TcpListener, sync::Mutex};

    use super::*;

    #[test]
    fn sha256_and_random() {
        let mut h = Sha256::new().unwrap();
        h.update(b"abc");
        assert_eq!(h.hex(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let (a, b) = (random_hex(16).unwrap(), random_hex(16).unwrap());
        assert!(a.len() == 32 && a != b);
    }

    // With a mirror: its copy under the sum, never the catalog's address; without one, the catalog's address
    #[test]
    fn mirror_addresses() {
        let hf = "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f17/mmproj-F16.gguf";
        let gh = "https://github.com/ggml-org/llama.cpp/releases/download/b12008/llama-b12008-bin-win-vulkan-x64.zip";
        let (a, b) = ("CD88EDCF8D031894960BB0C9C5B9B7E1FEA6EBEE02B9F7CE925A00D12891F864", "7035e9cb8d7c6a9681d07eef9a364783e86ea4cd73faab2eabb4f43a101830c7");
        let mirror = Some("https://dl.example");
        assert_eq!(
            source_url(hf, a, mirror).unwrap(),
            "https://dl.example/models/cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864/mmproj-F16.gguf"
        );
        assert_eq!(source_url(gh, b, Some("https://dl.example/")).unwrap(), format!("https://dl.example/models/{b}/llama-b12008-bin-win-vulkan-x64.zip"));
        assert_ne!(source_url(hf, a, mirror), source_url(&hf.replace("e87f17", "f6d537"), b, mirror), "two files of one name");
        assert_eq!(source_url(hf, a, Some("http://dl.example")).unwrap_err(), "Not a secure address: dl.example");
        assert!(source_url("https://x.example/a%20b.gguf", a, mirror).is_err() && source_url(hf, "00", mirror).is_err());
        assert_eq!(source_url(hf, a, None).unwrap(), hf);
        // a mirror's redirect stays on its host
        assert!(same_host("https://dl.example/models/x", "https://DL.example/y"));
        assert!(!same_host("https://dl.example/models/x", "https://cdn-lfs.hf.co/y") && !same_host("", ""));
    }

    // The range the test server was asked for
    static RANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

    // https only (a test server can't be one); a .part is checked before it gets
    // the file's name
    #[test]
    fn https_only_and_checked_before_naming() {
        let tmp = std::env::temp_dir().join(format!("rondell-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let to = tmp.join("m.gguf");
        let src = Source { url: "http://127.0.0.1:9/m.gguf", sha256: "00", bytes: 3 };
        let e = download(&src, &to, &CancelToken::new(), &mut |_, _| {}).unwrap_err();
        assert_eq!(e, "Not a secure address: 127.0.0.1");
        // A full .part with the wrong sum: deleted, never renamed
        std::fs::write(part(&to), b"abc").unwrap();
        let e = download(&src, &to, &CancelToken::new(), &mut |_, _| {}).unwrap_err();
        assert!(e.contains("checksum") && !part(&to).exists() && !to.exists(), "{e}");
        // The right sum: renamed
        std::fs::write(part(&to), b"abc").unwrap();
        let src = Source { sha256: "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD", ..src };
        let mut phases = Vec::new();
        download(&src, &to, &CancelToken::new(), &mut |p, _| phases.push(p)).unwrap();
        assert!(std::fs::read(&to).unwrap() == b"abc" && !part(&to).exists() && phases.contains(&Phase::Checking));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A download that would fill the disk doesn't start: no .part is left there
    #[test]
    fn a_full_disk_is_left_alone() {
        let to = std::env::temp_dir().join(format!("rondell-room-{}.gguf", std::process::id()));
        let src = Source { url: "https://127.0.0.1:1/m.gguf", sha256: "00", bytes: 1 << 60 };
        let e = download(&src, &to, &CancelToken::new(), &mut |_, _| {}).unwrap_err();
        assert!(e.starts_with("Not enough space on the disk") && !part(&to).exists(), "{e}");
        assert!(room(&to, 1).is_ok() && room(&std::env::temp_dir().join("rondell-no-such-dir").join("m.gguf"), 1 << 60).is_ok(), "room enough, or unknown");
    }

    // What fetch's sink writes: a 200 over what's there, a 206 only where it ends, never past the size; a write that
    // fails is an error that ends the request (not a cancel)
    #[test]
    fn writes_are_checked() {
        let tmp = std::env::temp_dir().join(format!("rondell-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let part = tmp.join("m.gguf.part");
        let writer = |have: u64, part| Writer { part, have, size: 5, file: None, done: have, failed: None };
        std::fs::write(&part, b"old").unwrap();
        let mut w = writer(3, &part);
        assert!(w.take(200, None, b"abc") && w.take(200, None, b"de") && w.done == 5, "the server ignored Range: from the start");
        assert!(!w.take(200, None, b"x") && w.failed.as_deref() == Some("The server sent more than the file's size"));
        assert!(!w.take(200, None, b""), "nothing more after a failure");
        drop(w);
        assert_eq!(std::fs::read(&part).unwrap(), b"abcde");
        std::fs::write(&part, b"ab").unwrap();
        let mut w = writer(2, &part);
        assert!(!w.take(206, Some("bytes 0-4/5"), b"abcde") && w.failed.as_deref().unwrap().contains("didn't resume"));
        drop(w);
        assert_eq!(std::fs::read(&part).unwrap(), b"ab", "nothing written");
        let mut w = writer(2, &part);
        assert!(w.take(206, Some("bytes 2-4/5"), b"cde") && w.done == 5);
        drop(w);
        assert_eq!(std::fs::read(&part).unwrap(), b"abcde");
        // Can't be written (a folder in its place, as a read-only share or a full disk would refuse)
        let blocked = tmp.join("dir.part");
        std::fs::create_dir_all(&blocked).unwrap();
        let mut w = writer(0, &blocked);
        assert!(!w.take(200, None, b"x") && w.failed.as_deref().unwrap().starts_with(&blocked.display().to_string()));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // send_to tells the sink the status before the body: what fetch decides a resume on
    #[test]
    fn the_sink_sees_the_status_first() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/f", listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            let range = req.lines().find(|l| l.starts_with("range:")).unwrap_or("").to_string();
            RANGES.lock().unwrap().push(range);
            let _ = s.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-4/5\r\nContent-Length: 3\r\n\r\ncde");
        });
        let mut seen = Vec::new();
        let r = http::send_to(&http::Request { headers: &[("Range", "bytes=2-")], ..http::Request::new("GET", &url) }, &mut |r, b| {
            seen.push((r.status, r.header("content-range").and_then(pure::content_range_start), b.to_vec()))
        })
        .unwrap();
        assert_eq!((r.status, seen), (206, vec![(206, Some(2), b"cde".to_vec())]));
        assert_eq!(RANGES.lock().unwrap().last().map(String::as_str), Some("range: bytes=2-"));
    }
}
