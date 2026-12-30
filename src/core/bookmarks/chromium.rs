// Chromium browsers (Chrome, Edge, Brave, Vivaldi, Opera): the profiles in a `User Data` folder and a profile's
// `Bookmarks` JSON.
use std::path::Path;

use serde_json::Value;

use super::{bookmarklet, Error, Item, Profile, Root, Tree};

pub(super) const FILE: &str = "Bookmarks";

// A User Data folder's profiles that hold bookmarks, in the browser's own list order (Local State's profiles_order, then
// the rest: Default, Profile 1, Profile 2 …), named from Local State. `single`: Opera's folder is itself its one profile.
pub(super) fn profiles(dir: &Path, single: bool) -> Vec<Profile> {
    if single {
        let found = dir.join(FILE).is_file();
        return found.then(|| Profile { profile: String::new(), dir: dir.to_path_buf(), label: String::new(), last_used: true }).into_iter().collect();
    }
    let state: Value = std::fs::read(dir.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let p = &state["profile"];
    let mut dirs: Vec<String> = Vec::new();
    for d in p["profiles_order"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if !dirs.iter().any(|x| x == d) {
            dirs.push(d.to_string());
        }
    }
    let mut rest: Vec<String> = p["info_cache"].as_object().into_iter().flatten().map(|(k, _)| k.clone()).filter(|k| !dirs.contains(k)).collect();
    if dirs.is_empty() && rest.is_empty() {
        // No Local State to go by: the folders themselves
        rest = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
    }
    rest.sort_by_key(|d| order(d));
    dirs.extend(rest);
    // Without last_used Chromium opens Default
    let last = p["last_used"].as_str().unwrap_or("Default");
    dirs.into_iter()
        .filter(|d| dir.join(d).join(FILE).is_file())
        .map(|d| {
            let label = p["info_cache"][&d]["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&d).to_string();
            Profile { last_used: d == last, dir: dir.join(&d), label, profile: d }
        })
        .collect()
}

// Default first, then "Profile N" by number, then the rest by name
fn order(d: &str) -> (u8, u64, String) {
    if d == "Default" {
        return (0, 0, String::new());
    }
    match d.strip_prefix("Profile ").and_then(|n| n.parse().ok()) {
        Some(n) => (1, n, String::new()),
        None => (2, 0, d.to_lowercase()),
    }
}

pub(super) fn read(dir: &Path) -> Result<Tree, Error> {
    let p = crate::perf::span("bookmarks.chromium.read");
    let bytes = std::fs::read(dir.join(FILE)).map_err(|e| Error::Read(e.to_string()))?;
    drop(p);
    let _p = crate::perf::span("bookmarks.chromium.parse");
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| Error::Read(e.to_string()))?;
    let roots = &v["roots"];
    if !roots.is_object() {
        return Err(Error::Read("no bookmark roots".into()));
    }
    let keys = [(Root::Bar, "bookmark_bar"), (Root::Other, "other"), (Root::Mobile, "synced")];
    Ok(Tree { roots: keys.into_iter().filter(|(_, k)| roots[k].is_object()).map(|(r, k)| (r, items(&roots[k]))).collect() })
}

fn items(folder: &Value) -> Vec<Item> {
    folder["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let title = c["name"].as_str().unwrap_or_default();
            match c["type"].as_str()? {
                "url" => {
                    let url = c["url"].as_str()?;
                    (!bookmarklet(url)).then(|| Item::Page { title: if title.is_empty() { url } else { title }.to_string(), url: url.to_string() })
                }
                "folder" => Some(Item::Folder { title: title.to_string(), items: items(c) }),
                _ => None,
            }
        })
        .collect()
}
