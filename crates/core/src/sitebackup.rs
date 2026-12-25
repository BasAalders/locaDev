//! Site backups: a project's files and database in
//! `<data>\site-backups\<site>\<stamp>\` (`files.zip`, `db.sql`,
//! `backup.json`), for a week unless kept. A restore puts every file back
//! and removes the ones added since; what a backup skips is never touched.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;

pub const FILES: &str = "files.zip";
pub const DB: &str = "db.sql";
const META: &str = "backup.json";
const TMP: &str = ".locadev-tmp";
/// Marks an unfinished restore, beside the backups.
const HALFWAY: &str = "halfway";
/// In the project's root during a restore: the files to put back.
const WORK: &str = ".locadev-restore";
/// How the error of a restore that changed nothing begins.
pub const NOTHING: &str = "Nothing was changed";
pub const DAY: u64 = 86_400;
const DAYS_KEPT: u64 = 7;
const MB: u64 = 1024 * 1024;
/// Must stay free beside the files' own size.
const SPARE: u64 = 500 * MB;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    pub label: Option<String>,
    /// Seconds since 1970.
    pub created: u64,
    /// The owner pressed Keep: it does not expire.
    pub keep: bool,
    /// Taken by a restore.
    pub auto: bool,
    /// The database in `db.sql`; `None`: the backup has files only.
    pub db: Option<String>,
    /// The size and checksum of `db.sql`.
    pub db_sum: Option<(u64, u32)>,
    /// The project folder it was made of.
    pub path: PathBuf,
    /// Folders and links that were there but not saved.
    pub skipped: Vec<String>,
}

impl Meta {
    pub fn new(label: &str, created: u64, auto: bool, db: Option<String>, path: &Path) -> Meta {
        let label: String = label.trim().chars().take(60).collect();
        Meta {
            label: (!label.is_empty()).then_some(label),
            created,
            keep: false,
            auto,
            db,
            db_sum: None,
            path: path.to_path_buf(),
            skipped: Vec::new(),
        }
    }

    fn expires(&self) -> u64 {
        self.created + DAYS_KEPT * DAY
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Backup {
    /// Its folder's name: what Restore, Keep and Delete take.
    pub id: String,
    #[serde(flatten)]
    pub meta: Meta,
    pub size: u64,
    /// `None`: kept.
    pub days_left: Option<u64>,
}

/// What a project folder holds now. Names use `/`, from the project's root.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub files: Vec<(String, u64)>,
    pub dirs: Vec<String>,
    /// Folders and links a backup leaves out.
    pub skipped: Vec<String>,
}

impl Tree {
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|(_, n)| n).sum()
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// The files that were different or missing.
    pub written: Vec<String>,
    pub removed: usize,
}

/// Whether a backup leaves out the entry `name` in folder `dir` (`root`:
/// the project's own folder): what can be installed again, and Git's
/// history, which a restore must not turn back.
fn skips(dir: &Path, root: bool, name: &str) -> bool {
    match name {
        ".git" => true,
        "vendor" => root && dir.join("composer.json").is_file(),
        "node_modules" => dir.join("package.json").is_file(),
        _ => false,
    }
}

/// Lists the project's files. Links and junctions are not followed.
pub fn scan(root: &Path) -> Result<Tree, String> {
    scan_as(root, &BTreeSet::new())
}

/// [`scan`] for a restore of `backup`: a folder that backup did save (a
/// `vendor` from before there was a `composer.json`) is not skipped.
pub fn scan_for(root: &Path, backup: &Path) -> Result<Tree, String> {
    scan_as(root, &saved(&open_zip(backup)?)?.dirs)
}

fn scan_as(root: &Path, wanted: &BTreeSet<String>) -> Result<Tree, String> {
    let mut out = Tree::default();
    walk(root, "", wanted, &mut out)?;
    out.files.sort();
    out.dirs.sort();
    out.skipped.sort();
    Ok(out)
}

fn walk(dir: &Path, prefix: &str, wanted: &BTreeSet<String>, out: &mut Tree) -> Result<(), String> {
    let fail = |p: &Path, e: std::io::Error| format!("cannot read {}: {e}", p.display());
    for entry in std::fs::read_dir(dir).map_err(|e| fail(dir, e))? {
        let entry = entry.map_err(|e| fail(dir, e))?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(format!("{} has a name that can't be saved", path.display()));
        };
        let rel = format!("{prefix}{name}");
        if rel == WORK {
            continue; // Left by a restore that was cut off.
        }
        let kind = match entry.file_type() {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(fail(&path, e)),
        };
        if kind.is_symlink() || (!wanted.contains(&rel) && skips(dir, prefix.is_empty(), name)) {
            out.skipped.push(rel);
        } else if kind.is_dir() {
            walk(&path, &format!("{rel}/"), wanted, out)?;
            out.dirs.push(rel);
        } else if kind.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.files.push((rel, size));
        }
    }
    Ok(())
}

