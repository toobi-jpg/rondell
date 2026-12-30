// Watches a root's whole tree (ReadDirectoryChangesW) and marks the folders where something changed; the indexer
// rescans each once it has been quiet for a moment (indexer.rs QUIET). A change under a folder that's skipped wherever it
// is (AppData, node_modules, dot-folders) is dropped here. When Windows' buffer overflows the whole root is walked again.
// A watch that fails (a share that went offline or was offline at the start, the PC slept, a drive was unplugged) is
// started again, after RETRY and then less and less often (RETRY_MAX); once it runs again its root is walked again.
// One thread per root, ended by the indexer's CancelToken.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use windows::{
    core::{Error, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_ATTRIBUTES,
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::{
            Threading::{CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects, INFINITE},
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        },
    },
};

use super::{rules, walk};
use crate::core::{spawn_job, CancelToken};

// What changed since the indexer last looked
#[derive(Default)]
pub struct Dirty {
    pub dirs: HashMap<String, (String, Instant)>, // lowercase folder → (the folder, its last change)
    pub roots: Vec<String>,                       // roots to walk again (an overflow)
}

pub type Shared = Arc<Mutex<Dirty>>;

pub fn lock(d: &Shared) -> std::sync::MutexGuard<'_, Dirty> {
    d.lock().unwrap_or_else(|e| e.into_inner())
}

// The folder to look at again for a change at `rel` (relative to root), or None when it's under a folder skipped
// wherever it is
pub fn changed_dir(root: &str, rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('\\').filter(|p| !p.is_empty()).collect();
    let (_, folders) = parts.split_last()?;
    if folders.iter().any(|f| rules::always_skipped(&f.to_lowercase())) {
        return None;
    }
    Some(folders.iter().fold(root.to_string(), |d, f| walk::join(&d, f)))
}

const RETRY: Duration = Duration::from_secs(5);
const RETRY_MAX: Duration = Duration::from_secs(600);

pub fn start(root: String, dirty: Shared, cancel: CancelToken) {
    start_with(root, dirty, cancel, RETRY);
}

fn start_with(root: String, dirty: Shared, cancel: CancelToken, retry: Duration) {
    spawn_job("file watch", move || {
        let (mut wait, mut again) = (retry, false);
        loop {
            let mut ran = None;
            let Err(e) = watch(&root, &dirty, &cancel, again, &mut ran) else { return };
            if cancel.is_cancelled() {
                return;
            }
            // Said once each time it stops (not on every try while a share is offline)
            if ran.is_some() || !again {
                crate::log(&format!("file search: a folder's watch stopped ({e}); it's tried again"));
            }
            // One that ran a while starts over at the shortest wait
            if ran.is_some_and(|t: Instant| t.elapsed() >= RETRY_MAX) {
                wait = retry;
            }
            if !cancel.sleep(wait) {
                return;
            }
            (wait, again) = ((wait * 2).min(RETRY_MAX), true);
        }
    });
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// A kernel handle works from any thread: the stop event is set by whichever thread cancels
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

struct Unhook<'a>(&'a CancelToken, u64);

impl Drop for Unhook<'_> {
    fn drop(&mut self) {
        self.0.remove(self.1);
    }
}

