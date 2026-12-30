// The index: one SQLite file (paths::index_file), WAL, written only by the indexer's thread; searches read it on their
// own connection. `files` holds what the walk found and what was read and embedded; `fts` (FTS5, contentless, Unicode
// words with diacritics folded: "cafe" finds "café") holds each file's name, folder and snippet as words
// (rank::fts_text); `body` (FTS5 too, a table of its own so a word's start is looked up only among names, folders and
// snippets: over every word of every text that's a slow scan) the rest of its text; `chunks` a prose file's text in pieces,
// each with a vector of its own; `images` the pictures and scanned PDFs whose text the OCR read (or left: too small, an
// asset, unreadable), so each is read once; its text is the file's (snippet, body, chunks). Paths and folders are matched by their lowercase `key` and `folder_key`, written from Rust's
// to_lowercase (SQLite's NOCASE folds ASCII only: "übung" and "Übung" would be two files). The index is a cache: a
// file of another schema is started again. The files opened from the Find files bar are in a file of their own beside
// it (opened_file), written by the open's worker: a second writer here would fail the indexer's read-then-write
// transactions (SQLITE_BUSY_SNAPSHOT, which no busy timeout waits out).
use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = "3";
// The keyword rows' version in meta `grams`: an index without it holds Chinese, Japanese and Thai runs as one word
// each (before rank's grams) and is rebuilt once from what it stores (Db::regram), never started again
pub const GRAMS: &str = "1";

// A file's state
pub const NEW: i64 = 0; // found; its content isn't read yet
pub const READ: i64 = 1; // its snippet is read (or it's name only): its embedding is next
                         // 2: embedded (vec), or its embedding failed for good (no vec)

const META: &str = "CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT NOT NULL);";
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS files(
        id INTEGER PRIMARY KEY,
        key TEXT NOT NULL UNIQUE,
        path TEXT NOT NULL,
        folder_key TEXT NOT NULL,
        folder TEXT NOT NULL,
        name TEXT NOT NULL,
        ext TEXT NOT NULL,
        kind TEXT NOT NULL,
        size INTEGER NOT NULL,
        mtime INTEGER NOT NULL,
        state INTEGER NOT NULL,
        snippet TEXT,
        vec BLOB,
        scale REAL,
        cloud INTEGER NOT NULL DEFAULT 0,
        late INTEGER NOT NULL DEFAULT 0);
    CREATE INDEX IF NOT EXISTS files_folder ON files(folder_key);
    CREATE INDEX IF NOT EXISTS files_todo ON files(state, mtime);
    CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(name, folder, snippet, content='', contentless_delete=1,
        tokenize='unicode61 remove_diacritics 2');
    CREATE VIRTUAL TABLE IF NOT EXISTS body USING fts5(text, content='', contentless_delete=1,
        tokenize='unicode61 remove_diacritics 2');
    CREATE VIRTUAL TABLE IF NOT EXISTS body_words USING fts5vocab(body, row);
    CREATE TABLE IF NOT EXISTS chunks(
        id INTEGER PRIMARY KEY,
        file INTEGER NOT NULL,
        ord INTEGER NOT NULL,
        text TEXT NOT NULL,
        vec BLOB,
        scale REAL);
    CREATE INDEX IF NOT EXISTS chunks_file ON chunks(file);
    CREATE TABLE IF NOT EXISTS images(file INTEGER PRIMARY KEY, state INTEGER NOT NULL);";

// A picture's (or scanned PDF's) row in `images`: its text was read, or it was left out, each for good; skipped for this
// run (online-only or on a network share: looked at again at the next start); late once (its helper didn't answer in
// time: tried again at the next start, left if it's late again). retry_pictures makes the last two due again.
pub const PICTURE_LEFT: i64 = 0;
pub const PICTURE_READ: i64 = 1;
pub const PICTURE_SKIPPED: i64 = 2;
pub const PICTURE_LATE: i64 = 3;
const PICTURE_RETRY: i64 = 4;
// A PDF with less text than this is a scan: its pages are read by the OCR
pub const SCANNED_UNDER: i64 = 100;
// A PDF whose read ran late (`late`: its helper silent past text.rs's WAIT) is name-only until it's read again; the
// LATE_TRIES-th time it stays as read with no text
pub const LATE_TRIES: i64 = 3;
// Deleted rows leave free pages, which SQLite reuses but never gives back to the disk. A file that gives them back in
// steps (auto_vacuum INCREMENTAL) does so from RECLAIM_FROM free on, STEP at a time (each step its own short write),
// then to the last page. An older file switches with one VACUUM, which rewrites it in one write holding the index's
// write lock: only once a quarter of it (VACUUM_SHARE) and VACUUM_FROM are free. Its stop is asked each VACUUM_ASK of
// SQLite's steps.
const RECLAIM_FROM: i64 = 16 << 20;
const STEP: i64 = 4 << 20;
const VACUUM_SHARE: i64 = 4;
const VACUUM_FROM: i64 = 64 << 20;
const VACUUM_ASK: i32 = 1000;
// A WAL a checkpoint starts over is cut to this, so it shrinks even when a search keeps a TRUNCATE from getting through
const WAL_LIMIT: i64 = 4 << 20;

thread_local! {
    // SQLite said on this thread the file isn't a database or is malformed (take_unreadable)
    static UNREADABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn err(e: rusqlite::Error) -> String {
    if matches!(e.sqlite_error_code(), Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)) {
        UNREADABLE.set(true);
    }
    format!("File index: {e}")
}

// Whether an error since the last call found the index unreadable (the indexer's thread asks: it starts it again)
pub fn take_unreadable() -> bool {
    UNREADABLE.replace(false)
}

// The index's files gone, its WAL first (a stale one must never meet a new file): an unreadable index starts again
pub fn remove(path: &std::path::Path) -> Result<(), String> {
    for suffix in ["-wal", "-shm", ""] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("File index: {e}")),
            _ => {}
        }
    }
    Ok(())
}

pub struct Db {
    pub c: Connection,
}

// What the index knows of a file
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    pub id: i64,
    pub size: i64,
    pub mtime: i64,
    pub cloud: bool, // name only while a cloud placeholder or offline: read once it's here
}

// A file the walk found
pub struct NewFile<'a> {
    pub path: &'a str,
    pub folder: &'a str,
    pub name: &'a str,
    pub ext: &'a str,
    pub kind: &'a str,
    pub size: i64,
    pub mtime: i64,
    pub state: i64,
    pub cloud: bool,
    pub words: (&'a str, &'a str), // the name and folder as the keyword index holds them
}

// A file whose content or embedding is next
pub struct Todo {
    pub id: i64,
    pub path: String,
    pub folder: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub mtime: i64,
    pub state: i64,
    pub snippet: String,
    pub body: String,               // the rest of its text, from the reader to the writer
    pub chunks: Vec<(i64, String)>, // its chunks to embed with it (id, text)
}

// A picture or a scanned PDF whose text the OCR reads next
pub struct Picture {
    pub id: i64,
    pub path: String,
    pub folder: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub snippet: String, // a PDF's own text (under SCANNED_UNDER)
    pub retry: bool,     // it was late once before
}

// For search's filters and its vector cache
#[derive(Clone, Debug)]
pub struct Meta {
    pub id: i64,
    pub ext: String,
    pub kind: String,
    pub mtime: i64,
    pub folder: String,
}

// The file's pages: all, free and their size; steps: it gives free pages back in steps (auto_vacuum INCREMENTAL)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pages {
    pub all: i64,
    pub free: i64,
    pub size: i64,
    pub steps: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Compact {
    Vacuum, // the whole file rewritten once (Db::vacuum)
    Step,   // up to STEP of free pages given back (Db::reclaim)
}

