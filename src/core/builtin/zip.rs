// The runtime's release zip, read just enough to take out the files llama-server needs: the central directory, stored
// and deflated entries (miniz_oxide). The zip was checked against the catalog's sha256 before it gets here; names with
// a folder in them are never written. File search reads the start of an Office document's XML with read_head
// (core/files/text.rs); importing chats streams an export's conversations.json with stream (ZIP64 too: an export with
// its images can pass 4 GB or 65,535 files; core/answers/import.rs).
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

pub struct Entry {
    pub name: String,
    method: u16,
    compressed: u64,
    pub size: u64, // as the central directory says; stream reads what the data holds
    offset: u64,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5], b[i + 6], b[i + 7]])
}

const BAD: &str = "The runtime's zip couldn't be read";
const MAX32: u64 = 0xFFFF_FFFF;

fn read_at(f: &mut File, at: u64, n: usize) -> Result<Vec<u8>, String> {
    let mut b = vec![0u8; n];
    f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
    f.read_exact(&mut b).map_err(|e| e.to_string())?;
    Ok(b)
}

// The archive's entries, from its central directory
pub fn entries(f: &mut File) -> Result<Vec<Entry>, String> {
    directory(f, false).map(|(es, _)| es)
}

// An update package's entries (update::walk), only from a zip no other reader can see differently: one end record, the
// file's last 22 bytes, no comment (the zip crate skips one whose comment runs past the end and takes an earlier one);
// ZIP64 only for a number that needs it; no Info-ZIP Unicode name or comment (0x7075, 0x6375), which the zip crate
// reads in place of the name. Then the zip crate velopack unpacks with must list the same directory: the same names
// (it reads one without the UTF-8 flag as CP437), sizes and offsets.
pub fn package_entries(f: &mut File) -> Result<Vec<Entry>, String> {
    let (es, dir_at) = directory(f, true)?;
    let mut z = ::zip::ZipArchive::new(f.try_clone().map_err(|e| e.to_string())?).map_err(|_| BAD)?;
    if z.len() != es.len() || z.central_directory_start() != dir_at {
        return Err(BAD.into());
    }
    for (i, e) in es.iter().enumerate() {
        let theirs = z.by_index(i).map_err(|_| BAD)?;
        if (theirs.name(), theirs.size(), theirs.compressed_size(), theirs.header_start()) != (e.name.as_str(), e.size, e.compressed, e.offset) {
            return Err(BAD.into());
        }
    }
    Ok(es)
}

