//! The PATH switch (design §6.7, §6.14): which folders on PATH hold PHP,
//! Composer or Node, the new PATH values, and the snapshot Restore uses.
//! Plain strings in and out; the registry is in `src-tauri/src/sys/env_path.rs`.

use crate::paths::DataDirs;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Php,
    Composer,
    Node,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Found {
    /// As written on PATH (`%SystemDrive%\php`).
    pub entry: String,
    /// Expanded.
    pub dir: PathBuf,
    pub tools: Vec<Tool>,
    /// On the system PATH (which wins over the user PATH).
    pub system: bool,
    /// Other programs in the folder, which a system PATH fix hides too.
    pub others: usize,
}

/// A registry PATH value: missing (`None`), and `REG_EXPAND_SZ` or `REG_SZ`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RegValue {
    pub value: Option<String>,
    pub expand: bool,
}

/// Both PATHs before the switch, and what the switch wrote to the user PATH.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub taken: u64,
    pub user: RegValue,
    pub system: RegValue,
    pub user_written: String,
}

/// PATH's entries, as written; empty ones dropped.
pub fn split(path: &str) -> Vec<String> {
    path.split(';')
        .filter(|e| !e.trim().is_empty())
        .map(str::to_string)
        .collect()
}

fn norm(dir: &str) -> String {
    dir.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// The same folder, as Windows sees it: case and a trailing `\` ignored.
pub fn same_dir(a: &str, b: &str) -> bool {
    norm(a) == norm(b)
}

/// `%NAME%` replaced by its value; unknown names stay as written.
pub fn expand(entry: &str, var: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = entry;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match var(&after[..end]) {
                Some(v) => {
                    out.push_str(&rest[..start]);
                    out.push_str(&v);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push_str(&rest[..start + 1 + end]);
                    rest = &after[end..];
                }
            },
            _ => break,
        }
    }
    out.push_str(rest);
    out
}

fn file_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

const TOOL_FILES: [&str; 5] = [
    "php.exe",
    "composer.bat",
    "composer.phar",
    "composer",
    "node.exe",
];

/// PHP, Composer and Node in `dir`.
pub fn tools_in(dir: &Path) -> Vec<Tool> {
    let names = file_names(dir);
    let has = |f: &str| names.iter().any(|n| n == f);
    let mut tools = Vec::new();
    if has("php.exe") {
        tools.push(Tool::Php);
    }
    if has("composer.bat") || has("composer.phar") || has("composer") {
        tools.push(Tool::Composer);
    }
    if has("node.exe") {
        tools.push(Tool::Node);
    }
    tools
}

/// Other programs (`.exe`, `.bat`, `.cmd`) in `dir`.
pub fn others_in(dir: &Path) -> usize {
    file_names(dir)
        .iter()
        .filter(|n| !TOOL_FILES.contains(&n.as_str()))
        .filter(|n| n.ends_with(".exe") || n.ends_with(".bat") || n.ends_with(".cmd"))
        .count()
}

fn under(dir: &str, root: &str) -> bool {
    let (d, r) = (norm(dir), norm(root));
    !r.is_empty() && (d == r || d.starts_with(&format!("{r}\\")))
}

/// The folders on PATH that hold PHP, Composer or Node: system entries
/// first (they win), then the user's. Folders under `own_root` (locaDev's
/// own) are left out; an empty `own_root` leaves nothing out.
pub fn scan(
    user: &[String],
    system: &[String],
    var: &dyn Fn(&str) -> Option<String>,
    own_root: &Path,
) -> Vec<Found> {
    let root = own_root.to_string_lossy();
    let mut found: Vec<Found> = Vec::new();
    let entries = system
        .iter()
        .map(|e| (e, true))
        .chain(user.iter().map(|e| (e, false)));
    for (entry, system) in entries {
        let dir = expand(entry, var);
        if under(&dir, &root)
            || found
                .iter()
                .any(|f| same_dir(&f.dir.to_string_lossy(), &dir))
        {
            continue;
        }
        let path = PathBuf::from(&dir);
        let tools = tools_in(&path);
        if tools.is_empty() {
            continue;
        }
        found.push(Found {
            entry: entry.clone(),
            others: others_in(&path),
            dir: path,
            tools,
            system,
        });
    }
    found
}

