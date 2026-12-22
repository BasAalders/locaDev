//! Bring in a database (M6 design, "Bring in a database"): what a WordPress
//! `.sql` export holds (table prefix, address), whether it fits the site,
//! and the WP-CLI commands of each step. The app runs them.

use crate::devscript::Program;
use crate::newsite::Cmd;
use crate::wpconfig::{self, WpConfig, WpDb};
use serde::{Deserialize, Serialize};
use std::io::BufRead;
use std::path::Path;

/// What a `.sql` export says about the WordPress site in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SqlScan {
    /// The table prefix of its options table (`wp_`).
    pub prefix: Option<String>,
    pub home: Option<String>,
    pub siteurl: Option<String>,
}

/// The table name after `CREATE TABLE [IF NOT EXISTS]` or `INSERT INTO`: in
/// backticks, in double quotes, or bare.
fn table_after<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix(keyword)?;
    let rest = rest.trim_start();
    let rest = rest
        .strip_prefix("IF NOT EXISTS")
        .unwrap_or(rest)
        .trim_start();
    for quote in ['`', '"'] {
        if let Some(name) = rest.strip_prefix(quote) {
            return name.split(quote).next();
        }
    }
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$')))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// The SQL string after `'<name>'` and a comma in `text`, unescaped.
fn option_value(text: &str, name: &str) -> Option<String> {
    let key = format!("'{name}'");
    let mut from = 0;
    while let Some(i) = text[from..].find(&key) {
        let after = &text[from + i + key.len()..];
        from += i + key.len();
        let Some(rest) = after.trim_start().strip_prefix(',') else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('\'') else {
            continue;
        };
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('0') => out.push('\0'),
                    Some(o) => out.push(o),
                    None => return None,
                },
                '\'' => {
                    // `''` is a quote inside the string.
                    if chars.as_str().starts_with('\'') {
                        chars.next();
                        out.push('\'');
                    } else {
                        return Some(out);
                    }
                }
                c => out.push(c),
            }
        }
        return None;
    }
    None
}

/// Reads a dump line by line until it knows the options table's prefix and
/// both addresses. The prefix is the table the `siteurl` row goes into; a
/// file with only a `CREATE TABLE` of an options table gets that one's.
pub fn scan_sql(mut r: impl BufRead) -> std::io::Result<SqlScan> {
    let mut out = SqlScan::default();
    let mut created: Option<String> = None;
    let mut inserted: Option<String> = None;
    let mut table: Option<String> = None;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        if let Some(t) = table_after(&line, "CREATE TABLE") {
            if created.is_none()
                && let Some(p) = t.strip_suffix("options")
            {
                created = Some(p.to_string());
            }
            table = None;
        }
        if let Some(t) = table_after(&line, "INSERT INTO") {
            table = Some(t.to_string());
        }
        if let Some(p) = table.as_deref().and_then(|t| t.strip_suffix("options")) {
            for (name, slot) in [("siteurl", &mut out.siteurl), ("home", &mut out.home)] {
                if slot.is_none()
                    && let Some(v) = option_value(&line, name)
                {
                    *slot = Some(v);
                    inserted.get_or_insert_with(|| p.to_string());
                }
            }
        }
        if inserted.is_some() && out.home.is_some() && out.siteurl.is_some() {
            break;
        }
    }
    out.prefix = inserted.or(created);
    Ok(out)
}

/// Whether the file fits the site: a local database, an options table, and
/// the table prefix `wp-config.php` names (WordPress's default `wp_`).
pub fn check(cfg: &WpConfig, scan: &SqlScan, _site: &str) -> Result<(), String> {
    match wpconfig::db(cfg) {
        Some(WpDb::Remote(host)) => {
            return Err(format!(
                "This site's database is on {host}, not on this PC. Bring in works only with a local database."
            ));
        }
        Some(WpDb::Local(_)) => {}
        None => return Err("wp-config.php does not name a database (DB_NAME).".into()),
    }
    let Some(prefix) = &scan.prefix else {
        return Err(
            "This file has no WordPress options table. Choose a WordPress database export.".into(),
        );
    };
    let ours = cfg.table_prefix.as_deref().unwrap_or("wp_");
    if prefix != ours {
        return Err(format!(
            "The file's tables start with \"{prefix}\", but wp-config.php says \"{ours}\". Change $table_prefix in wp-config.php to \"{prefix}\", or export the database again."
        ));
    }
    Ok(())
}

