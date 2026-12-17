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
}
