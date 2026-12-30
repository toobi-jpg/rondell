// The walk: one folder's listing with the rules applied (FindFirstFileExW, so each name comes with its attributes, size,
// time and a link's reparse tag), and a root's whole tree, depth-first. A link (junction, symlink) is never followed.
use std::collections::HashMap;

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES},
        Storage::FileSystem::{
            FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
        },
    },
};

use super::rules::{self, Excludes, Skip};
use crate::core::CancelToken;

struct Entry {
    name: String,
    attrs: u32,
    tag: u32,
    size: u64,
    mtime: i64,
}

// A file to index
#[derive(Clone, Debug)]
pub struct Found {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub mtime: i64, // ms since 1970
    pub name_only: bool,
    pub cloud: bool, // name only while it's a cloud placeholder or offline (rules::fetched): read once it's here
}

#[derive(Default)]
pub struct Listing {
    pub files: Vec<Found>,
    pub dirs: Vec<String>,  // the subfolders to walk
    pub gone: Option<Skip>, // the folder itself is left out (an installed program)
}

// What a walk saw (never logged)
#[derive(Default, Debug)]
pub struct Stats {
    pub folders: usize,
    pub files_seen: usize,
    pub kept: usize,
    pub errors: usize,
    pub skipped: HashMap<Skip, usize>, // folders pruned and files left out, by rule
    pub failed: Vec<String>,           // folders that couldn't be listed, or only in part: what's under them is kept
}

impl Stats {
    fn skip(&mut self, s: Skip) {
        *self.skipped.entry(s).or_default() += 1;
    }
}

// FILETIME (100 ns since 1601) → ms since 1970
fn ms(lo: u32, hi: u32) -> i64 {
    ((((hi as u64) << 32) | lo as u64) as i64 - 116_444_736_000_000_000) / 10_000
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

// The parent folder of a path ("C:\" for "C:\x")
pub fn parent(path: &str) -> Option<&str> {
    let i = path.trim_end_matches('\\').rfind('\\')?;
    Some(if i == 2 && path.as_bytes()[1] == b':' { &path[..3] } else { &path[..i] })
}

fn at_drive_root(dir: &str) -> bool {
    let d = dir.trim_end_matches('\\');
    d.len() == 2 && d.as_bytes()[1] == b':'
}

// A folder's names; Err: it can't be listed, or only in part (a share that went away halfway)
fn read(dir: &str) -> std::io::Result<Vec<Entry>> {
    // Past MAX_PATH only with the long-path prefix
    let pattern = match join(dir, "*") {
        p if p.len() < 240 => p,
        p if p.starts_with("\\\\") => format!("\\\\?\\UNC\\{}", &p[2..]),
        p => format!("\\\\?\\{p}"),
    };
    let wide: Vec<u16> = pattern.encode_utf16().chain(Some(0)).collect();
    let mut data = WIN32_FIND_DATAW::default();
    let h = match unsafe {
        FindFirstFileExW(PCWSTR(wide.as_ptr()), FindExInfoBasic, &mut data as *mut _ as _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH)
    } {
        Ok(h) => h,
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(Vec::new()),
        Err(e) => return Err(std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF)),
    };
    let mut out = Vec::new();
    loop {
        let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
        // A name that isn't valid UTF-16 couldn't be opened again from its String: left out
        if let Ok(name) = String::from_utf16(&data.cFileName[..len]) {
            if name != "." && name != ".." {
                let tag = if data.dwFileAttributes & rules::REPARSE != 0 { data.dwReserved0 } else { 0 };
                out.push(Entry {
                    name,
                    attrs: data.dwFileAttributes,
                    tag,
                    size: ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64,
                    mtime: ms(data.ftLastWriteTime.dwLowDateTime, data.ftLastWriteTime.dwHighDateTime),
                });
            }
        }
        match unsafe { FindNextFileW(h, &mut data) } {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_NO_MORE_FILES.to_hresult() => break,
            Err(e) => {
                unsafe {
                    let _ = FindClose(h);
                }
                return Err(std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF));
            }
        }
    }
    unsafe {
        let _ = FindClose(h);
    }
    Ok(out)
}

pub fn child_names(path: &str) -> Vec<String> {
    read(path).map(|es| es.into_iter().map(|e| e.name.to_lowercase()).collect()).unwrap_or_default()
}

