// How well a query names an app or a settings page, Windows-free and std only (it also builds alone: rustc --edition
// 2021 --test src/core/launcher/rank.rs). Tiers, best first: the whole name, a prefix of it, a prefix of its words, an
// alias (the same three, lower), the words' initials ("vsc"), close (a clear typo of the whole name or a word, higher
// the more of the name as written it is, or the query along the words from their starts: "vscode", "vscd"; just above
// the files), one typo (queries of 4+ letters,
// under the files). Case and diacritics are folded in any script; CJK and Hangul have no word breaks to go by, so a
// query in them found anywhere in the name counts as a word prefix, and gets no close match. A launch count adds a small
// boost that orders, never lifts a match over a line, nor a close one over a real one. A settings page's keywords score
// apart (keyword): a one-word query found only in them stays under the files.

// What goes above the files, and how many at most; under WEAK a match is dropped
pub const ABOVE_FILES: f32 = 0.7;
pub const MAX_ABOVE: usize = 4;
pub const WEAK: f32 = 0.6;

const EXACT: f32 = 1.0;
const PREFIX: f32 = 0.9; // + up to 0.05 for how much of the name the query covers
const WORD_PREFIX: f32 = 0.8;
const ALIAS: [f32; 3] = [0.78, 0.75, 0.72]; // an alias's exact, prefix, word prefix
const INITIALS: f32 = 0.71; // the last real match: anything under it is close or a typo
const CLOSE: f32 = ABOVE_FILES;
const CLOSER: f32 = 0.009; // a clear typo's + for how much of the name as written its word is (under INITIALS)
const KEYWORD: f32 = 0.65; // a settings page's keyword found by a one-word query: under the files
const TYPO: f32 = 0.62;

// One letter as search compares it: lowercase without its accent ("É" → "e", "ё" → "е"), a full-width form as ASCII;
// a combining mark is dropped. Some letters fold to two ("ß" → "ss").
fn fold_into(c: char, out: &mut String) {
    for c in c.to_lowercase() {
        let base = match c {
            '\u{300}'..='\u{36f}' => continue,
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ' | 'ả' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => {
                'a'
            }
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' | 'đ' | 'ð' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ĥ' | 'ħ' => 'h',
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ỉ' | 'ị' => 'i',
            'ĵ' => 'j',
            'ķ' => 'k',
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ọ' | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => {
                'o'
            }
            'ŕ' | 'ŗ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
            'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ụ' | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
            'ŵ' => 'w',
            'ý' | 'ÿ' | 'ŷ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            'ß' => {
                out.push_str("ss");
                continue;
            }
            'æ' => {
                out.push_str("ae");
                continue;
            }
            'œ' => {
                out.push_str("oe");
                continue;
            }
            'þ' => {
                out.push_str("th");
                continue;
            }
            'ё' => 'е',
            'ї' => 'і',
            'ά' => 'α',
            'έ' => 'ε',
            'ή' => 'η',
            'ί' | 'ϊ' | 'ΐ' => 'ι',
            'ό' => 'ο',
            'ύ' | 'ϋ' | 'ΰ' => 'υ',
            'ώ' => 'ω',
            'ς' => 'σ',
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c).to_ascii_lowercase(),
            c => c,
        };
        out.push(base);
    }
}

pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        fold_into(c, &mut out);
    }
    out
}

// Han, kana and Hangul: written without spaces between words
fn unspaced(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xac00..=0xd7af | 0x1100..=0x11ff | 0x3130..=0x318f | 0x20000..=0x2ffff)
}

// A name or query as compared: folded, its words (split at anything but letters and digits, and at a lower → upper
// step: "PowerToys" → power, toys), the words joined by one space and without it, their initials, and how long it is
// as written without spaces ("Notepad++": 9, its words 7)
pub struct Key {
    full: String,
    joined: String,
    words: Vec<String>,
    initials: String,
    unspaced: bool,
    len: usize,
}

