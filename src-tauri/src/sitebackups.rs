//! Site backups (2026-12-25 design): back up, restore, keep and delete a
//! site's files and database together. The core does the files; this holds
//! MariaDB, turns the site off for a restore, and keeps other work out.

use crate::AppState;
use crate::commands::{read_sites, with_sites};
use crate::doctor::disk_free;
use crate::snapshots::{db_exists, dump_to, load_db, now, now_secs, with_mariadb};
use locadev_core::config::SiteKind;
use locadev_core::envswitch;
use locadev_core::gate::Work;
use locadev_core::paths::DataDirs;
use locadev_core::project::inspect;
use locadev_core::sitebackup::{self as sb, Backup, Meta};
use locadev_core::snapshots::recreate_sql;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// What the `.env` switch keeps for the site, in a backup.
const KEPT_ENV: &str = "env-switch.json";

type AllSites = locadev_core::sites::Sites<crate::effects::RealEffects>;

/// How many of the files a restore removes are named in its confirmation.
const NAMED: usize = 100;

#[derive(Serialize)]
pub struct BackupView {
    pub backups: Vec<Backup>,
    /// A backup, restore or snapshot of this site runs now.
    pub busy: bool,
    /// A restore stopped halfway: the backup that has the site as it was.
    pub halfway: Option<String>,
}

#[derive(Serialize)]
pub struct RestorePreview {
    /// Files added since the backup, the first [`NAMED`].
    pub removed: Vec<String>,
    pub removed_count: usize,
    /// The database that is replaced.
    pub db: Option<String>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct RestoreView {
    pub written: usize,
    pub removed: usize,
    pub notes: Vec<String>,
}

/// What a job needs to know of its site.
#[derive(Clone)]
struct Target {
    dirs: DataDirs,
    name: String,
    root: PathBuf,
    /// The site's local database now.
    db: Option<String>,
}

impl Target {
    fn dir(&self) -> PathBuf {
        self.dirs.site_backups().join(&self.name)
    }
    fn kept_env(&self) -> PathBuf {
        envswitch::backup_file(&self.dirs, &self.name)
    }
}

async fn target(app: AppHandle, name: String) -> Result<Target, String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        if site.kind() == SiteKind::Proxy {
            return Err("A Proxy site has no project to back up.".to_string());
        }
        Ok(Target {
            dirs: sites.dirs.clone(),
            root: site.path.clone(),
            db: inspect(site).needs.db.map(|d| d.database),
            name,
        })
    })
    .await
}

/// Saves the site as it is now; returns the backup's id. `db`: the database
/// that goes with it, left out when it does not exist yet. `before`: the
/// backup a restore is about to put back.
fn take(
    t: &Target,
    db: Option<String>,
    label: &str,
    before: Option<&Path>,
) -> Result<String, String> {
    if !t.root.is_dir() {
        return Err(format!("{} is not there.", t.root.display()));
    }
    let tree = match before {
        Some(backup) => sb::scan_for(&t.root, backup)?,
        None => sb::scan(&t.root)?,
    };
    sb::check_space(tree.bytes(), disk_free(&t.dirs.root))?;
    let db = match db {
        Some(db) if db_exists(&t.dirs, &db)? => Some(db),
        _ => None,
    };
    let meta = Meta::new(label, now_secs(), before.is_some(), db.clone(), &t.root);
    sb::create(&t.dir(), &now(), &t.root, &tree, meta, |part| {
        if let Some(db) = &db {
            dump_to(&t.dirs, db, &part.join(sb::DB))?;
        }
        copy_or_remove(&t.kept_env(), &part.join(KEPT_ENV))
    })
}

/// Makes `to` the same as `from`, which may not exist.
fn copy_or_remove(from: &Path, to: &Path) -> Result<(), String> {
    let r = if from.is_file() {
        to.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(from, to).map(drop))
    } else if to.exists() {
        std::fs::remove_file(to)
    } else {
        Ok(())
    };
    r.map_err(|e| format!("cannot write {}: {e}", to.display()))
}

