// File search's text and number work, Windows-free and std only (it also builds alone: rustc --edition 2021 --test
// src/core/files/rank.rs): words for the keyword index (names split at _ - . and at camelCase and digits, so
// "MyReport2023_final" finds "report" and "2023"), the FTS5 query, the text a file's embedding is made from, int8
// vectors, reciprocal rank fusion of the keyword and vector lists, and the reranker's text and order.
use std::borrow::Cow;

// Words left out of a query: they match everything
const STOP: [&str; 19] = ["the", "a", "an", "my", "our", "we", "i", "in", "of", "for", "from", "to", "with", "that", "use", "everyone", "s", "file", "files"];

// Runs of letters and digits, in their case
fn words(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect()
}

// A word's parts at a lower → upper step, a letter ↔ digit step and the last capital of a capital run ("HTTPServer2" →
// HTTP, Server, 2)
fn parts(word: &str) -> Vec<&str> {
    let cs: Vec<(usize, char)> = word.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    for k in 1..cs.len() {
        let (a, b) = (cs[k - 1].1, cs[k].1);
        let next_lower = cs.get(k + 1).is_some_and(|(_, c)| c.is_lowercase());
        let cut = (a.is_lowercase() && b.is_uppercase())
            || (a.is_alphabetic() && b.is_numeric())
            || (a.is_numeric() && b.is_alphabetic())
            || (a.is_uppercase() && b.is_uppercase() && next_lower);
        if cut {
            out.push(&word[start..cs[k].0]);
            start = cs[k].0;
        }
    }
    out.push(&word[start..]);
    out
}

// Lowercase words for a query or a match
pub fn tokens(s: &str) -> Vec<String> {
    words(s).into_iter().map(str::to_lowercase).collect()
}

// What the keyword index holds for a name or folder: each word, then its parts when it has more than one; a run of
// Chinese, Japanese or Thai whole, then its grams ("Q3会議資料v2" → "q3 q 3 会議資料 会議 議資 資料 v2 v 2")
pub fn fts_text(s: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for (run, t) in runs(s) {
        if run.is_some() {
            out.push(t.to_lowercase());
            out.extend(grams_after(t));
            continue;
        }
        for w in words(t) {
            out.push(w.to_lowercase());
            let p = parts(w);
            if p.len() > 1 {
                out.extend(p.into_iter().map(str::to_lowercase));
            }
        }
    }
    out.join(" ")
}

// The rest of a file's text as `body` holds it: as it is, each run of Chinese, Japanese or Thai followed by its grams
pub fn fts_body(s: &str) -> Cow<'_, str> {
    if !has_runs(s) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() * 3);
    for (run, t) in runs(s) {
        out.push_str(t);
        let g = if run.is_some() { grams_after(t) } else { Vec::new() };
        if !g.is_empty() {
            out.push(' ');
            out.push_str(&g.join(" "));
            out.push(' ');
        }
    }
    Cow::Owned(out)
}

// --- Chinese, Japanese and Thai: no spaces between words ---

// FTS5's unicode61 makes a whole run one word ("我们明天去北京开会"), so a word inside it isn't found by its start. The
// index also holds each run's grams, every two neighbouring letters ("我们 们明 明天 … 北京 京开 开会"), and a query's run
// looks for its grams as a phrase. Han and kana are one run (Japanese mixes them), Thai is its own. unicode61 ends a word
// at a mark (Thai's vowel and tone marks, kana's combining voicing; measured): grams leave marks out, so none starts with
// or holds one. Hangul is written with spaces: a word as in any other script.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    Cjk,
    Thai,
}

// A letter of a run's script, or a mark (true) that goes with a run of it
fn script(c: char) -> Option<(Script, bool)> {
    match c as u32 {
        0x3005..=0x3007
        | 0x3041..=0x3096
        | 0x309D..=0x309F
        | 0x30A1..=0x30FA
        | 0x30FC..=0x30FF
        | 0x31F0..=0x31FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF66..=0xFF9F
        | 0x20000..=0x3134F => Some((Script::Cjk, false)),
        0x3099..=0x309A => Some((Script::Cjk, true)),
        0x0E01..=0x0E30 | 0x0E32..=0x0E33 | 0x0E40..=0x0E46 => Some((Script::Thai, false)),
        0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E => Some((Script::Thai, true)),
        _ => None,
    }
}

// script's letters (and more) as an SQL GLOB for "holds one": db::Db::regram's first look
pub const RUNS_GLOB: &str = "*[\u{0E01}-\u{0E4E}\u{3005}-\u{3007}\u{3041}-\u{309F}\u{30A1}-\u{30FF}\u{31F0}-\u{31FF}\u{3400}-\u{4DBF}\u{4E00}-\u{9FFF}\u{F900}-\u{FAFF}\u{FF66}-\u{FF9F}\u{20000}-\u{3134F}]*";

pub fn has_runs(s: &str) -> bool {
    s.chars().any(|c| script(c).is_some_and(|(_, mark)| !mark))
}

// The text as runs of one of these scripts (Some) and the text between them (None)
fn runs(s: &str) -> Vec<(Option<Script>, &str)> {
    let mut out = Vec::new();
    let (mut start, mut cur) = (0, None);
    for (i, c) in s.char_indices() {
        let k = match script(c) {
            Some((sc, mark)) if !mark || cur == Some(sc) => Some(sc),
            _ => None,
        };
        if k != cur {
            if i > start {
                out.push((cur, &s[start..i]));
            }
            (start, cur) = (i, k);
        }
    }
    if start < s.len() {
        out.push((cur, &s[start..]));
    }
    out
}

// A run's grams, its marks left out; none for one letter
fn run_grams(run: &str) -> Vec<String> {
    let cs: Vec<char> = run.chars().filter(|&c| script(c).is_some_and(|(_, mark)| !mark)).collect();
    cs.windows(2).map(|w| w.iter().collect()).collect()
}

// What the index writes after a run: its grams, unless its one gram is the run itself
fn grams_after(run: &str) -> Vec<String> {
    let g = run_grams(run);
    if g.len() == 1 && g[0] == run {
        Vec::new()
    } else {
        g
    }
}

// The grams of each run of two letters or more in s (db::in_body: how rare a run is)
pub fn gram_runs(s: &str) -> Vec<Vec<String>> {
    runs(s).into_iter().filter(|r| r.0.is_some()).map(|r| run_grams(r.1)).filter(|g| !g.is_empty()).collect()
}