impl Key {
    pub fn new(s: &str) -> Key {
        let mut words: Vec<String> = Vec::new();
        let mut word = String::new();
        let mut prev_lower = false;
        for c in s.chars() {
            if !c.is_alphanumeric() {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                prev_lower = false;
                continue;
            }
            if prev_lower && c.is_uppercase() && !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            prev_lower = c.is_lowercase();
            fold_into(c, &mut word);
        }
        if !word.is_empty() {
            words.push(word);
        }
        let initials = words.iter().filter_map(|w| w.chars().next()).collect();
        let len = s.chars().filter(|c| !c.is_whitespace()).count();
        Key { full: words.join(" "), joined: words.concat(), unspaced: words.iter().any(|w| w.chars().any(unspaced)), words, initials, len }
    }

    pub fn is_empty(&self) -> bool {
        self.full.is_empty()
    }
}

// Every query word starts a different word of the name, in any order
fn words_start(q: &Key, name: &Key) -> bool {
    let mut used = vec![false; name.words.len()];
    q.words.iter().all(|qw| {
        let at = name.words.iter().enumerate().position(|(i, w)| !used[i] && w.starts_with(qw.as_str()));
        at.map(|i| used[i] = true).is_some()
    })
}

// 0 exact, 1 prefix (with how much it covers), 2 word prefix; None: neither
fn direct(q: &Key, name: &Key) -> Option<(usize, f32)> {
    // "power toys" and "powertoys" are the same name
    if q.full == name.full || q.joined == name.joined {
        return Some((0, 1.0));
    }
    if name.full.starts_with(&q.full) || name.joined.starts_with(&q.joined) {
        return Some((1, q.joined.chars().count() as f32 / name.joined.chars().count() as f32));
    }
    if words_start(q, name) || (q.unspaced && name.joined.contains(&q.joined)) {
        return Some((2, 0.0));
    }
    None
}

// Optimal string alignment distance is at most 1 (one letter added, dropped, changed, or two swapped)
fn one_typo(a: &[char], b: &[char]) -> bool {
    let (n, m) = (a.len(), b.len());
    if n.abs_diff(m) > 1 {
        return false;
    }
    let first = (0..n.min(m)).find(|&i| a[i] != b[i]);
    let Some(i) = first else { return true };
    if n == m {
        return a[i + 1..] == b[i + 1..] || (i + 1 < n && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..]);
    }
    if n > m {
        a[i + 1..] == b[i..]
    } else {
        a[i..] == b[i + 1..]
    }
}

fn typo(q: &[char], name: &Key) -> bool {
    let full: Vec<char> = name.full.chars().collect();
    // the whole name, a word of it, or what's typed so far of it (a letter more or less)
    let start = |len: usize| full.len() >= len && one_typo(q, &full[..len]);
    one_typo(q, &full)
        || start(q.len())
        || start(q.len() + 1)
        || (q.len() > 1 && start(q.len() - 1))
        || name.words.iter().any(|w| one_typo(q, &w.chars().collect::<Vec<_>>()))
}

// One typo of the whole name or a word of it, both 5+ letters ("clock" isn't Lock screen); a changed letter only from 6
// ("print" isn't Paint). Some(how much of the name as written that is): "notpead" is all of Notepad, less of Notepad++
// and of Notepad Next
fn clear_typo(q: &[char], name: &Key) -> Option<f32> {
    let clear = |w: &[char]| {
        let swap = || {
            let (mut a, mut b) = (q.to_vec(), w.to_vec());
            a.sort_unstable();
            b.sort_unstable();
            a == b
        };
        w.len() >= 5 && one_typo(q, w) && (q.len() >= 6 || q.len() != w.len() || swap())
    };
    if q.len() < 5 {
        return None;
    }
    let full: Vec<char> = name.full.chars().collect();
    let words = name.words.iter().map(|w| w.chars().collect::<Vec<_>>()).filter(|w| clear(w)).map(|w| w.len());
    let part = if clear(&full) { Some(name.joined.chars().count()) } else { words.max() };
    part.map(|n| (n as f32 / name.len.max(1) as f32).min(1.0))
}

