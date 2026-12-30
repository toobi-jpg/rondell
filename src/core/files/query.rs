// What a file search's words ask for, rule-based like core/route (no model): file-kind words ("pdf", "slides"), time
// words ("yesterday", "last week", "in March", "March 2023") and a folder ("in Downloads", "on the desktop") become
// filters; filler ("find", "I made") goes; the rest is what search looks for. Conservative: a word is a filter only when
// it clearly is one ("word" alone, "may", "march" without "in" stay words), a year alone stays a word (a file named
// "lease 2023" was often saved in 2024), and files::found searches again without the filters when they leave nothing.
// Also the parts of a result's row in the bar (excerpt, marks, date, size). The words are English; in another language
// they stay search words.
// Std only and Windows-free: it also builds alone (rustc --edition 2021 --test src/core/files/query.rs).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Understood {
    pub words: String,      // what's left to look for ("": list the newest files the filters keep)
    pub kinds: Vec<String>, // rules::KINDS
    pub ext: Vec<String>,   // lowercase, no dot
    pub after: Option<i64>, // ms since 1970
    pub before: Option<i64>,
    pub place: Option<Place>,
    pub said: Vec<String>, // what became a filter, for Try it ("PDF", "Last week", "In Downloads")
    pub ops: Ops,          // the search syntax's (ops): what every search of the query keeps
    pub typed: String,     // the query as typed without the syntax (what the query as typed searches)
    pub year: Option<i64>, // a year among the words: a date filter unless a name found has it (files::found)
}

impl Understood {
    pub fn filtered(&self) -> bool {
        !self.kinds.is_empty() || !self.ext.is_empty() || self.after.is_some() || self.before.is_some() || self.place.is_some()
    }
}

// The search syntax beside the words, exact where the words are guessed: ext:pdf (ext:jpg,png), wildcards in a name
// (report*, IMG_????), -word, "a phrase", a size (>10mb, <500kb, size:>1gb)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ops {
    pub ext: Vec<String>,      // lowercase, no dot
    pub names: Vec<String>,    // lowercase globs, matched against the whole name or the name without its extension
    pub not: Vec<String>,      // files with one of these words are left out (lowercase)
    pub phrases: Vec<String>,  // these words in this order (lowercase)
    pub min_size: Option<i64>, // bytes
    pub max_size: Option<i64>,
}

impl Ops {
    pub fn any(&self) -> bool {
        !self.ext.is_empty() || !self.names.is_empty() || !self.not.is_empty() || !self.phrases.is_empty() || self.min_size.is_some() || self.max_size.is_some()
    }
}

// A size: >10mb, <500kb, >=1.5gb (after size: the unit may go: bytes); (at least, at most) in bytes
fn size_op(s: &str, bare: bool) -> Option<(Option<i64>, Option<i64>)> {
    let (min, rest) = match s.strip_prefix(">=").or(s.strip_prefix('>')) {
        Some(r) => (true, r),
        None => (false, s.strip_prefix("<=").or(s.strip_prefix('<'))?),
    };
    let cut = rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(rest.len());
    let n: f64 = rest[..cut].replace(',', ".").parse().ok()?;
    let unit: i64 = match &rest[cut..] {
        "" if bare => 1,
        "b" => 1,
        "k" | "kb" => 1 << 10,
        "m" | "mb" => 1 << 20,
        "g" | "gb" => 1 << 30,
        "t" | "tb" => 1 << 40,
        _ => return None,
    };
    let bytes = (n * unit as f64) as i64;
    Some(if min { (Some(bytes), None) } else { (None, Some(bytes)) })
}

// A name's wildcards: any *, or a ? that isn't only a question's end ("where is it?" stays words)
fn wild(w: &str) -> bool {
    w.contains('*') || w.trim_end_matches('?').contains('?') || w.matches('?').count() >= 2
}

// The query's search syntax and the rest: a phrase's words without its quotes, no operator. The rest is all the
// natural-language parse, the embedder and the translation ever get.
pub fn ops(query: &str) -> (Ops, String) {
    let mut o = Ops::default();
    let mut rest: Vec<String> = Vec::new();
    // Every second part is quoted (an unclosed quote runs to the end); straight and curly quotes
    for (i, part) in query.split(['"', '“', '”']).enumerate() {
        if i % 2 == 1 {
            let p = part.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
            if !p.is_empty() {
                rest.push(p.clone());
                o.phrases.push(p);
            }
            continue;
        }
        for w in part.split_whitespace() {
            let l = w.to_lowercase();
            if let Some(list) = l.strip_prefix("ext:") {
                for e in list
                    .split(',')
                    .map(|e| e.trim_start_matches("*.").trim_start_matches('.'))
                    .filter(|e| !e.is_empty() && e.chars().all(char::is_alphanumeric))
                {
                    if !o.ext.iter().any(|x| x == e) {
                        o.ext.push(e.to_string());
                    }
                }
            } else if let Some((min, max)) = l.strip_prefix("size:").map_or_else(|| size_op(&l, false), |s| size_op(s, true)) {
                o.min_size = min.or(o.min_size);
                o.max_size = max.or(o.max_size);
            } else if let Some(word) = l.strip_prefix('-').filter(|r| r.chars().next().is_some_and(char::is_alphanumeric)) {
                o.not.push(word.to_string());
            } else if wild(&l) {
                o.names.push(l);
            } else {
                rest.push(w.to_string());
            }
        }
    }
    (o, rest.join(" "))
}

