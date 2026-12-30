// What the selected text is, worked out on this PC with no key (a ring rule's "the selection is …", docs/manual.md Rules): the
// regex rules first (precise where they fire), then the embedding model's nearest centroid
// over the shipped examples (train.jsonl), and for ordinary text against another language, lingua over the user's
// languages. A ring waits for the embedding only while the embedding model is loaded (EMBED_WAIT); when it isn't, the
// rules and lingua answer at once and the model starts for the next press (docs/architecture.md). yesno.rs: the
// small built-in model's yes/no for conversation routing.
pub mod yesno;

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use lingua::{Language, LanguageDetector, LanguageDetectorBuilder};
use pcre2::bytes::{Regex, RegexBuilder};
use serde_json::{json, Value};
use windows::{core::PWSTR, Win32::Globalization::GetUserPreferredUILanguages, Win32::Globalization::MUI_LANGUAGE_NAME};

use super::{builtin, pattern, spawn_job};
use crate::{paths, pure};

// The kinds a rule can ask for (settings/base.js KINDS names them)
pub const KINDS: [&str; 9] = ["url", "code", "email", "address", "phone", "math", "date", "foreign", "prose"];

// The languages lingua tells apart: Cargo.toml's lingua features and tools/lingua-models list the same; settings/base.js
// LANGUAGES names them. Low-accuracy mode only (the vendored models have no other n-grams).
const LANGUAGES: [Language; 21] = [
    Language::English,
    Language::Czech,
    Language::Danish,
    Language::Dutch,
    Language::Estonian,
    Language::Finnish,
    Language::French,
    Language::German,
    Language::Icelandic,
    Language::Italian,
    Language::Latvian,
    Language::Lithuanian,
    Language::Bokmal,
    Language::Nynorsk,
    Language::Polish,
    Language::Portuguese,
    Language::Romanian,
    Language::Russian,
    Language::Spanish,
    Language::Swedish,
    Language::Ukrainian,
];

// The examples the embedding model's centroids come from: 10 a kind, in several languages
const TRAIN: &str = include_str!("train.jsonl");
// How long a ring waits for the embedding of its selection (a loaded model answers in ~10 ms on a CPU)
const EMBED_WAIT: Duration = Duration::from_millis(300);
// The examples' embeddings, the model's load included
const WARM_LIMIT: Duration = Duration::from_secs(120);
// What lingua reads of a long selection
const LANG_CHARS: usize = 2000;
// What the rules read of a long selection, so a page's select-all can't stall the copy worker: its start for code and
// math, its end for a sentence's end mark. No link, email, date or phone number is longer. A regex rule reads its start.
pub const RULE_CHARS: usize = 4000;

// --- The rules ---

struct Rules {
    url: Regex,
    host: Regex,
    email: Regex,
    iso_date: Regex,
    day_date: Regex,
    phone: Regex,
    code: Regex,
    sentence_end: Regex,
    math_sign: Regex,
    math_digit: Regex,
}

const MONTHS: &str = "jan feb mar apr may jun jul aug sep oct nov dec january february march april june july august september october november december";
const DAYS: &str = "monday tuesday wednesday thursday friday saturday sunday today tomorrow yesterday";
// Words a math expression may hold besides one-letter names
const FUNCS: &str = "sin cos tan log ln lim sqrt dx dy of from to";
// A bare host ("bbc.co.uk") is a link only with one of these endings, none of them a common file extension; with a path
// ("bit.ly/x") any ending will do. So "report.pdf", "settings.js" and "John.Smith" aren't links.
const TLDS: &str = "com net org edu gov info biz io co app dev at au be br ca ch cn cz de dk ee es eu fi fr ie in is it jp lt lu lv mx nl no nu nz pl \
                    pt ro ru se ua uk us ly gle gl me tv online site";

fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| {
        // \w, \d and \s are Unicode (UCP); a `whole` pattern is anchored at both ends. A line start's spaces stop at its
        // line end ([^\S\n] finds what \s* did): \s* ran on from each of 100k blank lines through all the others.
        let re = |p: &str, caseless: bool, whole: bool| {
            let p = if whole { format!(r"\A(?:{p})\z") } else { p.to_string() };
            let p = format!("{}{p}", pattern::TIGHT);
            RegexBuilder::new().utf(true).ucp(true).caseless(caseless).multi_line(!whole).build(&p).expect("a routing rule")
        };
        Rules {
            url: re(r"(https?://|ftp://|www\.)\S+", true, true),
            host: re(r"([a-z0-9-]+\.)+[a-z]{2,}(/\S*)?", true, true),
            email: re(r#"("?[^"<>@\n]*"?\s*<)?[\w.+-]+@[\w-]+(\.[\w-]+)+>?"#, false, true),
            iso_date: re(r"\d{4}-\d{2}-\d{2}([ T]\d{1,2}[:.]\d{2})?", false, true),
            day_date: re(r"\d{1,2}[/.]\d{1,2}[/.]\d{2,4}( \d{1,2}[:.]\d{2})?", false, true),
            phone: re(r"((tel|telephone|telefon|mobile|mobil|phone|mob|fax)\.?:?\s*)?\+?[\d\s()\-]+", true, true),
            code: re(
                concat!(
                    r"[{};]\s*$|=>|==|!=|&&|\|\||</?[a-z][^>]{0,200}>|^[^\S\n]*=[\p{Lu}.]+\(|",
                    r"^[^\S\n]*(def|class|import|from|for|while|if|return|const|let|var|function|public|private|fn)\b|",
                    r"^[^\S\n]*(git|npm|pip|docker|ls|cd|cat|curl|ssh|cargo|python)\s|^[^\S\n]*(Get|Set|New|Remove)-[A-Z]\w+|",
                    r"^[^\S\n]*(SELECT|UPDATE|INSERT|DELETE|CREATE)\s"
                ),
                false,
                false,
            ),
            sentence_end: re(r"[.!?]\s*\z", false, false),
            math_sign: re(r"[=+\-*/^×÷±√∫²³≈%]", false, false),
            math_digit: re(r"[\d√∫]", false, false),
        }
    })
}

fn is(re: &Regex, t: &str) -> bool {
    re.is_match(t.as_bytes()).unwrap_or(false)
}

// One word of base64 (or base64url), a hash or a token: 16+ characters, a letter, and a digit or + / = so a long word
// stays text (a number stays a number); `=` only as its padding, which then fills a 4-character block
fn base64_like(t: &str) -> bool {
    let core = t.trim_end_matches('=');
    let pad = t.len() - core.len();
    t.len() >= 16
        && core.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/-_".contains(&b))
        && core.bytes().any(|b| b.is_ascii_alphabetic())
        && t.bytes().any(|b| b.is_ascii_digit() || b"+/=".contains(&b))
        && (pad == 0 || pad <= 2 && t.len().is_multiple_of(4))
}

