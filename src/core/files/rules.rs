// What file search indexes: these rules, plus the user's own excludes. Folders: their own listing first (hash shards, an
// installed program), then for each subfolder: a link (reparse point), a drive root's system folders, tool and cache
// folder names, build folders beside their project file, folders whose own files say what they are (Unity's Library, a
// Python virtual environment), dot-folders, hidden / system. Files: hidden / system, names, build extensions. The first
// rule that matches wins. Also what a file is (kind, a label for the embedding) and the support-file rule search down-ranks.
// Std only and Windows-free.

// Windows' file attributes (FILE_ATTRIBUTE_*)
pub const HIDDEN: u32 = 0x2;
pub const SYSTEM: u32 = 0x4;
pub const DIRECTORY: u32 = 0x10;
pub const REPARSE: u32 = 0x400;
pub const OFFLINE: u32 = 0x1000;
pub const RECALL_ON_OPEN: u32 = 0x4_0000;
pub const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

// Why something isn't indexed (counted under it)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skip {
    Link,          // a junction or symlink: following it loops or counts another tree twice
    DriveRoot,     // Windows, Program Files, … at a drive's root
    FolderName,    // AppData, node_modules, .git, build, …
    BesideProject, // target beside Cargo.toml, bin / obj beside a .csproj, build beside package.json, Unity's caches, …
    UnityLibrary,  // a Library holding Unity's caches, also away from its project
    VirtualEnv,    // venv / env holding pyvenv.cfg
    DotFolder,     // .anything, anaconda*, miniconda*
    Hidden,        // hidden or system
    Install,       // an .exe with 3+ .dlls: an installed or portable program
    HashShard,     // one of 16+ folders named 00-ff: a content-addressed store
    Excluded,      // the user's excludes
    FileName,      // Thumbs.db, ~$ lock files, dot-files, minified scripts, extensionless hex names
    FileType,      // .dll, .pdb, .tmp, …
}

impl Skip {
    // Its name in the Settings page's filesWhy reply
    pub fn key(self) -> &'static str {
        match self {
            Skip::Link => "link",
            Skip::DriveRoot => "driveRoot",
            Skip::FolderName => "folderName",
            Skip::BesideProject => "besideProject",
            Skip::UnityLibrary => "unityLibrary",
            Skip::VirtualEnv => "virtualEnv",
            Skip::DotFolder => "dotFolder",
            Skip::Hidden => "hidden",
            Skip::Install => "install",
            Skip::HashShard => "hashShard",
            Skip::Excluded => "excluded",
            Skip::FileName => "fileName",
            Skip::FileType => "fileType",
        }
    }
}

// A program's own folder, skipped by `skip` (lowercase name): Program Files, ProgramData, AppData or an installed
// program. Never indexed, on purpose: what's in them is the programs' state, not the user's files.
pub fn program_folder(skip: Skip, name: &str) -> bool {
    match skip {
        Skip::Install => true,
        Skip::DriveRoot => ["program files", "program files (x86)", "programdata"].contains(&name),
        Skip::FolderName => name == "appdata",
        _ => false,
    }
}

const DRIVE_ROOT: [&str; 7] = ["windows", "program files", "program files (x86)", "programdata", "perflogs", "recovery", "msocache"];

// Names common enough for a folder of the user's own (build, dist, out, env, Pods) are in BESIDE or HOLDING instead
const FOLDERS: [&str; 31] = [
    "appdata",
    "$recycle.bin",
    "system volume information",
    "$winreagent",
    "config.msi",
    "node_modules",
    ".git",
    ".svn",
    ".hg",
    ".venv",
    "__pycache__",
    ".mypy_cache",
    ".pytest_cache",
    ".tox",
    "site-packages",
    ".next",
    ".nuxt",
    ".gradle",
    ".idea",
    ".vs",
    ".vscode",
    "deriveddata",
    "cmakefiles",
    "hf_cache",
    ".cache",
    ".npm",
    ".nuget",
    ".cargo",
    ".rustup",
    ".conda",
    "steamapps",
];

const FOLDER_GLOBS: [&str; 3] = ["anaconda*", "miniconda*", ".*"];

// (folder names, sibling globs, all of them needed)
const BESIDE: [(&[&str], &[&str], bool); 8] = [
    (&["target"], &["cargo.toml"], false),
    (&["build", "dist", "out"], &["package.json", "cmakelists.txt", "*.sln", "cargo.toml", "pyproject.toml", "build.gradle", "makefile"], false),
    (&["pods"], &["podfile"], false),
    (&["bin", "obj"], &["*.csproj", "*.sln", "*.vbproj", "*.fsproj"], false),
    (&["packages"], &["*.sln", "packages.config"], false),
    (&["vendor"], &["composer.json", "go.mod"], false),
    (&["library", "temp", "logs", "obj", "usersettings"], &["assets", "projectsettings"], true),
    (&["binaries", "intermediate", "deriveddatacache", "saved"], &["*.uproject"], false),
];

