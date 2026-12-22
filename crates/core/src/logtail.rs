//! Reading a growing log file from where the window last stopped.

use std::path::Path;

/// Whole lines from `offset` on, and the offset after the last one read.
pub fn read_from(path: &Path, offset: u64, max_bytes: u64) -> (String, u64) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return (String::new(), 0);
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut start = if offset > len { 0 } else { offset };
    let near_end = start == 0 && len > max_bytes;
    if near_end {
        start = len - max_bytes;
    }
    let want = (len - start).min(max_bytes);
    let mut buf = Vec::with_capacity(want as usize);
    if f.seek(SeekFrom::Start(start)).is_err()
        || f.by_ref().take(want).read_to_end(&mut buf).is_err()
    {
        return (String::new(), start);
    }
    let mut from = 0;
    if near_end {
        // Begin at a line start: skip the part of a line cut by the window.
        let mut prev = [0u8];
        let at_line_start = f.seek(SeekFrom::Start(start - 1)).is_ok()
            && f.read_exact(&mut prev).is_ok()
            && prev[0] == b'\n';
        if !at_line_start {
            from = buf
                .iter()
                .position(|b| *b == b'\n')
                .map_or(buf.len(), |i| i + 1);
        }
    }
    let end = match buf.iter().rposition(|b| *b == b'\n') {
        Some(i) if i + 1 > from => i + 1,
        // One line longer than the whole window: hand it over as it is.
        _ if buf.len() as u64 == max_bytes => buf.len(),
        _ => from,
    };
    let text = String::from_utf8_lossy(&buf[from..end]).into_owned();
    (text, start + end as u64)
}

/// A read that knows a replaced file from a grown one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Marked {
    pub text: String,
    pub offset: u64,
    /// Fingerprint of the bytes just before `offset`; the next read sends it.
    pub mark: String,
    /// The file was cleared or replaced: `text` is from its start.
    pub restarted: bool,
}

/// [`read_from`], but from the start again when the bytes before `offset`
/// are no longer those of `mark` (cleared, and grown past `offset` since).
pub fn read_marked(path: &Path, offset: u64, mark: &str, max_bytes: u64) -> Marked {
    let restarted = offset > 0 && mark_at(path, offset).as_deref() != Some(mark);
    let from = if restarted { 0 } else { offset };
    let (text, offset) = read_from(path, from, max_bytes);
    Marked {
        text,
        offset,
        mark: mark_at(path, offset).unwrap_or_default(),
        restarted,
    }
}

/// Fingerprint of the (at most 256) bytes before `offset`; `None` when the
/// file is shorter than that or can't be read.
fn mark_at(path: &Path, offset: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let n = offset.min(256);
    let mut buf = vec![0; n as usize];
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(offset - n)).ok()?;
    f.read_exact(&mut buf).ok()?;
    Some(crate::envedit::fingerprint(&buf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn read_from_returns_whole_lines_and_follows() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.log");
        std::fs::write(&f, "a\nb\nc").unwrap();
        assert_eq!(read_from(&f, 0, 1024), ("a\nb\n".to_string(), 4));
        std::fs::OpenOptions::new()
            .append(true)
            .open(&f)
            .unwrap()
            .write_all(b"\nd\n")
            .unwrap();
        assert_eq!(read_from(&f, 4, 1024), ("c\nd\n".to_string(), 8));
        assert_eq!(read_from(&f, 8, 1024), (String::new(), 8));
        std::fs::write(&f, "x\n").unwrap();
        assert_eq!(read_from(&f, 8, 1024), ("x\n".to_string(), 2));
    }

    #[test]
    fn read_from_starts_near_the_end_of_big_files() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("big.log");
        let body: String = (0..1000).map(|i| format!("line {i:04}\n")).collect();
        std::fs::write(&f, &body).unwrap();
        let (text, off) = read_from(&f, 0, 100);
        assert_eq!(off, body.len() as u64);
        assert!(text.starts_with("line "), "{text}");
        assert!(text.ends_with("line 0999\n"));
        assert!(text.len() <= 100);
        // A later read goes on from there, not from near the end.
        assert_eq!(read_from(&f, off, 100), (String::new(), off));
    }

    #[test]
    fn a_missing_file_is_empty_and_bad_utf8_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            read_from(&dir.path().join("none"), 5, 10),
            (String::new(), 0)
        );
        let f = dir.path().join("b.log");
        std::fs::write(&f, b"ok \xff\n").unwrap();
        assert_eq!(read_from(&f, 0, 1024).0, "ok \u{fffd}\n");
    }

    #[test]
    fn a_log_cleared_and_regrown_between_reads_starts_over() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.log");
        std::fs::write(&f, "one\ntwo\n").unwrap();
        let a = read_marked(&f, 0, "", 1024);
        assert_eq!((a.text.as_str(), a.restarted), ("one\ntwo\n", false));
        std::fs::write(&f, "one\ntwo\nthree\n").unwrap();
        let b = read_marked(&f, a.offset, &a.mark, 1024);
        assert_eq!((b.text.as_str(), b.restarted), ("three\n", false));
        std::fs::write(&f, "new start\nand much more than before\n").unwrap();
        let c = read_marked(&f, b.offset, &b.mark, 1024);
        assert!(c.restarted);
        assert_eq!(c.text, "new start\nand much more than before\n");
        std::fs::write(&f, "x\n").unwrap();
        let d = read_marked(&f, c.offset, &c.mark, 1024);
        assert_eq!((d.text.as_str(), d.restarted), ("x\n", true));
    }
}