// The entries and where the directory starts; `strict`: package_entries' rules
fn directory(f: &mut File, strict: bool) -> Result<(Vec<Entry>, u64), String> {
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    // The end record is the last 22 bytes, plus a comment of up to 64 KB
    let tail = len.min(22 + 65_535);
    let buf = read_at(f, len - tail, tail as usize)?;
    let end = (0..buf.len().saturating_sub(21)).rev().find(|&i| u32_at(&buf, i) == 0x0605_4b50).ok_or(BAD)?;
    if strict {
        let ends = (0..buf.len().saturating_sub(3)).filter(|&i| u32_at(&buf, i) == 0x0605_4b50).count();
        if ends != 1 || end + 22 != buf.len() || u16_at(&buf, end + 20) != 0 {
            return Err(BAD.into());
        }
    }
    let mut count = u16_at(&buf, end + 10) as usize;
    let (mut dir_size, mut dir_at) = (u32_at(&buf, end + 12) as u64, u32_at(&buf, end + 16) as u64);
    // ZIP64: the end record's numbers are full and the real ones are in the ZIP64 end record, which the 20-byte locator
    // right before the end record points to
    if count == 0xFFFF || dir_size == MAX32 || dir_at == MAX32 {
        let end_at = len - tail + end as u64;
        let loc = read_at(f, end_at.checked_sub(20).ok_or(BAD)?, 20)?;
        if u32_at(&loc, 0) != 0x0706_4b50 {
            return Err(BAD.into());
        }
        let rec = read_at(f, u64_at(&loc, 8), 56)?;
        if u32_at(&rec, 0) != 0x0606_4b50 {
            return Err(BAD.into());
        }
        let (n, size, at) = (u64_at(&rec, 32), u64_at(&rec, 40), u64_at(&rec, 48));
        if strict && n < 0xFFFF && size < MAX32 && at < MAX32 {
            return Err(BAD.into());
        }
        (count, dir_size, dir_at) = (n.min(u32::MAX as u64) as usize, size, at);
    }
    if dir_at.checked_add(dir_size).is_none_or(|e| e > len) {
        return Err(BAD.into());
    }
    // An entry takes 46 bytes of the directory at least: a count past that is a damaged (or forged) file
    let count = count.min(dir_size as usize / 46);
    let dir = read_at(f, dir_at, dir_size as usize)?;
    let mut out = Vec::with_capacity(count);
    let mut i = 0;
    for _ in 0..count {
        if i + 46 > dir.len() || u32_at(&dir, i) != 0x0201_4b50 {
            return Err(BAD.into());
        }
        let (name_len, extra_len, comment_len) = (u16_at(&dir, i + 28) as usize, u16_at(&dir, i + 30) as usize, u16_at(&dir, i + 32) as usize);
        let name = dir.get(i + 46..i + 46 + name_len).ok_or(BAD)?;
        let mut e = Entry {
            name: String::from_utf8_lossy(name).into_owned(),
            method: u16_at(&dir, i + 10),
            compressed: u32_at(&dir, i + 20) as u64,
            size: u32_at(&dir, i + 24) as u64,
            offset: u32_at(&dir, i + 42) as u64,
        };
        // ZIP64's extra field (id 1) has the full size, compressed size and offset, each only where the field is full
        let extra = dir.get(i + 46 + name_len..i + 46 + name_len + extra_len).ok_or(BAD)?;
        let mut x = 0;
        while x + 4 <= extra.len() {
            let (id, n) = (u16_at(extra, x), u16_at(extra, x + 2) as usize);
            let field = extra.get(x + 4..x + 4 + n).ok_or(BAD)?;
            if strict && matches!(id, 0x7075 | 0x6375) {
                return Err(BAD.into());
            }
            if id == 1 {
                let mut at = 0;
                for v in [&mut e.size, &mut e.compressed, &mut e.offset] {
                    if *v == MAX32 {
                        *v = u64_at(field.get(at..at + 8).ok_or(BAD)?, 0);
                        at += 8;
                        if strict && *v < MAX32 {
                            return Err(BAD.into());
                        }
                    }
                }
                // The zip crate reads a field of 24 bytes or more as all three numbers, full in the entry or not
                if strict && at != n {
                    return Err(BAD.into());
                }
            }
            x += 4 + n;
        }
        out.push(e);
        i += 46 + name_len + extra_len + comment_len;
    }
    Ok((out, dir_at))
}

// One entry's bytes as they inflate, for an entry too large to hold at once (an export's conversations.json)
pub fn stream(mut f: File, e: &Entry) -> Result<Stream, String> {
    use miniz_oxide::{inflate::stream::InflateState, DataFormat};
    let head = read_at(&mut f, e.offset, 30)?;
    if u32_at(&head, 0) != 0x0403_4b50 || !matches!(e.method, 0 | 8) {
        return Err(BAD.into());
    }
    let skip = u16_at(&head, 26) as i64 + u16_at(&head, 28) as i64;
    f.seek(SeekFrom::Current(skip)).map_err(|e| e.to_string())?;
    let inflate = (e.method == 8).then(|| InflateState::new_boxed(DataFormat::Raw));
    Ok(Stream { f: f.take(e.compressed), inflate, input: Vec::new(), at: 0, done: false })
}

