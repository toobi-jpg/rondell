// User regexes (rules' `regex`, showIf, If steps): PCRE as AutoHotkey v2 runs it, with its "opts)" prefix ("i)abc"), in
// UTF mode, newline = any of CR / LF / CRLF; a pattern that doesn't compile never matches.
use pcre2::bytes::{Regex, RegexBuilder};

// Compiles a pattern; Err: PCRE's message
pub fn compile(pattern: &str) -> Result<Regex, String> {
    compile_with(pattern, "")
}

// PCRE's limits for a search that must answer as a ring opens (N25), whatever the pattern and text (as interpreted: no
// JIT, which counts differently): it gives up after this many backtracks from one starting point (its default is
// 10,000,000) or this many nested ones. The count starts again at each starting point, so the text is cut too
// (TIGHT_CHARS): a pattern built to stay just under the limit at every point then still ends in ~2.5M steps (~0.25 s
// in a debug build). A repeated group over the whole cut text, as `^(a|b)+$`, takes ~3 steps and ~2 levels a character.
pub const TIGHT: &str = "(*LIMIT_MATCH=5000)(*LIMIT_DEPTH=2000)";
pub const TIGHT_CHARS: usize = 500;

// A pattern just under TIGHT's limit at every starting point of a run of a's (~5000 steps each)
#[cfg(test)]
pub const SLOW: &str = "(?:a|a){1,11}[^a]";

// The CPU time SLOW takes over 500 a's on this PC right now: what a test measures a capped search against, as a limit in
// ms holds on one PC only. No limits of TIGHT's and a length of its own, so it stays the same when they change.
#[cfg(test)]
pub fn slow_search() -> std::time::Duration {
    let (re, text) = (compile(SLOW).unwrap(), "a".repeat(500));
    let started = crate::win::thread_cpu();
    assert!(!re.is_match(text.as_bytes()).unwrap());
    crate::win::thread_cpu() - started
}

// compile with TIGHT's limits; Err also for a pattern that sets its own, as the last one set wins
pub fn compile_tight(pattern: &str) -> Result<Regex, String> {
    if pattern.contains("(*LIMIT_") {
        return Err("the pattern sets its own limits".into());
    }
    compile_with(pattern, TIGHT)
}

fn compile_with(pattern: &str, limits: &str) -> Result<Regex, String> {
    let (opts, body) = split_options(pattern);
    let mut b = RegexBuilder::new();
    b.utf(true);
    let mut prefix = format!("{limits}(*ANYCRLF)");
    let mut anchored = false;
    for c in opts.chars() {
        match c {
            'i' => {
                b.caseless(true);
            }
            'm' => {
                b.multi_line(true);
            }
            's' => {
                b.dotall(true);
            }
            'x' => {
                b.extended(true);
            }
            'U' => prefix.push_str("(?U)"),
            'J' => prefix.push_str("(?J)"),
            'A' => anchored = true,
            // `n / `r / `a: newline conventions (they replace the ANYCRLF default)
            '\n' => prefix = prefix.replace("(*ANYCRLF)", "(*LF)"),
            '\r' => prefix = prefix.replace("(*ANYCRLF)", "(*CR)"),
            '\u{7}' => prefix = prefix.replace("(*ANYCRLF)", "(*ANY)"),
            _ => {} // D, S, C, X, P, O, `t: no effect worth keeping here
        }
    }
    let body = if anchored { format!("\\A(?:{body})") } else { body.to_string() };
    b.build(&format!("{prefix}{body}")).map_err(|e| e.to_string())
}

// "opts)" are options only when everything before the first ")" is an option letter (or `n `r `a `t written
// as real control characters by the time it reaches us, or as the two-character escapes in settings JSON)
fn split_options(pattern: &str) -> (String, &str) {
    let Some(close) = pattern.find(')') else { return (String::new(), pattern) };
    let head = &pattern[..close];
    let mut opts = String::new();
    let mut chars = head.chars();
    while let Some(c) = chars.next() {
        match c {
            'i' | 'm' | 's' | 'x' | 'A' | 'D' | 'J' | 'U' | 'X' | 'P' | 'O' | 'S' | 'C' | ' ' | '\t' => opts.push(c),
            '\n' | '\r' => opts.push(c),
            '`' => match chars.next() {
                Some('n') => opts.push('\n'),
                Some('r') => opts.push('\r'),
                Some('a') => opts.push('\u{7}'),
                Some('t') => {}
                _ => return (String::new(), pattern),
            },
            _ => return (String::new(), pattern),
        }
    }
    (opts, &pattern[close + 1..])
}

// True when the pattern matches somewhere in text; a bad pattern is no match
pub fn matches(pattern: &str, text: &str) -> bool {
    match compile(pattern) {
        Ok(re) => re.is_match(text.as_bytes()).unwrap_or(false),
        Err(_) => false,
    }
}

// Each match's groups (byte ranges, 0 = the match) in order, without overlaps. An empty match moves on by a whole
// character (pcre2's own iterator steps one byte, which UTF mode refuses inside a character); one right after a match
// is skipped. Err: PCRE gave up on a search (its match limit), so what came before is only part of it.
fn each_match(re: &Regex, text: &str, mut f: impl FnMut(&dyn Fn(usize) -> Option<(usize, usize)>)) -> Result<(), pcre2::Error> {
    let b = text.as_bytes();
    let mut locs = re.capture_locations();
    let (mut at, mut last_end) = (0, None);
    while at <= b.len() {
        let Some(m) = re.captures_read_at(&mut locs, b, at)? else { break };
        let end = m.end();
        if m.start() == end {
            at = end + text.get(end..).and_then(|t| t.chars().next()).map_or(1, char::len_utf8);
            if last_end == Some(end) {
                continue;
            }
        } else {
            at = end;
        }
        last_end = Some(end);
        f(&|i| locs.get(i));
    }
    Ok(())
}