// (folder names, any of these names inside it, the skip): their own listing is read only for these names
const HOLDING: [(&[&str], &[&str], Skip); 2] =
    [(&["library"], &["artifactdb", "artifacts", "packagecache", "sourceassetdb"], Skip::UnityLibrary), (&["venv", "env"], &["pyvenv.cfg"], Skip::VirtualEnv)];

const HASH_SHARDS: usize = 16;
const INSTALL_DLLS: usize = 3;

const FILE_NAMES: [&str; 3] = ["thumbs.db", "desktop.ini", ".ds_store"];
const FILE_GLOBS: [&str; 4] = ["~$*", ".*", "*.min.js", "*.min.css"];

const SKIP_EXT: [&str; 17] = ["dll", "pdb", "obj", "o", "lib", "a", "so", "pyc", "pyd", "class", "meta", "tmp", "lock", "map", "ilk", "crdownload", "part"];
// Found by name, path and date; their content is never read
pub const NAME_ONLY_EXT: [&str; 3] = ["exe", "msi", "log"];

// Lowercase ASCII-insensitive glob: * any run, ? one character. Both sides are lowercase already.
pub fn glob(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

// The part after the last dot, lowercase ("" for none, and for a name that only starts with a dot)
pub fn ext(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

// A cloud file provider's folder (OneDrive and the like): a reparse point, but a real folder, not a link
pub fn cloud_tag(tag: u32) -> bool {
    tag & 0xFFFF_0FFF == 0x9000_001A
}

// A link or other reparse point that isn't a cloud provider's (attributes, reparse tag): opening it follows it anywhere,
// a network share included
pub fn link(attrs: u32, tag: u32) -> bool {
    attrs & REPARSE != 0 && !cloud_tag(tag)
}

fn hex2(name: &str) -> bool {
    name.len() == 2 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

// A folder's own listing (lowercase names, is a folder): Install when the whole folder goes; else the hash-shard
// subfolders to leave out
pub fn contents(entries: &[(String, bool)]) -> Result<Vec<String>, Skip> {
    let exe = entries.iter().any(|(n, dir)| !dir && n.ends_with(".exe"));
    if exe && entries.iter().filter(|(n, dir)| !dir && n.ends_with(".dll")).count() >= INSTALL_DLLS {
        return Err(Skip::Install);
    }
    let shards: Vec<String> = entries.iter().filter(|(n, dir)| *dir && hex2(n)).map(|(n, _)| n.clone()).collect();
    Ok(if shards.len() >= HASH_SHARDS { shards } else { Vec::new() })
}

// A subfolder: name (lowercase), its attributes and reparse tag, whether its parent is a drive's root, the names beside
// it (lowercase), and its own names (lowercase), asked only for a name in HOLDING
pub fn folder(name: &str, attrs: u32, tag: u32, at_drive_root: bool, siblings: &[String], children: impl FnOnce() -> Vec<String>) -> Option<Skip> {
    if link(attrs, tag) {
        return Some(Skip::Link);
    }
    if at_drive_root && DRIVE_ROOT.contains(&name) {
        return Some(Skip::DriveRoot);
    }
    if FOLDERS.contains(&name) {
        return Some(Skip::FolderName);
    }
    for (names, need, all) in BESIDE {
        if names.contains(&name) {
            let has = |g: &&str| siblings.iter().any(|s| glob(g, s));
            if if all { need.iter().all(has) } else { need.iter().any(has) } {
                return Some(Skip::BesideProject);
            }
        }
    }
    if let Some((_, inside, skip)) = HOLDING.iter().find(|(names, _, _)| names.contains(&name)) {
        if children().iter().any(|c| inside.contains(&c.as_str())) {
            return Some(*skip);
        }
    }
    if FOLDER_GLOBS.iter().any(|g| glob(g, name)) {
        return Some(Skip::DotFolder);
    }
    if attrs & (HIDDEN | SYSTEM) != 0 {
        return Some(Skip::Hidden);
    }
    None
}

// A folder name skipped wherever it is, whatever is beside or in it (the watcher drops changes under one at once)
pub fn always_skipped(name: &str) -> bool {
    FOLDERS.contains(&name) || FOLDER_GLOBS.iter().any(|g| glob(g, name))
}

// A file: name (lowercase), attributes and reparse tag
pub fn file(name: &str, attrs: u32, tag: u32) -> Option<Skip> {
    if link(attrs, tag) {
        return Some(Skip::Link);
    }
    if attrs & (HIDDEN | SYSTEM) != 0 {
        return Some(Skip::Hidden);
    }
    if FILE_NAMES.contains(&name) || FILE_GLOBS.iter().any(|g| glob(g, name)) {
        return Some(Skip::FileName);
    }
    // An extensionless hash name: a blob or cache entry
    if name.len() >= 16 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(Skip::FileName);
    }
    if SKIP_EXT.contains(&ext(name).as_str()) {
        return Some(Skip::FileType);
    }
    None
}

// A file reading would download or recall: a cloud placeholder, an offline file
pub fn fetched(attrs: u32) -> bool {
    attrs & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

// Indexed by name, path and date only: a program, a log, or a file reading would download or recall
pub fn name_only(ext: &str, attrs: u32) -> bool {
    NAME_ONLY_EXT.contains(&ext) || fetched(attrs)
}

// The user's excludes: a full path (that folder or file and everything under it), else a name or glob for any folder
// or file ("Archive", "*.iso")
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Excludes {
    paths: Vec<String>,
    names: Vec<String>,
}

impl Excludes {
    pub fn new<'a>(list: impl IntoIterator<Item = &'a str>) -> Excludes {
        let mut x = Excludes::default();
        for e in list {
            let e = e.trim().replace('/', "\\").to_lowercase();
            let e = e.trim_end_matches('\\');
            if e.is_empty() {
                continue;
            }
            if e.contains(':') || e.starts_with("\\\\") {
                x.paths.push(e.to_string());
            } else if !e.contains('\\') {
                x.names.push(e.to_string());
            }
        }
        x
    }

    // path and name lowercase
    pub fn skips(&self, path: &str, name: &str) -> bool {
        self.names.iter().any(|g| glob(g, name)) || self.paths.iter().any(|p| path == p || path.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with('\\')))
    }
}

// --- What a file is ---

// Read for a snippet: plain text and code
const TEXT_EXT: [&str; 61] = [
    "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "xml", "yaml", "yml", "toml", "ini", "cfg", "conf", "html", "htm", "css", "scss", "js", "mjs",
    "cjs", "ts", "tsx", "jsx", "py", "rs", "cs", "c", "h", "cpp", "hpp", "cc", "java", "kt", "go", "rb", "php", "sh", "ps1", "psm1", "bat", "cmd", "sql",
    "lua", "ahk", "ah2", "r", "swift", "m", "tex", "rst", "srt", "vtt", "gd", "shader", "hlsl", "glsl", "uss", "uxml", "vue", "svelte",
];

pub fn text_like(ext: &str) -> bool {
    TEXT_EXT.contains(&ext)
}

// Prose: read far (text::PROSE_TEXT) and searched by meaning in chunks; the rest (code, data, spreadsheets, slides) is
// searched by its words
pub fn prose(ext: &str) -> bool {
    ["pdf", "doc", "docx", "docm", "odt", "rtf", "txt", "md", "markdown", "rst", "tex", "html", "htm", "eml", "epub"].contains(&ext)
}

// The kinds search filters by
#[cfg(test)]
pub const KINDS: [&str; 13] =
    ["document", "spreadsheet", "presentation", "text", "code", "image", "audio", "video", "archive", "program", "3d", "font", "other"];

pub fn kind(ext: &str) -> &'static str {
    let is = |list: &str| list.split(' ').any(|e| e == ext);
    if is("pdf doc docx odt rtf pages wpd epub eml") {
        "document"
    } else if is("xls xlsx xlsm ods csv tsv numbers") {
        "spreadsheet"
    } else if is("ppt pptx odp key") {
        "presentation"
    } else if is("txt md markdown rst tex srt vtt log") {
        "text"
    } else if text_like(ext) {
        "code"
    } else if is("jpg jpeg png gif webp heic bmp tif tiff svg psd ico tga exr hdr raw cr2 nef arw dng") {
        "image"
    } else if is("mp3 wav flac ogg m4a aac wma opus") {
        "audio"
    } else if is("mp4 mov mkv avi webm wmv m4v") {
        "video"
    } else if is("zip 7z rar gz tar tgz bz2 xz iso") {
        "archive"
    } else if is("exe msi lnk appx msix") {
        "program"
    } else if is("blend blend1 fbx gltf glb stl 3ds max ma mb unity prefab asset mat anim controller") {
        "3d"
    } else if is("ttf otf woff woff2") {
        "font"
    } else {
        "other"
    }
}

