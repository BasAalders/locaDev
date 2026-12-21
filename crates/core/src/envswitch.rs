//! The `.env` switch (design §6.12): points an existing project's `.env` at
//! locaDev's own services, and puts back only what it changed.
//!
//! The kept values live in the data folder (`env-backups\<site>.json`), never
//! in the project. The switch is on while that file exists for the site's
//! folder.

use crate::config::Site;
use crate::env::parse_env;
use crate::paths::DataDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One key the switch changes (or changed): `from` is the value before
/// (`None`: the key was missing), `to` the value locaDev writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub key: String,
    pub from: Option<String>,
    pub to: String,
}

/// What Restore needs for one key: the original line as it was written
/// (without its line ending; `None`: locaDev added the key) and the value
/// locaDev wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub key: String,
    pub line: Option<String>,
    pub value: String,
}

/// The kept file in `env-backups\<site>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    /// The `.env` this belongs to; a kept file for another folder is stale.
    pub env_path: PathBuf,
    pub changes: Vec<Kept>,
    /// The whole file before the switch.
    pub original: String,
    /// The whole file as locaDev wrote it.
    pub written: String,
}

/// The switch as the site's details page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SwitchView {
    pub env_found: bool,
    pub on: bool,
    /// Off: what switching on would change. On: what it changed.
    pub changes: Vec<Change>,
    /// `bootstrap/cache/config.php` exists: Laravel ignores `.env` until
    /// `php artisan config:clear`.
    pub config_cached: bool,
}

/// Has a value that is not empty and not `null`.
fn has_value(v: Option<&String>) -> bool {
    v.is_some_and(|v| !v.trim().is_empty() && !v.trim().eq_ignore_ascii_case("null"))
}

/// The changes switching on makes to `text` for the site `name`: only keys
/// whose value differs (rules in design §6.12).
pub fn plan(text: &str, name: &str) -> Vec<Change> {
    let env = parse_env(text);
    let is = |k: &str, want: &[&str]| {
        env.get(k)
            .is_some_and(|v| want.iter().any(|w| v.trim().eq_ignore_ascii_case(w)))
    };
    let mut wanted: Vec<(&str, String)> = vec![("APP_URL", format!("https://{name}.bas"))];
    if is("DB_CONNECTION", &["mysql", "mariadb"]) {
        wanted.push(("DB_HOST", "127.0.0.1".into()));
        wanted.push(("DB_PORT", "3306".into()));
        if has_value(env.get("DB_SOCKET")) {
            wanted.push(("DB_SOCKET", String::new()));
        }
    }
    if is("SCOUT_DRIVER", &["meilisearch"]) {
        wanted.push(("MEILISEARCH_HOST", "http://127.0.0.1:7700".into()));
    }
    if is("MAIL_MAILER", &["smtp"]) {
        wanted.push(("MAIL_HOST", "127.0.0.1".into()));
        wanted.push(("MAIL_PORT", "1025".into()));
        for k in [
            "MAIL_USERNAME",
            "MAIL_PASSWORD",
            "MAIL_ENCRYPTION",
            "MAIL_SCHEME",
        ] {
            if has_value(env.get(k)) {
                wanted.push((k, "null".into()));
            }
        }
    }
    // Sail's `REDIS_HOST=redis`; a missing key is already Laravel's 127.0.0.1.
    if has_value(env.get("REDIS_HOST")) {
        wanted.push(("REDIS_HOST", "127.0.0.1".into()));
    }
    wanted
        .into_iter()
        .filter(|(k, v)| env.get(*k) != Some(v))
        .map(|(k, v)| Change {
            key: k.to_string(),
            from: env.get(k).cloned(),
            to: v,
        })
        .collect()
}

/// A line split from its ending (`"\r\n"`, `"\n"` or none).
fn split_end(seg: &str) -> (&str, &str) {
    if let Some(c) = seg.strip_suffix("\r\n") {
        (c, "\r\n")
    } else if let Some(c) = seg.strip_suffix('\n') {
        (c, "\n")
    } else {
        (seg, "")
    }
}