// One folder with the rules applied. root: a root the user picked (its own listing's rules don't apply to it).
pub fn list(dir: &str, root: bool, excludes: &Excludes, stats: &mut Stats) -> std::io::Result<Listing> {
    let entries = read(dir)?;
    let lower: Vec<(String, bool)> = entries.iter().map(|e| (e.name.to_lowercase(), e.attrs & rules::DIRECTORY != 0)).collect();
    let shards = if root {
        Vec::new()
    } else {
        match rules::contents(&lower) {
            Ok(shards) => shards,
            Err(skip) => {
                stats.skip(skip);
                return Ok(Listing { gone: Some(skip), ..Default::default() });
            }
        }
    };
    let siblings: Vec<String> = lower.iter().map(|(n, _)| n.clone()).collect();
    let drive_root = at_drive_root(dir);
    let mut out = Listing::default();
    for (e, (lname, is_dir)) in entries.iter().zip(&lower) {
        let path = join(dir, &e.name);
        if *is_dir {
            stats.folders += 1;
            let skip = if shards.contains(lname) {
                Some(Skip::HashShard)
            } else {
                rules::folder(lname, e.attrs, e.tag, drive_root, &siblings, || child_names(&path))
                    .or_else(|| excludes.skips(&path.to_lowercase(), lname).then_some(Skip::Excluded))
            };
            match skip {
                Some(s) => stats.skip(s),
                None => out.dirs.push(path),
            }
            continue;
        }
        stats.files_seen += 1;
        if let Some(s) = rules::file(lname, e.attrs, e.tag).or_else(|| excludes.skips(&path.to_lowercase(), lname).then_some(Skip::Excluded)) {
            stats.skip(s);
            continue;
        }
        let ext = rules::ext(lname);
        stats.kept += 1;
        out.files.push(Found {
            name_only: rules::name_only(&ext, e.attrs),
            cloud: rules::fetched(e.attrs),
            path,
            name: e.name.clone(),
            ext,
            size: e.size as i64,
            mtime: e.mtime,
        });
    }
    Ok(out)
}

// A root's tree (or a new folder's, root false), depth-first; `each` gets every folder's listing. Err: the root itself
// can't be listed; a folder below it that can't goes to stats.failed (one that's gone meanwhile doesn't). Stops when
// cancelled (Ok(false)).
pub fn walk(
    top: &str,
    root: bool,
    excludes: &Excludes,
    cancel: &CancelToken,
    stats: &mut Stats,
    mut each: impl FnMut(&str, &Listing),
) -> std::io::Result<bool> {
    let mut stack = vec![(top.to_string(), root)];
    let mut first = true;
    while let Some((dir, is_root)) = stack.pop() {
        if cancel.is_cancelled() {
            return Ok(false);
        }
        let listing = match list(&dir, is_root, excludes, stats) {
            Ok(l) => l,
            Err(e) if first => return Err(e),
            Err(e) => {
                stats.errors += 1;
                if e.kind() != std::io::ErrorKind::NotFound {
                    stats.failed.push(dir);
                }
                continue;
            }
        };
        first = false;
        each(&dir, &listing);
        stack.extend(listing.dirs.iter().rev().map(|d| (d.clone(), false)));
    }
    Ok(true)
}

// Why a file or folder is or isn't in the index, as the walk would decide it (Settings' filesWhy)
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    NotUnderRoot,
    Missing,               // it isn't there, or a folder on the way can't be listed
    Program(Skip, String), // under a program's own folder (rules::program_folder): the rule and that folder
    Skipped(Skip, String), // the rule and the folder or file it matched
    NameOnly,              // a file indexed by name, path and date only
    Indexed,               // a file indexed in full, or a folder that's walked
}