impl Pages {
    // The bytes in use
    pub fn data(&self) -> i64 {
        (self.all - self.free) * self.size
    }

    // What its free pages are due for; begun: a run of steps is under way (it goes on to the last page)
    pub fn due(&self, begun: bool) -> Option<Compact> {
        let free = self.free * self.size;
        if self.steps {
            (self.free > 0 && (begun || free >= RECLAIM_FROM)).then_some(Compact::Step)
        } else {
            (free >= VACUUM_FROM && self.free * VACUUM_SHARE >= self.all).then_some(Compact::Vacuum)
        }
    }
}

// The index (only the indexer's thread opens it). One SQLite can't read (not a database, malformed) is a cache: its
// files go and it starts again, as for another schema.
pub fn open(path: &std::path::Path) -> Result<Db, String> {
    take_unreadable();
    open_at(path).or_else(|e| {
        if !take_unreadable() {
            return Err(e);
        }
        crate::log("file search: the index was unreadable; it starts again");
        remove(path)?;
        open_at(path)
    })
}

fn open_at(path: &std::path::Path) -> Result<Db, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let c = Connection::open(path).map_err(err)?;
    c.busy_timeout(std::time::Duration::from_secs(5)).map_err(err)?;
    // Free pages go back to the disk in steps (Pages::due): a new file takes it before anything is written, an older
    // one with the VACUUM that switches it (this connection's)
    c.pragma_update(None, "auto_vacuum", "INCREMENTAL").map_err(err)?;
    c.pragma_update(None, "journal_mode", "WAL").map_err(err)?;
    c.pragma_update(None, "synchronous", "NORMAL").map_err(err)?;
    c.pragma_update(None, "journal_size_limit", WAL_LIMIT).map_err(err)?;
    let db = Db { c };
    // Another schema (or none yet): its tables go before this one's are made
    db.c.execute_batch(META).map_err(err)?;
    let fresh = db.meta("schema")?.as_deref() != Some(SCHEMA);
    if fresh {
        db.c.execute_batch(
            "DROP TABLE IF EXISTS fts; DROP TABLE IF EXISTS body_words; DROP TABLE IF EXISTS body; DROP TABLE IF EXISTS chunks; DROP TABLE IF EXISTS images; DROP TABLE IF EXISTS files;
             DELETE FROM meta;",
        )
            .map_err(err)?;
    }
    db.c.execute_batch(TABLES).map_err(err)?;
    // An index from before `cloud` (a file name only while it's a cloud placeholder or offline): the column comes in
    // place, and every file the walk left name only for other reasons than its type is taken for one, so the next walk
    // reads those that are here now (a downloaded file's size and time stay as they were)
    let has_cloud: bool = db.c.query_row("SELECT count(*) > 0 FROM pragma_table_info('files') WHERE name = 'cloud'", [], |r| r.get(0)).map_err(err)?;
    if !has_cloud {
        let types = super::rules::NAME_ONLY_EXT.map(|e| format!("'{e}'")).join(", ");
        db.c.execute_batch(&format!(
            "BEGIN; ALTER TABLE files ADD COLUMN cloud INTEGER NOT NULL DEFAULT 0;
             UPDATE files SET cloud = 1 WHERE state >= {READ} AND snippet IS NULL AND ext NOT IN ({types}); COMMIT;"
        ))
        .map_err(err)?;
    }
    // An index from before `late` (a PDF's reads that ran late): the column comes in place
    let has_late: bool = db.c.query_row("SELECT count(*) > 0 FROM pragma_table_info('files') WHERE name = 'late'", [], |r| r.get(0)).map_err(err)?;
    if !has_late {
        db.c.execute_batch("ALTER TABLE files ADD COLUMN late INTEGER NOT NULL DEFAULT 0").map_err(err)?;
    }
    db.set_meta("schema", SCHEMA)?;
    // A new index has the grams from its first row: nothing to rebuild (Db::regram)
    if fresh {
        db.set_meta("grams", GRAMS)?;
    }
    Ok(db)
}

// A reader for searches (another connection: the indexer may be writing)
pub fn reader(path: &std::path::Path) -> Result<Connection, String> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(err)?;
    c.busy_timeout(std::time::Duration::from_secs(2)).map_err(err)?;
    Ok(c)
}

// Whether the index's tables are there (a reader can open the file before the indexer made them)
pub fn ready(c: &Connection) -> bool {
    c.query_row("SELECT count(*) FROM sqlite_master WHERE name IN ('files', 'fts', 'body', 'chunks')", [], |r| r.get::<_, i64>(0)).is_ok_and(|n| n == 4)
}

// Folders below `folder` sort between "folder\" and "folder]" (']' follows '\')
fn below(folder: &str) -> (String, String) {
    (format!("{folder}\\"), format!("{folder}]"))
}

impl Db {
    pub fn meta(&self, k: &str) -> Result<Option<String>, String> {
        self.c.query_row("SELECT v FROM meta WHERE k = ?1", [k], |r| r.get(0)).optional().map_err(err)
    }

    pub fn set_meta(&self, k: &str, v: &str) -> Result<(), String> {
        self.c.execute("INSERT OR REPLACE INTO meta(k, v) VALUES (?1, ?2)", [k, v]).map(|_| ()).map_err(err)
    }