/// Refuses work that would fill the disk. Unknown free space is let through.
pub fn check_space(bytes: u64, free: Option<u64>) -> Result<(), String> {
    let need = bytes + SPARE;
    match free {
        Some(free) if free < need => Err(format!(
            "The disk is too full: {} MB must be free, and {} MB is.",
            need.div_ceil(MB),
            free / MB
        )),
        _ => Ok(()),
    }
}

/// Makes a backup in `dir` and returns its id: `stamp`, or `stamp-2`… when
/// there is one already. `more` adds what is not a project file, such as [`DB`], to
/// the folder it gets. A failure leaves nothing behind.
pub fn create(
    dir: &Path,
    stamp: &str,
    root: &Path,
    tree: &Tree,
    mut meta: Meta,
    more: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<String, String> {
    let id = (1..)
        .map(|n| match n {
            1 => stamp.to_string(),
            n => format!("{stamp}-{n}"),
        })
        .find(|id| !dir.join(id).exists())
        .unwrap_or_default();
    let part = dir.join(format!("{id}.part"));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| format!("cannot make {}: {e}", part.display()))?;
    meta.skipped = tree.skipped.clone();
    let r = (|| {
        more(&part)?;
        if meta.db.is_some() {
            meta.db_sum =
                Some(sum(&part.join(DB)).map_err(|e| format!("cannot read the dump: {e}"))?);
        }
        write_zip(&part.join(FILES), root, tree)?;
        write_meta(&part, &meta)?;
        patient(|| std::fs::rename(&part, dir.join(&id)))
            .map_err(|e| format!("cannot save the backup: {e}"))
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&part);
    }
    r.map(|()| id)
}

fn write_zip(file: &Path, root: &Path, tree: &Tree) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("cannot write the backup: {e}");
    let out = File::create(file).map_err(|e| fail(&e))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(out));
    let opts = SimpleFileOptions::default();
    for d in &tree.dirs {
        zip.add_directory(d.as_str(), opts).map_err(|e| fail(&e))?;
    }
    for (name, _) in &tree.files {
        let path = root.join(name);
        let mut from = match File::open(&path) {
            Ok(f) => f,
            // A session or cache file that went away meanwhile.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        // Always as a large file: one can grow while it is read.
        zip.start_file(name.as_str(), opts.large_file(true))
            .map_err(|e| fail(&e))?;
        std::io::copy(&mut from, &mut zip)
            .map_err(|e| format!("cannot save {}: {e}", path.display()))?;
    }
    let mut out = zip.finish().map_err(|e| fail(&e))?;
    out.flush().map_err(|e| fail(&e))
}

fn write_meta(backup: &Path, meta: &Meta) -> Result<(), String> {
    let text = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    let tmp = backup.join(format!("{META}{TMP}"));
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, backup.join(META)))
        .map_err(|e| format!("cannot write the backup: {e}"))
}

/// The backup in folder `backup`, or `None` when it isn't a whole one.
pub fn read_meta(backup: &Path) -> Option<Meta> {
    let text = std::fs::read_to_string(backup.join(META)).ok()?;
    serde_json::from_str(&text).ok()
}

/// A site's backups, newest first.
pub fn list(dir: &Path, now: u64) -> Vec<Backup> {
    let mut out: Vec<Backup> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().into_string().ok()?;
            if id.ends_with(".part") {
                return None;
            }
            let meta = read_meta(&e.path())?;
            let size = [FILES, DB]
                .iter()
                .filter_map(|f| std::fs::metadata(e.path().join(f)).ok())
                .map(|m| m.len())
                .sum();
            Some(Backup {
                days_left: (!meta.keep).then(|| meta.expires().saturating_sub(now).div_ceil(DAY)),
                id,
                meta,
                size,
            })
        })
        .collect();
    out.sort_by(|a, b| (b.meta.created, &b.id).cmp(&(a.meta.created, &a.id)));
    out
}

/// A backup's folder: only an id [`list`] gives, exactly.
pub fn find(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if list(dir, 0).iter().any(|b| b.id == id) {
        Ok(dir.join(id))
    } else {
        Err("This backup is not there any more.".into())
    }
}

/// Keep: the backup no longer expires.
pub fn keep(dir: &Path, id: &str) -> Result<(), String> {
    let backup = find(dir, id)?;
    let mut meta = read_meta(&backup).ok_or("The backup can't be read.")?;
    meta.keep = true;
    write_meta(&backup, &meta)
}

pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    let backup = find(dir, id)?;
    remove(&backup).map_err(|e| format!("The backup was not deleted: {e}"))
}

