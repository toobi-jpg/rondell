// A file the answer page hands over (a code block, a file or an image in an answer) is written only where the user
// picks in the Save dialog, which starts in Downloads and asks before replacing a file. Nothing is written without it.
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FOLDERID_Downloads, FileSaveDialog, IFileSaveDialog, IShellItem, SHGetKnownFolderItem, FOS_FORCEFILESYSTEM,
            FOS_NOREADONLYRETURN, FOS_OVERWRITEPROMPT, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
        },
    },
};

use crate::{
    core::{self, CoreMsg},
    qsguard,
};

// `data`: the file as base64; `name`: what the dialog proposes. One dialog at a time: a second Save while one is open
// does nothing. A failure goes to the HUD.
pub fn save(owner: HWND, name: &str, data: &str) {
    let Some(bytes) = qsguard::base64_decode(data) else { return };
    save_with(owner, name, move |path| write_marked(path, &bytes));
}

// The same for a file on disk (a page's .files): too big to go through the page
pub fn save_file(owner: HWND, name: &str, from: PathBuf) {
    save_with(owner, name, move |path| {
        std::fs::copy(&from, path)?;
        mark(path);
        Ok(())
    });
}

fn save_with(owner: HWND, name: &str, write: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let (owner, name) = (owner.0 as isize, qsguard::save_name(name));
    let started = core::spawn_job("save", move || {
        let path = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let path = dialog(HWND(owner as _), &name);
            if com {
                CoUninitialize();
            }
            path
        };
        OPEN.store(false, Ordering::Release);
        if let Some(path) = path {
            if let Err(e) = write(&path) {
                core::send(CoreMsg::Hud { text: format!("Couldn't save {}: {e}", path.display()), ms: 4000 });
            }
        }
    });
    if !started {
        OPEN.store(false, Ordering::Release);
    }
}

// Mark-of-the-Web (Internet zone) so SmartScreen and Office treat a model-made .bat or .docm as downloaded. Best
// effort: FAT32/exFAT have no streams, and the file is saved either way.
fn write_marked(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)?;
    mark(path);
    Ok(())
}

pub fn mark(path: &Path) {
    let mut zone = path.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    let _ = std::fs::write(zone, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

// None = cancelled
unsafe fn dialog(owner: HWND, name: &str) -> Option<PathBuf> {
    let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    d.SetOptions(d.GetOptions().ok()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_NOREADONLYRETURN).ok()?;
    if let Ok(downloads) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) {
        let _ = d.SetDefaultFolder(&downloads);
    }
    // Save as type: the file's own (a plain extension only, as it goes into a pattern), then all files
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).filter(|e| (1..=10).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()));
    let own = ext.map(|e| (HSTRING::from(format!("{} file (*.{e})", e.to_uppercase())), HSTRING::from(format!("*.{e}"))));
    let mut types: Vec<COMDLG_FILTERSPEC> = own.iter().map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
    types.push(COMDLG_FILTERSPEC { pszName: w!("All files (*.*)"), pszSpec: w!("*.*") });
    d.SetFileTypes(&types).ok()?;
    if let Some(e) = ext {
        d.SetDefaultExtension(&HSTRING::from(e)).ok()?;
    }
    d.SetFileName(&HSTRING::from(name)).ok()?;
    d.Show(Some(owner)).ok()?;
    let path = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let text = path.to_string().ok();
    CoTaskMemFree(Some(path.0 as _));
    text.map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    #[test]
    fn saved_file_gets_mark_of_the_web() {
        let path = std::env::temp_dir().join(format!("rondell-save-{}.bat", std::process::id()));
        super::write_marked(&path, b"echo hi").unwrap();
        let mut zone = path.clone().into_os_string();
        zone.push(":Zone.Identifier");
        let mark = std::fs::read_to_string(&zone);
        let _ = std::fs::remove_file(&path);
        assert!(mark.unwrap().contains("ZoneId=3"));
    }
}
