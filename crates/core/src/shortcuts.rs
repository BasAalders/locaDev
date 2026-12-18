//! "Open terminal here" and "Open in PhpStorm" (design §5.2, §6.7): what the
//! terminal's environment is, and where PhpStorm is installed.

use crate::paths::DataDirs;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The terminal sees the same tools as the site's dev processes: the site's
/// PHP, the app's Node and Composer first on PATH, the app's own `php.ini`.
/// Once the PATH shims are in place, `bin\` comes before all of them, so
/// `php` follows the folder the owner moves to (design §6.14).
pub fn terminal_env(dirs: &DataDirs, php: &str, base_path: &OsStr) -> Vec<(String, String)> {
    let mut env = crate::devscript::run_env(dirs, php, base_path);
    if crate::shims::ready(dirs)
        && let Some((_, path)) = env.iter_mut().find(|(k, _)| k == "PATH")
    {
        let all: Vec<PathBuf> = std::iter::once(dirs.bin())
            .chain(std::env::split_paths(path.as_str()))
            .collect();
        if let Ok(joined) = std::env::join_paths(all) {
            *path = joined.to_string_lossy().into_owned();
        }
    }
    env
}

/// `cmd.exe` by its full path (`SystemRoot`'s System32), so a `cmd.exe` in a
/// folder on the terminal's PATH can never be the one started.
pub fn terminal_program(system_root: Option<&OsStr>) -> PathBuf {
    let root = system_root
        .filter(|r| !r.is_empty())
        .unwrap_or(OsStr::new("C:\\Windows"));
    Path::new(root).join("System32").join("cmd.exe")
}

/// `phpstorm64.exe`, looked for in JetBrains Toolbox 2's folder, Toolbox 1's
/// folder, then Program Files; the first place with one wins, and in a place
/// the highest version.
pub fn find_phpstorm(local_app_data: &Path, program_files: &Path) -> Option<PathBuf> {
    let toolbox2 = folders(&local_app_data.join("Programs"), "PhpStorm");
    let toolbox1 = folders(
        &local_app_data.join("JetBrains/Toolbox/apps/PhpStorm"),
        "ch-",
    )
    .into_iter()
    .flat_map(|ch| folders(&ch, ""))
    .collect();
    let program_files = folders(&program_files.join("JetBrains"), "PhpStorm");
    [toolbox2, toolbox1, program_files]
        .into_iter()
        .find_map(newest_exe)
}

/// The folders in `dir` whose name starts with `prefix`.
fn folders(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect()
}

/// `bin\phpstorm64.exe` of the folder with the highest version in its name.
fn newest_exe(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .map(|d| d.join("bin").join("phpstorm64.exe"))
        .filter(|exe| exe.is_file())
        .max_by_key(|exe| version_key(exe))
}

/// The numbers in an install folder's name: "PhpStorm 2025.10" → [2025, 10].
fn version_key(exe: &Path) -> Vec<u64> {
    let name = exe
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(p: &Path) -> PathBuf {
        let f = p.join("bin").join("phpstorm64.exe");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "").unwrap();
        f
    }

    #[test]
    fn terminal_puts_bin_first_when_shims_ready() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let base = std::ffi::OsString::from("/usr/bin");
        let path =
            |env: Vec<(String, String)>| env.into_iter().find(|(k, _)| k == "PATH").unwrap().1;
        let first = |p: String| std::env::split_paths(&p).next().unwrap();
        assert_eq!(first(path(terminal_env(&d, "8.4", &base))), d.tool("node"));
        for n in ["php.exe", "node.exe", "shims.json"] {
            std::fs::create_dir_all(d.bin()).unwrap();
            std::fs::write(d.bin().join(n), "").unwrap();
        }
        let env = terminal_env(&d, "8.4", &base);
        let p = path(env.clone());
        let all: Vec<_> = std::env::split_paths(&p).collect();
        assert_eq!(all[0], d.bin());
        assert_eq!(all[1], d.tool("node"));
        assert_eq!(all.last().unwrap(), &PathBuf::from("/usr/bin"));
        assert!(env.iter().any(|(k, _)| k == "PHPRC"));
    }

    #[test]
    fn phpstorm_from_toolbox_2_wins_and_the_newest_version_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("local");
        let pf = dir.path().join("pf");
        let toolbox2 = exe(&local.join("Programs").join("PhpStorm"));
        exe(&pf.join("JetBrains").join("PhpStorm 2025.9"));
        assert_eq!(find_phpstorm(&local, &pf), Some(toolbox2));

        let only_pf = dir.path().join("none");
        let newest = exe(&pf.join("JetBrains").join("PhpStorm 2025.10"));
        assert_eq!(find_phpstorm(&only_pf, &pf), Some(newest));
    }

    #[test]
    fn phpstorm_from_toolbox_1_takes_the_newest_build() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("JetBrains/Toolbox/apps/PhpStorm/ch-0");
        exe(&apps.join("251.23774.466"));
        let newest = exe(&apps.join("252.1000.1"));
        assert_eq!(
            find_phpstorm(dir.path(), &dir.path().join("pf")),
            Some(newest)
        );
    }

    #[test]
    fn phpstorm_missing_is_none() {
        let dir = tempfile::tempdir().unwrap();
        // A folder without the exe does not count.
        std::fs::create_dir_all(dir.path().join("Programs/PhpStorm/bin")).unwrap();
        assert_eq!(find_phpstorm(dir.path(), dir.path()), None);
    }

    #[test]
    fn terminal_env_puts_the_sites_php_first_with_composer() {
        let d = DataDirs::new("/data".into());
        let env = terminal_env(&d, "8.3", OsStr::new("/usr/bin"));
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let parts: Vec<PathBuf> = std::env::split_paths(&get("PATH").unwrap()).collect();
        assert_eq!(
            parts,
            [
                d.tool("node"),
                d.php("8.3"),
                d.tool("composer"),
                PathBuf::from("/usr/bin")
            ]
        );
        assert_eq!(get("PHPRC").unwrap(), d.php("8.3").to_string_lossy());
    }

    #[test]
    fn the_terminal_is_cmd_from_system32_not_from_path() {
        assert_eq!(
            terminal_program(Some(OsStr::new("D:\\Win"))),
            Path::new("D:\\Win").join("System32").join("cmd.exe")
        );
        assert_eq!(
            terminal_program(None),
            Path::new("C:\\Windows").join("System32").join("cmd.exe")
        );
        assert_eq!(
            terminal_program(Some(OsStr::new(""))),
            Path::new("C:\\Windows").join("System32").join("cmd.exe")
        );
    }
}