/// Backs up how the site is now, then puts files and database back. The
/// site is off and locked.
fn restore(t: &Target, backup: &Path, meta: &Meta) -> Result<RestoreView, String> {
    let unchanged = |e: String| format!("{}: {e}", sb::NOTHING);
    sb::check_db(backup, meta).map_err(unchanged)?;
    if let Some(db) = &meta.db {
        recreate_sql(db).map_err(unchanged)?;
    }
    // A project that was deleted comes back whole.
    std::fs::create_dir_all(&t.root)
        .map_err(|e| unchanged(format!("cannot make {}: {e}", t.root.display())))?;
    let sql = backup.join(sb::DB);
    let sql_size = std::fs::metadata(&sql).map_or(0, |m| m.len());
    sb::saved_bytes(backup)
        .and_then(|n| sb::check_space(n + sql_size, disk_free(&t.root)))
        .map_err(unchanged)?;
    // The database that is about to be replaced, whatever .env says now.
    let db = meta.db.clone().or_else(|| t.db.clone());
    let before = take(t, db, "", Some(backup))
        .map_err(|e| unchanged(format!("the backup before the restore failed: {e}")))?;
    let marked = sb::mark_halfway(&t.dir(), &before).map_err(unchanged)?;
    let halfway = |e: String| {
        format!(
            "The restore stopped halfway: {e}. The \"Before restore\" backup has the site as it was."
        )
    };
    let files = match sb::restore_files(backup, &t.dir().join(&before), &t.root) {
        Ok(files) => files,
        Err(e) if e.starts_with(sb::NOTHING) => {
            if marked {
                sb::clear_halfway(&t.dir());
            }
            return Err(e);
        }
        Err(e) => return Err(halfway(e)),
    };
    // What the .env switch kept belongs to the .env that is back now.
    copy_or_remove(&backup.join(KEPT_ENV), &t.kept_env()).map_err(halfway)?;
    if let Some(db) = &meta.db {
        load_db(&t.dirs, db, &sql).map_err(halfway)?;
    }
    sb::clear_halfway(&t.dir());
    let mut notes = Vec::new();
    for (lock, command) in [
        ("composer.lock", "composer install"),
        ("package-lock.json", "npm install"),
    ] {
        if files.written.iter().any(|f| f == lock) {
            notes.push(format!(
                "{lock} changed: run {command} in the site's terminal."
            ));
        }
    }
    Ok(RestoreView {
        written: files.written.len(),
        removed: files.removed,
        notes,
    })
}

/// Runs `job` with nothing else in the way: no update, new site or import,
/// and no other backup or snapshot.
async fn alone<T>(
    app: &AppHandle,
    name: &str,
    job: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let _pass = app
        .state::<AppState>()
        .gate
        .begin(Work::Backup)
        .map_err(|w| w.busy().to_string())?;
    let _job = Job::begin(app, name)?;
    job.await
}

/// The one-at-a-time job slot that snapshots use too; let go when dropped,
/// so also after a crash.
struct Job(AppHandle, String);

impl Job {
    fn begin(app: &AppHandle, name: &str) -> Result<Job, String> {
        app.state::<AppState>().snapshots.begin(name)?;
        Ok(Job(app.clone(), name.to_string()))
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.0.state::<AppState>().snapshots.end();
        let _ = self.0.emit("backups-changed", &self.1);
    }
}

