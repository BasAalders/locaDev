//! The managed block in the Windows hosts file: `# locaDev start` … `# locaDev end`.
//! Everything outside the block stays byte-identical.

pub const START: &str = "# locaDev start";
pub const END: &str = "# locaDev end";

/// `127.0.0.1 <name>.bas` lines, sorted, between the markers.
pub fn render_block(names: &[String]) -> Vec<String> {
    let mut sorted: Vec<&String> = names.iter().collect();
    sorted.sort();
    sorted.dedup();
    let mut lines = vec![START.to_string()];
    lines.extend(sorted.iter().map(|n| format!("127.0.0.1 {n}.bas")));
    lines.push(END.to_string());
    lines
}

/// `current` with the block replaced (or added, or removed when `names` is empty).
pub fn update_hosts(current: &str, names: &[String]) -> String {
    // The file's own line ending; CRLF (Windows) when it has none yet.
    let nl = if current.contains("\r\n") || !current.contains('\n') {
        "\r\n"
    } else {
        "\n"
    };
    let block: String = if names.is_empty() {
        String::new()
    } else {
        render_block(names)
            .iter()
            .map(|l| format!("{l}{nl}"))
            .collect()
    };
    if let Some((start, end)) = find_block(current) {
        return format!("{}{block}{}", &current[..start], &current[end..]);
    }
    // No whole block. A lone marker line (an interrupted edit by hand) would
    // pair with the next block's marker and swallow the lines between: drop it.
    let cleaned: String = current
        .split_inclusive('\n')
        .filter(|l| {
            let bare = l.trim_end_matches(['\r', '\n']).trim();
            bare != START && bare != END
        })
        .collect();
    let current = cleaned.as_str();
    if block.is_empty() {
        return current.to_string();
    }
    let sep = if current.is_empty() || current.ends_with('\n') {
        ""
    } else {
        nl
    };
    format!("{current}{sep}{block}")
}

/// Byte range of the block: from the start of the start marker's line to just
/// after the end marker's line ending (or the end of the file).
fn find_block(text: &str) -> Option<(usize, usize)> {
    let mut start = None;
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']).trim();
        let next = pos + line.len();
        match start {
            None if bare == START => start = Some(pos),
            Some(s) if bare == END => return Some((s, next)),
            _ => {}
        }
        pos = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_start_marker_without_an_end_is_dropped_and_lines_after_it_kept() {
        let broken = "a\n# locaDev start\nb\n";
        let once = update_hosts(broken, &names(&["x"]));
        assert_eq!(
            once,
            "a\nb\n# locaDev start\n127.0.0.1 x.bas\n# locaDev end\n"
        );
        let twice = update_hosts(&once, &names(&["x", "y"]));
        assert!(twice.starts_with("a\nb\n"), "{twice}");
        assert_eq!(update_hosts(broken, &[]), "a\nb\n");
    }

    #[test]
    fn block_is_sorted_between_markers() {
        assert_eq!(
            render_block(&names(&["shop", "blog"])),
            vec![START, "127.0.0.1 blog.bas", "127.0.0.1 shop.bas", END]
        );
    }

    #[test]
    fn adds_block_and_keeps_other_lines() {
        let out = update_hosts("127.0.0.1 localhost\r\n", &names(&["shop"]));
        assert_eq!(
            out,
            "127.0.0.1 localhost\r\n# locaDev start\r\n127.0.0.1 shop.bas\r\n# locaDev end\r\n"
        );
    }

    #[test]
    fn replaces_existing_block_only() {
        let before = "# other tool\r\n10.0.0.1 x.test\r\n";
        let after = "# after\r\n192.168.1.2  nas   \r\n";
        let current =
            format!("{before}# locaDev start\r\n127.0.0.1 old.bas\r\n# locaDev end\r\n{after}");
        let out = update_hosts(&current, &names(&["new"]));
        assert_eq!(
            out,
            format!("{before}# locaDev start\r\n127.0.0.1 new.bas\r\n# locaDev end\r\n{after}")
        );
    }

    #[test]
    fn empty_names_removes_block() {
        let current = "a b\r\n# locaDev start\r\n127.0.0.1 old.bas\r\n# locaDev end\r\nc d\r\n";
        let out = update_hosts(current, &[]);
        assert_eq!(out, "a b\r\nc d\r\n");
        assert!(!out.contains("# locaDev"));
    }

    #[test]
    fn empty_names_without_block_is_unchanged() {
        assert_eq!(update_hosts("a b", &[]), "a b");
    }

    #[test]
    fn no_trailing_newline_input() {
        assert_eq!(
            update_hosts("a b", &names(&["shop"])),
            "a b\r\n# locaDev start\r\n127.0.0.1 shop.bas\r\n# locaDev end\r\n"
        );
    }

    #[test]
    fn lf_file_stays_lf() {
        assert_eq!(
            update_hosts("a b\n", &names(&["shop"])),
            "a b\n# locaDev start\n127.0.0.1 shop.bas\n# locaDev end\n"
        );
    }

    #[test]
    fn block_at_end_without_newline_is_replaced() {
        let current = "a b\n# locaDev start\n127.0.0.1 old.bas\n# locaDev end";
        assert_eq!(
            update_hosts(current, &names(&["new"])),
            "a b\n# locaDev start\n127.0.0.1 new.bas\n# locaDev end\n"
        );
    }
}
