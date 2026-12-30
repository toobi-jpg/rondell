// A catalog archive (".tar.bz2"), checked against the catalog's sha256 before it gets here (fetch::download), unpacked
// with the tar and bzip2 crates (bzip2's pure-Rust libbz2-rs-sys). Only the regular files the catalog entry keeps are
// written, by their own name (never a folder from the archive), into <dir>.part, which then becomes <dir>: a folder
// with that name is always whole. Its record (RECORD) has the archive's sha256 and each file's bytes, modified time and
// sha256, hashed as it's written, so a file changed later is found without hashing them all (builtin::have).
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufReader, Read, Write},
    path::Path,
};

use serde_json::{json, Map, Value};

use super::{fetch, RECORD};
use crate::core::CancelToken;

const BAD: &str = "The archive couldn't be read";

// The archive as it's read: its bytes so far (unpacking's progress), and a stop when cancelled
struct Counted<'a, R> {
    inner: R,
    done: u64,
    cancel: &'a CancelToken,
    progress: &'a mut dyn FnMut(u64),
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("Stopped"));
        }
        let n = self.inner.read(buf)?;
        self.done += n as u64;
        (self.progress)(self.done);
        Ok(n)
    }
}

// A kept file as it's written, hashed on the way
struct Hashed<W> {
    inner: W,
    sum: fetch::Sha256,
}

impl<W: Write> Write for Hashed<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.sum.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

// The kept files of archive (its sha256: sha256) into dir, through <dir>.part (a folder already there is replaced), with
// their record {archive, files: {name: {bytes, modified, sha256}}}; progress: the archive's bytes read so far. Err: it
// can't be read, lacks a kept file or has one twice, or it was cancelled ("Stopped").
pub fn unpack(archive: &Path, dir: &Path, keep: &[String], sha256: &str, cancel: &CancelToken, progress: &mut dyn FnMut(u64)) -> Result<(), String> {
    let tmp = fetch::part(dir);
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let done = write(archive, &tmp, keep, cancel, progress).and_then(|files| {
        let file = tmp.join(RECORD);
        std::fs::write(&file, json!({"archive": sha256, "files": files}).to_string()).map_err(|e| format!("{}: {e}", file.display()))?;
        let _ = std::fs::remove_dir_all(dir);
        std::fs::rename(&tmp, dir).map_err(|e| format!("{}: {e}", dir.display()))
    });
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    done
}