// What the embedding reads as the file's type
pub fn type_label(ext: &str) -> String {
    let label = match ext {
        "pdf" => "PDF document",
        "doc" | "docx" => "Word document",
        "xls" | "xlsx" | "xlsm" => "Excel spreadsheet",
        "ppt" | "pptx" => "PowerPoint presentation",
        "odt" => "document",
        "ods" => "spreadsheet",
        "odp" => "presentation",
        "rtf" => "rich text document",
        "eml" => "email",
        "epub" => "e-book",
        "txt" => "text file",
        "md" => "Markdown note",
        "csv" => "CSV table",
        "json" => "JSON data",
        "html" | "htm" => "web page",
        "jpg" | "jpeg" | "heic" => "photo",
        "png" | "gif" | "webp" | "bmp" => "image",
        "svg" => "vector image",
        "psd" => "Photoshop image",
        "mp4" | "mov" | "mkv" | "avi" => "video",
        "mp3" | "wav" | "flac" | "m4a" => "audio",
        "zip" => "zip archive",
        "7z" => "7z archive",
        "rar" => "rar archive",
        "exe" => "program",
        "msi" => "installer",
        "lnk" => "shortcut",
        "log" => "log file",
        "py" => "Python code",
        "rs" => "Rust code",
        "cs" => "C# code",
        "js" => "JavaScript code",
        "ts" => "TypeScript code",
        "cpp" => "C++ code",
        "c" => "C code",
        "h" => "C header",
        "ahk" => "AutoHotkey script",
        "ps1" => "PowerShell script",
        "bat" => "batch script",
        "blend" => "Blender scene",
        "fbx" | "obj" => "3D model",
        "unity" => "Unity scene",
        "prefab" => "Unity prefab",
        "ttf" | "otf" => "font",
        "" => "file",
        _ => return format!("{} file", ext.to_uppercase()),
    };
    label.to_string()
}

