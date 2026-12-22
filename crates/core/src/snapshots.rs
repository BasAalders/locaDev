//! Database snapshots (M7 §2): a site's database dumped to
//! `<data>\snapshots\<site>\<db>-<YYYYMMDD-HHMMSS>[-<label>].sql`, listed
//! newest first, and put back with an automatic snapshot taken first.

use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The label of the snapshot Restore takes first.
pub const AUTO_LABEL: &str = "before-restore";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    /// The file name (no folder): what Restore and Delete take.
    pub file: String,
    pub db: String,
    /// `YYYYMMDD-HHMMSS`, UTC.
    pub stamp: String,
    pub label: Option<String>,
    pub size: u64,
    /// Taken by Restore.
    pub auto: bool,
}

/// One step of a restore, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreStep {
    /// A snapshot of the database as it is now, labelled `before-restore`.
    AutoSnapshot,
    /// DROP and CREATE the database.
    Recreate,
    /// The chosen file into the `mariadb` client's stdin.
    Load(PathBuf),
}

/// A label as it goes in a file name: lower-case letters, digits, `-` and
/// `_`, at most 40 characters.
pub fn clean_label(label: &str) -> String {
    let mut out = String::new();
    for c in label.trim().chars().map(|c| c.to_ascii_lowercase()) {
        let c = if c.is_ascii_alphanumeric() || c == '_' {
            c
        } else {
            '-'
        };
        if !(c == '-' && (out.is_empty() || out.ends_with('-'))) {
            out.push(c);
        }
    }
    let out = out.trim_end_matches('-');
    out.chars()
        .take(40)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

/// `YYYYMMDD-HHMMSS` in UTC for seconds since 1970.
pub fn stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// The database name as a snapshot's file name has it.
fn file_db(db: &str) -> String {
    match clean_label(db) {
        d if d.is_empty() => "db".to_string(),
        d => d,
    }
}

/// `<db>-<stamp>[-<label>].sql`. The database name comes from the site's
/// `.env` or `wp-config.php`, so it is cleaned like a label for the file
/// name (`db` when nothing is left); MariaDB still gets the real name.
pub fn file_name(db: &str, stamp: &str, label: &str) -> String {
    let db = file_db(db);
    match clean_label(label) {
        l if l.is_empty() => format!("{db}-{stamp}.sql"),
        l => format!("{db}-{stamp}-{l}.sql"),
    }
}

/// Where `-YYYYMMDD-HHMMSS` starts in a file name's stem.
fn stamp_at(stem: &str) -> Option<usize> {
    let b = stem.as_bytes();
    (1..b.len()).find(|&i| {
        let digits =
            |r: std::ops::Range<usize>| b.get(r).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
        b[i] == b'-'
            && digits(i + 1..i + 9)
            && b.get(i + 9) == Some(&b'-')
            && digits(i + 10..i + 16)
            && matches!(b.get(i + 16), None | Some(b'-'))
    })
}

/// A snapshot from its file name; `None` for any other file.
pub fn parse(file: &str, size: u64) -> Option<Snapshot> {
    // `:` too: on Windows `C:x` is a drive, and `dir.join` would leave the folder.
    if file.contains(['/', '\\', ':']) {
        return None;
    }
    let stem = file.strip_suffix(".sql")?;
    let i = stamp_at(stem)?;
    let label = stem
        .get(i + 17..)
        .filter(|l| !l.is_empty())
        .map(String::from);
    Some(Snapshot {
        file: file.to_string(),
        db: stem[..i].to_string(),
        stamp: stem[i + 1..i + 16].to_string(),
        auto: label.as_deref() == Some(AUTO_LABEL),
        label,
        size,
    })
}

/// The snapshots in a site's folder, newest first.
pub fn list(dir: &Path) -> Vec<Snapshot> {
    let mut out: Vec<Snapshot> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            parse(&e.file_name().to_string_lossy(), size)
        })
        .collect();
    out.sort_by(|a, b| b.stamp.cmp(&a.stamp).then_with(|| a.file.cmp(&b.file)));
    out
}

