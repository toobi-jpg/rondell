// Writes vendor/lingua/<language>/: Lingua's language model crates with only what its low-accuracy mode reads
// (the 1- to 3-grams of ngrams.fst: it scores trigrams and falls back to a trigram's bigram and unigram; unique-ngrams.fst,
// mostcommon-ngrams.fst), about 0.6 MB a language instead of 5 MB. Cargo.toml patches the crates.io crates with
// these; Rondell builds its detector in low-accuracy mode only (core/route), which never reads the 4- and 5-grams.
// Each copy keeps its LICENSE and its lib.rs's copyright header, and says what was changed (Apache-2.0).
//
//   cargo run --release --manifest-path tools/lingua-models/Cargo.toml
//
// The originals are this tool's dependencies, so Cargo downloads them. LANGUAGES must match this Cargo.toml,
// Cargo.toml's lingua features and model pins, and core/route's LANGUAGES.
use std::{
    fs,
    path::{Path, PathBuf},
};

use fst::{IntoStreamer, Map, MapBuilder, Streamer};

const VERSION: &str = "1.3.0";
const LANGUAGES: [&str; 21] = [
    "english", "czech", "danish", "dutch", "estonian", "finnish", "french", "german", "icelandic", "italian", "latvian", "lithuanian", "bokmal",
    "nynorsk", "polish", "portuguese", "romanian", "russian", "spanish", "swedish", "ukrainian",
];

// Cargo's registry sources: the first index folder that has the crate
fn original(name: &str) -> PathBuf {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE")).join(".cargo"));
    let src = home.join("registry").join("src");
    for index in fs::read_dir(&src).expect("Cargo's registry").flatten() {
        let dir = index.path().join(format!("{name}-{VERSION}"));
        if dir.is_dir() {
            return dir;
        }
    }
    panic!("{name} {VERSION} isn't in {}: is it in this tool's Cargo.toml?", src.display());
}

// The keys of up to 3 characters of a model's ngrams.fst, with their probabilities
fn trigrams(from: &Path, to: &Path) -> (usize, usize) {
    let map = Map::new(fs::read(from).expect("ngrams.fst")).expect("an fst map");
    let mut out = MapBuilder::new(std::io::BufWriter::new(fs::File::create(to).expect("the trimmed fst"))).expect("a builder");
    let mut stream = map.into_stream();
    let (mut kept, mut all) = (0, 0);
    while let Some((k, v)) = stream.next() {
        all += 1;
        if std::str::from_utf8(k).expect("UTF-8 keys").chars().count() <= 3 {
            out.insert(k, v).expect("keys in order");
            kept += 1;
        }
    }
    out.finish().expect("the trimmed fst");
    (kept, all)
}

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("vendor").join("lingua");
    let mut total = 0;
    for lang in LANGUAGES {
        let name = format!("lingua-{lang}-language-model");
        let src = original(&name);
        let dir = out.join(lang);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("models")).unwrap();
        fs::create_dir_all(dir.join("src")).unwrap();
        let (kept, all) = trigrams(&src.join("models").join("ngrams.fst"), &dir.join("models").join("ngrams.fst"));
        for f in ["unique-ngrams.fst", "mostcommon-ngrams.fst"] {
            fs::copy(src.join("models").join(f), dir.join("models").join(f)).unwrap();
        }
        fs::copy(src.join("LICENSE"), dir.join("LICENSE")).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            format!(
                "# Written by tools/lingua-models: Lingua's {lang} model with only what its low-accuracy mode reads\n[package]\nname = \"{name}\"\nversion = \"{VERSION}\"\nauthors = [\"Peter M. Stahl <pemistahl@gmail.com>\"]\nedition = \"2021\"\nlicense = \"Apache-2.0\"\nrepository = \"https://github.com/pemistahl/lingua-rs\"\npublish = false\n\n[dependencies]\ninclude_dir = \"0.7.4\"\n"
            ),
        )
        .unwrap();
        // The original's copyright and licence header, as it is
        let lib = fs::read_to_string(src.join("src").join("lib.rs")).unwrap();
        let header = lib.find("*/").map(|end| &lib[..end + 2]).filter(|h| h.trim_start().starts_with("/*")).expect("lib.rs's licence header");
        let upper = lang.to_uppercase();
        fs::write(
            dir.join("src").join("lib.rs"),
            format!(
                "{header}\n\n// Changed by Rondell's tools/lingua-models: models/ngrams.fst keeps only its 1- to 3-grams (what low-accuracy mode\n// reads), and there's no test data.\nuse include_dir::{{include_dir, Dir}};\n\npub const {upper}_MODELS_DIRECTORY: Dir = include_dir!(\"$CARGO_MANIFEST_DIR/models\");\npub const {upper}_TESTDATA_DIRECTORY: Dir = Dir::new(\"\", &[]);\n"
            ),
        )
        .unwrap();
        let bytes: u64 = fs::read_dir(dir.join("models")).unwrap().flatten().map(|e| e.metadata().unwrap().len()).sum();
        total += bytes;
        println!("{lang}: {kept} of {all} n-grams, {bytes} bytes");
    }
    println!("{} languages, {total} bytes in {}", LANGUAGES.len(), out.display());
}