// A year's span in local days: its first January to the next one's
pub fn year_span(clock: Clock, y: i64) -> (Option<i64>, Option<i64>) {
    (Some(clock.month_start(y, 1)), Some(clock.month_start(y + 1, 1)))
}

// Now as UTC ms and the local time's offset from it now (ms), and the offset at a local time (ms as if UTC): days start
// at local midnight, each at its own offset (a range across a change to or from summer time stays on midnight)
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub now: i64,
    pub offset: i64,
    pub offset_at: fn(i64) -> i64,
}

const DAY: i64 = 86_400_000;

// (phrases, kinds, extensions, what the page calls it, the word stays a search word too)
type KindWords = (&'static [&'static str], &'static [&'static str], &'static [&'static str], &'static str, bool);

const KIND_WORDS: [KindWords; 15] = [
    (&["pdf", "pdfs"], &[], &["pdf"], "PDF", false),
    (&["word document", "word documents", "word doc", "word docs", "word file", "word files", "docx"], &[], &["doc", "docx"], "Word", false),
    (&["excel", "xlsx"], &[], &["xls", "xlsx", "xlsm"], "Excel", false),
    (&["spreadsheet", "spreadsheets"], &["spreadsheet"], &[], "Spreadsheet", false),
    (&["slides", "slide deck", "slideshow", "presentation", "presentations", "powerpoint", "pptx"], &["presentation"], &[], "Slides", false),
    (&["photo", "photos", "picture", "pictures", "pic", "pics", "image", "images"], &["image"], &[], "Image", false),
    // Names often say it: it stays a search word
    (&["screenshot", "screenshots"], &["image"], &[], "Image", true),
    (&["video", "videos", "mp4"], &["video"], &[], "Video", false),
    (&["audio", "mp3"], &["audio"], &[], "Audio", false),
    (&["source code", "script", "scripts"], &["code"], &[], "Code", false),
    (&["zip"], &["archive"], &[], "Archive", false),
    (&["3d model", "3d models"], &["3d"], &[], "3D model", false),
    // Not "font" alone: "the font size settings"
    (&["font file", "font files"], &["font"], &[], "Font", false),
    (&["text file", "text files", "txt"], &["text"], &[], "Text", false),
    // A document can be a PDF, Word, OpenDocument or plain text
    (&["document", "documents"], &["document", "text"], &[], "Document", false),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Period {
    Today,
    Yesterday,
    ThisWeek,
    LastWeek,
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
    Recent,
}

const PERIODS: [(&[&str], Period, &str); 9] = [
    (&["today"], Period::Today, "Today"),
    (&["yesterday"], Period::Yesterday, "Yesterday"),
    (&["this week"], Period::ThisWeek, "This week"),
    (&["last week"], Period::LastWeek, "Last week"),
    (&["this month"], Period::ThisMonth, "This month"),
    (&["last month"], Period::LastMonth, "Last month"),
    (&["this year"], Period::ThisYear, "This year"),
    (&["last year"], Period::LastYear, "Last year"),
    (&["recent", "recently"], Period::Recent, "Recent"),
];

// A recent file: changed in the last 30 days
const RECENT_DAYS: i64 = 30;

const MONTHS: [(&str, &str); 12] = [
    ("january", "January"),
    ("february", "February"),
    ("march", "March"),
    ("april", "April"),
    ("may", "May"),
    ("june", "June"),
    ("july", "July"),
    ("august", "August"),
    ("september", "September"),
    ("october", "October"),
    ("november", "November"),
    ("december", "December"),
];

// Before a folder ("in Downloads") or a month ("in March": "I may" isn't May)
const PREPS: [&str; 4] = ["in", "on", "from", "during"];
const OWNERS: [&str; 2] = ["my", "the"];

const PLACES: [(&[&str], Place, &str); 6] = [
    (&["downloads", "download"], Place::Downloads, "In Downloads"),
    (&["desktop"], Place::Desktop, "On the desktop"),
    (&["documents"], Place::Documents, "In Documents"),
    (&["pictures"], Place::Pictures, "In Pictures"),
    (&["music"], Place::Music, "In Music"),
    (&["videos"], Place::Videos, "In Videos"),
];

// Between kinds in a list
const LIST_WORDS: [&str; 2] = ["and", "or"];

// What may follow a kind, time or folder word for it to be a filter: the query's end, another filter, or one of these.
// Any other word makes it part of a name ("video call notes", "zip code", "the music lesson", "today show").
const CONNECTORS: [&str; 23] =
    ["in", "on", "from", "during", "of", "for", "to", "with", "about", "by", "at", "that", "which", "the", "a", "an", "my", "our", "i", "we", "s", "and", "or"];

// Words that ask, not what's looked for (rank.rs's stop words among them)
const FILLER: [&str; 45] = [
    "find",
    "show",
    "me",
    "where",
    "is",
    "was",
    "were",
    "are",
    "that",
    "which",
    "and",
    "or",
    "s",
    "made",
    "make",
    "created",
    "create",
    "wrote",
    "written",
    "saved",
    "downloaded",
    "got",
    "sent",
    "received",
    "edited",
    "worked",
    "about",
    "i",
    "we",
    "the",
    "a",
    "an",
    "my",
    "our",
    "some",
    "of",
    "for",
    "from",
    "in",
    "on",
    "to",
    "with",
    "during",
    "file",
    "files",
];

// Lowercase words (letters and digits)
fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

// How many tokens a phrase ("word document") takes at i, or 0
fn at(t: &[String], i: usize, phrase: &str) -> usize {
    let p: Vec<&str> = phrase.split(' ').collect();
    if t.len() >= i + p.len() && p.iter().zip(&t[i..]).all(|(a, b)| a == b) {
        p.len()
    } else {
        0
    }
}

// The longest of the phrases at i: (its length, which)
fn longest(t: &[String], i: usize, phrases: &[&str]) -> usize {
    phrases.iter().map(|p| at(t, i, p)).max().unwrap_or(0)
}

fn year(w: &str) -> Option<i64> {
    w.parse::<i64>().ok().filter(|y| w.len() == 4 && (1970..=2100).contains(y))
}

fn month_at(t: &[String], i: usize) -> bool {
    t.get(i).is_some_and(|w| MONTHS.iter().any(|&(m, _)| w == m)) && t.get(i + 1).is_some_and(|w| year(w).is_some())
}

// A filter word or phrase that ends before j stands alone: nothing follows, or a connector, or another filter
fn alone(t: &[String], j: usize) -> bool {
    let Some(w) = t.get(j) else { return true };
    CONNECTORS.contains(&w.as_str()) || KIND_WORDS.iter().any(|k| longest(t, j, k.0) > 0) || PERIODS.iter().any(|p| longest(t, j, p.0) > 0) || month_at(t, j)
}

// --- Dates (local days, Howard Hinnant's algorithms) ---

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

// A date and time as ms since 1970 (as if UTC)
pub fn civil_ms(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    days_from_civil(y, mo, d) * DAY + ((h * 60 + mi) * 60 + s) * 1000
}

// civil_ms's other way: (year, month, day, hour, minute, second)
pub fn civil(ms: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (y, m, d) = civil_from_days(ms.div_euclid(DAY));
    let s = ms.rem_euclid(DAY) / 1000;
    (y, m, d, s / 3600, s / 60 % 60, s % 60)
}

impl Clock {
    fn today(&self) -> i64 {
        (self.now + self.offset).div_euclid(DAY)
    }

    // Local midnight of a day, as UTC ms
    fn start(&self, day: i64) -> i64 {
        day * DAY - (self.offset_at)(day * DAY)
    }

    fn month_start(&self, y: i64, m: i64) -> i64 {
        let (y, m) = if m > 12 {
            (y + 1, m - 12)
        } else if m < 1 {
            (y - 1, m + 12)
        } else {
            (y, m)
        };
        self.start(days_from_civil(y, m, 1))
    }

    fn period(&self, p: Period) -> (Option<i64>, Option<i64>) {
        let today = self.today();
        let (y, m, _) = civil_from_days(today);
        let monday = today - (today + 3).rem_euclid(7); // 1970-01-01 was a Thursday
        let span = |a: i64, b: Option<i64>| (Some(a), b);
        match p {
            Period::Today => span(self.start(today), None),
            Period::Yesterday => span(self.start(today - 1), Some(self.start(today))),
            Period::ThisWeek => span(self.start(monday), None),
            Period::LastWeek => span(self.start(monday - 7), Some(self.start(monday))),
            Period::ThisMonth => span(self.month_start(y, m), None),
            Period::LastMonth => span(self.month_start(y, m - 1), Some(self.month_start(y, m))),
            Period::ThisYear => span(self.month_start(y, 1), None),
            Period::LastYear => span(self.month_start(y - 1, 1), Some(self.month_start(y, 1))),
            Period::Recent => span(self.now - RECENT_DAYS * DAY, None),
        }
    }

    // A month (1-12) in a year, or the last one by that name (this month counts)
    fn month(&self, m: i64, y: Option<i64>) -> (Option<i64>, Option<i64>) {
        let (ty, tm, _) = civil_from_days(self.today());
        let y = y.unwrap_or(if m <= tm { ty } else { ty - 1 });
        (Some(self.month_start(y, m)), Some(self.month_start(y, m + 1)))
    }
}

pub fn understand(query: &str, clock: Clock) -> Understood {
    let (ops, typed) = ops(query);
    let t = tokens(&typed);
    let mut u = Understood { ops, typed, ..Default::default() };
    let mut words: Vec<&str> = Vec::new();
    let said = |u: &mut Understood, s: &str| {
        if !u.said.iter().any(|x| x == s) {
            u.said.push(s.to_string());
        }
    };
    let exts: Vec<String> = u.ops.ext.iter().map(|e| format!(".{e}")).collect();
    for s in exts.into_iter().chain(u.ops.min_size.map(|b| format!("> {}", size(b)))).chain(u.ops.max_size.map(|b| format!("< {}", size(b)))) {
        said(&mut u, &s);
    }
    let mut i = 0;
    while i < t.len() {
        let prep = PREPS.contains(&t[i].as_str());
        // A folder: "in (my) Downloads (folder)"
        if prep && u.place.is_none() {
            let mut j = i + 1;
            if t.get(j).is_some_and(|w| OWNERS.contains(&w.as_str())) {
                j += 1;
            }
            if let Some((n, place, label)) = PLACES.iter().map(|(p, place, label)| (longest(&t, j, p), *place, *label)).find(|x| x.0 > 0) {
                j += n;
                if t.get(j).is_some_and(|w| w == "folder") {
                    j += 1;
                }
                if alone(&t, j) {
                    u.place = Some(place);
                    said(&mut u, label);
                    i = j;
                    continue;
                }
            }
        }
        // A month: "in March", "in March 2023", "March 2023"
        let prep = usize::from(prep);
        let month = |w: &String| MONTHS.iter().position(|&(m, _)| w == m);
        if let Some(m) = t.get(i + prep).and_then(month) {
            let y = t.get(i + prep + 1).and_then(|w| year(w));
            let end = i + prep + 1 + usize::from(y.is_some());
            if (prep == 1 || y.is_some()) && u.after.is_none() && alone(&t, end) {
                (u.after, u.before) = clock.month(m as i64 + 1, y);
                let label = MONTHS[m].1;
                said(&mut u, &y.map_or(label.to_string(), |y| format!("{label} {y}")));
                i = end;
                continue;
            }
        }
        // A period: "yesterday", "last week"
        if let Some((n, p, label)) = PERIODS.iter().map(|(ph, p, label)| (longest(&t, i, ph), *p, *label)).find(|x| x.0 > 0 && alone(&t, i + x.0)) {
            if u.after.is_none() {
                (u.after, u.before) = clock.period(p);
                said(&mut u, label);
            }
            i += n;
            continue;
        }
        // A kind of file: "pdf", "word document". Another one only in a list ("excel or pdf"): in "the
        // script that renames photos" the photos are what the script is about.
        let listed = u.kinds.is_empty() && u.ext.is_empty() || i > 0 && LIST_WORDS.contains(&t[i - 1].as_str());
        let kind = KIND_WORDS.iter().map(|k| (longest(&t, i, k.0), k)).filter(|x| x.0 > 0).max_by_key(|x| x.0).filter(|x| listed && alone(&t, i + x.0));
        if let Some((n, k)) = kind {
            let (_, kinds, ext, label, keep) = k;
            for (list, add) in [(&mut u.kinds, kinds), (&mut u.ext, ext)] {
                for s in add.iter() {
                    if !list.iter().any(|x| x == s) {
                        list.push(s.to_string());
                    }
                }
            }
            said(&mut u, label);
            if *keep {
                words.extend(t[i..i + n].iter().map(String::as_str));
            }
            i += n;
            continue;
        }
        if !FILLER.contains(&t[i].as_str()) {
            words.push(&t[i]);
        }
        i += 1;
    }
    // A year left among the words (a month's was taken with it): a date filter only if no name found has it
    if u.after.is_none() {
        u.year = words.iter().find_map(|w| year(w));
    }
    u.words = words.join(" ");
    u
}

// The words a result's row marks where its name or text has them (no filler, two letters or more)
pub fn terms(words: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tokens(words) {
        if t.chars().count() >= 2 && !FILLER.contains(&t.as_str()) && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

// Where a file is, for its row: its folder under the home folder ("Documents › Taxes"; the home folder itself
// "Home folder"), else the whole path the same way ("D: › Photos")
pub fn folder_label(folder: &str, home: Option<&str>) -> String {
    let rel = home
        .map(|h| h.trim_end_matches('\\'))
        .and_then(|h| folder.get(..h.len()).filter(|head| head.eq_ignore_ascii_case(h)).map(|_| &folder[h.len()..]))
        .filter(|r| r.is_empty() || r.starts_with('\\'));
    let parts: Vec<&str> = rel.unwrap_or(folder).split('\\').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() && rel.is_some() {
        return "Home folder".into();
    }
    // A share: \\server\share
    let lead = if rel.is_none() && folder.starts_with("\\\\") { "\\\\" } else { "" };
    format!("{lead}{}", parts.join(" › "))
}

// The words of a name or snippet line to mark: each word (letters and digits) that starts with one of the terms, folded
// as the index folds them ("cafe" marks "café"), as (the text before it, the word)
pub fn marks(text: &str, terms: &[String]) -> Vec<(String, String)> {
    let terms: Vec<Vec<char>> = terms.iter().map(|t| folded(t)).filter(|t| t.len() >= 2).collect();
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices().chain(Some((text.len(), ' '))) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                let word = &text[s..i];
                if terms.iter().any(|t| folded(word).starts_with(t)) {
                    out.push((text[..s].to_string(), word.to_string()));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

const MONTHS_SHORT: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

// When a file changed, as its row says it: "Today 09:12", "3 Oct", "3 Oct 2025" (local time)
pub fn when(mtime: i64, clock: Clock) -> String {
    let local = mtime + (clock.offset_at)(mtime + clock.offset);
    let (y, m, d, h, mi, _) = civil(local);
    let (ty, _, _) = civil_from_days(clock.today());
    if local.div_euclid(DAY) == clock.today() {
        format!("Today {h:02}:{mi:02}")
    } else if y == ty {
        format!("{d} {}", MONTHS_SHORT[(m - 1) as usize])
    } else {
        format!("{d} {} {y}", MONTHS_SHORT[(m - 1) as usize])
    }
}

// When a picture was taken, in its preview: "14 Aug 2026, 20:41" (local)
pub fn taken(ms: i64, clock: Clock) -> String {
    let local = ms + (clock.offset_at)(ms + clock.offset);
    let (y, m, d, h, mi, _) = civil(local);
    format!("{d} {} {y}, {h:02}:{mi:02}", MONTHS_SHORT[(m - 1) as usize])
}

// "512 B", "184 KB", "3.1 MB", "1.2 GB"
pub fn size(bytes: i64) -> String {
    let b = bytes.max(0);
    let f = b as f64;
    if b < 1024 {
        format!("{b} B")
    } else if b < 1_048_576 {
        format!("{} KB", (f / 1024.0).round())
    } else if b < 1_073_741_824 {
        format!("{:.1} MB", f / 1_048_576.0)
    } else {
        format!("{:.1} GB", f / 1_073_741_824.0)
    }
}

// Diacritics folded as FTS5's remove_diacritics does for Latin letters ("café" → "cafe"), for finding a word in a snippet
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

fn folded(s: &str) -> Vec<char> {
    s.chars().flat_map(char::to_lowercase).map(fold).collect()
}

// How many words before the first matched one an excerpt starts: a row shows only an excerpt's first words after its
// folder, date and size, so the match must be among them
const LEAD_WORDS: usize = 2;

// Where an excerpt for a match at `at` starts: up to LEAD_WORDS words before it within `room` characters, never back
// past a sentence's or line's end
fn lead_in(chars: &[char], at: usize, room: usize) -> usize {
    let end = |i: usize| {
        matches!(chars[i], '\n' | '\r' | '。' | '！' | '？') || (matches!(chars[i], '.' | '!' | '?') && chars.get(i + 1).is_some_and(|c| c.is_whitespace()))
    };
    let mut from = at;
    for _ in 0..LEAD_WORDS {
        let mut k = from;
        while k > 0 && !chars[k - 1].is_alphanumeric() {
            if end(k - 1) {
                return from;
            }
            k -= 1;
        }
        while k > 0 && chars[k - 1].is_alphanumeric() {
            k -= 1;
        }
        if k == from || at - k > room {
            break;
        }
        from = k;
    }
    from
}

// The snippet's part to show (at most max characters): from a few words before the first word that starts with one of
// the terms (lead_in), else its start; "…" where it's cut
pub fn excerpt(snippet: &str, terms: &[String], max: usize) -> String {
    let chars: Vec<char> = snippet.chars().collect();
    let low = folded(snippet);
    // folded() keeps one char per char for these letters; anything that grows when lowercased gives up on the position
    let at = if low.len() == chars.len() {
        let starts = |k: usize| k == 0 || !low[k - 1].is_alphanumeric();
        let terms: Vec<Vec<char>> = terms.iter().map(|t| folded(t)).filter(|t| t.len() >= 2).collect();
        (0..low.len()).find(|&k| starts(k) && terms.iter().any(|t| low[k..].starts_with(t)))
    } else {
        None
    };
    let from = at.map_or(0, |k| lead_in(&chars, k, max / 5));
    let to = (from + max).min(chars.len());
    // Nor at its end
    let mut to = to;
    if to < chars.len() && chars[to].is_alphanumeric() {
        if let Some(sp) = (from + max / 2..to).rev().find(|&k| chars[k].is_whitespace()) {
            to = sp;
        }
    }
    let mut out: String = chars[from..to].iter().collect::<String>().trim().to_string();
    if from > 0 {
        out.insert(0, '…');
    }
    if to < chars.len() {
        out.push('…');
    }
    out
}

// How many words of a text start with one of the terms (as excerpt matches them)
pub fn count_terms(text: &str, terms: &[String]) -> usize {
    let low = folded(text);
    let terms: Vec<Vec<char>> = terms.iter().map(|t| folded(t)).filter(|t| t.len() >= 2).collect();
    (0..low.len()).filter(|&k| (k == 0 || !low[k - 1].is_alphanumeric()) && terms.iter().any(|t| low[k..].starts_with(t))).count()
}

// The part of a long text (at most max characters) around the first word a term starts; None: no such word
pub fn window_of(text: &str, terms: &[String], max: usize) -> Option<String> {
    let e = excerpt(text, terms, max);
    (count_terms(&e, terms) > 0).then(|| e.trim_matches('…').to_string())
}

// A path typed in the bar (files::browse lists its folder): the folder and the start of a name in it ("C:\Us" → "C:\",
// "Us"). A drive's (C:\), the home folder's (~\), an environment variable's (%USERPROFILE%\) or a share's
// (\\server\share\), with \ or /. None: not a path, `~` without a home, an unknown variable, a server without its share.
pub fn path_query(q: &str, home: Option<&str>, env: impl Fn(&str) -> Option<String>) -> Option<(String, String)> {
    let q = q.replace('/', "\\");
    let full = if let Some(rest) = q.strip_prefix("~\\") {
        format!("{}\\{rest}", home?.trim_end_matches('\\'))
    } else if let Some((var, rest)) = q.strip_prefix('%').and_then(|r| r.split_once('%')) {
        format!("{}\\{}", env(var).filter(|v| !v.is_empty())?.trim_end_matches('\\'), rest.strip_prefix('\\')?)
    } else if let Some(rest) = q.strip_prefix("\\\\") {
        let mut parts = rest.splitn(3, '\\');
        let (server, share, _) = (parts.next()?, parts.next()?, parts.next()?);
        if server.is_empty() || share.is_empty() {
            return None;
        }
        q.clone()
    } else {
        let b = q.as_bytes();
        (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\').then(|| q.clone())?
    };
    let (dir, start) = full.rsplit_once('\\')?;
    let dir = if dir.ends_with(':') { format!("{dir}\\") } else { dir.to_string() };
    Some((dir, start.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Paths browse from a drive, the home folder, a variable or a share, with either slash; other text is a search
    #[test]
    fn typed_paths() {
        let env = |v: &str| (v == "USERPROFILE").then(|| r"C:\Users\Аня".to_string());
        let p = |q: &str| path_query(q, Some(r"C:\Users\Аня\"), env);
        let s = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!((p(r"C:\"), p("d:/"), p(r"C:\Us"), p(r"C:\Users\Аня\Docu")), (s(r"C:\", ""), s(r"d:\", ""), s(r"C:\", "Us"), s(r"C:\Users\Аня", "Docu")));
        assert_eq!(
            (p(r"~\"), p("~/写真"), p(r"%USERPROFILE%\Desktop\"), p("%USERPROFILE%")),
            (s(r"C:\Users\Аня", ""), s(r"C:\Users\Аня", "写真"), s(r"C:\Users\Аня\Desktop", ""), None)
        );
        assert_eq!((p(r"\\nas\photos\"), p(r"\\nas\photos\2024\ki")), (s(r"\\nas\photos", ""), s(r"\\nas\photos\2024", "ki")));
        assert_eq!(
            (p(r"\\nas\"), p(r"\\nas\photos"), p("C:"), p("c:report"), p("tax 2023"), p("~"), p(r"%NOPE%\")),
            (None, None, None, None, None, None, None)
        );
        assert_eq!(path_query(r"~\", None, env), None, "no home");
    }

    #[test]
    fn where_the_terms_are() {
        let terms = vec!["ferry".to_string(), "16".to_string()];
        assert_eq!(count_terms("The Ferry leaves at 16:40; ferries too.", &terms), 2, "word starts only, any case");
        let long = format!("{} The ferry leaves at 16:40. {}", "word ".repeat(400), "more ".repeat(400));
        let w = window_of(&long, &terms, 200).unwrap();
        assert!(w.contains("ferry leaves") && w.chars().count() <= 200 && !w.starts_with('…'), "{w}");
        assert_eq!(window_of(&long, &["boat".to_string()], 200), None);
    }

    // Wednesday 2026-10-14 06:00 local, four hours behind UTC
    const CLOCK: Clock = Clock { now: 1_791_972_000_000, offset: -4 * 3_600_000, offset_at: four_behind };

    fn four_behind(_: i64) -> i64 {
        -4 * 3_600_000
    }

    // A zone with summer time: -4 h from April to October (near enough for midnights), else -5 h
    fn summer(local: i64) -> i64 {
        let m = civil(local).1;
        if (4..=10).contains(&m) {
            -4 * 3_600_000
        } else {
            -5 * 3_600_000
        }
    }

    fn local(y: i64, m: i64, d: i64) -> i64 {
        days_from_civil(y, m, d) * DAY - CLOCK.offset
    }

    fn u(q: &str) -> Understood {
        understand(q, CLOCK)
    }

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(CLOCK.today(), days_from_civil(2026, 10, 14));
    }

    // The search syntax beside the words: it never reaches the words (the embedder, the translation), in any script
    #[test]
    fn syntax() {
        let (o, rest) = ops("ext:pdf,.PNG budget -draft \"Quarterly  Report\" report*.xlsx >10mb");
        assert_eq!(
            (o.ext.clone(), o.not.clone(), o.phrases.clone(), o.names.clone()),
            (s(&["pdf", "png"]), s(&["draft"]), s(&["quarterly report"]), s(&["report*.xlsx"]))
        );
        assert_eq!((o.min_size, o.max_size, rest.as_str()), (Some(10 << 20), None, "budget quarterly report"));
        assert_eq!(ops("size:<1.5gb").0.max_size, Some((1.5 * (1u64 << 30) as f64) as i64));
        assert_eq!(ops("size:>500").0.min_size, Some(500), "bytes after size:");
        assert_eq!(ops("<500kb notes").0.max_size, Some(500 << 10));
        assert_eq!(ops("> 10 mb").1, "> 10 mb", "a size is one word");
        assert_eq!(ops("IMG_????").0.names, ["img_????"]);
        for q in ["where is my tax file?", "e-mail to Anna", "invoice - 2023", "re:report from yesterday"] {
            assert_eq!(ops(q), (Ops::default(), q.split_whitespace().collect::<Vec<_>>().join(" ")), "{q}");
        }
        let (o, rest) = ops("«договор» -черновик \"会议 记录");
        assert_eq!((o.not, o.phrases, rest.as_str()), (s(&["черновик"]), s(&["会议 记录"]), "«договор» 会议 记录"), "Cyrillic, an unclosed quote");
        let x = u("ext:docx contract last week");
        assert_eq!((x.ext.clone(), x.ops.ext.clone(), x.words.as_str(), x.typed.as_str()), (vec![], s(&["docx"]), "contract", "contract last week"));
        assert_eq!(x.said, s(&[".docx", "Last week"]));
        assert_eq!(u(">2mb photos").said, s(&["> 2.0 MB", "Image"]));
        // A year: a word that may be a date filter (files::found decides), never one inside a month's
        assert_eq!((u("lease 2023").year, u("lease 2023").words), (Some(2023), "lease 2023".to_string()));
        assert_eq!((u("budget March 2023").year, u("budget 2023 from yesterday").year, u("invoice 20230").year), (None, None, None));
        assert_eq!(year_span(CLOCK, 2025), (Some(local(2025, 1, 1)), Some(local(2026, 1, 1))));
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn plain_queries_stay_words() {
        for (q, w) in [
            ("the invoice from the electrician", "invoice electrician"),
            ("lease 2023", "lease 2023"),
            ("the word list", "word list"),
            ("march madness bracket", "march madness bracket"),
            ("mars rover photos", "mars rover"),
            ("may report", "may report"),
            ("I may have deleted it", "may have deleted it"),
            ("the font size settings", "font size settings"),
        ] {
            let x = u(q);
            assert_eq!(x.words, w, "{q}");
            assert_eq!((x.after, x.before, x.place), (None, None, None), "{q}");
        }
        assert_eq!(u("mars rover photos").kinds, ["image"], "a kind word anywhere");
    }

    #[test]
    fn kinds() {
        let x = u("the slides I made last week");
        assert_eq!(
            (x.words.as_str(), x.kinds.clone(), x.said.clone()),
            ("", vec!["presentation".to_string()], vec!["Slides".to_string(), "Last week".to_string()])
        );
        assert_eq!((x.after, x.before), (Some(local(2026, 10, 5)), Some(local(2026, 10, 12))), "Monday to Monday");
        let x = u("word document about the budget");
        assert_eq!((x.words.as_str(), x.ext.clone()), ("budget", vec!["doc".to_string(), "docx".to_string()]));
        let x = u("screenshot of the error");
        assert_eq!((x.words.as_str(), x.kinds.clone()), ("screenshot error", vec!["image".to_string()]), "a screenshot stays a word");
        let x = u("excel and pdf");
        assert_eq!(
            (x.ext.clone(), x.said.clone()),
            (vec!["xls".into(), "xlsx".into(), "xlsm".into(), "pdf".into()], vec!["Excel".to_string(), "PDF".to_string()])
        );
        assert_eq!(u("spreadsheet with the budget").kinds, ["spreadsheet"]);
        let x = u("the python script that renames photos");
        assert_eq!((x.kinds.clone(), x.words.as_str()), (vec!["code".to_string()], "python renames photos"), "a second kind only in a list");
        assert_eq!(u("photos or videos from the trip").kinds, ["image", "video"]);
        assert_eq!((u("the porsche 3d model").kinds, u("the porsche 3d model").words), (vec!["3d".to_string()], "porsche".to_string()));
        assert_eq!(u("lease document").kinds, ["document", "text"]);
    }

    #[test]
    fn times() {
        let x = u("pdf from yesterday");
        assert_eq!((x.after, x.before, x.words.as_str()), (Some(local(2026, 10, 13)), Some(local(2026, 10, 14)), ""));
        assert_eq!(u("notes today").after, Some(local(2026, 10, 14)));
        assert_eq!((u("last month").after, u("last month").before), (Some(local(2026, 9, 1)), Some(local(2026, 10, 1))));
        assert_eq!(u("this year").after, Some(local(2026, 1, 1)));
        assert_eq!((u("last year").after, u("last year").before), (Some(local(2025, 1, 1)), Some(local(2026, 1, 1))));
        assert_eq!(u("recently").after, Some(CLOCK.now - 30 * DAY));
        // A month: the last one by that name, unless a year is given
        let x = u("photos from the holiday in July");
        assert_eq!((x.after, x.before, x.words.as_str()), (Some(local(2026, 7, 1)), Some(local(2026, 8, 1)), "holiday"));
        assert_eq!(x.said, ["Image", "July"]);
        assert_eq!(u("in december").after, Some(local(2025, 12, 1)), "December hasn't come yet this year");
        let x = u("receipts march 2023");
        assert_eq!(
            (x.after, x.before, x.words.as_str(), x.said.clone()),
            (Some(local(2023, 3, 1)), Some(local(2023, 4, 1)), "receipts", vec!["March 2023".to_string()])
        );
        assert_eq!(u("in october").before, Some(local(2026, 11, 1)), "this month counts");
        // A year alone stays a word
        let x = u("taxes from 2023");
        assert_eq!((x.after, x.words.as_str()), (None, "taxes 2023"));
        assert_eq!(u("last week's slides").said, ["Last week", "Slides"]);
        // Each boundary at its own offset: March starts in winter time, April in summer time
        let x = understand("in march", Clock { offset_at: summer, ..CLOCK });
        assert_eq!((x.after, x.before), (Some(days_from_civil(2026, 3, 1) * DAY + 5 * 3_600_000), Some(days_from_civil(2026, 4, 1) * DAY + 4 * 3_600_000)));
        assert_eq!(civil(civil_ms(2026, 3, 8, 1, 59, 7)), (2026, 3, 8, 1, 59, 7));
    }

    // A kind, time or folder word followed by another word is part of a name, not a filter
    #[test]
    fn words_in_names_stay_words() {
        for (q, w) in [
            ("video call notes", "video call notes"),
            ("zip code list", "zip code list"),
            ("audio interview transcript", "audio interview transcript"),
            ("the movie script draft", "movie script draft"),
            ("excel training notes", "excel training notes"),
            ("notes from the music lesson", "notes music lesson"),
            ("today show notes", "today notes"),
            ("in march madness", "march madness"),
        ] {
            let x = u(q);
            assert!(!x.filtered(), "{q}: {:?}", x.said);
            assert_eq!(x.words, w, "{q}");
        }
        // Still filters: at the end, before a connector or another filter
        assert_eq!(u("pdf last week").said, ["PDF", "Last week"]);
        assert_eq!(u("notes video").kinds, ["video"]);
    }

    #[test]
    fn places() {
        let x = u("excel in downloads");
        assert_eq!((x.place, x.kinds.clone(), x.ext.len(), x.words.as_str()), (Some(Place::Downloads), vec![], 3, ""));
        assert_eq!(u("the logo on the desktop").place, Some(Place::Desktop));
        assert_eq!(u("on the desktop").said, ["On the desktop"]);
        let x = u("cv in my documents folder");
        assert_eq!((x.place, x.words.as_str(), x.kinds.len()), (Some(Place::Documents), "cv", 0), "a folder, not the document kind");
        assert_eq!(u("in pictures").place, Some(Place::Pictures));
        assert_eq!(u("pictures").place, None);
        assert!(!u("the invoice").filtered() && u("in pictures").filtered());
    }

    #[test]
    fn excerpts() {
        let s = "Lakeside Electrical Ltd. Invoice 2291 for a new fuse box, 6 hours of work and materials as quoted.";
        assert_eq!(excerpt(s, &["invoice".into()], 40), "…Invoice 2291 for a new fuse box, 6 hours…", "never back past a sentence's end");
        assert_eq!(excerpt(s, &["xyz".into()], 20), "Lakeside Electrical…");
        // The row shows only the excerpt's first words: the match starts it, two words of lead-in at most
        let long =
            format!("{}The lighthouse keeper wrote this line. {}", "Filler sentence about nothing much. ".repeat(40), "More filler text here. ".repeat(40));
        let e = excerpt(&long, &terms("lighthouse keeper"), 100);
        assert!(e.starts_with("…The lighthouse keeper wrote") && e.chars().count() <= 102, "{e}");
        assert_eq!(excerpt("one two three four five six seven", &["six".into()], 100), "…four five six seven");
        assert_eq!(excerpt("Line one\nfive six", &["six".into()], 40), "…five six", "nor past a line's");
        assert_eq!(excerpt("Donaudampfschifffahrt Krämer rechnet", &["rech".into()], 20), "…rechnet", "a lead-in word too long for a fifth: none");
        assert_eq!(excerpt("Reçu café", &["cafe".into()], 40), "Reçu café", "diacritics folded");
        assert_eq!(excerpt("Short", &[], 40), "Short");
        assert_eq!(excerpt("abc def", &["e".into()], 40), "abc def", "one letter doesn't count");
        assert_eq!(terms("the invoice from the Electrician 7 x invoice"), ["invoice", "electrician"]);
    }

    #[test]
    fn row_parts() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pairs = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        assert_eq!(marks("Invoice electric 2026.pdf", &t(&["electrician", "invoice"])), pairs(&[("", "Invoice")]), "a word that starts with a term");
        assert_eq!(marks("Reçu café, CAFÉS", &t(&["cafe"])), pairs(&[("Reçu ", "café"), ("Reçu café, ", "CAFÉS")]), "folded, any case");
        assert_eq!(marks("invoice_2026-invoices", &t(&["invoice", "x"])), pairs(&[("", "invoice"), ("invoice_2026-", "invoices")]));
        assert!(marks("abc", &[]).is_empty());
        // Wednesday 2026-10-14 06:00 local
        assert_eq!(when(local(2026, 10, 14) + 9 * 3_600_000 + 12 * 60_000, CLOCK), "Today 09:12");
        assert_eq!(when(local(2026, 10, 3) + 3_600_000, CLOCK), "3 Oct");
        assert_eq!(when(local(2025, 1, 2), CLOCK), "2 Jan 2025");
        assert_eq!(taken(local(2026, 8, 14) + 20 * 3_600_000 + 41 * 60_000, CLOCK), "14 Aug 2026, 20:41");
        assert_eq!((size(512), size(188_416), size(3_250_585), size(1_288_490_189)), ("512 B".into(), "184 KB".into(), "3.1 MB".into(), "1.2 GB".into()));
    }

    #[test]
    fn folders() {
        let home = Some("C:\\Users\\Anna");
        assert_eq!(folder_label("C:\\Users\\Anna\\Documents\\Taxes", home), "Documents › Taxes");
        assert_eq!(folder_label("c:\\users\\anna", home), "Home folder");
        assert_eq!(folder_label("C:\\Users\\Annabel\\x", home), "C: › Users › Annabel › x");
        assert_eq!(folder_label("D:\\", home), "D:");
        assert_eq!(folder_label("\\\\nas\\share\\docs", None), "\\\\nas › share › docs");
    }
}