pub struct Stream {
    f: io::Take<File>,
    inflate: Option<Box<miniz_oxide::inflate::stream::InflateState>>, // None: stored
    input: Vec<u8>,                                                   // read, inflated up to `at`
    at: usize,
    done: bool,
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use miniz_oxide::{inflate::stream::inflate, MZError, MZFlush, MZStatus};
        let Some(state) = self.inflate.as_mut() else { return self.f.read(buf) };
        let bad = || io::Error::new(io::ErrorKind::InvalidData, BAD);
        while !self.done && !buf.is_empty() {
            if self.at == self.input.len() {
                self.input.resize(64 * 1024, 0);
                let n = self.f.read(&mut self.input)?;
                self.input.truncate(n);
                self.at = 0;
            }
            let eof = self.input.is_empty();
            let r = inflate(state, &self.input[self.at..], buf, if eof { MZFlush::Finish } else { MZFlush::None });
            self.at += r.bytes_consumed;
            match r.status {
                Ok(MZStatus::StreamEnd) => self.done = true,
                Ok(_) | Err(MZError::Buf) if r.bytes_written > 0 || r.bytes_consumed > 0 => {}
                // No progress with input left, or the entry ends before its stream does: damaged
                _ => return Err(bad()),
            }
            if r.bytes_written > 0 {
                return Ok(r.bytes_written);
            }
        }
        Ok(0)
    }
}

// One entry's bytes
pub fn read(f: &mut File, e: &Entry) -> Result<Vec<u8>, String> {
    let mut head = [0u8; 30];
    f.seek(SeekFrom::Start(e.offset)).map_err(|e| e.to_string())?;
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    if u32_at(&head, 0) != 0x0403_4b50 {
        return Err(BAD.into());
    }
    let skip = u16_at(&head, 26) as i64 + u16_at(&head, 28) as i64;
    f.seek(SeekFrom::Current(skip)).map_err(|e| e.to_string())?;
    let mut data = vec![0u8; e.compressed as usize];
    f.read_exact(&mut data).map_err(|e| e.to_string())?;
    let bytes = match e.method {
        0 => data,
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&data, e.size as usize).map_err(|_| BAD.to_string())?,
        _ => return Err(format!("{BAD} (method {})", e.method)),
    };
    if bytes.len() as u64 != e.size {
        return Err(BAD.into());
    }
    Ok(bytes)
}

// The start of one entry's bytes, at most `max`: file search reads an Office document's text from the start of its XML
// and never inflates the rest
pub fn read_head(f: &mut File, e: &Entry, max: usize) -> Result<Vec<u8>, String> {
    use miniz_oxide::{
        inflate::stream::{inflate, InflateState},
        DataFormat, MZError, MZFlush, MZStatus,
    };
    let mut head = [0u8; 30];
    f.seek(SeekFrom::Start(e.offset)).map_err(|e| e.to_string())?;
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    if u32_at(&head, 0) != 0x0403_4b50 {
        return Err(BAD.into());
    }
    let skip = u16_at(&head, 26) as i64 + u16_at(&head, 28) as i64;
    f.seek(SeekFrom::Current(skip)).map_err(|e| e.to_string())?;
    let mut left = e.compressed;
    if e.method == 0 {
        let mut data = vec![0u8; left.min(max as u64) as usize];
        f.read_exact(&mut data).map_err(|e| e.to_string())?;
        return Ok(data);
    }
    if e.method != 8 {
        return Err(format!("{BAD} (method {})", e.method));
    }
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let (mut input, mut chunk, mut out) = (Vec::new(), vec![0u8; 32 * 1024], Vec::new());
    loop {
        if input.is_empty() && left > 0 {
            let n = left.min(32 * 1024) as usize;
            input.resize(n, 0);
            f.read_exact(&mut input).map_err(|e| e.to_string())?;
            left -= n as u64;
        }
        let r = inflate(&mut state, &input, &mut chunk, MZFlush::None);
        input.drain(..r.bytes_consumed);
        out.extend_from_slice(&chunk[..r.bytes_written]);
        if out.len() >= max {
            out.truncate(max);
            return Ok(out);
        }
        match r.status {
            Ok(MZStatus::StreamEnd) => return Ok(out),
            Ok(_) if r.bytes_consumed > 0 || r.bytes_written > 0 => {}
            // No progress: more input, unless it's all read
            Ok(_) | Err(MZError::Buf) if left > 0 || !input.is_empty() => {}
            Ok(_) | Err(MZError::Buf) => return Ok(out),
            Err(_) => return Err(BAD.into()),
        }
    }
}