// The MATCH for a query word that's a run: as written (an index from before the grams holds the run whole; prefix: from
// one letter, as a Chinese or Japanese word may be one), or its grams as a phrase
fn run_match(w: &str, prefix: bool) -> String {
    let mut any = vec![format!("\"{w}\"{}", if prefix { "*" } else { "" })];
    for (_, r) in runs(w).into_iter().filter(|r| r.0.is_some()) {
        let g = grams_after(r);
        if !g.is_empty() {
            any.push(format!("\"{}\"", g.join(" ")));
        }
    }
    any.join(" OR ")
}

// A query's lowercase words, a run whole (tokens would cut Thai at its marks)
fn query_tokens(q: &str) -> Vec<String> {
    runs(q).into_iter().flat_map(|(run, t)| if run.is_some() { vec![t.to_lowercase()] } else { tokens(t) }).collect()
}

// A name as words ("MyReport2023_final" → "My Report 2023 final"), for the embedding
pub fn spaced(s: &str) -> String {
    words(s).into_iter().flat_map(parts).collect::<Vec<_>>().join(" ")
}

// A word of STEM_FROM characters or more is also looked for without its last two, so an inflected or longer form finds
// the word a name has ("Rechnungen" finds "Rechnung", "photographer" "Photography"): in any language, no stemmer per
// language. Measured on 74 queries: 2 more files within the first 50, 1 more first, no slower. Not a word with digits: "202310" isn't "2023", nor "inv104523" "inv1045"; nor a run of Chinese,
// Japanese or Thai (its grams find what's inside it).
const STEM_FROM: usize = 6;

pub fn stem(word: &str) -> Option<String> {
    let n = word.chars().count();
    (n >= STEM_FROM && !word.chars().any(char::is_numeric) && !has_runs(word)).then(|| word.chars().take(n - 2).collect())
}

