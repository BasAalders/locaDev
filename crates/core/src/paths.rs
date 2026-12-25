//! The data folder: `%LOCALAPPDATA%\locaDev\` (design §6.11).

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirs {
    pub root: PathBuf,
}

impl DataDirs {
    pub fn new(root: PathBuf) -> DataDirs {
        DataDirs { root }
    }

    /// `%LOCALAPPDATA%\locaDev`.
    pub fn from_env() -> anyhow::Result<DataDirs> {
        let base = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| anyhow::anyhow!("LOCALAPPDATA is not set"))?;
        Ok(DataDirs::new(PathBuf::from(base).join("locaDev")))
    }

    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }
    pub fn tools(&self) -> PathBuf {
        self.root.join("tools")
    }
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn certs(&self) -> PathBuf {
        self.root.join("certs")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }
    pub fn path_backups(&self) -> PathBuf {
        self.root.join("path-backups")
    }
    /// Values the `.env` switch changed, per site (design §6.12).
    pub fn env_backups(&self) -> PathBuf {
        self.root.join("env-backups")
    }
    /// `backups\`: database and `wp-config.php` copies made before a
    /// WordPress import or address fix.
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    /// `snapshots\<site>\`: the site's database snapshots (M7 §2).
    pub fn snapshots(&self, site: &str) -> PathBuf {
        self.root.join("snapshots").join(site)
    }
    /// `site-backups\<site>\`: files and database together, for a week.
    pub fn site_backups(&self) -> PathBuf {
        self.root.join("site-backups")
    }
    /// `proxies\<site>`: a Proxy site's own empty folder (it has no project).
    pub fn proxies(&self) -> PathBuf {
        self.root.join("proxies")
    }
    /// nginx's `-p` prefix: holds `conf\`, `logs\`, `temp\` and `sites\`.
    pub fn nginx_prefix(&self) -> PathBuf {
        self.root.join("nginx")
    }
    pub fn nginx_sites(&self) -> PathBuf {
        self.nginx_prefix().join("sites")
    }
    /// The app's own clone of locaDev, built by the self-update (§6.10).
    pub fn source(&self) -> PathBuf {
        self.root.join("source")
    }
    /// `tools\<id>`: where a downloaded tool lives.
    pub fn tool(&self, id: &str) -> PathBuf {
        self.tools().join(id)
    }
    /// `logs\sites\<site>`: each site's process logs.
    pub fn site_logs(&self, site: &str) -> PathBuf {
        self.logs().join("sites").join(site)
    }
    /// `logs\php\<version>\php-errors.log`: PHP's `error_log` (M7 feature 8).
    pub fn php_errors_log(&self, version: &str) -> PathBuf {
        self.logs().join("php").join(version).join("php-errors.log")
    }
    /// `logs\new-site`: one log per step of the New Laravel site job.
    pub fn new_site_logs(&self) -> PathBuf {
        self.logs().join("new-site")
    }
    /// cloudflared's own config file, an empty `{}`, so a `config.yml` in
    /// `~/.cloudflared` is never read.
    pub fn cloudflared_config(&self) -> PathBuf {
        self.root.join("cloudflared").join("config.yml")
    }
    pub fn php(&self, version: &str) -> PathBuf {
        self.tools().join("php").join(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_live_in_the_data_folder() {
        let d = DataDirs::new("/data".into());
        assert_eq!(d.backups(), PathBuf::from("/data/backups"));
        assert_eq!(d.snapshots("shop"), PathBuf::from("/data/snapshots/shop"));
    }
}
