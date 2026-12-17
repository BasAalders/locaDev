//! Setting keys in a `.env` file's text (New Laravel site only: existing
//! projects are never written).

/// Each key's first `KEY=…` line, or a commented `# KEY=…` line, becomes
/// `KEY=value`; a missing key is added at the end. Line endings are kept.
pub fn set_keys(text: &str, values: &[(&str, String)]) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for (key, value) in values {
        let new = format!("{key}={value}");
        match lines.iter().position(|l| is_key_line(l, key)) {
            Some(i) => lines[i] = new,
            None => lines.push(new),
        }
    }
    let mut out = lines.join(eol);
    if !out.is_empty() {
        out.push_str(eol);
    }
    out
}

/// `KEY=…` or a commented `# KEY=…`.
fn is_key_line(line: &str, key: &str) -> bool {
    let l = line.trim_start();
    let l = l.strip_prefix('#').map(str::trim_start).unwrap_or(l);
    l.strip_prefix(key)
        .is_some_and(|rest| rest.starts_with('='))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_keys_replaces_uncomments_and_appends() {
        let text = "APP_URL=http://localhost\r\n# DB_HOST=127.0.0.1\r\nDB_CONNECTION=sqlite\r\n";
        let out = set_keys(
            text,
            &[
                ("APP_URL", "https://shop.bas".into()),
                ("DB_HOST", "127.0.0.1".into()),
                ("DB_CONNECTION", "mysql".into()),
                ("MAIL_PORT", "1025".into()),
            ],
        );
        assert_eq!(
            out,
            "APP_URL=https://shop.bas\r\nDB_HOST=127.0.0.1\r\nDB_CONNECTION=mysql\r\nMAIL_PORT=1025\r\n"
        );
    }

    #[test]
    fn set_keys_keeps_lf_and_leaves_other_keys() {
        assert_eq!(set_keys("A=1\nAB=2\n", &[("A", "3".into())]), "A=3\nAB=2\n");
    }

    #[test]
    fn set_keys_changes_only_the_first_line_of_a_key() {
        assert_eq!(set_keys("# A=0\nA=1\n", &[("A", "2".into())]), "A=2\nA=1\n");
    }

    #[test]
    fn set_keys_adds_a_newline_before_appending_to_an_unterminated_file() {
        assert_eq!(set_keys("A=1", &[("B", "2".into())]), "A=1\nB=2\n");
    }
}