// Every match in order (the Text step's Extract): its first group when the pattern has one, else the whole match.
// Err: PCRE gave up (each_match).
pub fn find_all(re: &Regex, text: &str) -> Result<Vec<String>, pcre2::Error> {
    let group = if re.captures_len() > 1 { 1 } else { 0 };
    let mut out = Vec::new();
    each_match(re, text, |g| out.extend(g(group).map(|(s, e)| String::from_utf8_lossy(&text.as_bytes()[s..e]).into_owned())))?;
    Ok(out)
}

// Every match replaced by `with`: $0 is the match, $1-$9 and ${12} its groups (one that didn't
// take part is empty), $$ a dollar sign; any other $ stays as it is. Err: PCRE gave up (each_match).
pub fn replace_all(re: &Regex, text: &str, with: &str) -> Result<String, pcre2::Error> {
    let b = text.as_bytes();
    let w = with.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut pos = 0;
    each_match(re, text, |g| {
        let Some((start, end)) = g(0) else { return };
        out.extend_from_slice(&b[pos..start]);
        pos = end;
        let group = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(g(n).map_or(&[][..], |(s, e)| &b[s..e]));
        let mut i = 0;
        while i < w.len() {
            if w[i] == b'$' {
                match w.get(i + 1) {
                    Some(b'$') => {
                        out.push(b'$');
                        i += 2;
                        continue;
                    }
                    Some(d) if d.is_ascii_digit() => {
                        group(&mut out, (d - b'0') as usize);
                        i += 2;
                        continue;
                    }
                    Some(b'{') => {
                        let digits = w[i + 2..].iter().take_while(|d| d.is_ascii_digit()).count();
                        if (1..=3).contains(&digits) && w.get(i + 2 + digits) == Some(&b'}') {
                            let n = std::str::from_utf8(&w[i + 2..i + 2 + digits]).ok().and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
                            group(&mut out, n);
                            i += 3 + digits;
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            out.push(w[i]);
            i += 1;
        }
    })?;
    out.extend_from_slice(&b[pos..]);
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_prefix() {
        assert!(matches("i)HELLO", "say hello"));
        assert!(!matches("HELLO", "say hello"));
        assert!(!matches("^b", "a\nb"));
        assert!(matches("m)^b", "a\nb"));
        assert!(matches("s)a.b", "a\nb"));
        assert!(!matches("A)b", "ab"));
        assert!(matches("A)a", "ab"));
        assert!(matches("x)a b", "ab"));
    }

    #[test]
    fn not_options() {
        // "(a)" is a group, not options; "abc)" has a non-option letter
        assert!(matches("(a)b", "ab"));
        assert!(!matches("abc)", "abc)")); // unbalanced: doesn't compile, no match
        assert!(matches("ok\\)", "ok)"));
    }

    #[test]
    fn pcre_features_and_bad_patterns() {
        assert!(matches("(?<!\\w)cat(?!\\w)", "a cat."));
        assert!(matches("i)é", "É")); // UTF caseless
        assert!(matches("(*UCP)^\\w+$", "héllo"));
        assert!(!matches("([", "(["));
        assert!(matches("m`n)^b$", "a\nb"));
    }

    // The Text step's find and replace and Extract with a pattern
    #[test]
    fn replace_and_find_all() {
        let re = |p: &str| compile(p).unwrap();
        let link = "https://x.test/a?utm_source=x&id=7&utm_medium=y";
        assert_eq!(replace_all(&re(r"[?&]utm_[^&]*"), link, "").unwrap(), "https://x.test/a&id=7");
        assert_eq!(
            replace_all(&re(r"i)(\w+)@(\w+)"), "Me@Home, you@work", "$2 at ${1} ($0) $$1 $x $").unwrap(),
            "Home at Me (Me@Home) $1 $x $, work at you (you@work) $1 $x $"
        );
        assert_eq!(replace_all(&re(r"(a)|(b)"), "ab", "[$1$2${12}]").unwrap(), "[a][b]", "a group that didn't take part, or doesn't exist: empty");
        assert_eq!(replace_all(&re("x*"), "é-é", ".").unwrap(), ".é.-.é.", "empty matches, never inside a character");
        assert_eq!(replace_all(&re("zz"), "abc", "-").unwrap(), "abc");
        assert_eq!(find_all(&re(r"\d+"), "a1 b22 é333").unwrap(), ["1", "22", "333"]);
        assert_eq!(find_all(&re(r"#(\d+)"), "see #12 and #7").unwrap(), ["12", "7"], "the first group");
        assert!(find_all(&re("q"), "abc").unwrap().is_empty());
        // A search PCRE gives up on (its match limit) fails the whole step, never a part of the matches as all of them
        let slow = format!("ok {}b", "a".repeat(40));
        assert!(replace_all(&re("(a+)+$"), &slow, "").is_err());
        assert!(find_all(&re(r"ok|(a+)+$"), &slow).is_err(), "after a match");
    }

    // compile_tight: the same pattern with PCRE's tight limits (a search that hits them is an Err); one that sets its
    // own is refused
    #[test]
    fn tight_limits() {
        assert!(compile_tight("i)HELLO").unwrap().is_match(b"say hello").unwrap());
        assert!(compile_tight("m)^b$").unwrap().is_match(b"a\r\nb").unwrap(), "AHK's newlines");
        assert!(compile_tight("(*LIMIT_MATCH=10000000)(a+)+$").is_err() && compile_tight("i)(*LIMIT_DEPTH=9)a").is_err());
        assert!(compile_tight("(a+)+[^a]").unwrap().is_match("a".repeat(40).as_bytes()).is_err());
    }
}
