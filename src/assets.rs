// The pages' own files, built into the exe (build.rs): settings/ as "settings/<name>", QuickSearch/template.html
// and lib/ as "quicksearch/…". Settings, the note window and the answer panel are served from here (panel.rs), never
// from the exe's folder, so an edit to one needs a rebuild.
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

// The root's files, built in too (build.rs root_files): DEFAULTS_JSON (store.rs), MODELS_JSON (core/builtin),
// NOTICES_TXT, SERVICES_JSON (services.rs; "{}" without services.json). No copy beside the exe is read.
include!(concat!(env!("OUT_DIR"), "/root_files.rs"));

// The answer page's template: the panel renders pages through it, and pages written to disk are filled from it
pub const TEMPLATE: &str = "quicksearch/template.html";

pub fn get(path: &str) -> Option<&'static [u8]> {
    FILES.binary_search_by(|(p, _)| (*p).cmp(path)).ok().map(|i| FILES[i].1)
}

pub fn text(path: &str) -> Option<&'static str> {
    get(path).and_then(|b| std::str::from_utf8(b).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "full")]
    #[test]
    fn the_table_is_sorted_and_holds_only_page_files() {
        assert!(FILES.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(get("settings/index.html").is_some() && get("quicksearch/lib/fonts/geist-latin-wght-normal.woff2").is_some());
        assert!(text(TEMPLATE).is_some_and(|t| t.contains("__QS_DATA__")));
        // the mock host is a plain browser's: the app's page never loads it (base.js)
        assert_eq!(get("settings/mock.js"), None);
        for out in
            ["settings/icons-LICENSE.txt", "quicksearch/lib/README.md", "quicksearch/lib/licenses/katex.LICENSE", "settings/index.htm", "Settings/index.html"]
        {
            assert_eq!(get(out), None, "{out}");
        }
        assert!(FILES.iter().all(|(p, _)| [".html", ".js", ".css", ".woff2", ".jpg"].iter().any(|e| p.ends_with(e))));
    }

    // The root's files as they are in the repository; of services.json only the keys the app reads
    #[test]
    fn the_root_files_are_built_in() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for (built, file) in
            [(DEFAULTS_JSON, "Rondell.defaults.json"), (MODELS_JSON, "assets/Rondell.models.json"), (NOTICES_TXT, "assets/Rondell.notices.txt")]
        {
            assert_eq!(built, std::fs::read_to_string(root.join(file)).unwrap(), "{file}");
        }
        assert!(serde_json::from_str::<serde_json::Value>(DEFAULTS_JSON).unwrap().is_object());
        let example: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("services.example.json")).unwrap()).unwrap();
        let services: serde_json::Value = serde_json::from_str(SERVICES_JSON).unwrap();
        assert!(services.as_object().unwrap().keys().all(|k| example.get(k).is_some()));
    }
}