// The walk's rules from the root down to `path`, each folder on the way listed as the walk lists it (its own listing's
// rules, its names beside it). roots: as files::roots gives them. Reads the disk: a worker's.
pub fn explain(path: &str, roots: &[String], excludes: &Excludes) -> Verdict {
    let path = path.trim().replace('/', "\\");
    let lower = path.to_lowercase();
    let under = |r: &str| {
        let r = r.to_lowercase();
        lower == r.trim_end_matches('\\') || lower.strip_prefix(r.as_str()).is_some_and(|x| r.ends_with('\\') || x.starts_with('\\'))
    };
    let Some(root) = roots.iter().filter(|r| under(r)).max_by_key(|r| r.len()) else { return Verdict::NotUnderRoot };
    let parts: Vec<&str> = path.get(root.len()..).unwrap_or("").split('\\').filter(|p| !p.is_empty()).collect();
    let (mut dir, mut folder) = (root.clone(), true);
    for (i, part) in parts.iter().enumerate() {
        let Ok(entries) = read(&dir) else { return Verdict::Missing };
        let names = lowered(&entries);
        // A folder below the root is judged by its own listing first, as list() does
        let shards = match (i > 0).then(|| rules::contents(&names)) {
            Some(Err(skip)) => return Verdict::Program(skip, dir),
            Some(Ok(shards)) => shards,
            None => Vec::new(),
        };
        let lname = part.to_lowercase();
        let Some((e, &(_, is_dir))) = entries.iter().zip(&names).find(|(_, (n, _))| *n == lname) else { return Verdict::Missing };
        let at = join(&dir, &e.name);
        let skip = if !is_dir {
            if i + 1 < parts.len() {
                return Verdict::Missing;
            }
            rules::file(&lname, e.attrs, e.tag)
        } else if shards.contains(&lname) {
            Some(Skip::HashShard)
        } else {
            let siblings: Vec<String> = names.iter().map(|(n, _)| n.clone()).collect();
            rules::folder(&lname, e.attrs, e.tag, at_drive_root(&dir), &siblings, || child_names(&at))
        };
        match skip.or_else(|| excludes.skips(&at.to_lowercase(), &lname).then_some(Skip::Excluded)) {
            Some(s) if rules::program_folder(s, &lname) => return Verdict::Program(s, at),
            Some(s) => return Verdict::Skipped(s, at),
            None if !is_dir && rules::name_only(&rules::ext(&lname), e.attrs) => return Verdict::NameOnly,
            None => (dir, folder) = (at, is_dir),
        }
    }
    if !folder {
        return Verdict::Indexed;
    }
    // A folder asked about: one below the root goes when its own listing says it's a program's
    match read(&dir) {
        Err(_) => Verdict::Missing,
        Ok(entries) => match (!parts.is_empty()).then(|| rules::contents(&lowered(&entries))) {
            Some(Err(skip)) => Verdict::Program(skip, dir),
            _ => Verdict::Indexed,
        },
    }
}