    // (files, read, done)
    pub fn counts(&self) -> Result<(i64, i64, i64), String> {
        self.c
            .query_row("SELECT count(*), coalesce(sum(state >= 1), 0), coalesce(sum(state = 2), 0) FROM files", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(err)
    }

    // Every file, by lowercase path
    pub fn known(&self) -> Result<HashMap<String, Known>, String> {
        let mut st = self.c.prepare("SELECT id, key, size, mtime, cloud FROM files").map_err(err)?;
        let rows =
            st.query_map([], |r| Ok((r.get::<_, String>(1)?, Known { id: r.get(0)?, size: r.get(2)?, mtime: r.get(3)?, cloud: r.get(4)? }))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // The files right in a folder, by lowercase path
    pub fn known_in(&self, folder: &str) -> Result<HashMap<String, Known>, String> {
        let mut st = self.c.prepare("SELECT id, key, size, mtime, cloud FROM files WHERE folder_key = ?1").map_err(err)?;
        let rows = st
            .query_map([folder.to_lowercase()], |r| Ok((r.get::<_, String>(1)?, Known { id: r.get(0)?, size: r.get(2)?, mtime: r.get(3)?, cloud: r.get(4)? })))
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    fn fts_put(&self, id: i64, name: &str, folder: &str, snippet: &str, body: &str) -> Result<(), String> {
        self.c.execute("DELETE FROM fts WHERE rowid = ?1", [id]).map_err(err)?;
        self.c.execute("DELETE FROM body WHERE rowid = ?1", [id]).map_err(err)?;
        self.c.execute("INSERT INTO fts(rowid, name, folder, snippet) VALUES (?1, ?2, ?3, ?4)", params![id, name, folder, snippet]).map_err(err)?;
        if !body.is_empty() {
            self.c.execute("INSERT INTO body(rowid, text) VALUES (?1, ?2)", params![id, body]).map_err(err)?;
        }
        Ok(())
    }

    // Its chunks, and whether the OCR read it (a changed file is read again)
    fn drop_chunks(&self, file: i64) -> Result<(), String> {
        self.c.execute("DELETE FROM chunks WHERE file = ?1", [file]).map_err(err)?;
        self.c.execute("DELETE FROM images WHERE file = ?1", [file]).map(|_| ()).map_err(err)
    }

    pub fn insert(&self, f: &NewFile) -> Result<i64, String> {
        self.c
            .execute(
                "INSERT INTO files(key, path, folder_key, folder, name, ext, kind, size, mtime, state, cloud) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(key) DO UPDATE SET path = ?2, folder_key = ?3, folder = ?4, name = ?5, ext = ?6, kind = ?7, size = ?8, mtime = ?9,
                 state = ?10, cloud = ?11, late = 0, snippet = NULL, vec = NULL, scale = NULL",
                params![f.path.to_lowercase(), f.path, f.folder.to_lowercase(), f.folder, f.name, f.ext, f.kind, f.size, f.mtime, f.state, f.cloud],
            )
            .map_err(err)?;
        let id: i64 = self.c.query_row("SELECT id FROM files WHERE key = ?1", [f.path.to_lowercase()], |r| r.get(0)).map_err(err)?;
        self.drop_chunks(id)?;
        self.fts_put(id, f.words.0, f.words.1, "", "")?;
        Ok(id)
    }

    // A file that changed: read and embedded again
    pub fn changed(&self, id: i64, f: &NewFile) -> Result<(), String> {
        self.c
            .execute(
                "UPDATE files SET path = ?2, folder = ?3, name = ?4, size = ?5, mtime = ?6, state = ?7, cloud = ?8, late = 0, snippet = NULL, vec = NULL, scale = NULL WHERE id = ?1",
                params![id, f.path, f.folder, f.name, f.size, f.mtime, f.state, f.cloud],
            )
            .map_err(err)?;
        self.drop_chunks(id)?;
        self.fts_put(id, f.words.0, f.words.1, "", "")
    }

    pub fn delete(&self, id: i64) -> Result<(), String> {
        self.c.execute("DELETE FROM files WHERE id = ?1", [id]).map_err(err)?;
        self.drop_chunks(id)?;
        self.c.execute("DELETE FROM fts WHERE rowid = ?1", [id]).map_err(err)?;
        self.c.execute("DELETE FROM body WHERE rowid = ?1", [id]).map(|_| ()).map_err(err)
    }

    // Everything in a folder and below it
    pub fn delete_under(&self, folder: &str) -> Result<usize, String> {
        let folder = folder.to_lowercase();
        let (lo, hi) = below(&folder);
        let ids: Vec<i64> = {
            let mut st = self.c.prepare("SELECT id FROM files WHERE folder_key = ?1 OR (folder_key >= ?2 AND folder_key < ?3)").map_err(err)?;
            let rows = st.query_map(params![folder, lo, hi], |r| r.get(0)).map_err(err)?;
            rows.collect::<Result<_, _>>().map_err(err)?
        };
        for id in &ids {
            self.delete(*id)?;
        }
        Ok(ids.len())
    }

    // Is there a file to read (or, embed: to read or embed)?
    pub fn pending(&self, embed: bool) -> Result<bool, String> {
        self.c.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE state < ?1)", [if embed { 2 } else { 1 }], |r| r.get(0)).map_err(err)
    }

    // The next files to read or embed (embed: else to read only), newest first
    pub fn todo(&self, n: usize, embed: bool) -> Result<Vec<Todo>, String> {
        let mut st = self
            .c
            .prepare("SELECT id, path, folder, name, ext, size, mtime, state, coalesce(snippet, '') FROM files WHERE state < ?2 ORDER BY state DESC, mtime DESC LIMIT ?1")
            .map_err(err)?;
        let rows = st
            .query_map([n as i64, if embed { 2 } else { 1 }], |r| {
                Ok(Todo {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    folder: r.get(2)?,
                    name: r.get(3)?,
                    ext: r.get(4)?,
                    size: r.get(5)?,
                    mtime: r.get(6)?,
                    state: r.get(7)?,
                    snippet: r.get(8)?,
                    body: String::new(),
                    chunks: Vec::new(),
                })
            })
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // What was read: the snippet, the rest of the text (its words only) and a prose file's chunks, whose ids come back
    pub fn set_read(&self, id: i64, snippet: &str, body: &str, words: (&str, &str), chunks: &[String]) -> Result<Vec<i64>, String> {
        self.c.execute("UPDATE files SET snippet = ?2, state = 1 WHERE id = ?1", params![id, snippet]).map_err(err)?;
        if !snippet.is_empty() {
            self.fts_put(id, words.0, words.1, &super::rank::fts_text(snippet), &super::rank::fts_body(body))?;
        }
        self.c.execute("DELETE FROM chunks WHERE file = ?1", [id]).map_err(err)?;
        let mut st = self.c.prepare("INSERT INTO chunks(file, ord, text) VALUES (?1, ?2, ?3)").map_err(err)?;
        chunks.iter().enumerate().map(|(i, t)| st.insert(params![id, i as i64, t]).map_err(err)).collect()
    }

    // The next n pictures (and scanned PDFs) whose text the OCR hasn't read yet: read files (a cloud file's placeholder
    // never is), min_size bytes or more; in the order they're read in: a folder named Screenshots anywhere, then under
    // `known` (Pictures, Desktop, Downloads, Documents: lowercase, "" for none, in that order), then the rest; newest
    // first in each
    pub fn pictures(&self, min_size: i64, known: &[String], n: usize) -> Result<Vec<Picture>, String> {
        let under = |k: usize| format!("WHEN ?{k} <> '' AND (f.folder_key = ?{k} OR substr(f.folder_key, 1, length(?{k}) + 1) = ?{k} || '\\') THEN {}", k - 2);
        let sql = format!(
            "SELECT f.id, f.path, f.folder, f.name, f.ext, f.size, f.snippet, i.file IS NOT NULL {PICTURES}
             ORDER BY CASE WHEN instr(f.folder_key || '\\', '\\screenshots\\') > 0 THEN 0 {} {} {} {} ELSE 5 END, f.mtime DESC LIMIT ?7",
            under(3),
            under(4),
            under(5),
            under(6)
        );
        let k = |i: usize| known.get(i).map_or("", String::as_str);
        let mut st = self.c.prepare(&sql).map_err(err)?;
        let rows = st
            .query_map(params![min_size, SCANNED_UNDER, k(0), k(1), k(2), k(3), n as i64], |r| {
                Ok(Picture {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    folder: r.get(2)?,
                    name: r.get(3)?,
                    ext: r.get(4)?,
                    size: r.get(5)?,
                    snippet: r.get(6)?,
                    retry: r.get(7)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // The OCR read it (PICTURE_READ: its text, if any, went in with set_read), left it (PICTURE_LEFT), skipped it
    // (PICTURE_SKIPPED) or its helper was late (PICTURE_LATE)
    pub fn set_picture(&self, id: i64, state: i64) -> Result<(), String> {
        self.c.execute("INSERT OR REPLACE INTO images(file, state) VALUES (?1, ?2)", [id, state]).map(|_| ()).map_err(err)
    }

    // At a start: the pictures skipped last run are looked at again, the late ones tried once more
    pub fn retry_pictures(&self) -> Result<(), String> {
        self.c.execute("DELETE FROM images WHERE state = ?1", [PICTURE_SKIPPED]).map_err(err)?;
        self.c.execute("UPDATE images SET state = ?1 WHERE state = ?2", [PICTURE_RETRY, PICTURE_LATE]).map(|_| ()).map_err(err)
    }

    // Its PDF read ran late: name-only (snippet NULL: never taken for a scan) until retry_late; the LATE_TRIES-th time
    // read with no text, as one the filter found none in
    pub fn set_late(&self, id: i64) -> Result<(), String> {
        self.c
            .execute("UPDATE files SET state = 1, late = late + 1, snippet = CASE WHEN late + 1 >= ?2 THEN '' END WHERE id = ?1", [id, LATE_TRIES])
            .map(|_| ())
            .map_err(err)
    }

    // The PDFs whose read ran late are read again (at a start, or once the indexer has had nothing to do for a while);
    // how many
    pub fn retry_late(&self) -> Result<usize, String> {
        self.c.execute("UPDATE files SET state = ?1 WHERE late > 0 AND snippet IS NULL AND state >= ?2", [NEW, READ]).map_err(err)
    }

    // A read file's chunks still without a vector (it was read before the last run ended)
    pub fn chunks_todo(&self, file: i64) -> Result<Vec<(i64, String)>, String> {
        let mut st = self.c.prepare("SELECT id, text FROM chunks WHERE file = ?1 AND vec IS NULL ORDER BY ord").map_err(err)?;
        let rows = st.query_map([file], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    // Its embedding (None: it failed for good, the file stays found by its words)
    pub fn set_vector(&self, id: i64, v: Option<(&[i8], f32)>) -> Result<(), String> {
        let (blob, scale) = blob(v);
        self.c.execute("UPDATE files SET vec = ?2, scale = ?3, state = 2 WHERE id = ?1", params![id, blob, scale]).map(|_| ()).map_err(err)
    }

    pub fn set_chunk_vector(&self, id: i64, v: Option<(&[i8], f32)>) -> Result<(), String> {
        let (blob, scale) = blob(v);
        self.c.execute("UPDATE chunks SET vec = ?2, scale = ?3 WHERE id = ?1", params![id, blob, scale]).map(|_| ()).map_err(err)
    }

    // Another embedding model (or runtime, or server settings): every vector is made again
    pub fn reset_vectors(&self) -> Result<(), String> {
        self.c.execute("UPDATE files SET vec = NULL, scale = NULL, state = 1 WHERE state = 2", []).map_err(err)?;
        self.c.execute("UPDATE chunks SET vec = NULL, scale = NULL", []).map(|_| ()).map_err(err)
    }

    pub fn pages(&self) -> Result<Pages, String> {
        let get = |p: &str| self.c.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i64>(0)).map_err(err);
        Ok(Pages { all: get("page_count")?, free: get("freelist_count")?, size: get("page_size")?, steps: get("auto_vacuum")? == 2 })
    }

    // The whole file rewritten without its free pages, giving them back in steps from then on (open asked for it); a
    // search reads the file as it was until it's done. The WAL it went through is the caller's to empty (checkpoint).
    // `stop` true: it rolls back, the file as it was (Ok(false))
    pub fn vacuum(&mut self, stop: impl FnMut() -> bool + Send + 'static) -> Result<bool, String> {
        self.c.progress_handler(VACUUM_ASK, Some(stop)).map_err(err)?;
        let r = self.c.execute_batch("VACUUM");
        self.c.progress_handler(0, None::<fn() -> bool>).map_err(err)?;
        match r {
            Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::OperationInterrupted => Ok(false),
            r => r.map(|_| true).map_err(err),
        }
    }

    // One step: up to STEP of free pages given back (the file shrinks as the WAL is copied into it)
    pub fn reclaim(&self, p: &Pages) -> Result<(), String> {
        // A row a page: stepped to its end, else it gives back one
        let mut st = self.c.prepare(&format!("PRAGMA incremental_vacuum({})", STEP / p.size)).map_err(err)?;
        let mut rows = st.query([]).map_err(err)?;
        while rows.next().map_err(err)?.is_some() {}
        Ok(())
    }

    // The WAL copied into the file and cut to nothing; it waits (the busy timeout) for searches on an older snapshot.
    // false: one was still on it, so the WAL is left as it is (its busy column)
    pub fn checkpoint(&self) -> Result<bool, String> {
        self.c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)).map(|busy| busy == 0).map_err(err)
    }

    // An index from before the grams (meta `grams` isn't GRAMS): the next n files from meta `grams_from` on, those
    // holding Chinese, Japanese or Thai get their keyword rows written again from what the index stores, in one
    // transaction. `fts` from the name, folder and snippet; `body` from a prose file's chunks where they hold all of its
    // text (fewer than rank::CHUNKS). Any other body (code and other text past its snippet, a longer prose file, a
    // picture's text) stays as it was: its start is in the snippet, and a change reads it again. root_of: the root a
    // path is under. (more left, files looked at)
    pub fn regram(&self, n: usize, root_of: impl Fn(&str) -> String) -> Result<(bool, usize), String> {
        if self.meta("grams")?.as_deref() == Some(GRAMS) {
            return Ok((false, 0));
        }
        self.c.execute_batch("BEGIN").map_err(err)?;
        let more = self.regram_next(n, root_of);
        self.c.execute_batch(if more.is_ok() { "COMMIT" } else { "ROLLBACK" }).map_err(err)?;
        more
    }

    #[allow(clippy::type_complexity)]
    fn regram_next(&self, n: usize, root_of: impl Fn(&str) -> String) -> Result<(bool, usize), String> {
        use super::rank;
        let from: i64 = self.meta("grams_from")?.and_then(|v| v.parse().ok()).unwrap_or(0);
        let rows: Vec<(i64, String, String, String, String, i64, bool)> = {
            let mut st = self
                .c
                .prepare(
                    "SELECT id, path, folder, name, coalesce(snippet, ''), (SELECT count(*) FROM chunks WHERE file = files.id),
                         EXISTS(SELECT 1 FROM chunks WHERE file = files.id AND text GLOB ?3)
                     FROM files WHERE id > ?1 ORDER BY id LIMIT ?2",
                )
                .map_err(err)?;
            let rows = st
                .query_map(params![from, n as i64, rank::RUNS_GLOB], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
                .map_err(err)?;
            rows.collect::<Result<_, _>>().map_err(err)?
        };
        let mut texts = self.c.prepare("SELECT text FROM chunks WHERE file = ?1 ORDER BY ord").map_err(err)?;
        for (id, path, folder, name, snippet, chunks, runs) in &rows {
            let folder = rank::folder_words(folder, &root_of(path));
            if rank::has_runs(name) || rank::has_runs(&folder) || rank::has_runs(snippet) {
                self.c.execute("DELETE FROM fts WHERE rowid = ?1", [id]).map_err(err)?;
                self.c
                    .execute(
                        "INSERT INTO fts(rowid, name, folder, snippet) VALUES (?1, ?2, ?3, ?4)",
                        params![id, rank::fts_text(name), rank::fts_text(&folder), rank::fts_text(snippet)],
                    )
                    .map_err(err)?;
            }
            if *runs && *chunks < rank::CHUNKS as i64 {
                let parts: Vec<String> = texts.query_map([id], |r| r.get(0)).map_err(err)?.collect::<Result<_, _>>().map_err(err)?;
                // The chunks hold the snippet, then the rest
                let text = rank::rejoin(&parts);
                let body = rank::fts_body(text.strip_prefix(snippet.as_str()).map_or(text.as_str(), str::trim_start));
                self.c.execute("DELETE FROM body WHERE rowid = ?1", [id]).map_err(err)?;
                self.c.execute("INSERT INTO body(rowid, text) VALUES (?1, ?2)", params![id, body.as_ref()]).map_err(err)?;
            }
        }
        match rows.last() {
            Some(last) if rows.len() == n => self.set_meta("grams_from", &last.0.to_string()).map(|_| (true, n)),
            _ => {
                self.c.execute("DELETE FROM meta WHERE k = 'grams_from'", []).map_err(err)?;
                self.set_meta("grams", GRAMS).map(|_| (false, rows.len()))
            }
        }
    }
}

// Read files (a placeholder's snippet is NULL) without an `images` row (or one to try again, PICTURE_RETRY): pictures of ?1 bytes or
// more, PDFs with under ?2 characters of text
const PICTURES: &str = "FROM files f LEFT JOIN images i ON i.file = f.id
    WHERE (i.file IS NULL OR i.state = 4) AND f.snippet IS NOT NULL AND ((f.kind = 'image' AND f.size >= ?1) OR (f.ext = 'pdf' AND length(f.snippet) < ?2))";

// Is there a picture (or scanned PDF) whose text the OCR hasn't read? It reads every file once none is left: the
// indexer asks only after something was read (Indexer::pictures_left)
pub fn pictures_left(c: &Connection, min_size: i64) -> bool {
    c.query_row(&format!("SELECT EXISTS(SELECT 1 {PICTURES})"), params![min_size, SCANNED_UNDER], |r| r.get(0)).unwrap_or(false)
}

// How many: the status's total, once when the OCR starts on them
pub fn pictures_count(c: &Connection, min_size: i64) -> i64 {
    c.query_row(&format!("SELECT count(*) {PICTURES}"), params![min_size, SCANNED_UNDER], |r| r.get(0)).unwrap_or(0)
}

fn blob(v: Option<(&[i8], f32)>) -> (Option<Vec<u8>>, Option<f64>) {
    match v {
        Some((q, s)) => (Some(q.iter().map(|&x| x as u8).collect()), Some(s as f64)),
        None => (None, None),
    }
}

// --- Search's side (its own connection) ---

// A search's filters (Some): only the files they keep count towards a list's limit
pub type Keep<'a> = Option<&'a dyn Fn(&Meta) -> bool>;

// Files whose words match, best first (bm25: the name weighs most, then the folder, then the snippet)
pub fn keyword(c: &Connection, query: &str, limit: usize, keep: Keep) -> Result<Vec<Meta>, String> {
    matching(c, "fts", "bm25(fts, 10.0, 4.0, 1.0)", query, limit, keep)
}

// Files whose text past its snippet has one of the words, best first: only words in RARE files or fewer (a word most
// texts have finds nothing in particular, and ranking its thousands of files took 10 ms a search)
const RARE: i64 = 500;

pub fn in_body(c: &Connection, words: &[String], limit: usize, keep: Keep) -> Result<Vec<Meta>, String> {
    let mut st = c.prepare("SELECT doc FROM body_words WHERE term = ?1").map_err(err)?;
    // The index holds words with their diacritics folded ("cafés" as "cafes"); a word it doesn't know at all costs
    // nothing to look for, so it's kept (a fold rank's doesn't do). A run of Chinese, Japanese or Thai is looked for by
    // its grams too: it's in no more files than its rarest.
    let rare: Vec<String> = words
        .iter()
        .filter(|w| {
            let grams = super::rank::gram_runs(w).concat();
            let probe = if grams.is_empty() { vec![w.to_string()] } else { grams };
            let mut least = i64::MAX;
            for t in probe {
                match st.query_row([super::rank::folded(&t)], |r| r.get::<_, i64>(0)).optional() {
                    Ok(n) => least = least.min(n.unwrap_or(0)),
                    Err(_) => return false,
                }
            }
            least <= RARE
        })
        .cloned()
        .collect();
    match super::rank::fts_whole(&rare) {
        Some(q) => matching(c, "body", "bm25(body)", &q, limit, keep),
        None => Ok(Vec::new()),
    }
}

// With filters, every match is ranked and the best `limit` they keep are taken (a filtered file ranked low on a common
// word still comes); without, SQL's own limit
fn matching(c: &Connection, table: &str, rank: &str, query: &str, limit: usize, keep: Keep) -> Result<Vec<Meta>, String> {
    let mut st = c
        .prepare(&format!(
            "SELECT files.id, files.ext, files.kind, files.mtime, files.folder FROM {table} JOIN files ON files.id = {table}.rowid
             WHERE {table} MATCH ?1 ORDER BY {rank} LIMIT ?2"
        ))
        .map_err(err)?;
    let sql_limit = if keep.is_some() { -1 } else { limit as i64 };
    let rows = st
        .query_map(params![query, sql_limit], |r| Ok(Meta { id: r.get(0)?, ext: r.get(1)?, kind: r.get(2)?, mtime: r.get(3)?, folder: r.get(4)? }))
        .map_err(err)?;
    let mut out = Vec::new();
    for m in rows {
        let m = m.map_err(err)?;
        if keep.is_none_or(|k| k(&m)) {
            out.push(m);
            if out.len() >= limit {
                break;
            }
        }
    }
    Ok(out)
}

// Every vector: the files' own (one per file in `metas`, with their filter fields) and then their chunks'; each row's
// file (its place in `metas`) and chunk (-1: the file's own)
#[derive(Default)]
pub struct VecSet {
    pub dim: usize,
    pub metas: Vec<Meta>,
    pub rows: Vec<i8>,
    pub scales: Vec<f32>,
    pub owner: Vec<u32>,
    pub chunk: Vec<i64>,
}

pub fn vectors(c: &Connection) -> Result<VecSet, String> {
    let mut v = VecSet::default();
    let mut place: HashMap<i64, u32> = HashMap::new();
    // A vector of another length than the first (a half-written one) is left out
    let push = |v: &mut VecSet, blob: Vec<u8>, scale: f64, owner: u32, chunk: i64| {
        if v.dim == 0 {
            v.dim = blob.len();
        }
        if blob.len() == v.dim {
            v.rows.extend(blob.into_iter().map(|x| x as i8));
            v.scales.push(scale as f32);
            v.owner.push(owner);
            v.chunk.push(chunk);
        }
    };
    let mut st = c.prepare("SELECT id, ext, kind, mtime, folder, vec, scale FROM files WHERE vec IS NOT NULL").map_err(err)?;
    let mut rows = st.query([]).map_err(err)?;
    while let Some(r) = rows.next().map_err(err)? {
        let m = Meta {
            id: r.get(0).map_err(err)?,
            ext: r.get(1).map_err(err)?,
            kind: r.get(2).map_err(err)?,
            mtime: r.get(3).map_err(err)?,
            folder: r.get(4).map_err(err)?,
        };
        let at = v.metas.len() as u32;
        place.insert(m.id, at);
        v.metas.push(m);
        push(&mut v, r.get(5).map_err(err)?, r.get(6).map_err(err)?, at, -1);
    }
    // A chunk counts only with its file's own vector there (its file is embedded, and its filter fields are known)
    let mut st = c.prepare("SELECT id, file, vec, scale FROM chunks WHERE vec IS NOT NULL").map_err(err)?;
    let mut rows = st.query([]).map_err(err)?;
    while let Some(r) = rows.next().map_err(err)? {
        if let Some(&at) = place.get(&r.get::<_, i64>(1).map_err(err)?) {
            push(&mut v, r.get(2).map_err(err)?, r.get(3).map_err(err)?, at, r.get(0).map_err(err)?);
        }
    }
    Ok(v)
}

// A file's chunks (id, text), in order: for an excerpt
pub fn chunk_texts(c: &Connection, file_path: &str) -> Result<Vec<(i64, String)>, String> {
    let mut st =
        c.prepare("SELECT chunks.id, chunks.text FROM chunks JOIN files ON files.id = chunks.file WHERE files.key = ?1 ORDER BY chunks.ord").map_err(err)?;
    let rows = st.query_map([file_path.to_lowercase()], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

// The newest files changed in [after, before) that `keep` keeps, at most `limit` (a search with filters and no words)
pub fn recent(c: &Connection, after: Option<i64>, before: Option<i64>, keep: impl Fn(&Meta) -> bool, limit: usize) -> Result<Vec<i64>, String> {
    let mut st = c.prepare("SELECT id, ext, kind, mtime, folder FROM files WHERE mtime >= ?1 AND mtime < ?2 ORDER BY mtime DESC").map_err(err)?;
    let mut rows = st.query(params![after.unwrap_or(i64::MIN), before.unwrap_or(i64::MAX)]).map_err(err)?;
    let mut out = Vec::new();
    while out.len() < limit {
        let Some(r) = rows.next().map_err(err)? else { break };
        let m = Meta {
            id: r.get(0).map_err(err)?,
            ext: r.get(1).map_err(err)?,
            kind: r.get(2).map_err(err)?,
            mtime: r.get(3).map_err(err)?,
            folder: r.get(4).map_err(err)?,
        };
        if keep(&m) {
            out.push(m.id);
        }
    }
    Ok(out)
}

// The opened files' own file beside an index (Delete index removes it with the index)
pub fn opened_file(index: &std::path::Path) -> std::path::PathBuf {
    index.with_file_name("opened.db")
}

// The files opened from the Find files bar (opened_file): key → (times, last opened in ms). None yet, or the file busy
// this moment: none (a search never waits for it).
pub fn opened(path: &std::path::Path) -> HashMap<String, (i64, i64)> {
    let read = || -> rusqlite::Result<HashMap<String, (i64, i64)>> {
        let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        c.busy_timeout(std::time::Duration::ZERO)?;
        let mut st = c.prepare("SELECT key, n, last FROM opened")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        rows.collect()
    };
    if !path.is_file() {
        return HashMap::new();
    }
    read().unwrap_or_default()
}

// A file opened from the Find files bar, at `now` (ms), counted in opened_file's `path` (made on first use)
pub fn count_open(path: &std::path::Path, key: &str, now: i64) -> Result<(), String> {
    let c = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_CREATE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(err)?;
    c.busy_timeout(std::time::Duration::from_secs(5)).map_err(err)?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS opened(key TEXT PRIMARY KEY, n INTEGER NOT NULL, last INTEGER NOT NULL)").map_err(err)?;
    c.execute("INSERT INTO opened(key, n, last) VALUES (?1, 1, ?2) ON CONFLICT(key) DO UPDATE SET n = n + 1, last = ?2", params![key, now])
        .map(|_| ())
        .map_err(err)
}

// (path, name, kind, size, mtime, snippet) of each id
#[allow(clippy::type_complexity)]
pub fn files(c: &Connection, ids: &[i64]) -> Result<HashMap<i64, (String, String, String, i64, i64, String)>, String> {
    let mut st = c.prepare("SELECT path, name, kind, size, mtime, coalesce(snippet, '') FROM files WHERE id = ?1").map_err(err)?;
    let mut out = HashMap::new();
    for id in ids {
        if let Some(row) = st.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional().map_err(err)? {
            out.insert(*id, row);
        }
    }
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn file<'a>(path: &'a str, folder: &'a str, name: &'a str, words: (&'a str, &'a str)) -> NewFile<'a> {
        NewFile { path, folder, name, ext: "pdf", kind: "document", size: 10, mtime: 1000, state: NEW, cloud: false, words }
    }

    // Free pages in the file: `mb` of chunks' text written, then what `then` writes after it, then the text deleted (as
    // a deleted folder's files leave them)
    pub fn fragment(db: &Db, mb: usize, then: impl FnOnce(&Db)) {
        let text = "x".repeat(64 << 10);
        db.c.execute_batch("BEGIN").unwrap();
        for i in 0..mb * 16 {
            db.c.execute("INSERT INTO chunks(file, ord, text) VALUES (0, ?1, ?2)", params![i as i64, text]).unwrap();
        }
        db.c.execute_batch("COMMIT").unwrap();
        then(db);
        db.c.execute("DELETE FROM chunks WHERE file = 0", []).unwrap();
    }

    #[test]
    fn files_words_and_vectors() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let db = open(&tmp.join("files.db")).unwrap();
        let a = db.insert(&file("C:\\Docs\\Reçu café.pdf", "C:\\Docs", "Reçu café.pdf", ("reçu café pdf", "docs"))).unwrap();
        let b = db.insert(&file("C:\\Docs\\Sub\\report.pdf", "C:\\Docs\\Sub", "report.pdf", ("report pdf", "docs / sub"))).unwrap();
        let c = db.insert(&file("C:\\Docsx\\other.pdf", "C:\\Docsx", "other.pdf", ("other pdf", "docsx"))).unwrap();
        // The same path in another case is the same file, past ASCII too (a folder renamed from "übung" to "Übung")
        assert_eq!(db.insert(&file("c:\\DOCS\\REÇU CAFÉ.pdf", "C:\\DOCS", "REÇU CAFÉ.pdf", ("reçu café pdf", "docs"))).unwrap(), a);
        assert_eq!(db.counts().unwrap(), (3, 0, 0));
        assert_eq!(db.known_in("C:\\docs").unwrap().keys().collect::<Vec<_>>(), ["c:\\docs\\reçu café.pdf"]);
        let d = db.insert(&file("C:\\Übung\\x.txt", "C:\\Übung", "x.txt", ("x txt", "übung"))).unwrap();
        assert_eq!(db.known_in("C:\\übung").unwrap().into_values().map(|k| k.id).collect::<Vec<_>>(), [d]);
        assert_eq!(db.delete_under("c:\\ÜBUNG").unwrap(), 1);
        let r = reader(&tmp.join("files.db")).unwrap();
        let ids = |q: &str| keyword(&r, q, 10, None).unwrap().iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids("\"cafe\"*"), [a], "diacritics folded");
        assert_eq!(ids("\"sub\"*"), [b], "folders are words too");
        // Read: the snippet's words are found; the state moves on
        let chunks = ["Quarterly budget for the electrician. The ferry leaves at 16:40.".to_string(), "Second part.".to_string()];
        let cids =
            db.set_read(b, "Quarterly budget for the electrician", "The ferry leaves at 16:40 after cafés", ("report pdf", "docs / sub"), &chunks).unwrap();
        assert_eq!(ids("\"electrician\""), [b]);
        let deep = |w: &str| in_body(&r, &[w.to_string()], 10, None).unwrap().iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(deep("ferry"), [b], "the rest of the text is found too");
        assert_eq!(deep("cafés"), [b], "a word with diacritics too (the index holds it folded)");
        assert!(ids("\"ferry\"").is_empty(), "in a table of its own");
        assert_eq!(ids("\"report\""), [b], "the name stays after the snippet came");
        assert_eq!(db.chunks_todo(b).unwrap().iter().map(|c| c.0).collect::<Vec<_>>(), cids);
        let todo = db.todo(10, true).unwrap();
        assert_eq!(todo[0].id, b, "read files are embedded first");
        db.set_vector(b, Some((&[1, -2, 3], 0.01))).unwrap();
        db.set_chunk_vector(cids[0], Some((&[4, 5, 6], 0.02))).unwrap();
        db.set_chunk_vector(cids[1], None).unwrap();
        db.set_vector(a, None).unwrap();
        assert_eq!(db.counts().unwrap(), (3, 2, 2));
        let v = vectors(&r).unwrap();
        assert_eq!(
            (v.metas.len(), v.dim, v.rows, v.scales, v.owner, v.chunk),
            (1, 3, vec![1, -2, 3, 4, 5, 6], vec![0.01, 0.02], vec![0, 0], vec![-1, cids[0]])
        );
        assert_eq!(chunk_texts(&r, "C:\\DOCS\\SUB\\REPORT.PDF").unwrap().len(), 2, "a file's chunks, by its path in any case");
        // Read again: its old chunks go
        db.set_read(b, "Short", "", ("report pdf", "docs / sub"), &[]).unwrap();
        assert!(chunk_texts(&r, "C:\\Docs\\Sub\\report.pdf").unwrap().is_empty());
        assert!(deep("ferry").is_empty(), "and its old words");
        // A folder and what's below it go; a folder that only starts the same doesn't
        assert_eq!(db.delete_under("C:\\Docs").unwrap(), 2);
        assert_eq!(db.known().unwrap().into_values().map(|k| k.id).collect::<Vec<_>>(), [c]);
        assert!(ids("\"cafe\"*").is_empty(), "gone from the words too");
        db.reset_vectors().unwrap();
        // Deleted: its chunks go with it
        let e = db.insert(&file("C:\\Docsx\\e.pdf", "C:\\Docsx", "e.pdf", ("e pdf", "docsx"))).unwrap();
        db.set_read(e, "x", "", ("e pdf", "docsx"), &["one".into()]).unwrap();
        db.delete(e).unwrap();
        assert_eq!(db.c.query_row("SELECT count(*) FROM chunks", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        // An index of the first schema (paths unique by SQLite's NOCASE) is started again
        let old = tmp.join("old.db");
        Connection::open(&old)
            .unwrap()
            .execute_batch(
                "CREATE TABLE meta(k TEXT PRIMARY KEY, v TEXT NOT NULL); INSERT INTO meta VALUES('schema', '1');
                CREATE TABLE files(id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE COLLATE NOCASE, folder TEXT NOT NULL COLLATE NOCASE);
                INSERT INTO files(path, folder) VALUES('C:\\x.txt', 'C:\\');",
            )
            .unwrap();
        let o = open(&old).unwrap();
        assert_eq!((o.counts().unwrap().0, o.meta("schema").unwrap().as_deref()), (0, Some(SCHEMA)));
        o.insert(&file("C:\\x.pdf", "C:\\", "x.pdf", ("x pdf", ""))).unwrap();
        // Opens are counted in a file of their own beside the index, made on the first; none before it
        let opens = opened_file(&tmp.join("files.db"));
        assert_eq!(opens, tmp.join("opened.db"));
        assert!(opened(&opens).is_empty());
        count_open(&opens, "c:\\docsx\\other.pdf", 10).unwrap();
        count_open(&opens, "c:\\docsx\\other.pdf", 20).unwrap();
        assert_eq!(opened(&opens).into_iter().collect::<Vec<_>>(), [("c:\\docsx\\other.pdf".to_string(), (2, 20))]);
        assert!(
            !db.c.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'opened'", [], |r| r.get::<_, i64>(0)).is_ok_and(|n| n > 0),
            "never in the index"
        );
        drop((db, r, o));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // The OCR's queue: read pictures only, in its order (screenshots, then the known folders in theirs, then the rest;
    // newest first), n at a time; skipped and late ones wait for the next start, a late one comes back once
    #[test]
    fn pictures_in_their_order() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let db = open(&tmp.join("files.db")).unwrap();
        let pic = |path: &str, mtime: i64| {
            let (folder, name) = path.rsplit_once('\\').unwrap();
            let id = db
                .insert(&NewFile { path, folder, name, ext: "png", kind: "image", size: 40 << 10, mtime, state: NEW, cloud: false, words: ("", "") })
                .unwrap();
            db.set_read(id, "", "", ("", ""), &[]).unwrap();
            id
        };
        let other = pic("C:\\U\\Other\\a.png", 9);
        let docs = pic("C:\\U\\Documents\\a.png", 8);
        let shot = pic("C:\\U\\OneDrive\\Screenshots\\a.png", 1);
        let pics_old = pic("C:\\U\\Pictures\\old.png", 2);
        let pics_new = pic("C:\\U\\Pictures\\Trip\\new.png", 3);
        let like = pic("C:\\U\\Picturesx\\a.png", 10);
        db.insert(&NewFile {
            path: "C:\\U\\Pictures\\tiny.png",
            folder: "C:\\U\\Pictures",
            name: "tiny.png",
            ext: "png",
            kind: "image",
            size: 1 << 10,
            mtime: 5,
            state: NEW,
            cloud: false,
            words: ("", ""),
        })
        .unwrap();
        db.insert(&NewFile {
            path: "C:\\U\\Pictures\\unread.png",
            folder: "C:\\U\\Pictures",
            name: "unread.png",
            ext: "png",
            kind: "image",
            size: 40 << 10,
            mtime: 5,
            state: NEW,
            cloud: false,
            words: ("", ""),
        })
        .unwrap();
        let known: Vec<String> = ["c:\\u\\pictures", "", "c:\\u\\downloads", "c:\\u\\documents"].map(String::from).to_vec();
        let ids = |n| db.pictures(30 << 10, &known, n).unwrap().into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(10), [shot, pics_new, pics_old, docs, like, other], "a folder that only starts the same is the rest's");
        assert_eq!(ids(2), [shot, pics_new]);
        assert_eq!(pictures_count(&db.c, 30 << 10), 6);
        db.set_picture(shot, PICTURE_SKIPPED).unwrap();
        db.set_picture(pics_new, PICTURE_LATE).unwrap();
        db.set_picture(pics_old, PICTURE_READ).unwrap();
        assert_eq!(ids(10), [docs, like, other]);
        db.retry_pictures().unwrap();
        let next = db.pictures(30 << 10, &known, 10).unwrap();
        assert_eq!(next.iter().map(|p| (p.id, p.retry)).collect::<Vec<_>>(), [(shot, false), (pics_new, true), (docs, false), (like, false), (other, false)]);
        db.set_picture(pics_new, PICTURE_LEFT).unwrap();
        assert!(!ids(10).contains(&pics_new) && pictures_left(&db.c, 30 << 10));
        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An index from before `cloud` opens with its files and the column added; the files left name only other than by
    // their type are taken for placeholders (the next walk reads those that are here), once
    #[test]
    fn an_index_from_before_cloud() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-db-cloud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("files.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch(&format!(
                "{META} INSERT INTO meta VALUES('schema', '{SCHEMA}');
                 CREATE TABLE files(id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, path TEXT NOT NULL, folder_key TEXT NOT NULL, folder TEXT NOT NULL,
                     name TEXT NOT NULL, ext TEXT NOT NULL, kind TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, state INTEGER NOT NULL,
                     snippet TEXT, vec BLOB, scale REAL);
                 INSERT INTO files(key, path, folder_key, folder, name, ext, kind, size, mtime, state, snippet) VALUES
                     ('c:\\d\\stuck.pdf', 'C:\\D\\stuck.pdf', 'c:\\d', 'C:\\D', 'stuck.pdf', 'pdf', 'document', 10, 1, 2, NULL),
                     ('c:\\d\\setup.exe', 'C:\\D\\setup.exe', 'c:\\d', 'C:\\D', 'setup.exe', 'exe', 'program', 10, 1, 1, NULL),
                     ('c:\\d\\read.txt', 'C:\\D\\read.txt', 'c:\\d', 'C:\\D', 'read.txt', 'txt', 'text', 10, 1, 2, 'Read'),
                     ('c:\\d\\new.txt', 'C:\\D\\new.txt', 'c:\\d', 'C:\\D', 'new.txt', 'txt', 'text', 10, 1, 0, NULL);"
            ))
            .unwrap();
        let db = open(&path).unwrap();
        assert_eq!((db.counts().unwrap(), db.meta("schema").unwrap().as_deref()), ((4, 3, 2), Some(SCHEMA)), "its files kept");
        let cloud = |db: &Db| db.known().unwrap().into_iter().filter(|(_, k)| k.cloud).map(|(p, _)| p).collect::<Vec<_>>();
        assert_eq!(cloud(&db), ["c:\\d\\stuck.pdf"]);
        assert_eq!(db.retry_late().unwrap(), 0, "`late` came in place too, none yet");
        db.c.execute("UPDATE files SET cloud = 0", []).unwrap();
        drop(db);
        let db = open(&path).unwrap();
        assert!(cloud(&db).is_empty(), "swept once");
        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A file that isn't a database opens as a new, empty index, its stale WAL gone; a malformed page found later is noted
    // for the indexer's thread, once
    #[test]
    fn an_unreadable_index_starts_again() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-db-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("files.db");
        std::fs::write(&path, vec![b'x'; 8192]).unwrap();
        std::fs::write(tmp.join("files.db-wal"), b"stale").unwrap();
        let db = open(&path).unwrap();
        assert_eq!((db.counts().unwrap(), db.meta("schema").unwrap().as_deref()), ((0, 0, 0), Some(SCHEMA)));
        assert!(!take_unreadable() && std::fs::metadata(tmp.join("files.db-wal")).map_or(true, |m| m.len() != 5));
        drop(db);
        let corrupt = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT), None);
        let _ = err(corrupt);
        assert!(take_unreadable() && !take_unreadable(), "noted once");
        let _ = err(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY), None));
        assert!(!take_unreadable(), "a busy file is readable");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An index from before auto_vacuum with much of it free is rewritten once by VACUUM, then gives free pages back in
    // steps; its files, ids and words stay, the file and its WAL shrink, and a search on its own connection reads it
    // whole all along
    #[test]
    fn a_fragmented_index_is_compacted() {
        let page = |all, free, steps| Pages { all, free, size: 4096, steps };
        assert_eq!(page(100_000, 20_000, false).due(false), None, "80 MB free, but under a quarter");
        assert_eq!(page(100_000, 25_000, false).due(false), Some(Compact::Vacuum));
        assert_eq!(page(20_000, 15_000, false).due(false), None, "most of it free, but under 64 MB");
        assert_eq!((page(10_000, 3000, true).due(false), page(10_000, 3000, true).due(true)), (None, Some(Compact::Step)), "12 MB: only to end a run");
        assert_eq!((page(10_000, 4096, true).due(false), page(10_000, 0, true).due(true)), (Some(Compact::Step), None));
        let tmp = std::env::temp_dir().join(format!("rondell-files-db-compact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("files.db");
        // Made before: a table there before auto_vacuum was asked for
        Connection::open(&path).unwrap().execute_batch(&format!("PRAGMA journal_mode = WAL; {META}")).unwrap();
        let mut db = open(&path).unwrap();
        assert!(!db.pages().unwrap().steps);
        fragment(&db, 70, |db| {
            for i in 0..200 {
                let id = db.insert(&file(&format!("C:\\Docs\\report {i}.pdf"), "C:\\Docs", &format!("report {i}.pdf"), ("report pdf", "docs"))).unwrap();
                db.set_read(id, "Call the electrician", "about the invoice", ("report pdf", "docs"), &["A chunk".into()]).unwrap();
            }
        });
        let known = db.known().unwrap();
        let p = db.pages().unwrap();
        assert_eq!(p.due(false), Some(Compact::Vacuum), "{p:?}");
        let size = |name: &str| std::fs::metadata(tmp.join(name)).map_or(0, |m| m.len());
        assert!(size("files.db") > 70 << 20);
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
        let (stop, reads, t) = (AtomicBool::new(false), AtomicUsize::new(0), std::time::Instant::now());
        let read = || reads.load(Relaxed);
        std::thread::scope(|s| {
            // (a failed assert below ends it within a minute)
            let search = s.spawn(|| {
                let r = reader(&path).unwrap();
                while !stop.load(Relaxed) && t.elapsed().as_secs() < 60 {
                    assert_eq!(keyword(&r, "\"electrician\"", 500, None).unwrap().len(), 200, "a search finds every file");
                    reads.fetch_add(1, Relaxed);
                }
            });
            while read() == 0 && !search.is_finished() {
                std::thread::yield_now();
            }
            assert!(db.vacuum(|| false).unwrap());
            assert!(db.checkpoint().unwrap(), "the WAL cut");
            let p = db.pages().unwrap();
            assert!(p.steps && p.free == 0 && p.due(false).is_none(), "{p:?}");
            assert!(size("files.db") < 4 << 20 && size("files.db-wal") == 0, "{} and {} bytes", size("files.db"), size("files.db-wal"));
            // Free pages again, with a file written after them: given back in steps, the file's pages moved down
            fragment(&db, 20, |db| {
                db.insert(&file("C:\\Docs\\late.pdf", "C:\\Docs", "late.pdf", ("late pdf", "docs"))).unwrap();
            });
            let p = db.pages().unwrap();
            assert_eq!(p.due(false), Some(Compact::Step), "{p:?}");
            let mut steps = 0;
            while db.pages().unwrap().due(steps > 0).is_some() {
                db.reclaim(&p).unwrap();
                steps += 1;
                assert!(steps < 100);
            }
            assert!(db.checkpoint().unwrap(), "the WAL cut");
            assert!(steps >= 5 && size("files.db") < 4 << 20 && size("files.db-wal") == 0, "{steps} steps, {} bytes", size("files.db"));
            let n = read();
            while read() < n + 2 && !search.is_finished() {
                std::thread::yield_now();
            }
            stop.store(true, Relaxed);
            search.join().unwrap();
        });
        let mut after = db.known().unwrap();
        assert!(after.remove("c:\\docs\\late.pdf").is_some());
        assert_eq!(after, known, "every file, with its id");
        let r = reader(&path).unwrap();
        assert_eq!((in_body(&r, &["invoice".to_string()], 500, None).unwrap().len(), chunk_texts(&r, "C:\\Docs\\report 7.pdf").unwrap().len()), (200, 1));
        drop((db, r));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A search still on an older snapshot keeps the WAL: the checkpoint says so (its busy column) and cuts it once the
    // search is done; a WAL a checkpoint starts over is cut to WAL_LIMIT anyway
    #[test]
    fn a_busy_checkpoint_says_so() {
        let tmp = std::env::temp_dir().join(format!("rondell-files-db-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let path = tmp.join("files.db");
        let db = open(&path).unwrap();
        assert_eq!(db.c.query_row("PRAGMA journal_size_limit", [], |r| r.get::<_, i64>(0)).unwrap(), WAL_LIMIT);
        db.c.busy_timeout(std::time::Duration::ZERO).unwrap();
        db.insert(&file("C:\\Docs\\Отчёт.pdf", "C:\\Docs", "Отчёт.pdf", ("отчёт pdf", "docs"))).unwrap();
        let r = reader(&path).unwrap();
        r.execute_batch("BEGIN").unwrap();
        assert_eq!(r.query_row("SELECT count(*) FROM files", [], |x| x.get::<_, i64>(0)).unwrap(), 1);
        db.insert(&file("C:\\Docs\\報告.pdf", "C:\\Docs", "報告.pdf", ("報告 pdf", "docs"))).unwrap();
        let wal = || std::fs::metadata(tmp.join("files.db-wal")).map_or(0, |m| m.len());
        assert!(!db.checkpoint().unwrap() && wal() > 0, "kept for the search");
        r.execute_batch("COMMIT").unwrap();
        assert!(db.checkpoint().unwrap() && wal() == 0, "cut once it's done");
        drop((db, r));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
