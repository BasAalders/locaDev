//! Reading a project's `.env` (design §6.4). Read only, never written.

use std::collections::BTreeMap;
use std::path::Path;

/// `KEY=value` lines as Laravel's dotenv reads them, for the keys locaDev uses.
pub fn parse_env(text: &str) -> BTreeMap<String, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, rest)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            continue;
        }
        out.insert(key.to_string(), value(rest.trim_start()));
    }
    out
}

/// A quoted value ends at its closing quote (escapes kept as written); an
/// unquoted one ends at ` #`.
fn value(rest: &str) -> String {
    for q in ['"', '\''] {
        if let Some(inner) = rest.strip_prefix(q) {
            let mut prev = '\0';
            for (i, c) in inner.char_indices() {
                if c == q && !(q == '"' && prev == '\\') {
                    return inner[..i].to_string();
                }
                prev = c;
            }
            return inner.to_string();
        }
    }
    let end = rest.find(" #").unwrap_or(rest.len());
    rest[..end].trim().to_string()
}

/// The project's `.env`, or `None` when there is none.
pub fn read_env(project: &Path) -> Option<BTreeMap<String, String>> {
    let bytes = std::fs::read(project.join(".env")).ok()?;
    Some(parse_env(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_laravel_env_lines() {
        let e = parse_env(
            "# comment\n\nAPP_NAME=Shop\nA=\"a b # c\"\nB='x'\nC=value # note\nexport D=v\nE=\n  F = spaced \nG=\"line\\nnext\"\nnot a line\n",
        );
        assert_eq!(e["APP_NAME"], "Shop");
        assert_eq!(e["A"], "a b # c");
        assert_eq!(e["B"], "x");
        assert_eq!(e["C"], "value");
        assert_eq!(e["D"], "v");
        assert_eq!(e["E"], "");
        assert_eq!(e["F"], "spaced");
        assert_eq!(e["G"], "line\\nnext");
        assert!(!e.contains_key("# comment"));
        assert_eq!(e.len(), 8);
    }

    #[test]
    fn crlf_and_bom_are_ignored() {
        let e = parse_env("\u{feff}APP_NAME=Shop\r\nDB_CONNECTION=mysql\r\n");
        assert_eq!(e.len(), 2);
        assert_eq!(e["APP_NAME"], "Shop");
        assert_eq!(e["DB_CONNECTION"], "mysql");
    }

    #[test]
    fn missing_env_is_none() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".env.example"), "DB_CONNECTION=mysql").unwrap();
        assert!(read_env(dir.path()).is_none());
        std::fs::write(dir.path().join(".env"), "DB_CONNECTION=sqlite").unwrap();
        assert_eq!(read_env(dir.path()).unwrap()["DB_CONNECTION"], "sqlite");
    }
}
