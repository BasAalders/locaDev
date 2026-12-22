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
        "laravel" => laravel_log(&site.path.join("storage").join("logs")),
        "nginx-error" => dirs.site_logs(&site.name).join("nginx-error.log"),
        "nginx-access" => dirs.site_logs(&site.name).join("nginx-access.log"),
        _ => dirs.php_errors_log(&site.php),
    })
}

/// The newest `laravel*.log` in `storage/logs` (`LOG_CHANNEL=daily` writes
/// `laravel-YYYY-MM-DD.log`); `laravel.log` when there is none.
fn laravel_log(dir: &std::path::Path) -> PathBuf {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("laravel") && n.ends_with(".log")
        })
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            Some((m.modified().ok()?, e.file_name(), e.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        .map(|(_, _, p)| p)
        .unwrap_or_else(|| dir.join("laravel.log"))
}

/// An nginx log over this size is cut when its site turns on or off.
pub const LOG_MAX: u64 = 10 * 1024 * 1024;
/// What stays of it: the newest lines.
pub const LOG_KEEP: u64 = 1024 * 1024;

/// Cuts a log over `max` bytes to its newest whole lines, at most `keep`
/// bytes. In place: nginx keeps the file open and appends to it.
pub fn trim_file(path: &std::path::Path, max: u64, keep: u64) -> std::io::Result<()> {
    use std::io::Write;
    match std::fs::metadata(path) {
        Ok(m) if m.len() > max => {}
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    }
    let (newest, _) = crate::logtail::read_from(path, 0, keep);
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)?
        .write_all(newest.as_bytes())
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
    fn laravel_log_is_the_newest_daily_file() {
        let dir = tempfile::tempdir().unwrap();
        let d = DataDirs::new("/data".into());
        let mut s = site(SiteKind::Laravel);
        s.path = dir.path().to_path_buf();
        let logs = dir.path().join("storage").join("logs");
        // No logs yet: laravel.log.
        assert_eq!(
            log_path(&d, &s, "laravel").unwrap(),
            logs.join("laravel.log")
        );
        std::fs::create_dir_all(&logs).unwrap();
        let at = |name: &str, secs: u64| {
            let f = logs.join(name);
            std::fs::write(&f, "x").unwrap();
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            std::fs::File::options()
                .write(true)
                .open(&f)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        at("laravel-2026-12-20.log", 1_000);
        at("laravel-2026-12-21.log", 2_000);
        at("worker.log", 3_000);
        at("laravel-old.log.gz", 4_000);
        assert_eq!(
            log_path(&d, &s, "laravel").unwrap(),
            logs.join("laravel-2026-12-21.log")
        );
        at("laravel.log", 5_000);
        assert_eq!(
            log_path(&d, &s, "laravel").unwrap(),
            logs.join("laravel.log")
        );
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

    #[test]
    fn a_big_log_keeps_its_newest_whole_lines() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.log");
        let body: String = (0..100).map(|i| format!("line {i:04}\n")).collect();
        std::fs::write(&f, &body).unwrap();
        // As nginx: open for append all the while.
        let mut open = std::fs::File::options().append(true).open(&f).unwrap();
        trim_file(&f, 5000, 25).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), body, "small enough");
        trim_file(&f, 500, 25).unwrap();
        open.write_all(b"next\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&f).unwrap(),
            "line 0098\nline 0099\nnext\n"
        );
        trim_file(&dir.path().join("none.log"), 1, 1).unwrap();
    }
}