// The extension Windows goes by when it opens a file: after the last dot, lowercase, a leading dot too (a file named
// .exe runs). For the runs_when_opened gate; ext is for display, search and kind.
pub fn gate_ext(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase())
}

// A file the shell's "open" would run, not show: programs, shortcuts, installers and updates, scripts, and files that
// load code or an add-in, apply settings or connect to a place they name (.inf, .chm, Sandbox, troubleshooter, Remote
// Desktop, theme, web query, library and search files, Office add-ins). Macro-enabled documents aren't: opening them
// is ordinary use and Office guards their macros. A Find files result of this kind is shown in its folder instead of
// opened, so one Enter never starts it; Append, Save as a file and Rename files never write one (text::file_name).
pub fn runs_when_opened(ext: &str) -> bool {
    const RUNS: [&str; 67] = [
        "exe",
        "com",
        "scr",
        "pif",
        "msi",
        "msp",
        "mst",
        "msu",
        "msix",
        "msixbundle",
        "appx",
        "appxbundle",
        "appinstaller",
        "appref-ms",
        "application",
        "xbap",
        "jnlp",
        "gadget",
        "lnk",
        "url",
        "website",
        "scf",
        "settingcontent-ms",
        "library-ms",
        "searchconnector-ms",
        "search-ms",
        "rdp",
        "theme",
        "themepack",
        "deskthemepack",
        "iqy",
        "slk",
        "cpl",
        "msc",
        "psc1",
        "inf",
        "chm",
        "diagcab",
        "wsb",
        "xll",
        "xlam",
        "xla",
        "ppam",
        "ppa",
        "vsto",
        "hta",
        "sct",
        "wsc",
        "reg",
        "bat",
        "cmd",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "ws",
        "wsf",
        "wsh",
        "ahk",
        "ah2",
        "py",
        "pyw",
        "pyz",
        "pyzw",
        "jar",
    ];
    RUNS.contains(&ext) || kind(ext) == "program"
}

// Whether opening a file of this name would run it (runs_when_opened on its gate_ext)
pub fn name_runs(name: &str) -> bool {
    runs_when_opened(&gate_ext(name))
}

// A support file (licence, readme, thumbnail, backup, log, a texture or temp folder, …), which search ranks
// after the others. path lowercase.
pub fn support(path: &str) -> bool {
    let path = path.replace('/', "\\");
    let mut parts: Vec<&str> = path.split('\\').collect();
    let name = parts.pop().unwrap_or("");
    const STARTS: [&str; 9] = ["license", "licence", "ofl", "fontlog", "readme", "changelog", "thumbs.db", "desktop.ini", ".picasa.ini"];
    const EXTS: [&str; 11] = ["meta", "blend1", "bak", "tmp", "xmp", "asd", "peak", "idx", "ini", "log", "lnk"];
    const FOLDERS: [&str; 5] = ["textures", "thumbs", ".cache", "temp", "prefabthumbnails"];
    STARTS.iter().any(|s| name.starts_with(s))
        || EXTS.iter().any(|e| name.len() > e.len() && name.ends_with(e) && name.as_bytes()[name.len() - e.len() - 1] == b'.')
        || name.starts_with("~$")
        || path.contains(".thumb.")
        || path.contains("thumbnail")
        || parts.iter().skip(1).any(|p| FOLDERS.contains(p))
}

