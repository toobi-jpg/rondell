// answers.db in the answers folder: the history, one row per answer page (newest first), with the answer's title
// and summary (title.rs) and a vector of them for telling which conversation a new prompt continues. It replaced
// history.json, imported once (then history.json.migrated). One connection behind one lock, which a turn, Remove,
// retention and titles hold for a whole read-change-write; a worker's, never the UI thread's.
// WAL, synchronous NORMAL, a 5 s busy timeout (as files/db.rs). index.html is still written from it, without vectors.
// A file that isn't a database (or is damaged) is set aside as answers.db.bad and a new one starts from
// history.json.migrated.
use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::{disk, history};
use crate::{paths, pure};

const VERSION: &str = "1";
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS answers(
        id INTEGER PRIMARY KEY,
        file TEXT NOT NULL UNIQUE COLLATE NOCASE,
        question TEXT NOT NULL DEFAULT '',
        label TEXT NOT NULL DEFAULT '',
        created TEXT NOT NULL DEFAULT '',
        updated TEXT,
        files TEXT NOT NULL DEFAULT '[]',
        sources INTEGER NOT NULL DEFAULT 0,
        usd REAL,
        error TEXT NOT NULL DEFAULT '',
        followups INTEGER NOT NULL DEFAULT 0,
        title TEXT NOT NULL DEFAULT '',
        summary TEXT NOT NULL DEFAULT '',
        titled_at TEXT,
        vec BLOB,
        vec_key TEXT,
        provider TEXT NOT NULL DEFAULT '');
    CREATE INDEX IF NOT EXISTS answers_updated ON answers(updated);";

// What the history page and the last answer read (no vectors)
const LINE: &str = "file, question, label, created, updated, files, sources, usd, error, followups, title, summary";

fn err(e: rusqlite::Error) -> String {
    format!("answers.db: {e}")
}

pub struct Db {
    c: Connection,
}

// A conversation a new prompt may continue (db::recent)
#[derive(Clone, Debug)]
pub struct Recent {
    pub file: String,
    pub question: String,
    pub title: String, // the model's, else pure::short_title of the question
    pub summary: String,
    pub updated: String,
    pub model: String,         // the conversation's model's name (its label's end)
    pub vec: Option<Vec<f32>>, // set_vec's, None until then (and again after a new title)
    pub vec_key: String,
}

static DB: Mutex<Option<Db>> = Mutex::new(None);

// The history's connection, opened (history.json imported) on first use. The lock is held through f: whatever f
// reads, changes and writes is one step for everyone else. Call it on a worker.
pub fn with<T>(f: impl FnOnce(&Db) -> Result<T, String>) -> Result<T, String> {
    let mut g: MutexGuard<Option<Db>> = DB.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(open(&paths::answers_dir())?);
    }
    f(g.as_ref().expect("opened"))
}

// The conversations a new prompt may continue: on `provider` (their cfg's: the prompt never goes to another), active in
// the last `window`, not failed, with a conversation to follow up (<page>.conv.json) and no turn running on it; newest
// activity first, at most `max`
pub fn recent(provider: &str, window: std::time::Duration, max: usize) -> Result<Vec<Recent>, String> {
    let dir = paths::answers_dir();
    let rows = with(|db| db.recent(provider, &disk::iso_ago(window.as_secs() as i64), max * 2))?;
    Ok(rows.into_iter().filter(|r| !super::is_running(&r.file) && disk::sibling(&dir.join(&r.file), ".conv.json").is_file()).take(max).collect())
}

pub fn open(dir: &Path) -> Result<Db, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("answers.db: {e}"))?;
    let path = dir.join("answers.db");
    let (c, fresh) = match connect(&path) {
        Ok(c) => (c, false),
        // Not a database or damaged: it and its WAL go aside (never deleted) and the history starts again
        Err(e) if unreadable(&e) => {
            let bad = set_aside(dir, &path).map_err(|why| format!("answers.db: {e} (can't be set aside: {why})"))?;
            disk::log(&format!("answers.db unreadable ({e}): set aside as {bad}, the history starts again"));
            (connect(&path).map_err(err)?, true)
        }
        Err(e) => return Err(err(e)),
    };
    let db = Db { c };
    if db.meta("version")?.is_none() {
        db.set_meta("version", VERSION)?;
    }
    // What history.json held is still in history.json.migrated: imported again (the answers since then aren't listed)
    if fresh {
        if let Some(text) = std::fs::read_to_string(dir.join("history.json.migrated")).ok().filter(|t| history::problem(t).is_none()) {
            let n = db.put_lines(&text)?;
            disk::log(&format!("history.json.migrated imported into the new answers.db ({n} answers)"));
        }
    }
    db.import(dir)?;
    if db.meta("logScrubbed")?.is_none() {
        disk::scrub_old_log(dir);
        db.set_meta("logScrubbed", &disk::now().iso())?;
    }
    Ok(db)
}

fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.execute_batch(TABLES)?;
    // A file from before the column
    if c.prepare("SELECT provider FROM answers LIMIT 0").is_err() {
        c.execute_batch("ALTER TABLE answers ADD COLUMN provider TEXT NOT NULL DEFAULT ''")?;
    }
    Ok(c)
}

fn unreadable(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if matches!(f.code, rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt))
}

// answers.db and its -wal / -shm renamed answers.db.bad (-wal, -shm), or bad2, … when that's taken (a stale WAL
// must never meet the new file): the name it got
fn set_aside(dir: &Path, path: &Path) -> Result<String, String> {
    let plus = |p: &Path, suffix: &str| {
        let mut s = p.as_os_str().to_owned();
        s.push(suffix);
        std::path::PathBuf::from(s)
    };
    let name = |n: usize| if n == 1 { "answers.db.bad".to_string() } else { format!("answers.db.bad{n}") };
    let free = |n: &usize| ["", "-wal", "-shm"].iter().all(|s| !plus(&dir.join(name(*n)), s).exists());
    let bad = (1..).find(free).map(name).unwrap_or_default();
    for suffix in ["-wal", "-shm", ""] {
        match std::fs::rename(plus(path, suffix), plus(&dir.join(&bad), suffix)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(bad)
}

// A history line's fields (history::entry) as a row's
fn line_of(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let (question, title): (String, String) = (r.get(1)?, r.get(10)?);
    let files: String = r.get(5)?;
    let usd: Option<f64> = r.get(7)?;
    let followups: i64 = r.get(9)?;
    let mut e = json!({
        "file": r.get::<_, String>(0)?, "question": question, "label": r.get::<_, String>(2)?, "created": r.get::<_, String>(3)?,
        "updated": r.get::<_, Option<String>>(4)?, "files": serde_json::from_str::<Value>(&files).unwrap_or_else(|_| json!([])),
        "sources": r.get::<_, i64>(6)?, "usd": usd, "error": r.get::<_, String>(8)?,
        "title": if title.is_empty() { pure::short_title(&question) } else { title }, "summary": r.get::<_, String>(11)?,
    });
    if followups > 0 {
        e["followups"] = followups.into();
    }
    if e["updated"].is_null() {
        e.as_object_mut().map(|o| o.remove("updated"));
    }
    Ok(e)
}

impl Db {
    fn meta(&self, k: &str) -> Result<Option<String>, String> {
        self.c.query_row("SELECT v FROM meta WHERE k = ?1", [k], |r| r.get(0)).optional().map_err(err)
    }

    fn set_meta(&self, k: &str, v: &str) -> Result<(), String> {
        self.c.execute("INSERT OR REPLACE INTO meta(k, v) VALUES (?1, ?2)", [k, v]).map(|_| ()).map_err(err)
    }

    // history.json, once: its lines oldest first (so the newest gets the highest id), a line already here kept unless
    // the file's is newer; then it's history.json.migrated. Only a missing file is no history: one that can't be read
    // now stays for the next start, one that doesn't parse is set aside as history.json.bad.
    fn import(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join("history.json");
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if e.kind() != std::io::ErrorKind::InvalidData => {
                disk::log(&format!("history.json not imported yet ({e})"));
                return Ok(());
            }
            Err(_) => String::from("\u{1}"), // not UTF-8: torn
        };
        if let Some(problem) = history::problem(&text) {
            disk::log(&format!("history.json unreadable ({problem}): set aside as history.json.bad"));
            let _ = std::fs::rename(&path, dir.join("history.json.bad"));
            return Ok(());
        }
        let n = self.put_lines(&text)?;
        self.set_meta("import", &disk::now().iso())?;
        match std::fs::rename(&path, dir.join("history.json.migrated")) {
            Ok(()) => disk::log(&format!("history.json imported into answers.db ({n} answers)")),
            Err(e) => disk::log(&format!("history.json imported, not renamed ({e})")),
        }
        Ok(())
    }

    // A history file's lines, oldest first (so the newest gets the highest id): how many
    fn put_lines(&self, text: &str) -> Result<usize, String> {
        let lines = history::list(text);
        let tx = self.c.unchecked_transaction().map_err(err)?;
        let mut n = 0;
        for line in lines.iter().rev().filter(|l| l["file"].as_str().is_some_and(|f| !f.is_empty())) {
            self.put(line, true)?;
            n += 1;
        }
        tx.commit().map_err(err)?;
        Ok(n)
    }

    // A history line in (history::entry's shape, and a turn's `provider`: its conversation's, kept when a line has
    // none). A turn's (import: false) replaces the row's fields and asks for a new title; an imported one only replaces
    // an older row.
    pub fn put(&self, e: &Value, import: bool) -> Result<(), String> {
        let s = |k: &str| e[k].as_str().unwrap_or("").to_string();
        let files = if e["files"].is_array() { e["files"].to_string() } else { "[]".into() };
        self.c
            .execute(
                "INSERT INTO answers(file, question, label, created, updated, files, sources, usd, error, followups, provider)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?12)
                 ON CONFLICT(file) DO UPDATE SET question = ?2, label = ?3, created = ?4, updated = ?5, files = ?6, sources = ?7,
                     usd = ?8, error = ?9, followups = ?10, titled_at = CASE WHEN ?11 THEN titled_at END,
                     provider = CASE WHEN ?12 = '' THEN provider ELSE ?12 END
                 WHERE NOT ?11 OR answers.updated IS NULL OR ?5 > answers.updated",
                params![
                    s("file"),
                    s("question"),
                    s("label"),
                    s("created"),
                    e["updated"].as_str(),
                    files,
                    e["sources"].as_i64().unwrap_or(0),
                    e["usd"].as_f64(),
                    s("error"),
                    e["followups"].as_i64().unwrap_or(0),
                    import,
                    s("provider")
                ],
            )
            .map(|_| ())
            .map_err(err)
    }

    // Every line, newest first by when it began (an imported chat among the answers of its time; Rondell's own lines
    // are in the order they were written anyway)
    pub fn entries(&self) -> Result<Vec<Value>, String> {
        let mut st = self.c.prepare(&format!("SELECT {LINE} FROM answers ORDER BY created DESC, id DESC")).map_err(err)?;
        let rows = st.query_map([], line_of).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // Every line, the last written first (the last answer: `created` is local time, which travel and summer time move),
    // a turn's before an imported chat's (an import writes its lines without a provider, a turn with one)
    pub fn latest(&self) -> Result<Vec<Value>, String> {
        let mut st = self.c.prepare(&format!("SELECT {LINE} FROM answers ORDER BY provider != '' DESC, id DESC")).map_err(err)?;
        let rows = st.query_map([], line_of).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    pub fn delete(&self, files: &[String]) -> Result<(), String> {
        for f in files {
            self.c.execute("DELETE FROM answers WHERE file = ?1", [f]).map_err(err)?;
        }
        Ok(())
    }

    // The page's `updated` and whether it has its title: None when it isn't in the history
    pub fn title_state(&self, file: &str) -> Result<Option<(Option<String>, bool)>, String> {
        self.c.query_row("SELECT updated, titled_at IS NOT NULL FROM answers WHERE file = ?1", [file], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(err)
    }

    // The page's title from the small model (or its import); None until it has one (the panel keeps the question's start)
    pub fn title(&self, file: &str) -> Result<Option<String>, String> {
        self.c.query_row("SELECT title FROM answers WHERE file = ?1 AND title != ''", [file], |r| r.get(0)).optional().map_err(err)
    }

    // The newest page without its title, leaving out `skip`
    pub fn untitled(&self, skip: &[String]) -> Result<Option<String>, String> {
        let mut st = self.c.prepare("SELECT file FROM answers WHERE titled_at IS NULL ORDER BY id DESC").map_err(err)?;
        let mut rows = st.query([]).map_err(err)?;
        while let Some(r) = rows.next().map_err(err)? {
            let f: String = r.get(0).map_err(err)?;
            if !skip.iter().any(|s| s.eq_ignore_ascii_case(&f)) {
                return Ok(Some(f));
            }
        }
        Ok(None)
    }

    // The title and summary, only if the page wasn't written since `updated` (a follow-up's turn asks again); its
    // vector goes, it was of the old ones. An empty title keeps the question's start. false: it changed meanwhile.
    pub fn set_title(&self, file: &str, updated: Option<&str>, title: &str, summary: &str) -> Result<bool, String> {
        self.c
            .execute(
                "UPDATE answers SET title = ?3, summary = ?4, titled_at = ?5, vec = NULL, vec_key = NULL WHERE file = ?1 AND updated IS ?2",
                params![file, updated, title, summary, disk::now().iso()],
            )
            .map(|n| n > 0)
            .map_err(err)
    }

    // The conversation's vector (f32, little-endian) and what made it (session.rs: builtin::embedder's key and a hash of
    // its text's parts)
    pub fn set_vec(&self, file: &str, vec: &[f32], key: &str) -> Result<(), String> {
        let blob: Vec<u8> = vec.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.c.execute("UPDATE answers SET vec = ?2, vec_key = ?3 WHERE file = ?1", params![file, blob, key]).map(|_| ()).map_err(err)
    }

    // Conversations on `provider` active since `since` (an ISO time, disk::iso_ago) that didn't fail, newest activity
    // first, at most `max` (db::recent leaves out what can't be continued). A row without its provider (written before
    // it was kept) is never one.
    pub fn recent(&self, provider: &str, since: &str, max: usize) -> Result<Vec<Recent>, String> {
        let mut st = self
            .c
            .prepare(
                "SELECT file, question, title, summary, updated, vec, coalesce(vec_key, ''), label FROM answers
                 WHERE provider = ?3 AND provider != '' AND updated >= ?1 AND error = '' ORDER BY updated DESC, id DESC LIMIT ?2",
            )
            .map_err(err)?;
        let rows = st
            .query_map(params![since, max as i64, provider], |r| {
                let (question, title): (String, String) = (r.get(1)?, r.get(2)?);
                let vec: Option<Vec<u8>> = r.get(5)?;
                let label: String = r.get(7)?;
                Ok(Recent {
                    file: r.get(0)?,
                    title: if title.is_empty() { pure::short_title(&question) } else { title },
                    question,
                    summary: r.get(3)?,
                    updated: r.get(4)?,
                    model: label.rsplit_once(" · ").map_or("", |(_, m)| m).to_string(),
                    vec: vec.map(|b| b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()),
                    vec_key: r.get(6)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rondell-answers-db-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn files(e: &[Value]) -> Vec<&str> {
        e.iter().map(|l| l["file"].as_str().unwrap()).collect()
    }

    #[test]
    fn imports_history_json_once() {
        let dir = tmp("import");
        let hist = json!([
            {"file": "new.html", "question": "Why does Rust need lifetime annotations here when the compiler could infer them?", "label": "Quick Search · Sonnet",
             "created": "2026-10-11T18:15:00", "updated": "2026-10-12T08:00:00", "files": ["main.rs"], "sources": 0, "usd": 0.012, "error": "", "followups": 2},
            {"file": "old.html", "question": "Q", "label": "L", "created": "2026-10-10T08:02:00", "files": [], "sources": 5, "usd": null, "error": ""},
        ]);
        std::fs::write(dir.join("history.json"), hist.to_string()).unwrap();
        let db = open(&dir).unwrap();
        assert!(!dir.join("history.json").exists() && dir.join("history.json.migrated").exists(), "set aside once imported");
        let e = db.entries().unwrap();
        assert_eq!(files(&e), ["new.html", "old.html"], "newest first, as the file had them");
        assert_eq!((e[0]["files"].clone(), e[0]["followups"].clone(), e[0]["usd"].clone()), (json!(["main.rs"]), json!(2), json!(0.012)));
        assert!(e[1]["usd"].is_null() && e[1].get("updated").is_none() && e[1].get("followups").is_none(), "{}", e[1]);
        assert_eq!(e[0]["title"], "Why does Rust need lifetime annotations here when the…", "until it has one: the question's start");
        // An older build wrote history.json again: imported again, a newer row kept, a newer line taken
        db.put(&json!({"file": "new.html", "question": "Q2", "updated": "2026-10-13T09:00:00"}), false).unwrap();
        let again = json!([{"file": "new.html", "question": "stale", "updated": "2026-10-12T08:00:00"}, {"file": "old.html", "question": "Q3", "updated": "2026-10-14T09:00:00"}]);
        std::fs::write(dir.join("history.json"), again.to_string()).unwrap();
        drop(db);
        let db = open(&dir).unwrap();
        let e = db.entries().unwrap();
        assert_eq!((e[0]["question"].as_str(), e[1]["question"].as_str()), (Some("Q2"), Some("Q3")));
        // A torn file is set aside; one that can't be read now (here: a folder) is never written over
        std::fs::write(dir.join("history.json"), "[{\"file\":\"a.ht").unwrap();
        drop(db);
        let db = open(&dir).unwrap();
        assert!(dir.join("history.json.bad").exists() && db.entries().unwrap().len() == 2);
        std::fs::create_dir(dir.join("history.json")).unwrap();
        drop(db);
        let db = open(&dir).unwrap();
        assert!(dir.join("history.json").is_dir() && db.entries().unwrap().len() == 2, "an unreadable history stays where it is");
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn titles_vectors_and_recent() {
        let dir = tmp("titles");
        let db = open(&dir).unwrap();
        let line = |file: &str, updated: &str, error: &str| json!({"file": file, "question": format!("About {file}"), "updated": updated, "error": error, "label": "Quick Search · Claude Opus 5.5", "provider": "anthropic"});
        db.put(&line("a.html", "2026-10-16T09:00:00", ""), false).unwrap();
        db.put(&line("b.html", "2026-10-16T10:00:00", ""), false).unwrap();
        db.put(&line("c.html", "2026-10-16T10:30:00", "Stopped."), false).unwrap();
        assert_eq!(db.untitled(&[]).unwrap().as_deref(), Some("c.html"), "newest first");
        assert_eq!(db.untitled(&["C.HTML".into()]).unwrap().as_deref(), Some("b.html"));
        // A follow-up wrote the page meanwhile: the title isn't written
        assert!(!db.set_title("b.html", Some("2026-10-16T09:59:00"), "Old", "x").unwrap());
        assert_eq!(db.title("b.html").unwrap(), None, "no title yet: the panel keeps the page's own");
        assert!(db.set_title("b.html", Some("2026-10-16T10:00:00"), "Lifetimes", "Why Rust asks for them.").unwrap());
        assert_eq!(db.title_state("b.html").unwrap(), Some((Some("2026-10-16T10:00:00".into()), true)));
        assert_eq!(db.title("B.HTML").unwrap().as_deref(), Some("Lifetimes"), "the panel's header, by the page's name in any case");
        assert_eq!(db.title("gone.html").unwrap(), None);
        db.set_vec("b.html", &[0.5, -1.0], "e5 key").unwrap();
        let r = db.recent("anthropic", "2026-10-16T09:30:00", 10).unwrap();
        assert_eq!(r.iter().map(|x| x.file.as_str()).collect::<Vec<_>>(), ["b.html"], "in the window, not failed");
        assert_eq!(
            (r[0].title.as_str(), r[0].summary.as_str(), r[0].vec.clone(), r[0].vec_key.as_str()),
            ("Lifetimes", "Why Rust asks for them.", Some(vec![0.5, -1.0]), "e5 key")
        );
        assert_eq!(r[0].model, "Claude Opus 5.5", "the model's name, from the label");
        assert_eq!(db.recent("anthropic", "2026-10-16T08:00:00", 1).unwrap()[0].file, "b.html", "at most max, newest activity first");
        // Only the provider's conversations: built-in and local are each their own; a line without one (abandoned at
        // startup, imported) keeps the turn's, and a row that never had one is nobody's
        for other in ["builtin", "local", "openai", ""] {
            assert!(db.recent(other, "2026-10-16T08:00:00", 10).unwrap().is_empty(), "{other}");
        }
        db.put(&json!({"file": "d.html", "question": "Q", "updated": "2026-10-16T10:40:00", "error": "", "provider": "builtin"}), false).unwrap();
        db.put(&json!({"file": "d.html", "question": "Q", "updated": "2026-10-16T10:41:00", "error": ""}), false).unwrap();
        db.put(&json!({"file": "e.html", "question": "Q", "updated": "2026-10-16T10:42:00", "error": ""}), false).unwrap();
        assert_eq!(db.recent("builtin", "2026-10-16T08:00:00", 10).unwrap().iter().map(|x| x.file.as_str()).collect::<Vec<_>>(), ["d.html"]);
        assert_eq!(db.recent("anthropic", "2026-10-16T08:00:00", 10).unwrap().len(), 2, "b and a");
        db.delete(&["d.html".into(), "e.html".into()]).unwrap();
        // A follow-up's turn: a new title is asked for, the old one shows until then; a new title drops the vector
        db.put(&line("b.html", "2026-10-16T11:00:00", ""), false).unwrap();
        assert_eq!(db.title_state("b.html").unwrap(), Some((Some("2026-10-16T11:00:00".into()), false)));
        assert_eq!(db.entries().unwrap().iter().find(|e| e["file"] == "b.html").unwrap()["title"], "Lifetimes");
        assert!(db.set_title("b.html", Some("2026-10-16T11:00:00"), "", "").unwrap());
        let e = db.entries().unwrap();
        assert_eq!(e.iter().find(|e| e["file"] == "b.html").unwrap()["title"], "About b.html", "an empty title: the question's start");
        assert_eq!(db.title("b.html").unwrap(), None, "titled, but empty: nothing for the panel");
        assert!(db.recent("anthropic", "2026-10-16T09:30:00", 10).unwrap()[0].vec.is_none());
        db.delete(&["a.html".into(), "B.html".into()]).unwrap();
        assert_eq!(files(&db.entries().unwrap()), ["c.html"]);
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // An answers.db that isn't a database: it and its WAL go aside (a second one beside the first), and the history
    // starts again from history.json.migrated; a file from before the provider column gets it
    #[test]
    fn an_unreadable_db_is_set_aside() {
        let dir = tmp("bad");
        let migrated = json!([{"file": "kept.html", "question": "Q", "label": "L", "created": "2026-10-10T08:02:00", "updated": "2026-10-10T08:02:00"}]);
        std::fs::write(dir.join("history.json.migrated"), migrated.to_string()).unwrap();
        for (round, bad) in [(1, "answers.db.bad"), (2, "answers.db.bad2")] {
            std::fs::write(dir.join("answers.db"), format!("not a database, round {round}").repeat(200)).unwrap();
            let db = open(&dir).unwrap();
            assert_eq!(files(&db.entries().unwrap()), ["kept.html"], "round {round}");
            drop(db);
            assert!(std::fs::read_to_string(dir.join(bad)).unwrap().starts_with(&format!("not a database, round {round}")), "kept, never deleted");
            assert!(dir.join("history.json.migrated").exists(), "kept for another time");
        }
        assert!(std::fs::read_to_string(dir.join("answers.db.bad")).unwrap().starts_with("not a database, round 1"), "the first one stays");
        // Its WAL and shared memory go with it, under the same free name
        let aside = dir.join("aside");
        std::fs::create_dir_all(&aside).unwrap();
        for (f, text) in [("answers.db", "db"), ("answers.db-wal", "wal"), ("answers.db-shm", "shm"), ("answers.db.bad-shm", "older")] {
            std::fs::write(aside.join(f), text).unwrap();
        }
        assert_eq!(set_aside(&aside, &aside.join("answers.db")).as_deref(), Ok("answers.db.bad2"), "a name none of the three has");
        for (f, text) in [("answers.db.bad2", "db"), ("answers.db.bad2-wal", "wal"), ("answers.db.bad2-shm", "shm"), ("answers.db.bad-shm", "older")] {
            assert_eq!(std::fs::read_to_string(aside.join(f)).unwrap(), text, "{f}");
        }
        assert!(!aside.join("answers.db-wal").exists() && !aside.join("answers.db").exists());
        // A file from before the column: migrated, its rows nobody's for routing until a turn writes them
        let old = dir.join("old");
        std::fs::create_dir_all(&old).unwrap();
        let c = Connection::open(old.join("answers.db")).unwrap();
        c.execute_batch("CREATE TABLE answers(id INTEGER PRIMARY KEY, file TEXT NOT NULL UNIQUE COLLATE NOCASE, question TEXT NOT NULL DEFAULT '',
            label TEXT NOT NULL DEFAULT '', created TEXT NOT NULL DEFAULT '', updated TEXT, files TEXT NOT NULL DEFAULT '[]', sources INTEGER NOT NULL DEFAULT 0,
            usd REAL, error TEXT NOT NULL DEFAULT '', followups INTEGER NOT NULL DEFAULT 0, title TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '',
            titled_at TEXT, vec BLOB, vec_key TEXT); INSERT INTO answers(file, updated) VALUES ('o.html', '2026-10-16T10:00:00');").unwrap();
        drop(c);
        let db = open(&old).unwrap();
        assert!(db.recent("anthropic", "2026-10-16T08:00:00", 10).unwrap().is_empty());
        db.put(&json!({"file": "o.html", "question": "Q", "updated": "2026-10-16T10:05:00", "error": "", "provider": "anthropic"}), false).unwrap();
        assert_eq!(db.recent("anthropic", "2026-10-16T08:00:00", 10).unwrap().len(), 1);
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