/// The old address goes to search-replace as a word of its own: it must be a
/// web address, so it can't be read as a flag.
pub fn check_old(old: &str) -> Result<(), String> {
    let rest = old
        .strip_prefix("https://")
        .or_else(|| old.strip_prefix("http://"));
    match rest {
        Some(r) if !r.is_empty() => Ok(()),
        _ => Err("The old address must start with http:// or https://.".into()),
    }
}

/// The old address as search-replace gets it: trimmed, no trailing `/`.
pub fn normalize_old(old: &str) -> String {
    old.trim().trim_end_matches('/').to_string()
}

/// `https://a` → `https:\/\/a`, as JSON (Gutenberg, Elementor) stores it.
fn json_escaped(url: &str) -> String {
    url.replace('/', "\\/")
}

pub struct ImportPlan {
    /// The address in the file.
    pub old: String,
    /// `https://<site>.bas`.
    pub new: String,
    /// Run the address fixes on `wp-config.php` (after a backup copy).
    pub fix_config: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImportStep {
    Backup,
    FixConfig,
    Load,
    ChangeAddress,
    Flush,
}

impl ImportStep {
    pub fn label(self) -> &'static str {
        match self {
            ImportStep::Backup => "Back up",
            ImportStep::FixConfig => "Fix wp-config.php",
            ImportStep::Load => "Load",
            ImportStep::ChangeAddress => "Change address",
            ImportStep::Flush => "Flush",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ImportStep::Backup => "backup",
            ImportStep::FixConfig => "fix-config",
            ImportStep::Load => "load",
            ImportStep::ChangeAddress => "change-address",
            ImportStep::Flush => "flush",
        }
    }
}