// The kind the rules are sure of, or None
pub fn rule_kind(text: &str) -> Option<&'static str> {
    let r = rules();
    let t = text.trim();
    let head = pure::cut_chars(t, RULE_CHARS);
    let tail = &t[t.char_indices().rev().nth(RULE_CHARS - 1).map_or(0, |(i, _)| i)..];
    let whole = head.len() == t.len();
    let listed = |list: &str, w: &str| list.split_whitespace().any(|x| x == w);
    let tld = t.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if whole && (is(&r.url, t) || (is(&r.host, t) && (t.contains('/') || listed(TLDS, &tld)))) {
        return Some("url");
    }
    if whole && is(&r.email, t) {
        return Some("email");
    }
    if whole && (is(&r.iso_date, t) || is(&r.day_date, t)) {
        return Some("date");
    }
    let lower = t.to_lowercase();
    // Letters, and numbers that aren't digits ("x²" is one word)
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() || c.is_ascii_digit()).filter(|w| !w.is_empty()).collect();
    let tokens = t.split_whitespace().count();
    let digit = t.chars().any(|c| c.is_ascii_digit());
    if tokens <= 6 && digit && words.iter().any(|w| listed(MONTHS, w) || listed(DAYS, w)) {
        return Some("date");
    }
    // A phone number has a prefix word, a +, a leading 0 or a dash or brackets: "1 234 567" and "1234567" are numbers
    let phone_like = !words.is_empty() || t.starts_with(['+', '0', '(']) || t.contains(['-', '(']);
    if whole && is(&r.phone, t) && t.chars().filter(char::is_ascii_digit).count() >= 7 && phone_like {
        return Some("phone");
    }
    // A sentence that only mentions code is prose
    if whole && base64_like(t) || is(&r.code, head) && !(is(&r.sentence_end, tail) && tokens >= 6) {
        return Some("code");
    }
    if is(&r.math_sign, head) && is(&r.math_digit, head) && words.iter().filter(|w| !listed(FUNCS, w)).all(|w| w.chars().count() == 1) {
        return Some("math");
    }
    None
}

// --- Languages ---

fn detector() -> &'static LanguageDetector {
    static D: OnceLock<LanguageDetector> = OnceLock::new();
    D.get_or_init(|| {
        // lingua loads its models in parallel while it builds: in a pool of two threads that end with it, never in
        // rayon's global pool (a thread per CPU for the process's life). Detecting runs on the caller's thread.
        let build = || LanguageDetectorBuilder::from_languages(&LANGUAGES).with_low_accuracy_mode().build();
        match rayon::ThreadPoolBuilder::new().num_threads(2).build() {
            Ok(pool) => pool.install(build),
            Err(_) => build(),
        }
    })
}

fn known(code: &str) -> bool {
    LANGUAGES.iter().any(|l| l.iso_code_639_1().to_string() == code)
}

// Windows' preferred UI languages as ISO 639-1 codes (read once)
pub fn windows_languages() -> &'static [String] {
    static W: OnceLock<Vec<String>> = OnceLock::new();
    W.get_or_init(|| {
        let (mut n, mut len) = (0u32, 0u32);
        unsafe {
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, None, &mut len).is_err() || len == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u16; len as usize];
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(PWSTR(buf.as_mut_ptr())), &mut len).is_err() {
                return Vec::new();
            }
            let tags: Vec<String> = buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
            pure::language_codes(tags.iter().map(String::as_str))
        }
    })
}

// The user's languages: Settings' (languages), else Windows'
pub fn user_languages(settings: &Value) -> Vec<String> {
    let own = pure::language_codes(settings["languages"].as_array().into_iter().flatten().filter_map(Value::as_str));
    let codes = if own.is_empty() { windows_languages().to_vec() } else { own };
    if codes.is_empty() {
        vec!["en".into()]
    } else {
        codes
    }
}

// "prose" in one of the user's languages, else "foreign"
pub fn language_kind(settings: &Value, text: &str) -> &'static str {
    let text = pure::language_words(pure::cut_chars(text, LANG_CHARS));
    let found = detector().detect_language_of(&text).map(|l| l.iso_code_639_1().to_string());
    pure::prose_or_foreign(found.as_deref(), &user_languages(settings), known, pure::script_letters(&text))
}

// --- The embedding model's guess ---

// The shipped examples' centroids for one embedding model (builtin::embedder's cache key)
struct Centroids {
    model: String,
    labels: Vec<(String, Vec<f32>)>,
}

static CENTROIDS: Mutex<Option<Centroids>> = Mutex::new(None);

fn train() -> Vec<(String, String)> {
    TRAIN
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| Some((v["text"].as_str()?.to_string(), v["label"].as_str()?.to_string())))
        .collect()
}

