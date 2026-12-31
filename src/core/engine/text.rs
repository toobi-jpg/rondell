// Templates and the rules that keep selected text where it belongs: {name}s, an open step's
// target, a run step's arguments, the If step's tests, an append step's path. Windows-free, so they're tested here.
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
};

use serde_json::Value;

use crate::{core::pattern, pure};

// What a template's ends are trimmed of
pub const WS: [char; 4] = [' ', '\t', '\r', '\n'];

// Trimmed of spaces and tabs only
pub fn trim_st(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

// A step field as text: a string, or a number as written ("" for anything else)
pub fn field(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

// A step's id (docs/data-flow.md): "s" and a positive number, no leading zero ("s1", "s12")
pub fn is_step_id(s: &str) -> bool {
    s.strip_prefix('s').is_some_and(|n| !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))
}

// An Ask AI step that decides (a decision model's, docs/jev-and-find-on-screen.md): its questions; None for a
// writing ai step
pub fn questions(st: &Value) -> Option<&Vec<Value>> {
    st["questions"].as_array().filter(|_| st["type"] == "ai")
}

// Its If yes / If no lanes run only while it has exactly one question, a yes or no one. Its questions read as the editor
// keeps them (settings/state.js normAsk, askLanes): objects only, a kind other than sort, rate or find is yes or no
pub fn one_yes_no(st: &Value) -> bool {
    let mut qs = questions(st).into_iter().flatten().filter(|q| q.is_object());
    matches!((qs.next(), qs.next()), (Some(q), None) if !matches!(q["kind"].as_str(), Some("sort" | "rate" | "find")))
}

// Steps whose yesSteps / noSteps run (N30: engine pill_steps, store.rs has_lanes): if, Ask me, Ask AI's one yes/no, and an
// Ask Jev step from before, whose lanes the load's migrations walk until it is Ask AI's (store.rs migrate_ask_ai)
pub fn holds_lanes(st: &Value) -> bool {
    matches!(st["type"].as_str(), Some("if" | "jev" | "ask")) || one_yes_no(st)
}

// A Find on screen (its own step, or an Ask AI step's first find question): the key its spot is given as, "spot" for
// the step's own (a find step's, or a question from before Ask AI, id "") else the question's id
pub fn spot_key(st: &Value) -> Option<String> {
    if st["type"] == "find" {
        return Some("spot".into());
    }
    let q = questions(st)?.iter().find(|q| q["kind"] == "find")?;
    Some(Some(field(&q["id"])).filter(|id| !id.is_empty()).unwrap_or_else(|| "spot".into()))
}

// A reference to a step's field, `s2.x` in {s2.x}
fn is_ref(name: &str) -> bool {
    name.split_once('.').is_some_and(|(id, field)| is_step_id(id) && !field.is_empty())
}

// A reference to a key, {key.<name>} (a named key's name, or a provider's id: a-z first, then a-z 0-9 _; the page's
// KEY_REF the same): its name
pub fn key_ref(name: &str) -> Option<&str> {
    name.strip_prefix("key.")
        .filter(|k| k.starts_with(|c: char| c.is_ascii_lowercase()) && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
}

// The keys the templates name ({key.<name>}), each once
pub fn key_refs(templates: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in templates.iter().flat_map(|t| var_spans(t)).filter_map(|(_, _, n)| key_ref(n)) {
        if !out.iter().any(|k| k == name) {
            out.push(name.to_string());
        }
    }
    out
}

// The {name} spans of a template: (start, end, name), left to right: a name of letters and digits of any script and _
// (a Set a value's id, set_name), a step's field {sN.field} (ASCII \w) or a key {key.<name>} (key_ref)
pub fn var_spans(template: &str) -> Vec<(usize, usize, &str)> {
    let b = template.as_bytes();
    let word = |mut j: usize, any: bool| {
        for c in template[j..].chars().take_while(|&c| c == '_' || if any { c.is_alphanumeric() } else { c.is_ascii_alphanumeric() }) {
            j += c.len_utf8();
        }
        j
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'{' {
            let mut j = word(i + 1, true);
            if j < b.len() && b[j] == b'.' && is_step_id(&template[i + 1..j]) {
                j = word(j + 1, false);
            } else if j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_lowercase() && &template[i + 1..j] == "key" {
                j += 1 + b[j + 1..].iter().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || **c == b'_').count();
            }
            if j > i + 1 && j < b.len() && b[j] == b'}' && !template[i + 1..j].ends_with('.') {
                out.push((i, j + 1, &template[i + 1..j]));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

// Does the template use any {name}?
pub fn has_vars(template: &str) -> bool {
    !var_spans(template).is_empty()
}

// Does a run step's args template use any {name}, as written or as run_args finds them once the quotes are gone
// ({selection"}"), so the gate sees what gets filled in
pub fn run_has_vars(args: &str) -> bool {
    has_vars(args) || split_args(args).iter().any(|a| has_vars(&a.2))
}

// A {name}'s value: vars' own, else empty text for a step's field that step didn't give in this run (it didn't run, or
// it gives no such field) and for a key, which only an API call's own copy of vars holds (N84); None: an unknown name,
// which stays as written
fn lookup<'a>(vars: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    vars.get(name).map(String::as_str).or_else(|| (is_ref(name) || key_ref(name).is_some()).then_some(""))
}

// Fills in {name} from vars in one pass; unknown names stay as written and inserted values are never expanded again.
// url: the values are URL-encoded (open steps).
pub fn expand_vars(template: &str, vars: &HashMap<String, String>, url: bool) -> String {
    expand_with(template, vars, |_, v| if url { uri_encode(v) } else { v.to_string() })
}

// expand_vars with each value passed through f (its name, the value)
pub fn expand_with(template: &str, vars: &HashMap<String, String>, f: impl Fn(&str, &str) -> String) -> String {
    let mut out = String::with_capacity(template.len());
    let mut pos = 0;
    for (start, end, name) in var_spans(template) {
        out.push_str(&template[pos..start]);
        match lookup(vars, name) {
            Some(v) => out.push_str(&f(name, v)),
            None => out.push_str(&template[start..end]),
        }
        pos = end;
    }
    out.push_str(&template[pos..]);
    out
}

// UTF-8 bytes, 0-9 A-Z a-z - _ . ~ kept, everything else %XX
pub fn uri_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// {link}: the first http(s) address in the selection without trailing punctuation, else the whole selection
pub fn selection_link(selection: &str) -> String {
    let Ok(re) = pattern::compile(r#"i)https?://[^\s"'<>()]+"#) else { return selection.to_string() };
    match re.find(selection.as_bytes()) {
        Ok(Some(m)) => selection[m.start()..m.end()].trim_end_matches(['.', ',', ';', ':', '!', '?']).to_string(),
        _ => selection.to_string(),
    }
}

fn starts_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.is_char_boundary(prefix.len()) && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

// A web address the browser may open: http(s), a host, re-serialized by the url crate
pub fn web_url(s: &str) -> Option<String> {
    let u = url::Url::parse(s).ok()?;
    let web = matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty());
    web.then(|| u.to_string())
}

// An open step's target, None when it isn't one: a selection like "calc" must never reach a program.
// A template that starts with a variable ({link}) takes its value as it is (the rest URL-encoded), and the result must
// be an http(s) address with a host, no backslash and no spaces. Otherwise the values are URL-encoded and the
// template itself names the scheme (https://…, mailto:, spotify:…) or starts with www.; never file:, a drive or a
// share, which would open files and programs.
pub fn open_url(template: &str, vars: &HashMap<String, String>) -> Option<String> {
    let template = trim_st(template);
    if let Some(&(0, end, name)) = var_spans(template).first() {
        if let Some(value) = lookup(vars, name) {
            let mut url = value.trim_matches(WS).to_string() + &expand_vars(&template[end..], vars, true);
            if starts_ci(&url, "www.") {
                url = format!("https://{url}");
            }
            let shape = (starts_ci(&url, "http://") || starts_ci(&url, "https://")) && url.len() > 8;
            if !shape || url.contains('\\') || url.chars().any(|c| c.is_ascii_whitespace() || c == '\u{b}') {
                return None;
            }
            return web_url(&url);
        }
    }
    let url = expand_vars(template, vars, true);
    if starts_ci(template, "www.") {
        return web_url(&format!("https://{url}"));
    }
    if template.starts_with(['\\', '/']) {
        return None;
    }
    let scheme = template.split_once(':').map(|(s, _)| s).filter(|s| {
        let mut c = s.chars();
        c.next().is_some_and(|f| f.is_ascii_alphabetic()) && c.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    })?;
    // C:\… is a drive, not a scheme
    if scheme.len() < 2 || scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
        return web_url(&url);
    }
    Some(url)
}

// One command-line argument as CommandLineToArgvW and the C runtime split it: in quotes, a quote escaped, and the
// backslashes before a quote or the closing quote doubled
pub fn arg_quote(value: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in value.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                slashes = 0;
            }
        }
        if c != '\\' {
            out.push(c);
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

// The arguments of a command line after the program, as CommandLineToArgvW splits them: (start, end) of each in the
// line and its text with the quotes and escapes resolved
pub(super) fn split_args(line: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if matches!(chars[i].1, ' ' | '\t') {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut arg = String::new();
        let (mut quotes, mut slashes) = (0, 0);
        while i < chars.len() && (quotes == 1 || !matches!(chars[i].1, ' ' | '\t')) {
            match chars[i].1 {
                '\\' => slashes += 1,
                '"' => {
                    arg.extend(std::iter::repeat_n('\\', slashes / 2));
                    if slashes % 2 == 1 {
                        arg.push('"');
                    } else {
                        // a quote opens or closes; in quotes, a doubled one is a quote and ends them
                        quotes += 1;
                        while chars.get(i + 1).is_some_and(|c| c.1 == '"') {
                            i += 1;
                            quotes += 1;
                            if quotes == 3 {
                                arg.push('"');
                                quotes = 0;
                            }
                        }
                        if quotes == 2 {
                            quotes = 0;
                        }
                    }
                    slashes = 0;
                }
                c => {
                    arg.extend(std::iter::repeat_n('\\', slashes));
                    slashes = 0;
                    arg.push(c);
                }
            }
            i += 1;
        }
        arg.extend(std::iter::repeat_n('\\', slashes));
        out.push((start, chars.get(i).map_or(line.len(), |c| c.0), arg));
    }
    out
}

pub const DASHED: &str = "Run: text can't start with -, / or @";

// '-' and the dashes PowerShell also reads as one (en, em, horizontal bar)
const DASHES: [char; 4] = ['-', '\u{2013}', '\u{2014}', '\u{2015}'];

// Does a run step's argument as filled in name a share or a device, where its values put the host: not when `written`,
// the template's own text before the first value, already writes it (\\server\share\{s}). An option's value (-x=…,
// /x:…) is checked the same way from after its = or :, and one glued to it (-o{s}, /out{s}) or a response file (@{s})
// from where the value starts.
fn names_share(arg: &str, written: &str) -> bool {
    let set = |arg: &str, written: &str| share(arg).is_some() && share(written) != Some(true);
    let option = written.starts_with(['-', '/']).then(|| written.find(['=', ':'])).flatten();
    let glued = written.starts_with(['-', '/', '@']);
    set(arg, written) || option.is_some_and(|i| set(&arg[i + 1..], &written[i + 1..])) || (glued && set(&arg[written.len()..], ""))
}

// Some(the host is written out to the separator after it) when text, trimmed and / read as \, names a share or a
// device (on_share: \\server\…, WebDAV's \\host@SSL\…, \\?\UNC\host\…, \\.\…), or is a file: URL with a host other
// than localhost or whose path is itself one (file:////server/…, file://localhost//server/…, %5C and %2F read as \)
fn share(text: &str) -> Option<bool> {
    let t = text.trim().replace('/', "\\");
    if !starts_ci(&t, "file:") {
        return share_host(&t);
    }
    let rest = ["%5C", "%5c", "%2F", "%2f"].iter().fold(t[5..].to_string(), |r, e| r.replace(e, "\\"));
    let Some(after) = rest.strip_prefix(r"\\") else { return share_host(&rest) };
    let (host, path) = after.split_once('\\').map_or((after, None), |(h, p)| (h, Some(p)));
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return Some(path.is_some());
    }
    share_host(&format!("\\{}", path.unwrap_or("")))
}

// share for a path: its host (past \\, ?, ., ?? and UNC) and whether a \ follows it
fn share_host(path: &str) -> Option<bool> {
    if !on_share(path) {
        return None;
    }
    let mut unc = false;
    let mut parts = path.split('\\');
    while let Some(part) = parts.next() {
        match part {
            "" | "?" | "." | "??" => {}
            _ if !unc && part.eq_ignore_ascii_case("unc") => unc = true,
            _ => return Some(parts.next().is_some()),
        }
    }
    Some(false)
}

// A run step's args: split into arguments as the program will split them, each {name} filled in
// within its argument, and every argument that got a value quoted whole again, so a selection can't add arguments.
// A value that would start an argument with - or / (an option) is refused unless a -- argument comes before it, and
// with @ (a response file, read as options) even after it; ps_file (PowerShell's -File form): any dash, even after --,
// which powershell.exe doesn't take. An argument its values
// make name a share or a device is refused (names_share): the program would open it, sending this PC's sign-in there.
// Arguments without values and unknown names stay as written.
pub fn run_args(template: &str, vars: &HashMap<String, String>, ps_file: bool) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut pos = 0;
    let mut options_end = false;
    for (start, end, arg) in split_args(template) {
        if let Some(first) = var_spans(&arg).into_iter().find(|s| lookup(vars, s.2).is_some()).map(|s| s.0) {
            let value = expand_vars(&arg, vars, false);
            if names_share(&value, &arg[..first]) {
                return Err("Run: not on a share".into());
            }
            let lead = value.chars().next().filter(|c| *c == '/' || *c == '@' || if ps_file { DASHES.contains(c) } else { *c == '-' });
            let freed = |c: char| options_end && c != '@' && (!ps_file || c == '/');
            if lead.is_some_and(|c| !freed(c) && !arg.starts_with(c)) {
                return Err(DASHED.into());
            }
            out.push_str(&template[pos..start]);
            out.push_str(&arg_quote(&value));
            pos = end;
        }
        options_end = options_end || arg == "--";
    }
    out.push_str(&template[pos..]);
    Ok(out)
}

// The program of a run step's command and the arguments written after it: "C:\My tools\x.exe" -a, x.exe -a, or a
// whole command that names an existing file with spaces (exists: that check)
pub fn split_command(command: &str, exists: impl Fn(&str) -> bool) -> (String, String) {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        return match rest.split_once('"') {
            Some((program, args)) => (program.to_string(), args.trim().to_string()),
            None => (rest.to_string(), String::new()),
        };
    }
    if command.contains(' ') && exists(command) {
        return (command.to_string(), String::new());
    }
    match command.split_once([' ', '\t']) {
        Some((program, args)) => (program.to_string(), args.trim().to_string()),
        None => (command.to_string(), String::new()),
    }
}