/// Renamed first, so a half-deleted backup is never offered.
fn remove(backup: &Path) -> std::io::Result<()> {
    let mut gone = backup.as_os_str().to_os_string();
    gone.push(".part");
    let gone = PathBuf::from(gone);
    let _ = std::fs::remove_dir_all(&gone);
    std::fs::rename(backup, &gone)?;
    std::fs::remove_dir_all(&gone)
}

/// Deletes expired backups and what an unfinished one left. Not while a
/// backup of this site is being made.
pub fn prune(dir: &Path, now: u64) {
    for b in list(dir, now) {
        if !b.meta.keep && now >= b.meta.expires() {
            let _ = remove(&dir.join(&b.id));
        }
    }
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().ends_with(".part") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Refuses a backup of another project: a site can be removed and its name
/// given to another folder.
pub fn check_folder(meta: &Meta, root: &Path) -> Result<(), String> {
    if crate::inside::same_folder(&meta.path, root) {
        return Ok(());
    }
    Err(format!(
        "This backup was made of {}, not of this site's folder now.",
        meta.path.display()
    ))
}

type Zip = zip::ZipArchive<std::io::BufReader<File>>;

fn open_zip(backup: &Path) -> Result<Zip, String> {
    let bad = |e: &dyn std::fmt::Display| format!("The backup is damaged: {e}");
    let f = File::open(backup.join(FILES)).map_err(|e| bad(&e))?;
    zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| bad(&e))
}

struct Saved {
    files: BTreeSet<String>,
    dirs: BTreeSet<String>,
}

/// The names in the backup; one that would leave the project is refused.
fn saved(zip: &Zip) -> Result<Saved, String> {
    let mut out = Saved {
        files: BTreeSet::new(),
        dirs: BTreeSet::new(),
    };
    for name in zip.file_names() {
        let inside = Path::new(name)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !inside {
            return Err(format!("The backup is damaged: it has the path {name}"));
        }
        match name.strip_suffix('/') {
            Some(d) => out.dirs.insert(d.to_string()),
            None => out.files.insert(name.to_string()),
        };
    }
    Ok(out)
}

/// Whether `name` is `folder` or something in it.
fn under(name: &str, folder: &str) -> bool {
    name.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What a restore removes: files and folders added since the backup, never
/// something the backup skipped or would skip today.
fn added(meta: &Meta, saved: &Saved, now: &Tree) -> (Vec<String>, Vec<String>) {
    let skipped = |name: &str| meta.skipped.iter().any(|s| under(name, s));
    let files = now
        .files
        .iter()
        .map(|(n, _)| n)
        .filter(|n| !saved.files.contains(*n) && !skipped(n))
        .cloned()
        .collect();
    let dirs = now
        .dirs
        .iter()
        .filter(|n| !saved.dirs.contains(*n) && !skipped(n))
        .cloned()
        .collect();
    (files, dirs)
}

fn meta_of(backup: &Path) -> Result<Meta, String> {
    read_meta(backup).ok_or_else(|| "The backup can't be read.".to_string())
}

/// The files a restore would remove.
pub fn preview(backup: &Path, root: &Path) -> Result<Vec<String>, String> {
    let saved = saved(&open_zip(backup)?)?;
    if !root.exists() {
        return Ok(Vec::new());
    }
    let now = scan_as(root, &saved.dirs)?;
    Ok(added(&meta_of(backup)?, &saved, &now).0)
}

/// The bytes a restore can write into the project.
pub fn saved_bytes(backup: &Path) -> Result<u64, String> {
    let mut zip = open_zip(backup)?;
    (0..zip.len()).try_fold(0, |sum, i| {
        let f = zip
            .by_index_raw(i)
            .map_err(|e| format!("The backup is damaged: {e}"))?;
        Ok(sum + f.size())
    })
}

/// The first folder on the way to `name` (or the file itself) that is a link.
fn link_on_the_way(root: &Path, name: &str) -> Option<PathBuf> {
    let mut p = root.to_path_buf();
    for part in name.split('/') {
        p.push(part);
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            return Some(p);
        }
    }
    None
}

fn same_content(path: &Path, size: u64, crc: u32) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == size)
        && sum(path).is_ok_and(|s| s == (size, crc))
}

/// A file's size and checksum (the zip's own: CRC-32).
fn sum(path: &Path) -> std::io::Result<(u64, u32)> {
    let mut f = File::open(path)?;
    let mut h = crc32fast::Hasher::new();
    let mut buf = vec![0; 64 * 1024];
    let mut size = 0;
    loop {
        match f.read(&mut buf)? {
            0 => return Ok((size, h.finalize())),
            n => {
                h.update(&buf[..n]);
                size += n as u64;
            }
        }
    }
}