// The rest of the query along the words from words[w][at]: the next letter, one letter skipped (once), or the next
// word's first. single: two words aren't enough (a word before this one gave the query only its first letter, or the
// query has only 4)
fn along(q: &[char], words: &[Vec<char>], w: usize, at: usize, skipped: bool, single: bool) -> bool {
    let Some(&c) = q.first() else { return w >= 2 || (w == 1 && !single) };
    (words[w].get(at + 1) == Some(&c) && along(&q[1..], words, w, at + 1, skipped, single))
        || (!skipped && words[w].get(at + 2) == Some(&c) && along(&q[1..], words, w, at + 2, true, single))
        || (words.get(w + 1).is_some_and(|n| n[0] == c) && along(&q[1..], words, w + 1, 0, skipped, single || at == 0))
}

// The query's 4+ letters in order from the name's first letter, each word they reach from its start, at most one letter
// skipped inside a word: "vscode" (v·s·code), "vscd". Three words or more, or two that both give 2+ letters to a query of 5+
// ("ян·муз"; not "w·ord" → Windows Ordner, nor "co·de" → Connected Devices). Not for CJK or Hangul: no word starts to anchor at
fn fuzzy(q: &[char], name: &Key) -> bool {
    let words: Vec<Vec<char>> = name.words.iter().map(|w| w.chars().collect()).collect();
    !name.unspaced && q.len() >= 4 && words.len() >= 2 && words[0][0] == q[0] && along(&q[1..], &words, 0, 0, false, q.len() < 5)
}

// The query's score for an entry with this name and these aliases (0: no match)
pub fn score(q: &Key, name: &Key, aliases: &[Key]) -> f32 {
    if q.is_empty() || name.is_empty() {
        return 0.0;
    }
    match direct(q, name) {
        Some((0, _)) => return EXACT,
        Some((1, cover)) => return PREFIX + 0.05 * cover,
        Some(_) => return WORD_PREFIX,
        None => {}
    }
    let alias = aliases.iter().filter_map(|a| direct(q, a)).map(|(tier, _)| ALIAS[tier]).fold(0.0, f32::max);
    if alias > 0.0 {
        return alias;
    }
    let initials = q.words.len() == 1 && q.full.chars().count() >= 2 && !q.unspaced;
    if initials && name.words.len() >= 2 && name.initials.starts_with(&q.full) {
        return INITIALS;
    }
    let qc: Vec<char> = q.full.chars().collect();
    let names = || std::iter::once(name).chain(aliases);
    let joined: Vec<char> = q.joined.chars().collect();
    if !q.unspaced {
        // The clear typo of the most of a name first: "notpead" is Notepad (or an app with that name in another
        // language) before Notepad++
        if let Some(cover) = names().filter_map(|n| clear_typo(&qc, n)).reduce(f32::max) {
            return CLOSE + CLOSER * cover;
        }
        if names().any(|n| fuzzy(&joined, n)) {
            return CLOSE;
        }
    }
    if qc.len() >= 4 && names().any(|n| typo(&qc, n)) {
        return TYPO;
    }
    0.0
}

// A settings page's keywords (PowerToys': "Size", "Presentation", "Camera", "Night light", "ncpa.cpl") are what it's
// about, not names: a one-word query found in one ("size", "image", "camera") is under the files and other names'
// matches; a query of 2+ words scores as an alias would. No typos or close matches
pub fn keyword(q: &Key, keywords: &[Key]) -> f32 {
    match keywords.iter().filter_map(|k| direct(q, k)).map(|(tier, _)| tier).min() {
        Some(tier) if q.words.len() >= 2 => ALIAS[tier],
        Some(_) => KEYWORD,
        None => 0.0,
    }
}

// At most 0.04: orders matches of one tier, never more
pub fn boost(launches: u32) -> f32 {
    (0.01 * (1.0 + launches as f32).log2()).min(0.04)
}