/// Runs `job` off the main thread, with MariaDB up when it needs it.
async fn run<T: Send + 'static>(
    app: AppHandle,
    mariadb: bool,
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if mariadb {
        return with_mariadb(app, job).await;
    }
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn backup_list(app: AppHandle, name: String) -> Result<BackupView, String> {
    let t = target(app.clone(), name).await?;
    let busy = app.state::<AppState>().snapshots.running(&t.name);
    tauri::async_runtime::spawn_blocking(move || BackupView {
        backups: sb::list(&t.dir(), now_secs()),
        halfway: if busy { None } else { sb::halfway(&t.dir()) },
        busy,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backup_take(app: AppHandle, name: String, label: String) -> Result<String, String> {
    let t = target(app.clone(), name.clone()).await?;
    alone(&app, &name, async {
        let site = name.clone();
        read_sites(app.clone(), move |state, sites| {
            check_quiet(state, sites, &[site])
        })
        .await?;
        run(app.clone(), t.db.is_some(), move || {
            take(&t, t.db.clone(), &label, None)
        })
        .await
    })
    .await
}

#[tauri::command]
pub async fn backup_preview(
    app: AppHandle,
    name: String,
    id: String,
) -> Result<RestorePreview, String> {
    let t = target(app, name).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let backup = sb::find(&t.dir(), &id)?;
        let meta = sb::read_meta(&backup).ok_or("The backup can't be read.")?;
        sb::check_folder(&meta, &t.root)?;
        let mut removed = sb::preview(&backup, &t.root)?;
        let removed_count = removed.len();
        removed.truncate(NAMED);
        Ok(RestorePreview {
            removed,
            removed_count,
            db: meta.db,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn backup_restore(
    app: AppHandle,
    name: String,
    id: String,
) -> Result<RestoreView, String> {
    let t = target(app.clone(), name.clone()).await?;
    let backup = sb::find(&t.dir(), &id)?;
    let meta = sb::read_meta(&backup).ok_or("The backup can't be read.")?;
    sb::check_folder(&meta, &t.root)?;
    alone(&app, &name, async {
        let (was_on, locked) = lock(&app, &name).await?;
        let dir = t.dir();
        let mariadb = meta.db.is_some() || t.db.is_some();
        let job_app = app.clone();
        let site = name.clone();
        let r = run(app.clone(), mariadb, move || {
            wait_for_command(&job_app, &site)?;
            restore(&t, &backup, &meta)
        })
        .await;
        // Halfway, or cut off by a crash: it stays off.
        let again = was_on && sb::halfway(&dir).is_none();
        unlock(&app, &name, locked, again, r).await
    })
    .await
}

/// Refuses while an install or a pull changes one of these sites' files.
fn check_quiet(state: &AppState, sites: &AllSites, names: &[String]) -> Result<(), String> {
    let installs = state.installs.lock().unwrap_or_else(|p| p.into_inner());
    for n in names {
        if installs.get(n).is_some_and(|i| i.running) {
            return Err(format!("Wait until the install of {n}.bas is done."));
        }
        if sites.pulling.contains(n) {
            return Err(format!("Wait until the Git pull of {n}.bas is done."));
        }
    }
    Ok(())
}

/// Turns the site off and keeps it off, with the sites inside its folder.
/// Returns whether it was on, and which sites are locked now.
async fn lock(app: &AppHandle, name: &str) -> Result<(bool, Vec<String>), String> {
    let site = name.to_string();
    let state_app = app.clone();
    let r = with_sites(app.clone(), move |s| {
        let state = state_app.state::<AppState>();
        let inner = s.sites_within(&site);
        for i in &inner {
            if s.on.contains(i) || state.commands.view(i).is_some_and(|c| c.running) {
                return Err(format!(
                    "The project of {i}.bas is inside this site's folder. Turn {i}.bas off first."
                ));
            }
        }
        let mut names = inner;
        names.push(site.clone());
        // Installs and pulls start under the sites lock too: none slips in.
        check_quiet(&state, s, &names)?;
        let was_on = s.on.contains(&site);
        s.set_on(&site, false).map_err(|e| e.to_string())?;
        s.locked.extend(names.iter().cloned());
        Ok((was_on, names))
    })
    .await;
    if r.is_ok() {
        app.state::<AppState>()
            .commands
            .after_switch(name, false, &Ok::<_, String>(()));
    }
    r
}

/// The site's command was told to stop: it must be gone before files change.
fn wait_for_command(app: &AppHandle, name: &str) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(10);
    let state = app.state::<AppState>();
    while state.commands.view(name).is_some_and(|c| c.running) {
        if Instant::now() > end {
            return Err("Nothing was changed: the site's command did not stop.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Lets the sites go; `again`: the restored one goes on again.
async fn unlock(
    app: &AppHandle,
    name: &str,
    locked: Vec<String>,
    again: bool,
    r: Result<RestoreView, String>,
) -> Result<RestoreView, String> {
    let site = name.to_string();
    let on = with_sites(app.clone(), move |s| {
        for n in &locked {
            s.locked.remove(n);
        }
        if again {
            s.set_on(&site, true).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    })
    .await;
    r.map(|mut v| {
        if let Err(e) = on {
            v.notes
                .push(format!("{name}.bas did not turn on again: {e}"));
        }
        v
    })
}

/// Keep and Delete: not while a job runs on this site.
async fn change(
    app: AppHandle,
    name: String,
    f: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let t = target(app.clone(), name).await?;
    let _job = Job::begin(&app, &t.name)?;
    tauri::async_runtime::spawn_blocking(move || f(&t.dir()))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
}

#[tauri::command]
pub async fn backup_keep(app: AppHandle, name: String, id: String) -> Result<(), String> {
    change(app, name, move |dir| sb::keep(dir, &id)).await
}

#[tauri::command]
pub async fn backup_delete(app: AppHandle, name: String, id: String) -> Result<(), String> {
    change(app, name, move |dir| sb::delete(dir, &id)).await
}

/// Deletes every site's expired backups, now and once an hour.
pub fn start_cleanup(app: AppHandle, dirs: DataDirs) {
    std::thread::spawn(move || {
        loop {
            for e in std::fs::read_dir(dirs.site_backups())
                .into_iter()
                .flatten()
                .flatten()
            {
                // Busy: the next hour will do.
                if let Ok(_job) = Job::begin(&app, &e.file_name().to_string_lossy()) {
                    sb::prune(&e.path(), now_secs());
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A site `shop` and stand-ins for MariaDB's programs: databases are
    /// files in `db/`, a dump is a copy.
    fn setup() -> (tempfile::TempDir, Target) {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path().join("data"));
        let root = tmp.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "old").unwrap();
        let db = tmp.path().join("db");
        std::fs::create_dir(&db).unwrap();
        std::fs::write(db.join("shop"), "old rows").unwrap();
        let bin = dirs.tool("mariadb").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let d = db.display();
        for (name, body) in [
            (
                "mariadb-dump",
                format!(
                    "for a in \"$@\"; do case $a in --result-file=*) out=\"${{a#--result-file=}}\";; esac; last=$a; done\ncp \"{d}/$last\" \"$out\""
                ),
            ),
            (
                "mariadb",
                format!(
                    "for a in \"$@\"; do last=$a; done\ncase $last in \"SHOW DATABASES\") ls \"{d}\";; mysql) cat >/dev/null;; *) cat > \"{d}/$last\";; esac"
                ),
            ),
        ] {
            let exe = bin.join(locadev_core::setup::exe_name(name));
            std::fs::write(&exe, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let t = Target {
            dirs,
            name: "shop".into(),
            root,
            db: Some("shop".into()),
        };
        (tmp, t)
    }

    fn open(t: &Target, id: &str) -> (PathBuf, Meta) {
        let b = sb::find(&t.dir(), id).unwrap();
        let m = sb::read_meta(&b).unwrap();
        (b, m)
    }

    #[test]
    fn a_restore_puts_files_and_database_back_and_can_be_undone() {
        let (tmp, t) = setup();
        let rows = || std::fs::read_to_string(tmp.path().join("db/shop")).unwrap();
        let page = || std::fs::read_to_string(t.root.join("index.php")).unwrap();
        let id = take(&t, t.db.clone(), " before update ", None).unwrap();
        std::fs::write(t.root.join("index.php"), "new").unwrap();
        std::fs::write(t.root.join("composer.lock"), "{}").unwrap();
        std::fs::write(tmp.path().join("db/shop"), "new rows").unwrap();
        let (b, m) = open(&t, &id);
        assert_eq!(m.label.as_deref(), Some("before update"));
        let r = restore(&t, &b, &m).unwrap();
        assert_eq!((r.written, r.removed), (1, 1));
        assert_eq!((page().as_str(), rows().as_str()), ("old", "old rows"));
        let auto = sb::list(&t.dir(), 0)
            .into_iter()
            .find(|b| b.meta.auto)
            .unwrap();
        let (b, m) = open(&t, &auto.id);
        let r = restore(&t, &b, &m).unwrap();
        assert_eq!((page().as_str(), rows().as_str()), ("new", "new rows"));
        assert_eq!(
            r.notes,
            ["composer.lock changed: run composer install in the site's terminal."]
        );
    }

    #[test]
    fn a_site_whose_env_is_gone_still_gets_its_database_back() {
        let (tmp, mut t) = setup();
        let id = take(&t, t.db.clone(), "", None).unwrap();
        std::fs::write(tmp.path().join("db/shop"), "new rows").unwrap();
        t.db = None;
        let (b, m) = open(&t, &id);
        restore(&t, &b, &m).unwrap();
        let auto = sb::list(&t.dir(), 0)
            .into_iter()
            .find(|b| b.meta.auto)
            .unwrap();
        assert_eq!(auto.meta.db.as_deref(), Some("shop"), "saved first");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("db/shop")).unwrap(),
            "old rows"
        );
    }

    #[test]
    fn a_failed_backup_before_the_restore_changes_nothing() {
        let (tmp, t) = setup();
        let id = take(&t, t.db.clone(), "", None).unwrap();
        std::fs::write(t.root.join("index.php"), "new").unwrap();
        let dump = t.dirs.tool("mariadb").join("bin").join("mariadb-dump");
        std::fs::write(&dump, "#!/bin/sh\necho 'disk full' >&2\nexit 2\n").unwrap();
        let (b, m) = open(&t, &id);
        let e = restore(&t, &b, &m).unwrap_err();
        assert!(
            e.starts_with("Nothing was changed") && e.contains("disk full"),
            "{e}"
        );
        assert_eq!(
            std::fs::read_to_string(t.root.join("index.php")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("db/shop")).unwrap(),
            "old rows"
        );
    }

    #[test]
    fn a_database_that_does_not_exist_yet_is_left_out() {
        let (_tmp, t) = setup();
        let id = take(&t, Some("not_made".into()), "", None).unwrap();
        let (b, m) = open(&t, &id);
        assert_eq!(m.db, None);
        assert!(!b.join(sb::DB).exists());
    }

    #[test]
    fn the_env_switch_goes_back_with_its_env() {
        let (_tmp, t) = setup();
        let kept = t.kept_env();
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        std::fs::write(&kept, "real values").unwrap();
        let on = take(&t, t.db.clone(), "", None).unwrap();
        // The switch goes off: the kept values are gone.
        std::fs::remove_file(&kept).unwrap();
        let off = take(&t, t.db.clone(), "", None).unwrap();
        let (b, m) = open(&t, &on);
        restore(&t, &b, &m).unwrap();
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "real values");
        let (b, m) = open(&t, &off);
        restore(&t, &b, &m).unwrap();
        assert!(!kept.exists());
    }

    #[test]
    fn a_restore_that_stops_halfway_is_remembered_until_one_works() {
        let (_tmp, t) = setup();
        let id = take(&t, t.db.clone(), "", None).unwrap();
        std::fs::write(t.root.join("index.php"), "new").unwrap();
        let exe = t.dirs.tool("mariadb").join("bin").join("mariadb");
        let good = std::fs::read(&exe).unwrap();
        let listing =
            "#!/bin/sh\ncase \"$*\" in *\"SHOW DATABASES\"*) echo shop;; *) exit 1;; esac\n";
        std::fs::write(&exe, listing).unwrap();
        let (b, m) = open(&t, &id);
        let e = restore(&t, &b, &m).unwrap_err();
        assert!(e.contains("halfway"), "{e}");
        let before = sb::halfway(&t.dir()).unwrap();
        assert!(open(&t, &before).1.auto);
        std::fs::write(&exe, good).unwrap();
        let (b, m) = open(&t, &before);
        restore(&t, &b, &m).unwrap();
        assert_eq!(sb::halfway(&t.dir()), None);
        assert_eq!(
            std::fs::read_to_string(t.root.join("index.php")).unwrap(),
            "new"
        );
    }

    #[test]
    fn a_deleted_project_comes_back() {
        let (_tmp, t) = setup();
        let id = take(&t, t.db.clone(), "", None).unwrap();
        std::fs::remove_dir_all(&t.root).unwrap();
        let (b, m) = open(&t, &id);
        restore(&t, &b, &m).unwrap();
        assert_eq!(
            std::fs::read_to_string(t.root.join("index.php")).unwrap(),
            "old"
        );
    }
}