// Programs that run their arguments as code, open them as anything or fetch and run what they name: a run
// step gives them no {variables}. Matched on the resolved program's file name.
pub fn runs_its_arguments(program: &Path) -> bool {
    let stem = program.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    const LIST: [&str; 70] = [
        // shells, terminals and script hosts (WSL's distro launchers run a Linux command; Ubuntu's by version below)
        "cmd",
        "powershell",
        "powershell_ise",
        "pwsh",
        "wscript",
        "cscript",
        "mshta",
        "bash",
        "wsl",
        "sh",
        "conhost",
        "wt",
        "forfiles",
        "explorer",
        "debian",
        "kali",
        "runas",
        "syncappvpublishingserver",
        // interpreters and runtimes
        "node",
        "py",
        "pyw",
        "deno",
        "bun",
        "bunx",
        "npx",
        "npm",
        "pnpm",
        "yarn",
        "java",
        "javaw",
        "jshell",
        "dotnet",
        "lua",
        "tclsh",
        "wish",
        "rscript",
        "julia",
        "awk",
        "gawk",
        "vim",
        "gvim",
        "nvim",
        // Windows tools that load, install or fetch and run what they're given
        "rundll32",
        "msiexec",
        "regsvr32",
        "hh",
        "mmc",
        "msbuild",
        "installutil",
        "regasm",
        "regsvcs",
        "cmstp",
        "certutil",
        "bitsadmin",
        "schtasks",
        "at",
        "sc",
        "reg",
        "regedit",
        "wmic",
        "control",
        "msdt",
        "pcalua",
        "odbcconf",
        // network clients that run commands or write files
        "ssh",
        "scp",
        "sftp",
        "git",
        "curl",
        "wget",
    ];
    // python3.12, pythonw, perl5.36, ruby3, php8.2, ubuntu2204
    let versioned = ["python", "perl", "ruby", "php", "ubuntu"]
        .iter()
        .any(|p| stem.strip_prefix(p).is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'w'))));
    LIST.contains(&stem.as_str()) || versioned
}

// PowerShell running a script file, the one shell a run step gives {variables}: [switches] -File <script> <args…>.
// PowerShell hands the arguments after the script to it as plain strings, never as code, so only they may hold
// variables. Before -File only switches that don't change how the rest is read, without variables (a bare word there
// is -Command to powershell.exe, so it's refused); the script path is literal.
pub fn powershell_file_form(line: &str) -> bool {
    const FLAGS: [&str; 10] = ["noprofile", "nop", "nologo", "nol", "noexit", "noe", "noninteractive", "noni", "sta", "mta"];
    const WITH_WORD: [&str; 5] = ["executionpolicy", "ep", "ex", "windowstyle", "w"];
    let args: Vec<String> = split_args(line).into_iter().map(|a| a.2).collect();
    let word = |i: usize| args.get(i).is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphabetic()));
    let mut i = 0;
    while i < args.len() && !has_vars(&args[i]) {
        let name = args[i].strip_prefix('-').unwrap_or("").to_ascii_lowercase();
        if name == "file" {
            return args.get(i + 1).is_some_and(|s| !s.is_empty() && !s.starts_with(['-', '/']) && !has_vars(s));
        }
        if FLAGS.contains(&name.as_str()) {
            i += 1;
        } else if WITH_WORD.contains(&name.as_str()) && word(i + 1) {
            i += 2;
        } else {
            return false;
        }
    }
    false
}

// The If step's tests, also a pill's showIf. cfg: {test, values / pattern / n}. Err: why the test
// couldn't run (a pattern that doesn't compile, an unknown test). contains compares with Unicode case folding;
// above / below / equals read the text as a number (pure::loose_number; not one: no). ui_thread (showIf, N25): regex
// reads the text's first pattern::TIGHT_CHARS characters with pattern::TIGHT's limits; a search PCRE gives up is an Err.
pub fn text_test(subject: &str, cfg: &Value, ui_thread: bool) -> Result<bool, String> {
    let trimmed = subject.trim_matches(WS);
    let test = cfg.get("test").map(field).unwrap_or_else(|| "contains".into());
    let full = |p: &str| pattern::compile(p).ok().and_then(|re| re.is_match(trimmed.as_bytes()).ok()).unwrap_or(false);
    match test.as_str() {
        "contains" | "not-contains" => {
            let folded = subject.to_lowercase();
            let hit = cfg["values"].as_array().is_some_and(|vs| vs.iter().map(field).any(|v| !v.is_empty() && folded.contains(&v.to_lowercase())));
            Ok(hit != (test == "not-contains"))
        }
        // a yes/no datum's "is Yes": the whole text, any case, without the quotes or end mark a model may add ("Yes.")
        "is" => {
            let folded = bare(subject);
            Ok(cfg["values"].as_array().is_some_and(|vs| vs.iter().map(field).any(|v| !bare(&v).is_empty() && bare(&v) == folded)))
        }
        "regex" => {
            let p = field(&cfg["pattern"]);
            let (re, subject) =
                if ui_thread { (pattern::compile_tight(&p), pure::cut_chars(subject, pattern::TIGHT_CHARS)) } else { (pattern::compile(&p), subject) };
            let re = re.map_err(|_| "the pattern doesn't work".to_string())?;
            re.is_match(subject.as_bytes()).map_err(|_| "the pattern doesn't work".to_string())
        }
        "link" => Ok(full(r"i)^(https?://|www\.)\S+$")),
        "email" => Ok(full(r"(*UCP)^[\w.!#$%&'*+/=?^{|}~-]+@[\w-]+(?:\.[\w-]+)*\.\w{2,}$")),
        "number" => Ok(full(r"^[+\-\x{2212}]?(?:\d+(?:[., \x{A0}\x{202F}]\d+)*|[.,]\d+) ?%?$")),
        "empty" => Ok(trimmed.is_empty()),
        "longer" | "shorter" => {
            let n = &cfg["n"];
            let n = n.as_f64().or_else(|| n.as_str().and_then(|s| s.trim().parse().ok())).map_or(0, |f| f.trunc() as i64);
            let len = subject.encode_utf16().count() as i64;
            Ok(if test == "longer" { len > n } else { len < n })
        }
        "above" | "below" | "equals" | "at-least" => {
            let n = &cfg["n"];
            let n = n.as_f64().or_else(|| n.as_str().and_then(pure::loose_number)).ok_or("no number to compare with")?;
            let same = |v: f64| (v - n).abs() <= 1e-9 * n.abs().max(1.0);
            Ok(pure::loose_number(subject).is_some_and(|v| match test.as_str() {
                "above" => v > n,
                "below" => v < n,
                "at-least" => v > n || same(v),
                _ => same(v),
            }))
        }
        _ => Err(format!("unknown test {test}")),
    }
}

// "is"'s text: trimmed, lowercase, without quotes around it or a . ! ? after it (settings/mock.js mockTest the same)
fn bare(s: &str) -> String {
    const QUOTES: [char; 6] = ['"', '\'', '“', '”', '‘', '’'];
    let s = s.trim_matches(WS).trim_end_matches(|c: char| matches!(c, '.' | '!' | '?') || QUOTES.contains(&c) || WS.contains(&c));
    s.trim_start_matches(|c: char| QUOTES.contains(&c) || WS.contains(&c)).to_lowercase()
}

// An If step's conditions (docs/steps.md): its `conds` (two or more, `match` "all" or "any"; true: all), else
// the step itself as its one condition
pub fn conditions(step: &Value) -> (bool, Vec<&Value>) {
    match step["conds"].as_array().filter(|c| !c.is_empty()) {
        Some(conds) => (step["match"] != "any", conds.iter().collect()),
        None => (true, vec![step]),
    }
}

// What an If step or a pill's showIf looks at besides text (docs/steps.md): the answer panel, the app,
// window and page's site at the press, this PC's clock, and whether a file is there (None: no file test here, showIf's)
pub struct Facts<'a> {
    pub panel_open: bool,
    pub app: &'a str,                                           // the exe, lowercase ("" = unknown)
    pub title: &'a str,                                         // its window's title
    pub site: &'a str,                                          // Press.site ("" = unknown): only compared, never in a why
    pub weekday: u32,                                           // 0 = Monday
    pub minute: u32,                                            // of the day
    pub file: Option<&'a dyn Fn(&str) -> Result<bool, String>>, // a path template: is it there
    pub ui_thread: bool,                                        // showIf, judged as the ring opens (text_test)
}

const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const DAY_NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

// An If's source: with or without braces, missing = the selection
pub fn source_of(cfg: &Value) -> String {
    let source = cfg.get("source").map(field).unwrap_or_default();
    let source = source.trim().trim_start_matches('{').trim_end_matches('}');
    (if source.is_empty() { "selection" } else { source }).to_string()
}

// An If step's test (or a showIf's) on its source: a variable's text (`value`: selection, a built-in, a set name, a
// step's field "s2.x", with or without braces), the window title, or the panel, app, site, file and time tests. Err: the
// message, why it couldn't run.
pub fn condition(cfg: &Value, value: &dyn Fn(&str) -> String, facts: &Facts) -> Result<bool, String> {
    let source = source_of(cfg);
    let test = field(&cfg["test"]);
    let unknown = || Err(format!("If: unknown test {test}"));
    let text = |subject: &str| text_test(subject, cfg, facts.ui_thread).map_err(|e| format!("If text: {e}"));
    let minute = |k: &str| pure::day_minute(&field(&cfg[k])).ok_or_else(|| "If: not a time (HH:MM)".to_string());
    match (source.as_str(), test.as_str()) {
        ("panel", "open" | "closed") => Ok(facts.panel_open == (test == "open")),
        ("panel", _) => unknown(),
        ("app", "is" | "is-not") => Ok(crate::core::rings::app_out(&cfg["apps"], facts.app) == (test == "is")),
        // no sites named: never one of them
        ("site", "is" | "is-not") => Ok(pure::site_in(cfg["sites"].as_array().into_iter().flatten().filter_map(Value::as_str), facts.site) == (test == "is")),
        ("site", _) => unknown(),
        ("time", "weekday") => {
            let today = WEEKDAYS[facts.weekday as usize % 7];
            Ok(cfg["days"].as_array().is_some_and(|d| d.iter().any(|v| field(v).trim().eq_ignore_ascii_case(today))))
        }
        ("time", "between") => Ok(pure::in_day_window(facts.minute, minute("from")?, minute("to")?)),
        ("file", "exists" | "missing") => match facts.file {
            Some(exists) => exists(&field(&cfg["path"])).map(|there| there == (test == "exists")),
            None => unknown(),
        },
        ("file", _) => unknown(),
        ("title", _) => text(facts.title),
        (name, _) => text(&value(name)),
    }
}

