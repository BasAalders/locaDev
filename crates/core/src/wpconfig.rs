//! Reading a WordPress site's `wp-config.php` (M6b): its `define(...)`
//! lines and `$table_prefix`. Read only: locaDev never rewrites this file
//! for the database.

use crate::services::DbNeed;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WpConfig {
    /// Each constant's value: a string's text, or the bare PHP (`true`).
    pub defines: BTreeMap<String, String>,
    pub table_prefix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WpDb {
    Local(DbNeed),
    /// `DB_HOST` names another server.
    Remote(String),
}

/// One address setting in `wp-config.php` that is not the site's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddressFix {
    pub key: String,
    pub now: String,
}

pub fn parse(text: &str) -> WpConfig {
    let toks = tokens(text);
    let mut c = WpConfig::default();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i].kind {
            Tok::Ident(w) if w.eq_ignore_ascii_case("define") && is_call_start(&toks, i) => {
                if let Some((name, value, next)) = define_at(text, &toks, i) {
                    // PHP keeps the first definition of a constant.
                    c.defines.entry(name).or_insert(value);
                    i = next;
                    continue;
                }
            }
            Tok::Var(v) if v == "table_prefix" => {
                if let [eq, value, end, ..] = &toks[i + 1..]
                    && eq.kind == Tok::Punct('=')
                    && end.kind == Tok::Punct(';')
                    && let Tok::Str(p) = &value.kind
                {
                    c.table_prefix = Some(p.clone());
                }
            }
            _ => {}
        }
        i += 1;
    }
    c
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Str(String),
    Ident(String),
    /// `$name`, without the `$`.
    Var(String),
    Punct(char),
}

#[derive(Debug, Clone)]
struct Token {
    kind: Tok,
    start: usize,
    end: usize,
}