fn lowered(entries: &[Entry]) -> Vec<(String, bool)> {
    entries.iter().map(|e| (e.name.to_lowercase(), e.attrs & rules::DIRECTORY != 0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(join("C:\\", "x"), "C:\\x");
        assert_eq!(join("C:\\a", "x"), "C:\\a\\x");
        assert_eq!(parent("C:\\a\\b.txt"), Some("C:\\a"));
        assert_eq!(parent("C:\\a"), Some("C:\\"));
        assert_eq!(parent("\\\\srv\\share\\x"), Some("\\\\srv\\share"));
        assert!(at_drive_root("D:\\") && at_drive_root("D:") && !at_drive_root("D:\\x"));
        assert_eq!(ms(0xD53E_8000, 0x019D_B1DE), 0, "1970 in FILETIME");
    }

    // A tree with build output beside its project, a program folder, a hash store, hidden and excluded things
    #[test]
    fn walks_a_tree_with_the_rules() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let w = |rel: &str, body: &str| {
            let p = tmp.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        w("Docs\\Tax 2023.pdf", "x");
        w("Docs\\~$Tax 2023.docx", "lock");
        w("Proj\\Cargo.toml", "[package]");
        w("Proj\\src\\main.rs", "fn main() {}");
        w("Proj\\target\\debug\\proj.exe", "MZ");
        w("Notes\\target\\plan.md", "a folder called target that's the user's");
        w("Tool\\tool.exe", "MZ");
        for d in ["a.dll", "b.dll", "c.dll"] {
            w(&format!("Tool\\{d}"), "MZ");
        }
        for i in 0..16 {
            w(&format!("Store\\{i:02x}\\0123456789abcdef0123"), "blob");
        }
        w("Store\\index.txt", "kept");
        w("node_modules\\x\\index.js", "skipped");
        w("Archive\\old.txt", "excluded by the user");
        w("setup.exe", "MZ");
        w("debug.log", "never read");
        let root = tmp.to_string_lossy().to_string();
        let mut stats = Stats::default();
        let mut found = Vec::new();
        let x = Excludes::new([format!("{root}\\Archive").as_str()]);
        assert!(walk(&root, true, &x, &CancelToken::new(), &mut stats, |_, l| found
            .extend(l.files.iter().map(|f| (f.path[root.len() + 1..].to_string(), f.name_only))))
        .unwrap());
        found.sort();
        let want = [
            ("Docs\\Tax 2023.pdf", false),
            ("Notes\\target\\plan.md", false),
            ("Proj\\Cargo.toml", false),
            ("Proj\\src\\main.rs", false),
            ("Store\\index.txt", false),
            ("debug.log", true),
            ("setup.exe", true),
        ];
        assert_eq!(found, want.map(|(p, n)| (p.to_string(), n)));
        assert_eq!(stats.kept, 7);
        assert_eq!(stats.skipped.get(&Skip::BesideProject), Some(&1));
        assert_eq!(stats.skipped.get(&Skip::Install), Some(&1));
        assert_eq!(stats.skipped.get(&Skip::HashShard), Some(&16));
        assert_eq!(stats.skipped.get(&Skip::Excluded), Some(&1));
        assert_eq!(stats.skipped.get(&Skip::FileName), Some(&1));
        assert!(walk(&format!("{root}\\missing"), true, &x, &CancelToken::new(), &mut stats, |_, _| {}).is_err(), "a root that isn't there");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Build folders and virtual environments only where their marker is; explain() says what the walk does and why
    #[test]
    fn marker_gated_folders_and_why() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-why-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let w = |rel: &str| {
            let p = tmp.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        };
        for f in [
            "Docs\\Tax 2023.pdf",
            "Docs\\~$Tax 2023.docx",
            "Proj\\Cargo.toml",
            "Proj\\target\\debug\\proj.exe",
            "Web\\package.json",
            "Web\\dist\\app.js",
            "Photos\\build\\cat.jpg",
            "Scans\\out\\scan 1.pdf",
            "Py\\env\\pyvenv.cfg",
            "Py\\env\\Lib\\site.py",
            "Notes\\env\\staging.txt",
            "App\\Podfile",
            "App\\Pods\\x.h",
            "Tool\\tool.exe",
            "Tool\\a.dll",
            "Tool\\b.dll",
            "Tool\\c.dll",
            "AppData\\Local\\state.json",
            "Archive\\old.txt",
            "setup.exe",
        ] {
            w(f);
        }
        let root = tmp.to_string_lossy().to_string();
        let x = Excludes::new([format!("{root}\\Archive").as_str()]);
        let mut found = Vec::new();
        walk(&root, true, &x, &CancelToken::new(), &mut Stats::default(), |_, l| found.extend(l.files.iter().map(|f| f.path[root.len() + 1..].to_string())))
            .unwrap();
        found.sort();
        let want = [
            "App\\Podfile",
            "Docs\\Tax 2023.pdf",
            "Notes\\env\\staging.txt",
            "Photos\\build\\cat.jpg",
            "Proj\\Cargo.toml",
            "Scans\\out\\scan 1.pdf",
            "Web\\package.json",
            "setup.exe",
        ];
        assert_eq!(found, want);
        let roots = [root.clone()];
        let why = |rel: &str| explain(&format!("{root}\\{rel}"), &roots, &x);
        let at = |rel: &str| format!("{root}\\{rel}");
        assert_eq!(why("Docs\\Tax 2023.pdf"), Verdict::Indexed);
        assert_eq!(why("docs\\tax 2023.PDF"), Verdict::Indexed, "any case");
        assert_eq!(why("Photos\\build\\cat.jpg"), Verdict::Indexed);
        assert_eq!(why("Photos\\build"), Verdict::Indexed, "a folder that's walked");
        assert_eq!(why("Docs\\~$Tax 2023.docx"), Verdict::Skipped(Skip::FileName, at("Docs\\~$Tax 2023.docx")));
        assert_eq!(why("Proj\\target\\debug\\proj.exe"), Verdict::Skipped(Skip::BesideProject, at("Proj\\target")));
        assert_eq!(why("Web\\dist\\app.js"), Verdict::Skipped(Skip::BesideProject, at("Web\\dist")));
        assert_eq!(why("Py\\env\\Lib\\site.py"), Verdict::Skipped(Skip::VirtualEnv, at("Py\\env")));
        assert_eq!(why("App\\Pods\\x.h"), Verdict::Skipped(Skip::BesideProject, at("App\\Pods")));
        assert_eq!(why("Archive\\old.txt"), Verdict::Skipped(Skip::Excluded, at("Archive")));
        assert_eq!(why("Tool\\tool.exe"), Verdict::Program(Skip::Install, at("Tool")));
        assert_eq!(why("Tool"), Verdict::Program(Skip::Install, at("Tool")));
        assert_eq!(why("AppData\\Local\\state.json"), Verdict::Program(Skip::FolderName, at("AppData")));
        assert_eq!(why("setup.exe"), Verdict::NameOnly);
        assert_eq!(why("Docs\\missing.pdf"), Verdict::Missing);
        assert_eq!(why("Docs\\Tax 2023.pdf\\x"), Verdict::Missing, "a file isn't a folder");
        assert_eq!(explain(&root, &roots, &x), Verdict::Indexed, "the root");
        assert_eq!(explain("Z:\\elsewhere\\a.txt", &roots, &x), Verdict::NotUnderRoot);
        assert_eq!(explain(&format!("{root}x\\a.txt"), &roots, &x), Verdict::NotUnderRoot, "a sibling with the root's name as a prefix");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A file symlink (here to a file outside the root; it could be \\host\share\x) is never listed: reading it would
    // follow it. Making one needs Developer Mode or admin: without it the test says so and passes.
    #[test]
    fn a_file_symlink_is_never_listed() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("root")).unwrap();
        std::fs::write(tmp.join("secret.txt"), "aws_secret_access_key").unwrap();
        std::fs::write(tmp.join("root").join("plan.txt"), "kept").unwrap();
        if let Err(e) = std::os::windows::fs::symlink_file(tmp.join("secret.txt"), tmp.join("root").join("notes.txt")) {
            eprintln!("a_file_symlink_is_never_listed: no symlink made ({e}); needs Developer Mode or admin");
            let _ = std::fs::remove_dir_all(&tmp);
            return;
        }
        let root = tmp.join("root").to_string_lossy().to_string();
        let x = Excludes::new(std::iter::empty::<&str>());
        let mut stats = Stats::default();
        let l = list(&root, true, &x, &mut stats).unwrap();
        let names: Vec<&str> = l.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["plan.txt"], "the link left out");
        assert_eq!((stats.kept, stats.skipped.get(&Skip::Link)), (1, Some(&1)), "counted as a link");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A file that's a reparse point with a third-party tag (not a cloud provider's): any user may make one, so these
    // tests run without Developer Mode, as a symlink's stand-in
    fn reparse_file(p: &std::path::Path) {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::IO::DeviceIoControl};
        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
        let f = std::fs::File::create(p).unwrap();
        // REPARSE_GUID_DATA_BUFFER: tag, data length, reserved, a GUID, then the data
        let mut buf = Vec::new();
        buf.extend(0x0000_7A11u32.to_le_bytes());
        buf.extend(4u16.to_le_bytes());
        buf.extend(0u16.to_le_bytes());
        buf.extend([0x5Au8; 16]);
        buf.extend(*b"link");
        unsafe { DeviceIoControl(HANDLE(f.as_raw_handle()), FSCTL_SET_REPARSE_POINT, Some(buf.as_ptr() as _), buf.len() as u32, None, 0, None, None) }.unwrap();
    }

    // Any reparse point that isn't a cloud placeholder is left out like a symlink
    #[test]
    fn a_file_reparse_point_is_never_listed() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-reparse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("plan.txt"), "kept").unwrap();
        reparse_file(&tmp.join("notes.txt"));
        let root = tmp.to_string_lossy().to_string();
        let mut stats = Stats::default();
        let l = list(&root, true, &Excludes::new(std::iter::empty::<&str>()), &mut stats).unwrap();
        let names: Vec<&str> = l.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["plan.txt"], "the reparse point left out");
        assert_eq!((stats.kept, stats.skipped.get(&Skip::Link)), (1, Some(&1)), "counted as a link");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // Settings' filesWhy says what the walk does with it
    #[test]
    fn why_a_file_reparse_point_is_left_out() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-reparse-why-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        reparse_file(&tmp.join("notes.txt"));
        let root = tmp.to_string_lossy().to_string();
        let at = format!("{root}\\notes.txt");
        assert_eq!(explain(&at, std::slice::from_ref(&root), &Excludes::new(std::iter::empty::<&str>())), Verdict::Skipped(Skip::Link, at));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