// A query that asks for support files itself ("the licence", "install log") keeps them where they rank
pub fn asks_for_support(words: &[String]) -> bool {
    const WORDS: [&str; 16] = [
        "license",
        "licence",
        "licenses",
        "readme",
        "changelog",
        "log",
        "logs",
        "thumbnail",
        "thumbnails",
        "texture",
        "textures",
        "backup",
        "bak",
        "ini",
        "shortcut",
        "temp",
    ];
    words.iter().any(|w| WORDS.contains(&w.as_str()))
}

// Pictures whose text is read (OCR): a screenshot, a photo of a page, a scan. Never svg, exr, hdr, psd, tga, ico or raw.
// A picture under OCR_SIZE bytes, in a folder of a game's art or a program's, or a support file is an asset, not the
// user's (most pictures on a PC are). The picture's pixels are checked when it's read (ocr::small).
const OCR_EXT: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "heic"];
pub const OCR_SIZE: i64 = 30 << 10;
const ART_FOLDERS: [&str; 5] = ["textures", "sprites", "icons", "materials", "ui"];

// path lowercase
pub fn ocr_candidate(path: &str, ext: &str, size: i64) -> bool {
    let path = path.replace('/', "\\");
    let folders = path.rsplit_once('\\').map_or("", |(f, _)| f);
    OCR_EXT.contains(&ext) && size >= OCR_SIZE && !folders.split('\\').any(|p| ART_FOLDERS.contains(&p)) && !support(&path)
}

// A game engine's project folder, by its own names (lowercase): Unity's (Assets and ProjectSettings), Unreal's
// (a .uproject) or Godot's (project.godot). Its pictures are the game's, never read.
pub fn engine_project(names: &[String]) -> bool {
    let has = |n: &str| names.iter().any(|x| x == n);
    (has("assets") && has("projectsettings")) || has("project.godot") || names.iter().any(|n| glob("*.uproject", n))
}