// Try it's why for condition's answer `hit` (docs/steps.md), in the past tense: "the selected text contained
// “invoice”", "the chat panel was closed", "today was Monday". The panel, app, day, time and file say what was true.
pub fn condition_why(cfg: &Value, hit: bool, value: &dyn Fn(&str) -> String, facts: &Facts) -> String {
    let source = source_of(cfg);
    let test = field(&cfg["test"]);
    match (source.as_str(), test.as_str()) {
        ("panel", _) => format!("the chat panel was {}", if facts.panel_open { "open" } else { "closed" }),
        ("app", "is" | "is-not") => {
            let name = value("app");
            let name = if name.is_empty() { Path::new(facts.app).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { name };
            if name.is_empty() {
                "no app was in front".into()
            } else {
                format!("the app in front was {name}")
            }
        }
        // never the site or the list: the site stays in its Press
        ("site", "is" | "is-not") if facts.site.is_empty() => "no page address was known".into(),
        ("site", "is" | "is-not") => (if hit == (test == "is") { "the page was one of those sites" } else { "the page wasn't one of those sites" }).into(),
        ("time", "weekday") => format!("today was {}", DAY_NAMES[facts.weekday as usize % 7]),
        ("time", "between") => format!("the time was {:02}:{:02}", facts.minute / 60, facts.minute % 60),
        ("file", _) => {
            // the file's name as its path template gives it
            let template = field(&cfg["path"]);
            let mut path = String::new();
            let mut pos = 0;
            for (start, end, name) in var_spans(&template) {
                path.push_str(&template[pos..start]);
                path.push_str(&value(name));
                pos = end;
            }
            path.push_str(&template[pos..]);
            let name = trim_st(&path).rsplit(['\\', '/']).next().unwrap_or("").to_string();
            let name = if name.is_empty() { "the file".into() } else { name };
            format!("{name} {}", if hit == (test == "exists") { "was there" } else { "wasn't there" })
        }
        (name, _) => format!("{} {}", subject(name), text_why(cfg, hit)),
    }
}

// An If's source as Try it names it: "the selected text", a Set a value name, a step's field by its key ("the AI answer")
pub fn subject(name: &str) -> String {
    let s = match name {
        "selection" => "the selected text",
        "prompt" => "what you typed",
        "clipboard" => "the clipboard",
        "result" => "the result",
        "link" => "the link",
        "date" => "today's date",
        "files" => "the selected files",
        "app" => "the app in front",
        "title" => "the window title",
        "site" => "the page's site",
        "time" => "the time",
        _ => match name.split_once('.').filter(|_| is_ref(name)) {
            Some((_, "answer")) => "the AI answer",
            Some((_, "text")) => "the text",
            Some((_, "choice")) => "your choice",
            Some((_, "decision")) => "Jev's answer",
            Some((_, "confidence")) => "the confidence",
            Some(_) => "the value",
            None => return name.to_string(),
        },
    };
    s.to_string()
}

// text_test's answer in the past tense: "contained “a” or “b”", "wasn't a link", "was above 0.8"
fn text_why(cfg: &Value, hit: bool) -> String {
    let test = cfg.get("test").map(field).unwrap_or_else(|| "contains".into());
    let was = if hit { "was" } else { "wasn't" };
    let n = field(&cfg["n"]).trim().to_string();
    // how sure a step was is a percent, its threshold too ("was above 80%"), an Ask AI question's confidence too
    let source = source_of(cfg);
    let pct = pure::percent_source(&source) || (is_ref(&source) && source.ends_with("_confidence"));
    let n_unit = if pct { format!("{n}%") } else { n.clone() };
    match test.as_str() {
        "contains" | "not-contains" | "is" => {
            let values: Vec<String> =
                cfg["values"].as_array().into_iter().flatten().map(field).filter(|v| !v.is_empty()).map(|v| format!("“{}”", clip(&v, 40))).collect();
            let Some((last, rest)) = values.split_last() else { return "had no words to look for".into() };
            let words = if rest.is_empty() { last.clone() } else { format!("{} or {last}", rest.join(", ")) };
            if test == "is" {
                return format!("{was} {words}");
            }
            let contained = hit != (test == "not-contains");
            format!("{} {words}", if contained { "contained" } else { "didn't contain" })
        }
        "regex" => (if hit { "matched the pattern" } else { "didn't match the pattern" }).into(),
        "link" => format!("{was} a link"),
        "email" => format!("{was} an email address"),
        "number" => format!("{was} a number"),
        "empty" => format!("{was} empty"),
        "longer" | "shorter" => {
            let n = n.parse::<f64>().map_or(0, |f| f.trunc() as i64);
            format!("{was} {test} than {n} character{}", if n == 1 { "" } else { "s" })
        }
        "above" | "below" => format!("{was} {test} {n_unit}"),
        "at-least" => format!("{was} at least {n_unit}"),
        "equals" => format!("{was} {n_unit}"),
        _ => String::new(),
    }
}

// Where an If step's file test looks (docs/steps.md): %VARS% in the template, then {variables}, which
// may fill in a whole path; relative = in Documents. Never a share (a look there may send this PC's sign-in to that
// server) or a stream. Err: the message.
pub fn probe_path(template: &str, vars: &HashMap<String, String>, documents: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<PathBuf, String> {
    let path = expand_vars(&expand_env(template, env), vars, false);
    let path = trim_st(&path).replace('/', "\\");
    if path.is_empty() {
        return Err("If: no file chosen".into());
    }
    if path.starts_with("\\\\") {
        return Err("If: not on a share".into());
    }
    let full = normalize(&documents.join(&path));
    if full.to_string_lossy().get(2..).unwrap_or("").contains(':') {
        return Err("If: not a file name".into());
    }
    Ok(full)
}

// Names a Set a value step can't take: the built-ins, the old names and the If step's own sources
const RESERVED: [&str; 17] = [
    "selection",
    "prompt",
    "clipboard",
    "result",
    "link",
    "date",
    "time",
    "uuid",
    "files",
    "app",
    "box",
    "decision",
    "confidence",
    "panel",
    "title",
    "file",
    "site",
];

// A Set a value step's id, {id} in templates and the kept file's key, for its name in plain words ("Email subject"). One
// rule with steps.js setId (tests/fixtures/set-names.json): a name of 1-40 ASCII letters, digits and _, not starting
// with a digit, not reserved (any case) and no step id is its own id, so older pills keep theirs. Any other: lowercase,
// letters and digits of any script kept, each run of anything else one _, trimmed of _, a _ before a leading digit, cut
// to 40, and a _ after a reserved word or step id ("Mode 2" → mode_2, "Result" → result_). Err: the message.
pub fn set_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Set a value: no name".into());
    }
    let taken = |n: &str| RESERVED.iter().any(|r| r.eq_ignore_ascii_case(n)) || is_step_id(&n.to_ascii_lowercase());
    let own = name.len() <= 40 && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if own && !taken(name) {
        return Ok(name.to_string());
    }
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('_') {
            slug.push('_');
        }
    }
    let slug = slug.trim_matches('_');
    if slug.is_empty() {
        return Err("Set a value: not a name".into());
    }
    let slug = if slug.starts_with(char::is_numeric) { format!("_{slug}") } else { slug.to_string() };
    let id: String = slug.chars().take(40).collect();
    let id = id.trim_end_matches('_');
    Ok(if taken(id) { id.chars().take(39).chain(['_']).collect() } else { id.to_string() })
}

// An API call's reply fields: each path's key, in order. One rule with steps.js apiKey (tests/fixtures/api-call.json
// "keys"): lowercase, each run of anything but a-z 0-9 one _, trimmed of _, cut to 40 and trimmed again, "f" when empty,
// "f_" before a leading digit; status, text and a key given before take _2, _3, …
pub fn api_keys(paths: &[String]) -> Vec<String> {
    let mut taken = vec!["status".to_string(), "text".to_string()];
    for path in paths {
        let mut key = String::new();
        for c in path.to_lowercase().chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                key.push(c);
            } else if !key.ends_with('_') {
                key.push('_');
            }
        }
        let key: String = key.trim_matches('_').chars().take(40).collect();
        let key = match key.trim_end_matches('_') {
            "" => "f".to_string(),
            k if k.starts_with(|c: char| c.is_ascii_digit()) => format!("f_{k}"),
            k => k.to_string(),
        };
        let key = (1..).map(|n| if n == 1 { key.clone() } else { format!("{key}_{n}") }).find(|k| !taken.contains(k)).unwrap_or_default();
        taken.push(key);
    }
    taken.split_off(2)
}

// The value at a path in an API call's JSON reply ("data.items.0.name": dots between keys, a number indexes a list) as
// text: a string as it is, a number or true/false as written, null empty, a list or object as compact JSON. None: no
// such value.
pub fn api_value(reply: &Value, path: &str) -> Option<String> {
    let mut v = reply;
    for seg in path.split('.') {
        v = match v {
            Value::Array(a) => a.get(seg.parse::<usize>().ok().filter(|_| seg.bytes().all(|b| b.is_ascii_digit()))?)?,
            Value::Object(o) => o.get(seg)?,
            _ => return None,
        };
    }
    Some(match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    })
}

// An API call's headers: a "Name: value" line each (blank lines skipped), {name} filled in per line, so a value can't
// add a header. Err: the message for a line without a name, a name HTTP doesn't allow, or a value with a line break.
pub fn api_headers(template: &str, vars: &HashMap<String, String>) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for line in template.lines().filter(|l| !l.trim_matches(WS).is_empty()) {
        let line = expand_vars(line, vars, false);
        let Some((name, value)) = line.split_once(':') else { return Err("API call: a header needs Name: value".into()) };
        let name = name.trim_matches(WS);
        // RFC 9110 token characters
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)) {
            return Err("API call: not a header name".into());
        }
        let value = value.trim_matches(WS);
        if value.contains(['\r', '\n']) {
            return Err("API call: a header value can't hold a line break".into());
        }
        out.push((name.to_string(), value.to_string()));
    }
    Ok(out)
}

// An API call's body with {name} filled in: in a JSON body (past leading whitespace a { or [ that doesn't open a
// reference) a value inside one of the template's own "…" strings goes in JSON-string-escaped, so those quotes hold any
// selection; one outside a string ({"data": {s1.text}}, a whole body {selection}) and a form or plain body's as it is
pub fn api_body(template: &str, vars: &HashMap<String, String>) -> String {
    let spans = var_spans(template);
    let lead = template.len() - template.trim_start().len();
    if !template[lead..].starts_with(['{', '[']) || spans.first().is_some_and(|s| s.0 == lead) {
        return expand_vars(template, vars, false);
    }
    let mut out = String::with_capacity(template.len());
    let (mut pos, mut in_string, mut escaped) = (0, false, false);
    let mut literal = |text: &str, out: &mut String| {
        for b in text.bytes() {
            match b {
                _ if escaped => escaped = false,
                b'\\' if in_string => escaped = true,
                b'"' => in_string = !in_string,
                _ => {}
            }
        }
        out.push_str(text);
        // A \ just before a reference escapes its {, not what follows it
        escaped = false;
        in_string
    };
    for (start, end, name) in spans {
        let quoted = literal(&template[pos..start], &mut out);
        match lookup(vars, name) {
            Some(v) if quoted => {
                let s = Value::String(v.to_string()).to_string();
                out.push_str(&s[1..s.len() - 1]);
            }
            Some(v) => out.push_str(v),
            None => out.push_str(&template[start..end]),
        }
        pos = end;
    }
    literal(&template[pos..], &mut out);
    out
}