fn centroids_file() -> PathBuf {
    paths::local_dir().join("route.centroids.json")
}

fn train_key() -> String {
    format!("{:016x}", pure::fnv1a(TRAIN.as_bytes()))
}

// The centroids for this model (its cache key): in memory, else from the cache file (None: not computed for it yet)
fn cached(key: &str) -> Option<Vec<(String, Vec<f32>)>> {
    let mut g = CENTROIDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = g.as_ref().filter(|c| c.model == key) {
        return Some(c.labels.clone());
    }
    let v: Value = serde_json::from_str(&std::fs::read_to_string(centroids_file()).ok()?).ok()?;
    if v["model"] != key || v["train"] != train_key().as_str() {
        return None;
    }
    let labels: Vec<(String, Vec<f32>)> = v["centroids"]
        .as_array()?
        .iter()
        .filter_map(|c| Some((c["label"].as_str()?.to_string(), c["v"].as_array()?.iter().filter_map(Value::as_f64).map(|x| x as f32).collect())))
        .collect();
    if labels.len() != KINDS.len() {
        return None;
    }
    *g = Some(Centroids { model: key.into(), labels: labels.clone() });
    Some(labels)
}

// Embeds the examples (once per model, runtime and server settings) and keeps their centroids in memory and in the cache file
fn compute(settings: &Value, key: &str) -> Result<(), String> {
    let started = Instant::now();
    let train = train();
    let texts: Vec<&str> = train.iter().map(|(t, _)| t.as_str()).collect();
    let vs = builtin::embed(settings, &texts, builtin::Prefix::Query, None, Instant::now() + WARM_LIMIT)?;
    let labels = pure::centroids(&train.iter().map(|(_, l)| l.as_str()).zip(vs).collect::<Vec<_>>());
    let file = json!({
        "model": key, "train": train_key(),
        "centroids": labels.iter().map(|(l, v)| json!({"label": l, "v": v})).collect::<Vec<_>>(),
    });
    if let Err(e) = std::fs::write(centroids_file(), file.to_string()) {
        crate::log(&format!("route: {}: {e}", centroids_file().display()));
    }
    crate::log(&format!("route: centroids of {} examples in {} ms", train.len(), started.elapsed().as_millis()));
    *CENTROIDS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Centroids { model: key.into(), labels });
    Ok(())
}

// Starts the embedding model (and its centroids the first time) on a worker, so the next press has them: one at a time,
// and after a failure (e.g. it isn't downloaded) not again for a minute. A failure is logged once until it changes.
fn warm(settings: &Value) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    static SAID: Mutex<String> = Mutex::new(String::new());
    if NEXT.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| Instant::now() < t) || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let settings = settings.clone();
    let started = spawn_job("route warm-up", move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                BUSY.store(false, Ordering::Release);
            }
        }
        let _done = Done;
        let r = (|| -> Result<(), String> {
            let (_, key) = builtin::embedder()?;
            builtin::embed(&settings, &["warm"], builtin::Prefix::Query, None, Instant::now() + WARM_LIMIT)?;
            if cached(&key).is_none() {
                compute(&settings, &key)?;
            }
            Ok(())
        })();
        if let Err(e) = r {
            *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(60));
            let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
            if *said != e {
                crate::log(&format!("route: {e}"));
                *said = e;
            }
        }
    });
    if !started {
        BUSY.store(false, Ordering::Release);
    }
}

// The embedding model's kind for the text, when it's loaded with its centroids (within EMBED_WAIT); otherwise None, and
// it starts for the next press
fn embedded_kind(settings: &Value, text: &str) -> Option<&'static str> {
    let (m, key) = builtin::embedder().ok()?;
    let Some(centroids) = cached(&key).filter(|_| builtin::loaded(&m.id)) else {
        warm(settings);
        return None;
    };
    let v = builtin::embed(settings, &[text], builtin::Prefix::Query, None, Instant::now() + EMBED_WAIT).ok()?.pop()?;
    let label = pure::nearest(&centroids, &v)?;
    KINDS.iter().find(|k| **k == label).copied()
}