/// Runs a file change; on Windows again for a few seconds while another
/// program (an editor, a virus scanner) has the file open.
fn patient(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        match f() {
            // Access denied, sharing violation, lock violation.
            Err(e)
                if cfg!(windows)
                    && matches!(e.raw_os_error(), Some(5 | 32 | 33))
                    && std::time::Instant::now() < end =>
            {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            r => return r,
        }
    }
}

/// Whether the file may be replaced or removed now: asks Windows for exactly
/// that right, and changes nothing.
#[cfg(windows)]
fn replaceable(path: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    std::fs::OpenOptions::new()
        .access_mode(DELETE)
        .share_mode(7)
        .open(path)
        .map(drop)
}

#[cfg(not(windows))]
fn replaceable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Windows refuses to replace a read-only file.
#[cfg(windows)]
fn clear_read_only(path: &Path) {
    if let Ok(m) = std::fs::metadata(path)
        && m.permissions().readonly()
    {
        let mut p = m.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = std::fs::set_permissions(path, p);
    }
}

#[cfg(not(windows))]
fn clear_read_only(_path: &Path) {}

/// Puts the project's files back. `before` is the backup just made of how the
/// project is now: only what is in it is replaced or removed, so nothing can
/// be lost. Everything is checked and written aside first; an error that
/// begins with [`NOTHING`] means the project is as it was.
pub fn restore_files(backup: &Path, before: &Path, root: &Path) -> Result<Restored, String> {
    let work = root.join(WORK);
    let _ = std::fs::remove_dir_all(&work);
    let r = prepare(backup, before, root, &work)
        .map_err(|e| format!("{NOTHING}: {e}"))
        .and_then(|plan| apply(plan, root, &work));
    let _ = std::fs::remove_dir_all(&work);
    r
}

/// What a restore is about to do. The new content of `write[n]` is in the
/// work folder's file `n`.
struct Plan {
    write: Vec<String>,
    remove: Vec<String>,
    remove_dirs: Vec<String>,
    dirs: BTreeSet<String>,
}

fn prepare(backup: &Path, before: &Path, root: &Path, work: &Path) -> Result<Plan, String> {
    let damaged = |e: std::io::Error| format!("the backup is damaged ({e}).");
    let meta = meta_of(backup)?;
    let mut zip = open_zip(backup)?;
    let saved = saved(&zip)?;
    if let Some(l) = saved
        .files
        .iter()
        .chain(&saved.dirs)
        .find_map(|n| link_on_the_way(root, n))
    {
        return Err(format!(
            "{} is a link now, and locaDev does not write through links. Remove the link first.",
            l.display()
        ));
    }
    let now = scan_as(root, &saved.dirs)?;
    let (remove, remove_dirs) = added(&meta, &saved, &now);
    // By exact name: on Windows `A.php` also opens as `a.php`.
    let here: BTreeSet<&str> = now.files.iter().map(|(n, _)| n.as_str()).collect();

    std::fs::create_dir(work).map_err(|e| format!("cannot make {}: {e}", work.display()))?;
    let mut write = Vec::new();
    // Reading an entry to its end checks its checksum.
    for i in 0..zip.len() {
        let mut f = zip
            .by_index(i)
            .map_err(|e| damaged(std::io::Error::other(e)))?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        if here.contains(name.as_str()) && same_content(&root.join(&name), f.size(), f.crc32()) {
            std::io::copy(&mut f, &mut std::io::sink()).map_err(damaged)?;
            continue;
        }
        let aside = work.join(write.len().to_string());
        let mut to =
            File::create(&aside).map_err(|e| format!("cannot write {}: {e}", aside.display()))?;
        std::io::copy(&mut f, &mut to).map_err(|e| format!("cannot unpack {name}: {e}"))?;
        write.push(name);
    }

    // Last, so as little time as possible passes before the change.
    let kept = contents(before)?;
    let changed = |n: &str| format!("{n} changed while the site was being saved. Try again.");
    let removed: BTreeSet<String> = remove.iter().map(|n| n.to_lowercase()).collect();
    for name in &write {
        let taken = now.skipped.iter().any(|s| under(s, name));
        if taken {
            return Err(format!(
                "{name} is a folder now, with something in it that backups leave out. Move it away first."
            ));
        }
        // A file that came after the list was made.
        if !here.contains(name.as_str())
            && root.join(name).is_file()
            && !removed.contains(&name.to_lowercase())
        {
            return Err(changed(name));
        }
    }
    let replaced = write.iter().filter(|n| here.contains(n.as_str()));
    for name in replaced.chain(&remove) {
        let path = root.join(name);
        let safe = kept
            .get(name)
            .is_some_and(|(size, crc)| same_content(&path, *size, *crc));
        // One that is gone by itself needs no copy.
        if !safe && path.exists() {
            return Err(changed(name));
        }
        if safe {
            patient(|| replaceable(&path)).map_err(|e| {
                format!("{name} can't be replaced now. Close the program that uses it. ({e})")
            })?;
        }
    }
    Ok(Plan {
        write,
        remove,
        remove_dirs,
        dirs: saved.dirs,
    })
}

