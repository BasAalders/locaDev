//! `config.json`: the sites and the app's settings.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    pub path: PathBuf,
    pub php: String,
    /// Random secret for the "this site is off" page's Turn on button (design §7).
    pub token: String,
}

impl Site {
    /// A new site with a fresh token.
    pub fn new(name: String, path: PathBuf, php: String) -> Site {
        todo!("{name}{path:?}{php}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub default_php: String,
    pub projects_dir: PathBuf,
    pub control_port: u16,
    pub tray_notice_shown: bool,
    /// Sites to turn back on after a self-update restart; then cleared.
    pub resume_after_update: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            default_php: "8.4".into(),
            projects_dir: default_projects_dir(),
            control_port: 47801,
            tray_notice_shown: false,
            resume_after_update: Vec::new(),
        }
    }
}

fn default_projects_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Sites")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub sites: Vec<Site>,
    pub settings: Settings,
}

impl Config {
    /// A missing file is the default config.
    pub fn load(path: &Path) -> anyhow::Result<Config> {
        todo!("{path:?}")
    }

    /// Written to `config.json.tmp`, then renamed over the old file.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        todo!("{path:?}")
    }

    pub fn site(&self, name: &str) -> Option<&Site> {
        self.sites.iter().find(|s| s.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_and_missing_file_is_default() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        assert_eq!(Config::load(&p).unwrap(), Config::default());
        let mut c = Config::default();
        c.sites.push(Site::new("shop".into(), "C:/My Projects/shop".into(), "8.4".into()));
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p).unwrap(), c);
        assert!(!dir.path().join("config.json.tmp").exists());
    }

    #[test]
    fn new_site_token_is_32_hex_and_unique() {
        let a = Site::new("a".into(), "x".into(), "8.4".into());
        let b = Site::new("b".into(), "x".into(), "8.4".into());
        assert_eq!(a.token.len(), 32);
        assert!(a.token.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a.token, b.token);
    }
}