/// The user PATH with `bin` first (once); every other entry kept as written.
pub fn user_path_on(old: Option<&str>, bin: &str) -> String {
    std::iter::once(bin.to_string())
        .chain(
            split(old.unwrap_or(""))
                .into_iter()
                .filter(|e| !same_dir(e, bin)),
        )
        .collect::<Vec<_>>()
        .join(";")
}

/// The system PATH without the entries in `remove`; the rest exactly as it was.
pub fn system_path_without(old: &str, remove: &[String]) -> String {
    old.split(';')
        .filter(|e| e.trim().is_empty() || !remove.iter().any(|r| same_dir(e, r)))
        .collect::<Vec<_>>()
        .join(";")
}

fn plain_name(name: &str) -> bool {
    name.strip_suffix(".json").is_some_and(|stem| {
        !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit() || b == b'-')
    })
}

/// Saves the snapshot as `path-backups\<taken>.json` (`<taken>-<n>.json`
/// when that exists: a snapshot is never overwritten). Returns the file name.
pub fn save_snapshot(dirs: &DataDirs, s: &Snapshot) -> Result<String> {
    let folder = dirs.path_backups();
    std::fs::create_dir_all(&folder)?;
    let text = serde_json::to_string_pretty(s)?;
    for n in 0.. {
        let name = if n == 0 {
            format!("{}.json", s.taken)
        } else {
            format!("{}-{n}.json", s.taken)
        };
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(&name));
        match file {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(text.as_bytes())?;
                f.sync_all()?;
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!()
}

pub fn load_snapshot(dirs: &DataDirs, name: &str) -> Result<Snapshot> {
    if !plain_name(name) {
        bail!("{name} is not a PATH snapshot name; nothing was changed");
    }
    let file = dirs.path_backups().join(name);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("the saved PATH (path-backups\\{name}) is gone; nothing was changed")
        }
        Err(e) => bail!(
            "the saved PATH (path-backups\\{name}) could not be read ({e}); nothing was changed"
        ),
    };
    serde_json::from_str(&text).map_err(|e| {
        anyhow::anyhow!(
            "the saved PATH (path-backups\\{name}) is damaged ({e}); nothing was changed"
        )
    })
}