// A share (\\host\share, //host/share, any mix of slashes) or a device path (\\?\…, \\.\…, \??\…): never a root, as
// opening a share sends this PC's sign-in to its host (store::local_root adds mapped network drives)
pub fn share_or_device(path: &str) -> bool {
    let p = path.replace('/', "\\");
    p.starts_with("\\\\") || p.starts_with("\\??\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn pictures_whose_text_is_read() {
        let ok = |p: &str, size: i64| ocr_candidate(p, &ext(p), size);
        assert!(ok("c:\\users\\a\\pictures\\screenshots\\screenshot 2026-09-14.png", 200_000));
        assert!(ok("c:\\users\\a\\downloads\\scan.jpeg", 31 << 10) && ok("c:\\users\\a\\desktop\\receipt.heic", 1 << 20));
        assert!(!ok("c:\\users\\a\\downloads\\scan.jpeg", 29 << 10), "under 30 KB");
        for p in ["c:\\a\\logo.svg", "c:\\a\\sky.exr", "c:\\a\\art.psd", "c:\\a\\t.tga", "c:\\a\\app.ico", "c:\\a\\photo.cr2"] {
            assert!(!ok(p, 1 << 20), "{p}: never read");
        }
        for p in [
            "c:\\game\\assets\\textures\\wall.png",
            "c:\\pack\\icons\\home.png",
            "c:\\g\\sprites\\hero.png",
            "c:\\g\\ui\\button.png",
            "c:\\g\\materials\\rock.jpg",
        ] {
            assert!(!ok(p, 1 << 20), "{p}: a game's or a program's art");
        }
        assert!(!ok("c:\\docs\\thumbnail.png", 1 << 20), "a support file");
        assert!(ok("c:\\users\\a\\pictures\\ui design.png", 1 << 20), "a folder's name, not a word in a file's");
        assert!(
            engine_project(&names(&["assets", "library", "projectsettings"]))
                && engine_project(&names(&["shooter.uproject"]))
                && engine_project(&names(&["project.godot"]))
        );
        assert!(!engine_project(&names(&["assets", "docs"])), "Assets alone is anyone's");
    }

    #[test]
    fn shares_and_device_paths() {
        for p in ["\\\\nas\\share", "//nas/share", "\\/nas\\share", "\\\\?\\UNC\\nas\\share", "\\\\?\\C:\\x", "\\\\.\\pipe\\x", "\\??\\C:\\x"] {
            assert!(share_or_device(p), "{p}");
        }
        for p in ["C:\\Users\\a", "D:/Work", "C:\\", "\\Users\\a"] {
            assert!(!share_or_device(p), "{p}");
        }
    }

    #[test]
    fn globs() {
        assert!(glob("*.csproj", "game.csproj") && glob(".*", ".git") && glob("anaconda*", "anaconda3") && glob("~$*", "~$report.docx"));
        assert!(!glob("*.csproj", "game.csproj.user") && !glob(".*", "git") && !glob("a?c", "abbc"));
        assert!(glob("*.min.js", "app.min.js") && !glob("*.min.js", "admin.js"));
    }

    #[test]
    fn folders_by_name_place_and_attributes() {
        let none = |name: &str| folder(name, DIRECTORY, 0, false, &[], Vec::new);
        assert_eq!(none("appdata"), Some(Skip::FolderName));
        assert_eq!(none("node_modules"), Some(Skip::FolderName));
        assert_eq!(none(".obsidian"), Some(Skip::DotFolder));
        assert_eq!(none("anaconda3"), Some(Skip::DotFolder));
        assert_eq!(none("documents"), None);
        assert_eq!(none("build"), None, "only beside a project file");
        // System folders only at a drive's root
        assert_eq!(folder("windows", DIRECTORY, 0, true, &[], Vec::new), Some(Skip::DriveRoot));
        assert_eq!(none("windows"), None);
        assert_eq!(folder("photos", DIRECTORY | HIDDEN, 0, false, &[], Vec::new), Some(Skip::Hidden));
        // Links are never followed; a OneDrive folder (a cloud reparse tag) is a real folder
        assert_eq!(folder("old docs", DIRECTORY | REPARSE, 0xA000_0003, false, &[], Vec::new), Some(Skip::Link));
        assert_eq!(folder("old docs", DIRECTORY | REPARSE, 0xA000_000C, false, &[], Vec::new), Some(Skip::Link));
        assert_eq!(folder("work", DIRECTORY | REPARSE, 0x9000_301A, false, &[], Vec::new), None);
        assert!(cloud_tag(0x9000_001A) && cloud_tag(0x9000_F01A) && !cloud_tag(0x8000_0017));
    }

    #[test]
    fn build_folders_only_beside_their_project() {
        let beside = |name: &str, sib: &[&str]| folder(name, DIRECTORY, 0, false, &names(sib), Vec::new);
        assert_eq!(beside("target", &["cargo.toml", "src", "target"]), Some(Skip::BesideProject));
        assert_eq!(beside("target", &["target", "notes.txt"]), None, "a folder called target elsewhere is the user's");
        assert_eq!(beside("bin", &["game.csproj"]), Some(Skip::BesideProject));
        assert_eq!(beside("bin", &["readme.md"]), None);
        assert_eq!(beside("library", &["assets", "projectsettings"]), Some(Skip::BesideProject));
        assert_eq!(beside("temp", &["assets"]), None, "Unity's caches need both Assets and ProjectSettings");
        assert_eq!(beside("saved", &["shooter.uproject"]), Some(Skip::BesideProject));
        assert_eq!(beside("vendor", &["go.mod"]), Some(Skip::BesideProject));
        // build, dist and out: only beside a project file; elsewhere they're the user's ("Out" of a scanner, "Build" photos)
        for (dir, project) in [
            ("build", "package.json"),
            ("dist", "pyproject.toml"),
            ("out", "cmakelists.txt"),
            ("build", "app.sln"),
            ("dist", "cargo.toml"),
            ("out", "build.gradle"),
            ("build", "makefile"),
        ] {
            assert_eq!(beside(dir, &[project, dir]), Some(Skip::BesideProject), "{dir} beside {project}");
        }
        for dir in ["build", "dist", "out"] {
            assert_eq!(beside(dir, &[dir, "notes.txt", "photos"]), None, "{dir} alone is the user's");
            assert!(!always_skipped(dir), "{dir}: the watcher can't drop it by name");
        }
        assert_eq!(beside("pods", &["podfile", "pods"]), Some(Skip::BesideProject));
        assert_eq!(beside("pods", &["coffee.md"]), None, "a folder of coffee pods");
        assert!(always_skipped("node_modules") && always_skipped(".venv") && always_skipped(".anything") && !always_skipped("env"));
        // A Library holding Unity's caches, moved away from its project
        assert_eq!(folder("library", DIRECTORY, 0, false, &[], || names(&["artifacts", "packagecache"])), Some(Skip::UnityLibrary));
        assert_eq!(folder("library", DIRECTORY, 0, false, &[], || names(&["books.pdf"])), None);
        // venv and env: only a virtual environment (pyvenv.cfg inside); .venv always (a dot-folder)
        assert_eq!(folder("venv", DIRECTORY, 0, false, &[], || names(&["pyvenv.cfg", "lib", "scripts"])), Some(Skip::VirtualEnv));
        assert_eq!(folder("env", DIRECTORY, 0, false, &[], || names(&["pyvenv.cfg"])), Some(Skip::VirtualEnv));
        assert_eq!(folder("env", DIRECTORY, 0, false, &[], || names(&["prod.env.example", "staging"])), None);
        assert_eq!(folder(".venv", DIRECTORY, 0, false, &[], || unreachable!()), Some(Skip::FolderName));
        // Another folder's own names are never read
        assert_eq!(folder("build", DIRECTORY, 0, false, &[], || unreachable!()), None);
    }

    #[test]
    fn program_folders() {
        assert!(
            program_folder(Skip::DriveRoot, "program files") && program_folder(Skip::DriveRoot, "programdata") && program_folder(Skip::FolderName, "appdata")
        );
        assert!(program_folder(Skip::Install, "zoom"));
        assert!(
            !program_folder(Skip::DriveRoot, "windows") && !program_folder(Skip::FolderName, "node_modules") && !program_folder(Skip::BesideProject, "build")
        );
        assert_eq!((Skip::VirtualEnv.key(), Skip::BesideProject.key()), ("virtualEnv", "besideProject"));
    }

    #[test]
    fn a_folders_own_listing() {
        let entry = |n: &str, dir: bool| (n.to_string(), dir);
        let install = [entry("app.exe", false), entry("a.dll", false), entry("b.dll", false), entry("c.dll", false)];
        assert_eq!(contents(&install), Err(Skip::Install));
        assert_eq!(contents(&install[..3]), Ok(Vec::new()), "two dlls: not a program folder");
        let mut store: Vec<(String, bool)> = (0..20).map(|i| (format!("{i:02x}"), true)).collect();
        store.push(entry("info", true));
        let shards = contents(&store).unwrap();
        assert_eq!(shards.len(), 20);
        assert!(!shards.contains(&"info".to_string()));
        assert!(contents(&store[..10]).unwrap().is_empty(), "fewer than 16: ordinary folders");
    }

    #[test]
    fn files() {
        assert_eq!(file("thumbs.db", 0, 0), Some(Skip::FileName));
        assert_eq!(file("~$report.docx", 0, 0), Some(Skip::FileName));
        assert_eq!(file(".env", 0, 0), Some(Skip::FileName));
        assert_eq!(file("0123456789abcdef01", 0, 0), Some(Skip::FileName));
        assert_eq!(file("0123456789abcdef.txt", 0, 0), None, "a hex name with an extension is a document");
        assert_eq!(file("cafe", 0, 0), None);
        assert_eq!(file("lib.dll", 0, 0), Some(Skip::FileType));
        assert_eq!(file("notes.txt", HIDDEN, 0), Some(Skip::Hidden));
        assert_eq!(file("budget.xlsx", 0, 0), None);
        // A file link is never read (it'd be followed); a OneDrive file that's here is a reparse point too
        assert_eq!(file("notes.txt", REPARSE, 0xA000_000C), Some(Skip::Link));
        assert_eq!(file("notes.txt", REPARSE, 0x0000_7A11), Some(Skip::Link));
        assert_eq!(file("notes.txt", REPARSE, 0x9000_001A), None);
        assert!(name_only("exe", 0) && name_only("log", 0) && name_only("pdf", RECALL_ON_DATA_ACCESS) && !name_only("pdf", 0));
        assert_eq!((ext("Report.Final.PDF"), ext(".bashrc"), ext("Makefile")), ("pdf".into(), "".into(), "".into()));
    }

    #[test]
    fn user_excludes() {
        let x = Excludes::new(["D:\\Archive\\", "*.iso", "Old stuff", "c:/users/me/secret", "a\\b"]);
        assert!(x.skips("d:\\archive", "archive") && x.skips("d:\\archive\\2019\\a.pdf", "a.pdf"));
        assert!(!x.skips("d:\\archives\\a.pdf", "a.pdf"), "a path covers its own folder only");
        assert!(x.skips("c:\\users\\me\\secret\\x.txt", "x.txt"));
        assert!(x.skips("e:\\disk.iso", "disk.iso") && x.skips("c:\\users\\me\\old stuff", "old stuff"));
        assert!(!x.skips("c:\\users\\me\\a\\b", "b"), "a relative path is neither a name nor a full path");
    }

    #[test]
    fn kinds_and_labels() {
        assert_eq!(
            (kind("pdf"), kind("xlsx"), kind("pptx"), kind("md"), kind("rs"), kind("jpg"), kind("xyz")),
            ("document", "spreadsheet", "presentation", "text", "code", "image", "other")
        );
        assert!(KINDS
            .iter()
            .all(|k| *k == "other" || ["pdf", "xlsx", "pptx", "md", "rs", "jpg", "mp3", "mp4", "zip", "exe", "fbx", "ttf"].iter().any(|e| kind(e) == *k)));
        assert_eq!(
            (type_label("docx"), type_label("heic"), type_label("blend"), type_label("dwg"), type_label("")),
            ("Word document".into(), "photo".into(), "Blender scene".into(), "DWG file".into(), "file".into())
        );
    }

    #[test]
    fn programs_and_scripts_run() {
        for e in ["exe", "msi", "lnk", "url", "bat", "cmd", "ps1", "vbs", "js", "wsf", "ahk", "py", "jar", "appx"] {
            assert!(runs_when_opened(e), "{e}");
        }
        for e in [
            "msp",
            "msu",
            "appinstaller",
            "msixbundle",
            "appxbundle",
            "msix",
            "inf",
            "chm",
            "settingcontent-ms",
            "diagcab",
            "psc1",
            "xbap",
            "application",
            "gadget",
            "ws",
            "wsh",
            "vbe",
            "jse",
            "pif",
            "com",
            "scf",
            "jnlp",
            "wsb",
            "xll",
            "pyz",
            // what loads code or an add-in, applies settings or connects to a place it names
            "library-ms",
            "searchconnector-ms",
            "search-ms",
            "rdp",
            "theme",
            "themepack",
            "deskthemepack",
            "iqy",
            "slk",
            "sct",
            "wsc",
            "vsto",
            "xlam",
            "xla",
            "ppam",
            "ppa",
            "psm1",
            "mst",
        ] {
            assert!(runs_when_opened(e) && runs_when_opened(&ext(&format!("Setup.{}", e.to_uppercase()))), "{e}");
        }
        // Office guards a document's macros itself
        for e in ["pdf", "docx", "docm", "txt", "jpg", "mp4", "zip", "rs", "iso", ""] {
            assert!(!runs_when_opened(e), "{e}");
        }
        assert_eq!(
            (gate_ext(".exe"), gate_ext("a.B.LNK"), gate_ext("noext"), gate_ext(".gitignore")),
            ("exe".into(), "lnk".into(), String::new(), "gitignore".into())
        );
        assert!(name_runs(".Cmd") && !name_runs(".gitignore") && ext(".exe").is_empty(), "ext keeps a leading dot as none");
    }

    // One list with settings/agent.js RUNS_WHEN_OPENED (tests/fixtures/runs-when-opened.json): RUNS as written above, in
    // order, and text::file_name judging the fixture's names by it
    #[test]
    fn runs_when_opened_is_the_fixture() {
        let file: serde_json::Value = serde_json::from_str(include_str!("../../../tests/fixtures/runs-when-opened.json")).unwrap();
        let types: Vec<&str> = file["types"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        let src = include_str!("rules.rs");
        let at = src.find("const RUNS: [&str; ").unwrap();
        let runs: Vec<&str> = src[at..at + src[at..].find("];").unwrap()].split('"').skip(1).step_by(2).collect();
        assert_eq!(runs, types);
        assert!(types.iter().all(|t| runs_when_opened(t)));
        for c in file["names"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let refused = crate::core::engine::text::file_name(name, "") == Err("not a script or program");
            assert_eq!(refused, c["runs"].as_bool().unwrap(), "{name:?}");
        }
    }

    #[test]
    fn support_files() {
        for p in [
            "c:\\proj\\license.txt",
            "c:\\fonts\\ofl.txt",
            "c:\\a\\readme.md",
            "c:\\a\\scene.blend1",
            "c:\\a\\install.log",
            "c:\\a\\~$doc.docx",
            "c:\\a\\img.thumb.png",
            "c:\\game\\textures\\wood.png",
            "c:\\a\\thumbnails\\x.jpg",
            "c:\\a\\link.lnk",
        ] {
            assert!(support(p), "{p}");
        }
        for p in ["c:\\docs\\invoice.pdf", "c:\\docs\\official.pdf", "c:\\a\\catalog.txt", "c:\\temp.txt", "c:\\a\\login.txt"] {
            assert!(!support(p), "{p}");
        }
        assert!(asks_for_support(&names(&["install", "log"])) && !asks_for_support(&names(&["invoice"])));
    }
}