// Ok: cancelled. again: it failed before, so its root is walked once the watch runs. ran: when it began to watch.
fn watch(root: &str, dirty: &Shared, cancel: &CancelToken, again: bool, ran: &mut Option<Instant>) -> Result<(), String> {
    let wide: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
    let dir = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            None,
        )
    }
    .map(Handle)
    .map_err(|e| e.message())?;
    let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map(Handle).map_err(|e| e.message())?;
    // Set on cancel, so the wait below wakes only for a change or a cancel; the hook holds it open
    let stop = Arc::new(unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map(Handle).map_err(|e| e.message())?);
    let set = stop.clone();
    let Some(id) = cancel.on_cancel(move || unsafe {
        let _ = SetEvent(set.0);
    }) else {
        return Ok(());
    };
    let _unhook = Unhook(cancel, id);
    // 64 KB: the most a network share takes; DWORD-aligned
    let mut buf = vec![0u32; 16 * 1024];
    // Attributes too: a cloud file downloaded changes only those (indexer.rs put reads it then)
    let filter =
        FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
    loop {
        let mut ov = OVERLAPPED { hEvent: event.0, ..Default::default() };
        unsafe {
            let _ = ResetEvent(event.0);
            ReadDirectoryChangesW(dir.0, buf.as_mut_ptr() as _, (buf.len() * 4) as u32, true, filter, None, Some(&mut ov), None).map_err(|e| e.message())?;
        }
        // Watching (again): what changed while it wasn't is found by a walk
        if ran.is_none() {
            *ran = Some(Instant::now());
            let mut d = lock(dirty);
            if again && !d.roots.iter().any(|r| r == root) {
                d.roots.push(root.to_string());
                super::indexer::wake();
            }
        }
        let mut n = 0u32;
        let woke = unsafe { WaitForMultipleObjects(&[event.0, stop.0], false, INFINITE) };
        if woke != WAIT_OBJECT_0 {
            // Cancelled, or the wait failed: the read must end before buf and ov go away
            let failed = (woke.0 != WAIT_OBJECT_0.0 + 1).then(|| Error::from_thread().message());
            unsafe {
                let _ = CancelIoEx(dir.0, Some(&ov));
                let _ = GetOverlappedResult(dir.0, &ov, &mut n, true);
            }
            return failed.map_or(Ok(()), Err);
        }
        unsafe { GetOverlappedResult(dir.0, &ov, &mut n, false) }.map_err(|e| e.message())?;
        if cancel.is_cancelled() {
            return Ok(());
        }
        let mut d = lock(dirty);
        // 0 bytes: more changed than the buffer held
        if n == 0 {
            if !d.roots.iter().any(|r| r == root) {
                d.roots.push(root.to_string());
                super::indexer::wake();
            }
            continue;
        }
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize) };
        let mut at = 0usize;
        let now = Instant::now();
        // Only a folder not marked yet wakes the indexer: one marked again is rescanned later, which it finds when it
        // wakes for the earlier time
        let mut new = false;
        while at + 12 <= bytes.len() {
            let u32_at = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
            let (next, len) = (u32_at(at) as usize, u32_at(at + 8) as usize);
            let name: Vec<u16> = bytes[at + 12..(at + 12 + len).min(bytes.len())].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            if let Some(folder) = changed_dir(root, &String::from_utf16_lossy(&name)) {
                new |= d.dirs.insert(folder.to_lowercase(), (folder, now)).is_none();
            }
            if next == 0 {
                break;
            }
            at += next;
        }
        if new {
            super::indexer::wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_folder_changed() {
        assert_eq!(changed_dir("C:\\Users\\me", "Documents\\a.txt").as_deref(), Some("C:\\Users\\me\\Documents"));
        assert_eq!(changed_dir("C:\\Users\\me", "a.txt").as_deref(), Some("C:\\Users\\me"));
        assert_eq!(changed_dir("D:\\", "Photos\\2023\\x.jpg").as_deref(), Some("D:\\Photos\\2023"));
        assert_eq!(changed_dir("C:\\Users\\me", "AppData\\Local\\Temp\\x.tmp"), None);
        assert_eq!(changed_dir("C:\\Users\\me", "code\\app\\node_modules\\x\\i.js"), None);
        assert_eq!(changed_dir("C:\\Users\\me", "code\\.git\\index"), None);
        assert_eq!(changed_dir("C:\\Users\\me", "code\\node_modules").as_deref(), Some("C:\\Users\\me\\code"), "a new skipped folder: its parent is looked at");
    }

    // A file written under a watched folder marks its folder, as does a file whose attributes alone change (a cloud
    // file downloaded)
    #[test]
    fn notices_a_new_file() {
        use windows::{
            core::HSTRING,
            Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_OFFLINE},
        };
        let tmp = std::env::temp_dir().join(format!("rondell-files-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("Docs")).unwrap();
        std::fs::create_dir_all(tmp.join("Cloud")).unwrap();
        std::fs::write(tmp.join("Cloud").join("plan.txt"), "here").unwrap();
        let root = tmp.to_string_lossy().to_string();
        let dirty: Shared = Default::default();
        let cancel = CancelToken::new();
        start(root.clone(), dirty.clone(), cancel.clone());
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(tmp.join("Docs").join("new.txt"), "hello").unwrap();
        let want = format!("{root}\\Docs").to_lowercase();
        let mut seen = false;
        for _ in 0..40 {
            if lock(&dirty).dirs.contains_key(&want) {
                seen = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        unsafe { SetFileAttributesW(&HSTRING::from(tmp.join("Cloud").join("plan.txt").as_os_str()), FILE_ATTRIBUTE_OFFLINE) }.unwrap();
        let cloud = format!("{root}\\Cloud").to_lowercase();
        let attrs = (0..40).any(|_| {
            lock(&dirty).dirs.contains_key(&cloud) || {
                std::thread::sleep(std::time::Duration::from_millis(50));
                false
            }
        });
        cancel.cancel();
        assert!(seen && attrs, "new file {seen}, attributes {attrs}");
        std::thread::sleep(std::time::Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A root that can't be watched (a share offline at the start, a drive unplugged) is tried again; once it's watched
    // it's walked again (what changed meanwhile), and its changes are seen
    #[test]
    fn starts_again_after_an_error() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-watch-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("Share").to_string_lossy().to_string();
        let dirty: Shared = Default::default();
        let cancel = CancelToken::new();
        start_with(root.clone(), dirty.clone(), cancel.clone(), Duration::from_millis(50));
        std::thread::sleep(Duration::from_millis(300));
        assert!(lock(&dirty).roots.is_empty(), "not there: nothing to walk yet");
        std::fs::create_dir_all(tmp.join("Share")).unwrap();
        let until = |f: &dyn Fn(&Dirty) -> bool| {
            (0..100).any(|_| {
                f(&lock(&dirty)) || {
                    std::thread::sleep(Duration::from_millis(50));
                    false
                }
            })
        };
        assert!(until(&|d| d.roots == [root.clone()]), "watched now, and walked again");
        std::fs::write(tmp.join("Share").join("new.txt"), "hello").unwrap();
        assert!(until(&|d| d.dirs.contains_key(&root.to_lowercase())), "its changes are seen");
        cancel.cancel();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // The watch waits without a limit, so a cancel has to wake it
    #[test]
    fn ends_on_cancel() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-watch-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let root = tmp.to_string_lossy().to_string();
        let (dirty, cancel) = (Shared::default(), CancelToken::new());
        let (tx, rx) = std::sync::mpsc::channel();
        let (r, d, c) = (root.clone(), dirty.clone(), cancel.clone());
        std::thread::spawn(move || tx.send(watch(&r, &d, &c, true, &mut None)));
        // It watches once it has asked for the root's walk
        let watching = (0..200).any(|_| {
            lock(&dirty).roots == [root.clone()] || {
                std::thread::sleep(Duration::from_millis(50));
                false
            }
        });
        cancel.cancel();
        assert!(watching);
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(Ok(())), "ended by the cancel");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
