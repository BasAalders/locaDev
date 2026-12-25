//! Database snapshots (M7 §2): take, list, restore and delete a site's
//! database dumps. MariaDB is held for the job (started if it was off) and
//! let go at the end. One snapshot job at a time.

use crate::commands::{read_sites, with_sites};
use locadev_core::paths::DataDirs;
use locadev_core::project::inspect;
use locadev_core::services::Service;
use locadev_core::setup::exe_name;
use locadev_core::sites::Holder;
use locadev_core::snapshots::{
    AUTO_LABEL, RestoreStep, Snapshot, check_target, dump_args, file_name, find, from_other_db,
    has_database, list, list_databases_args, load_args, owner_label, prune_auto, recreate_sql,
    restore_with, stamp,
};
use locadev_core::spawn::quiet;
use serde::Serialize;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// The site whose snapshot job runs now, if any.
#[derive(Default)]
pub struct SnapJob(Mutex<Option<String>>);

impl SnapJob {
    pub fn begin(&self, site: &str) -> Result<(), String> {
        let mut cur = self.0.lock().unwrap();
        if let Some(other) = cur.as_ref() {
            return Err(format!(
                "A snapshot or backup of {other} is being taken or restored. Wait until it is done."
            ));
        }
        *cur = Some(site.to_string());
        Ok(())
    }
    pub fn end(&self) {
        *self.0.lock().unwrap() = None;
    }
    pub fn running(&self, site: &str) -> bool {
        self.0.lock().unwrap().as_deref() == Some(site)
    }
}

#[derive(Serialize)]
pub struct SnapRow {
    #[serde(flatten)]
    pub snapshot: Snapshot,
    /// Taken of another database than the site uses now.
    pub other_db: bool,
}

#[derive(Serialize)]
pub struct SnapView {
    /// The site's local database; `None`: snapshots are not offered.
    pub db: Option<String>,
    pub snapshots: Vec<SnapRow>,
    /// A job for this site runs now.
    pub busy: bool,
}

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn now() -> String {
    stamp(now_secs())
}

fn mariadb_exe(dirs: &DataDirs, name: &str) -> PathBuf {
    dirs.tool("mariadb").join("bin").join(exe_name(name))
}

/// Runs a MariaDB client to the end, with `stdin` fed from a file or text.
fn run(exe: &Path, args: &[OsString], stdin: Input) -> Result<(), String> {
    run_output(exe, args, stdin).map(|_| ())
}

/// [`run`], and what the client printed.
fn run_output(exe: &Path, args: &[OsString], stdin: Input) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(match &stdin {
            Input::None => Stdio::null(),
            Input::File(p) => std::fs::File::open(p)
                .map_err(|e| format!("cannot read {}: {e}", p.display()))?
                .into(),
            Input::Text(_) => Stdio::piped(),
        });
    let mut child = locadev_core::spawn::start(quiet(&mut cmd))
        .map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    if let (Input::Text(t), Some(mut w)) = (&stdin, child.stdin.take()) {
        // Dropped at the end of this block, so the client sees the end of input.
        if let Err(e) = w.write_all(t.as_bytes()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("cannot talk to MariaDB: {e}"));
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("cannot talk to MariaDB: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("{} stopped with {}", exe.display(), out.status)
        } else {
            err
        })
    }
}

enum Input {
    None,
    File(PathBuf),
    Text(String),
}

/// `mariadb-dump` of `db` into the file `out`.
pub(crate) fn dump_to(dirs: &DataDirs, db: &str, out: &Path) -> Result<(), String> {
    run(
        &mariadb_exe(dirs, "mariadb-dump"),
        &dump_args(db, out),
        Input::None,
    )
}

/// Whether MariaDB has the database `db`.
pub(crate) fn db_exists(dirs: &DataDirs, db: &str) -> Result<bool, String> {
    run_output(
        &mariadb_exe(dirs, "mariadb"),
        &list_databases_args(),
        Input::None,
    )
    .map(|out| has_database(&out, db))
}

/// Drops and re-creates `db`.
fn recreate(dirs: &DataDirs, db: &str) -> Result<(), String> {
    run(
        &mariadb_exe(dirs, "mariadb"),
        &load_args("mysql"),
        Input::Text(recreate_sql(db)?),
    )
}

/// Replaces `db` with the dump in `file`.
pub(crate) fn load_db(dirs: &DataDirs, db: &str, file: &Path) -> Result<(), String> {
    recreate(dirs, db)?;
    run(
        &mariadb_exe(dirs, "mariadb"),
        &load_args(db),
        Input::File(file.to_path_buf()),
    )
}

/// Dumps `db` into the site's folder; written to `.part` first, so a failed
/// dump leaves no snapshot behind. Returns the file name.
fn dump(dirs: &DataDirs, dir: &Path, db: &str, label: &str) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let name = file_name(db, &now(), label);
    let part = dir.join(format!("{name}.part"));
    let r = dump_to(dirs, db, &part).and_then(|()| {
        std::fs::rename(&part, dir.join(&name))
            .map_err(|e| format!("cannot save the snapshot: {e}"))
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r.map(|()| name)
}

/// The site's database and its snapshot folder.
fn target(
    sites: &locadev_core::sites::Sites<crate::effects::RealEffects>,
    name: &str,
) -> Result<(DataDirs, String, PathBuf), String> {
    let site = sites.cfg.site(name).ok_or("there is no such site")?;
    let db = inspect(site)
        .needs
        .db
        .map(|d| d.database)
        .ok_or("This site has no database on this PC.")?;
    Ok((sites.dirs.clone(), db, sites.dirs.snapshots(name)))
}

/// Holds MariaDB for `job`, runs it, lets go. The job lock is the caller's.
pub(crate) async fn with_mariadb<T: Send + 'static>(
    app: AppHandle,
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    with_sites(app.clone(), |s| s.hold(Service::MariaDb, Holder::Snapshots)).await?;
    let r = tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    with_sites(app, |s| s.release(Service::MariaDb, Holder::Snapshots)).await;
    r
}

