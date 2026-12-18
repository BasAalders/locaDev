//! Which program the shim runs: the PHP of the site the terminal is in,
//! else the default PHP; or the app's Node.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// `bin\shims.json`, written by the app (`locadev_core::shims`).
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

#[derive(Debug, PartialEq)]
pub struct Launch {
    pub exe: PathBuf,
    pub env: Vec<(String, String)>,
}

/// A path's folder names, lower-case, split on `\` and `/`, without empty
/// parts: `C:\Sites\Shop\` and `c:/sites/shop` are the same.
fn parts(p: &Path) -> Vec<String> {
    let text = p.to_string_lossy();
    // `\\?\C:\…` is the same folder as `C:\…`.
    text.strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .split(['\\', '/'])
        .filter(|c| !c.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The deepest site whose folder holds `cwd` (or is it).
pub fn site_for<'a>(cfg: &'a ShimConfig, cwd: &Path) -> Option<&'a ShimSite> {
    let here = parts(cwd);
    cfg.sites
        .iter()
        .map(|s| (parts(&s.path), s))
        .filter(|(p, _)| !p.is_empty() && here.starts_with(p))
        .max_by_key(|(p, _)| p.len())
        .map(|(_, s)| s)
}

fn exe(base: &str) -> String {
    format!("{base}{}", std::env::consts::EXE_SUFFIX)
}

/// The program to run for `tool` (`php` or `node`) in `cwd`.
pub fn launch(tool: &str, cfg: &ShimConfig, cwd: &Path) -> Result<Launch, String> {
    match tool.to_ascii_lowercase().as_str() {
        "php" => {
            let site = site_for(cfg, cwd);
            let minor = site.map_or(cfg.default_php.as_str(), |s| s.php.as_str());
            let dir = cfg.php_root.join(minor);
            let exe = dir.join(exe("php"));
            if !exe.is_file() {
                let whose = match site {
                    Some(s) => format!("used by {}", s.name),
                    None => "the default".to_string(),
                };
                return Err(format!(
                    "locaDev: PHP {minor} ({whose}) is not installed. Install it on locaDev's PHP page."
                ));
            }
            Ok(Launch {
                exe,
                env: vec![
                    ("PHPRC".into(), dir.to_string_lossy().into_owned()),
                    ("PHP_INI_SCAN_DIR".into(), String::new()),
                ],
            })
        }
        "node" => {
            if !cfg.node.is_file() {
                return Err(
                    "locaDev: Node is not installed. Run Set up on locaDev's Sites page.".into(),
                );
            }
            Ok(Launch {
                exe: cfg.node.clone(),
                env: Vec::new(),
            })
        }
        other => Err(format!(
            "locaDev: the shim does not know the program {other}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str, path: &str, php: &str) -> ShimSite {
        ShimSite {
            name: name.into(),
            path: path.into(),
            php: php.into(),
        }
    }

    fn cfg(root: &Path, sites: Vec<ShimSite>) -> ShimConfig {
        ShimConfig {
            php_root: root.join("php"),
            node: root.join("node").join(exe("node")),
            default_php: "8.4".into(),
            sites,
        }
    }

    fn name_for(c: &ShimConfig, cwd: &str) -> Option<String> {
        site_for(c, Path::new(cwd)).map(|s| s.name.clone())
    }

    #[test]
    fn deepest_site_wins() {
        let c = cfg(
            Path::new("/x"),
            vec![
                site("all", r"C:\Sites", "8.2"),
                site("shop", r"C:\Sites\shop", "8.3"),
            ],
        );
        assert_eq!(
            name_for(&c, r"C:\Sites\shop\app\Models").as_deref(),
            Some("shop")
        );
        assert_eq!(name_for(&c, r"C:\Sites\blog").as_deref(), Some("all"));
        assert_eq!(name_for(&c, r"C:\Sites").as_deref(), Some("all"));
    }

    #[test]
    fn case_and_trailing_slash_ignored() {
        let c = cfg(
            Path::new("/x"),
            vec![site("shop", r"C:\Sites\Shop\", "8.3")],
        );
        assert_eq!(name_for(&c, r"c:\sites\shop\app").as_deref(), Some("shop"));
        assert_eq!(name_for(&c, r"c:/sites/SHOP").as_deref(), Some("shop"));
        assert_eq!(name_for(&c, r"\\?\C:\Sites\shop").as_deref(), Some("shop"));
    }

    #[test]
    fn sibling_prefix_is_not_inside() {
        let c = cfg(Path::new("/x"), vec![site("shop", r"C:\Sites\shop", "8.3")]);
        assert_eq!(name_for(&c, r"C:\Sites\shop2"), None);
        assert_eq!(name_for(&c, r"C:\Sites"), None);
    }

    #[test]
    fn outside_any_site_uses_default() {
        let tmp = std::env::temp_dir().join(format!("shim-test-{}", std::process::id()));
        let dir = tmp.join("php").join("8.4");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(exe("php")), "").unwrap();
        let c = cfg(&tmp, vec![site("shop", r"C:\Sites\shop", "8.3")]);
        let l = launch("php", &c, Path::new(r"D:\elsewhere")).unwrap();
        assert_eq!(l.exe, dir.join(exe("php")));
        assert_eq!(
            l.env,
            [
                ("PHPRC".to_string(), dir.to_string_lossy().into_owned()),
                ("PHP_INI_SCAN_DIR".to_string(), String::new()),
            ]
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missing_php_names_site_and_version() {
        let c = cfg(
            Path::new("/nowhere"),
            vec![site("shop", r"C:\Sites\shop", "8.3")],
        );
        let e = launch("php", &c, Path::new(r"C:\Sites\shop")).unwrap_err();
        assert_eq!(
            e,
            "locaDev: PHP 8.3 (used by shop) is not installed. Install it on locaDev's PHP page."
        );
        let e = launch("PHP", &c, Path::new(r"C:\other")).unwrap_err();
        assert!(
            e.starts_with("locaDev: PHP 8.4 (the default) is not installed"),
            "{e}"
        );
        let e = launch("node", &c, Path::new(r"C:\other")).unwrap_err();
        assert!(e.contains("Node is not installed"), "{e}");
        assert!(launch("ruby", &c, Path::new(r"C:\other")).is_err());
    }

    #[test]
    fn fixture_parses() {
        let c: ShimConfig = serde_json::from_str(include_str!("../fixtures/shims.json")).unwrap();
        assert_eq!(c.default_php, "8.4");
        assert_eq!(c.sites.len(), 2);
        assert_eq!(
            name_for(&c, r"c:\sites\shop\public").as_deref(),
            Some("shop")
        );
    }
}