// Writes the entries `want` takes (plain names only) into `dir`
pub fn extract(zip: &Path, dir: &Path, want: impl Fn(&str) -> bool) -> Result<usize, String> {
    let mut f = File::open(zip).map_err(|e| format!("{}: {e}", zip.display()))?;
    let mut n = 0;
    for e in entries(&mut f)? {
        let plain = !e.name.is_empty() && !e.name.contains(['/', '\\', ':']) && !e.name.starts_with('.');
        if !plain || !want(&e.name) {
            continue;
        }
        let bytes = read(&mut f, &e)?;
        let to = dir.join(&e.name);
        std::fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // A zip as the release's: one stored and one deflated file, and one in a folder that's never written
    pub(crate) fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        build(files, false)
    }

    // The same as ZIP64 writes it: full fields, the real ones in each entry's extra field and the ZIP64 end record
    pub(crate) fn zip64(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        build(files, true)
    }

    fn build(files: &[(&str, &[u8], bool)], z64: bool) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, data, deflate) in files {
            let body = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let method: u16 = if *deflate { 8 } else { 0 };
            let at = out.len() as u32;
            let mut head = Vec::new();
            head.extend(0x0403_4b50u32.to_le_bytes());
            head.extend([20, 0, 0, 0]);
            head.extend(method.to_le_bytes());
            head.extend([0; 8]); // time, date, crc
            head.extend((body.len() as u32).to_le_bytes());
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend(3u16.to_le_bytes());
            head.extend(name.as_bytes());
            head.extend([0, 0, 0]); // an extra field the reader must skip
            out.extend(head);
            out.extend(&body);
            let full = |v: u32| if z64 { u32::MAX } else { v };
            dir.extend(0x0201_4b50u32.to_le_bytes());
            dir.extend([20, 0, 20, 0, 0, 0]);
            dir.extend(method.to_le_bytes());
            dir.extend([0; 8]);
            dir.extend(full(body.len() as u32).to_le_bytes());
            dir.extend(full(data.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend((if z64 { 28u16 } else { 0 }).to_le_bytes());
            dir.extend([0; 10]); // comment, disk, attributes
            dir.extend(full(at).to_le_bytes());
            dir.extend(name.as_bytes());
            if z64 {
                dir.extend(1u16.to_le_bytes());
                dir.extend(24u16.to_le_bytes());
                for v in [data.len() as u64, body.len() as u64, at as u64] {
                    dir.extend(v.to_le_bytes());
                }
            }
        }
        let at = out.len() as u32;
        out.extend(&dir);
        if z64 {
            let rec = out.len() as u64;
            out.extend(0x0606_4b50u32.to_le_bytes());
            out.extend(44u64.to_le_bytes());
            out.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            for v in [files.len() as u64, files.len() as u64, dir.len() as u64, at as u64] {
                out.extend(v.to_le_bytes());
            }
            out.extend(0x0706_4b50u32.to_le_bytes());
            out.extend([0; 4]);
            out.extend(rec.to_le_bytes());
            out.extend(1u32.to_le_bytes());
        }
        let (count, size, at) = if z64 { (u16::MAX, u32::MAX, u32::MAX) } else { (files.len() as u16, dir.len() as u32, at) };
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0; 4]);
        out.extend(count.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    #[test]
    fn takes_out_the_wanted_files() {
        let tmp = std::env::temp_dir().join(format!("rondell-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("out")).unwrap();
        let big = "ggml ".repeat(5000);
        let file = tmp.join("rt.zip");
        std::fs::write(
            &file,
            zip(&[("llama-server.exe", b"MZ exe", false), ("ggml.dll", big.as_bytes(), true), ("sub/evil.dll", b"x", false), ("llama-cli.exe", b"no", false)]),
        )
        .unwrap();
        let n = extract(&file, &tmp.join("out"), |n| n == "llama-server.exe" || n.ends_with(".dll")).unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read(tmp.join("out").join("llama-server.exe")).unwrap(), b"MZ exe");
        assert_eq!(std::fs::read_to_string(tmp.join("out").join("ggml.dll")).unwrap(), big);
        assert!(!tmp.join("out").join("sub").exists() && !tmp.join("out").join("evil.dll").exists() && !tmp.join("out").join("llama-cli.exe").exists());
        // The start of an entry, inflated only that far
        let mut f = File::open(&file).unwrap();
        let es = entries(&mut f).unwrap();
        assert_eq!(read_head(&mut f, &es[1], 12).unwrap(), &big.as_bytes()[..12]);
        assert_eq!(read_head(&mut f, &es[1], 1 << 20).unwrap(), big.as_bytes(), "all of it when it's shorter");
        assert_eq!(read_head(&mut f, &es[0], 2).unwrap(), b"MZ");
        drop(f);
        std::fs::write(&file, b"not a zip").unwrap();
        assert!(extract(&file, &tmp.join("out"), |_| true).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An entry streamed a piece at a time, stored or deflated, from a plain zip and from a ZIP64 one; a damaged stream
    // is an error, never a short read taken for the end
    #[test]
    fn streams_entries_and_reads_zip64() {
        let tmp = std::env::temp_dir().join(format!("rondell-zip64-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let big: Vec<u8> = (0..300_000u32).flat_map(|i| (i % 251).to_le_bytes()).collect();
        for (name, bytes) in [
            ("plain.zip", zip(&[("a.json", b"[1]", false), ("b/conversations.json", &big[..], true)])),
            ("z64.zip", zip64(&[("a.json", b"[1]", false), ("b/conversations.json", &big[..], true)])),
        ] {
            let file = tmp.join(name);
            std::fs::write(&file, bytes).unwrap();
            let es = entries(&mut File::open(&file).unwrap()).unwrap();
            assert_eq!(es.iter().map(|e| (e.name.as_str(), e.size)).collect::<Vec<_>>(), [("a.json", 3), ("b/conversations.json", big.len() as u64)], "{name}");
            let mut got = Vec::new();
            let mut s = stream(File::open(&file).unwrap(), &es[1]).unwrap();
            let mut piece = [0u8; 7000];
            loop {
                let n = s.read(&mut piece).unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&piece[..n]);
            }
            assert!(got == big, "{name}: {} of {} bytes", got.len(), big.len());
            let mut stored = String::new();
            stream(File::open(&file).unwrap(), &es[0]).unwrap().read_to_string(&mut stored).unwrap();
            assert_eq!(stored, "[1]");
        }
        // A forged ZIP64 count: only what the directory can hold is read (no huge allocation)
        let mut forged = zip64(&[("a.json", b"[1]", false)]);
        let rec = forged.windows(4).position(|w| w == 0x0606_4b50u32.to_le_bytes()).unwrap();
        forged[rec + 32..rec + 40].copy_from_slice(&(u64::MAX / 2).to_le_bytes());
        let file = tmp.join("forged.zip");
        std::fs::write(&file, forged).unwrap();
        assert_eq!(entries(&mut File::open(&file).unwrap()).unwrap().len(), 1);
        // The deflated entry ends before its stream does: the stream fails
        let file = tmp.join("cut.zip");
        std::fs::write(&file, zip(&[("c.json", &big[..], true)])).unwrap();
        let mut e = entries(&mut File::open(&file).unwrap()).unwrap().remove(0);
        e.compressed /= 2;
        assert!(stream(File::open(&file).unwrap(), &e).unwrap().read_to_end(&mut Vec::new()).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // An end record of 22 bytes: `count` entries in `size` bytes at `at`, a comment of `comment` bytes said
    fn end(count: u16, size: u32, at: u32, comment: u16) -> Vec<u8> {
        let mut b = 0x0605_4b50u32.to_le_bytes().to_vec();
        b.extend([0; 4]);
        b.extend(count.to_le_bytes());
        b.extend(count.to_le_bytes());
        b.extend(size.to_le_bytes());
        b.extend(at.to_le_bytes());
        b.extend(comment.to_le_bytes());
        b
    }

    // An update package's directory is the one velopack's zip crate finds: a second end record, one in a comment, any
    // comment or ZIP64 no number needs refuses it
    #[test]
    fn a_package_has_one_plain_end() {
        let tmp = std::env::temp_dir().join(format!("rondell-zip-pkg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("p.nupkg");
        let names = |bytes: &[u8], strict: bool| {
            std::fs::write(&file, bytes).unwrap();
            let mut f = File::open(&file).unwrap();
            let es = if strict { package_entries(&mut f) } else { entries(&mut f) };
            es.map(|es| es.into_iter().map(|e| e.name).collect::<Vec<_>>())
        };
        let good = zip(&[("a.json", b"[1]", false), ("b.dll", "ggml ".repeat(500).as_bytes(), true)]);
        assert_eq!(names(&good, true).unwrap(), ["a.json", "b.dll"]);
        // The crate skips an end record whose comment runs past the file's end and takes the one before: a clean
        // directory after a hostile one
        let hostile = zip(&[("a.json", b"[1]", false), ("evil.exe", b"MZ", false)]);
        let dir_at = u32_at(&hostile, hostile.len() - 6) as usize;
        let first = 46 + u16_at(&hostile, dir_at + 28) as usize;
        let mut forged = hostile.clone();
        forged.extend_from_slice(&hostile[dir_at..dir_at + first]);
        forged.extend(end(1, first as u32, hostile.len() as u32, u16::MAX));
        assert_eq!(names(&forged, false).unwrap(), ["a.json"]);
        assert_eq!(::zip::ZipArchive::new(io::Cursor::new(&forged)).unwrap().len(), 2);
        assert!(names(&forged, true).is_err());
        // A fake end record in the comment
        let mut fake = good.clone();
        let n = fake.len();
        fake[n - 2..].copy_from_slice(&22u16.to_le_bytes());
        fake.extend(end(0, 0, 0, 0));
        assert_eq!(names(&fake, false).unwrap(), Vec::<String>::new());
        assert!(names(&fake, true).is_err());
        // A comment
        let mut commented = good.clone();
        commented[n - 2..].copy_from_slice(&5u16.to_le_bytes());
        commented.extend(b"hello");
        assert!(names(&commented, false).is_ok() && names(&commented, true).is_err());
        // ZIP64 for numbers that fit in the end record
        let z64 = zip64(&[("a.json", b"[1]", false)]);
        assert!(names(&z64, false).is_ok() && names(&z64, true).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // A package's names are the ones the zip crate reads: no Info-ZIP Unicode name or comment, which it would read in
    // place of the name, and none it would read as CP437 (non-ASCII without the UTF-8 flag)
    #[test]
    fn a_package_name_is_read_one_way() {
        let tmp = std::env::temp_dir().join(format!("rondell-zip-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("p.nupkg");
        let read = |bytes: &[u8]| {
            std::fs::write(&file, bytes).unwrap();
            let mut f = File::open(&file).unwrap();
            (entries(&mut f).map(|es| es[0].name.clone()), directory(&mut f, true).is_ok(), package_entries(&mut f).is_ok())
        };
        let plain = zip(&[("a.json", b"[1]", false)]);
        assert_eq!(read(&plain), (Ok("a.json".to_string()), true, true));
        // The first entry's directory record with an extra field: its size, then the end record's directory size
        let with_extra = |id: u16| {
            let mut field = id.to_le_bytes().to_vec();
            field.extend(10u16.to_le_bytes());
            field.extend([1, 0, 0, 0, 0]);
            field.extend(b"evil.");
            let dir_at = u32_at(&plain, plain.len() - 6) as usize;
            let at = dir_at + 46 + u16_at(&plain, dir_at + 28) as usize;
            let mut z = [&plain[..at], &field, &plain[at..]].concat();
            z[dir_at + 30..dir_at + 32].copy_from_slice(&(field.len() as u16).to_le_bytes());
            let size = u32_at(&z, z.len() - 10) + field.len() as u32;
            let n = z.len();
            z[n - 10..n - 6].copy_from_slice(&size.to_le_bytes());
            z
        };
        for id in [0x7075, 0x6375] {
            assert_eq!(read(&with_extra(id)), (Ok("a.json".to_string()), false, false), "{id:#x}");
        }
        assert_eq!(read(&with_extra(0xCAFE)), (Ok("a.json".to_string()), true, true), "another field is skipped");
        // No UTF-8 flag: the crate reads é's two bytes as CP437's "├⌐"
        assert_eq!(read(&zip(&[("é.json", b"[1]", false)])), (Ok("é.json".to_string()), true, false));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