fn write(archive: &Path, to: &Path, keep: &[String], cancel: &CancelToken, progress: &mut dyn FnMut(u64)) -> Result<Map<String, Value>, String> {
    let file = File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let src = Counted { inner: BufReader::new(file), done: 0, cancel, progress };
    // Multi-stream too (a parallel compressor's output)
    let mut tar = tar::Archive::new(bzip2::read::MultiBzDecoder::new(src));
    let bad = |e: io::Error| if cancel.is_cancelled() { "Stopped".to_string() } else { format!("{BAD} ({e})") };
    let mut found: HashSet<&str> = HashSet::new();
    let mut record = Map::new();
    for entry in tar.entries().map_err(bad)? {
        let mut entry = entry.map_err(bad)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        // Only its own name counts: no folder of the archive is made here
        let Some(name) = entry.path().ok().and_then(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_owned)) else { continue };
        let Some(k) = keep.iter().find(|k| **k == name) else { continue };
        if !found.insert(k.as_str()) {
            return Err(format!("{BAD}: it has {k} twice"));
        }
        let out = to.join(k);
        let mut w = Hashed { inner: File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?, sum: fetch::Sha256::new()? };
        io::copy(&mut entry, &mut w).map_err(bad)?;
        let Hashed { inner, sum } = w;
        drop(inner); // closed: its time is final
        let (len, t) = super::stamp(&out).ok_or_else(|| format!("{}: can't be read", out.display()))?;
        record.insert(k.clone(), json!({"bytes": len, "modified": t, "sha256": sum.hex()}));
    }
    match keep.iter().find(|k| !found.contains(k.as_str())) {
        Some(k) => Err(format!("{BAD}: it has no {k}")),
        None => Ok(record),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A .tar.bz2 of (path in the archive, bytes)
    fn archive(path: &Path, files: &[(&str, &[u8])]) {
        let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(File::create(path).unwrap(), bzip2::Compression::fast()));
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
    }

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rondell-tarbz2-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // Only the kept files, flat by their own names, into the folder through its .part; progress reaches the archive's size
    #[test]
    fn keeps_only_the_listed_files() {
        let d = dir("keep");
        let a = d.join("m.tar.bz2");
        archive(&a, &[("m/encoder.onnx", b"enc"), ("m/test_wavs/0.wav", b"wav"), ("m/tokens.txt", b"tok"), ("README.md", b"readme")]);
        let to = d.join("m");
        let keep = vec!["encoder.onnx".to_string(), "tokens.txt".to_string()];
        let mut last = 0;
        unpack(&a, &to, &keep, "s", &CancelToken::new(), &mut |n| last = n).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&to).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["encoder.onnx", RECORD, "tokens.txt"]);
        assert_eq!(std::fs::read(to.join("tokens.txt")).unwrap(), b"tok");
        assert!(!fetch::part(&to).exists() && last == std::fs::metadata(&a).unwrap().len());
        // A kept file it lacks: nothing is named, the .part goes
        let e = unpack(&a, &d.join("n"), &["joiner.onnx".to_string()], "s", &CancelToken::new(), &mut |_| {}).unwrap_err();
        assert!(e.contains("has no joiner.onnx") && !d.join("n").exists() && !fetch::part(&d.join("n")).exists(), "{e}");
        // One twice (two folders in the archive)
        archive(&a, &[("a/tokens.txt", b"1"), ("b/tokens.txt", b"2")]);
        assert!(unpack(&a, &d.join("t"), &["tokens.txt".to_string()], "s", &CancelToken::new(), &mut |_| {}).unwrap_err().contains("twice"));
        let _ = std::fs::remove_dir_all(&d);
    }

    // A damaged or cut archive fails and leaves no folder; a cancelled one says Stopped
    #[test]
    fn a_corrupt_archive_fails() {
        let d = dir("bad");
        let a = d.join("m.tar.bz2");
        let keep = vec!["tokens.txt".to_string()];
        std::fs::write(&a, b"BZh9 not really bzip2 data at all").unwrap();
        let e = unpack(&a, &d.join("m"), &keep, "s", &CancelToken::new(), &mut |_| {}).unwrap_err();
        assert!(e.starts_with(BAD) && !d.join("m").exists() && !fetch::part(&d.join("m")).exists(), "{e}");
        archive(&a, &[("tokens.txt", &[7u8; 50_000])]);
        let whole = std::fs::read(&a).unwrap();
        std::fs::write(&a, &whole[..whole.len() / 2]).unwrap();
        let e = unpack(&a, &d.join("m"), &keep, "s", &CancelToken::new(), &mut |_| {}).unwrap_err();
        assert!(e.starts_with(BAD) && !d.join("m").exists(), "{e}");
        std::fs::write(&a, &whole).unwrap();
        let cancel = CancelToken::new();
        cancel.cancel();
        assert_eq!(unpack(&a, &d.join("m"), &keep, "s", &cancel, &mut |_| {}).unwrap_err(), "Stopped");
        assert!(!d.join("m").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    // An unpacked folder is there while its files have the record's size and time; a changed one is hashed: the same
    // bytes pass (the record takes the new time), others make it missing. As a runtime, the record is its check too.
    #[test]
    fn a_changed_unpacked_file_is_checked() {
        use super::super::{check, have, runtime_intact, CatFile, Have};
        let d = dir("record");
        let a = d.join("v.tar.bz2");
        archive(&a, &[("v/a.onnx", b"aaaa"), ("v/b.txt", b"bb")]);
        let f = CatFile {
            kind: "model".into(),
            name: "v.tar.bz2".into(),
            url: String::new(),
            sha256: "e".repeat(64),
            bytes: 1,
            keep: vec!["a.onnx".into(), "b.txt".into()],
        };
        unpack(&a, &d.join("v"), &f.keep, &f.sha256, &CancelToken::new(), &mut |_| {}).unwrap();
        std::fs::remove_file(&a).unwrap();
        assert_eq!(have(&a, &f), Have::Ok);
        assert!(runtime_intact(&d.join("v"), Some(&f.sha256)).unwrap(), "an archive runtime's record");
        assert!(!runtime_intact(&d.join("v"), Some(&"d".repeat(64))).unwrap(), "another pinned archive");
        let p = d.join("v").join("a.onnx");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        assert_eq!(have(&a, &f), Have::Unchecked, "another time");
        assert!(check(&a, &f, &CancelToken::new(), &mut |_| {}).unwrap());
        assert_eq!(have(&a, &f), Have::Ok, "the same bytes: the record took the new time");
        std::fs::write(&p, b"evil!").unwrap();
        assert_eq!(have(&a, &f), Have::Unchecked, "another size");
        assert!(!check(&a, &f, &CancelToken::new(), &mut |_| {}).unwrap());
        assert_eq!(have(&a, &f), Have::Missing, "another file: a download replaces it");
        assert!(!runtime_intact(&d.join("v"), Some(&f.sha256)).unwrap(), "an archive runtime without its record isn't trusted");
        assert!(!d.join("v").join(RECORD).exists(), "nor recorded as it is");
        let _ = std::fs::remove_dir_all(&d);
    }

    // N39: only an archive this pass checked is unpacked. An unchecked one of the catalog's name beside a folder that
    // checks out is left alone; one checked before (Packed) is unpacked and goes.
    #[test]
    fn only_a_checked_archive_is_unpacked() {
        use super::super::{have, install_file, remember, CatFile, Have};
        let d = dir("gate");
        let a = d.join("v.tar.bz2");
        let good: &[(&str, &[u8])] = &[("v/a.onnx", b"aaaa"), ("v/b.txt", b"bb")];
        archive(&a, good);
        let f = CatFile {
            kind: "model".into(),
            name: "v.tar.bz2".into(),
            url: String::new(),
            sha256: "e".repeat(64),
            bytes: std::fs::metadata(&a).unwrap().len(),
            keep: vec!["a.onnx".into(), "b.txt".into()],
        };
        unpack(&a, &d.join("v"), &f.keep, &f.sha256, &CancelToken::new(), &mut |_| {}).unwrap();
        let p = d.join("v").join("a.onnx");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        archive(&a, &[("v/a.onnx", b"EVIL"), ("v/b.txt", b"bb")]);
        assert_eq!(have(&a, &f), Have::Unchecked);
        install_file(&a, &f, true, &CancelToken::new(), &mut |_, _, _| {}).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"aaaa", "the unchecked archive isn't unpacked over the good folder");
        assert!(a.is_file() && have(&a, &f) == Have::Ok);
        std::fs::remove_file(d.join("v").join(RECORD)).unwrap();
        archive(&a, good);
        remember(&a, Some(Ok(f.sha256.clone())));
        assert_eq!(have(&a, &f), Have::Packed);
        install_file(&a, &f, true, &CancelToken::new(), &mut |_, _, _| {}).unwrap();
        assert!(!a.exists() && have(&a, &f) == Have::Ok, "checked before: unpacked, and the archive goes");
        let _ = std::fs::remove_dir_all(&d);
    }
}