fn same_address(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

pub fn steps(p: &ImportPlan) -> Vec<ImportStep> {
    let mut out = vec![ImportStep::Backup];
    if p.fix_config {
        out.push(ImportStep::FixConfig);
    }
    out.push(ImportStep::Load);
    if !same_address(&p.old, &p.new) {
        out.push(ImportStep::ChangeAddress);
    }
    out.push(ImportStep::Flush);
    out
}

/// `https://a` ↔ `http://a`.
pub fn other_scheme(url: &str) -> Option<String> {
    if let Some(r) = url.strip_prefix("https://") {
        Some(format!("http://{r}"))
    } else {
        url.strip_prefix("http://").map(|r| format!("https://{r}"))
    }
}

fn wp(args: &[&str], folder: &Path) -> Cmd {
    Cmd {
        program: Program::Wp,
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: folder.to_path_buf(),
        env: Vec::new(),
        log_args: None,
    }
}

/// The address fixes for `wp-config.php` (Task 2's list), as WP-CLI commands.
pub fn fix_cmds(cfg: &WpConfig, site: &str, folder: &Path) -> Vec<Cmd> {
    let own = format!("https://{site}.bas");
    wpconfig::address_fixes(cfg, site)
        .iter()
        .map(|f| match f.key.as_str() {
            "COOKIE_DOMAIN" => wp(&["config", "delete", "COOKIE_DOMAIN"], folder),
            key => wp(&["config", "set", key, &own], folder),
        })
        .collect()
}

/// Each step's WP-CLI commands, run in the site's folder.
pub fn cmds(
    step: ImportStep,
    p: &ImportPlan,
    cfg: &WpConfig,
    site: &str,
    folder: &Path,
    file: &Path,
    backup: &Path,
) -> Vec<Cmd> {
    let path = |f: &Path| f.to_string_lossy().into_owned();
    match step {
        ImportStep::Backup => vec![wp(&["db", "export", &path(backup)], folder)],
        ImportStep::FixConfig => fix_cmds(cfg, site, folder),
        ImportStep::Load => vec![
            wp(&["db", "reset", "--yes"], folder),
            wp(&["db", "import", &path(file)], folder),
        ],
        ImportStep::ChangeAddress => {
            let sr = |old: &str, new: &str| {
                wp(
                    &[
                        "search-replace",
                        old,
                        new,
                        "--all-tables-with-prefix",
                        "--skip-columns=guid",
                    ],
                    folder,
                )
            };
            let old = normalize_old(&p.old);
            let new = normalize_old(&p.new);
            let mut olds = vec![old.clone()];
            if let Some(other) = other_scheme(&old).filter(|o| !same_address(o, &new)) {
                olds.push(other);
            }
            let mut out: Vec<Cmd> = olds.iter().map(|o| sr(o, &new)).collect();
            let new_esc = json_escaped(&new);
            out.extend(olds.iter().map(|o| sr(&json_escaped(o), &new_esc)));
            out
        }
        ImportStep::Flush => vec![
            wp(&["cache", "flush"], folder),
            wp(&["rewrite", "flush"], folder),
        ],
    }
}

/// `("<site>-<stamp>.sql", "<site>-wp-config-<stamp>.php")`; `stamp` is
/// `YYYYMMDD-HHMMSS` local time.
pub fn backup_names(site: &str, stamp: &str) -> (String, String) {
    (
        format!("{site}-{stamp}.sql"),
        format!("{site}-wp-config-{stamp}.php"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const DUMP: &str = "-- MariaDB dump\n\
DROP TABLE IF EXISTS `wpx_options`;\n\
CREATE TABLE `wpx_options` (\n  `option_id` bigint(20) unsigned NOT NULL AUTO_INCREMENT,\n  PRIMARY KEY (`option_id`)\n);\n\
INSERT INTO `wpx_options` VALUES (1,'siteurl','https://www.myblog.nl','yes'),(2,'home','https://www.myblog.nl','yes'),(3,'blogname','It\\'s mine','yes');\n";

    const MULTI: &str = "CREATE TABLE IF NOT EXISTS `wpx_options` (\n`option_id` int\n);\n\
INSERT INTO `wpx_options` (`option_id`, `option_name`, `option_value`, `autoload`) VALUES\n\
(1, 'siteurl', 'http://www.myblog.nl', 'yes'),\n\
(2, 'home', 'http://www.myblog.nl/', 'yes');\n";

    fn cfg(prefix: &str, host: &str) -> WpConfig {
        wpconfig::parse(&format!(
            "<?php define('DB_NAME','blog'); define('DB_HOST','{host}'); $table_prefix = '{prefix}';"
        ))
    }

    fn scan(prefix: Option<&str>) -> SqlScan {
        SqlScan {
            prefix: prefix.map(String::from),
            home: Some("https://www.myblog.nl".into()),
            siteurl: Some("https://www.myblog.nl".into()),
        }
    }

    #[test]
    fn scan_reads_prefix_and_addresses() {
        let s = scan_sql(DUMP.as_bytes()).unwrap();
        assert_eq!(s.prefix.as_deref(), Some("wpx_"));
        assert_eq!(s.siteurl.as_deref(), Some("https://www.myblog.nl"));
        assert_eq!(s.home.as_deref(), Some("https://www.myblog.nl"));
        let s = scan_sql(MULTI.as_bytes()).unwrap();
        assert_eq!(s.prefix.as_deref(), Some("wpx_"));
        assert_eq!(s.siteurl.as_deref(), Some("http://www.myblog.nl"));
        assert_eq!(s.home.as_deref(), Some("http://www.myblog.nl/"));
    }

    #[test]
    fn scan_stops_once_it_has_everything() {
        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("read past the options"))
            }
        }
        use std::io::Read;
        let r = std::io::BufReader::new(DUMP.as_bytes().chain(Broken));
        let s = scan_sql(r).unwrap();
        assert_eq!(s.prefix.as_deref(), Some("wpx_"));
        let r = std::io::BufReader::new(MULTI.as_bytes().chain(Broken));
        assert!(scan_sql(r).is_ok());
        let r = std::io::BufReader::new("CREATE TABLE `wp_options` (\n".as_bytes().chain(Broken));
        assert!(scan_sql(r).is_err(), "reads on while something is missing");
    }

    #[test]
    fn scan_without_options_has_no_prefix() {
        let s = scan_sql("CREATE TABLE `users` (id int);\n".as_bytes()).unwrap();
        assert_eq!(s, SqlScan::default());
    }

    #[test]
    fn scan_refuses_other_prefix_before_any_step() {
        assert_eq!(
            check(&cfg("wp_", "localhost"), &scan(Some("wpx_")), "blog"),
            Err("The file's tables start with \"wpx_\", but wp-config.php says \"wp_\". Change $table_prefix in wp-config.php to \"wpx_\", or export the database again.".into())
        );
        assert_eq!(
            check(&cfg("wpx_", "localhost"), &scan(Some("wpx_")), "blog"),
            Ok(())
        );
        // No $table_prefix: WordPress's own wp_.
        let plain = wpconfig::parse("<?php define('DB_NAME','blog');");
        assert!(check(&plain, &scan(Some("wp_")), "blog").is_ok());
    }

    #[test]
    fn check_refuses_no_options_table() {
        assert_eq!(
            check(&cfg("wp_", "localhost"), &scan(None), "blog"),
            Err(
                "This file has no WordPress options table. Choose a WordPress database export."
                    .into()
            )
        );
    }

    #[test]
    fn check_refuses_a_remote_database() {
        assert_eq!(
            check(&cfg("wp_", "db.example.com"), &scan(Some("wp_")), "blog"),
            Err("This site's database is on db.example.com, not on this PC. Bring in works only with a local database.".into())
        );
    }

    fn plan(fix: bool) -> ImportPlan {
        ImportPlan {
            old: "https://www.myblog.nl".into(),
            new: "https://blog.bas".into(),
            fix_config: fix,
        }
    }

    fn args(step: ImportStep, c: &WpConfig) -> Vec<Vec<String>> {
        let folder = PathBuf::from("C:/Sites/blog");
        cmds(
            step,
            &plan(true),
            c,
            "blog",
            &folder,
            Path::new("C:/Downloads/export.sql"),
            Path::new("C:/data/backups/blog-20261221-101500.sql"),
        )
        .into_iter()
        .map(|c| {
            assert_eq!(c.cwd, folder);
            assert_eq!(c.program, Program::Wp);
            c.args
        })
        .collect()
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn import_commands() {
        let c = wpconfig::parse(
            "<?php define('DB_NAME','blog'); define('WP_HOME','https://www.myblog.nl'); define('WP_SITEURL','https://blog.bas'); define('COOKIE_DOMAIN','www.myblog.nl');",
        );
        assert_eq!(
            args(ImportStep::Backup, &c),
            [s(&[
                "db",
                "export",
                "C:/data/backups/blog-20261221-101500.sql"
            ])]
        );
        assert_eq!(
            args(ImportStep::FixConfig, &c),
            [
                s(&["config", "set", "WP_HOME", "https://blog.bas"]),
                s(&["config", "delete", "COOKIE_DOMAIN"])
            ]
        );
        assert_eq!(
            args(ImportStep::Load, &c),
            [
                s(&["db", "reset", "--yes"]),
                s(&["db", "import", "C:/Downloads/export.sql"])
            ]
        );
        let new = "https://blog.bas";
        let esc = "https:\\/\\/blog.bas";
        assert_eq!(
            args(ImportStep::ChangeAddress, &c),
            [
                sr("https://www.myblog.nl", new),
                sr("http://www.myblog.nl", new),
                sr("https:\\/\\/www.myblog.nl", esc),
                sr("http:\\/\\/www.myblog.nl", esc),
            ]
        );
        assert_eq!(
            args(ImportStep::Flush, &c),
            [s(&["cache", "flush"]), s(&["rewrite", "flush"])]
        );
    }

    fn change_address(old: &str) -> Vec<Vec<String>> {
        let p = ImportPlan {
            old: old.into(),
            ..plan(false)
        };
        cmds(
            ImportStep::ChangeAddress,
            &p,
            &cfg("wp_", "localhost"),
            "blog",
            Path::new("C:/Sites/blog"),
            Path::new("C:/x.sql"),
            Path::new("C:/b.sql"),
        )
        .into_iter()
        .map(|c| c.args)
        .collect()
    }

    fn sr(old: &str, new: &str) -> Vec<String> {
        s(&[
            "search-replace",
            old,
            new,
            "--all-tables-with-prefix",
            "--skip-columns=guid",
        ])
    }

    #[test]
    fn trailing_slash_in_old_address_is_dropped() {
        let got = change_address(" https://a.nl/ ");
        assert_eq!(got[0], sr("https://a.nl", "https://blog.bas"));
        assert_eq!(got[1], sr("http://a.nl", "https://blog.bas"));
        assert_eq!(normalize_old(" https://a.nl// "), "https://a.nl");
    }

    #[test]
    fn change_address_also_replaces_json_escaped_forms() {
        assert_eq!(
            change_address("https://a.nl"),
            [
                sr("https://a.nl", "https://blog.bas"),
                sr("http://a.nl", "https://blog.bas"),
                sr("https:\\/\\/a.nl", "https:\\/\\/blog.bas"),
                sr("http:\\/\\/a.nl", "https:\\/\\/blog.bas"),
            ]
        );
        // The other scheme of the site's own address is skipped, escaped too.
        assert_eq!(
            change_address("http://blog.bas"),
            [
                sr("http://blog.bas", "https://blog.bas"),
                sr("http:\\/\\/blog.bas", "https:\\/\\/blog.bas"),
            ]
        );
    }

    #[test]
    fn other_scheme_swaps_http_and_https() {
        assert_eq!(other_scheme("https://a").as_deref(), Some("http://a"));
        assert_eq!(other_scheme("http://a").as_deref(), Some("https://a"));
        assert_eq!(other_scheme("ftp://a"), None);
    }

    #[test]
    fn old_equal_to_new_skips_change_address() {
        use ImportStep::*;
        assert_eq!(steps(&plan(false)), [Backup, Load, ChangeAddress, Flush]);
        assert_eq!(
            steps(&plan(true)),
            [Backup, FixConfig, Load, ChangeAddress, Flush]
        );
        let same = ImportPlan {
            old: "https://blog.bas".into(),
            ..plan(false)
        };
        assert_eq!(steps(&same), [Backup, Load, Flush]);
        // A trailing slash is the same address.
        let slash = ImportPlan {
            old: "https://blog.bas/".into(),
            ..plan(false)
        };
        assert_eq!(steps(&slash), [Backup, Load, Flush]);
    }

    #[test]
    fn steps_have_labels_and_kebab_ids() {
        assert_eq!(ImportStep::FixConfig.label(), "Fix wp-config.php");
        assert_eq!(ImportStep::ChangeAddress.id(), "change-address");
        assert_eq!(
            serde_json::to_value(ImportStep::ChangeAddress).unwrap(),
            "change-address"
        );
        assert_eq!(
            backup_names("blog", "20261221-101500"),
            (
                "blog-20261221-101500.sql".to_string(),
                "blog-wp-config-20261221-101500.php".to_string()
            )
        );
    }

    #[test]
    fn old_address_must_be_a_web_address() {
        assert_eq!(check_old("https://www.myblog.nl"), Ok(()));
        assert_eq!(check_old("http://x"), Ok(()));
        for bad in ["--all-tables", "www.myblog.nl", "https://", ""] {
            assert_eq!(
                check_old(bad),
                Err("The old address must start with http:// or https://.".into()),
                "{bad}"
            );
        }
    }

    #[test]
    fn scan_reads_table_names_in_double_quotes_or_none() {
        for q in ["\"", ""] {
            let sql = format!(
                "CREATE TABLE {q}wpx_options{q} (option_id int);\nINSERT INTO {q}wpx_options{q} VALUES (1,'siteurl','https://a.nl','yes'),(2,'home','https://a.nl','yes');\n"
            );
            let s = scan_sql(sql.as_bytes()).unwrap();
            assert_eq!(s.prefix.as_deref(), Some("wpx_"), "{sql}");
            assert_eq!(s.siteurl.as_deref(), Some("https://a.nl"));
        }
        let s = scan_sql("CREATE TABLE IF NOT EXISTS wp_options(id int);\n".as_bytes()).unwrap();
        assert_eq!(s.prefix.as_deref(), Some("wp_"));
    }
}
