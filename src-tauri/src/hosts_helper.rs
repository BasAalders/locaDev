//! `locadev --hosts-sync --data <data folder>`: the elevated helper. It takes
//! no names or text from the command line: only the data folder, which must be
//! a `locaDev` folder, and it re-checks every name it reads there (core).

use locadev_core::hosts_file::{SyncError, sync_hosts_file, system_hosts_path};
use std::path::{Path, PathBuf};

pub const EXIT_OK: i32 = 0;
pub const EXIT_BAD_ARGS: i32 = 2;
pub const EXIT_BAD_CONFIG: i32 = 3;
pub const EXIT_HOSTS: i32 = 4;

/// What an exit code means, for the (unelevated) app's error message.
pub fn explain(code: i32) -> &'static str {
    match code {
        EXIT_BAD_ARGS => "the hosts helper was started the wrong way",
        EXIT_BAD_CONFIG => {
            "the hosts helper refused locaDev's config.json (unreadable, or a site name that is not allowed)"
        }
        EXIT_HOSTS => {
            "the hosts file could not be read or written (is another program or a virus scanner holding it?)"
        }
        _ => "the hosts helper stopped unexpectedly",
    }
}

/// The data folder from the helper's arguments (after `--hosts-sync`).
pub fn parse_args(args: &[String]) -> Result<PathBuf, String> {
    match args {
        [flag, root] if flag == "--data" => {
            let root = PathBuf::from(root);
            if !root.is_absolute() {
                return Err("the data folder must be an absolute path".into());
            }
            if root.file_name().and_then(|n| n.to_str()) != Some("locaDev") {
                return Err("the data folder must be a locaDev folder".into());
            }
            Ok(root)
        }
        _ => Err("usage: locadev --hosts-sync --data <folder>".into()),
    }
}

/// The process exit code: 0 when the hosts file is right.
pub fn main(args: &[String]) -> i32 {
    let root = match parse_args(args) {
        Ok(r) => r,
        Err(_) => return EXIT_BAD_ARGS,
    };
    run(&system_hosts_path(), &root)
}

/// Syncs and answers with an exit code only. It writes nothing else: the data
/// folder is the user's to change, and an elevated write there could be sent
/// elsewhere through a link.
fn run(hosts: &Path, root: &Path) -> i32 {
    match sync_hosts_file(hosts, &root.join("config.json")) {
        Ok(_) => EXIT_OK,
        Err(SyncError::Config(_)) => EXIT_BAD_CONFIG,
        Err(SyncError::Hosts(_)) => EXIT_HOSTS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn accepts_only_an_absolute_locadev_folder() {
        let root = if cfg!(windows) {
            r"C:\Users\b\AppData\Local\locaDev"
        } else {
            "/home/b/locaDev"
        };
        assert_eq!(
            parse_args(&a(&["--data", root])).unwrap(),
            PathBuf::from(root)
        );
        assert!(parse_args(&a(&["--data", "locaDev"])).is_err(), "relative");
        let other = if cfg!(windows) { r"C:\Windows" } else { "/etc" };
        assert!(parse_args(&a(&["--data", other])).is_err());
        assert!(parse_args(&a(&["--data", root, "--extra"])).is_err());
        assert!(parse_args(&a(&[])).is_err());
    }

    #[test]
    fn writes_nothing_but_the_hosts_file_and_reports_by_exit_code() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("locaDev");
        std::fs::create_dir_all(&root).unwrap();
        let hosts = tmp.path().join("hosts");
        std::fs::write(&hosts, "127.0.0.1 localhost\n").unwrap();
        assert_eq!(run(&hosts, &root), 0);
        std::fs::write(root.join("config.json"), "{ not json").unwrap();
        assert_eq!(run(&hosts, &root), EXIT_BAD_CONFIG);
        let missing = tmp.path().join("no-such-dir").join("hosts");
        let mut cfg = locadev_core::config::Config::default();
        cfg.sites.push(locadev_core::config::Site::new(
            "shop".into(),
            "C:/p".into(),
            "8.4".into(),
        ));
        cfg.save(&root.join("config.json")).unwrap();
        assert_eq!(run(&missing, &root), EXIT_HOSTS);
        let mut left: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["config.json"],
            "no log or other file in the data folder"
        );
        assert!(explain(EXIT_BAD_CONFIG).contains("config.json"));
        assert!(explain(EXIT_HOSTS).contains("hosts file"));
    }
}
