//! The CA bundle PHP uses to check HTTPS certificates (`curl.cainfo`,
//! `openssl.cafile`). PHP on Windows ships none, so without it every HTTPS
//! call from PHP fails ("SSL certificate problem"). The bundle is Mozilla's
//! roots plus locaDev's own CA, so PHP can also call other `.bas` sites.

use crate::paths::DataDirs;
use crate::phpini;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Mozilla's roots, from curl's extract (copied from composer/ca-bundle,
/// `res/cacert.pem`). A self-update brings a newer copy.
pub const MOZILLA: &str = include_str!("../resources/cacert.pem");

/// `certs/cacert.pem`.
pub fn bundle_path(dirs: &DataDirs) -> PathBuf {
    dirs.certs().join("cacert.pem")
}

/// mkcert's root certificate (public part only).
pub fn local_ca_path(dirs: &DataDirs) -> PathBuf {
    dirs.certs().join("ca").join("rootCA.pem")
}

/// Mozilla's roots, then the local CA when there is one.
pub fn bundle_text(local_ca: Option<&str>) -> String {
    let mut out = MOZILLA.to_string();
    if let Some(ca) = local_ca
        .map(str::trim)
        .filter(|c| c.contains("BEGIN CERTIFICATE"))
    {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("\nlocaDev local CA\n================\n");
        out.push_str(ca);
        out.push('\n');
    }
    out
}

/// Writes the bundle (only when it changed) and returns its path.
pub fn write_bundle(dirs: &DataDirs) -> Result<PathBuf> {
    let path = bundle_path(dirs);
    let local = std::fs::read_to_string(local_ca_path(dirs)).ok();
    let text = bundle_text(local.as_deref());
    if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
        return Ok(path);
    }
    std::fs::create_dir_all(dirs.certs())?;
    let tmp = path.with_extension("pem.tmp");
    std::fs::write(&tmp, &text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// The path as php.ini wants it: forward slashes, in quotes.
pub fn ini_path(bundle: &Path) -> String {
    format!("\"{}\"", bundle.to_string_lossy().replace('\\', "/"))
}

/// Points `curl.cainfo` and `openssl.cafile` at the bundle when they are
/// not set; a value the user set is kept.
pub fn ini_with_ca(ini: &str, bundle: &Path) -> String {
    let value = ini_path(bundle);
    let mut out = ini.to_string();
    for key in ["curl.cainfo", "openssl.cafile"] {
        if phpini::last_value(&out, key).is_empty() {
            out = phpini::set_value(&out, key, &value);
        }
    }
    out
}

/// Writes the bundle and adds it to every installed PHP's php.ini that
/// lacks it (older installs). Returns the versions it changed.
pub fn refresh(dirs: &DataDirs, installed: &[String]) -> Result<Vec<String>> {
    let bundle = write_bundle(dirs)?;
    let mut changed = Vec::new();
    for minor in installed {
        let ini = dirs.php(minor).join("php.ini");
        let Ok(text) = std::fs::read_to_string(&ini) else {
            continue;
        };
        let new = ini_with_ca(&text, &bundle);
        if new != text {
            std::fs::write(&ini, new)?;
            changed.push(minor.clone());
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CA: &str = "-----BEGIN CERTIFICATE-----\nLOCADEVTESTCA\n-----END CERTIFICATE-----\n";

    #[test]
    fn mozilla_bundle_is_real() {
        assert!(MOZILLA.matches("BEGIN CERTIFICATE").count() > 100);
    }

    #[test]
    fn bundle_adds_local_ca_at_the_end() {
        let text = bundle_text(Some(CA));
        assert!(text.starts_with(MOZILLA));
        assert!(text.trim_end().ends_with("-----END CERTIFICATE-----"));
        assert_eq!(text.matches("LOCADEVTESTCA").count(), 1);
    }

    #[test]
    fn bundle_skips_missing_or_junk_ca() {
        assert_eq!(bundle_text(None), MOZILLA);
        assert_eq!(bundle_text(Some("not a cert")), MOZILLA);
    }

    #[test]
    fn ini_gets_both_keys_with_forward_slashes() {
        let ini = ini_with_ca("memory_limit = 512M\n", Path::new(r"C:\d\certs\cacert.pem"));
        assert!(ini.contains("curl.cainfo = \"C:/d/certs/cacert.pem\"\n"));
        assert!(ini.contains("openssl.cafile = \"C:/d/certs/cacert.pem\"\n"));
        assert!(ini.starts_with("memory_limit = 512M\n"));
    }

    #[test]
    fn ini_keeps_a_value_the_user_set() {
        let ini = "curl.cainfo = \"D:/mine.pem\"\r\n";
        let out = ini_with_ca(ini, Path::new("C:/d/cacert.pem"));
        assert!(out.contains("curl.cainfo = \"D:/mine.pem\"\r\n"));
        assert!(out.contains("openssl.cafile = \"C:/d/cacert.pem\"\r\n"));
    }

    #[test]
    fn ini_fills_a_commented_or_empty_key() {
        let out = ini_with_ca(";curl.cainfo =\nopenssl.cafile =\n", Path::new("C:/b.pem"));
        assert!(out.contains("curl.cainfo = \"C:/b.pem\""));
        assert!(out.contains("openssl.cafile = \"C:/b.pem\""));
        assert_eq!(out.matches("openssl.cafile").count(), 1);
    }

    #[test]
    fn refresh_writes_bundle_and_fixes_old_ini_once() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().to_path_buf());
        std::fs::create_dir_all(d.certs().join("ca")).unwrap();
        std::fs::write(local_ca_path(&d), CA).unwrap();
        std::fs::create_dir_all(d.php("8.4")).unwrap();
        std::fs::write(d.php("8.4").join("php.ini"), "memory_limit = 1G\n").unwrap();

        let all = vec!["8.4".to_string(), "8.3".to_string()];
        assert_eq!(refresh(&d, &all).unwrap(), vec!["8.4".to_string()]);
        let bundle = std::fs::read_to_string(bundle_path(&d)).unwrap();
        assert!(bundle.contains("LOCADEVTESTCA"));
        let ini = std::fs::read_to_string(d.php("8.4").join("php.ini")).unwrap();
        assert!(ini.contains("curl.cainfo"));
        assert!(refresh(&d, &all).unwrap().is_empty());
    }
}
