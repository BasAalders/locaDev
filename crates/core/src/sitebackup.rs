//! Site backups: a project's files and database in
//! `<data>\site-backups\<site>\<stamp>\` (`files.zip`, `db.sql`,
//! `backup.json`), for a week unless kept. A restore puts every file back
//! and removes the ones added since; what a backup skips is never touched.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;

pub const FILES: &str = "files.zip";
pub const DB: &str = "db.sql";
const META: &str = "backup.json";
const TMP: &str = ".locadev-tmp";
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
    let mut out = Tree::default();
    walk(root, "", &mut out)?;
    out.files.sort();
    out.dirs.sort();
    out.skipped.sort();
    Ok(out)
}

fn walk(dir: &Path, prefix: &str, out: &mut Tree) -> Result<(), String> {
    let fail = |p: &Path, e: std::io::Error| format!("cannot read {}: {e}", p.display());
    for entry in std::fs::read_dir(dir).map_err(|e| fail(dir, e))? {
        let entry = entry.map_err(|e| fail(dir, e))?;
        let path = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(format!("{} has a name that can't be saved", path.display()));
        };
        let rel = format!("{prefix}{name}");
        let kind = match entry.file_type() {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(fail(&path, e)),
        };
        if kind.is_symlink() || skips(dir, prefix.is_empty(), name) {
            out.skipped.push(rel);
        } else if kind.is_dir() {
            walk(&path, &format!("{rel}/"), out)?;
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
/// there is one already. `dump` writes the database to the path it gets
/// (called when `meta.db` is set). A failure leaves nothing behind.
pub fn create(
    dir: &Path,
    stamp: &str,
    root: &Path,
    tree: &Tree,
    mut meta: Meta,
    dump: impl FnOnce(&Path) -> Result<(), String>,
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
        if meta.db.is_some() {
            dump(&part.join(DB))?;
        }
        write_zip(&part.join(FILES), root, tree)?;
        write_meta(&part, &meta)?;
        std::fs::rename(&part, dir.join(&id)).map_err(|e| format!("cannot save the backup: {e}"))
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

/// What a restore removes: files and folders added since the backup, never
/// something the backup skipped or would skip today.
fn added(meta: &Meta, saved: &Saved, now: &Tree) -> (Vec<String>, Vec<String>) {
    let skipped = |name: &str| {
        meta.skipped.iter().any(|s| {
            name.strip_prefix(s.as_str())
                .is_some_and(|r| r.is_empty() || r.starts_with('/'))
        })
    };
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
    Ok(added(&meta_of(backup)?, &saved, &scan(root)?).0)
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
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    if !f.metadata().is_ok_and(|m| m.is_file() && m.len() == size) {
        return false;
    }
    let mut h = crc32fast::Hasher::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => return h.finalize() == crc,
            Ok(n) => h.update(&buf[..n]),
            Err(_) => return false,
        }
    }
}

/// Puts the project's files back: checks the whole backup first, removes
/// what was added since, then writes every file that is different.
pub fn restore_files(backup: &Path, root: &Path) -> Result<Restored, String> {
    let meta = meta_of(backup)?;
    let mut zip = open_zip(backup)?;
    let saved = saved(&zip)?;
    // Reading an entry to its end checks its checksum.
    for i in 0..zip.len() {
        zip.by_index(i)
            .map_err(std::io::Error::other)
            .and_then(|mut f| std::io::copy(&mut f, &mut std::io::sink()))
            .map_err(|e| format!("Nothing was changed: the backup is damaged ({e})."))?;
    }
    if let Some(l) = saved
        .files
        .iter()
        .chain(&saved.dirs)
        .find_map(|n| link_on_the_way(root, n))
    {
        return Err(format!(
            "Nothing was changed: {} is a link now, and locaDev does not write through links. Remove the link first.",
            l.display()
        ));
    }
    let (files, dirs) = added(&meta, &saved, &scan(root)?);
    for f in &files {
        let p = root.join(f);
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("cannot remove {}: {e}", p.display()));
            }
            _ => {}
        }
    }
    // Deepest first; one that still holds something skipped stays.
    for d in dirs.iter().rev() {
        let _ = std::fs::remove_dir(root.join(d));
    }
    for d in &saved.dirs {
        let p = root.join(d);
        std::fs::create_dir_all(&p).map_err(|e| format!("cannot make {}: {e}", p.display()))?;
    }
    let mut out = Restored {
        written: Vec::new(),
        removed: files.len(),
    };
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let path = root.join(&name);
        if same_content(&path, f.size(), f.crc32()) {
            continue;
        }
        let mut tmp = path.as_os_str().to_os_string();
        tmp.push(TMP);
        let tmp = PathBuf::from(tmp);
        let r = File::create(&tmp)
            .and_then(|mut to| std::io::copy(&mut f, &mut to))
            .and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = r {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("cannot write {}: {e}", path.display()));
        }
        out.written.push(name);
    }
    Ok(out)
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
        let r = restore_files(&b, &t.root).unwrap();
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
            assert!(restore_files(&b, &t.root).is_err());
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
        restore_files(&b, &t.root).unwrap();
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
        restore_files(&b, &t.root).unwrap();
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
        restore_files(&b, &t.root).unwrap();
        assert!(t.root.join("public/link/mine.txt").exists());
        // `storage` is a link now: refused before anything changes.
        std::fs::remove_dir_all(t.root.join("storage")).unwrap();
        std::os::unix::fs::symlink(&out, t.root.join("storage")).unwrap();
        t.write("new.php", "new");
        let e = restore_files(&b, &t.root).unwrap_err();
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
}