/// The key a real line sets (`KEY=…` or `export KEY=…`; not a comment).
fn key_of(line: &str) -> Option<&str> {
    let l = line.strip_prefix('\u{feff}').unwrap_or(line).trim_start();
    if l.starts_with('#') {
        return None;
    }
    let l = l.strip_prefix("export ").unwrap_or(l);
    let (k, _) = l.split_once('=')?;
    let k = k.trim();
    (!k.is_empty() && !k.contains(char::is_whitespace)).then_some(k)
}

/// The value a line sets for `key`, as Laravel reads it.
fn value_of(line: &str, key: &str) -> Option<String> {
    parse_env(line).remove(key)
}

/// Index of the line that counts for `key`: the last real one, as Laravel
/// reads the file (a later line overrides an earlier one).
fn line_for(segs: &[String], key: &str) -> Option<usize> {
    segs.iter()
        .rposition(|s| key_of(split_end(s).0) == Some(key))
}

fn segments(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_string).collect()
}

fn eol_of(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Replaces line `i`'s text, keeping its ending (and a BOM on the first line).
fn replace_line(segs: &mut [String], i: usize, new: &str) {
    let (old, end) = split_end(&segs[i]);
    let bom = if old.starts_with('\u{feff}') && !new.starts_with('\u{feff}') {
        "\u{feff}"
    } else {
        ""
    };
    segs[i] = format!("{bom}{new}{end}");
}

/// Writes `changes` into `text`: each key's line that counts becomes
/// `KEY=value`; a missing key is added at the end. Line endings are kept.
pub fn apply(text: &str, changes: &[Change]) -> (String, Vec<Kept>) {
    let eol = eol_of(text);
    let mut segs = segments(text);
    let mut kept = Vec::new();
    for c in changes {
        let new = format!("{}={}", c.key, c.to);
        let line = match line_for(&segs, &c.key) {
            Some(i) => {
                let original = split_end(&segs[i]).0.to_string();
                replace_line(&mut segs, i, &new);
                Some(original)
            }
            None => {
                if let Some(last) = segs.last_mut()
                    && split_end(last).1.is_empty()
                {
                    last.push_str(eol);
                }
                segs.push(format!("{new}{eol}"));
                None
            }
        };
        kept.push(Kept {
            key: c.key.clone(),
            line,
            value: c.to.clone(),
        });
    }
    (segs.concat(), kept)
}

/// Puts back what the switch changed. `text` exactly as locaDev wrote it:
/// the original file. Otherwise per key: a line that still has the value
/// locaDev wrote gets its original back (or goes, if locaDev added it); a
/// key the owner changed or removed is left, and named in the result.
pub fn restore(text: &str, b: &Backup) -> (String, Vec<String>) {
    if text == b.written {
        return (b.original.clone(), Vec::new());
    }
    let mut segs = segments(text);
    let mut left = Vec::new();
    for k in b.changes.iter().rev() {
        let still = line_for(&segs, &k.key)
            .filter(|i| value_of(split_end(&segs[*i]).0, &k.key).as_deref() == Some(&k.value));
        match (still, &k.line) {
            (Some(i), Some(orig)) => replace_line(&mut segs, i, orig),
            (Some(i), None) => {
                segs.remove(i);
            }
            (None, _) => left.push(k.key.clone()),
        }
    }
    left.reverse();
    let mut out = segs.concat();
    // locaDev gave the last line an ending to append after it; it goes again
    // once nothing follows that line any more.
    if !b.original.is_empty() && !b.original.ends_with('\n') {
        let last = b.original.rsplit('\n').next().unwrap_or("");
        for end in ["\r\n", "\n"] {
            if out.ends_with(&format!("{last}{end}")) {
                out.truncate(out.len() - end.len());
                break;
            }
        }
    }
    (out, left)
}

/// `env-backups\<site>.json`.
pub fn backup_file(dirs: &DataDirs, name: &str) -> PathBuf {
    dirs.env_backups().join(format!("{name}.json"))
}

fn env_file(site: &Site) -> PathBuf {
    site.path.join(".env")
}

/// The site's kept file, if it belongs to the site's current folder.
fn load(dirs: &DataDirs, site: &Site) -> Option<Backup> {
    let text = std::fs::read_to_string(backup_file(dirs, &site.name)).ok()?;
    let b: Backup = serde_json::from_str(&text).ok()?;
    (b.env_path == env_file(site)).then_some(b)
}

/// The project's `.env` as text. Not UTF-8: refused, so no byte is lost.
fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "the .env file is not UTF-8 text, so locaDev leaves it alone".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("the .env file could not be read: {e}")),
    }
}

