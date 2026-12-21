//! A site's log files (M7 design, feature 8): which ones its kind has, and
//! where each one is. The window names a source; it never gives a path.

use crate::config::{Site, SiteKind};
use crate::paths::DataDirs;
use std::path::PathBuf;

/// One log a site can show: `id` is what the window sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct LogSource {
    pub id: &'static str,
    pub label: &'static str,
}

const LARAVEL: LogSource = LogSource {
    id: "laravel",
    label: "laravel.log",
};
const NGINX_ERROR: LogSource = LogSource {
    id: "nginx-error",
    label: "nginx errors",
};
const NGINX_ACCESS: LogSource = LogSource {
    id: "nginx-access",
    label: "nginx access",
};
const PHP: LogSource = LogSource {
    id: "php",
    label: "PHP errors",
};

/// The logs a site of `kind` has: laravel.log for Laravel, nginx's two
/// for every site, PHP's errors for the kinds PHP serves.
pub fn sources(kind: SiteKind) -> Vec<LogSource> {
    match kind {
        SiteKind::Laravel => vec![LARAVEL, NGINX_ERROR, NGINX_ACCESS, PHP],
        SiteKind::Php | SiteKind::WordPress => vec![NGINX_ERROR, NGINX_ACCESS, PHP],
        SiteKind::Node | SiteKind::Proxy => vec![NGINX_ERROR, NGINX_ACCESS],
    }
}

/// The file behind source `id` of `site`. Only its kind's sources.
pub fn log_path(dirs: &DataDirs, site: &Site, id: &str) -> Result<PathBuf, String> {
    if !sources(site.kind()).iter().any(|s| s.id == id) {
        return Err(format!("{} has no log called {id}", site.name));
    }
    Ok(match id {
        "laravel" => site.path.join("storage").join("logs").join("laravel.log"),
        "nginx-error" => dirs.site_logs(&site.name).join("nginx-error.log"),
        "nginx-access" => dirs.site_logs(&site.name).join("nginx-access.log"),
        _ => dirs.php_errors_log(&site.php),
    })
}

/// Clear: empties the file. A file that is not there stays not there.
pub fn clear_file(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(kind: SiteKind) -> Site {
        let mut s = Site::new("shop".into(), "/sites/shop".into(), "8.4".into());
        s.kind = Some(kind);
        s
    }

    fn ids(kind: SiteKind) -> Vec<&'static str> {
        sources(kind).iter().map(|s| s.id).collect()
    }

    #[test]
    fn log_sources_follow_the_kind() {
        assert_eq!(
            ids(SiteKind::Laravel),
            ["laravel", "nginx-error", "nginx-access", "php"]
        );
        assert_eq!(ids(SiteKind::Php), ["nginx-error", "nginx-access", "php"]);
        assert_eq!(
            ids(SiteKind::WordPress),
            ["nginx-error", "nginx-access", "php"]
        );
        assert_eq!(ids(SiteKind::Node), ["nginx-error", "nginx-access"]);
        assert_eq!(ids(SiteKind::Proxy), ["nginx-error", "nginx-access"]);
        let labels: Vec<_> = sources(SiteKind::Laravel).iter().map(|s| s.label).collect();
        assert_eq!(
            labels,
            ["laravel.log", "nginx errors", "nginx access", "PHP errors"]
        );
    }

    #[test]
    fn log_path_per_source() {
        let d = DataDirs::new("/data".into());
        let s = site(SiteKind::Laravel);
        assert_eq!(
            log_path(&d, &s, "laravel").unwrap(),
            PathBuf::from("/sites/shop/storage/logs/laravel.log")
        );
        assert_eq!(
            log_path(&d, &s, "nginx-error").unwrap(),
            d.site_logs("shop").join("nginx-error.log")
        );
        assert_eq!(
            log_path(&d, &s, "nginx-access").unwrap(),
            d.site_logs("shop").join("nginx-access.log")
        );
        assert_eq!(log_path(&d, &s, "php").unwrap(), d.php_errors_log("8.4"));
    }

    #[test]
    fn log_path_refuses_unknown_sources_and_ones_the_kind_lacks() {
        let d = DataDirs::new("/data".into());
        for bad in ["", "../x", "Laravel", "install", "C:/Windows/win.ini"] {
            assert!(
                log_path(&d, &site(SiteKind::Laravel), bad).is_err(),
                "{bad}"
            );
        }
        assert_eq!(
            log_path(&d, &site(SiteKind::Node), "php").unwrap_err(),
            "shop has no log called php"
        );
        assert!(log_path(&d, &site(SiteKind::Php), "laravel").is_err());
    }

    #[test]
    fn clearing_empties_the_file_and_a_missing_one_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.log");
        std::fs::write(&f, "one\ntwo\n").unwrap();
        clear_file(&f).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "");
        let missing = dir.path().join("none.log");
        clear_file(&missing).unwrap();
        assert!(!missing.exists(), "not made");
    }
}
