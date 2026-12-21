//! `config.json`: the sites and the app's settings.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What kind of project a site is (M6 design, "Site types").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SiteKind {
    Laravel,
    Php,
    WordPress,
    Node,
    /// `https://<name>.bas` → `http://127.0.0.1:<port>` (M7 design, feature 6).
    Proxy,
}

impl SiteKind {
    pub fn label(self) -> &'static str {
        match self {
            SiteKind::Laravel => "Laravel",
            SiteKind::Php => "PHP",
            SiteKind::WordPress => "WordPress",
            SiteKind::Node => "Node",
            SiteKind::Proxy => "Proxy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    pub path: PathBuf,
    pub php: String,
    /// Random secret for the "this site is off" page's Turn on button (design §7).
    pub token: String,
    /// `None` only for a site saved before M6, until `Sites::start` detects it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SiteKind>,
    /// "Start MariaDB with this site" (PHP sites without a `.env`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mariadb: bool,
    /// A Node site's dev server port (3100-3199), kept between runs; a
    /// Proxy site's target port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Laravel: run `php artisan schedule:work` while the site is on (M7 §7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scheduler: bool,
    /// "Send dumps to locaDev": `dump()` goes to the Dumps page (M7).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dumps: bool,
}

impl Site {
    /// A new site with a fresh token.
    pub fn new(name: String, path: PathBuf, php: String) -> Site {
        let bytes: [u8; 16] = rand::random();
        let token = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Site {
            name,
            path,
            php,
            token,
            kind: None,
            mariadb: false,
            port: None,
            scheduler: false,
            dumps: false,
        }
    }

    pub fn kind(&self) -> SiteKind {
        self.kind.unwrap_or(SiteKind::Php)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub default_php: String,
    pub projects_dir: PathBuf,
    pub control_port: u16,
    pub tray_notice_shown: bool,
    /// The first Share said "anyone with the link can open the site".
    pub share_notice_shown: bool,
    /// Sites to turn back on after a self-update restart; then cleared.
    pub resume_after_update: Vec<String>,
    /// Set while locaDev's tools are first on PATH (design §6.14).
    pub path_switch: Option<PathSwitch>,
}

/// The PATH switch is on: which snapshot Restore puts back, and whether the
/// system PATH was changed too.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PathSwitch {
    /// File name in `path-backups\`.
    pub snapshot: String,
    pub system_changed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            default_php: "8.4".into(),
            projects_dir: default_projects_dir(),
            control_port: 47801,
            tray_notice_shown: false,
            share_notice_shown: false,
            resume_after_update: Vec::new(),
            path_switch: None,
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
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| anyhow::anyhow!("{} is not valid: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(anyhow::anyhow!("cannot read {}: {e}", path.display())),
        }
    }

    /// Written to `config.json.tmp`, then renamed over the old file.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let tmp = path.with_file_name("config.json.tmp");
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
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
        c.sites.push(Site::new(
            "shop".into(),
            "C:/My Projects/shop".into(),
            "8.4".into(),
        ));
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p).unwrap(), c);
        assert!(!dir.path().join("config.json.tmp").exists());
    }

    #[test]
    fn pre_m6_site_loads_without_kind() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        std::fs::write(
            &p,
            r#"{"sites":[{"name":"a","path":"C:/a","php":"8.4","token":"t"}]}"#,
        )
        .unwrap();
        let c = Config::load(&p).unwrap();
        let s = &c.sites[0];
        assert_eq!(s.kind, None);
        assert!(!s.mariadb);
        assert_eq!(s.port, None);
        assert!(!s.dumps);
        c.save(&p).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        for key in ["\"kind\"", "\"mariadb\"", "\"port\"", "\"dumps\""] {
            assert!(!text.contains(key), "{key} written: {text}");
        }
    }

    #[test]
    fn kind_roundtrips_lowercase() {
        assert_eq!(
            serde_json::to_string(&SiteKind::WordPress).unwrap(),
            "\"wordpress\""
        );
        assert_eq!(
            serde_json::from_str::<SiteKind>("\"node\"").unwrap(),
            SiteKind::Node
        );
        assert_eq!(
            serde_json::to_string(&SiteKind::Proxy).unwrap(),
            "\"proxy\""
        );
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
