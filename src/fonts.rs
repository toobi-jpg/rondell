// The chat panel's answer font (panel.font, docs/answer-panel.md N94): the families the answer page bundles
// and the ones installed (DirectWrite's system collection, per-user fonts too), listed once a session on a worker
// (Core::started). Only a name from these reaches the page, never CSS. The log gets counts, never names.
use std::sync::OnceLock;

use slint::fontique_011::fontique;
use windows::{
    core::{w, BOOL},
    Win32::Graphics::DirectWrite::{DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, DWRITE_FACTORY_TYPE_SHARED},
};

use crate::pure;

// The answer page's own (QuickSearch/lib/fonts)
pub const BUNDLED: [&str; 2] = ["Geist", "Source Serif 4"];
pub const DEFAULT: &str = "Geist";

static LIST: OnceLock<Vec<String>> = OnceLock::new();

// The installed families, sorted (case-insensitively) and deduped; the first call enumerates (2 ms for 224 families,
// a cold font cache longer: a worker's job)
pub fn list() -> &'static [String] {
    LIST.get_or_init(|| {
        let started = std::time::Instant::now();
        let names = enumerate();
        crate::log(&format!("fonts: {} families in {} ms", names.len(), started.elapsed().as_millis()));
        names
    })
}

// panel.font as the page may get it: a bundled or installed family's name, else the default. Never waits for the list
// (the UI thread calls it): until the worker has it, only a bundled name passes; the next answer's set_file checks again
pub fn valid(name: &str) -> String {
    let installed = || LIST.get().is_some_and(|l| l.iter().any(|f| f == name));
    let ok = pure::font_name_ok(name) && (BUNDLED.contains(&name) || installed());
    if ok { name } else { DEFAULT }.to_string()
}

// The native windows' Han fallback (Slint's text goes through fontique). DirectWrite gives it one family, on most PCs a
// Japanese one (Yu Gothic) without the Simplified forms (预, 报), so Chinese ones follow it: Simplified, then Traditional
pub fn han_fallback(fonts: &mut fontique::Collection) {
    let han = fontique::FallbackKey::new(fontique::Script::from_bytes(*b"Hani"), None);
    let mut families: Vec<_> = fonts.fallback_families(han).collect();
    for name in ["Microsoft YaHei UI", "Microsoft JhengHei UI"] {
        if let Some(id) = fonts.family_id(name).filter(|id| !families.contains(id)) {
            families.push(id);
        }
    }
    fonts.set_fallbacks(han, families.into_iter());
}

// Each family's English name, else its first
fn enumerate() -> Vec<String> {
    let mut names: Vec<String> = unsafe {
        let Ok(factory) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else { return Vec::new() };
        let mut collection: Option<IDWriteFontCollection> = None;
        if factory.GetSystemFontCollection(&mut collection, false).is_err() {
            return Vec::new();
        }
        let Some(collection) = collection else { return Vec::new() };
        (0..collection.GetFontFamilyCount())
            .filter_map(|i| {
                let strings = collection.GetFontFamily(i).ok()?.GetFamilyNames().ok()?;
                let (mut index, mut exists) = (0u32, BOOL::default());
                strings.FindLocaleName(w!("en-us"), &mut index, &mut exists).ok()?;
                let index = if exists.as_bool() { index } else { 0 };
                let mut buf = vec![0u16; strings.GetStringLength(index).ok()? as usize + 1];
                strings.GetString(index, &mut buf).ok()?;
                Some(String::from_utf16_lossy(&buf[..buf.len() - 1]))
            })
            .filter(|n| pure::font_name_ok(n))
            .collect()
    };
    names.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_families_are_listed() {
        let names = enumerate();
        assert!(names.iter().any(|n| n == "Segoe UI"), "{} families", names.len());
        assert!(names.windows(2).all(|w| w[0].to_lowercase() <= w[1].to_lowercase() && w[0] != w[1]), "sorted, no twins");
    }

    // Simplified (预, 报), Traditional (會) and Japanese (今) Han characters all have a font in the fallback
    #[test]
    fn han_text_has_a_font() {
        let mut fonts = fontique::Collection::new(fontique::CollectionOptions { shared: false, system_fonts: true });
        let mut cache = fontique::SourceCache::default();
        han_fallback(&mut fonts);
        let han = fontique::FallbackKey::new(fontique::Script::from_bytes(*b"Hani"), None);
        let families: Vec<_> = fonts.fallback_families(han).collect();
        let mut query = fonts.query(&mut cache);
        query.set_families(families.into_iter().map(fontique::QueryFamily::from));
        let mut charmaps = Vec::new();
        query.matches_with(|f| {
            charmaps.push(f.clone());
            fontique::QueryStatus::Continue
        });
        for c in ['预', '报', '會', '今'] {
            assert!(charmaps.iter().any(|f| f.charmap().and_then(|m| m.map(c)).is_some()), "{c}");
        }
    }

    #[test]
    fn only_a_bundled_or_installed_name_is_kept() {
        list();
        assert_eq!(valid("Segoe UI"), "Segoe UI");
        assert_eq!(valid("Source Serif 4"), "Source Serif 4");
        assert_eq!(valid("Geist"), "Geist");
        for bad in ["No Such Font 9f3", "", "segoe ui", "Segoe UI\"", "x\"><script>", "Foo; } body { background: url(http://e) }", "__QS_DATA__", "Segoe UI\n"]
        {
            assert_eq!(valid(bad), DEFAULT, "{bad:?}");
        }
    }
}
