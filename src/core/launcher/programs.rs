use serde_json::{json, Value};

use super::installed;
use crate::{core, pure};

// Settings' app pickers (Window's App, Run's program, the apps lists; a worker, op programs): the apps with a window open
// now and the installed ones, by name, each with what picking it saves in Run (`run`) and Window (`window`), null where
// that step couldn't start it (pure::open_app_values, pure::installed_app_values; a path as launch::start_name shortens
// it), an open one's exe name (`exe`, lowercase: what an apps list saves, so kept when neither step could start it), icon
// (a PNG data URL, null when it has none) and window title. `pending`: the installed apps are still being listed (the
// page asks again)
pub fn programs() -> Value {
    let (entries, pending) = installed();
    let mut apps: Vec<(String, String, Option<String>)> = entries
        .iter()
        .map(|e| {
            let (run, window) = pure::installed_app_values(&e.id, &e.target.0, &e.target.1);
            (e.name.clone(), run, window)
        })
        .collect();
    apps.sort_by_cached_key(|(name, run, _)| (name.to_lowercase(), run.clone()));
    let items: Vec<&str> = apps.iter().filter(|a| a.2.is_none()).map(|a| a.1.as_str()).collect();
    let short = |v: Option<&str>| v.map(core::engine::launch::start_name);
    let windows = crate::win::top_windows();
    // A Store app's window belongs to ApplicationFrameHost, which no step can start or tell apart
    let mut open: Vec<(String, Value)> = pure::app_list(windows.iter().cloned())
        .into_iter()
        .filter(|(exe, _)| exe != "applicationframehost.exe")
        .filter_map(|(exe, title)| {
            let path = &windows.iter().find(|(p, _)| pure::exe_name(p).as_deref() == Some(exe.as_str()))?.0;
            let (run, window) = pure::open_app_values(path, &items);
            let name =
                apps.iter().find(|a| a.2.as_deref().is_some_and(|w| w.eq_ignore_ascii_case(path)) || run.as_deref() == Some(a.1.as_str())).map(|a| a.0.clone());
            let name = name.or_else(|| core::media::description(path)).unwrap_or_else(|| pure::player_name(&exe));
            let icon = core::media::exe_icon_url(path);
            Some((
                name.to_lowercase(),
                json!({"name": name, "title": title, "exe": exe, "run": short(run.as_deref()), "window": short(window.as_deref()), "icon": icon}),
            ))
        })
        .collect();
    open.sort_by(|a, b| a.0.cmp(&b.0));
    let installed: Vec<Value> =
        apps.iter().map(|(name, run, window)| json!({"name": name, "run": short(Some(run)), "window": short(window.as_deref())})).collect();
    json!({"op": "programs", "open": open.into_iter().map(|o| o.1).collect::<Vec<_>>(), "installed": installed, "pending": pending})
}