fn apply(plan: Plan, root: &Path, work: &Path) -> Result<Restored, String> {
    for f in &plan.remove {
        let p = root.join(f);
        clear_read_only(&p);
        match patient(|| std::fs::remove_file(&p)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("cannot remove {}: {e}", p.display()));
            }
            _ => {}
        }
    }
    // Deepest first; one that still holds something skipped stays.
    for d in plan.remove_dirs.iter().rev() {
        let _ = std::fs::remove_dir(root.join(d));
    }
    for d in &plan.dirs {
        let p = root.join(d);
        std::fs::create_dir_all(&p).map_err(|e| format!("cannot make {}: {e}", p.display()))?;
    }
    for (n, name) in plan.write.iter().enumerate() {
        let path = root.join(name);
        clear_read_only(&path);
        patient(|| std::fs::rename(work.join(n.to_string()), &path))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(Restored {
        written: plan.write,
        removed: plan.remove.len(),
    })
}

/// Every file in a backup, with its size and checksum.
fn contents(backup: &Path) -> Result<BTreeMap<String, (u64, u32)>, String> {
    let mut zip = open_zip(backup)?;
    let mut out = BTreeMap::new();
    for i in 0..zip.len() {
        let f = zip
            .by_index_raw(i)
            .map_err(|e| format!("The backup is damaged: {e}"))?;
        out.insert(f.name().to_string(), (f.size(), f.crc32()));
    }
    Ok(out)
}

/// Refuses a database file that is not as it was saved.
pub fn check_db(backup: &Path, meta: &Meta) -> Result<(), String> {
    match (&meta.db, meta.db_sum) {
        (None, _) => Ok(()),
        (Some(_), Some((size, crc))) if same_content(&backup.join(DB), size, crc) => Ok(()),
        _ => Err("the backup's database file is damaged or missing.".into()),
    }
}

/// The "before restore" backup of a restore that did not finish, for as long
/// as that backup is there.
pub fn halfway(dir: &Path) -> Option<String> {
    let id = std::fs::read_to_string(dir.join(HALFWAY)).ok()?;
    find(dir, &id).is_ok().then_some(id)
}

/// Written before a restore changes anything, so it survives a crash.
/// `false`: an earlier restore is still marked, and its backup counts.
pub fn mark_halfway(dir: &Path, id: &str) -> Result<bool, String> {
    if halfway(dir).is_some() {
        return Ok(false);
    }
    std::fs::write(dir.join(HALFWAY), id)
        .map(|()| true)
        .map_err(|e| format!("cannot write in {}: {e}", dir.display()))
}