/// How many automatic snapshots a site keeps.
pub const KEEP_AUTO: usize = 5;

/// Deletes all but the newest [`KEEP_AUTO`] automatic snapshots. The
/// owner's own snapshots and `keep` (the one just restored) always stay.
pub fn prune_auto(dir: &Path, keep: &str) {
    for s in list(dir).iter().filter(|s| s.auto).skip(KEEP_AUTO) {
        if s.file != keep {
            let _ = std::fs::remove_file(dir.join(&s.file));
        }
    }
}

/// The label for a snapshot the owner takes. `before-restore` marks the
/// automatic ones, which are pruned, so an owner's gets a `my-` in front.
pub fn owner_label(label: &str) -> String {
    if clean_label(label) == AUTO_LABEL {
        format!("my-{AUTO_LABEL}")
    } else {
        label.to_string()
    }
}

/// Refuses a restore into another database than the window showed (`.env`
/// changed since), before anything is touched.
pub fn check_target(shown: &str, now: &str) -> Result<(), String> {
    if shown == now {
        return Ok(());
    }
    Err(format!(
        "Nothing was changed: the site now uses the database {now}, not {shown}. Check it and restore again."
    ))
}

/// Whether a snapshot was taken of another database than `db`.
pub fn from_other_db(s: &Snapshot, db: &str) -> bool {
    s.db != file_db(db)
}

/// What Restore does, in order: the automatic snapshot comes first, so a
/// restore can always be undone. A database that doesn't exist yet has
/// nothing to snapshot.
pub fn restore_plan(file: &Path, db_exists: bool) -> Vec<RestoreStep> {
    let mut out = Vec::new();
    if db_exists {
        out.push(RestoreStep::AutoSnapshot);
    }
    out.extend([RestoreStep::Recreate, RestoreStep::Load(file.to_path_buf())]);
    out
}

/// Runs the restore's steps in order with `step`; the first failure stops
/// it, with a sentence saying what state the database is in. `Ok` holds a
/// note when the automatic snapshot was skipped.
pub fn restore_with(
    file: &Path,
    db_exists: bool,
    mut step: impl FnMut(&RestoreStep) -> Result<(), String>,
) -> Result<Option<String>, String> {
    for s in restore_plan(file, db_exists) {
        if let Err(e) = step(&s) {
            return Err(match s {
                RestoreStep::AutoSnapshot => {
                    format!("Nothing was changed: the snapshot before the restore failed: {e}")
                }
                RestoreStep::Recreate | RestoreStep::Load(_) => format!(
                    "The restore failed: {e}. The database may be empty or half loaded; the {AUTO_LABEL} snapshot has what was there before."
                ),
            });
        }
    }
    Ok((!db_exists).then(|| {
        "The database did not exist yet, so there was nothing to snapshot first.".to_string()
    }))
}

/// locaDev's own MariaDB: `root`, no password, on 127.0.0.1:3306.
fn client_args() -> Vec<OsString> {
    ["-u", "root", "--host=127.0.0.1", "--port=3306"]
        .map(OsString::from)
        .to_vec()
}

/// `mariadb-dump` into `out` (a `.part` file, renamed when the dump worked).
pub fn dump_args(db: &str, out: &Path) -> Vec<OsString> {
    let mut v = client_args();
    v.extend(["--single-transaction", "--routines", "--triggers"].map(OsString::from));
    let mut r = OsString::from("--result-file=");
    r.push(out.as_os_str());
    v.push(r);
    v.push("--".into());
    v.push(db.into());
    v
}

/// The `mariadb` client that prints the database names, one per line.
pub fn list_databases_args() -> Vec<OsString> {
    let mut v = client_args();
    v.extend(["-N", "-B", "-e", "SHOW DATABASES"].map(OsString::from));
    v
}

/// Whether `SHOW DATABASES` output names `db`. Case is ignored: MariaDB on
/// Windows keeps names in lower case.
pub fn has_database(out: &str, db: &str) -> bool {
    out.lines()
        .any(|l| l.trim_end_matches('\r').eq_ignore_ascii_case(db))
}