/// Entries the owner added to the user PATH since the switch: Restore puts
/// the old value back, so these go.
pub fn lost_on_restore(s: &Snapshot, current_user: &str, bin: &str) -> Vec<String> {
    let before = split(s.user.value.as_deref().unwrap_or(""));
    split(current_user)
        .into_iter()
        .filter(|e| !same_dir(e, bin) && !before.iter().any(|b| same_dir(b, e)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(name: &str) -> Option<String> {
        match name.to_ascii_uppercase().as_str() {
            "SYSTEMROOT" => Some(r"C:\Windows".into()),
            "LOCALAPPDATA" => Some(r"C:\Users\me\AppData\Local".into()),
            _ => None,
        }
    }

    #[test]
    fn split_and_same_dir() {
        assert_eq!(split(r"C:\a;;C:\b\;"), [r"C:\a", r"C:\b\"]);
        assert!(split("").is_empty());
        assert!(same_dir(r"C:\PHP\", r"c:\php"));
        assert!(same_dir("C:/php", r"C:\php"));
        assert!(!same_dir(r"C:\php", r"C:\php8"));
    }

    #[test]
    fn expand_known_and_unknown() {
        assert_eq!(
            expand(r"%SystemRoot%\system32", &vars),
            r"C:\Windows\system32"
        );
        assert_eq!(expand(r"%NOPE%\x", &vars), r"%NOPE%\x");
        assert_eq!(expand(r"100%", &vars), r"100%");
        assert_eq!(
            expand(r"%LOCALAPPDATA%\a;%systemroot%", &vars),
            r"C:\Users\me\AppData\Local\a;C:\Windows"
        );
    }

    #[test]
    fn user_on_puts_bin_first_once() {
        let bin = r"C:\Users\me\AppData\Local\locaDev\bin";
        let old = r"C:\a;%USERPROFILE%\b;C:\Users\me\AppData\Local\locaDev\BIN\;C:\c";
        assert_eq!(
            user_path_on(Some(old), bin),
            format!(r"{bin};C:\a;%USERPROFILE%\b;C:\c")
        );
    }

    #[test]
    fn user_on_from_missing_value() {
        assert_eq!(user_path_on(None, r"C:\l\bin"), r"C:\l\bin");
        assert_eq!(user_path_on(Some(""), r"C:\l\bin"), r"C:\l\bin");
    }

    #[test]
    fn system_without_keeps_others_exactly() {
        let old = r"%SystemRoot%\system32;;C:\php\;C:\Program Files\Git\cmd;C:\xampp\php";
        assert_eq!(
            system_path_without(old, &[r"C:\PHP".into(), r"c:\xampp\php\".into()]),
            r"%SystemRoot%\system32;;C:\Program Files\Git\cmd"
        );
        assert_eq!(system_path_without(old, &[]), old);
    }

    #[test]
    fn scan_marks_tools_and_skips_own_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let php = tmp.path().join("php");
        let node = tmp.path().join("node");
        let own = tmp.path().join("locaDev");
        let none = tmp.path().join("empty");
        for d in [&php, &node, &own.join("bin"), &none] {
            std::fs::create_dir_all(d).unwrap();
        }
        for f in ["php.exe", "composer.bat", "git.exe", "readme.txt", "x.cmd"] {
            std::fs::write(php.join(f), "").unwrap();
        }
        std::fs::write(node.join("node.exe"), "").unwrap();
        std::fs::write(own.join("bin").join("php.exe"), "").unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let found = scan(
            &[
                s(&node),
                s(&own.join("bin")),
                s(&none),
                s(&tmp.path().join("gone")),
            ],
            &[s(&php)],
            &vars,
            &own,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].dir, php);
        assert!(found[0].system);
        assert_eq!(found[0].tools, [Tool::Php, Tool::Composer]);
        assert_eq!(found[0].others, 2);
        assert_eq!(found[1].dir, node);
        assert!(!found[1].system);
        assert_eq!(found[1].tools, [Tool::Node]);
        assert_eq!(found[1].others, 0);
        // An empty own root skips nothing.
        let all = scan(&[s(&own.join("bin"))], &[], &vars, Path::new(""));
        assert_eq!(all.len(), 1);
    }

    fn snap(taken: u64) -> Snapshot {
        Snapshot {
            taken,
            user: RegValue {
                value: Some(r"C:\a".into()),
                expand: true,
            },
            system: RegValue {
                value: None,
                expand: false,
            },
            user_written: r"C:\l\bin;C:\a".into(),
        }
    }

    #[test]
    fn snapshot_never_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        let a = save_snapshot(&d, &snap(100)).unwrap();
        let mut second = snap(100);
        second.user.value = Some("other".into());
        let b = save_snapshot(&d, &second).unwrap();
        assert_eq!(a, "100.json");
        assert_ne!(a, b);
        assert_eq!(load_snapshot(&d, &a).unwrap(), snap(100));
        assert_eq!(load_snapshot(&d, &b).unwrap(), second);
    }

    #[test]
    fn missing_snapshot_is_a_clear_error() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        let e = load_snapshot(&d, "100.json").unwrap_err().to_string();
        assert!(
            e.contains(r"path-backups\100.json") && e.contains("nothing was changed"),
            "{e}"
        );
        assert!(load_snapshot(&d, r"..\config.json").is_err());
        assert!(load_snapshot(&d, "../config.json").is_err());
    }

    #[test]
    fn lost_on_restore_lists_new_entries() {
        let s = snap(1);
        let lost = lost_on_restore(&s, r"C:\l\bin;C:\A\;C:\new;C:\other", r"C:\l\bin");
        assert_eq!(lost, [r"C:\new", r"C:\other"]);
        assert!(lost_on_restore(&s, r"C:\l\bin;C:\a", r"C:\l\bin").is_empty());
    }

    #[test]
    fn old_config_without_path_switch_loads() {
        let c: crate::config::Config =
            serde_json::from_str(r#"{"sites":[],"settings":{"default_php":"8.3"}}"#).unwrap();
        assert_eq!(c.settings.path_switch, None);
        assert_eq!(c.settings.default_php, "8.3");
    }
}
