// The names the two builds go by: Rondell (feature "full") and RustyRing, the light build without WebView2. Everything
// that names a file, a registry key, a shortcut, a link, a window or a mutex takes it from here, so the two never touch each
// other's. build.rs reads this file too (the exe's version resource), so it uses std alone.
macro_rules! names {
    ($name:literal, $id:literal) => {
        // As people read it, and its folder in %APPDATA% and %LOCALAPPDATA% (paths.rs)
        pub const NAME: &str = $name;
        // Its RustyFiles add-on's id: its folder's name and, with .exe, its program's (rustyfiles.rs)
        pub const ID: &str = $id;
        pub const EXE: &str = concat!($id, ".exe");
        pub const SETTINGS_FILE: &str = concat!($name, ".settings.json");
        pub const CLIPBOARD_FILE: &str = concat!($name, ".clipboard.dat");
        pub const CLIPBOARD_DEV_FILE: &str = concat!($name, ".clipboard.dev.dat");
        pub const LOG_FILE: &str = concat!($id, ".log");
        // The installer's folder in %LOCALAPPDATA% (N133); the light build has no installer
        pub const INSTALL_DIR: &str = concat!($name, "App");
        // Start with Windows' shortcut (core/tray.rs)
        pub const STARTUP_LINK: &str = concat!($name, ".lnk");
        // The link (pure::ring_link), its key in HKCU and what Windows calls it (update.rs)
        pub const LINK_SCHEME: &str = concat!($id, "://");
        pub const LINK_KEY: &str = concat!(r"Software\Classes\", $id);
        pub const LINK_TYPE: &str = concat!("URL:", $name);
        // One copy runs at a time, and a second launch finds the first by its window (main.rs)
        pub const MUTEX: &str = concat!($name, ".SingleInstance");
        pub const HOST_CLASS: &str = concat!($name, ".Host");
        pub const BACKDROP_CLASS: &str = concat!($name, ".Backdrop");
        pub const PICKER_CLASS: &str = concat!($name, ".Picker");
        pub const SHELL_MENU_CLASS: &str = concat!($name, ".ShellMenu");
        // Files in %TEMP%, which each build sweeps by these
        pub const PASTE_PREFIX: &str = concat!($name, " paste ");
        pub const MADE_PREFIX: &str = concat!($name, ".made-");
        pub const SHOT_PREFIX: &str = concat!($name, ".screenshot-");
        pub const SCRATCH_PREFIX: &str = concat!($id, "-");
    };
}

// NAME for a concat!, which takes only literals
#[cfg(feature = "full")]
macro_rules! app_name {
    () => {
        "Rondell"
    };
}
#[cfg(not(feature = "full"))]
macro_rules! app_name {
    () => {
        "RustyRing"
    };
}
pub(crate) use app_name;

#[cfg(feature = "full")]
names!("Rondell", "rondell");
#[cfg(not(feature = "full"))]
names!("RustyRing", "rustyring");

// Where a test build keeps the user files, in the repository (paths::user_files): "" is the repository itself
#[cfg(feature = "full")]
pub const DEV_DIR: &str = "";
#[cfg(not(feature = "full"))]
pub const DEV_DIR: &str = NAME;

#[cfg(test)]
mod tests {
    use super::*;

    // Installed copies have their files, link, shortcut and mutex by these names: a change loses them
    #[cfg(feature = "full")]
    #[test]
    fn rondells_names_stay() {
        assert_eq!((NAME, ID, EXE, INSTALL_DIR), ("Rondell", "rondell", "rondell.exe", "RondellApp"));
        assert_eq!((SETTINGS_FILE, LOG_FILE), ("Rondell.settings.json", "rondell.log"));
        assert_eq!((CLIPBOARD_FILE, CLIPBOARD_DEV_FILE), ("Rondell.clipboard.dat", "Rondell.clipboard.dev.dat"));
        assert_eq!((STARTUP_LINK, LINK_SCHEME, LINK_KEY, LINK_TYPE), ("Rondell.lnk", "rondell://", r"Software\Classes\rondell", "URL:Rondell"));
        assert_eq!((MUTEX, HOST_CLASS, BACKDROP_CLASS), ("Rondell.SingleInstance", "Rondell.Host", "Rondell.Backdrop"));
        assert_eq!((PICKER_CLASS, SHELL_MENU_CLASS), ("Rondell.Picker", "Rondell.ShellMenu"));
        assert_eq!((PASTE_PREFIX, MADE_PREFIX, SHOT_PREFIX, SCRATCH_PREFIX), ("Rondell paste ", "Rondell.made-", "Rondell.screenshot-", "rondell-"));
    }

    // No name of the light build is one of Rondell's, on a file system and a registry that don't tell letter case
    #[cfg(not(feature = "full"))]
    #[test]
    fn no_name_is_rondells() {
        let all = [
            NAME,
            ID,
            EXE,
            SETTINGS_FILE,
            CLIPBOARD_FILE,
            CLIPBOARD_DEV_FILE,
            LOG_FILE,
            INSTALL_DIR,
            STARTUP_LINK,
            LINK_SCHEME,
            LINK_KEY,
            LINK_TYPE,
            MUTEX,
            HOST_CLASS,
            BACKDROP_CLASS,
            PICKER_CLASS,
            SHELL_MENU_CLASS,
            PASTE_PREFIX,
            MADE_PREFIX,
            SHOT_PREFIX,
            SCRATCH_PREFIX,
            DEV_DIR,
        ];
        for name in all {
            assert!(name.to_lowercase().contains("rustyring") && !name.to_lowercase().contains("rondell"), "{name}");
        }
    }
}