/// Where the temp copy of a project's `.env` is written: `storage/logs`,
/// which Laravel's own `.gitignore` ignores, so a copy left by a crash can't
/// end up in git; else next to the `.env`.
fn temp_dir_for(project: &Path) -> PathBuf {
    let logs = project.join("storage").join("logs");
    if logs.is_dir() {
        logs
    } else {
        project.to_path_buf()
    }
}

/// Writes a temp file in `tmp_dir` (same folder tree, so the same drive),
/// then renames it over `path`, so a crash never leaves half a file.
fn write_replacing(path: &Path, tmp_dir: &Path, text: &str) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = tmp_dir.join(format!("{name}.locadev-tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A `.env` that is a link is left alone: replacing it would cut the link.
fn refuse_link(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {
            Err("the .env file is a link to another file, so locaDev leaves it alone".into())
        }
        _ => Ok(()),
    }
}

/// Can `switch_off` put the `.env` back? Remove asks first, so a site is
/// never forgotten with its `.env` still pointed at locaDev.
pub fn check_restore(dirs: &DataDirs, site: &Site) -> Result<(), String> {
    if load(dirs, site).is_none() {
        return Ok(());
    }
    read_text(&env_file(site)).map(|_| ())
}

/// A kept file for another folder under this site's name (the site was
/// removed and its `.env` could not be put back) is moved aside, never
/// overwritten: it may hold the only copy of that folder's old values.
fn move_aside_stale(dirs: &DataDirs, name: &str) -> Result<(), String> {
    let file = backup_file(dirs, name);
    if !file.exists() {
        return Ok(());
    }
    let mut n = 1;
    let aside = loop {
        let a = dirs.env_backups().join(format!("{name}.old-{n}.json"));
        if !a.exists() {
            break a;
        }
        n += 1;
    };
    std::fs::rename(&file, &aside)
        .map_err(|e| format!("old kept values for another folder could not be moved aside: {e}"))
}

pub fn is_on(dirs: &DataDirs, site: &Site) -> bool {
    load(dirs, site).is_some()
}

/// What the details page shows. Reads only.
pub fn status(dirs: &DataDirs, site: &Site) -> SwitchView {
    let config_cached = site.path.join("bootstrap/cache/config.php").is_file();
    if let Some(b) = load(dirs, site) {
        let changes = b
            .changes
            .iter()
            .map(|k| Change {
                key: k.key.clone(),
                from: k.line.as_deref().and_then(|l| value_of(l, &k.key)),
                to: k.value.clone(),
            })
            .collect();
        return SwitchView {
            env_found: env_file(site).is_file(),
            on: true,
            changes,
            config_cached,
        };
    }
    let text = read_text(&env_file(site)).ok().flatten();
    SwitchView {
        env_found: text.is_some(),
        on: false,
        changes: text.map(|t| plan(&t, &site.name)).unwrap_or_default(),
        config_cached,
    }
}

/// Switch on: keeps the values first, then writes the `.env`.
pub fn switch_on(dirs: &DataDirs, site: &Site) -> Result<(), String> {
    if is_on(dirs, site) {
        return Ok(());
    }
    let path = env_file(site);
    refuse_link(&path)?;
    let original = read_text(&path)?.ok_or("this project has no .env file")?;
    let changes = plan(&original, &site.name);
    if changes.is_empty() {
        return Err(
            "nothing in this .env needs changing: it already uses locaDev's services".into(),
        );
    }
    move_aside_stale(dirs, &site.name)?;
    let (written, kept) = apply(&original, &changes);
    let backup = Backup {
        env_path: path.clone(),
        changes: kept,
        original,
        written: written.clone(),
    };
    let file = backup_file(dirs, &site.name);
    std::fs::create_dir_all(dirs.env_backups())
        .and_then(|_| {
            write_replacing(
                &file,
                &dirs.env_backups(),
                &serde_json::to_string_pretty(&backup).expect("a backup serializes"),
            )
        })
        .map_err(|e| format!("the old values could not be kept: {e}"))?;
    if let Err(e) = write_replacing(&path, &temp_dir_for(&site.path), &written) {
        let _ = std::fs::remove_file(&file);
        return Err(format!("the .env file could not be written: {e}"));
    }
    Ok(())
}

/// Switch off: puts back what was changed and forgets the kept values.
/// Returns the keys left as they are because the owner changed them.
pub fn switch_off(dirs: &DataDirs, site: &Site) -> Result<Vec<String>, String> {
    let Some(b) = load(dirs, site) else {
        return Ok(Vec::new());
    };
    let path = env_file(site);
    let (text, left) = match read_text(&path)? {
        Some(now) => restore(&now, &b),
        None => (b.original.clone(), Vec::new()),
    };
    write_replacing(&path, &temp_dir_for(&site.path), &text)
        .map_err(|e| format!("the .env file could not be written: {e}"))?;
    let _ = std::fs::remove_file(backup_file(dirs, &site.name));
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAIL: &str = "APP_NAME=Shop\nAPP_URL=http://localhost\n\nDB_CONNECTION=mysql\nDB_HOST=mysql\nDB_PORT=3306\nDB_DATABASE=shop\nDB_USERNAME=sail\nDB_PASSWORD=password\n\nSCOUT_DRIVER=meilisearch\nMEILISEARCH_HOST=http://meilisearch:7700\nMEILISEARCH_KEY=masterKey\n\nMAIL_MAILER=smtp\nMAIL_HOST=mailpit\nMAIL_PORT=1025\nMAIL_USERNAME=null\nMAIL_PASSWORD=null\n\nREDIS_HOST=redis\n";

    fn keys(c: &[Change]) -> Vec<&str> {
        c.iter().map(|c| c.key.as_str()).collect()
    }

    fn backup(original: &str, name: &str) -> Backup {
        let (written, changes) = apply(original, &plan(original, name));
        Backup {
            env_path: PathBuf::from("/p/.env"),
            changes,
            original: original.into(),
            written,
        }
    }

    #[test]
    fn plan_for_a_sail_project_changes_only_the_service_hosts() {
        let c = plan(SAIL, "shop");
        assert_eq!(
            keys(&c),
            [
                "APP_URL",
                "DB_HOST",
                "MEILISEARCH_HOST",
                "MAIL_HOST",
                "REDIS_HOST"
            ]
        );
        assert_eq!(c[4].from.as_deref(), Some("redis"));
        assert_eq!(c[4].to, "127.0.0.1");
        assert_eq!(
            c[1],
            Change {
                key: "DB_HOST".into(),
                from: Some("mysql".into()),
                to: "127.0.0.1".into()
            }
        );
        assert_eq!(c[0].to, "https://shop.bas");
    }

    #[test]
    fn plan_leaves_a_local_or_missing_redis_host_alone() {
        for text in ["REDIS_HOST=127.0.0.1\n", "REDIS_HOST=\n", "X=1\n"] {
            let c = plan(&format!("APP_URL=https://shop.bas\n{text}"), "shop");
            assert!(c.is_empty(), "{text}: {c:?}");
        }
    }

    #[test]
    fn plan_leaves_sqlite_log_mail_and_scout_off_alone() {
        let c = plan(
            "APP_URL=https://shop.bas\nDB_CONNECTION=sqlite\nMAIL_MAILER=log\nMAIL_HOST=x\n",
            "shop",
        );
        assert!(c.is_empty());
    }

    #[test]
    fn plan_adds_missing_db_keys_and_clears_socket_and_mail_login() {
        let c = plan(
            "DB_CONNECTION=mariadb\nDB_SOCKET=/run/mysqld.sock\nMAIL_MAILER=SMTP\nMAIL_USERNAME=me\nMAIL_PASSWORD=\nMAIL_SCHEME=smtps\nMAIL_ENCRYPTION=null\n",
            "blog",
        );
        assert_eq!(
            keys(&c),
            [
                "APP_URL",
                "DB_HOST",
                "DB_PORT",
                "DB_SOCKET",
                "MAIL_HOST",
                "MAIL_PORT",
                "MAIL_USERNAME",
                "MAIL_SCHEME"
            ]
        );
        assert_eq!(c[1].from, None);
        assert_eq!(c[3].to, "");
        assert_eq!(c[6].to, "null");
    }

    #[test]
    fn apply_replaces_the_line_that_counts_and_appends_missing_keys() {
        let text = "# DB_HOST=old\r\nDB_HOST=a\r\nexport DB_HOST=b # note\r\nX=1";
        let changes = vec![
            Change {
                key: "DB_HOST".into(),
                from: Some("b".into()),
                to: "127.0.0.1".into(),
            },
            Change {
                key: "APP_URL".into(),
                from: None,
                to: "https://x.bas".into(),
            },
        ];
        let (out, kept) = apply(text, &changes);
        assert_eq!(
            out,
            "# DB_HOST=old\r\nDB_HOST=a\r\nDB_HOST=127.0.0.1\r\nX=1\r\nAPP_URL=https://x.bas\r\n"
        );
        assert_eq!(kept[0].line.as_deref(), Some("export DB_HOST=b # note"));
        assert_eq!(kept[1].line, None);
        assert_eq!(parse_env(&out)["DB_HOST"], "127.0.0.1");
    }

    #[test]
    fn apply_keeps_a_bom_on_the_first_line() {
        let (out, kept) = apply(
            "\u{feff}APP_URL=http://localhost\n",
            &plan("\u{feff}APP_URL=http://localhost\n", "s"),
        );
        assert_eq!(out, "\u{feff}APP_URL=https://s.bas\n");
        assert_eq!(
            kept[0].line.as_deref(),
            Some("\u{feff}APP_URL=http://localhost")
        );
    }

    #[test]
    fn restore_of_an_untouched_file_is_exact() {
        for original in [SAIL.to_string(), SAIL.replace('\n', "\r\n"), "X=1".into()] {
            let b = backup(&original, "shop");
            assert_ne!(b.written, original);
            assert_eq!(restore(&b.written, &b), (original.clone(), vec![]));
        }
    }

    #[test]
    fn restore_keeps_the_owners_other_edits() {
        let b = backup(SAIL, "shop");
        let edited = b
            .written
            .replace("APP_NAME=Shop\n", "APP_NAME=Shop\nSTRIPE_KEY=sk\n");
        let (out, left) = restore(&edited, &b);
        assert!(left.is_empty());
        assert_eq!(
            out,
            SAIL.replace("APP_NAME=Shop\n", "APP_NAME=Shop\nSTRIPE_KEY=sk\n")
        );
    }

    #[test]
    fn restore_leaves_a_key_the_owner_changed_and_says_so() {
        let b = backup(SAIL, "shop");
        let edited = b
            .written
            .replace("DB_HOST=127.0.0.1", "DB_HOST=db.example")
            .replace("MAIL_HOST=127.0.0.1\n", "");
        let (out, left) = restore(&edited, &b);
        assert_eq!(left, ["DB_HOST", "MAIL_HOST"]);
        let e = parse_env(&out);
        assert_eq!(e["DB_HOST"], "db.example");
        assert_eq!(e["APP_URL"], "http://localhost");
        assert_eq!(e["MEILISEARCH_HOST"], "http://meilisearch:7700");
        assert!(!e.contains_key("MAIL_HOST"));
    }

    #[test]
    fn restore_removes_keys_locadev_added() {
        let original = "DB_CONNECTION=mysql\nAPP_NAME=x\n";
        let b = backup(original, "shop");
        let edited = b.written.replace("APP_NAME=x\n", "APP_NAME=y\n");
        let (out, left) = restore(&edited, &b);
        assert!(left.is_empty());
        assert_eq!(out, "DB_CONNECTION=mysql\nAPP_NAME=y\n");
    }

    fn site(dir: &Path) -> Site {
        Site {
            name: "shop".into(),
            path: dir.join("shop"),
            php: "8.4".into(),
            token: "t".into(),
            kind: None,
            mariadb: false,
            port: None,
            scheduler: false,
            dumps: false,
        }
    }

    fn files() -> (tempfile::TempDir, DataDirs, Site) {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path().join("data"));
        let s = site(tmp.path());
        std::fs::create_dir_all(&s.path).unwrap();
        (tmp, dirs, s)
    }

    #[test]
    fn switch_round_trip_is_byte_exact_and_forgets_the_backup() {
        let (_t, dirs, s) = files();
        let original = SAIL.replace('\n', "\r\n");
        std::fs::write(s.path.join(".env"), &original).unwrap();
        let v = status(&dirs, &s);
        assert!(v.env_found && !v.on && v.changes.len() == 5);

        switch_on(&dirs, &s).unwrap();
        let now = std::fs::read_to_string(s.path.join(".env")).unwrap();
        assert!(now.contains("DB_HOST=127.0.0.1\r\n"));
        assert!(now.contains("MEILISEARCH_KEY=masterKey\r\n"));
        let v = status(&dirs, &s);
        assert!(v.on);
        assert_eq!(v.changes, plan(&original, "shop"));
        assert!(!s.path.join(".env.locadev-tmp").exists());

        assert_eq!(switch_off(&dirs, &s).unwrap(), Vec::<String>::new());
        assert_eq!(
            std::fs::read_to_string(s.path.join(".env")).unwrap(),
            original
        );
        assert!(!backup_file(&dirs, "shop").exists());
        assert!(!status(&dirs, &s).on);
    }

    #[test]
    fn no_env_cannot_switch_on() {
        let (_t, dirs, s) = files();
        let v = status(&dirs, &s);
        assert!(!v.env_found && v.changes.is_empty());
        assert_eq!(
            switch_on(&dirs, &s).unwrap_err(),
            "this project has no .env file"
        );
        assert!(!backup_file(&dirs, "shop").exists());
    }

    #[test]
    fn a_non_utf8_env_is_refused_and_untouched() {
        let (_t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), b"APP_URL=\xff\n").unwrap();
        assert!(switch_on(&dirs, &s).unwrap_err().contains("not UTF-8"));
        assert_eq!(
            std::fs::read(s.path.join(".env")).unwrap(),
            b"APP_URL=\xff\n"
        );
        assert!(!backup_file(&dirs, "shop").exists());
    }

    #[test]
    fn a_failed_env_write_leaves_no_backup() {
        let (_t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), "X=1\n").unwrap();
        // A folder where the temp file goes makes the write fail.
        std::fs::create_dir(s.path.join(".env.locadev-tmp")).unwrap();
        assert!(
            switch_on(&dirs, &s)
                .unwrap_err()
                .contains("could not be written")
        );
        assert!(!backup_file(&dirs, "shop").exists());
        assert_eq!(
            std::fs::read_to_string(s.path.join(".env")).unwrap(),
            "X=1\n"
        );
    }

    #[test]
    fn a_deleted_env_comes_back_as_it_was() {
        let (_t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), "X=1\n").unwrap();
        switch_on(&dirs, &s).unwrap();
        std::fs::remove_file(s.path.join(".env")).unwrap();
        assert!(status(&dirs, &s).on);
        switch_off(&dirs, &s).unwrap();
        assert_eq!(
            std::fs::read_to_string(s.path.join(".env")).unwrap(),
            "X=1\n"
        );
    }

    #[test]
    fn a_backup_for_another_folder_reads_as_off() {
        let (t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), "X=1\n").unwrap();
        switch_on(&dirs, &s).unwrap();
        let moved = Site {
            path: t.path().join("elsewhere"),
            ..s.clone()
        };
        assert!(!is_on(&dirs, &moved));
        assert_eq!(switch_off(&dirs, &moved).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn nothing_to_change_does_not_turn_the_switch_on() {
        let (_t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), "APP_URL=https://shop.bas\n").unwrap();
        assert!(switch_on(&dirs, &s).unwrap_err().contains("nothing"));
        assert!(!is_on(&dirs, &s));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_env_is_left_alone() {
        let (t, dirs, s) = files();
        std::fs::write(t.path().join("shared.env"), "X=1\n").unwrap();
        std::os::unix::fs::symlink(t.path().join("shared.env"), s.path.join(".env")).unwrap();
        assert!(switch_on(&dirs, &s).unwrap_err().contains("link"));
        assert!(
            std::fs::symlink_metadata(s.path.join(".env"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(!backup_file(&dirs, "shop").exists());
    }

    #[test]
    fn the_temp_file_goes_where_laravel_ignores_it() {
        let (_t, _dirs, s) = files();
        std::fs::create_dir_all(s.path.join("storage/logs")).unwrap();
        assert_eq!(temp_dir_for(&s.path), s.path.join("storage/logs"));
        let (_t, _dirs, s) = files();
        assert_eq!(temp_dir_for(&s.path), s.path);
    }

    #[test]
    fn a_kept_file_for_an_old_folder_is_moved_aside_not_overwritten() {
        let (t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), "X=1\n").unwrap();
        switch_on(&dirs, &s).unwrap();
        let other = Site {
            path: t.path().join("other"),
            ..s.clone()
        };
        std::fs::create_dir_all(&other.path).unwrap();
        std::fs::write(other.path.join(".env"), "Y=2\n").unwrap();
        switch_on(&dirs, &other).unwrap();
        let kept: Vec<String> = std::fs::read_dir(dirs.env_backups())
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|k| k.contains("X=1")));
        assert!(is_on(&dirs, &other));
    }

    #[test]
    fn check_restore_refuses_what_switch_off_could_not_do() {
        let (_t, dirs, s) = files();
        std::fs::write(s.path.join(".env"), "X=1\n").unwrap();
        assert!(check_restore(&dirs, &s).is_ok());
        switch_on(&dirs, &s).unwrap();
        assert!(check_restore(&dirs, &s).is_ok());
        std::fs::write(s.path.join(".env"), b"X=\xff\n").unwrap();
        assert!(check_restore(&dirs, &s).unwrap_err().contains("not UTF-8"));
    }

    #[test]
    fn per_key_restore_keeps_a_missing_final_newline() {
        let b = backup("DB_CONNECTION=mysql\nX=1", "shop");
        let edited = b
            .written
            .replace("DB_CONNECTION=mysql\n", "DB_CONNECTION=mysql\nY=2\n");
        let (out, left) = restore(&edited, &b);
        assert!(left.is_empty());
        assert_eq!(out, "DB_CONNECTION=mysql\nY=2\nX=1");
    }

    #[test]
    fn config_cache_is_reported() {
        let (_t, dirs, s) = files();
        std::fs::create_dir_all(s.path.join("bootstrap/cache")).unwrap();
        std::fs::write(s.path.join("bootstrap/cache/config.php"), "<?php").unwrap();
        assert!(status(&dirs, &s).config_cached);
    }
}
