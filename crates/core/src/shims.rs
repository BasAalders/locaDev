//! `bin\`: the `php` and `node` shims, the scripts beside them, and
//! `shims.json`, which tells the shims each site's PHP (design §6.14).

use crate::config::Config;
use crate::paths::DataDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Same fields as `locadev-shim`'s own copy; both test against
/// `crates/shim/fixtures/shims.json`.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub struct ShimConfig {
    pub php_root: PathBuf,
    pub node: PathBuf,
    pub default_php: String,
    pub sites: Vec<ShimSite>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub struct ShimSite {
    pub name: String,
    pub path: PathBuf,
    pub php: String,
}

/// The programs the shim is copied to.
const SHIMS: [&str; 2] = ["php.exe", "node.exe"];

pub fn config_for(dirs: &DataDirs, cfg: &Config) -> ShimConfig {
    ShimConfig {
        php_root: dirs.tools().join("php"),
        node: dirs.tool("node").join("node.exe"),
        default_php: cfg.settings.default_php.clone(),
        sites: cfg
            .sites
            .iter()
            .map(|s| ShimSite {
                name: s.name.clone(),
                path: s.path.clone(),
                php: s.php.clone(),
            })
            .collect(),
    }
}

/// `bin\shims.json`, written whole (temp file, then rename), so a shim never
/// reads half a file.
pub fn write_config(dirs: &DataDirs, cfg: &Config) -> std::io::Result<()> {
    let bin = dirs.bin();
    std::fs::create_dir_all(&bin)?;
    let text = serde_json::to_string_pretty(&config_for(dirs, cfg))?;
    let tmp = bin.join("shims.json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, bin.join("shims.json"))
}

/// `composer.bat`, `npm.cmd` and `npx.cmd` for `bin\`. Refuses a data
/// folder with `%` or `"` in its path: cmd.exe would read those as its own.
pub fn scripts(dirs: &DataDirs) -> Result<Vec<(&'static str, String)>, String> {
    let root = dirs.root.to_string_lossy();
    if root.contains('%') || root.contains('"') {
        return Err(format!(
            "locaDev's data folder ({root}) has a % or \" in its path, which Windows scripts can't use; PATH tools stay off"
        ));
    }
    let phar = dirs.tool("composer").join("composer.phar");
    let node = dirs.tool("node");
    let line = |target: String, first: &str| format!("@{first}\"{target}\" %*\r\n");
    Ok(vec![
        (
            "composer.bat",
            line(phar.to_string_lossy().into_owned(), "\"%~dp0php.exe\" "),
        ),
        (
            "npm.cmd",
            line(node.join("npm.cmd").to_string_lossy().into_owned(), ""),
        ),
        (
            "npx.cmd",
            line(node.join("npx.cmd").to_string_lossy().into_owned(), ""),
        ),
    ])
}

/// Where the app's build (install.ps1, the self-update) leaves the shim.
pub fn built_shim(dirs: &DataDirs) -> PathBuf {
    dirs.source()
        .join("target")
        .join("release")
        .join("locadev-shim.exe")
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Copies `shim` to `bin\php.exe` and `bin\node.exe` where they differ. A
/// file Windows keeps busy (a running php) is renamed aside to
/// `php.old-<n>.exe` first; old ones are removed when they can be. Then
/// writes the scripts.
pub fn install(dirs: &DataDirs, shim: &Path) -> Result<(), String> {
    let bin = dirs.bin();
    std::fs::create_dir_all(&bin).map_err(|e| format!("could not make {}: {e}", bin.display()))?;
    remove_old(&bin);
    for name in SHIMS {
        let target = bin.join(name);
        if same_bytes(shim, &target) {
            continue;
        }
        if std::fs::copy(shim, &target).is_err() {
            let stem = name.trim_end_matches(".exe");
            let aside = (1..)
                .map(|n| bin.join(format!("{stem}.old-{n}.exe")))
                .find(|p| !p.exists())
                .expect("a free name");
            std::fs::rename(&target, &aside)
                .map_err(|e| format!("could not move the old {name} aside: {e}"))?;
            std::fs::copy(shim, &target).map_err(|e| format!("could not write {name}: {e}"))?;
        }
    }
    for (name, text) in scripts(dirs)? {
        std::fs::write(bin.join(name), text).map_err(|e| format!("could not write {name}: {e}"))?;
    }
    Ok(())
}

/// Removes the `*.old-*.exe` files that are no longer busy.
fn remove_old(bin: &Path) {
    let Ok(entries) = std::fs::read_dir(bin) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.contains(".old-") && name.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The shims and their `shims.json` are in place.
pub fn ready(dirs: &DataDirs) -> bool {
    let bin = dirs.bin();
    SHIMS.iter().all(|n| bin.join(n).is_file()) && bin.join("shims.json").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    fn site(name: &str, path: &str, php: &str) -> Site {
        Site {
            name: name.into(),
            path: path.into(),
            php: php.into(),
            token: "t".into(),
            kind: None,
            mariadb: false,
            port: None,
            scheduler: false,
            dumps: false,
        }
    }

    #[test]
    fn config_matches_fixture_shape() {
        let d = DataDirs::new(r"C:\Users\me\AppData\Local\locaDev".into());
        let mut cfg = Config::default();
        cfg.settings.default_php = "8.4".into();
        cfg.sites = vec![
            site("shop", r"C:\Sites\Shop", "8.3"),
            site("blog", r"D:\Work\blog", "8.4"),
        ];
        let mine = serde_json::to_value(config_for(&d, &cfg)).unwrap();
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../shim/fixtures/shims.json")).unwrap();
        // Same keys everywhere; the paths differ only in their separators off Windows.
        let keys = |v: &serde_json::Value| -> Vec<String> {
            v.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(keys(&mine), keys(&fixture));
        assert_eq!(keys(&mine["sites"][0]), keys(&fixture["sites"][0]));
        assert_eq!(mine["sites"], fixture["sites"]);
        assert_eq!(mine["default_php"], fixture["default_php"]);
        let back: ShimConfig = serde_json::from_value(fixture).unwrap();
        assert_eq!(back.sites.len(), 2);
    }

    #[test]
    fn write_config_writes_bin_shims_json() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let cfg = Config {
            sites: vec![site("shop", "/s/shop", "8.3")],
            ..Default::default()
        };
        write_config(&d, &cfg).unwrap();
        let text = std::fs::read_to_string(d.bin().join("shims.json")).unwrap();
        let back: ShimConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back, config_for(&d, &cfg));
        assert!(!d.bin().join("shims.json.tmp").exists());
    }

    #[test]
    fn scripts_are_crlf_and_quoted() {
        let d = DataDirs::new(r"C:\Users\Jan Smit\AppData\Local\locaDev".into());
        let s = scripts(&d).unwrap();
        let get = |n: &str| s.iter().find(|(name, _)| *name == n).unwrap().1.clone();
        let composer = get("composer.bat");
        assert!(composer.starts_with("@\"%~dp0php.exe\" \""), "{composer}");
        assert!(composer.contains("composer.phar\" %*\r\n"), "{composer}");
        assert!(composer.contains("Jan Smit"));
        assert!(get("npm.cmd").starts_with("@\""));
        assert!(get("npm.cmd").ends_with("npm.cmd\" %*\r\n"));
        assert!(get("npx.cmd").ends_with("npx.cmd\" %*\r\n"));
        for (_, text) in &s {
            assert!(!text.replace("\r\n", "").contains('\n'));
        }
    }

    #[test]
    fn percent_in_data_path_refused() {
        let e = scripts(&DataDirs::new(r"C:\Users\100%\locaDev".into())).unwrap_err();
        assert!(e.contains('%'), "{e}");
        assert!(scripts(&DataDirs::new(r#"C:\Users\a"b\locaDev"#.into())).is_err());
    }

    #[test]
    fn install_copies_only_when_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let shim = tmp.path().join("locadev-shim.exe");
        std::fs::write(&shim, "v1").unwrap();
        assert!(!ready(&d));
        install(&d, &shim).unwrap();
        for n in SHIMS {
            assert_eq!(std::fs::read_to_string(d.bin().join(n)).unwrap(), "v1");
        }
        assert!(d.bin().join("composer.bat").is_file());
        assert!(d.bin().join("npm.cmd").is_file());
        assert!(!ready(&d), "shims.json is still missing");
        write_config(&d, &Config::default()).unwrap();
        assert!(ready(&d));
        let before = std::fs::metadata(d.bin().join("php.exe"))
            .unwrap()
            .modified()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        install(&d, &shim).unwrap();
        let after = std::fs::metadata(d.bin().join("php.exe"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after);
        std::fs::write(&shim, "v2").unwrap();
        install(&d, &shim).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.bin().join("node.exe")).unwrap(),
            "v2"
        );
    }

    #[test]
    fn busy_file_renamed_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let shim = tmp.path().join("locadev-shim.exe");
        std::fs::write(&shim, "v1").unwrap();
        // A folder in the way: copying onto it fails, as a running exe does on Windows.
        std::fs::create_dir_all(d.bin().join("php.exe")).unwrap();
        install(&d, &shim).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.bin().join("php.exe")).unwrap(),
            "v1"
        );
        assert!(
            d.bin().join("php.old-1.exe").is_dir(),
            "still busy, so it stays"
        );
        // Gone files aside are cleaned up on the next run.
        std::fs::remove_dir(d.bin().join("php.old-1.exe")).unwrap();
        std::fs::write(d.bin().join("node.old-3.exe"), "x").unwrap();
        install(&d, &shim).unwrap();
        assert!(!d.bin().join("node.old-3.exe").exists());
    }

    #[test]
    fn built_shim_is_in_the_source_target() {
        let d = DataDirs::new("/data".into());
        assert_eq!(
            built_shim(&d),
            d.source()
                .join("target")
                .join("release")
                .join("locadev-shim.exe")
        );
    }
}