// Matches as (score, launches, entry) → the ones above the files (≥ ABOVE_FILES, at most MAX_ABOVE) and the rest
// worth showing (≥ WEAK), each best first, real matches before close ones however often launched; a tie keeps the
// order given
pub fn pick<T>(matches: Vec<(f32, u32, T)>) -> (Vec<T>, Vec<T>) {
    let mut kept: Vec<(f32, f32, T)> = matches.into_iter().filter(|m| m.0 >= WEAK).map(|(s, n, t)| (s, s + boost(n), t)).collect();
    kept.sort_by(|a, b| (a.0 < INITIALS).cmp(&(b.0 < INITIALS)).then(b.1.total_cmp(&a.1)));
    let (mut above, mut rest) = (Vec::new(), Vec::new());
    for (s, _, t) in kept {
        if s >= ABOVE_FILES && above.len() < MAX_ABOVE {
            above.push(t);
        } else {
            rest.push(t);
        }
    }
    (above, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(q: &str, name: &str, aliases: &[&str]) -> f32 {
        let aliases: Vec<Key> = aliases.iter().map(|a| Key::new(a)).collect();
        score(&Key::new(q), &Key::new(name), &aliases)
    }

    // A clear typo of a whole name as written
    const WHOLE: f32 = CLOSE + CLOSER;

    #[test]
    fn folds_case_and_accents_in_any_script() {
        assert_eq!(fold("Éditeur Ä ß Œuvre"), "editeur a ss oeuvre");
        assert_eq!(fold("Ёлка ПРИВЕТ"), "елка привет");
        assert_eq!(fold("Ｃａｌｃ"), "calc", "full-width letters");
        assert_eq!(fold("e\u{301}"), "e", "a combining accent");
        assert_eq!(fold("Tiếng Việt"), "tieng viet");
        assert_eq!(fold("Ελληνικά"), "ελληνικα");
        assert_eq!(fold("記事本 메모장"), "記事本 메모장", "nothing to fold");
    }

    #[test]
    fn tiers_in_order() {
        let exact = s("calculator", "Calculator", &[]);
        let prefix = s("calc", "Calculator", &[]);
        let word = s("studio", "Visual Studio Code", &[]);
        let alias = s("calculator", "Rechner", &["Calculator"]);
        let initials = s("vsc", "Visual Studio Code", &[]);
        let close = s("calculatr", "Calculator", &[]);
        let typo = s("clac", "Calculator", &[]);
        assert!(
            exact > prefix && prefix > word && word > alias && alias > initials && initials > close && close > typo && typo > 0.0,
            "{exact} {prefix} {word} {alias} {initials} {close} {typo}"
        );
        assert_eq!(exact, 1.0);
        assert!(s("calculato", "Calculator", &[]) > prefix, "more of the name covered");
        assert!(prefix >= ABOVE_FILES && word >= ABOVE_FILES && alias >= ABOVE_FILES && initials >= ABOVE_FILES && close >= ABOVE_FILES);
        assert!((WEAK..ABOVE_FILES).contains(&typo), "a typo shows, under the files");
        assert_eq!(s("zebra", "Calculator", &[]), 0.0);
        assert_eq!(s("", "Calculator", &[]), 0.0);
    }

    #[test]
    fn words_and_aliases() {
        assert_eq!(s("code visual", "Visual Studio Code", &[]), WORD_PREFIX, "any order");
        assert_eq!(s("toys", "PowerToys", &[]), WORD_PREFIX, "a camelCase part");
        assert_eq!(s("powertoys", "PowerToys", &[]), EXACT);
        assert_eq!(s("power toys", "PowerToys", &[]), EXACT);
        assert_eq!(s("notepad", "Notepad++", &[]), EXACT, "punctuation isn't a word");
        assert_eq!(s("chrome", "Google Chrome", &["chrome"]), WORD_PREFIX, "the name's own match first");
        assert_eq!(s("winword", "Word", &["WINWORD"]), ALIAS[0], "an exe name");
        assert_eq!(s("cmd", "Eingabeaufforderung", &["Command Prompt", "cmd"]), ALIAS[0]);
        assert_eq!(s("comm", "Eingabeaufforderung", &["Command Prompt", "cmd"]), ALIAS[1]);
        assert_eq!(s("prompt", "Eingabeaufforderung", &["Command Prompt"]), ALIAS[2]);
        assert_eq!(s("ab", "Visual Studio Code", &[]), 0.0);
        assert_eq!(s("v", "Visual Studio Code", &[]), PREFIX + 0.05 / 16.0, "one letter is a prefix, not initials");
    }

    #[test]
    fn typos_from_four_letters() {
        // A clear one: the whole name or a word, 5+ letters; above the files
        assert_eq!(s("notpead", "Notepad", &[]), WHOLE, "two letters swapped");
        assert_eq!(s("noteapd", "Notepad", &[]), WHOLE);
        assert_eq!(s("notepd", "Notepad", &[]), WHOLE, "one dropped");
        assert_eq!(s("notepaad", "Notepad", &[]), WHOLE, "one added");
        assert_eq!(s("notepaf", "Notepad", &[]), WHOLE, "one changed, 7 letters");
        assert_eq!(s("blendr", "Blender 5.2", &[]), CLOSE + CLOSER * 0.7, "a word of it: 7 of its 10");
        assert_eq!(s("calculatro", "Rechner", &["Calculator"]), WHOLE, "an alias");
        const { assert!(WHOLE < INITIALS, "still close") };
        // The rest: under the files
        assert_eq!(s("ntoe", "Notepad", &[]), TYPO, "what's typed so far, swapped");
        assert_eq!(s("ntoepa", "Notepad", &[]), TYPO, "what's typed so far, 6 letters");
        assert_eq!(s("note", "Nope", &[]), TYPO, "four letters");
        assert_eq!(s("print", "Paint", &[]), TYPO, "a changed letter in five");
        assert_eq!(s("clock", "Lock screen", &[]), TYPO, "a word of four letters");
        assert_eq!(s("nte", "Notepad", &[]), 0.0, "under four letters");
        assert_eq!(s("pnt", "Paint", &[]), 0.0, "under four letters");
        assert_eq!(s("ntpad", "Notepad", &[]), 0.0, "two typos");
        assert!(one_typo(&['a', 'b'], &['b', 'a']) && one_typo(&['a'], &[]) && !one_typo(&['a', 'b', 'c'], &['c', 'b', 'a']));
    }

    // A clear typo of a whole name beats one of a longer name's word: Notepad before Notepad++ before Notepad Next, in
    // any script
    #[test]
    fn a_whole_names_typo_first() {
        let (notepad, plus, next) = (s("notpead", "Notepad", &[]), s("notpead", "Notepad++", &[]), s("notpead", "Notepad Next", &[]));
        assert!(notepad > plus && plus > next && next > CLOSE, "{notepad} {plus} {next}");
        assert_eq!(s("notpead", "Editor", &["Notepad"]), notepad, "an alias as written");
        let (bloknot, plus, pro) = (s("болкнот", "Блокнот", &[]), s("болкнот", "Блокнот++", &[]), s("болкнот", "Блокнот Про", &[]));
        assert!(bloknot > plus && plus > pro, "{bloknot} {plus} {pro}");
        let (above, _) = pick(vec![(s("notpead", "Notepad++", &[]), 0, "Notepad++"), (notepad, 0, "Notepad")]);
        assert_eq!(above, ["Notepad", "Notepad++"]);
    }

    #[test]
    fn along_the_words() {
        assert_eq!(s("vscode", "Visual Studio Code", &[]), CLOSE, "v·s·code");
        assert_eq!(s("vs code", "Visual Studio Code", &[]), CLOSE);
        assert_eq!(s("vscd", "Visual Studio Code", &[]), CLOSE, "a letter skipped in code");
        assert_eq!(s("visstuco", "Visual Studio Code", &[]), CLOSE);
        assert_eq!(s("comprompt", "Eingabeaufforderung", &["Command Prompt"]), CLOSE, "an alias");
        assert_eq!(s("powtoy", "PowerToys", &[]), CLOSE, "camelCase words");
        // Loose: not at all
        assert_eq!(s("vsce", "Visual Studio Code", &[]), 0.0, "two letters skipped");
        assert_eq!(s("vscdx", "Visual Studio Code", &[]), 0.0);
        assert_eq!(s("vstdcd", "Visual Studio Code", &[]), 0.0, "skipped twice");
        assert_eq!(s("stcode", "Visual Studio Code", &[]), 0.0, "not from the first word");
        assert_eq!(s("vicode", "Visual Studio Code", &[]), 0.0, "a word passed over");
        assert_eq!(s("word", "Windows Ordner", &[]), 0.0, "two words, the first gives one letter");
        assert_eq!(s("code", "Connected Devices", &[]), 0.0, "two words, four letters");
        assert_eq!(s("wifi", "Windows Firewall", &[]), 0.0);
        assert_eq!(s("note", "Windows Terminal", &[]), 0.0, "letters scattered mid-word");
        assert_eq!(s("note", "NVIDIA Control Panel", &[]), 0.0);
        assert_eq!(s("ntpd", "Notepad", &[]), 0.0, "one word");
        assert_eq!(s("vsd", "Visual Studio Code", &[]), 0.0, "under four letters");
        // A real match of another entry still comes first, however often the close one was started
        let (vscodium, code) = (s("vscod", "VSCodium", &[]), s("vscod", "Visual Studio Code", &[]));
        assert!(vscodium > PREFIX && code == CLOSE);
        let (above, _) = pick(vec![(code, 1000, "Visual Studio Code"), (vscodium, 0, "VSCodium")]);
        assert_eq!(above, ["VSCodium", "Visual Studio Code"]);
        assert!(s("vs", "Visual Studio Code", &[]) == INITIALS && s("vs", "VS Remote", &[]) > PREFIX, "initials under a prefix");
    }

    // A settings page's keywords: a one-word query under the files, one of 2+ words as an alias; nothing loose
    #[test]
    fn keywords_are_not_names() {
        let k = |q: &str, keywords: &[&str]| keyword(&Key::new(q), &keywords.iter().map(|k| Key::new(k)).collect::<Vec<_>>());
        let display = ["Transparency", "Size", "Night light", "Red eye"];
        assert_eq!(k("size", &display), KEYWORD, "whole, one word");
        assert_eq!(k("red", &display), KEYWORD, "a word of one");
        assert_eq!(k("tr", &display), KEYWORD, "a prefix");
        const { assert!(KEYWORD < ABOVE_FILES && KEYWORD >= WEAK && KEYWORD > TYPO) };
        assert_eq!(k("night light", &display), ALIAS[0]);
        assert_eq!(k("night li", &display), ALIAS[1]);
        assert_eq!(k("light night", &display), ALIAS[2]);
        assert_eq!(k("ncpa.cpl", &["ncpa.cpl"]), ALIAS[0], "a file name is two words");
        assert_eq!(k("calc", &["Caps Lock"]), 0.0, "no close match (c·a·l·c)");
        assert_eq!(k("sizes", &display), 0.0, "no typo");
        assert_eq!(k("камера", &["Camera"]), 0.0);
    }

    // Names as Windows shows them in the user's languages
    #[test]
    fn languages() {
        // Russian
        assert_eq!(s("блокнот", "Блокнот", &["Notepad"]), EXACT);
        assert!(s("блок", "Блокнот", &[]) > WORD_PREFIX);
        assert_eq!(s("параметры", "Параметры", &[]), EXACT);
        assert_eq!(s("ёлка", "Елка", &[]), EXACT, "ё is е");
        assert_eq!(s("калькулятр", "Калькулятор", &[]), WHOLE);
        assert_eq!(s("блкнот", "Блокнот", &[]), WHOLE, "one dropped");
        assert_eq!(s("болкнот", "Блокнот", &[]), WHOLE, "two swapped");
        assert_eq!(s("янмуз", "Яндекс Музыка", &[]), CLOSE, "ян·муз");
        assert_eq!(s("ямуз", "Яндекс Музыка", &[]), 0.0, "two words, the first gives one letter");
        assert_eq!(s("блнт", "Блокнот", &[]), 0.0);
        assert_eq!(s("notepad", "Блокнот", &["Notepad"]), ALIAS[0], "the English name on a Russian Windows");
        assert_eq!(s("пк", "Панель управления компьютером", &[]), 0.0, "initials need two words matched as initials, here: п, у, к");
        assert_eq!(s("пу", "Панель управления", &[]), INITIALS);
        // Indonesian
        assert_eq!(s("pengaturan", "Pengaturan", &[]), EXACT);
        assert_eq!(s("kalku", "Kalkulator", &[]), PREFIX + 0.05 * 0.5);
        assert_eq!(s("layar", "Pengaturan layar", &[]), WORD_PREFIX);
        assert_eq!(s("pengaturn", "Pengaturan", &[]), WHOLE);
        // Chinese: no word breaks, so anywhere in the name is a word prefix
        assert_eq!(s("记事本", "记事本", &["Notepad"]), EXACT);
        assert!(s("计算", "计算器", &[]) > WORD_PREFIX);
        assert_eq!(s("设置", "显示设置", &[]), WORD_PREFIX);
        assert_eq!(s("calculator", "计算器", &["Calculator"]), ALIAS[0]);
        assert_eq!(s("器计", "计算器", &[]), 0.0);
        assert_eq!(s("微信", "微信", &["WeChat"]), EXACT);
        assert_eq!(s("云音乐", "网易云音乐", &[]), WORD_PREFIX);
        assert_eq!(s("网乐", "网易云音乐", &[]), 0.0, "no letters-in-order match in CJK");
        assert_eq!(s("微", "网易云音乐", &[]), 0.0);
        assert_eq!(s("网易音乐", "网易云音乐", &[]), TYPO, "a typo in CJK stays under the files");
        assert_eq!(s("网易 云乐", "网易 云音乐", &[]), TYPO, "with words too, and no letters in order");
        // Korean
        assert_eq!(s("메모장", "메모장", &[]), EXACT);
        assert!(s("메모", "메모장", &[]) > WORD_PREFIX);
        assert_eq!(s("설정", "디스플레이 설정", &[]), WORD_PREFIX);
        assert_eq!(s("레이", "디스플레이 설정", &[]), WORD_PREFIX, "inside a word");
        assert_eq!(s("그림판", "그림판", &["Paint"]), EXACT);
        assert_eq!(s("디설", "디스플레이 설정", &[]), 0.0, "no letters-in-order match in Hangul");
    }

    #[test]
    fn picks_above_the_files() {
        let m = |s: f32, n: u32, t: &'static str| (s, n, t);
        let (above, rest) = pick(vec![m(0.8, 0, "word"), m(1.0, 0, "exact"), m(0.55, 0, "weak"), m(TYPO, 0, "typo"), m(0.9, 0, "prefix")]);
        assert_eq!(above, ["exact", "prefix", "word"]);
        assert_eq!(rest, ["typo"]);
        // At most four above; the fifth strong one comes after them
        let (above, rest) = pick((0..6).map(|i| m(0.9, 0, ["a", "b", "c", "d", "e", "f"][i])).collect());
        assert_eq!(above, ["a", "b", "c", "d"]);
        assert_eq!(rest, ["e", "f"]);
        // Launches order one tier and never lift a typo above the files
        let (above, rest) = pick(vec![m(0.9, 0, "never"), m(0.9, 20, "often"), m(TYPO, 1000, "typo")]);
        assert_eq!(above, ["often", "never"]);
        assert_eq!(rest, ["typo"]);
        assert!(boost(1_000_000) <= 0.04 && boost(0) == 0.0 && boost(3) > boost(1));
        let (above, _) = pick(vec![m(0.9, 1000, "prefix"), m(1.0, 0, "exact")]);
        assert_eq!(above, ["exact", "prefix"], "a boost stays within its tier");
        let (above, _) = pick(vec![m(CLOSE, 1000, "close"), m(INITIALS, 0, "initials")]);
        assert_eq!(above, ["initials", "close"], "a close match never over a real one");
    }
}