/// The `mariadb` client that reads a dump from stdin into `db`.
pub fn load_args(db: &str) -> Vec<OsString> {
    let mut v = client_args();
    v.push("--".into());
    v.push(db.into());
    v
}

/// The databases MariaDB itself needs: never dropped.
const SYSTEM: [&str; 4] = ["mysql", "information_schema", "performance_schema", "sys"];

/// DROP and CREATE the database, for the `mariadb` client's stdin.
pub fn recreate_sql(db: &str) -> Result<String, String> {
    if db.trim().is_empty() {
        return Err("The site has no database name.".into());
    }
    if SYSTEM.iter().any(|s| s.eq_ignore_ascii_case(db)) {
        return Err(format!(
            "{db} is MariaDB's own database: locaDev does not restore it."
        ));
    }
    let q = format!("`{}`", db.replace('`', "``"));
    Ok(format!(
        "DROP DATABASE IF EXISTS {q};\nCREATE DATABASE {q} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;\n"
    ))
}

/// The path of one of the site's snapshots: only a name [`list`] gives for
/// that folder, exactly.
pub fn find(dir: &Path, file: &str) -> Result<PathBuf, String> {
    if parse(file, 0).is_none() || !list(dir).iter().any(|s| s.file == file) {
        return Err(format!("There is no snapshot called {file}."));
    }
    Ok(dir.join(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_keep_only_safe_characters() {
        assert_eq!(clean_label("Before big migration!"), "before-big-migration");
        assert_eq!(clean_label("  ../../etc/passwd "), "etc-passwd");
        assert_eq!(clean_label("v2_ok"), "v2_ok");
        assert_eq!(clean_label("日本"), "");
        assert_eq!(clean_label(&"a".repeat(80)).len(), 40);
    }

    #[test]
    fn the_stamp_is_utc_date_and_time() {
        assert_eq!(stamp(0), "19700101-000000");
        // 2026-12-21 13:05:09 UTC
        assert_eq!(stamp(1_797_858_309), "20261221-130509");
        // 2024-02-29 23:59:59 UTC: a leap day.
        assert_eq!(stamp(1_709_251_199), "20240229-235959");
    }

    #[test]
    fn file_names_hold_db_stamp_and_label() {
        assert_eq!(
            file_name("shop", "20261221-130509", ""),
            "shop-20261221-130509.sql"
        );
        assert_eq!(
            file_name("shop", "20261221-130509", "Before seed"),
            "shop-20261221-130509-before-seed.sql"
        );
    }

    #[test]
    fn file_names_read_back() {
        let s = parse("my-shop-20261221-130509-before-seed.sql", 10).unwrap();
        assert_eq!(s.db, "my-shop");
        assert_eq!(s.stamp, "20261221-130509");
        assert_eq!(s.label.as_deref(), Some("before-seed"));
        assert!(!s.auto);
        let s = parse("shop-20261221-130509.sql", 0).unwrap();
        assert_eq!((s.db.as_str(), s.label), ("shop", None));
        assert!(
            parse("shop-20261221-130509-before-restore.sql", 0)
                .unwrap()
                .auto
        );
        for bad in [
            "shop.sql",
            "shop-2026-130509.sql",
            "-20261221-130509.sql",
            "shop-20261221-130509.txt",
            "../x-20261221-130509.sql",
            "a\\b-20261221-130509.sql",
        ] {
            assert_eq!(parse(bad, 0), None, "{bad}");
        }
    }

    #[test]
    fn the_list_is_newest_first_and_skips_other_files() {
        let dir = tempfile::tempdir().unwrap();
        for f in [
            "shop-20261220-090000.sql",
            "shop-20261221-130509-x.sql",
            "shop-20261221-080000.sql",
            "notes.txt",
            "shop-20261222-000000.sql.part",
        ] {
            std::fs::write(dir.path().join(f), "12345").unwrap();
        }
        let l = list(dir.path());
        let files: Vec<_> = l.iter().map(|s| s.file.as_str()).collect();
        assert_eq!(
            files,
            [
                "shop-20261221-130509-x.sql",
                "shop-20261221-080000.sql",
                "shop-20261220-090000.sql"
            ]
        );
        assert_eq!(l[0].size, 5);
        assert!(list(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn restore_takes_an_automatic_snapshot_first() {
        let f = PathBuf::from("/data/snapshots/shop/shop-20261221-130509.sql");
        assert_eq!(
            restore_plan(&f, true),
            [
                RestoreStep::AutoSnapshot,
                RestoreStep::Recreate,
                RestoreStep::Load(f.clone())
            ]
        );
    }

    #[test]
    fn a_failed_automatic_snapshot_stops_the_restore_before_anything_changes() {
        let f = PathBuf::from("/s/shop-20261221-130509.sql");
        let mut done = Vec::new();
        let e = restore_with(&f, true, |s| {
            done.push(s.clone());
            Err("disk full".to_string())
        })
        .unwrap_err();
        assert_eq!(done, [RestoreStep::AutoSnapshot]);
        assert_eq!(
            e,
            "Nothing was changed: the snapshot before the restore failed: disk full"
        );
    }

    #[test]
    fn a_failed_load_says_where_the_old_data_is() {
        let f = PathBuf::from("/s/shop-20261221-130509.sql");
        let mut done = Vec::new();
        let e = restore_with(&f, true, |s| {
            done.push(s.clone());
            match s {
                RestoreStep::Load(_) => Err("syntax error".to_string()),
                _ => Ok(()),
            }
        })
        .unwrap_err();
        assert_eq!(done.len(), 3);
        assert!(e.starts_with("The restore failed: syntax error."), "{e}");
        assert!(e.contains("before-restore"), "{e}");
        assert!(restore_with(&f, true, |_| Ok(())).is_ok());
    }

    #[test]
    fn dump_and_load_are_argument_lists_for_local_mariadb() {
        let s = |v: Vec<OsString>| {
            v.into_iter()
                .map(|a| a.into_string().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            s(dump_args("shop", Path::new("/s/shop.sql.part"))),
            [
                "-u",
                "root",
                "--host=127.0.0.1",
                "--port=3306",
                "--single-transaction",
                "--routines",
                "--triggers",
                "--result-file=/s/shop.sql.part",
                "--",
                "shop"
            ]
        );
        assert_eq!(
            s(load_args("shop")),
            [
                "-u",
                "root",
                "--host=127.0.0.1",
                "--port=3306",
                "--",
                "shop"
            ]
        );
    }

    #[test]
    fn recreate_sql_quotes_the_name() {
        assert_eq!(
            recreate_sql("my`db").unwrap(),
            "DROP DATABASE IF EXISTS `my``db`;\nCREATE DATABASE `my``db` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;\n"
        );
        assert!(recreate_sql(" ").is_err());
        for system in [
            "mysql",
            "information_schema",
            "performance_schema",
            "sys",
            "MySQL",
        ] {
            assert!(recreate_sql(system).is_err(), "{system}");
        }
    }

    #[test]
    fn a_file_is_only_one_of_the_sites_snapshots() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("shop-20261221-130509.sql"), "").unwrap();
        assert_eq!(
            find(dir.path(), "shop-20261221-130509.sql").unwrap(),
            dir.path().join("shop-20261221-130509.sql")
        );
        for bad in [
            "../shop-20261221-130509.sql",
            "shop-20261221-130510.sql",
            "x.sql",
        ] {
            assert!(find(dir.path(), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn find_takes_only_a_name_the_list_has() {
        let dir = tempfile::tempdir().unwrap();
        // On Windows `C:` in a name makes `dir.join` leave the folder.
        assert_eq!(parse("C:shop-20261221-130509.sql", 0), None);
        std::fs::write(dir.path().join("shop-20261221-130509.sql"), "").unwrap();
        std::fs::write(dir.path().join("C:shop-20261221-130509.sql"), "").unwrap();
        std::fs::create_dir(dir.path().join("dir-20261221-130509.sql")).unwrap();
        for bad in [
            "C:shop-20261221-130509.sql",
            "dir-20261221-130509.sql",
            "SHOP-20261221-130509.sql",
        ] {
            assert!(find(dir.path(), bad).is_err(), "{bad}");
        }
        assert!(find(dir.path(), "shop-20261221-130509.sql").is_ok());
    }

    #[test]
    fn the_database_name_is_cleaned_for_the_file_name_only() {
        let name = file_name("../we:ird\\db", "20261221-130509", "");
        assert!(!name.contains(['/', '\\', ':']), "{name}");
        assert_eq!(name, "we-ird-db-20261221-130509.sql");
        assert!(parse(&name, 0).is_some());
        assert_eq!(
            file_name("..", "20261221-130509", "x"),
            "db-20261221-130509-x.sql"
        );
        // MariaDB gets the real name.
        assert_eq!(load_args("../we:ird").last().unwrap(), "../we:ird");
    }

    #[test]
    fn restore_without_a_database_skips_the_automatic_snapshot() {
        let f = PathBuf::from("/s/shop-20261221-130509.sql");
        let mut done = Vec::new();
        let note = restore_with(&f, false, |s| {
            done.push(s.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(done, [RestoreStep::Recreate, RestoreStep::Load(f.clone())]);
        assert_eq!(
            note.as_deref(),
            Some("The database did not exist yet, so there was nothing to snapshot first.")
        );
        assert_eq!(restore_with(&f, true, |_| Ok(())), Ok(None));
    }

    #[test]
    fn the_database_list_is_read_from_show_databases() {
        let out = "information_schema\nmysql\nshop\n";
        assert!(has_database(out, "shop"));
        assert!(
            has_database(out, "Shop"),
            "Windows keeps names in lower case"
        );
        assert!(!has_database(out, "blog"));
        let s: Vec<_> = list_databases_args()
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        assert_eq!(
            s,
            [
                "-u",
                "root",
                "--host=127.0.0.1",
                "--port=3306",
                "-N",
                "-B",
                "-e",
                "SHOW DATABASES"
            ]
        );
    }

    #[test]
    fn pruning_keeps_the_newest_automatic_snapshots_and_every_other() {
        let dir = tempfile::tempdir().unwrap();
        let auto = |h: u32| format!("shop-20261221-{h:02}0000-before-restore.sql");
        for h in 1..=8 {
            std::fs::write(dir.path().join(auto(h)), "").unwrap();
        }
        let mine = "shop-20250101-000000-mine.sql";
        std::fs::write(dir.path().join(mine), "").unwrap();
        prune_auto(dir.path(), &auto(1));
        let mut left: Vec<_> = list(dir.path()).into_iter().map(|s| s.file).collect();
        left.sort();
        let mut want = vec![mine.to_string(), auto(1)];
        want.extend((4..=8).map(auto));
        assert_eq!(left, want);
    }

    #[test]
    fn an_owners_snapshot_is_never_taken_for_an_automatic_one() {
        for l in ["before-restore", " Before restore! "] {
            let f = file_name("shop", "20261221-130509", &owner_label(l));
            assert!(!parse(&f, 0).unwrap().auto, "{f}");
        }
        assert_eq!(owner_label("Before seed"), "Before seed");
    }

    #[test]
    fn a_restore_into_another_database_than_shown_is_refused() {
        assert!(check_target("shop", "shop").is_ok());
        let e = check_target("shop", "shop_new").unwrap_err();
        assert!(e.starts_with("Nothing was changed"), "{e}");
        assert!(e.contains("shop_new"), "{e}");
    }

    #[test]
    fn a_snapshot_of_another_database_is_known() {
        let s = parse("my-shop-20261221-130509.sql", 0).unwrap();
        assert!(from_other_db(&s, "blog"));
        // The file name holds the cleaned name.
        assert!(!from_other_db(&s, "My.Shop"));
    }
}