pub fn clear_halfway(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(HALFWAY));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct T {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        dir: PathBuf,
    }

    fn setup(files: &[(&str, &str)]) -> T {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("shop");
        std::fs::create_dir_all(&root).unwrap();
        let t = T {
            root,
            dir: tmp.path().join("data").join("shop"),
            _tmp: tmp,
        };
        for (f, text) in files {
            t.write(f, text);
        }
        t
    }

    impl T {
        fn write(&self, f: &str, text: &str) {
            let p = self.root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        fn read(&self, f: &str) -> Option<String> {
            std::fs::read_to_string(self.root.join(f)).ok()
        }
        fn back_up(&self) -> PathBuf {
            self.back_up_at("20261225-100000", 1000)
        }
        fn back_up_at(&self, stamp: &str, created: u64) -> PathBuf {
            let tree = scan(&self.root).unwrap();
            let meta = Meta::new("", created, false, None, &self.root);
            let id = create(&self.dir, stamp, &self.root, &tree, meta, |_| Ok(())).unwrap();
            self.dir.join(id)
        }
    }

    impl T {
        /// What the app does: back up how it is now, then restore.
        fn before(&self, backup: &Path, meanwhile: impl FnOnce()) -> Result<PathBuf, String> {
            let tree = scan_for(&self.root, backup)?;
            let meta = Meta::new("", 2000, true, None, &self.root);
            let id = create(&self.dir, "before", &self.root, &tree, meta, |_| {
                meanwhile();
                Ok(())
            })?;
            Ok(self.dir.join(id))
        }
        fn restore(&self, backup: &Path) -> Result<Restored, String> {
            let before = self.before(backup, || ())?;
            restore_files(backup, &before, &self.root)
        }
    }

    fn names(t: &Tree) -> Vec<&str> {
        t.files.iter().map(|(n, _)| n.as_str()).collect()
    }

    #[test]
    fn only_what_can_be_installed_again_is_skipped() {
        let t = setup(&[
            ("composer.json", "{}"),
            ("vendor/autoload.php", "v"),
            ("package.json", "{}"),
            ("node_modules/a/index.js", "n"),
            (".git/HEAD", "ref"),
            (".env", "A=1"),
            ("plugins/seo/vendor/lib.php", "own"),
            ("legacy/node_modules/x.js", "no package.json beside it"),
        ]);
        let tree = scan(&t.root).unwrap();
        assert_eq!(
            names(&tree),
            [
                ".env",
                "composer.json",
                "legacy/node_modules/x.js",
                "package.json",
                "plugins/seo/vendor/lib.php"
            ]
        );
        assert_eq!(tree.skipped, [".git", "node_modules", "vendor"]);
    }

    #[test]
    fn a_vendor_without_composer_json_is_saved() {
        let t = setup(&[("vendor/lib.php", "by hand")]);
        assert_eq!(names(&scan(&t.root).unwrap()), ["vendor/lib.php"]);
    }

    #[test]
    fn a_restore_puts_every_file_back_and_removes_newer_ones() {
        let t = setup(&[
            ("index.php", "old"),
            ("app/keep.php", "same"),
            ("app/gone.php", "deleted later"),
            ("logo.bin", "x\0y"),
        ]);
        std::fs::create_dir(t.root.join("empty")).unwrap();
        let b = t.back_up();
        t.write("index.php", "broken");
        t.write("new/deep/file.php", "n");
        std::fs::remove_file(t.root.join("app/gone.php")).unwrap();
        std::fs::remove_dir(t.root.join("empty")).unwrap();
        assert_eq!(preview(&b, &t.root).unwrap(), ["new/deep/file.php"]);
        let r = t.restore(&b).unwrap();
        assert_eq!((r.written.len(), r.removed), (2, 1));
        assert_eq!(t.read("index.php").as_deref(), Some("old"));
        assert_eq!(t.read("app/gone.php").as_deref(), Some("deleted later"));
        assert_eq!(t.read("logo.bin").as_deref(), Some("x\0y"));
        assert!(!t.root.join("new").exists(), "its empty folder goes too");
        assert!(t.root.join("empty").is_dir());
        assert!(preview(&b, &t.root).unwrap().is_empty());
    }

    #[test]
    fn a_damaged_backup_changes_nothing() {
        let t = setup(&[("a.php", "a"), ("b.php", &"some text ".repeat(500))]);
        let b = t.back_up();
        t.write("a.php", "changed");
        t.write("new.php", "new");
        let zip = b.join(FILES);
        let good = std::fs::read(&zip).unwrap();
        // One byte of b.php's data, and a cut file.
        let mut bad = good.clone();
        let at = good.windows(5).position(|w| w == b"b.php").unwrap() + 40;
        bad[at] ^= 0xff;
        for bytes in [&bad[..], &good[..good.len() / 2]] {
            std::fs::write(&zip, bytes).unwrap();
            assert!(t.restore(&b).is_err());
            assert_eq!(t.read("a.php").as_deref(), Some("changed"));
            assert!(t.root.join("new.php").exists());
        }
    }

    #[test]
    fn what_was_skipped_then_or_now_is_never_removed() {
        let t = setup(&[
            ("composer.json", "{}"),
            ("vendor/autoload.php", "v"),
            (".git/HEAD", "ref"),
        ]);
        let b = t.back_up();
        std::fs::remove_file(t.root.join("composer.json")).unwrap();
        t.write("package.json", "{}");
        t.write("node_modules/a.js", "n");
        t.write(".git/new-commit", "c");
        assert_eq!(preview(&b, &t.root).unwrap(), ["package.json"]);
        t.restore(&b).unwrap();
        for f in ["composer.json", "vendor/autoload.php", ".git/new-commit"] {
            assert!(t.root.join(f).exists(), "{f}");
        }
        assert!(t.root.join("node_modules/a.js").exists());
    }

    #[test]
    fn a_file_that_became_a_folder_and_the_reverse_go_back() {
        let t = setup(&[("one", "file"), ("two/in.txt", "folder")]);
        let b = t.back_up();
        std::fs::remove_file(t.root.join("one")).unwrap();
        std::fs::remove_dir_all(t.root.join("two")).unwrap();
        t.write("one/now.txt", "folder");
        t.write("two", "file");
        t.restore(&b).unwrap();
        assert_eq!(t.read("one").as_deref(), Some("file"));
        assert_eq!(t.read("two/in.txt").as_deref(), Some("folder"));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed_and_nothing_is_written_through_one() {
        let t = setup(&[("public/index.php", "i"), ("storage/a.txt", "a")]);
        let out = t._tmp.path().join("outside");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("mine.txt"), "mine").unwrap();
        std::os::unix::fs::symlink(&out, t.root.join("public/link")).unwrap();
        let b = t.back_up();
        assert_eq!(
            names(&scan(&t.root).unwrap()),
            ["public/index.php", "storage/a.txt"]
        );
        t.restore(&b).unwrap();
        assert!(t.root.join("public/link/mine.txt").exists());
        // `storage` is a link now: refused before anything changes.
        std::fs::remove_dir_all(t.root.join("storage")).unwrap();
        std::os::unix::fs::symlink(&out, t.root.join("storage")).unwrap();
        t.write("new.php", "new");
        let e = t.restore(&b).unwrap_err();
        assert!(e.contains("storage"), "{e}");
        assert!(!out.join("a.txt").exists());
        assert!(t.root.join("new.php").exists());
    }

    #[test]
    fn a_failed_database_dump_leaves_no_backup() {
        let t = setup(&[("a.php", "a")]);
        let tree = scan(&t.root).unwrap();
        let meta = Meta::new("", 1, false, Some("shop".into()), &t.root);
        let e = create(&t.dir, "s", &t.root, &tree, meta, |_| Err("no".into())).unwrap_err();
        assert_eq!(e, "no");
        assert!(list(&t.dir, 1).is_empty());
        assert_eq!(std::fs::read_dir(&t.dir).unwrap().count(), 0);
    }

    #[test]
    fn the_list_is_newest_first_with_the_days_left() {
        let t = setup(&[("a.php", "a")]);
        t.back_up_at("20261225-100000", 1000);
        let same = t.back_up_at("20261225-100000", 1000);
        assert!(same.ends_with("20261225-100000-2"), "never written over");
        t.back_up_at("20261226-100000", 1000 + DAY);
        std::fs::create_dir(t.dir.join("junk")).unwrap();
        let l = list(&t.dir, 1000 + DAY);
        let ids: Vec<_> = l.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            ["20261226-100000", "20261225-100000-2", "20261225-100000"]
        );
        assert_eq!(l[0].days_left, Some(7));
        assert_eq!(l[1].days_left, Some(6));
        assert!(l[0].size > 0);
    }

    #[test]
    fn old_backups_go_after_a_week_unless_kept() {
        let t = setup(&[("a.php", "a")]);
        t.back_up_at("1", 0);
        t.back_up_at("2", 0);
        t.back_up_at("3", DAY);
        keep(&t.dir, "2").unwrap();
        std::fs::create_dir(t.dir.join("4.part")).unwrap();
        prune(&t.dir, 7 * DAY - 1);
        assert_eq!(list(&t.dir, 0).len(), 3, "not a second early");
        assert!(!t.dir.join("4.part").exists(), "an unfinished one goes");
        prune(&t.dir, 7 * DAY);
        let l = list(&t.dir, 7 * DAY);
        let ids: Vec<_> = l.iter().map(|b| (b.id.as_str(), b.days_left)).collect();
        assert_eq!(ids, [("3", Some(1)), ("2", None)]);
    }

    #[test]
    fn only_an_id_from_the_list_is_found() {
        let t = setup(&[("a.php", "a")]);
        t.back_up_at("20261225-100000", 1);
        assert!(find(&t.dir, "20261225-100000").is_ok());
        for bad in ["", ".", "..", "../shop", "20261225-100001", "C:x"] {
            assert!(find(&t.dir, bad).is_err(), "{bad}");
            assert!(delete(&t.dir, bad).is_err(), "{bad}");
        }
        delete(&t.dir, "20261225-100000").unwrap();
        assert!(list(&t.dir, 1).is_empty());
    }

    #[test]
    fn a_backup_of_another_folder_is_refused() {
        let t = setup(&[("a.php", "a")]);
        t.back_up_at("1", 1);
        let b = &list(&t.dir, 1)[0];
        assert!(check_folder(&b.meta, &t.root).is_ok());
        let e = check_folder(&b.meta, &t._tmp.path().join("other")).unwrap_err();
        assert!(e.contains("shop"), "{e}");
    }

    #[test]
    fn a_full_disk_is_refused_with_what_is_needed() {
        assert!(check_space(100 * MB, Some(600 * MB)).is_ok());
        let e = check_space(100 * MB, Some(599 * MB)).unwrap_err();
        assert!(e.contains("600 MB"), "{e}");
        assert!(check_space(100 * MB, None).is_ok(), "unknown: tried");
    }

    #[test]
    fn what_changes_while_the_safety_backup_is_made_is_never_lost() {
        let t = setup(&[("a.php", "a"), ("b.php", "b")]);
        let b = t.back_up();
        t.write("a.php", "mine 1");
        // Added after the list of files was made.
        let before = t.before(&b, || t.write("mine.php", "new")).unwrap();
        let e = restore_files(&b, &before, &t.root).unwrap_err();
        assert!(e.starts_with(NOTHING) && e.contains("mine.php"), "{e}");
        assert_eq!(t.read("mine.php").as_deref(), Some("new"));
        assert_eq!(t.read("a.php").as_deref(), Some("mine 1"));
        // Changed after it was saved.
        let before = t.before(&b, || ()).unwrap();
        t.write("a.php", "mine 2");
        let e = restore_files(&b, &before, &t.root).unwrap_err();
        assert!(e.starts_with(NOTHING) && e.contains("a.php"), "{e}");
        assert_eq!(t.read("a.php").as_deref(), Some("mine 2"));
        assert!(!t.root.join(WORK).exists(), "nothing left behind");
    }

    #[test]
    fn a_vendor_that_was_saved_goes_back_whole_and_can_be_undone() {
        let t = setup(&[("vendor/x.php", "old")]);
        let b = t.back_up();
        t.write("composer.json", "{}");
        t.write("vendor/x.php", "patched");
        t.write("vendor/autoload.php", "new");
        assert_eq!(
            preview(&b, &t.root).unwrap(),
            ["composer.json", "vendor/autoload.php"]
        );
        let before = t.before(&b, || ()).unwrap();
        restore_files(&b, &before, &t.root).unwrap();
        assert_eq!(t.read("vendor/x.php").as_deref(), Some("old"));
        assert!(!t.root.join("vendor/autoload.php").exists());
        t.restore(&before).unwrap();
        assert_eq!(t.read("vendor/x.php").as_deref(), Some("patched"));
        assert_eq!(t.read("vendor/autoload.php").as_deref(), Some("new"));
    }

    #[test]
    fn a_very_long_file_name_goes_back() {
        let name = "n".repeat(250);
        let t = setup(&[(&name, "old")]);
        let b = t.back_up();
        t.write(&name, "new");
        t.restore(&b).unwrap();
        assert_eq!(t.read(&name).as_deref(), Some("old"));
    }

    #[test]
    fn a_file_whose_place_holds_something_not_saved_is_refused_first() {
        let t = setup(&[("lib", "a file")]);
        let b = t.back_up();
        std::fs::remove_file(t.root.join("lib")).unwrap();
        t.write("lib/.git/HEAD", "ref");
        t.write("new.php", "new");
        let e = t.restore(&b).unwrap_err();
        assert!(e.starts_with(NOTHING) && e.contains("lib"), "{e}");
        assert!(t.root.join("new.php").exists());
    }

    #[test]
    fn a_deleted_project_folder_comes_back() {
        let t = setup(&[("app/a.php", "a")]);
        let b = t.back_up();
        std::fs::remove_dir_all(&t.root).unwrap();
        assert!(preview(&b, &t.root).unwrap().is_empty());
        std::fs::create_dir(&t.root).unwrap();
        t.restore(&b).unwrap();
        assert_eq!(t.read("app/a.php").as_deref(), Some("a"));
    }

    #[test]
    fn a_damaged_database_file_is_seen() {
        let t = setup(&[("a.php", "a")]);
        let tree = scan(&t.root).unwrap();
        let meta = Meta::new("", 1, false, Some("shop".into()), &t.root);
        let id = create(&t.dir, "s", &t.root, &tree, meta, |p| {
            std::fs::write(p.join(DB), "INSERT 1;\nINSERT 2;").map_err(|e| e.to_string())
        })
        .unwrap();
        let b = t.dir.join(id);
        let meta = read_meta(&b).unwrap();
        assert!(check_db(&b, &meta).is_ok());
        std::fs::write(b.join(DB), "INSERT 1;\n").unwrap();
        assert!(check_db(&b, &meta).is_err());
    }

    #[test]
    fn a_halfway_restore_is_remembered_with_its_first_safety_backup() {
        let t = setup(&[("a.php", "a")]);
        assert_eq!(halfway(&t.dir), None);
        t.back_up_at("1", 1);
        t.back_up_at("2", 2);
        assert!(mark_halfway(&t.dir, "1").unwrap());
        assert!(!mark_halfway(&t.dir, "2").unwrap(), "the first one counts");
        assert_eq!(halfway(&t.dir).as_deref(), Some("1"));
        assert_eq!(list(&t.dir, 2).len(), 2, "the mark is not a backup");
        delete(&t.dir, "1").unwrap();
        assert_eq!(halfway(&t.dir), None, "gone with its backup");
        assert!(mark_halfway(&t.dir, "2").unwrap());
        clear_halfway(&t.dir);
        assert_eq!(halfway(&t.dir), None);
    }
}
