//! Local HTTPS with mkcert: one local CA (in the data folder), one certificate per site.

use crate::effects::run_capture;
use locadev_core::paths::DataDirs;
use std::path::{Path, PathBuf};

pub fn mkcert_exe(dirs: &DataDirs) -> PathBuf {
    let name = if cfg!(windows) {
        "mkcert.exe"
    } else {
        "mkcert"
    };
    dirs.tools().join("mkcert").join(name)
}

fn ca_root(dirs: &DataDirs) -> PathBuf {
    dirs.certs().join("ca")
}

/// Creates the CA if needed and trusts it (Windows asks once).
pub fn ensure_ca(dirs: &DataDirs) -> Result<(), String> {
    let ca = ca_root(dirs);
    std::fs::create_dir_all(&ca).map_err(|e| e.to_string())?;
    run_capture(&mkcert_exe(dirs), &["-install".into()], &[("CAROOT", &ca)])
        .map_err(|e| format!("the local certificate authority could not be set up: {e}"))?;
    // PHP's CA bundle now also holds the local CA (other `.bas` sites).
    locadev_core::cabundle::write_bundle(dirs)
        .map_err(|e| format!("could not write PHP's CA bundle: {e:#}"))?;
    // Setup counts as done only once Windows trusts the CA (`Part::Ca`).
    std::fs::write(locadev_core::setup::ca_marker(dirs), "").map_err(|e| e.to_string())
}

/// `<name>.bas` and `*.<name>.bas`.
pub fn ensure_site(dirs: &DataDirs, name: &str, cert: &Path, key: &Path) -> Result<(), String> {
    if let Some(dir) = cert.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let args = vec![
        "-cert-file".to_string(),
        cert.to_string_lossy().into_owned(),
        "-key-file".into(),
        key.to_string_lossy().into_owned(),
        format!("{name}.bas"),
        format!("*.{name}.bas"),
    ];
    run_capture(&mkcert_exe(dirs), &args, &[("CAROOT", &ca_root(dirs))])
        .map_err(|e| format!("the certificate for {name}.bas could not be made: {e}"))
}
