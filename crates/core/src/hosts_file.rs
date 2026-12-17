//! What the elevated helper (`locadev --hosts-sync`) does: read the app's own
//! config, write only the managed block of the hosts file.

use crate::config::Config;
use crate::hosts::update_hosts;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `%SystemRoot%\System32\drivers\etc\hosts`.
pub fn system_hosts_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root)
        .join("System32")
        .join("drivers")
        .join("etc")
        .join("hosts")
}

/// Rewrites the block from `config`'s site names. Returns whether the file changed.
pub fn sync_hosts_file(hosts: &Path, config: &Path) -> Result<bool> {
    // config.json is in a folder the user (and anything they run) can write;
    // this runs elevated, so it trusts no name it did not clean itself.
    let cfg = Config::load(config)?;
    let mut names = Vec::new();
    for site in &cfg.sites {
        match crate::names::site_name_from_folder(&site.name) {
            Ok(clean) if clean == site.name => names.push(clean),
            _ => anyhow::bail!(
                "config.json has a site name that is not allowed: {:?}",
                site.name
            ),
        }
    }
    let current = match std::fs::read(hosts) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", hosts.display())),
    };
    let next = update_hosts(&current, &names);
    if next == current {
        return Ok(false);
    }
    std::fs::write(hosts, next).with_context(|| format!("cannot write {}", hosts.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    #[test]
    fn writes_block_from_config_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let (hosts, cfg_path) = (dir.path().join("hosts"), dir.path().join("config.json"));
        std::fs::write(&hosts, "127.0.0.1 localhost\r\n").unwrap();
        let mut cfg = Config::default();
        cfg.sites
            .push(Site::new("shop".into(), "C:/p/shop".into(), "8.4".into()));
        cfg.save(&cfg_path).unwrap();
        assert!(sync_hosts_file(&hosts, &cfg_path).unwrap());
        assert_eq!(
            std::fs::read_to_string(&hosts).unwrap(),
            "127.0.0.1 localhost\r\n# locaDev start\r\n127.0.0.1 shop.bas\r\n# locaDev end\r\n"
        );
        assert!(
            !sync_hosts_file(&hosts, &cfg_path).unwrap(),
            "unchanged the second time"
        );
    }

    #[test]
    fn missing_config_removes_block() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = dir.path().join("hosts");
        std::fs::write(
            &hosts,
            "a b\n# locaDev start\n127.0.0.1 x.bas\n# locaDev end\n",
        )
        .unwrap();
        sync_hosts_file(&hosts, &dir.path().join("config.json")).unwrap();
        assert_eq!(std::fs::read_to_string(&hosts).unwrap(), "a b\n");
    }

    #[test]
    fn names_that_are_not_clean_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (hosts, cfg_path) = (dir.path().join("hosts"), dir.path().join("config.json"));
        std::fs::write(&hosts, "a b\n").unwrap();
        let mut cfg = Config::default();
        cfg.sites.push(Site::new(
            "x.bas\n10.0.0.1 bank".into(),
            "C:/p".into(),
            "8.4".into(),
        ));
        cfg.save(&cfg_path).unwrap();
        assert!(sync_hosts_file(&hosts, &cfg_path).is_err());
        assert_eq!(std::fs::read_to_string(&hosts).unwrap(), "a b\n");
    }

    #[test]
    fn bad_config_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (hosts, cfg_path) = (dir.path().join("hosts"), dir.path().join("config.json"));
        std::fs::write(&hosts, "a b\n").unwrap();
        std::fs::write(&cfg_path, "{not json").unwrap();
        assert!(sync_hosts_file(&hosts, &cfg_path).is_err());
        assert_eq!(std::fs::read_to_string(&hosts).unwrap(), "a b\n");
    }
}