/// Runs a snapshot job for `name` with the one-at-a-time lock.
async fn job<T: Send + 'static>(
    app: AppHandle,
    name: String,
    f: impl FnOnce(DataDirs, String, PathBuf) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let n = name.clone();
    let (dirs, db, dir) = read_sites(app.clone(), move |state, sites| {
        let t = target(sites, &n)?;
        state.snapshots.begin(&n)?;
        Ok::<_, String>(t)
    })
    .await?;
    let r = with_mariadb(app.clone(), move || f(dirs, db, dir)).await;
    app.state::<crate::AppState>().snapshots.end();
    r
}

#[tauri::command]
pub async fn snapshot_list(app: AppHandle, name: String) -> Result<SnapView, String> {
    read_sites(app, move |state, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        let db = inspect(site).needs.db.map(|d| d.database);
        Ok(SnapView {
            snapshots: match &db {
                Some(db) => list(&sites.dirs.snapshots(&name))
                    .into_iter()
                    .map(|snapshot| SnapRow {
                        other_db: from_other_db(&snapshot, db),
                        snapshot,
                    })
                    .collect(),
                None => vec![],
            },
            db,
            busy: state.snapshots.running(&name),
        })
    })
    .await
}

/// Takes a snapshot now; returns its file name.
#[tauri::command]
pub async fn snapshot_take(app: AppHandle, name: String, label: String) -> Result<String, String> {
    job(app, name, move |dirs, db, dir| {
        dump(&dirs, &dir, &db, &owner_label(&label))
    })
    .await
}

/// Takes a "before-restore" snapshot (when the database exists), then drops
/// and re-creates the database and loads `file` into it. `Some`: a note
/// that the snapshot was skipped. `db` is the database the window named: a
/// site that uses another one by now is refused. Old automatic snapshots go
/// once the restore worked.
#[tauri::command]
pub async fn snapshot_restore(
    app: AppHandle,
    name: String,
    file: String,
    db: String,
) -> Result<Option<String>, String> {
    let shown = db;
    job(app, name, move |dirs, db, dir| {
        check_target(&shown, &db)?;
        let path = find(&dir, &file)?;
        let client = mariadb_exe(&dirs, "mariadb");
        // When the list can't be read, try the snapshot as before.
        let exists = db_exists(&dirs, &db).unwrap_or(true);
        let note = restore_with(&path, exists, |step| match step {
            RestoreStep::AutoSnapshot => dump(&dirs, &dir, &db, AUTO_LABEL).map(|_| ()),
            RestoreStep::Recreate => recreate(&dirs, &db),
            RestoreStep::Load(p) => run(&client, &load_args(&db), Input::File(p.clone())),
        })?;
        prune_auto(&dir, &file);
        Ok(note)
    })
    .await
}

#[tauri::command]
pub async fn snapshot_delete(app: AppHandle, name: String, file: String) -> Result<(), String> {
    read_sites(app, move |state, sites| {
        if state.snapshots.running(&name) {
            return Err("Wait until the snapshot job is done.".to_string());
        }
        let path = find(&sites.dirs.snapshots(&name), &file)?;
        std::fs::remove_file(&path).map_err(|e| format!("cannot delete {file}: {e}"))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_snapshot_job_at_a_time() {
        let j = SnapJob::default();
        j.begin("shop").unwrap();
        assert!(j.running("shop") && !j.running("blog"));
        assert_eq!(
            j.begin("blog").unwrap_err(),
            "A snapshot or backup of shop is being taken or restored. Wait until it is done."
        );
        j.end();
        j.begin("blog").unwrap();
    }

    /// A stand-in `mariadb-dump` that writes part of a dump, then fails.
    #[cfg(unix)]
    fn fake_dump(dirs: &DataDirs, exit: i32) {
        use std::os::unix::fs::PermissionsExt;
        let exe = mariadb_exe(dirs, "mariadb-dump");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(
            &exe,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do case $a in --result-file=*) echo half > \"${{a#--result-file=}}\";; esac; done\necho 'Got error: 1049' >&2\nexit {exit}\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_dump_leaves_no_file_and_says_why() {
        let data = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(data.path().into());
        let dir = data.path().join("snapshots").join("shop");
        fake_dump(&dirs, 2);
        let e = dump(&dirs, &dir, "shop", "x").unwrap_err();
        assert_eq!(e, "Got error: 1049");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        fake_dump(&dirs, 0);
        let name = dump(&dirs, &dir, "shop", "Before seed").unwrap();
        assert!(
            name.starts_with("shop-") && name.ends_with("-before-seed.sql"),
            "{name}"
        );
        let files: Vec<_> = list(&dir).into_iter().map(|s| s.file).collect();
        assert_eq!(files, [name]);
    }
}
