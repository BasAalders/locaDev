//! `locadev --hosts-sync --data <data folder>`: the elevated helper. It takes
//! no names or text from the command line: only the data folder, which must be
//! a `locaDev` folder, and it re-checks every name it reads there (core).

use locadev_core::hosts_file::{sync_hosts_file, system_hosts_path};
use std::path::PathBuf;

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
        Err(_) => return 2,
    };
    let result = sync_hosts_file(&system_hosts_path(), &root.join("config.json"));
    let line = match &result {
        Ok(changed) => format!("ok (changed: {changed})\n"),
        Err(e) => format!("failed: {e:#}\n"),
    };
    let logs = root.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let _ = std::fs::write(logs.join("hosts-sync.log"), line);
    if result.is_ok() { 0 } else { 1 }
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
}