// What the text is (one of KINDS): the rules' kind, else the embedding model's, with ordinary text and another language
// told apart by lingua (also when the embedding model can't answer)
pub fn classify(settings: &Value, text: &str) -> &'static str {
    if let Some(k) = rule_kind(text) {
        return k;
    }
    kept(embedded_kind(settings, text)).unwrap_or_else(|| language_kind(settings, text))
}

// The embedding's kind, when it decides: prose and another language are lingua's to tell apart, and a link, email or
// phone number is what rule_kind's patterns find, never a guess (all-caps codes in a sentence sat nearest the links)
fn kept(embedded: Option<&'static str>) -> Option<&'static str> {
    embedded.filter(|k| !["prose", "foreign", "url", "email", "phone"].contains(k))
}

// A ring rule with when: "kind": is the selection that kind? `guess` keeps the press's kind for the next such rule.
pub fn rule_matches(rule: &Value, selection: &str, settings: &Value, guess: &mut Option<&'static str>) -> bool {
    let Some(kind) = rule["kind"].as_str().filter(|k| KINDS.contains(k)) else { return false };
    *guess.get_or_insert_with(|| classify(settings, selection)) == kind
}

#[cfg(test)]
mod tests {
    use super::*;

    // The rules, and what they leave to the models
    #[test]
    fn rules_first() {
        let cases = [
            ("https://www.google.com/maps/place/Lisbon", Some("url")),
            ("bit.ly/3xYz9Ab", Some("url")),
            ("de.wikipedia.org/wiki/Kölner_Dom", Some("url")),
            ("def add(a, b):\r\n    return a + b", Some("code")),
            ("UPDATE customers SET status = 'active' WHERE id = 7;", Some("code")),
            ("=VLOOKUP(A2,Customers!A:C,3,FALSE)", Some("code")),
            ("=ZÄHLENWENN(A1:A9;5)", Some("code")),
            ("Get-ChildItem -Recurse -Filter *.log | Remove-Item", Some("code")),
            ("\"Laura Moreau\" <laura.moreau@example.net>", Some("email")),
            ("ivan_petrov83@example.com", Some("email")),
            ("+44 20 7946 0958", Some("phone")),
            ("Mobile: 07700 900 456", Some("phone")),
            ("00442079460958", Some("phone")),
            ("2025-11-30", Some("date")),
            ("14/10/2025 09:30", Some("date")),
            ("Tuesday 14 October, 3 pm", Some("date")),
            ("1 250 * 1,25 + 300", Some("math")),
            ("12 * 7 + 3", Some("math")),
            // left to the embedding model and lingua
            ("x = (-b ± √(b² - 4ac)) / 2a", None),
            ("∫ x² dx from 0 to 1", None),
            ("10 Downing Street, London SW1A 2AA", None),
            ("Mail me at anna@example.com and I'll send the file right away.", None),
            ("Run `git pull` before you start, or you'll get conflicts again.", None),
            ("Thanks!", None),
            ("Call me after lunch", None),
            // file names and plain numbers aren't links or phone numbers
            ("www.bbc.co.uk", Some("url")),
            ("bbc.co.uk", Some("url")),
            ("report.pdf", None),
            ("settings.js", None),
            ("John.Smith", None),
            ("1 234 567", None),
            ("1234567", None),
            ("(555) 123-4567", Some("phone")),
            ("555-123-4567", Some("phone")),
        ];
        for (text, want) in cases {
            assert_eq!(rule_kind(text), want, "{text}");
        }
    }

    // Base64, hashes and tokens are code; long words in any script, numbers and bad padding aren't
    #[test]
    fn base64_is_code() {
        let code = [
            "aGVsbG8gd29ybGQ=",
            "SGVsbG8sIFJvbmRlbGwh",
            "eyJhbGciOiJIUzI1NiJ9",
            "aGk/dGhlcmUrYQ==",
            "dGhpc19pc19hX3Rva2Vu-_x2",
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            "  ZGVjb2RlIG1lIHBsZWFzZQ==  ",
        ];
        for t in code {
            assert_eq!(rule_kind(t), Some("code"), "{t}");
        }
        let not = [
            "Donaudampfschifffahrtsgesellschaft",
            "internationalization",
            "Rechtsschutzversicherung",
            "достопримечательность",
            "человеконенавистничество",
            "中华人民共和国全国人民代表大会常务委员会",
            "12345678901234567890",
            // (any "==" is code by the code rule already)
            "aGVsbG8gd29ybGQ=a1",
            "aGVsbG8gd29ybGQx=",
            "aGVsbG8gd29ybA1",
            "aGVsbG8 gd29ybGQ=",
        ];
        for t in not {
            assert_ne!(rule_kind(t), Some("code"), "{t}");
        }
    }

    // A page's select-all (hundreds of KB of tag starts or blank lines) is judged in ms: the rules read its start and
    // end, and PCRE gives up early (pattern::TIGHT). Code is told by its start, prose by its end.
    #[test]
    fn long_selections() {
        for text in ["<a".repeat(150_000), format!("x{}y", "\n".repeat(300_000))] {
            let started = crate::win::thread_cpu();
            rule_kind(&text);
            let took = crate::win::thread_cpu() - started;
            assert!(took < Duration::from_millis(200), "{}: {took:?} of CPU", &text[..2]);
        }
        assert_eq!(rule_kind(&format!("import os\n{}", "x = 1\n".repeat(2000))), Some("code"));
        assert_eq!(rule_kind(&format!("\n\n   <div class=\"note\">\n{}", "hello there\n".repeat(1000))), Some("code"));
        assert_eq!(rule_kind(&"Use == to compare two values. ".repeat(500)), None, "a long text that mentions code");
        assert_eq!(rule_kind(&format!("https://x.test/{}", "a".repeat(5000))), None, "longer than any link");
    }

    #[test]
    fn languages() {
        let s = json!({"languages": ["de", "en"]});
        assert_eq!(language_kind(&s, "Tot morgen, ik neem koffie mee voor de hele ploeg."), "foreign", "Dutch isn't German");
        assert_eq!(language_kind(&s, "Wir sehen uns morgen früh im Büro. Vergiss das Ladegerät nicht."), "prose");
        assert_eq!(language_kind(&s, "Kiitos viestistä, palaan asiaan huomenna aamupäivällä."), "foreign");
        assert_eq!(language_kind(&json!({"languages": ["fi"]}), "Kiitos viestistä, palaan asiaan huomenna aamupäivällä."), "prose");
        assert_eq!(language_kind(&s, "12 345"), "prose", "no letters");
        for short in ["OK", "Hi", "5 kg"] {
            assert_eq!(language_kind(&s, short), "prose", "too short to tell: {short}");
        }
        assert_eq!(language_kind(&s, "明日の会議は十時からです"), "foreign", "a script none of the 21 use");
        assert_eq!(user_languages(&json!({"languages": ["de-DE", "no"]})), ["de", "nb", "nn"]);
        assert!(!user_languages(&json!({})).is_empty(), "Windows' or English");
    }

    #[test]
    fn a_guess_never_makes_a_link() {
        // A sentence with all-caps tokens has no kind by the rules, so the embedding's guess decides; a guessed
        // link, email or phone is dropped (lingua's prose or foreign instead), code, math, address and date kept
        let text = "RUOFFMARK the weather is mild today with a light breeze ZQXRU000Q";
        assert_eq!((rule_kind(text), rule_kind("ZQXRU000Q")), (None, None));
        for k in ["url", "email", "phone", "prose", "foreign"] {
            assert_eq!(kept(Some(k)), None, "{k}");
        }
        for k in ["code", "math", "address", "date"] {
            assert_eq!(kept(Some(k)), Some(k));
        }
        assert_eq!(kept(None), None);
    }

    #[test]
    fn codes_never_make_a_language() {
        // "ZQXRU000Q" alone made lingua call this English sentence Estonian (1.0), so it went to the foreign ring
        let langs = |l: &[&str]| json!({ "languages": l });
        let (en, ru) = (langs(&["en", "es"]), langs(&["ru"]));
        for (text, s, kind) in [
            ("RUOFFMARK an ordinary sentence about the weather ZQXRU000Q", &en, "prose"),
            ("an ordinary sentence about the weather ZQXRU000Q", &en, "prose"),
            ("Ein ganz normaler Satz über das Wetter von heute ZQXRU000Q", &en, "foreign"),
            ("Обычное предложение о погоде на сегодня ZQXRU000Q", &en, "foreign"),
            ("Обычное предложение о погоде на сегодня ZQXRU000Q", &ru, "prose"),
            ("今日の天気についての普通の文です ZQXRU000Q", &en, "foreign"),
            ("今日はiPhone15を買いました", &en, "foreign"),
            ("我昨天买了一台iPhone15，很好用", &en, "foreign"),
        ] {
            assert_eq!(language_kind(s, text), kind, "{text} for {s}");
        }
    }

    #[test]
    fn rules_match_kinds() {
        let s = json!({"languages": ["en"]});
        let mut guess = None;
        assert!(rule_matches(&json!({"when": "kind", "kind": "email"}), "noreply@github.com", &s, &mut guess));
        assert_eq!(guess, Some("email"), "one guess per press");
        assert!(!rule_matches(&json!({"when": "kind", "kind": "url"}), "noreply@github.com", &s, &mut guess));
        assert!(!rule_matches(&json!({"when": "kind", "kind": "nope"}), "x", &s, &mut None), "an unknown kind never matches");
    }

    // The first press with a kind rule builds the detector and detects with it, in a fresh copy of this test exe (no other
    // test has built it there): well inside the 300 ms routing budget (N25), as lingua maps its models from the exe and
    // reads a language's on its first detection (cargo test detector_cold_build -- --nocapture prints the times)
    #[test]
    fn detector_cold_build() {
        if std::env::var_os("RONDELL_TEST_DETECTOR").is_some() {
            let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
            let started = Instant::now();
            detector();
            let build = ms(started);
            let started = Instant::now();
            detector().detect_language_of("We'll meet at the office tomorrow morning. Don't forget the charger.");
            let first = ms(started);
            println!("detector {build:.2} ms, first detection {first:.1} ms");
            assert!(build + first < 300.0, "{build} + {first} ms");
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["core::route::tests::detector_cold_build", "--exact", "--nocapture"])
            .env("RONDELL_TEST_DETECTOR", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{stdout}");
        println!("{}", stdout.lines().find(|l| l.starts_with("detector ")).expect("the child measured it"));
    }

    // The examples cover every kind, and the page names the same languages
    #[test]
    fn shipped_examples_and_languages() {
        let t = train();
        assert_eq!(t.len(), 90);
        for k in KINDS {
            assert_eq!(t.iter().filter(|(_, l)| l == k).count(), 10, "{k}");
        }
        let js = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("settings").join("base.js")).unwrap();
        let langs = js.split("const LANGUAGES = {").nth(1).and_then(|r| r.split('}').next()).unwrap();
        let mut page: Vec<String> =
            langs.split(',').filter_map(|e| e.split(':').next()).map(|k| k.trim().trim_matches('\'').to_string()).filter(|k| !k.is_empty()).collect();
        let mut ours: Vec<String> = LANGUAGES.iter().map(|l| l.iso_code_639_1().to_string()).collect();
        page.sort();
        ours.sort();
        assert_eq!(page, ours);
    }
}