// Text without the secrets in it: each as it is, URL-encoded and JSON-escaped, the forms a request carried it in and a
// reply may echo it in. One pass: each byte goes onto the output and a form it completes comes off again, so the output
// never holds one, even where a removal joins two halves (a 2 MB reply of nested copies stays linear). A byte match of
// a UTF-8 form in UTF-8 text is whole characters. Stopped (`cancelled`, checked every 64 KiB): empty, never the text.
pub fn scrub(text: &str, secrets: &[String], cancelled: &dyn Fn() -> bool) -> String {
    let mut forms: Vec<String> = secrets
        .iter()
        .filter(|s| !s.is_empty())
        .flat_map(|s| {
            let json = Value::String(s.clone()).to_string();
            [s.clone(), uri_encode(s), json[1..json.len() - 1].to_string()]
        })
        .collect();
    if forms.is_empty() {
        return text.to_string();
    }
    forms.sort();
    forms.dedup();
    let mut out: Vec<u8> = Vec::with_capacity(text.len());
    for (i, &b) in text.as_bytes().iter().enumerate() {
        if i % 65536 == 0 && cancelled() {
            return String::new();
        }
        out.push(b);
        if let Some(f) = forms.iter().map(String::as_bytes).find(|f| f.last() == Some(&b) && out.ends_with(f)) {
            out.truncate(out.len() - f.len());
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

// The first n UTF-16 units and "…" when longer
pub fn clip(text: &str, n: usize) -> String {
    if text.encode_utf16().count() <= n {
        return text.to_string();
    }
    let mut units = 0;
    let mut out = String::new();
    for c in text.chars() {
        units += c.len_utf16();
        if units > n {
            break;
        }
        out.push(c);
    }
    out + "…"
}

// %NAME% from the environment (ExpandEnvironmentStrings: an unknown one stays as written)
pub fn expand_env(text: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match env(&after[..end]) {
                Some(v) => {
                    out.push_str(&v);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// The folders an append step may not write into: Startup
pub struct AppendRoots {
    pub documents: PathBuf,
    pub forbidden: Vec<PathBuf>,
}

// Where an append step writes: %VARS% in the template only, then the values without path
// separators, colons, % and "..", so a selection can't pick the folder (a `trusted` one whole: target_text). A relative
// path is in Documents and must stay there; an absolute one is the template's own. Never a script or program file, never
// the Startup folder, never a share: refused as written, before `real` looks at it (a look there may send this PC's
// sign-in to that server). `real` resolves junctions and links for the part of the path that exists (canonicalize). Err:
// the HUD's text.
pub fn append_path(
    template: &str,
    vars: &HashMap<String, String>,
    trusted: &dyn Fn(&str) -> bool,
    roots: &AppendRoots,
    env: &dyn Fn(&str) -> Option<String>,
    real: &dyn Fn(&Path) -> PathBuf,
) -> Result<PathBuf, String> {
    let path = target_text(template, vars, trusted, env);
    if on_share(&path) {
        return Err("Append: not on a share".into());
    }
    let (path, absolute) = file_target(&path, &roots.documents, real).map_err(|e| format!("Append: {e}"))?;
    // Find files' rule (agent.js RUNS_WHEN_OPENED flags the same types in the builder), and files run later
    if path.file_name().is_some_and(|n| crate::core::files::rules::name_runs(&n.to_string_lossy())) || runs_later(&path) {
        return Err("Append: not into a script or program".into());
    }
    if roots.forbidden.iter().any(|f| under(&path, &real(f))) {
        return Err("Append: not into the Startup folder".into());
    }
    if !absolute && !under(&path, &real(&roots.documents)) {
        return Err("Append: only inside Documents".into());
    }
    Ok(path)
}

// What a Read a file step reads: the path as an append step's (file_target), and inside Documents whatever the template
// says (a pill must not hand a file from elsewhere to a model or a site). A share, or a path outside Documents, is
// refused as written, before `real` looks at it: a look there may send this PC's sign-in to that server and wait out
// its timeout. Err: the HUD's text.
pub fn read_path(
    template: &str,
    vars: &HashMap<String, String>,
    trusted: &dyn Fn(&str) -> bool,
    documents: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    real: &dyn Fn(&Path) -> PathBuf,
) -> Result<PathBuf, String> {
    let path = target_text(template, vars, trusted, env);
    if on_share(&path) || !under(&normalize(&documents.join(&path)), documents) {
        return Err("Read a file: only inside Documents".into());
    }
    let (path, _) = file_target(&path, documents, real).map_err(|e| format!("Read a file: {e}"))?;
    if !under(&path, &real(documents)) {
        return Err("Read a file: only inside Documents".into());
    }
    Ok(path)
}

// Windows' device names: no file may be called so, whatever its extension
const DEVICES: [&str; 30] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "com¹", "com²", "com³", "lpt1", "lpt2", "lpt3", "lpt4",
    "lpt5", "lpt6", "lpt7", "lpt8", "lpt9", "lpt¹", "lpt²", "lpt³", "conin$", "conout$",
];

// A name's extension, lowercase, without the dot ("" for none; a leading dot is none)
fn ext_of(name: &str) -> String {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

// The name rule of Save as a file and Rename files: trimmed (trailing dots and spaces too, as Windows drops them); no
// folders, nothing else Windows forbids, no device name, and no script or program type unless it's `had`, the type the
// file already was (lowercase). Err: why, after the step's own "…: ".
pub fn file_name(name: &str, had: &str) -> Result<String, &'static str> {
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return Err("no name");
    }
    let forbidden = |c: char| matches!(c, '\\' | '/' | ':' | '<' | '>' | '"' | '|' | '?' | '*') || c.is_control();
    let device = name.split('.').next().unwrap_or("").trim_end().to_lowercase();
    if name.contains(forbidden) || DEVICES.contains(&device.as_str()) {
        return Err("not a file name");
    }
    // Windows' last dot, a leading one too: a name that is only .cmd runs
    let ext = crate::core::files::rules::gate_ext(name);
    if (crate::core::files::rules::runs_when_opened(&ext) && ext != had) || runs_later(Path::new(name)) {
        return Err("not a script or program");
    }
    Ok(name.to_string())
}

// Files something else runs as commands later, whatever their type: a shell's start-up file, git's, npm's, yarn's and
// vim's settings, anything in a .ssh, .git or .config/git folder (ProxyCommand, hooks; a / joins folders in a row).
// Written to as a script would be; agent.js has the twins (tests/fixtures/runs-when-opened.json). Not every dotfile: a
// project's .gitignore or .env is ordinary.
const RUNS_LATER: [&str; 22] = [
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    ".zshrc",
    ".zprofile",
    ".gitconfig",
    ".npmrc",
    ".bash_aliases",
    ".yarnrc",
    ".yarnrc.yml",
    "_vimrc",
    ".vimrc",
    "_gvimrc",
    ".gvimrc",
    ".bash_logout",
    ".zshenv",
    ".zlogin",
    ".zlogout",
    "npmrc",
    ".hgrc",
    "mercurial.ini",
];
// (also the folders a tool reads start-up code or commands from: vim's plugins, Python's .pth files, cargo's, aws's,
// kubectl's and gradle's settings, the PC-wide git settings)
const RUNS_LATER_IN: [&str; 14] = [
    ".ssh",
    ".git",
    ".config/git",
    "programdata/git",
    ".hg",
    ".vim",
    "vimfiles",
    ".config/nvim",
    "local/nvim",
    "site-packages",
    ".cargo",
    ".aws",
    ".kube",
    ".gradle",
];

pub fn runs_later(path: &Path) -> bool {
    // (as Windows reads a name: any case, trailing dots and spaces gone)
    let bare = |s: &std::ffi::OsStr| s.to_string_lossy().trim_end_matches(['.', ' ']).to_lowercase();
    let name = path.file_name().map(bare).unwrap_or_default();
    let dirs: Vec<String> = path
        .parent()
        .into_iter()
        .flat_map(|d| d.components())
        .filter_map(|c| match c {
            Component::Normal(d) => Some(bare(d)),
            _ => None,
        })
        .collect();
    let dirs = format!("/{}/", dirs.join("/"));
    RUNS_LATER.contains(&name.as_str()) || RUNS_LATER_IN.iter().any(|d| dirs.contains(&format!("/{d}/")))
}

// What a Save as a file step writes
#[derive(Clone, Copy)]
pub enum Saving {
    Text,
    Picture,
    Made(&'static str), // what a model made: its extension (generate::ext_of)
}

// A Save as a file step's name (file_name): text without an extension gets .txt; a picture stays a .png, .jpg or .jpeg
// and any other name gets .png added; what a model made stays with its own extension and any other gets it added
pub fn save_name(name: &str, saving: Saving) -> Result<String, String> {
    let name = file_name(name, "").map_err(|e| format!("Save as a file: {e}"))?;
    Ok(match (saving, ext_of(&name).as_str()) {
        (Saving::Text, "") => format!("{name}.txt"),
        (Saving::Picture, "png" | "jpg" | "jpeg") | (Saving::Text, _) => name,
        // the default name, Note.txt, on a copied picture: Note.png
        (Saving::Picture, "txt") => format!("{}.png", &name[..name.len() - 4]),
        (Saving::Picture, _) => format!("{name}.png"),
        (Saving::Made(ext), had) if had == ext => name,
        (Saving::Made(ext), "txt") => format!("{}.{ext}", &name[..name.len() - 4]),
        (Saving::Made(ext), _) => format!("{name}.{ext}"),
    })
}

// Where a Save as a file step writes its name (save_name) in `folder` (the folder open in Explorer, or Documents): never
// under a root append refuses (Startup), never over a file ("Note (2).txt", pure::free_name). Err: the HUD's text.
pub fn save_path(
    name: &str,
    saving: Saving,
    folder: &Path,
    roots: &AppendRoots,
    real: &dyn Fn(&Path) -> PathBuf,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    let name = save_name(name, saving)?;
    let folder = real(folder);
    if roots.forbidden.iter().any(|f| under(&folder, &real(f))) {
        return Err("Save as a file: not into the Startup folder".into());
    }
    if runs_later(&folder.join(&name)) {
        return Err("Save as a file: not a script or program".into());
    }
    Ok(folder.join(pure::free_name(&name, |n| exists(&folder.join(n)))))
}

// How a Rename files step names each file (docs/steps.md)
pub enum Renaming<'a> {
    Pattern(&'a str, u64),                                 // {name} (without its extension), {n} (from the u64), {date}, {ext}
    Replace { find: &'a str, with: &'a str, regex: bool }, // in the name without its extension; regex: core::pattern, $1
    Names(&'a str),                                        // its non-empty lines, one per file in order (an Ask AI's answer)
}

// A Rename files step's renames: (old, new) for each file whose name changes, in file order, and every file's name after
// it (its `names`). A pattern without {ext} (or ending in the file's extension, any case), a replace and an Ask AI's name
// without an extension keep the file's. Each new name passes file_name (a script or program type only if the file was
// one) and stays in its file's folder; a file whose old name breaks that rule itself keeps it. One that another file has,
// or another of this run gets, takes " (2)" (pure::free_name); a change of case only is the file's own. `date`: {date}.
// Err: the HUD's text.
pub fn rename_plan(files: &[PathBuf], how: &Renaming, date: &str, exists: &dyn Fn(&Path) -> bool) -> Result<(Vec<(PathBuf, PathBuf)>, Vec<String>), String> {
    let fail = |e: &str| format!("Rename files: {e}");
    let lines: Vec<&str> = match how {
        Renaming::Names(text) => text.lines().map(str::trim).filter(|l| !l.is_empty()).collect(),
        _ => Vec::new(),
    };
    if matches!(how, Renaming::Names(_)) && lines.len() != files.len() {
        let plural = |n: usize, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
        return Err(fail(&format!("{} for {}", plural(lines.len(), "name"), plural(files.len(), "file"))));
    }
    let re = match how {
        Renaming::Replace { find: "", .. } => return Err(fail("nothing to find")),
        Renaming::Replace { find, regex: true, .. } => Some(pattern::compile(find).map_err(|_| fail("the pattern doesn't work"))?),
        _ => None,
    };
    let (mut pairs, mut names, mut given) = (Vec::new(), Vec::new(), Vec::<String>::new());
    for (i, file) in files.iter().enumerate() {
        let (Some(dir), Some(own)) = (file.parent(), file.file_name()) else { return Err(fail("not a file name")) };
        let own = own.to_string_lossy().into_owned();
        let (stem, ext) = match own.rfind('.') {
            Some(d) if d > 0 => (&own[..d], &own[d + 1..]),
            _ => (own.as_str(), ""),
        };
        let with_ext = |n: String| if ext.is_empty() { n } else { format!("{n}.{ext}") };
        let new = match how {
            Renaming::Pattern(p, start) => {
                let n = tokens(p, &[("name", stem), ("n", &(*start + i as u64).to_string()), ("date", date), ("ext", ext)]);
                // the file's own type typed after the name isn't added again
                if p.contains("{ext}") || (!ext.is_empty() && ext_of(p) == ext.to_ascii_lowercase()) {
                    n
                } else {
                    with_ext(n)
                }
            }
            Renaming::Replace { find, with, .. } => with_ext(match &re {
                Some(re) => pattern::replace_all(re, stem, with).map_err(|_| fail("the pattern took too long"))?,
                None => stem.replace(find, with),
            }),
            Renaming::Names(_) if ext_of(lines[i]).is_empty() => with_ext(lines[i].to_string()),
            Renaming::Names(_) => lines[i].to_string(),
        };
        let had = ext.to_ascii_lowercase();
        let new = match file_name(&new, &had) {
            _ if new.trim() == own => own.clone(),
            Ok(new) => new,
            // the bad part may be the old name's own (a device name before its first dot): that file keeps its name
            Err(_) if file_name(&own, &had).is_err() => own.clone(),
            Err(e) => return Err(fail(e)),
        };
        if new == own {
            names.push(own);
            continue;
        }
        let key = |n: &str| dir.join(n).to_string_lossy().to_lowercase();
        let busy = |n: &str| given.contains(&key(n)) || (n.to_lowercase() != own.to_lowercase() && exists(&dir.join(n)));
        let new = pure::free_name(&new, busy);
        if new == own {
            names.push(own);
            continue;
        }
        given.push(key(&new));
        pairs.push((file.clone(), dir.join(&new)));
        names.push(new);
    }
    Ok((pairs, names))
}

// Rename files' and Convert images' files: one path a line (quotes round it dropped), each once (any case); a line that
// isn't a whole path on this PC is skipped. Err: one on a network share (a look there may send this PC's sign-in to that
// server).
pub fn file_list(text: &str) -> Result<Vec<PathBuf>, &'static str> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        let path = line.trim_matches(WS).trim_matches('"').replace('/', "\\");
        // \\server\…, \\?\UNC\… (\\?\C:\… is this PC's)
        let local = path.strip_prefix("\\\\?\\").unwrap_or(&path);
        if path.starts_with("\\\\") && !drive_path(local) {
            return Err("not on a network share");
        }
        if drive_path(local) && !out.iter().any(|p| p.to_string_lossy().to_lowercase() == path.to_lowercase()) {
            out.push(PathBuf::from(path));
        }
    }
    Ok(out)
}

// "C:\…": a drive's whole path
fn drive_path(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

// A pattern's {token}s filled in one pass (a value's own braces stay as they are); any other brace is text
fn tokens(pattern: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match values.iter().find(|(k, _)| rest[1..].strip_prefix(k).is_some_and(|r| r.starts_with('}'))) {
            Some((k, v)) => {
                out.push_str(v);
                rest = &rest[k.len() + 2..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// A path template's text: %VARS% in the template only, then the values without path separators, colons, %
// and "..", so a selection can't pick the folder, except a `trusted` one (a path a step made: Save as a file's), whole;
// \ for /
fn target_text(template: &str, vars: &HashMap<String, String>, trusted: &dyn Fn(&str) -> bool, env: &dyn Fn(&str) -> Option<String>) -> String {
    let template = expand_env(template, env);
    let path = expand_with(&template, vars, |name, v| {
        if trusted(name) {
            return v.to_string();
        }
        let mut s: String = v.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '%' | '<' | '>' | '"' | '|' | '?' | '*') && !c.is_control()).collect();
        while s.contains("..") {
            s = s.replace("..", "");
        }
        s
    });
    trim_st(&path).replace('/', "\\")
}

// A target_text on a share or past Win32 paths: UNC, \\?\ (verbatim), \\.\ (device), \??\ (NT)
fn on_share(path: &str) -> bool {
    path.starts_with("\\\\") || path.starts_with("\\??\\")
}

// The file a path (target_text) names: relative = in Documents; links resolved where they exist (`real`), trailing dots
// and spaces off its name. (path, it was absolute). Err: why it's no file.
fn file_target(path: &str, documents: &Path, real: &dyn Fn(&Path) -> PathBuf) -> Result<(PathBuf, bool), &'static str> {
    if path.is_empty() {
        return Err("no file chosen");
    }
    let b = path.as_bytes();
    let absolute = (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\') || path.starts_with("\\\\");
    let joined = if absolute { PathBuf::from(path) } else { documents.join(path) };
    let full = real(&normalize(&joined));
    let name = full.file_name().map(|n| n.to_string_lossy().trim_end_matches(['.', ' ']).to_string()).unwrap_or_default();
    // A colon past the drive is a stream (notes.txt:x.bat), which Windows would write as such
    let tail = full.to_string_lossy().trim_start_matches("\\\\?\\").get(2..).unwrap_or("").to_string();
    if name.is_empty() || tail.contains(':') {
        return Err("not a file name");
    }
    Ok((full.with_file_name(name), absolute))
}

// . and .. resolved without touching the disk (.. never climbs above the root)
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

// Is p inside dir (or dir itself)? Windows paths compare without case, with or without the \\?\ prefix
fn under(p: &Path, dir: &Path) -> bool {
    let key = |p: &Path| p.to_string_lossy().trim_start_matches("\\\\?\\").trim_end_matches('\\').to_lowercase();
    let (p, dir) = (key(p), key(dir));
    !dir.is_empty() && (p == dir || p.starts_with(&format!("{dir}\\")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    // Ask AI's lanes with one yes/no question, its questions read as the editor's askLanes reads them (tests/ask-ai.test.js
    // has the same cases)
    #[test]
    fn one_yes_no_reads_as_the_editor() {
        let ai = |q: Value| json!({"type": "ai", "questions": q});
        let cases = [
            (json!([{"kind": "yesno"}]), true),
            (json!([{"kind": "x"}]), true),
            (json!([null, {"kind": "yesno"}]), true),
            (json!([{}]), true),
            (json!([{"kind": "sort"}]), false),
            (json!([{}, {}]), false),
            (json!([]), false),
            (json!([1, "a"]), false),
        ];
        for (q, lanes) in cases {
            assert_eq!(one_yes_no(&ai(q.clone())), lanes, "{q}");
        }
        assert!(!one_yes_no(&json!({"type": "jev", "questions": [{"kind": "yesno"}]})) && holds_lanes(&ai(json!([{"kind": "x"}]))));
    }

    #[test]
    fn expands_once() {
        let v = vars(&[("selection", "a {prompt} b"), ("prompt", "P"), ("x_1", "X")]);
        assert_eq!(expand_vars("[{selection}] {prompt} {nope} {x_1} {} {a-b}", &v, false), "[a {prompt} b] P {nope} X {} {a-b}");
        assert_eq!(expand_vars("q={selection}", &v, true), "q=a%20%7Bprompt%7D%20b");
        assert_eq!(uri_encode("é~-_. /"), "%C3%A9~-_.%20%2F");
        assert!(has_vars("x {selection}") && !has_vars("x {} {a b}"));
        assert!(run_has_vars("/c {selection\"}\"") && run_has_vars("\"{\"selection}") && !run_has_vars("\"{a b}\" {}"));
    }

    // {s2.x}: what step s2 gave in this run; a step that didn't run, or a field it didn't give, is empty text
    #[test]
    fn step_references() {
        let v = vars(&[("s2.x", "812"), ("s3.answer", "a b&c {s2.x}"), ("result", "R")]);
        assert_eq!(expand_vars("{s2.x},{s2.y}|{s9.x}|{s3.answer}|{result}", &v, false), "812,||a b&c {s2.x}|R", "inserted text never expands again");
        assert_eq!(expand_vars("q={s3.answer}", &v, true), "q=a%20b%26c%20%7Bs2.x%7D");
        // Not a reference: stays as written
        assert_eq!(expand_vars("{s2.} {s02.x} {x.y} {s2.x.y} {s2} {s.x} {s2 .x}", &v, false), "{s2.} {s02.x} {x.y} {s2.x.y} {s2} {s.x} {s2 .x}");
        assert!(has_vars("{s4.found}") && !has_vars("{a.b}"));
        assert!(
            is_step_id("s1") && is_step_id("s30") && !is_step_id("s0") && !is_step_id("s01") && !is_step_id("s") && !is_step_id("S1") && !is_step_id("s1a")
        );
        // In its own argument, quoted whole; a step that gave nothing is an empty argument
        assert_eq!(run_args("-x {s3.answer} {s7.text}", &v, false).unwrap(), "-x \"a b&c {s2.x}\" \"\"");
        assert_eq!(open_url("https://x.test/?q={s3.answer}", &v).as_deref(), Some("https://x.test/?q=a%20b%26c%20%7Bs2.x%7D"));
        assert_eq!(open_url("{s9.link}", &v), None, "nothing given: no link");
    }

    #[test]
    fn links() {
        assert_eq!(selection_link("see https://x.test/a?b=1). More"), "https://x.test/a?b=1");
        assert_eq!(selection_link("go to HTTP://X.test/path."), "HTTP://X.test/path");
        assert_eq!(selection_link("no link here"), "no link here");
    }

    #[test]
    fn open_urls() {
        let v = vars(&[
            ("link", " www.example.com/a "),
            ("selection", "C:\\Windows\\calc.exe"),
            ("q", "a b&c"),
            ("file", "file:///C:/x.exe"),
            ("dots", "https://x.test\\..\\..\\calc"),
        ]);
        assert_eq!(open_url("{link}", &v).as_deref(), Some("https://www.example.com/a"));
        assert_eq!(open_url("{selection}", &v), None, "a program path is no link");
        assert_eq!(open_url("{file}", &v), None, "only http(s) from a variable");
        assert_eq!(open_url("{dots}", &v), None, "a backslash is refused");
        assert_eq!(open_url("{q}", &v), None);
        assert_eq!(open_url("{link}?q={q}", &v).as_deref(), Some("https://www.example.com/a?q=a%20b%26c"));
        assert_eq!(
            open_url("https://translate.google.com/?text={q}&op=translate", &v).as_deref(),
            Some("https://translate.google.com/?text=a%20b%26c&op=translate")
        );
        assert_eq!(open_url("www.x.test/{q}", &v).as_deref(), Some("https://www.x.test/a%20b%26c"));
        assert_eq!(open_url("mailto:someone@x.test?subject={q}", &v).as_deref(), Some("mailto:someone@x.test?subject=a%20b%26c"));
        assert_eq!(open_url("calc", &v), None);
        assert_eq!(open_url("{unknown}", &v), None, "an unknown variable is no scheme");
        assert_eq!(open_url("https://", &v), None, "no host");
        let v = vars(&[("link", "https://evil.test/ x")]);
        assert_eq!(open_url("{link}", &v), None, "no spaces");
        let v = vars(&[("link", "javascript:alert(1)")]);
        assert_eq!(open_url("{link}", &v), None);
        // Files and programs, even when the template names them itself
        for t in [
            "file:///C:/Windows/System32/calc.exe",
            "FILE:C:/x.bat",
            "C:\\Windows\\calc.exe",
            "c:/x.exe?{q}",
            "\\\\server\\share\\x.exe",
            "//server/share/x.exe",
        ] {
            assert_eq!(open_url(t, &v), None, "{t}");
        }
        assert_eq!(open_url("spotify:search:{q}", &vars(&[("q", "a b")])).as_deref(), Some("spotify:search:a%20b"), "a scheme the template names");
    }

    #[test]
    fn quoting() {
        assert_eq!(arg_quote(r#"a "b" c\"#), r#""a \"b\" c\\""#);
        assert_eq!(arg_quote(r"C:\dir\"), r#""C:\dir\\""#);
        assert_eq!(arg_quote(r#"x\"y"#), r#""x\\\"y""#);
        assert_eq!(arg_quote(""), "\"\"");
        let v = vars(&[("selection", "a\" & calc & \"")]);
        assert_eq!(run_args("-x \"{selection}\" {selection} {nope}", &v, false).unwrap(), r#"-x "a\" & calc & \"" "a\" & calc & \"" {nope}"#);
        // N32: a variable inside a quoted argument stays in that argument, which is quoted whole again
        let v = vars(&[("selection", "x --no-sandbox y"), ("dash", "-rf /"), ("slash", "/c calc"), ("empty", "")]);
        assert_eq!(run_args("\"https://x.test/?q={selection}\"  -a", &v, false).unwrap(), "\"https://x.test/?q=x --no-sandbox y\"  -a");
        assert_eq!(run_args("--title=\"Note: {selection}\" {nope}", &v, false).unwrap(), "\"--title=Note: x --no-sandbox y\" {nope}");
        // An option from a value: refused, unless -- came first or the template starts the option itself
        assert_eq!(run_args("{dash}", &v, false), Err(DASHED.into()));
        assert_eq!(run_args("-a \"{slash}\"", &v, false), Err(DASHED.into()));
        assert_eq!(run_args("{empty}{dash}", &v, false), Err(DASHED.into()));
        assert_eq!(run_args("-- {dash} {slash}", &v, false).unwrap(), "-- \"-rf /\" \"/c calc\"");
        assert_eq!(run_args("-o{dash} /x:{slash}", &v, false).unwrap(), "\"-o-rf /\" \"/x:/c calc\"");
        // In PowerShell's -File form a dash look-alike starts a parameter too (it binds "–Delete" as -Delete), even after
        // --, unless the template starts the argument itself; to other programs it's text ("— Да", a line of dialogue)
        for d in ["\u{2013}Delete", "\u{2014}x", "\u{2015}x", "-x"] {
            let v = vars(&[("d", d)]);
            assert_eq!(run_args("{d}", &v, true), Err(DASHED.into()), "{d}");
            assert_eq!(run_args("-- {d}", &v, false).unwrap(), format!("-- \"{d}\""), "{d}");
            assert_eq!(run_args("-- {d}", &v, true), Err(DASHED.into()), "{d}");
            assert_eq!(run_args("-Tag:{d}", &v, true).unwrap(), format!("\"-Tag:{d}\""), "{d}");
            assert_eq!(run_args("{d}", &v, false).is_ok(), d != "-x", "{d}");
        }
        assert_eq!(run_args("-- {slash}", &v, true).unwrap(), "-- \"/c calc\"", "PowerShell's parameters start with a dash only");
        // A response file (@file) is read as options: refused from a value, even after --; the template's own @ may
        let v = vars(&[("at", r"@C:\x\opts.txt"), ("selection", "notes.txt")]);
        for t in ["{at}", "-- {at}", "\"{at}\""] {
            assert_eq!(run_args(t, &v, false), Err(DASHED.into()), "{t}");
            assert_eq!(run_args(t, &v, true), Err(DASHED.into()), "{t}");
        }
        assert_eq!(run_args("@{selection} -{selection}", &v, false).unwrap(), "\"@notes.txt\" \"-notes.txt\"");
        // A value never names a share or a device, wherever it's filled in; the template's own text may
        for s in [
            r"\\server\x",
            r"\\host@SSL\x",
            r"\\host@8080\x",
            r"\\?\UNC\host\x",
            r"\\?\C:\x",
            r"\\.\pipe\x",
            "//server/x",
            " \\\\server\\x",
            r"\??\UNC\host\x",
            "file://host/share",
            r"FILE:\\host\share",
            "file:////host/share",
        ] {
            let v = vars(&[("s", s)]);
            for t in ["{s}", "-- {s}", "--file={s}"] {
                assert_eq!(run_args(t, &v, false), Err("Run: not on a share".into()), "{t} {s}");
            }
        }
        let v = vars(&[("s", "x"), ("url", "file:///C:/x.txt"), ("local", "file://localhost/C:/x.txt"), ("path", r"a\\b")]);
        assert_eq!(
            run_args(r"\\server\share\{s} {url} {local} {path}", &v, false).unwrap(),
            r#""\\server\share\x" "file:///C:/x.txt" "file://localhost/C:/x.txt" "a\\b""#
        );
        assert_eq!(
            run_args("file://server/share/{s} //server/{s} --out=\\\\server\\{s}", &v, false).unwrap(),
            r#""file://server/share/x" "//server/x" "--out=\\server\x""#
        );
        // The argument as filled in is checked: a share the template and its values build together is refused, one
        // inside other text (a search for it) isn't
        let v = vars(&[
            ("s", r"\\nas\x"),
            ("half", r"\host\x"),
            ("host", "host/share"),
            ("a", "\\"),
            ("b", r"\host\x"),
            ("unc", "/server/share"),
            ("tail", r".evil\x"),
        ]);
        for t in [
            r"\{half}",
            "/{half}",
            "file://{host}",
            "FILE:{s}",
            "{a}{b}",
            "--file={s}",
            "/out:{s}",
            "-o:{s}",
            r"--file=\{half}",
            "file://localhost/{unc}",
            r"\\{host}",
            r"\\server{tail}",
            "file:///{unc}",
        ] {
            assert_eq!(run_args(t, &v, false), Err("Run: not on a share".into()), "{t}");
        }
        // An option's value glued to it (-o, -I, /out) or a response file (@): checked from where the value starts
        for t in ["-o{s}", "-I{s}", "/out{s}", "@{s}"] {
            assert_eq!(run_args(t, &v, false), Err("Run: not on a share".into()), "{t}");
        }
        assert_eq!(run_args("x a.7z -o{s}", &vars(&[("s", r"C:\out")]), false).unwrap(), r#"x a.7z "-oC:\out""#);
        for s in [r"\\nas\x", "// TODO", "file://host/x"] {
            let v = vars(&[("s", s)]);
            let t = "\"https://www.google.com/search?q={s}\"";
            assert_eq!(run_args(t, &v, false).unwrap(), format!("\"https://www.google.com/search?q={s}\""), "{s}");
            assert!(run_args("q={s}", &v, false).is_ok(), "{s}: not an option");
        }
        for s in ["file://localhost//server/share", r"file:///\\server\share", "file:%5C%5Cserver/share", "file:///%2F%2Fserver/share"] {
            assert_eq!(run_args("{s}", &vars(&[("s", s)]), false), Err("Run: not on a share".into()), "{s}");
        }
        assert_eq!(split_args(r#" a\\"b c"\" "" d\\ "#), vec![(1, 11, r#"a\b c""#.to_string()), (12, 14, String::new()), (15, 18, r"d\\".to_string())]);
        assert_eq!(split_command("\"C:\\My tools\\x.exe\" -a", |_| false), ("C:\\My tools\\x.exe".into(), "-a".into()));
        assert_eq!(split_command("C:\\My tools\\x.exe", |_| true), ("C:\\My tools\\x.exe".into(), "".into()));
        assert_eq!(split_command("notepad.exe  -a b", |_| false), ("notepad.exe".into(), "-a b".into()));
        assert!(runs_its_arguments(Path::new(r"C:\Windows\System32\CMD.EXE")) && runs_its_arguments(Path::new(r"C:\Python312\python3.12.exe")));
        assert!(runs_its_arguments(Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")));
        assert!(!runs_its_arguments(Path::new(r"C:\Windows\System32\notepad.exe")) && !runs_its_arguments(Path::new(r"C:\tools\cmdtool.exe")));
        for p in [
            "ruby.exe",
            "perl5.36.exe",
            "php8.2.exe",
            "javaw.exe",
            "deno.exe",
            "hh.exe",
            "MSBuild.exe",
            "certutil.exe",
            "schtasks.exe",
            "ssh.exe",
            "git.exe",
            "curl.exe",
            "pythonw.exe",
        ] {
            assert!(runs_its_arguments(Path::new(p)), "{p}");
        }
        // runas starts its quoted command; App-V's script host runs PowerShell; WSL's distro launchers run a Linux command
        for p in ["runas.exe", r"C:\Windows\System32\SyncAppvPublishingServer.exe", "ubuntu.exe", "Ubuntu2204.exe", "debian.exe", "kali.exe"] {
            assert!(runs_its_arguments(Path::new(p)), "{p}");
        }
        assert!(!runs_its_arguments(Path::new("phpstorm64.exe")) && !runs_its_arguments(Path::new("msedge.exe")));
        assert!(!runs_its_arguments(Path::new("ubuntu-wallpaper.exe")));
    }

    #[test]
    fn text_tests() {
        let t = |s: &str, cfg: Value| text_test(s, &cfg, false);
        assert_eq!(t("Hello WORLD", json!({"values": ["world"]})), Ok(true));
        assert_eq!(t("ÄRGER", json!({"test": "contains", "values": ["", "är"]})), Ok(true), "Unicode case folding");
        assert_eq!(t("abc", json!({"test": "not-contains", "values": ["x"]})), Ok(true));
        assert_eq!(t("abc", json!({"test": "contains", "values": "abc"})), Ok(false));
        assert_eq!(t("abc123", json!({"test": "regex", "pattern": "i)C\\d+"})), Ok(true));
        assert_eq!(t("abc", json!({"test": "regex", "pattern": "(["})), Err("the pattern doesn't work".into()));
        assert_eq!(t(" www.x.test/a ", json!({"test": "link"})), Ok(true));
        assert_eq!(t("a b.test", json!({"test": "link"})), Ok(false));
        assert_eq!(t(" jörg@exämple.org ", json!({"test": "email"})), Ok(true));
        assert_eq!(t("me@x", json!({"test": "email"})), Ok(false));
        assert_eq!(t("jo.é@ex-ample.com", json!({"test": "email"})), Ok(true));
        for n in ["1 234,5", "−3", "12 %", ".5", "1.000.000", "-1 234,5 %"] {
            assert_eq!(t(n, json!({"test": "number"})), Ok(true), "{n}");
        }
        assert_eq!(t("12a", json!({"test": "number"})), Ok(false));
        assert_eq!(t(" \r\n", json!({"test": "empty"})), Ok(true));
        assert_eq!(t("😀😀", json!({"test": "longer", "n": "3"})), Ok(true), "UTF-16 units");
        assert_eq!(t("ab", json!({"test": "shorter", "n": 2.9})), Ok(false));
        assert_eq!(t("x", json!({"test": "odd"})), Err("unknown test odd".into()));
        // "is": the whole text, trimmed, any case (a yes/no datum's "is Yes")
        assert_eq!((t(" yes\n", json!({"test": "is", "values": ["Yes"]})), t("Yes, sure", json!({"test": "is", "values": ["Yes"]}))), (Ok(true), Ok(false)));
        assert_eq!((t("No", json!({"test": "is", "values": [" ", "no"]})), t("", json!({"test": "is", "values": [""]}))), (Ok(true), Ok(false)));
        // without the quotes or end mark a model adds (settings/mock.js, tests/ask-ai.test.js: the same cases)
        for (said, hit) in [("Yes.", true), ("“YES!”", true), ("'yes?'\n", true), ("\"Yes\".", true), ("Yes, sure.", false), ("..", false), ("Yess", false)]
        {
            assert_eq!(t(said, json!({"test": "is", "values": ["Yes"]})), Ok(hit), "{said}");
        }
        assert_eq!(t("..", json!({"test": "is", "values": ["."]})), Ok(false), "nothing left to compare");
        // Numbers: the text as a number; not one is no
        assert_eq!(t(" 0.85 ", json!({"test": "above", "n": 0.8})), Ok(true));
        assert_eq!(t("85 %", json!({"test": "below", "n": "90"})), Ok(true));
        assert_eq!(t("1,5", json!({"test": "equals", "n": 1.5})), Ok(true));
        assert_eq!(t("0.30000000000000004", json!({"test": "equals", "n": 0.3})), Ok(true));
        assert_eq!(t("high", json!({"test": "above", "n": 0})), Ok(false));
        assert_eq!(t("5", json!({"test": "above", "n": "x"})), Err("no number to compare with".into()));
        // at least: the number or more (settings/mock.js mockTest the same)
        assert_eq!(
            (t("90", json!({"test": "at-least", "n": 90})), t("90.5 %", json!({"test": "at-least", "n": "90"})), t("89", json!({"test": "at-least", "n": 90}))),
            (Ok(true), Ok(true), Ok(false))
        );
        assert_eq!((t("0.30000000000000004", json!({"test": "at-least", "n": 0.3})), t("x", json!({"test": "at-least", "n": 1}))), (Ok(true), Ok(false)));
    }

    // The If step's sources besides text (docs/steps.md)
    #[test]
    fn conditions() {
        let vars = vars(&[("selection", "hello"), ("s2.confidence", "0.91"), ("mode", "b"), ("time", "09:05")]);
        let value = |k: &str| vars.get(k).cloned().unwrap_or_default();
        let exists = |p: &str| -> Result<bool, String> {
            if p == "bad" {
                Err("If: not on a share".into())
            } else {
                Ok(p == "there.md")
            }
        };
        let facts = Facts {
            panel_open: true,
            app: "excel.exe",
            title: "Inbox - Outlook",
            site: "",
            weekday: 4,
            minute: 9 * 60 + 5,
            file: Some(&exists),
            ui_thread: false,
        };
        let c = |cfg: Value| condition(&cfg, &value, &facts);
        assert_eq!(c(json!({"values": ["ell"]})), Ok(true), "the selection, by default");
        assert_eq!(c(json!({"source": "s2.confidence", "test": "above", "n": 0.8})), Ok(true));
        assert_eq!(c(json!({"source": "{s2.confidence}", "test": "below", "n": 0.8})), Ok(false), "braces or not");
        assert_eq!(c(json!({"source": "s7.x", "test": "empty"})), Ok(true), "a step that didn't run: empty");
        assert_eq!(c(json!({"source": "mode", "test": "contains", "values": ["b"]})), Ok(true));
        assert_eq!((c(json!({"source": "panel", "test": "open"})), c(json!({"source": "panel", "test": "closed"}))), (Ok(true), Ok(false)));
        assert_eq!(c(json!({"source": "panel", "test": "contains"})), Err("If: unknown test contains".into()));
        assert_eq!(c(json!({"source": "app", "test": "is", "apps": ["EXCEL", "winword.exe"]})), Ok(true));
        assert_eq!(c(json!({"source": "app", "test": "is-not", "apps": ["winword"]})), Ok(true));
        assert_eq!(c(json!({"source": "app", "test": "is", "apps": []})), Ok(false), "no apps named: never one of them");
        assert_eq!(c(json!({"source": "title", "test": "contains", "values": ["inbox"]})), Ok(true));
        assert_eq!(c(json!({"source": "time", "test": "weekday", "days": ["mon", "FRI"]})), Ok(true), "Friday");
        assert_eq!(c(json!({"source": "time", "test": "weekday", "days": "fri"})), Ok(false));
        assert_eq!(c(json!({"source": "time", "test": "between", "from": "08:00", "to": "17:30"})), Ok(true));
        assert_eq!(c(json!({"source": "time", "test": "between", "from": "22:00", "to": "06:00"})), Ok(false));
        assert_eq!(c(json!({"source": "time", "test": "between", "from": "8", "to": "17:30"})), Err("If: not a time (HH:MM)".into()));
        assert_eq!(c(json!({"source": "time", "test": "contains", "values": ["09:"]})), Ok(true), "a text test: the {{time}} built-in");
        assert_eq!(c(json!({"source": "file", "test": "exists", "path": "there.md"})), Ok(true));
        assert_eq!(c(json!({"source": "file", "test": "missing", "path": "there.md"})), Ok(false));
        assert_eq!(c(json!({"source": "file", "test": "exists", "path": "bad"})), Err("If: not on a share".into()));
        assert_eq!(c(json!({"test": "regex", "pattern": "(["})), Err("If text: the pattern doesn't work".into()));
        // showIf has no file test
        let facts = Facts { file: None, ..facts };
        assert_eq!(condition(&json!({"source": "file", "test": "exists", "path": "there.md"}), &value, &facts), Err("If: unknown test exists".into()));
    }

    // Try it's why: the source by name, the test in the past tense, what was true for the panel, app, day, time and file
    #[test]
    fn condition_whys() {
        let vars = vars(&[("app", "Microsoft Excel"), ("date", "2026-10-20")]);
        let value = |k: &str| vars.get(k).cloned().unwrap_or_default();
        let facts = Facts { panel_open: false, app: "excel.exe", title: "", site: "", weekday: 0, minute: 9 * 60 + 5, file: None, ui_thread: false };
        let why = |cfg: Value, hit: bool| condition_why(&cfg, hit, &value, &facts);
        assert_eq!(why(json!({"values": ["invoice"]}), false), "the selected text didn't contain “invoice”");
        assert_eq!(why(json!({"source": "{prompt}", "test": "contains", "values": ["a", "", "b", "c"]}), true), "what you typed contained “a”, “b” or “c”");
        assert_eq!(why(json!({"source": "s3.text", "test": "not-contains", "values": ["x", "y"]}), true), "the text didn't contain “x” or “y”");
        assert_eq!(why(json!({"source": "s3.text", "test": "not-contains", "values": ["x"]}), false), "the text contained “x”");
        assert_eq!(
            (
                why(json!({"source": "s1.answer", "test": "is", "values": ["Yes"]}), true),
                why(json!({"source": "s1.q1", "test": "is", "values": ["No"]}), false)
            ),
            ("the AI answer was “Yes”".into(), "the value wasn't “No”".into())
        );
        assert_eq!(why(json!({"test": "contains", "values": []}), false), "the selected text had no words to look for");
        assert_eq!(why(json!({"source": "s1.answer", "test": "regex", "pattern": "x"}), true), "the AI answer matched the pattern");
        assert_eq!(why(json!({"source": "clipboard", "test": "link"}), false), "the clipboard wasn't a link");
        assert_eq!(why(json!({"source": "link", "test": "email"}), true), "the link was an email address");
        assert_eq!(why(json!({"source": "s2.value", "test": "number"}), true), "the value was a number");
        assert_eq!(why(json!({"source": "mode", "test": "empty"}), false), "mode wasn't empty");
        assert_eq!(why(json!({"source": "s4.choice", "test": "longer", "n": "3"}), true), "your choice was longer than 3 characters");
        assert_eq!(why(json!({"source": "result", "test": "shorter", "n": 1.9}), false), "the result wasn't shorter than 1 character");
        assert_eq!(why(json!({"source": "s2.confidence", "test": "above", "n": 80}), true), "the confidence was above 80%");
        assert_eq!(why(json!({"source": "s2.decision", "test": "equals", "n": 2}), false), "Jev's answer wasn't 2");
        assert_eq!(
            (why(json!({"source": "s2.q3_confidence", "test": "at-least", "n": 90}), true), why(json!({"source": "s2.x", "test": "at-least", "n": 9}), false)),
            ("the value was at least 90%".into(), "the value wasn't at least 9".into()),
            "a question's confidence: a percent"
        );
        assert_eq!(why(json!({"source": "date", "test": "below", "n": "5"}), false), "today's date wasn't below 5");
        assert_eq!(why(json!({"source": "panel", "test": "open"}), false), "the chat panel was closed");
        assert_eq!(why(json!({"source": "panel", "test": "closed"}), true), "the chat panel was closed");
        assert_eq!(why(json!({"source": "app", "test": "is-not", "apps": ["excel"]}), false), "the app in front was Microsoft Excel");
        assert_eq!(why(json!({"source": "time", "test": "weekday", "days": ["fri"]}), false), "today was Monday");
        assert_eq!(why(json!({"source": "time", "test": "between", "from": "08:00", "to": "17:00"}), true), "the time was 09:05");
        assert_eq!(why(json!({"source": "file", "test": "exists", "path": r"Notes\{date}.md"}), true), "2026-10-20.md was there");
        assert_eq!(why(json!({"source": "file", "test": "missing", "path": "a/b.txt"}), true), "b.txt wasn't there");
        assert_eq!(why(json!({"source": "title", "test": "empty"}), true), "the window title was empty");
        let value = |_: &str| String::new();
        assert_eq!(
            condition_why(&json!({"source": "app", "test": "is", "apps": ["x"]}), false, &value, &facts),
            "the app in front was excel",
            "no {{app}}: the exe's name"
        );
    }

    // The page's site: it or under one of `sites` (pure::site_in); an unknown site, or no sites named, is in none. Try it's
    // why never names the site or the list
    #[test]
    fn site_conditions() {
        let value = |_: &str| String::new();
        let youtube = Facts { panel_open: false, app: "chrome.exe", title: "", site: "m.youtube.com", weekday: 0, minute: 0, file: None, ui_thread: false };
        let unknown = Facts { site: "", ..youtube };
        let c = |cfg: Value| condition(&cfg, &value, &youtube);
        assert_eq!(c(json!({"source": "site", "test": "is", "sites": ["gitlab.com", "youtube.com"]})), Ok(true), "under one");
        assert_eq!(c(json!({"source": "site", "test": "is", "sites": ["https://www.YouTube.com/feed"]})), Ok(true), "an entry read as a host");
        assert_eq!(c(json!({"source": "site", "test": "is-not", "sites": ["youtube.com"]})), Ok(false));
        assert_eq!(
            (c(json!({"source": "site", "test": "is", "sites": ["google.com"]})), c(json!({"source": "site", "test": "is-not", "sites": ["google.com"]}))),
            (Ok(false), Ok(true)),
            "another site"
        );
        assert_eq!(
            (c(json!({"source": "site", "test": "is", "sites": []})), c(json!({"source": "site", "test": "is"}))),
            (Ok(false), Ok(false)),
            "no sites named: never one of them"
        );
        let u = |cfg: Value| condition(&cfg, &value, &unknown);
        assert_eq!(
            (u(json!({"source": "site", "test": "is", "sites": ["youtube.com"]})), u(json!({"source": "site", "test": "is-not", "sites": ["youtube.com"]}))),
            (Ok(false), Ok(true)),
            "no site known"
        );
        let (is, not) =
            (json!({"source": "site", "test": "is", "sites": ["youtube.com"]}), json!({"source": "site", "test": "is-not", "sites": ["youtube.com"]}));
        let why = |cfg: &Value, hit: bool| condition_why(cfg, hit, &value, &youtube);
        assert_eq!((why(&is, true), why(&not, false)), ("the page was one of those sites".into(), "the page was one of those sites".into()));
        assert_eq!((why(&is, false), why(&not, true)), ("the page wasn't one of those sites".into(), "the page wasn't one of those sites".into()));
        assert_eq!(condition_why(&not, true, &value, &unknown), "no page address was known");
        for w in [why(&is, true), why(&is, false), why(&not, true), why(&not, false), condition_why(&is, false, &value, &unknown)] {
            assert!(!w.contains("youtube"), "{w}");
        }
    }

    #[test]
    fn probe_paths() {
        let docs = Path::new(r"C:\Users\me\Documents");
        let env = |n: &str| (n == "APPDATA").then(|| r"C:\Users\me\AppData\Roaming".to_string());
        let v = vars(&[("selection", r"D:\Work\plan.txt"), ("share", r"\\evil\x"), ("date", "2026-10-20")]);
        let p = |t: &str| probe_path(t, &v, docs, &env);
        assert_eq!(p(r"Notes\{date}.md"), Ok(PathBuf::from(r"C:\Users\me\Documents\Notes\2026-10-20.md")));
        assert_eq!(p("{selection}"), Ok(PathBuf::from(r"D:\Work\plan.txt")), "a value may be a whole path");
        assert_eq!(p(r"%APPDATA%\x.json"), Ok(PathBuf::from(r"C:\Users\me\AppData\Roaming\x.json")));
        assert_eq!(p(r"..\..\x"), Ok(PathBuf::from(r"C:\Users\x")));
        for share in ["{share}", r"\\server\s\x", "//server/s/x", r"\\?\C:\x"] {
            assert_eq!(p(share), Err("If: not on a share".into()), "{share}");
        }
        assert_eq!(p("notes.txt:hidden"), Err("If: not a file name".into()));
        assert_eq!(p("  "), Err("If: no file chosen".into()));
    }

    #[test]
    fn set_names() {
        assert_eq!(set_name("mode"), Ok("mode".into()));
        assert_eq!(set_name(""), Err("Set a value: no name".into()));
        // An id is its own id, so a kept value's key reads back as itself
        for name in ["Email subject", "2nd mode", "Result", "größe", "S12", "A very long name for the value that has more"] {
            let id = set_name(name).unwrap();
            assert_eq!(set_name(&id), Ok(id.clone()), "{name}");
        }
        // A name of any script is one {name} in a template; a field after a step id stays ASCII
        let v = vars(&[("größe", "de"), ("имя_клиента", "Ада"), ("s2.x", "1")]);
        assert_eq!(expand_vars("{größe} {имя_клиента} {s2.x} {s2.ä} {nope_é}", &v, false), "de Ада 1 {s2.ä} {nope_é}");
    }

    // The cases the Settings page's setId judges too (settings/steps.js, tests/data-flow.test.js)
    #[test]
    fn shared_set_names() {
        let file: Value = serde_json::from_str(include_str!("../../../tests/fixtures/set-names.json")).unwrap();
        for c in file["cases"].as_array().unwrap() {
            let want = match c["id"].as_str() {
                Some(id) => Ok(id.to_string()),
                None => Err(format!("Set a value: {}", c["error"].as_str().unwrap())),
            };
            assert_eq!(set_name(c["name"].as_str().unwrap()), want, "{}", c["name"]);
        }
    }

    // An API call's reply keys and values, as the Settings page's apiKey judges them (settings/steps.js)
    #[test]
    fn shared_api_fields() {
        let file: Value = serde_json::from_str(include_str!("../../../tests/fixtures/api-call.json")).unwrap();
        let strings = |v: &Value| v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect::<Vec<_>>();
        for c in file["keys"].as_array().unwrap() {
            assert_eq!(api_keys(&strings(&c["paths"])), strings(&c["keys"]), "{}", c["paths"]);
        }
        let reply = &file["values"]["reply"];
        for c in file["values"]["cases"].as_array().unwrap() {
            let path = c["path"].as_str().unwrap();
            assert_eq!(api_value(reply, path).as_deref(), c["value"].as_str(), "{path}");
        }
    }

    #[test]
    fn api_header_lines() {
        let v = vars(&[("s1.value", "abc"), ("selection", "two\nlines")]);
        let got = api_headers("Authorization: Bearer {s1.value}\r\n\n  X-Mode :fast \nAccept: a:b", &v);
        let want = [("Authorization", "Bearer abc"), ("X-Mode", "fast"), ("Accept", "a:b")].map(|(n, v)| (n.to_string(), v.to_string()));
        assert_eq!(got, Ok(want.to_vec()));
        assert_eq!(api_headers("", &v), Ok(vec![]));
        assert_eq!(api_headers("just text", &v).unwrap_err(), "API call: a header needs Name: value");
        assert_eq!(api_headers(": x", &v).unwrap_err(), "API call: not a header name");
        assert_eq!(api_headers("Bad Name: x", &v).unwrap_err(), "API call: not a header name");
        assert_eq!(api_headers("X-Q: {selection}", &v).unwrap_err(), "API call: a header value can't hold a line break", "a value never adds a header");
    }

    #[test]
    fn api_bodies() {
        let sel = "say \"hi\"\r\nto C:\\x\t\u{1}";
        let v = vars(&[("selection", sel), ("s1.n", "3")]);
        let body = api_body("\n {\"text\": \"{selection}\", \"n\": {s1.n}}", &v);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["text"], sel, "{body}");
        assert_eq!(parsed["n"], 3);
        assert_eq!(api_body("[\"{selection}\"]", &v), r#"["say \"hi\"\r\nto C:\\x\t\u0001"]"#);
        assert_eq!(api_body("q={selection}&n={s1.n}", &v), format!("q={sel}&n=3"), "a form or plain body as it is");
        assert_eq!(api_body("{unknown}", &v), "{unknown}");
        assert_eq!(api_body(" {selection}", &v), format!(" {sel}"), "a whole body reference as it is");
        let v = vars(&[("s1.text", "{\"a\":1}"), ("selection", "x\"y")]);
        let body = api_body("{\"data\": {s1.text}, \"q\": \"a \\\"{selection}\\\" \\\\\", \"k\": \"{s1.text}\"}", &v);
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed, json!({"data": {"a": 1}, "q": "a \"x\"y\" \\", "k": "{\"a\":1}"}), "outside a string as it is: {body}");
    }

    // {key.<name>}: empty text everywhere unless the vars handed in hold it (only an API call's own copy does, N84);
    // a name outside a-z 0-9 _ is no reference
    #[test]
    fn key_references() {
        let v = vars(&[("selection", "x")]);
        assert_eq!(expand_vars("a{key.github}b {key.GitHub} {key.} {key.my_key_2}", &v, false), "ab {key.GitHub} {key.} ");
        assert_eq!(expand_vars("{key._x} {key.2a}", &v, false), "{key._x} {key.2a}", "a name starts with a-z");
        assert!(key_refs(&["{key._x} {key.2a}"]).is_empty() && key_ref("key._x").is_none());
        assert_eq!(run_args("--token {key.openai}", &v, false), Ok("--token \"\"".into()));
        let v = vars(&[("key.github", "t \"1\"")]);
        assert_eq!(api_body("{\"k\": \"{key.github}\"}", &v), r#"{"k": "t \"1\""}"#);
        assert_eq!(key_refs(&["{key.b}{key.a}", "{s1.x} {key.b} {key}"]), ["b", "a"]);
        assert_eq!((key_ref("key.a_1"), key_ref("key.A"), key_ref("s1.key")), (Some("a_1"), None, None));
    }

    // A reply that echoes a key loses it in each form the request carried it in, even one a removal would join
    #[test]
    fn scrubs_secrets() {
        let k = vec!["t/1 \"x\"".to_string()];
        let go = || false;
        assert_eq!(scrub("a t/1 \"x\" b t%2F1%20%22x%22 c {\"k\":\"t/1 \\\"x\\\"\"} d", &k, &go), "a  b  c {\"k\":\"\"} d");
        assert_eq!(scrub("t/1 t/1 \"x\"\"x\"", &k, &go), "", "joined halves");
        assert_eq!(scrub("keep", &[String::new()], &go), "keep");
        assert_eq!(scrub("a t/1 \"x\" b", &k, &|| true), "", "stopped: nothing, never the text unscrubbed");
        // Nested copies, each removal joining the next (A^d K B^d, 2 MB): one pass, not one per copy
        let key = "made-up-0123456789abcdefghijklmnopqrstuv";
        let (a, b) = key.split_at(20);
        let nested = format!("x{}{key}{}y", a.repeat(50_000), b.repeat(50_000));
        let start = crate::win::thread_cpu();
        // the stop only ends a slow pass, so a regression fails here instead of running for minutes
        let out = scrub(&nested, &[key.to_string()], &|| crate::win::thread_cpu() - start > std::time::Duration::from_secs(5));
        let took = crate::win::thread_cpu() - start;
        assert_eq!(out, "xy");
        assert!(took < std::time::Duration::from_secs(1), "{took:?} of CPU");
    }

    #[test]
    fn clips() {
        assert_eq!(clip("abc", 3), "abc");
        assert_eq!(clip("abcd", 3), "abc…");
        assert_eq!(clip("a😀b", 2), "a…", "never half a surrogate pair");
    }

    #[test]
    fn append_paths() {
        let roots = AppendRoots {
            documents: PathBuf::from(r"C:\Users\me\Documents"),
            forbidden: vec![PathBuf::from(r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup")],
        };
        let env = |n: &str| match n.to_ascii_uppercase().as_str() {
            "APPDATA" => Some(r"C:\Users\me\AppData\Roaming".to_string()),
            "EVIL" => Some(r"..\..\x".to_string()),
            _ => None,
        };
        let real = |p: &Path| p.to_path_buf();
        let v = vars(&[
            ("selection", r"..\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\x.cmd"),
            ("date", "2026-10-14"),
            ("prompt", "%APPDATA%"),
            ("abs", "C:/x.txt"),
        ]);
        let none = |_: &str| false;
        let p = |t: &str| append_path(t, &v, &none, &roots, &env, &real);
        assert_eq!(p("Notes.md"), Ok(PathBuf::from(r"C:\Users\me\Documents\Notes.md")));
        assert_eq!(p("Journal/{date}.md"), Ok(PathBuf::from(r"C:\Users\me\Documents\Journal\2026-10-14.md")), "forward slashes");
        assert_eq!(p("{selection}"), Err("Append: not into a script or program".into()));
        assert_eq!(p("{selection}.txt"), Ok(PathBuf::from(r"C:\Users\me\Documents\AppDataRoamingMicrosoftWindowsStart MenuProgramsStartupx.cmd.txt")));
        assert_eq!(p("{prompt}\\x.txt"), Ok(PathBuf::from(r"C:\Users\me\Documents\APPDATA\x.txt")), "a value's %VARS% stay text");
        assert_eq!(p("{abs}"), Ok(PathBuf::from(r"C:\Users\me\Documents\Cx.txt")), "a value is never absolute");
        assert_eq!(p("C:/Logs/{date}.log"), Ok(PathBuf::from(r"C:\Logs\2026-10-14.log")), "an absolute template with forward slashes");
        assert_eq!(p("%APPDATA%\\notes.txt"), Ok(PathBuf::from(r"C:\Users\me\AppData\Roaming\notes.txt")), "the template's own %VARS%");
        assert_eq!(p("..\\x.txt"), Err("Append: only inside Documents".into()));
        assert_eq!(p("%EVIL%.txt"), Err("Append: only inside Documents".into()));
        assert_eq!(p("%APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\a.txt"), Err("Append: not into the Startup folder".into()));
        assert_eq!(p("run.BAT. "), Err("Append: not into a script or program".into()), "trailing dots and spaces don't hide it");
        assert_eq!(p("x.pif"), Err("Append: not into a script or program".into()));
        assert_eq!(p("x.library-ms"), Err("Append: not into a script or program".into()));
        for t in [
            r"C:\Users\me\.bashrc",
            r"C:\Users\me\.ssh\config",
            r"C:\src\app\.git\hooks\pre-commit",
            "Code/.npmrc",
            r"C:\Users\x\.config\git\config",
            r"C:\Users\x\.CONFIG\Git\ignore",
            r"C:\Users\x\_vimrc",
            r"C:\Users\x\.GVimrc",
            "Code/.yarnrc.yml",
            r"C:\Users\x\.bash_aliases",
        ] {
            assert_eq!(p(t), Err("Append: not into a script or program".into()), "{t}: runs later");
        }
        assert_eq!(p("Code/.gitignore"), Ok(PathBuf::from(r"C:\Users\me\Documents\Code\.gitignore")), "not every dotfile");
        assert_eq!(p(r"C:\Users\x\.config\other\config"), Ok(PathBuf::from(r"C:\Users\x\.config\other\config")), "not every .config folder");
        assert_eq!(p("notes.vimrc.txt"), Ok(PathBuf::from(r"C:\Users\me\Documents\notes.vimrc.txt")), "only the whole name");
        assert_eq!(p("notes.txt:x.bat"), Err("Append: not a file name".into()), "no streams");
        assert_eq!(p("  "), Err("Append: no file chosen".into()));
        assert_eq!(p("{nothing}"), Ok(PathBuf::from(r"C:\Users\me\Documents\{nothing}")));
        // A share is refused as written, before `real` looks at it
        let untouched = |p: &Path| -> PathBuf { panic!("looked at {}", p.display()) };
        for share in [r"\\host\share\a.txt", "//host/share/a.txt", r"\\?\UNC\host\share\a.txt", r"\\.\C:\x.txt", r"\??\C:\x.txt"] {
            assert_eq!(append_path(share, &v, &none, &roots, &env, &untouched), Err("Append: not on a share".into()), "{share}");
        }
        // Read a file: the same path, inside Documents whatever the template says
        let r = |t: &str| read_path(t, &v, &none, &roots.documents, &env, &real);
        assert_eq!(r("Journal/{date}.md"), Ok(PathBuf::from(r"C:\Users\me\Documents\Journal\2026-10-14.md")));
        assert_eq!(r("run.ps1"), Ok(PathBuf::from(r"C:\Users\me\Documents\run.ps1")), "any type is read");
        assert_eq!(r("{selection}"), Ok(PathBuf::from(r"C:\Users\me\Documents\AppDataRoamingMicrosoftWindowsStart MenuProgramsStartupx.cmd")));
        assert_eq!(r(r"C:\Users\me\Documents\a.txt"), Ok(PathBuf::from(r"C:\Users\me\Documents\a.txt")));
        // Refused as written: nothing looks at a share (or anywhere outside Documents) first
        let untouched = |p: &Path| -> PathBuf { panic!("looked at {}", p.display()) };
        let v = vars(&[("host", "server"), ("share", r"\\evil\x")]);
        let env = |n: &str| (n == "HOMESHARE").then(|| r"\\server\home".to_string()).or_else(|| env(n));
        for out in [
            r"C:\Logs\x.log",
            r"%APPDATA%\notes.txt",
            r"..\x.txt",
            r"Notes\..\..\x.txt",
            r"\x.txt",
            "D:x.txt",
            r"\\server\share\x.txt",
            "//server/share/x.txt",
            r"\\{host}\share\x.txt",
            r"%HOMESHARE%\x.txt",
            r"\\?\UNC\server\share\x.txt",
            r"\\?\C:\Users\me\Documents\a.txt",
            r"\??\UNC\server\share\x.txt",
            r"\\.\pipe\x",
        ] {
            assert_eq!(read_path(out, &v, &none, &roots.documents, &env, &untouched), Err("Read a file: only inside Documents".into()), "{out}");
        }
        assert_eq!(
            read_path("{share}.txt", &v, &none, &roots.documents, &env, &real),
            Ok(PathBuf::from(r"C:\Users\me\Documents\evilx.txt")),
            "a value never makes a share"
        );
        // A trusted value (a path Save as a file gave) goes in whole, still under the same rules; others don't
        let v = vars(&[
            ("s1.path", r"C:\Users\me\Documents\Saved\a.txt"),
            ("s2.path", r"C:\Users\me\Documents\Saved\a.txt"),
            ("s3.path", r"\\evil\x\a.txt"),
            ("s4.path", r"C:\Windows\x.txt"),
        ]);
        let saved = |n: &str| n != "s2.path";
        let want = Ok(PathBuf::from(r"C:\Users\me\Documents\Saved\a.txt"));
        assert_eq!(
            (read_path("{s1.path}", &v, &saved, &roots.documents, &env, &real), append_path("{s1.path}", &v, &saved, &roots, &env, &real)),
            (want.clone(), want)
        );
        assert_eq!(
            read_path("{s2.path}", &v, &saved, &roots.documents, &env, &real),
            Ok(PathBuf::from(r"C:\Users\me\Documents\CUsersmeDocumentsSaveda.txt")),
            "not trusted"
        );
        assert_eq!(read_path("{s3.path}", &v, &saved, &roots.documents, &env, &untouched), Err("Read a file: only inside Documents".into()));
        assert_eq!(append_path("{s3.path}", &v, &saved, &roots, &env, &untouched), Err("Append: not on a share".into()));
        assert_eq!(read_path("{s4.path}", &v, &saved, &roots.documents, &env, &untouched), Err("Read a file: only inside Documents".into()));
        assert_eq!(r("notes.txt:x"), Err("Read a file: not a file name".into()));
        assert_eq!(r(" "), Err("Read a file: no file chosen".into()));
    }

    // Save as a file: into the folder open in Explorer or Documents, never Startup, never over a file
    #[test]
    fn save_file_rule() {
        let dir = std::env::temp_dir().join(format!("rondell-save-test-{}", std::process::id()));
        let (docs, explorer, startup) = (dir.join("Documents"), dir.join("Work"), dir.join("Startup"));
        for d in [&docs, &explorer, &startup.join("sub")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(docs.join("Note.txt"), "").unwrap();
        let roots = AppendRoots { documents: docs.clone(), forbidden: vec![startup.clone()] };
        let (real, exists) = (|p: &Path| p.to_path_buf(), |p: &Path| p.exists());
        let save =
            |name: &str, picture: bool, folder: &Path| save_path(name, if picture { Saving::Picture } else { Saving::Text }, folder, &roots, &real, &exists);
        assert_eq!(save("Note.txt", false, &docs), Ok(docs.join("Note (2).txt")), "never over a file");
        assert_eq!(save(" Note.txt ", false, &explorer), Ok(explorer.join("Note.txt")), "the folder open in Explorer");
        assert_eq!(save("Note", false, &docs), Ok(docs.join("Note (2).txt")), "text gets .txt");
        assert_eq!(save("Plan.md.", false, &docs), Ok(docs.join("Plan.md")), "a trailing dot goes, as Windows drops it");
        assert_eq!(save("Shot", true, &docs), Ok(docs.join("Shot.png")));
        assert_eq!(save("Shot.JPEG", true, &docs), Ok(docs.join("Shot.JPEG")), "a JPEG stays one");
        assert_eq!(save("Note.txt", true, &explorer), Ok(explorer.join("Note.png")), "a picture is a picture");
        assert_eq!(save("Plan.md", true, &explorer), Ok(explorer.join("Plan.md.png")));
        for into in [startup.clone(), startup.join("sub")] {
            assert_eq!(save("a.txt", false, &into), Err("Save as a file: not into the Startup folder".into()), "{}", into.display());
        }
        for name in [
            "",
            "  . ",
            "a/b.txt",
            r"..\x.txt",
            "C:x.txt",
            "a<b>.txt",
            "what?.txt",
            "tab\there",
            "CON",
            "nul.txt",
            "Com1.md",
            "lpt9",
            "COM¹.txt",
            "lpt³",
            "CONOUT$",
            "conin$.log",
        ] {
            assert_eq!(
                save(name, false, &docs),
                Err(format!("Save as a file: {}", if name.trim().trim_end_matches('.').is_empty() { "no name" } else { "not a file name" })),
                "{name:?}"
            );
        }
        for name in ["run.bat", "x.PS1 .", "tool.exe", "link.url", "x.LNK", "s.py", "a.Library-ms", "app.jar", "set.settingcontent-ms", "w.ahk"] {
            assert_eq!(save(name, false, &docs), Err("Save as a file: not a script or program".into()), "{name}");
            assert_eq!(save(name, true, &docs), Err("Save as a file: not a script or program".into()), "{name}");
        }
        // Find files' rule (rules::runs_when_opened) and Windows' last dot: a name that is only .cmd runs
        for name in [".cmd", "notes.wsb", "x.rdp", "x.ah2"] {
            assert_eq!(file_name(name, ""), Err("not a script or program"), "{name}");
        }
        assert_eq!(file_name("a.exe", "exe"), Ok("a.exe".into()), "its own type");
        assert_eq!(file_name(".profile", "profile"), Err("not a script or program"), "x.profile never becomes .profile");
        assert_eq!(save("a.txt", false, &docs.join(".git")), Err("Save as a file: not a script or program".into()), "nothing into a .git folder");
        assert_eq!(save("console.txt", false, &docs), Ok(docs.join("console.txt")), "only a whole device name");
        assert_eq!(save("v1..2 notes.md", false, &docs), Ok(docs.join("v1..2 notes.md")), "two dots in a name are no folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // One list with agent.js RUNS_LATER / RUNS_LATER_IN (tests/fixtures/runs-when-opened.json), its paths judged alike
    #[test]
    fn runs_later_is_the_fixture() {
        let file: Value = serde_json::from_str(include_str!("../../../tests/fixtures/runs-when-opened.json")).unwrap();
        let list = |k: &str| file["runsLater"][k].as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((list("names"), list("folders")), (RUNS_LATER.map(String::from).to_vec(), RUNS_LATER_IN.map(String::from).to_vec()));
        for c in file["runsLater"]["paths"].as_array().unwrap() {
            let path = c["path"].as_str().unwrap();
            assert_eq!(runs_later(Path::new(path)), c["runs"].as_bool().unwrap(), "{path}");
        }
    }

    // Rename files' and Convert images' files: whole local paths, once each; a share refused
    #[test]
    fn file_lists() {
        let list = "C:\\Pics\\a.png\r\n \"D:/x/b.jpg\" \nrelative\\c.png\n\nc:\\pics\\A.PNG\n\\\\?\\C:\\long\\d.png\n";
        let want: Vec<PathBuf> = [r"C:\Pics\a.png", r"D:\x\b.jpg", r"\\?\C:\long\d.png"].iter().map(PathBuf::from).collect();
        assert_eq!(file_list(list), Ok(want));
        for share in [r"\\server\share\a.png", "//server/share/a.png", r"\\?\UNC\server\share\a.png", r"\\?\unc\server\a.png"] {
            assert_eq!(file_list(&format!("C:\\a.png\n{share}")), Err("not on a network share"), "{share}");
        }
        assert_eq!(file_list("x.png\n:\n"), Ok(vec![]));
    }

    // Rename files' new names: the pattern's tokens, the extension kept, replace, Ask AI's names, the name rule, and
    // " (2)" for a name another file has or gets
    #[test]
    fn rename_plans() {
        let dir = PathBuf::from(r"C:\Pics");
        let files: Vec<PathBuf> = ["IMG_1.JPG", "IMG_2.jpg", "notes"].iter().map(|f| dir.join(f)).collect();
        let none = |_: &Path| false;
        let plan = |files: &[PathBuf], how: Renaming, exists: &dyn Fn(&Path) -> bool| rename_plan(files, &how, "2026-10-22", exists);
        let names = |how: Renaming| plan(&files, how, &none).map(|(_, n)| n);
        assert_eq!(
            names(Renaming::Pattern("Trip {n} {date}", 1)),
            Ok(vec!["Trip 1 2026-10-22.JPG".into(), "Trip 2 2026-10-22.jpg".into(), "Trip 3 2026-10-22".into()])
        );
        assert_eq!(
            names(Renaming::Pattern("{name}-{n}.{ext}", 1)),
            Ok(vec!["IMG_1-1.JPG".into(), "IMG_2-2.jpg".into(), "notes-3".into()]),
            "with {{ext}}: the whole name"
        );
        assert_eq!(names(Renaming::Pattern("Trip {n}", 9)), Ok(vec!["Trip 9.JPG".into(), "Trip 10.jpg".into(), "Trip 11".into()]), "{{n}} from its start");
        assert_eq!(names(Renaming::Pattern("{n}.png", 1)), Ok(vec!["1.png.JPG".into(), "2.png.jpg".into(), "3.png".into()]), "without {{ext}}: the type stays");
        assert_eq!(
            names(Renaming::Pattern("holiday.jpg", 1)),
            Ok(vec!["holiday.jpg".into(), "holiday (2).jpg".into(), "holiday (3).jpg".into()]),
            "its own type typed with the name, in any case: once"
        );
        assert_eq!(plan(&[dir.join("a.jpg.jpg")], Renaming::Pattern("{name}", 1), &none).map(|(p, _)| p.len()), Ok(0), "the type in its old name isn't typed");
        assert_eq!(
            names(Renaming::Pattern("{nam}{N}{name", 1)),
            Ok(vec!["{nam}{N}{name.JPG".into(), "{nam}{N}{name (2).jpg".into(), "{nam}{N}{name".into()]),
            "only the four tokens (the second takes (2): another case of the first)"
        );
        assert_eq!(
            plan(&files, Renaming::Pattern("{name}", 1), &none),
            Ok((vec![], vec!["IMG_1.JPG".into(), "IMG_2.jpg".into(), "notes".into()])),
            "unchanged: skipped"
        );
        // Replace: plain, case-sensitive, in the name without its extension; a pattern with $1
        let (pairs, n) = plan(&files, Renaming::Replace { find: "IMG_", with: "Photo ", regex: false }, &none).unwrap();
        assert_eq!((pairs.len(), n), (2, vec!["Photo 1.JPG".to_string(), "Photo 2.jpg".into(), "notes".into()]));
        assert_eq!(names(Renaming::Replace { find: "jpg", with: "x", regex: false }).unwrap()[1], "IMG_2.jpg", "never the extension");
        assert_eq!(
            names(Renaming::Replace { find: r"i)img_(\d+)", with: "$1 trip", regex: true }),
            Ok(vec!["1 trip.JPG".into(), "2 trip.jpg".into(), "notes".into()])
        );
        assert_eq!(names(Renaming::Replace { find: "([", with: "", regex: true }), Err("Rename files: the pattern doesn't work".into()));
        assert_eq!(names(Renaming::Replace { find: "", with: "x", regex: false }), Err("Rename files: nothing to find".into()));
        // Ask AI's names: one non-empty line a file, without an extension the file's is added, with one as given
        assert_eq!(names(Renaming::Names("Beach\n\n  Sunset.JPG \r\nList\n")), Ok(vec!["Beach.JPG".into(), "Sunset.JPG".into(), "List".into()]));
        assert_eq!(names(Renaming::Names("a\nb")), Err("Rename files: 2 names for 3 files".into()));
        assert_eq!(plan(&files[..1], Renaming::Names("a\nb"), &none), Err("Rename files: 2 names for 1 file".into()));
        assert_eq!(names(Renaming::Names(" ")), Err("Rename files: 0 names for 3 files".into()));
        // The name rule: never another folder, nothing Windows forbids, no new script or program type
        assert_eq!(names(Renaming::Names(concat!(r"..\x", "\nb\nc"))), Err("Rename files: not a file name".into()));
        assert_eq!(names(Renaming::Names("a\nb\nrun.cmd")), Err("Rename files: not a script or program".into()));
        assert_eq!(names(Renaming::Names("x.bat\nb\nc")), Err("Rename files: not a script or program".into()), "a picture never becomes a script");
        assert_eq!(names(Renaming::Pattern("CON", 1)), Err("Rename files: not a file name".into()));
        assert_eq!(
            plan(&[PathBuf::from(r"C:\t\go.bat")], Renaming::Pattern("{name} old", 1), &none).map(|(_, n)| n),
            Ok(vec!["go old.bat".into()]),
            "its own type stays"
        );
        assert_eq!(plan(&[PathBuf::from(r"C:\t\s.PY")], Renaming::Names("t"), &none).map(|(_, n)| n), Ok(vec!["t.PY".into()]), "any case of its type");
        assert_eq!(names(Renaming::Names("a\nb.app.jar\nc")), Err("Rename files: not a script or program".into()));
        // A bad part from a file's own old name: that file keeps its name, the others go on
        let odd = [PathBuf::from(r"C:\t\aux.tar.gz"), PathBuf::from(r"C:\t\b.gz")];
        assert_eq!(plan(&odd, Renaming::Pattern("{name}-{n}", 1), &none).map(|(p, n)| (p.len(), n)), Ok((1, vec!["aux.tar.gz".into(), "b-2.gz".into()])));
        assert_eq!(plan(&odd[..1], Renaming::Pattern("{name}", 1), &none).map(|(p, _)| p.len()), Ok(0), "a name it already had passes");
        assert_eq!(plan(&[PathBuf::from(r"C:\t\a..b.png")], Renaming::Pattern("{name} x", 1), &none).map(|(_, n)| n), Ok(vec!["a..b x.png".into()]));
        // Never over a file: another of this run's (any case), or one there, takes " (2)"; another folder's is no clash
        let (pairs, n) = plan(&files, Renaming::Pattern("Trip", 1), &none).unwrap();
        assert_eq!(n, ["Trip.JPG", "Trip (2).jpg", "Trip"]);
        assert!(pairs.iter().all(|(old, new)| old.parent() == new.parent() && new.parent() == Some(dir.as_path())), "never another folder");
        let there = |p: &Path| p.to_string_lossy().eq_ignore_ascii_case(r"C:\Pics\trip.jpg");
        assert_eq!(plan(&files, Renaming::Pattern("Trip", 1), &there).unwrap().1, ["Trip (2).JPG", "Trip (3).jpg", "Trip"]);
        let two = [PathBuf::from(r"C:\a\x.png"), PathBuf::from(r"C:\b\y.png")];
        assert_eq!(plan(&two, Renaming::Pattern("Same", 1), &none).unwrap().1, ["Same.png", "Same.png"]);
        // A change of case only: the file's own name, not another's
        let own = |p: &Path| p.to_string_lossy().eq_ignore_ascii_case(r"C:\Pics\img_1.jpg");
        let (pairs, _) = plan(&files[..1], Renaming::Pattern("img_1", 1), &own).unwrap();
        assert_eq!(pairs, [(dir.join("IMG_1.JPG"), dir.join("img_1.JPG"))]);
    }
}
