//! WordPress sites (M6b): the details card's view.

use locadev_core::config::{Site, SiteKind};
use locadev_core::wpconfig::{self, AddressFix, WpDb};
use serde::Serialize;

/// The last Bring in that failed after Load: what can be put back.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct RestoreView {
    pub sql: String,
    pub config: Option<String>,
    pub failed_step: String,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct WpView {
    pub database: Option<String>,
    pub remote_host: Option<String>,
    pub admin_url: String,
    pub address_fixes: Vec<AddressFix>,
    pub has_config: bool,
    pub restore: Option<RestoreView>,
}

/// `None` for sites that are not WordPress.
pub fn wp_view(site: &Site, restore: Option<RestoreView>) -> Option<WpView> {
    if site.kind() != SiteKind::WordPress {
        return None;
    }
    let cfg = wpconfig::read(&site.path);
    let (database, remote_host) = match cfg.as_ref().and_then(wpconfig::db) {
        Some(WpDb::Local(d)) => (Some(d.database), None),
        Some(WpDb::Remote(h)) => (None, Some(h)),
        None => (None, None),
    };
    Some(WpView {
        database,
        remote_host,
        admin_url: format!("https://{}.bas/wp-admin/", site.name),
        address_fixes: cfg
            .as_ref()
            .map(|c| wpconfig::address_fixes(c, &site.name))
            .unwrap_or_default(),
        has_config: cfg.is_some(),
        restore,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(p: &std::path::Path, kind: SiteKind) -> Site {
        let mut s = Site::new("blog".into(), p.to_path_buf(), "8.4".into());
        s.kind = Some(kind);
        s
    }

    #[test]
    fn wp_view_reads_wp_config() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(wp_view(&site(dir.path(), SiteKind::Php), None), None);
        let v = wp_view(&site(dir.path(), SiteKind::WordPress), None).unwrap();
        assert!(!v.has_config && v.database.is_none() && v.address_fixes.is_empty());
        assert_eq!(v.admin_url, "https://blog.bas/wp-admin/");
        std::fs::write(
            dir.path().join("wp-config.php"),
            "<?php define('DB_NAME','blog'); define('WP_HOME','https://www.myblog.nl');",
        )
        .unwrap();
        let v = wp_view(&site(dir.path(), SiteKind::WordPress), None).unwrap();
        assert!(v.has_config);
        assert_eq!(v.database.as_deref(), Some("blog"));
        assert_eq!(v.address_fixes.len(), 1);
        std::fs::write(
            dir.path().join("wp-config.php"),
            "<?php define('DB_NAME','blog'); define('DB_HOST','db.example.com');",
        )
        .unwrap();
        let v = wp_view(&site(dir.path(), SiteKind::WordPress), None).unwrap();
        assert_eq!(v.database, None);
        assert_eq!(v.remote_host.as_deref(), Some("db.example.com"));
    }
}
