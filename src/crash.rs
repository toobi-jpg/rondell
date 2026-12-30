// The running marker (`paths::crash_marker`): a run leaves it until its clean exit (main.rs: after the event loop, or
// Windows ending the session). One found at the start means the last run ended badly, so an update is looked for at once.
// A crash itself leaves only the panic hook's line in rondell.log; nothing is sent (N103)
use crate::paths;

// At startup, once this is the one Rondell (and no update restarts it)
pub fn start() {
    let marker = paths::crash_marker();
    if marker.is_file() {
        crate::log("the last run ended without its clean exit");
        crate::update::check_apart();
    }
    if let Err(e) = std::fs::write(&marker, env!("CARGO_PKG_VERSION")) {
        crate::log(&format!("crash marker: {e}"));
    }
}

pub fn clean_exit() {
    let _ = std::fs::remove_file(paths::crash_marker());
}