/// PHP's tokens as far as `define(...)` and `$table_prefix = ...;` need
/// them, with comments dropped and strings unescaped.
fn tokens(text: &str) -> Vec<Token> {
    let b: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| b.get(i).map(|&(_, c)| c);
    let pos = |i: usize| b.get(i).map_or(text.len(), |&(p, _)| p);
    let ident = |c: char| c.is_alphanumeric() || c == '_' || c == '\\' || !c.is_ascii();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        let start = i;
        if c.is_whitespace() {
            i += 1;
        } else if (c == '/' && at(i + 1) == Some('/')) || (c == '#' && at(i + 1) != Some('[')) {
            while at(i).is_some_and(|c| c != '\n') {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == Some('*') {
            i += 2;
            while at(i).is_some() && !(at(i) == Some('*') && at(i + 1) == Some('/')) {
                i += 1;
            }
            i += 2;
        } else if c == '\'' || c == '"' {
            let mut s = String::new();
            i += 1;
            while let Some(ch) = at(i) {
                if ch == c {
                    i += 1;
                    break;
                }
                if ch == '\\'
                    && let Some(next) = at(i + 1)
                {
                    let unescaped = match (c, next) {
                        (_, '\\') => Some('\\'),
                        ('\'', '\'') => Some('\''),
                        ('"', '"') => Some('"'),
                        ('"', '$') => Some('$'),
                        ('"', 'n') => Some('\n'),
                        ('"', 't') => Some('\t'),
                        _ => None,
                    };
                    if let Some(u) = unescaped {
                        s.push(u);
                        i += 2;
                        continue;
                    }
                }
                s.push(ch);
                i += 1;
            }
            out.push(Token {
                kind: Tok::Str(s),
                start: pos(start),
                end: pos(i),
            });
        } else if c == '$' && at(i + 1).is_some_and(ident) {
            i += 1;
            while at(i).is_some_and(ident) {
                i += 1;
            }
            out.push(Token {
                kind: Tok::Var(text[pos(start + 1)..pos(i)].to_string()),
                start: pos(start),
                end: pos(i),
            });
        } else if ident(c) {
            while at(i).is_some_and(ident) {
                i += 1;
            }
            out.push(Token {
                kind: Tok::Ident(text[pos(start)..pos(i)].to_string()),
                start: pos(start),
                end: pos(i),
            });
        } else {
            i += 1;
            out.push(Token {
                kind: Tok::Punct(c),
                start: pos(start),
                end: pos(i),
            });
        }
    }
    out
}

/// `define` here is a call of the function, not a method (`->define`,
/// `::define`) or a declaration (`function define`).
fn is_call_start(toks: &[Token], i: usize) -> bool {
    let before = i.checked_sub(1).map(|j| &toks[j].kind);
    let not_member = !matches!(before, Some(Tok::Punct('>' | ':')));
    let not_decl = !matches!(before, Some(Tok::Ident(w)) if w.eq_ignore_ascii_case("function"));
    not_member && not_decl && toks.get(i + 1).is_some_and(|t| t.kind == Tok::Punct('('))
}

/// `define('NAME', value)` at `i`: the name, the value (a string's text, or
/// the PHP as written) and the index after `)`.
fn define_at(text: &str, toks: &[Token], i: usize) -> Option<(String, String, usize)> {
    let Tok::Str(name) = &toks.get(i + 2)?.kind else {
        return None;
    };
    if toks.get(i + 3)?.kind != Tok::Punct(',') {
        return None;
    }
    let first = i + 4;
    let mut depth = 0;
    let mut j = first;
    loop {
        match toks.get(j)?.kind {
            Tok::Punct('(' | '[') => depth += 1,
            Tok::Punct(')' | ']') if depth > 0 => depth -= 1,
            Tok::Punct(')') => break,
            // define()'s third argument (case-insensitive flag) ends the value.
            Tok::Punct(',') if depth == 0 => break,
            _ => {}
        }
        j += 1;
    }
    if j == first {
        return None;
    }
    let value = match &toks[first..j] {
        [
            Token {
                kind: Tok::Str(s), ..
            },
        ] => s.clone(),
        many => text[many[0].start..many[many.len() - 1].end].to_string(),
    };
    Some((name.clone(), value, j + 1))
}

/// `None` when the site has no `wp-config.php` (or it can't be read).
pub fn read(site_path: &Path) -> Option<WpConfig> {
    let text = std::fs::read(site_path.join("wp-config.php")).ok()?;
    Some(parse(&String::from_utf8_lossy(&text)))
}

/// The database `wp-config.php` names; `None` without `DB_NAME`.
pub fn db(c: &WpConfig) -> Option<WpDb> {
    let get = |k: &str| c.defines.get(k).cloned();
    let database = get("DB_NAME")?;
    // WordPress's own default host is localhost.
    let host = get("DB_HOST").unwrap_or_default();
    let local = [
        "",
        "localhost",
        "127.0.0.1",
        "localhost:3306",
        "127.0.0.1:3306",
    ];
    if !local.contains(&host.to_ascii_lowercase().as_str()) {
        return Some(WpDb::Remote(host));
    }
    Some(WpDb::Local(DbNeed {
        database,
        user: get("DB_USER").unwrap_or_else(|| "root".into()),
        password: get("DB_PASSWORD").unwrap_or_default(),
        from_wp_config: true,
    }))
}

/// `WP_HOME` and `WP_SITEURL` set to another address than
/// `https://<site>.bas`, and a `COOKIE_DOMAIN`, in that order. A value built
/// in PHP (`'https://' . $_SERVER[...]`) follows the address by itself.
pub fn address_fixes(c: &WpConfig, site: &str) -> Vec<AddressFix> {
    let own = format!("https://{site}.bas");
    let fix = |k: &str, now: &String| AddressFix {
        key: k.into(),
        now: now.clone(),
    };
    let mut out = Vec::new();
    for key in ["WP_HOME", "WP_SITEURL"] {
        if let Some(v) = c.defines.get(key)
            && (v.starts_with("http://") || v.starts_with("https://"))
            && v.trim_end_matches('/') != own
        {
            out.push(fix(key, v));
        }
    }
    if let Some(v) = c.defines.get("COOKIE_DOMAIN") {
        let plain = !v.is_empty()
            && v.chars()
                .all(|ch| ch.is_alphanumeric() || ch == '.' || ch == '-');
        if plain && !v.eq_ignore_ascii_case("false") && v != &format!("{site}.bas") {
            out.push(fix("COOKIE_DOMAIN", v));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(pairs: &[(&str, &str)]) -> WpConfig {
        WpConfig {
            defines: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            table_prefix: None,
        }
    }

    #[test]
    fn defines_ignore_comments_and_accept_both_quotes() {
        let text = r#"<?php
// define('DB_NAME','old');
# define('DB_USER', 'old');
/* a block
   define('DB_HOST','x');
*/
define( 'DB_NAME', 'blog' );
define("DB_USER","wp");
define('DB_PASSWORD', 'p\'w');
define( 'WP_DEBUG', true );
define('AUTH_KEY', 'a // not a comment # either');
$table_prefix = 'wp_';
"#;
        let c = parse(text);
        assert_eq!(c.defines["DB_NAME"], "blog");
        assert_eq!(c.defines["DB_USER"], "wp");
        assert_eq!(c.defines["DB_PASSWORD"], "p'w");
        assert_eq!(c.defines["WP_DEBUG"], "true");
        assert_eq!(c.defines["AUTH_KEY"], "a // not a comment # either");
        assert!(!c.defines.contains_key("DB_HOST"));
        assert_eq!(c.table_prefix.as_deref(), Some("wp_"));
        let c = parse("<?php\n$table_prefix  =  \"abc_\" ;\n");
        assert_eq!(c.table_prefix.as_deref(), Some("abc_"));
    }

    #[test]
    fn defined_checks_and_other_functions_are_not_defines() {
        let c = parse(
            "<?php if ( ! defined( 'ABSPATH' ) ) { define( 'ABSPATH', __DIR__ . '/' ); }\nmy_define('DB_NAME', 'no');\n",
        );
        assert_eq!(c.defines["ABSPATH"], "__DIR__ . '/'");
        assert!(!c.defines.contains_key("DB_NAME"));
    }

    #[test]
    fn local_and_remote_db_hosts() {
        let need = DbNeed {
            database: "blog".into(),
            user: "wp".into(),
            password: "pw".into(),
            from_wp_config: true,
        };
        for host in ["localhost", "127.0.0.1", "localhost:3306", "127.0.0.1:3306"] {
            let c = cfg(&[
                ("DB_NAME", "blog"),
                ("DB_USER", "wp"),
                ("DB_PASSWORD", "pw"),
                ("DB_HOST", host),
            ]);
            assert_eq!(db(&c), Some(WpDb::Local(need.clone())), "{host}");
        }
        let c = cfg(&[
            ("DB_NAME", "blog"),
            ("DB_USER", "wp"),
            ("DB_PASSWORD", "pw"),
        ]);
        assert_eq!(db(&c), Some(WpDb::Local(need.clone())), "no DB_HOST");
        for host in ["db.example.com", "127.0.0.1:3307"] {
            let c = cfg(&[("DB_NAME", "blog"), ("DB_HOST", host)]);
            assert_eq!(db(&c), Some(WpDb::Remote(host.into())));
        }
        assert_eq!(db(&cfg(&[("DB_HOST", "localhost")])), None);
    }

    #[test]
    fn address_fixes_only_for_other_values() {
        let c = cfg(&[
            ("WP_HOME", "https://www.myblog.nl"),
            ("WP_SITEURL", "https://blog.bas"),
            ("COOKIE_DOMAIN", "myblog.nl"),
        ]);
        assert_eq!(
            address_fixes(&c, "blog"),
            vec![
                AddressFix {
                    key: "WP_HOME".into(),
                    now: "https://www.myblog.nl".into()
                },
                AddressFix {
                    key: "COOKIE_DOMAIN".into(),
                    now: "myblog.nl".into()
                },
            ]
        );
        let c = cfg(&[
            ("COOKIE_DOMAIN", "false"),
            ("WP_SITEURL", "http://blog.bas"),
        ]);
        assert_eq!(
            address_fixes(&c, "blog"),
            vec![AddressFix {
                key: "WP_SITEURL".into(),
                now: "http://blog.bas".into()
            }]
        );
        assert!(address_fixes(&cfg(&[]), "blog").is_empty());
    }

    #[test]
    fn an_address_built_in_php_is_left_alone() {
        let c = parse("<?php define('WP_HOME', 'https://' . $_SERVER['HTTP_HOST']);");
        assert!(address_fixes(&c, "blog").is_empty());
    }

    #[test]
    fn read_is_none_without_the_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), None);
        std::fs::write(
            dir.path().join("wp-config.php"),
            "<?php define('DB_NAME','b');",
        )
        .unwrap();
        assert_eq!(read(dir.path()).unwrap().defines["DB_NAME"], "b");
    }
}