// Lowercase terms and their stems after them, once each (the bar marks what the stems found too)
pub fn with_stems(terms: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in terms {
        let s = stem(&t);
        for w in [Some(t), s].into_iter().flatten() {
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out
}

// The FTS5 MATCH for a query's words alone: each quoted, as a prefix from 3 characters, any of them (bm25 ranks the
// files with more of them higher); a run of Chinese, Japanese or Thai also as its grams (run_match). None: nothing to
// look for. Search itself asks fts_any with the typos' corrections too.
#[cfg(test)]
pub fn fts_query(q: &str) -> Option<String> {
    fts_any(&query_words(q))
}

// A query's words for the keyword index: but the stop words, with their stems, once each
pub fn query_words(q: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for t in query_tokens(q) {
        if STOP.contains(&t.as_str()) {
            continue;
        }
        let stem = stem(&t);
        for w in [Some(t), stem].into_iter().flatten() {
            if !seen.contains(&w) {
                seen.push(w);
            }
        }
    }
    seen
}

// The MATCH for the rest of a text (db::in_body): any of the words, whole (a word's start over every word of every
// file's text is a slow scan)
pub fn fts_whole(words: &[String]) -> Option<String> {
    let whole: Vec<String> = words.iter().map(|t| if has_runs(t) { run_match(t, false) } else { format!("\"{t}\"") }).collect();
    (!whole.is_empty()).then(|| whole.join(" OR "))
}

// Lowercase words (letters and digits only) as an FTS5 MATCH for any of them, each a prefix from 3 characters
pub fn fts_any(words: &[String]) -> Option<String> {
    let terms: Vec<String> = words
        .iter()
        .map(|t| {
            if has_runs(t) {
                run_match(t, true)
            } else if t.chars().count() >= 3 {
                format!("\"{t}\"*")
            } else {
                format!("\"{t}\"")
            }
        })
        .collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

// --- Typos ---

// A query word that's neither a word nor the start of one in the index's names and folders ("invioce", "pyhton") gets
// the index's words at edit distance 1 (FIX_FROM-7 characters) or 2 (FIX_TWO or more) as corrections, the most common
// first, FIXES at most; files::search_also looks for them with the query's own words. The distance is
// in characters, any script, a swap of two neighbours counting as one edit; diacritics folded as the index folds them, so
// "resume" is "résumé"'s word and no typo. Not for stop words or words with digits (an invoice number isn't a typo),
// nor a run of Chinese, Japanese or Thai: a run is a phrase, where one edit is another word (its grams find it inside).
const FIX_FROM: usize = 4;
const FIX_TWO: usize = 8;
const FIXES: usize = 3;

// As query.rs's fold: FTS5's remove_diacritics for Latin letters ("café" → "cafe")
fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
        'ç' | 'č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ě' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ů' => 'u',
        'ý' | 'ÿ' => 'y',
        'š' => 's',
        'ž' => 'z',
        c => c,
    }
}

pub fn folded(w: &str) -> String {
    w.chars().flat_map(char::to_lowercase).map(fold).collect()
}

// The index's words, folded: sorted (for "a word or the start of one") and by length in characters with how many names
// and folders have each (for corrections); `text`: the words of the files' text, sorted, known too (a word only a text
// has is no typo) but never offered as a correction
#[derive(Default)]
pub struct Words {
    sorted: Vec<String>,
    by_len: Vec<Vec<(Vec<char>, u32)>>,
    text: Vec<Box<str>>,
}

impl Words {
    // Words as rank::fts_text writes them, each with how often it's there
    pub fn new(counts: impl IntoIterator<Item = (String, u32)>) -> Words {
        let mut all: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        for (w, n) in counts {
            *all.entry(folded(&w)).or_default() += n;
        }
        let mut by_len: Vec<Vec<(Vec<char>, u32)>> = Vec::new();
        for (w, n) in &all {
            let cs: Vec<char> = w.chars().collect();
            if by_len.len() <= cs.len() {
                by_len.resize(cs.len() + 1, Vec::new());
            }
            by_len[cs.len()].push((cs, *n));
        }
        let mut sorted: Vec<String> = all.into_keys().collect();
        sorted.sort_unstable();
        Words { sorted, by_len, text: Vec::new() }
    }

    // The words the index holds for the files' text (as FTS5 folds them)
    pub fn with_text(mut self, words: impl IntoIterator<Item = String>) -> Words {
        let mut text: Vec<Box<str>> = words.into_iter().map(|w| folded(&w).into_boxed_str()).collect();
        text.sort_unstable();
        text.dedup();
        self.text = text;
        self
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.sorted.len()
    }

    // A word of the index or the start of one (w folded), in a name, folder or text
    fn has(&self, w: &str) -> bool {
        let i = self.sorted.partition_point(|x| x.as_str() < w);
        let j = self.text.partition_point(|x| &**x < w);
        self.sorted.get(i).is_some_and(|x| x.starts_with(w)) || self.text.get(j).is_some_and(|x| x.starts_with(w))
    }

    // The corrections of one query word (lowercase): none when it's in the index
    pub fn corrections(&self, word: &str) -> Vec<String> {
        let w = folded(word);
        let cs: Vec<char> = w.chars().collect();
        if cs.len() < FIX_FROM || cs.iter().any(|c| c.is_numeric()) || STOP.contains(&word) || has_runs(&w) || self.has(&w) {
            return Vec::new();
        }
        let max = if cs.len() >= FIX_TWO { 2 } else { 1 };
        let mut near: Vec<(usize, u32, &[char])> = Vec::new();
        for len in cs.len() - max..=cs.len() + max {
            for (x, n) in self.by_len.get(len).into_iter().flatten() {
                if let Some(d) = distance(&cs, x, max) {
                    near.push((d, *n, x));
                }
            }
        }
        near.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
        near.into_iter().take(FIXES).map(|(_, _, x)| x.iter().collect()).collect()
    }
}

// --- Folders by name (the Find files bar's folder rows) ---

// A name's words for name_match: fts_text's (each word and its parts), and the whole name's words, folded
pub fn name_words(name: &str) -> (Vec<String>, String) {
    let words = fts_text(name).split(' ').filter(|w| !w.is_empty()).map(folded).collect();
    (words, tokens(name).iter().map(|w| folded(w)).collect::<Vec<_>>().join(" "))
}

// A query's words for name_match: but the stop words, folded
pub fn name_query(query: &str) -> Vec<String> {
    tokens(query).into_iter().filter(|t| !STOP.contains(&t.as_str())).map(|t| folded(&t)).collect()
}

// Whether a name (name_words) has every word of the query (name_query) as the start of one of its words (from 3
// characters; shorter ones whole), or the word's stem does, as the keyword index finds a file's name; Some(true): the
// name is the query's words. None: it doesn't match.
pub fn name_match(words: &[String], whole: &str, q: &[String]) -> Option<bool> {
    let has = |t: &String| {
        let s = stem(t);
        words.iter().any(|w| if t.chars().count() < 3 { w == t } else { w.starts_with(t.as_str()) || s.as_ref().is_some_and(|s| w.starts_with(s.as_str())) })
    };
    (!q.is_empty() && q.iter().all(has)).then(|| q.join(" ") == whole)
}

// How a file's name has the query's words (name_query): 0 it is them (or its name but the extension is), 1 it has every
// one (name_match), 2 not. 0 goes first, over use, recency and the reranker (files::by_use, rerank_order); use and
// recency never lift a file without a word hit over a 1 (with_use): meaning finds every file, so one opened often would
// pass the file whose name was typed. A 1 ("contract" in Contractions.mp3) is no better match than the reranker's.
pub fn name_rank(name: &str, q: &[String]) -> u8 {
    let (words, whole) = name_words(name);
    match name_match(&words, &whole, q) {
        None => 2,
        Some(true) => 0,
        Some(false) => {
            let stem = std::path::Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            u8::from(name_words(&stem).1 != q.join(" "))
        }
    }
}

// Every query word's corrections, once each (Words::corrections)
pub fn corrections(words: &Words, q: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tokens(q) {
        for c in words.corrections(&t) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

// Optimal string alignment distance (insert, delete, replace, swap two neighbours) when it's `max` or less
pub fn distance(a: &[char], b: &[char], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let w = b.len() + 1;
    let (mut before, mut prev, mut row): (Vec<usize>, Vec<usize>, Vec<usize>) = (vec![0; w], (0..w).collect(), vec![0; w]);
    for i in 1..=a.len() {
        row[0] = i;
        let mut least = i;
        for j in 1..w {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut d = (prev[j] + 1).min(row[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(before[j - 2] + 1);
            }
            row[j] = d;
            least = least.min(d);
        }
        if least > max {
            return None;
        }
        std::mem::swap(&mut before, &mut prev);
        std::mem::swap(&mut prev, &mut row);
    }
    Some(prev[b.len()]).filter(|&d| d <= max)
}

// Whitespace runs as one space, control characters gone, at most `max` characters
pub fn clean(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    let mut space = false;
    for c in s.chars() {
        if c.is_whitespace() || c.is_control() || c == '\u{fffd}' {
            space = !out.is_empty();
            continue;
        }
        if n >= max || (space && n + 1 >= max) {
            break;
        }
        if space {
            out.push(' ');
            n += 1;
            space = false;
        }
        out.push(c);
        n += 1;
    }
    out
}

// A date (YYYY-MM-DD, UTC) from milliseconds since 1970
pub fn date(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    // Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

// The text a file's embedding is made from: its name in
// words, its folder, its type, when it changed and the start of its content
pub fn doc_text(name_stem: &str, folder: &str, type_label: &str, mtime_ms: i64, snippet: &str) -> String {
    let mut d = format!("{}\nfolder: {folder}\ntype: {type_label}\nmodified {}", spaced(name_stem), date(mtime_ms));
    if !snippet.is_empty() {
        d.push('\n');
        d.push_str(snippet);
    }
    d
}

// A prose file's text in pieces for embeddings of their own, each about CHUNK_TOKENS of the embedding model's 512
// (room left for `passage: ` and the file's name), counted as 0.3 of a token a character, a whole one for
// scripts written without spaces (Chinese, Japanese, Korean, Thai: their characters are tokens of their own): about
// CHUNK (1,000) characters of English or Russian, 300 of Chinese. Cut after a sentence's end in the piece's last third,
// else at a space, each starting about OVERLAP_TOKENS before the last one ended (a fact cut in two is whole in one of
// them), CHUNKS at most. Text the file's own embedding holds (DOC_TEXT characters or fewer) has none.
#[cfg(test)]
const CHUNK: usize = 1000;
const CHUNK_TOKENS: f32 = 300.0;
const OVERLAP_TOKENS: f32 = 30.0;
pub const CHUNKS: usize = 64;
pub const DOC_TEXT: usize = 480;

// A character's share of a token (above)
fn token_share(c: char) -> f32 {
    let wide = matches!(c as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x0E00..=0x0E7F | 0x20000..=0x2FFFF);
    if wide {
        1.0
    } else {
        0.3
    }
}

pub fn chunks(text: &str) -> Vec<String> {
    let cs: Vec<char> = text.chars().collect();
    if cs.len() <= DOC_TEXT {
        return Vec::new();
    }
    // Tokens up to each character
    let mut at = Vec::with_capacity(cs.len() + 1);
    at.push(0.0f32);
    for &c in &cs {
        at.push(at[at.len() - 1] + token_share(c));
    }
    // The first character from `from` whose tokens since `from` reach `n`
    let after = |from: usize, n: f32| from + at[from..].partition_point(|&t| t - at[from] < n).saturating_sub(1).max(1);
    let mut out = Vec::new();
    let mut start = 0;
    while start < cs.len() && out.len() < CHUNKS {
        let hard = after(start, CHUNK_TOKENS).min(cs.len());
        let end = if hard == cs.len() {
            hard
        } else {
            let from = after(start, CHUNK_TOKENS * 2.0 / 3.0).min(hard);
            let sentence = (from..hard)
                .rev()
                .find(|&k| matches!(cs[k - 1], '.' | '!' | '?' | '。' | '！' | '？') && (k == cs.len() || cs[k].is_whitespace() || !cs[k - 1].is_ascii()));
            sentence.or_else(|| (from..hard).rev().find(|&k| cs[k].is_whitespace())).unwrap_or(hard)
        };
        let piece: String = cs[start..end].iter().collect::<String>().trim().to_string();
        if !piece.is_empty() {
            out.push(piece);
        }
        if end == cs.len() {
            break;
        }
        // The next starts OVERLAP_TOKENS back, at a word's start when one is near (text without spaces: there)
        let back = at[..=end].partition_point(|&t| t <= at[end] - OVERLAP_TOKENS).clamp(start + 1, end);
        start = (back.saturating_sub(40).max(start + 1)..=back).rev().find(|&k| cs[k - 1].is_whitespace()).unwrap_or(back);
    }
    out
}

// The text chunks were cut from, again (db::Db::regram): each chunk after the part it shares with the last (the
// overlap, under OVERLAP_SHARED characters), else after a space. All of it only when there are fewer than CHUNKS.
const OVERLAP_SHARED: usize = 200;

pub fn rejoin(chunks: &[String]) -> String {
    let mut out = String::new();
    for c in chunks {
        match c.char_indices().map(|(i, ch)| i + ch.len_utf8()).take(OVERLAP_SHARED).filter(|&k| out.ends_with(&c[..k])).last() {
            Some(k) => out.push_str(&c[k..]),
            None => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(c);
            }
        }
    }
    out
}

// How much of a file's text the reranker reads: 150 characters ranked as well as 500 and took half the time
pub const RERANK_SNIPPET: usize = 150;

// A file as the reranker reads it: its name as it is, its folder in words, its type and
// date, then the start of its text
pub fn rerank_text(name: &str, folder: &str, type_label: &str, mtime_ms: i64, snippet: &str) -> String {
    let mut d = format!("{name}\nfolder: {folder}\ntype: {type_label}, modified {}", date(mtime_ms));
    if !snippet.is_empty() {
        d.push('\n');
        d.extend(snippet.chars().take(RERANK_SNIPPET));
    }
    d
}

// How many of the first results go to the reranker: all `max` on a graphics card; on the CPU as many as it scores in
// about half a second (doc_ms: its time per file, measured once), 10 at least
pub fn rerank_n(gpu: bool, doc_ms: f64, max: usize) -> usize {
    const BUDGET_MS: f64 = 500.0;
    let n = if gpu {
        max
    } else if doc_ms > 0.0 {
        (BUDGET_MS / doc_ms) as usize
    } else {
        10
    };
    n.clamp(10.min(max), max)
}

// The first scores.len() results in the reranker's order, best first, as places in the list: what the query's filters
// kept (the first `kept`; 0 = no such split) stays before what was found without them ("More matches"), support files
// stay after the others within each part, and a name that is the query's words (name_rank 0 in `named`) first. A NaN
// score goes last; ties keep their place.
pub fn rerank_order(kept: usize, support: &[bool], named: &[u8], scores: &[f32]) -> Vec<usize> {
    let n = scores.len().min(support.len()).min(named.len());
    let mut idx: Vec<usize> = (0..n).collect();
    let score = |i: usize| if scores[i].is_nan() { f32::NEG_INFINITY } else { scores[i] };
    let part = |i: usize| (kept > 0 && i >= kept, support[i], named[i] > 0);
    idx.sort_by(|&a, &b| part(a).cmp(&part(b)).then(score(b).total_cmp(&score(a))));
    idx
}

// A folder relative to the root it's under, as words with " / " between them ("Documents / Taxes")
pub fn folder_words(folder: &str, root: &str) -> String {
    let rel = match folder.get(..root.len()) {
        Some(head) if head.eq_ignore_ascii_case(root) => &folder[root.len()..],
        _ => folder,
    };
    rel.split(['\\', '/']).filter(|p| !p.is_empty() && !p.ends_with(':')).collect::<Vec<_>>().join(" / ")
}

// A unit vector as int8 with one scale (x ≈ q × scale): the largest component maps to 127
pub fn quantize(v: &[f32]) -> (Vec<i8>, f32) {
    let max = v.iter().fold(0f32, |m, x| m.max(x.abs()));
    if max == 0.0 {
        return (vec![0; v.len()], 0.0);
    }
    let scale = max / 127.0;
    (v.iter().map(|x| (x / scale).round().clamp(-127.0, 127.0) as i8).collect(), scale)
}

pub fn dot_i8(a: &[i8], b: &[i8]) -> i32 {
    a.iter().zip(b).map(|(&x, &y)| x as i32 * y as i32).sum()
}

// Reciprocal rank fusion: each list adds 1 / (k + rank) for its items (rank from 1); best first
pub fn fuse(lists: &[&[i64]], k: f64) -> Vec<(i64, f64)> {
    let mut score: Vec<(i64, f64)> = Vec::new();
    for list in lists {
        for (r, id) in list.iter().enumerate() {
            let add = 1.0 / (k + r as f64 + 1.0);
            match score.iter_mut().find(|(x, _)| x == id) {
                Some(s) => s.1 += add,
                None => score.push((*id, add)),
            }
        }
    }
    score.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    score
}

// Recency and usage reorder what was found, never add to it: two more lists for the fusion, made of the found files
// only, each adding alpha / (60 + place): the files by modified time (newest first) and those used (most often first,
// then the latest). used: (times opened, last opened) or None. A file without a word hit (`hit`) and not named by them
// (name_rank 2 in `named`) never rises over a name with all the query's words the match had above it: it stays just
// under it (meaning finds every file, so one opened often would pass the file whose name was typed). Each file's place
// and new score, best first; ties (and the same modified time) keep their order.
pub fn with_use(scores: &[f64], mtimes: &[i64], used: &[Option<(i64, i64)>], named: &[u8], hit: &[bool], alpha: f64) -> Vec<(usize, f64)> {
    let mut score = scores.to_vec();
    let mut by_time: Vec<usize> = (0..score.len()).collect();
    by_time.sort_by_key(|&i| std::cmp::Reverse(mtimes[i]));
    let mut by_use: Vec<usize> = (0..score.len()).filter(|&i| used[i].is_some()).collect();
    by_use.sort_by_key(|&i| std::cmp::Reverse(used[i]));
    for list in [by_time, by_use] {
        for (r, &i) in list.iter().enumerate() {
            score[i] += alpha / (60.0 + r as f64 + 1.0);
        }
    }
    let mut held = vec![false; score.len()];
    for x in (0..score.len()).filter(|&x| !hit[x] && named[x] == 2) {
        for n in (0..score.len()).filter(|&n| named[n] < 2 && scores[n].total_cmp(&scores[x]).then(x.cmp(&n)).is_gt()) {
            if score[x] >= score[n] {
                (score[x], held[x]) = (score[n], true);
            }
        }
    }
    let mut order: Vec<usize> = (0..score.len()).collect();
    order.sort_by(|&a, &b| score[b].total_cmp(&score[a]).then(held[a].cmp(&held[b])));
    order.into_iter().map(|i| (i, score[i])).collect()
}

// The reranker's scores with recency and usage on top, for rerank_order: its order taken as one fused list (1 / (60 +
// place)), then with_use's two lists, as with_use's order (higher first: a held file ties its name's score). A NaN score
// stays NaN (last).
pub fn rerank_with_use(scores: &[f32], mtimes: &[i64], used: &[Option<(i64, i64)>], named: &[u8], hit: &[bool], alpha: f64) -> Vec<f32> {
    let mut fused = vec![0.0; scores.len()];
    for (r, i) in rerank_order(0, &vec![false; scores.len()], &vec![2; scores.len()], scores).into_iter().enumerate() {
        fused[i] = 1.0 / (60.0 + r as f64 + 1.0);
    }
    let mut out = vec![f32::NAN; scores.len()];
    for (r, (i, _)) in with_use(&fused, mtimes, used, named, hit, alpha).into_iter().enumerate() {
        if !scores[i].is_nan() {
            out[i] = (scores.len() - r) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_in_chunks() {
        assert!(chunks(&"short ".repeat(80)).is_empty(), "what the file's own vector holds: no chunks");
        let sentences: String = (0..200).map(|i| format!("Sentence number {i} says something. ")).collect();
        let c = chunks(&sentences);
        assert!(c.len() > 5 && c.iter().all(|p| p.chars().count() <= CHUNK), "{} chunks", c.len());
        assert!(c[..c.len() - 1].iter().all(|p| p.ends_with('.')), "cut after a sentence: {:?}", c[0]);
        // Each starts about OVERLAP back: a sentence cut at a chunk's end is whole in the next
        assert!(c[1].starts_with("Sentence") || c[1].starts_with("number"), "{:?}", &c[1][..30]);
        assert!(sentences.contains("Sentence number 199") && c.last().unwrap().contains("Sentence number 199"), "to the end");
        // No spaces (Chinese): cut at the size, still moving on, at most CHUNKS
        let zh = "这是一个很长的句子没有空格".repeat(10_000);
        let z = chunks(&zh);
        assert_eq!(z.len(), CHUNKS);
        assert!(z.iter().all(|p| p.chars().count() <= CHUNK));
        let cjk: String = "项目截止日期推迟到六月。".repeat(300);
        assert!(chunks(&cjk)[0].ends_with('。'), "a Chinese sentence's end counts");
        // Their text again, each overlap once
        assert_eq!(rejoin(&c), sentences.trim());
        let zh: String = (0..400).map(|i| format!("第{i}项会议推迟到六月。")).collect();
        assert!(chunks(&zh).len() > 5 && rejoin(&chunks(&zh)) == zh);
        assert_eq!(rejoin(&["one two".into(), "three".into()]), "one two three", "no overlap: after a space");
    }

    #[test]
    fn chinese_japanese_and_thai_runs() {
        // A run whole, then its grams; Latin beside it as before
        assert_eq!(fts_text("我们明天去北京开会"), "我们明天去北京开会 我们 们明 明天 天去 去北 北京 京开 开会");
        assert_eq!(fts_text("東京都の会議資料"), "東京都の会議資料 東京 京都 都の の会 会議 議資 資料", "kanji and kana are one run");
        assert_eq!(fts_text("Q3会議資料v2.docx"), "q3 q 3 会議資料 会議 議資 資料 v2 v 2 docx");
        assert_eq!(fts_text("データベース設計"), "データベース設計 デー ータ タベ ベー ース ス設 設計");
        assert_eq!(fts_text("北京.txt"), "北京 txt", "a run of two is its own gram");
        // Thai: grams of its letters, never a mark (unicode61 ends a word at one)
        let thai = fts_text("ประชุมพรุ่งนี้ที่กรุงเทพ");
        assert_eq!(thai, "ประชุมพรุ่งนี้ที่กรุงเทพ ปร ระ ะช ชม มพ พร รง งน นท ทก กร รง งเ เท ทพ");
        assert!(thai.split(' ').skip(1).all(|g| g.chars().all(|c| script(c).is_some_and(|(_, mark)| !mark))));
        assert_eq!(fts_text("ไทย 中文"), "ไทย ไท ทย 中文", "scripts in runs of their own");
        // Latin, Cyrillic and Hangul as before
        assert_eq!(fts_text("Протокол встречи.pdf"), "протокол встречи pdf");
        assert_eq!(fts_text("회의 자료.hwp"), "회의 자료 hwp");
        assert!(!has_runs("Протокол 회의 report") && has_runs("会議") && has_runs("ก"));
        assert!(matches!(fts_body("The ferry leaves at 16:40"), Cow::Borrowed(_)));
        // The rest of a text keeps its words, each run with its grams after it
        assert_eq!(fts_body("会議は明日。Budget review"), "会議は明日 会議 議は は明 明日 。Budget review");
        assert_eq!(fts_body("北京。上海"), "北京。上海");
        assert_eq!(gram_runs("北京 and 東京都"), [vec!["北京".to_string()], vec!["東京".to_string(), "京都".to_string()]]);
        assert_eq!(stem("我们明天去北京开会"), None, "no stem: its grams find what's inside");
    }

    #[test]
    fn queries_with_runs() {
        assert_eq!(fts_query("北京").as_deref(), Some("\"北京\"*"));
        assert_eq!(fts_query("京").as_deref(), Some("\"京\"*"), "one letter: a prefix of grams");
        assert_eq!(fts_query("会議資料").as_deref(), Some("\"会議資料\"* OR \"会議 議資 資料\""));
        assert_eq!(fts_query("Q3会議資料v2").as_deref(), Some("\"q3\" OR \"会議資料\"* OR \"会議 議資 資料\" OR \"v2\""));
        assert_eq!(fts_query("budget 北京开会").as_deref(), Some("\"budget\"* OR \"budg\"* OR \"北京开会\"* OR \"北京 京开 开会\""));
        assert_eq!(fts_query("กรุงเทพ").as_deref(), Some("\"กรุงเทพ\"* OR \"กร รง งเ เท ทพ\""));
        assert_eq!(fts_query("พรุ่งนี้").as_deref(), Some("\"พรุ่งนี้\"* OR \"พร รง งน\""), "a run whole past its tone marks");
        // As before
        assert_eq!(fts_query("протокол встречи").as_deref(), Some("\"протокол\"* OR \"проток\"* OR \"встречи\"* OR \"встре\"*"));
        assert_eq!(fts_query("회의 자료").as_deref(), Some("\"회의\" OR \"자료\""));
        assert_eq!(fts_whole(&["北京开会".into(), "invoice".into()]).as_deref(), Some("\"北京开会\" OR \"北京 京开 开会\" OR \"invoice\""));
    }

    #[test]
    fn names_split_into_words() {
        assert_eq!(fts_text("MyReport2023_final.docx"), "myreport2023 my report 2023 final docx");
        assert_eq!(fts_text("HTTPServer-v2"), "httpserver http server v2 v 2");
        assert_eq!(fts_text("Reçu café électricien"), "reçu café électricien");
        assert_eq!(spaced("MyReport2023_final"), "My Report 2023 final");
        assert_eq!(spaced("rechnung-2024.03.05"), "rechnung 2024 03 05");
        assert_eq!(tokens("Überweisung, 2023!"), ["überweisung", "2023"]);
    }

    #[test]
    fn queries() {
        assert_eq!(fts_query("the invoice from the electrician").as_deref(), Some("\"invoice\"* OR \"invoi\"* OR \"electrician\"* OR \"electrici\"*"));
        assert_eq!(fts_query("CV 2023 cv").as_deref(), Some("\"cv\" OR \"2023\"*"));
        assert_eq!(fts_query("the \"a\" of"), None);
        assert_eq!(fts_query("Rechnung vom Elektriker").as_deref(), Some("\"rechnung\"* OR \"rechnu\"* OR \"vom\"* OR \"elektriker\"* OR \"elektrik\"*"));
        // Stems: a longer form finds the shorter word ("banker" → "bank"); a short word stays as it is
        assert_eq!(fts_query("projector banker cat").as_deref(), Some("\"projector\"* OR \"project\"* OR \"banker\"* OR \"bank\"* OR \"cat\"*"));
        assert_eq!(
            fts_query("invoice 202310 inv104523").as_deref(),
            Some("\"invoice\"* OR \"invoi\"* OR \"202310\"* OR \"inv104523\"*"),
            "no stem with digits"
        );
        assert_eq!(with_stems(vec!["banker".into(), "bank".into(), "2023ab".into(), "cv".into()]), ["banker", "bank", "2023ab", "cv"]);
        assert_eq!(with_stems(vec!["projector".into()]), ["projector", "project"]);
    }

    #[test]
    fn edit_distance() {
        let d = |a: &str, b: &str, max: usize| distance(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>(), max);
        assert_eq!(d("invioce", "invoice", 1), Some(1), "a swap is one edit");
        assert_eq!((d("recipe", "recipe", 1), d("recipt", "receipt", 1), d("japn", "japan", 1)), (Some(0), Some(1), Some(1)));
        assert_eq!((d("kitten", "sitting", 2), d("kitten", "sitting", 3)), (None, Some(3)));
        assert_eq!(d("ab", "abcd", 1), None, "lengths too far apart");
        // Characters, not bytes: Cyrillic, CJK, accents
        assert_eq!((d("клеинт", "клиент", 1), d("会议纪录", "会议记录", 1), d("café", "cafe", 1), d("café", "cafè", 1)), (Some(1), Some(1), Some(1), Some(1)));
    }

    #[test]
    fn typo_corrections() {
        let names = ["Invoice 4471.txt", "Consulting contract Acme.docx", "Протокол встречи.pdf", "résumé.pdf", "会议记录.docx", "export.csv"];
        let mut counts: Vec<(String, u32)> = names.iter().flat_map(|n| fts_text(n).split(' ').map(|w| (w.to_string(), 1)).collect::<Vec<_>>()).collect();
        counts.push(("report".into(), 5));
        let w = Words::new(counts);
        assert_eq!(w.count(), 18, "each word once (pdf is in two names; 会议记录's three grams)");
        assert_eq!(w.corrections("invioce"), ["invoice"]);
        assert_eq!(w.corrections("contrct"), ["contract"]);
        assert_eq!(w.corrections("consultnig"), ["consulting"], "a swap in a long word");
        assert_eq!(w.corrections("cnosultnig"), ["consulting"], "two edits from 8 characters");
        assert_eq!(w.corrections("cotnrcat"), ["contract"]);
        assert!(w.corrections("invocei").is_empty(), "two edits in a 7-letter word: too far");
        assert_eq!(w.corrections("протакол"), ["протокол"]);
        assert_eq!(w.corrections("rxport"), ["report", "export"], "the more common word first");
        // Words already in the index (or the start of one) change nothing
        for word in ["invoice", "invoic", "contract", "resume", "résumé", "встречи", "4471"] {
            assert!(w.corrections(word).is_empty(), "{word}");
        }
        assert!(w.corrections("inv4471").is_empty() && w.corrections("inv").is_empty() && w.corrections("from").is_empty(), "digits, short words, stop words");
        assert!(w.corrections("会议纪录").is_empty(), "a run is a phrase: its grams find it, no correction");
        assert_eq!(corrections(&w, "the invioce from the contrct invioce"), ["invoice", "contract"]);
        assert!(corrections(&Words::default(), "invioce").is_empty(), "no list: nothing");
        // A word only a file's text has is known, in any script, but a text's words are never offered as corrections
        let w = Words::new([("electrocian".to_string(), 1), ("клиенты".to_string(), 1)]).with_text([
            "electrician".to_string(),
            "клиент".to_string(),
            "invoices".to_string(),
        ]);
        assert!(w.corrections("electrician").is_empty() && w.corrections("electric").is_empty(), "in the text: no typo");
        assert!(w.corrections("клиент").is_empty());
        assert_eq!(w.corrections("electrocain"), ["electrocian"], "names still correct");
        assert!(w.corrections("invoicse").is_empty(), "a text's word is no correction");
        // A folder's name matches as a file's would: each word a word's start, any script; whole when it's the query
        let m = |name: &str, q: &str| {
            let (words, whole) = name_words(name);
            name_match(&words, &whole, &name_query(q))
        };
        assert_eq!(
            (m("Taxes", "taxes"), m("Taxes 2023", "tax"), m("ProjectNotes", "notes"), m("Cafés", "cafes")),
            (Some(true), Some(false), Some(false), Some(true))
        );
        assert_eq!((m("Договоры", "договор"), m("会议记录", "会议记录"), m("Backups", "the backups")), (Some(false), Some(true), Some(true)));
        assert_eq!((m("Taxes", "tax return"), m("Taxes", "the"), m("ab cd", "a")), (None, None, None), "every word, stop words aside, short ones whole");
        assert_eq!(fts_any(&["invoice".into(), "cv".into()]).as_deref(), Some("\"invoice\"* OR \"cv\""));
        assert_eq!(fts_whole(&["invoice".into(), "cv".into()]).as_deref(), Some("\"invoice\" OR \"cv\""), "the rest of the text by whole words");
        assert_eq!(fts_whole(&[]), None);
    }

    #[test]
    fn text_and_dates() {
        assert_eq!(clean("  Hello\n\n\tworld \u{0}! ", 100), "Hello world !");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(clean("ab cdef", 3), "ab");
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_709_596_800_000), "2024-03-05");
        assert_eq!(date(951_782_400_000), "2000-02-29");
        let d = doc_text("tax_return-2023", "Documents / Taxes", "PDF document", 1_709_596_800_000, "Income tax");
        assert_eq!(d, "tax return 2023\nfolder: Documents / Taxes\ntype: PDF document\nmodified 2024-03-05\nIncome tax");
        assert_eq!(folder_words("C:\\Users\\Me\\Documents\\Taxes", "c:\\users\\me"), "Documents / Taxes");
        assert_eq!(folder_words("D:\\Photos\\2023", "D:\\"), "Photos / 2023");
        assert_eq!(folder_words("C:\\Users\\Me", "C:\\Users\\Me"), "");
    }

    #[test]
    fn int8_vectors_keep_the_order() {
        let unit = |v: Vec<f32>| {
            let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            v.into_iter().map(|x| x / n).collect::<Vec<f32>>()
        };
        let q = unit(vec![0.3, -0.2, 0.9, 0.1]);
        let (a, b) = (unit(vec![0.31, -0.18, 0.88, 0.12]), unit(vec![-0.5, 0.4, 0.1, 0.7]));
        let (qq, qs) = quantize(&q);
        let (aq, as_) = quantize(&a);
        let (bq, bs) = quantize(&b);
        let cos = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p * q).sum::<f32>();
        let ca = dot_i8(&qq, &aq) as f32 * qs * as_;
        let cb = dot_i8(&qq, &bq) as f32 * qs * bs;
        assert!((ca - cos(&q, &a)).abs() < 0.02 && (cb - cos(&q, &b)).abs() < 0.02, "{ca} {cb}");
        assert!(ca > cb);
        assert_eq!(quantize(&[0.0, 0.0]), (vec![0, 0], 0.0));
        assert_eq!(quantize(&[0.5, -1.0]).0, [64, -127]);
    }

    // The reranker's text; how many it reads; its order kept within the filters' part and the
    // support rule
    #[test]
    fn reranking() {
        let snip = "x".repeat(400);
        let d = rerank_text("Invoice 4471.pdf", "Documents / Finance", "PDF document", 1_709_596_800_000, &snip);
        assert_eq!(d, format!("Invoice 4471.pdf\nfolder: Documents / Finance\ntype: PDF document, modified 2024-03-05\n{}", "x".repeat(150)));
        assert_eq!(rerank_text("a.jpg", "", "JPEG image", 0, ""), "a.jpg\nfolder: \ntype: JPEG image, modified 1970-01-01");
        assert_eq!(rerank_text("b.txt", "", "Text file", 0, &"é".repeat(200)).chars().filter(|&c| c == 'é').count(), 150, "characters, not bytes");
        assert_eq!([rerank_n(true, 999.0, 30), rerank_n(false, 41.0, 30), rerank_n(false, 10.0, 30), rerank_n(false, 140.0, 30)], [30, 12, 30, 10]);
        assert_eq!((rerank_n(false, 0.0, 30), rerank_n(false, 41.0, 4)), (10, 4), "never more than the list");
        let (no, flat) = ([false; 5], [2; 5]);
        assert_eq!(rerank_order(0, &no, &flat, &[0.1, 2.0, -1.0, 3.0, 2.0]), [3, 1, 4, 0, 2], "best first, ties in place");
        assert_eq!(rerank_order(2, &no, &flat, &[0.1, 2.0, -1.0, 3.0, 2.0]), [1, 0, 3, 4, 2], "the filters' part stays first");
        assert_eq!(
            rerank_order(0, &[true, false, false, false, false], &flat, &[9.0, 1.0, f32::NAN, 2.0, 0.0]),
            [3, 1, 4, 2, 0],
            "support last, NaN after the rest"
        );
        assert_eq!(rerank_order(0, &no[..2], &flat, &[1.0, 2.0, 3.0]), [1, 0], "only what both cover");
        assert_eq!(
            rerank_order(0, &no, &[2, 1, 2, 0, 1], &[9.0, 1.0, 8.0, 0.5, 2.0]),
            [3, 0, 2, 4, 1],
            "the name the query is first; names with its words in the reranker's order"
        );
        assert_eq!(rerank_order(0, &[false, true, false], &[2, 0, 2], &[1.0, 9.0, 2.0]), [2, 0, 1], "a support file still last");
        // "contract": Contractions.mp3 and contractor list.xlsx have the word; Arbeitsvertrag.pdf, the reranker's first, stays first
        assert_eq!(rerank_order(0, &no[..3], &[1, 1, 2], &[0.1, 0.2, 3.0]), [2, 1, 0]);
    }

    // "rename-me-ZQXFF0018" is the name of one file; meeting-notes.txt only starts with "me" (a short word is
    // matched whole)
    #[test]
    fn names_that_are_the_query() {
        let r = |name: &str, q: &str| name_rank(name, &name_query(q));
        assert_eq!(
            (r("rename-me-ZQXFF0018.txt", "rename-me-ZQXFF0018"), r("RENAME me zqxff0018.TXT", "rename-me-ZQXFF0018")),
            (0, 0),
            "any case, the extension aside"
        );
        assert_eq!(r("meeting-notes.txt", "rename-me-ZQXFF0018"), 2);
        assert_eq!((r("rename-me-ZQXFF0018 copy.txt", "rename-me-ZQXFF0018"), r("Budget 2025.csv", "budget")), (1, 1), "every word");
        assert_eq!((r("Budget 2025.csv", "budget 2025 csv"), r("notes", "notes"), r("Отчёт 2025.pdf", "отчёт 2025"), r("Cafés.docx", "cafes")), (0, 0, 0, 0));
        assert_eq!((r("Budget 2025.csv", "budget 2024"), r("x.txt", "")), (2, 2), "a word missing; no words");
    }

    #[test]
    fn rank_fusion() {
        // 7 is second in both lists: it beats 1, first in one list only
        let f = fuse(&[&[1, 7, 3], &[9, 7]], 60.0);
        assert_eq!(f[0].0, 7);
        assert_eq!(f.iter().map(|x| x.0).collect::<Vec<_>>(), [7, 1, 9, 3]);
        assert!(fuse(&[&[], &[]], 60.0).is_empty());
    }

    #[test]
    fn recency_and_usage() {
        let order = |f: &[(usize, f64)]| f.iter().map(|x| x.0).collect::<Vec<_>>();
        // Two copies of one name, one place apart, the older first: the newer (the newest found) wins; far apart, the
        // better match stays first
        let (near, far) = (fuse(&[&[1, 2, 3, 4]], 60.0), fuse(&[&[1, 3, 4, 5, 6, 7, 8, 2]], 60.0));
        let scores = |f: &[(i64, f64)]| f.iter().map(|x| x.1).collect::<Vec<_>>();
        let (flat, hit) = ([2; 8], [true; 8]);
        assert_eq!(order(&with_use(&scores(&near), &[10, 400, 300, 200], &[None; 4], &flat[..4], &hit[..4], 0.5)), [1, 0, 2, 3]);
        let far_m = [100, 50, 50, 50, 50, 50, 50, 200];
        assert_eq!(order(&with_use(&scores(&far), &far_m, &[None; 8], &flat, &hit, 0.5))[0], 0);
        // Used: most often first, then the latest; it lifts the oldest file over the newest
        let s = [0.03, 0.03, 0.03];
        assert_eq!(order(&with_use(&s, &[300, 200, 100], &[None, Some((1, 10)), Some((2, 5))], &flat[..3], &hit[..3], 0.5)), [2, 1, 0]);
        assert_eq!(order(&with_use(&s, &[300, 200, 100], &[None, Some((1, 10)), Some((1, 5))], &flat[..3], &hit[..3], 0.5)), [1, 2, 0]);
        // Never adds: the same files; alpha 0 keeps the order and the scores
        let w = with_use(&[0.5, 0.2, 0.1], &[1, 3, 2], &[None, Some((9, 9)), None], &flat[..3], &hit[..3], 0.0);
        assert_eq!(w, [(0, 0.5), (1, 0.2), (2, 0.1)]);
        assert!(with_use(&[], &[], &[], &[], &[], 0.5).is_empty());
        // A file found by meaning alone, opened often, stays just under a name with the query's words the match had
        // above it; a file with a word hit still rises
        let (s, m, used) = ([0.040, 0.039, 0.038, 0.037], [1, 1, 1, 1], [None, None, None, Some((4, 9))]);
        assert_eq!(order(&with_use(&s, &m, &used, &flat[..4], &hit[..4], 1.0)), [3, 0, 1, 2]);
        assert_eq!(order(&with_use(&s, &m, &used, &[2, 1, 2, 2], &[true, true, true, false], 1.0)), [0, 1, 3, 2]);
        assert_eq!(order(&with_use(&s, &m, &used, &[1, 2, 2, 2], &[true, true, true, false], 1.0)), [0, 3, 1, 2]);
        assert_eq!(order(&with_use(&s, &m, &used, &[2, 1, 2, 2], &hit[..4], 1.0)), [3, 0, 1, 2]);
        // After the reranker: alpha 0 is its order; a used file, or the newest next to the oldest, goes first; NaN
        // stays last; the filters' part still first
        let (no, flat, hit) = ([false; 4], [2; 4], [true; 4]);
        let r = [2.0, 1.9, 0.5, f32::NAN];
        let m = [1, 400, 300, 0];
        assert_eq!(rerank_order(0, &no, &flat, &rerank_with_use(&r, &m, &[None; 4], &flat, &hit, 0.0)), [0, 1, 2, 3]);
        assert_eq!(rerank_order(0, &no, &flat, &rerank_with_use(&r, &m, &[None; 4], &flat, &hit, 1.0)), [1, 0, 2, 3]);
        assert_eq!(rerank_order(0, &no, &flat, &rerank_with_use(&r, &[1, 2, 3, 4], &[None, Some((1, 9)), None, None], &flat, &hit, 0.5)), [1, 0, 2, 3]);
        assert_eq!(rerank_order(1, &no, &flat, &rerank_with_use(&r, &m, &[None; 4], &flat, &hit, 1.0)), [0, 1, 2, 3]);
        // A file opened four times, second by the reranker, never passes the one named the query, nor one with its
        // words when it has no word hit itself
        let (used, m) = ([None, Some((4, 9)), None, None], [9, 1, 2, 3]);
        assert_eq!(rerank_order(0, &no, &flat, &rerank_with_use(&r, &m, &used, &flat, &hit, 0.1))[0], 1, "use alone would lift it");
        assert_eq!(rerank_order(0, &no, &[0, 2, 2, 2], &rerank_with_use(&r, &m, &used, &[0, 2, 2, 2], &hit, 0.1)), [0, 1, 2, 3]);
        let (named, kw) = ([1, 2, 2, 2], [true, false, true, true]);
        assert_eq!(rerank_order(0, &no, &named, &rerank_with_use(&r, &m, &used, &named, &kw, 0.1)), [0, 1, 2, 3]);
        assert!(rerank_with_use(&[], &[], &[], &[], &[], 0.5).is_empty());
    }
}
