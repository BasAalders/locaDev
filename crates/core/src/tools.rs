//! Tools locaDev downloads into its data folder: nginx, mkcert, PHP,
//! Composer, Node, MariaDB, Meilisearch, Mailpit, cloudflared, WP-CLI and
//! Redis; Xdebug and phpredis per PHP version.

use anyhow::{Result, anyhow, bail};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolKind {
    Zip { strip_top_dir: bool },
    Exe { file_name: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub id: &'static str,
    pub version: String,
    pub url: String,
    pub sha256: Option<String>,
    pub kind: ToolKind,
}

/// Every tool but PHP, at pinned versions and checksums.
pub fn pinned_tools() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            id: "nginx",
            version: "1.28.0".into(),
            url: "https://nginx.org/download/nginx-1.28.0.zip".into(),
            sha256: Some(
                "db8c7a529f84c819702bd1c50926b27d961a48b4f72fc7c46b30314fc2bbfd7c".into(),
            ),
            kind: ToolKind::Zip {
                strip_top_dir: true,
            },
        },
        ToolSpec {
            id: "mkcert",
            version: "v1.4.4".into(),
            url: "https://github.com/FiloSottile/mkcert/releases/download/v1.4.4/mkcert-v1.4.4-windows-amd64.exe".into(),
            sha256: Some(
                "d2660b50a9ed59eada480750561c96abc2ed4c9a38c6a24d93e30e0977631398".into(),
            ),
            kind: ToolKind::Exe {
                file_name: "mkcert.exe",
            },
        },
        ToolSpec {
            id: "composer",
            version: "2.11.4".into(),
            url: "https://github.com/composer/composer/releases/download/2.11.4/composer.phar"
                .into(),
            // Hashed here: the release has no checksum file.
            sha256: Some(
                "564e8ef1c09f08d3e3244b652e61379ee5153a8ea014debce0490ac9f81ec8de".into(),
            ),
            kind: ToolKind::Exe {
                file_name: "composer.phar",
            },
        },
        ToolSpec {
            id: "node",
            version: "v26.15.1".into(),
            url: "https://nodejs.org/dist/v26.15.1/node-v26.15.1-win-x64.zip".into(),
            // From nodejs.org's SHASUMS256.txt.
            sha256: Some(
                "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e".into(),
            ),
            kind: ToolKind::Zip {
                strip_top_dir: true,
            },
        },
        ToolSpec {
            id: "mariadb",
            version: "12.3.4".into(),
            url: "https://archive.mariadb.org/mariadb-12.3.4/winx64-packages/mariadb-12.3.4-winx64.zip"
                .into(),
            // From MariaDB's download API (downloads.mariadb.org/rest-api).
            sha256: Some(
                "178020ae8ff7d0caf77b5a3ad7e33e574e13001352d31b02503f97224e4b1f77".into(),
            ),
            kind: ToolKind::Zip {
                strip_top_dir: true,
            },
        },
        ToolSpec {
            id: "meilisearch",
            version: "v1.60.2".into(),
            url: "https://github.com/meilisearch/meilisearch/releases/download/v1.60.2/meilisearch-windows-amd64.exe"
                .into(),
            // Hashed here: the release has no checksum file.
            sha256: Some(
                "30420749cf7b1f571f8225a56288871b8c33e2b7fb7e7f36ef2c138880c7e12f".into(),
            ),
            kind: ToolKind::Exe {
                file_name: "meilisearch.exe",
            },
        },
        ToolSpec {
            id: "mailpit",
            version: "v1.35.1".into(),
            url: "https://github.com/axllent/mailpit/releases/download/v1.35.1/mailpit-windows-amd64.zip"
                .into(),
            // Hashed here: the release has no checksum file.
            sha256: Some(
                "9d2c3cff5066130b4ec441a6d4e8bc53bc291ad9eaaab640ae120f912d708d27".into(),
            ),
            kind: ToolKind::Zip {
                strip_top_dir: false,
            },
        },
        ToolSpec {
            id: "cloudflared",
            version: "2026.12.2".into(),
            url: "https://github.com/cloudflare/cloudflared/releases/download/2026.12.2/cloudflared-windows-amd64.exe"
                .into(),
            // Hashed here: the release has no checksum file.
            sha256: Some(
                "6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264".into(),
            ),
            kind: ToolKind::Exe {
                file_name: "cloudflared.exe",
            },
        },
        ToolSpec {
            id: "wp-cli",
            version: "2.12.0".into(),
            url: "https://github.com/wp-cli/wp-cli/releases/download/v2.12.0/wp-cli-2.12.0.phar"
                .into(),
            // Checked against the release's .sha512.
            sha256: Some(
                "ce34ddd838f7351d6759068d09793f26755463b4a4610a5a5c0a97b68220d85c".into(),
            ),
            kind: ToolKind::Exe {
                file_name: "wp-cli.phar",
            },
        },
        ToolSpec {
            id: "redis",
            version: "8.12.2".into(),
            // github.com/redis-windows/redis-windows: Redis built for Windows
            // with MSYS2, released on GitHub for every Redis release.
            url: "https://github.com/redis-windows/redis-windows/releases/download/8.12.2/Redis-8.12.2-Windows-x64-msys2.zip"
                .into(),
            // Hashed here: the release has no checksum file.
            sha256: Some(
                "885bbe7c561448d65b7330a74b173a215a9003ef6299eaf765d6e0f9f775c16a".into(),
            ),
            kind: ToolKind::Zip {
                strip_top_dir: true,
            },
        },
    ]
}

/// Xdebug's official Windows DLL for PHP `minor`: non-thread-safe, x64,
/// built with the same compiler as windows.php.net's PHP (VS16 for 8.0-8.3,
/// VS17 from 8.4). Xdebug 3.5 supports PHP 8.2 and later; 8.0 and 8.1 stay
/// on 3.4. Versions from `git ls-remote --tags github.com/xdebug/xdebug`
/// (2026-12-21); checksums as published on xdebug.org/download/historical
/// and checked against the files (2026-12-22).
pub fn xdebug_dll(minor: &str) -> Result<ToolSpec> {
    let (version, vs, sha256) = match minor {
        "8.0" => (
            "3.4.7",
            "vs16",
            "c7ab12458cbc3019cdf4c13bf2fa76a5a05a30969bc31a84469e800143e97f9e",
        ),
        "8.1" => (
            "3.4.7",
            "vs16",
            "5d0b832c0b71880314e817563ffbe8ca0fa19329bde786e139d265e64787043a",
        ),
        "8.2" => (
            "3.5.3",
            "vs16",
            "b449eda7eeefc80c651fac334582c5f0877cd72cfe55fc1c5f0f98bf6a4edb94",
        ),
        "8.3" => (
            "3.5.3",
            "vs16",
            "4c80487592484c36d21a7006a53738dfc07884fc6867720ddc5c11559371cdce",
        ),
        "8.4" => (
            "3.5.3",
            "vs17",
            "a94d4fcfe4086a300b2decaf7c04e59f4981aa5e56992d48b55c5e49dfd9b9ee",
        ),
        "8.5" => (
            "3.5.3",
            "vs17",
            "0a0d52bf276dad7e5f90ac30a5110b3119d291b20c118be0cb7f5752064f1811",
        ),
        _ => bail!("locaDev has no Xdebug for PHP {minor}"),
    };
    Ok(ToolSpec {
        id: "xdebug",
        version: version.into(),
        url: format!("https://xdebug.org/files/php_xdebug-{version}-{minor}-nts-{vs}-x86_64.dll"),
        sha256: Some(sha256.into()),
        kind: ToolKind::Exe {
            file_name: "php_xdebug.dll",
        },
    })
}

/// phpredis (PHP's `redis` extension) for PHP `minor`: PECL's Windows build
/// from php.net, non-thread-safe x64. Hashed here (2026-12-22): php.net
/// lists no checksums for it.
pub fn phpredis_zip(minor: &str) -> Result<ToolSpec> {
    let version = "6.3.0";
    let (vs, sha256) = match minor {
        "8.0" => (
            "vs16",
            "9d3143049d3c27e715ea92a023dfab92389df985aec224d6ed9d092b4ba5ea9a",
        ),
        "8.1" => (
            "vs16",
            "952ec845408e343f273eab109e62a9c7732178d93985120736da4a171d41b9b0",
        ),
        "8.2" => (
            "vs16",
            "b2b730b99b97352212b338c01f7dde577857e31c5f8e1d011ec2871e63f8f87c",
        ),
        "8.3" => (
            "vs16",
            "519fc1bdf54323d3ab08443c66f77e783d314c13b532e27cc8b390def7f81b60",
        ),
        "8.4" => (
            "vs17",
            "6db881ed172703962002d7e02dacc8ddb3f789904c648fee3e6ceec1319679cd",
        ),
        "8.5" => (
            "vs17",
            "481d6d1af45060ab41af6abe250faa270276fc47a493badc2e178024cdf6e255",
        ),
        _ => bail!("locaDev has no phpredis for PHP {minor}"),
    };
    Ok(ToolSpec {
        id: "phpredis",
        version: version.into(),
        url: format!(
            "https://downloads.php.net/~windows/pecl/releases/redis/{version}/php_redis-{version}-{minor}-nts-{vs}-x64.zip"
        ),
        sha256: Some(sha256.into()),
        kind: ToolKind::Zip {
            strip_top_dir: false,
        },
    })
}

/// The newest non-thread-safe x64 build of PHP `minor` (e.g. `"8.4"`) in
/// windows.php.net's `releases.json`.
pub fn php_from_releases_json(json: &str, minor: &str) -> Result<ToolSpec> {
    let all: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| anyhow!("PHP's list of releases could not be read: {e}"))?;
    let rel = all
        .get(minor)
        .and_then(|v| v.as_object())
        .ok_or_else(|| anyhow!("PHP {minor} is not in PHP's list of Windows releases"))?;
    let version = rel
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("PHP {minor} has no version in the list"))?;
    let (_, build) = rel
        .iter()
        .find(|(k, _)| k.starts_with("nts-") && k.ends_with("-x64"))
        .ok_or_else(|| anyhow!("PHP {minor} has no 64-bit non-thread-safe build"))?;
    let path = build["zip"]["path"]
        .as_str()
        .ok_or_else(|| anyhow!("PHP {minor} build has no zip path"))?;
    let sha = build["zip"]["sha256"].as_str().map(str::to_string);
    Ok(ToolSpec {
        id: "php",
        version: version.to_string(),
        url: format!("https://windows.php.net/downloads/releases/{path}"),
        sha256: sha,
        kind: ToolKind::Zip {
            strip_top_dir: false,
        },
    })
}

/// The PHP minors (`8.4`) in `releases.json` that have a 64-bit
/// non-thread-safe build, newest first.
pub fn php_minors(json: &str) -> Result<Vec<String>> {
    let all: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| anyhow!("PHP's list of releases could not be read: {e}"))?;
    let obj = all
        .as_object()
        .ok_or_else(|| anyhow!("PHP's list of releases has an unexpected shape"))?;
    let key = |m: &str| -> Option<(u64, u64)> {
        let (a, b) = m.split_once('.')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    };
    let mut minors: Vec<((u64, u64), String)> = obj
        .iter()
        .filter(|(_, rel)| {
            rel.as_object().is_some_and(|r| {
                r.keys()
                    .any(|k| k.starts_with("nts-") && k.ends_with("-x64"))
            })
        })
        .filter_map(|(m, _)| Some((key(m)?, m.clone())))
        .collect();
    minors.sort_by_key(|m| std::cmp::Reverse(m.0));
    Ok(minors.into_iter().map(|(_, m)| m).collect())
}

/// Unpacks a zip into `dest`; refuses any entry that would land outside it.
pub fn extract_zip(bytes: &[u8], dest: &Path, strip_top_dir: bool) -> Result<()> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    // Check every entry before writing any of them.
    let mut plan = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let raw = entry.name().to_string();
        let rel = entry
            .enclosed_name()
            .ok_or_else(|| anyhow!("the download has an unsafe file path: {raw}"))?;
        let rel = if strip_top_dir {
            let mut parts = rel.components();
            parts.next();
            parts.as_path().to_path_buf()
        } else {
            rel
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        plan.push((i, rel, entry.is_dir()));
    }
    for (i, rel, is_dir) in plan {
        let out = dest.join(rel);
        if is_dir {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut entry = archive.by_index(i)?;
        let mut file = std::fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut file)?;
    }
    Ok(())
}

pub fn verify_sha256(bytes: &[u8], expected: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    let got: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !got.eq_ignore_ascii_case(expected.trim()) {
        bail!("the download is damaged or changed (checksum {got}, expected {expected})");
    }
    Ok(())
}

/// `php.ini` for local development; enables only extensions whose DLL exists.
pub fn php_ini(ext_dir: &Path, available: &[String]) -> String {
    const EXTS: [&str; 13] = [
        "curl",
        "fileinfo",
        "gd",
        "intl",
        "mbstring",
        "mysqli",
        "openssl",
        "pdo_mysql",
        "pdo_sqlite",
        "sqlite3",
        "zip",
        "exif",
        "sodium",
    ];
    let dir = ext_dir.to_string_lossy().replace('\\', "/");
    let mut ini = format!(
        "; Written by locaDev.\n\
         extension_dir = \"{dir}\"\n\
         memory_limit = 512M\n\
         upload_max_filesize = 128M\n\
         post_max_size = 128M\n\
         max_execution_time = 120\n\
         display_errors = On\n\
         error_reporting = E_ALL\n\
         SMTP = 127.0.0.1\n\
         smtp_port = 1025\n\n"
    );
    for ext in EXTS {
        let dll = format!("php_{ext}.dll");
        if available.iter().any(|a| a.eq_ignore_ascii_case(&dll)) {
            ini.push_str(&format!("extension={ext}\n"));
        }
    }
    ini
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const FIXTURE: &str = r#"{
      "8.3": {"version": "8.3.28",
              "ts-vs16-x64": {"zip": {"path": "php-8.3.28-Win32-vs16-x64.zip", "sha256": "11"}},
              "nts-vs16-x64": {"zip": {"path": "php-8.3.28-nts-Win32-vs16-x64.zip", "sha256": "22"}}},
      "8.4": {"version": "8.4.15",
              "ts-vs17-x64": {"zip": {"path": "php-8.4.15-Win32-vs17-x64.zip", "sha256": "cd"}},
              "nts-vs17-x86": {"zip": {"path": "php-8.4.15-nts-Win32-vs17-x86.zip", "sha256": "ef"}},
              "nts-vs17-x64": {"zip": {"path": "php-8.4.15-nts-Win32-vs17-x64.zip", "sha256": "ab"}}}
    }"#;

    fn zip_of(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in entries {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn pinned_tools_are_nginx_and_mkcert() {
        let t = pinned_tools();
        let nginx = t.iter().find(|t| t.id == "nginx").unwrap();
        assert_eq!(nginx.url, "https://nginx.org/download/nginx-1.28.0.zip");
        assert_eq!(
            nginx.kind,
            ToolKind::Zip {
                strip_top_dir: true
            }
        );
        assert_eq!(
            nginx.sha256.as_deref(),
            Some("db8c7a529f84c819702bd1c50926b27d961a48b4f72fc7c46b30314fc2bbfd7c")
        );
        let mkcert = t.iter().find(|t| t.id == "mkcert").unwrap();
        assert_eq!(
            mkcert.sha256.as_deref(),
            Some("d2660b50a9ed59eada480750561c96abc2ed4c9a38c6a24d93e30e0977631398")
        );
    }

    #[test]
    fn cloudflared_is_pinned_to_its_hash() {
        let t = pinned_tools();
        let c = t
            .iter()
            .find(|t| t.id == "cloudflared")
            .expect("cloudflared");
        assert_eq!(c.version, "2026.12.2");
        assert_eq!(
            c.url,
            "https://github.com/cloudflare/cloudflared/releases/download/2026.12.2/cloudflared-windows-amd64.exe"
        );
        assert_eq!(
            c.sha256.as_deref(),
            Some("6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264")
        );
        assert_eq!(
            c.kind,
            ToolKind::Exe {
                file_name: "cloudflared.exe"
            }
        );
    }

    #[test]
    fn pinned_tools_cover_m2a() {
        let t = pinned_tools();
        for id in [
            "nginx",
            "mkcert",
            "composer",
            "node",
            "mariadb",
            "meilisearch",
            "mailpit",
        ] {
            let s = t
                .iter()
                .find(|t| t.id == id)
                .unwrap_or_else(|| panic!("{id}"));
            assert!(s.url.starts_with("https://"), "{id}");
        }
        let node = t.iter().find(|t| t.id == "node").unwrap();
        assert!(node.url.contains("win-x64.zip"));
        assert_eq!(
            node.kind,
            ToolKind::Zip {
                strip_top_dir: true
            }
        );
        assert_eq!(
            t.iter().find(|t| t.id == "composer").unwrap().kind,
            ToolKind::Exe {
                file_name: "composer.phar"
            }
        );
    }

    #[test]
    fn wp_cli_is_pinned_with_a_checksum() {
        let wp = pinned_tools()
            .into_iter()
            .find(|t| t.id == "wp-cli")
            .unwrap();
        let sha = wp.sha256.unwrap();
        assert_eq!(sha.len(), 64);
        assert!(sha.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(
            wp.url
                .starts_with("https://github.com/wp-cli/wp-cli/releases/download/"),
            "{}",
            wp.url
        );
        assert_eq!(
            wp.kind,
            ToolKind::Exe {
                file_name: "wp-cli.phar"
            }
        );
    }

    #[test]
    fn redis_is_pinned_to_its_hash() {
        let r = pinned_tools()
            .into_iter()
            .find(|t| t.id == "redis")
            .unwrap();
        assert_eq!(r.version, "8.12.2");
        assert_eq!(
            r.url,
            "https://github.com/redis-windows/redis-windows/releases/download/8.12.2/Redis-8.12.2-Windows-x64-msys2.zip"
        );
        assert_eq!(
            r.sha256.as_deref(),
            Some("885bbe7c561448d65b7330a74b173a215a9003ef6299eaf765d6e0f9f775c16a")
        );
        assert_eq!(
            r.kind,
            ToolKind::Zip {
                strip_top_dir: true
            }
        );
    }

    #[test]
    fn mariadb_is_pinned_to_its_published_checksum() {
        let t = pinned_tools();
        let m = t.iter().find(|t| t.id == "mariadb").unwrap();
        assert_eq!(
            m.sha256.as_deref(),
            Some("178020ae8ff7d0caf77b5a3ad7e33e574e13001352d31b02503f97224e4b1f77")
        );
        assert!(m.url.ends_with("mariadb-12.3.4-winx64.zip"));
    }

    #[test]
    fn xdebug_dll_matches_each_php_build() {
        for (minor, want) in [
            (
                "8.0",
                "https://xdebug.org/files/php_xdebug-3.4.7-8.0-nts-vs16-x86_64.dll",
            ),
            (
                "8.1",
                "https://xdebug.org/files/php_xdebug-3.4.7-8.1-nts-vs16-x86_64.dll",
            ),
            (
                "8.2",
                "https://xdebug.org/files/php_xdebug-3.5.3-8.2-nts-vs16-x86_64.dll",
            ),
            (
                "8.3",
                "https://xdebug.org/files/php_xdebug-3.5.3-8.3-nts-vs16-x86_64.dll",
            ),
            (
                "8.4",
                "https://xdebug.org/files/php_xdebug-3.5.3-8.4-nts-vs17-x86_64.dll",
            ),
            (
                "8.5",
                "https://xdebug.org/files/php_xdebug-3.5.3-8.5-nts-vs17-x86_64.dll",
            ),
        ] {
            let s = xdebug_dll(minor).unwrap();
            assert_eq!(s.url, want, "{minor}");
            assert_eq!(s.id, "xdebug");
            assert_eq!(
                s.kind,
                ToolKind::Exe {
                    file_name: "php_xdebug.dll"
                }
            );
        }
        assert_eq!(xdebug_dll("8.4").unwrap().version, "3.5.3");
    }

    #[test]
    fn xdebug_for_an_unknown_php_is_refused() {
        for minor in ["7.4", "8.6", "9.0", "", "../8.4"] {
            let e = xdebug_dll(minor).unwrap_err().to_string();
            assert!(e.contains("Xdebug"), "{minor}: {e}");
        }
    }

    #[test]
    fn php_pick_from_fixture() {
        let t = php_from_releases_json(FIXTURE, "8.4").unwrap();
        assert_eq!(t.id, "php");
        assert_eq!(t.version, "8.4.15");
        assert_eq!(
            t.url,
            "https://windows.php.net/downloads/releases/php-8.4.15-nts-Win32-vs17-x64.zip"
        );
        assert_eq!(t.sha256.as_deref(), Some("ab"));
        assert_eq!(
            t.kind,
            ToolKind::Zip {
                strip_top_dir: false
            }
        );
    }

    #[test]
    fn minors_newest_first() {
        let json = FIXTURE.replacen(
            "{",
            r#"{"8.10": {"version": "8.10.0", "nts-vs17-x64": {"zip": {"path": "a.zip"}}},
                "8.2": {"version": "8.2.1", "ts-vs16-x64": {"zip": {"path": "b.zip"}}},
                "comment": "x","#,
            1,
        );
        assert_eq!(php_minors(&json).unwrap(), ["8.10", "8.4", "8.3"]);
        assert!(php_minors("not json").is_err());
    }

    #[test]
    fn php_unknown_minor_is_error() {
        assert!(php_from_releases_json(FIXTURE, "7.1").is_err());
        assert!(php_from_releases_json("not json", "8.4").is_err());
    }

    #[test]
    fn zip_strips_top_dir() {
        let dir = tempfile::tempdir().unwrap();
        let z = zip_of(&[
            ("nginx-1.28.0/nginx.exe", "exe"),
            ("nginx-1.28.0/conf/mime.types", "m"),
        ]);
        extract_zip(&z, dir.path(), true).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("nginx.exe")).unwrap(),
            "exe"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("conf/mime.types")).unwrap(),
            "m"
        );
        assert!(!dir.path().join("nginx-1.28.0").exists());
    }

    #[test]
    fn zip_keeps_layout_without_strip() {
        let dir = tempfile::tempdir().unwrap();
        extract_zip(&zip_of(&[("ext/php_gd.dll", "d")]), dir.path(), false).unwrap();
        assert!(dir.path().join("ext/php_gd.dll").exists());
    }

    #[test]
    fn zip_slip_refused() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("dest");
        let z = zip_of(&[("ok.txt", "1"), ("../evil.txt", "x")]);
        assert!(extract_zip(&z, &dest, false).is_err());
        assert!(!root.path().join("evil.txt").exists());
        assert!(
            !dest.join("ok.txt").exists(),
            "nothing written when any entry is bad"
        );
    }

    #[test]
    fn sha_mismatch_is_error() {
        // sha256("abc")
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        verify_sha256(b"abc", good).unwrap();
        verify_sha256(b"abc", &good.to_uppercase()).unwrap();
        assert!(verify_sha256(b"abd", good).is_err());
    }

    #[test]
    fn php_ini_only_enables_present_dlls() {
        let ini = php_ini(
            Path::new("C:/x/php/8.4/ext"),
            &["php_curl.dll".into(), "php_gd.dll".into()],
        );
        assert!(ini.contains("extension_dir = \"C:/x/php/8.4/ext\""));
        assert!(ini.contains("extension=curl\n"));
        assert!(ini.contains("extension=gd\n"));
        assert!(!ini.contains("extension=intl"));
        assert!(ini.contains("memory_limit = 512M"));
        assert!(ini.contains("smtp_port = 1025"));
    }

    #[test]
    fn php_extension_downloads_are_pinned_per_version() {
        let mut seen = std::collections::BTreeSet::new();
        for minor in ["8.0", "8.1", "8.2", "8.3", "8.4", "8.5"] {
            for s in [xdebug_dll(minor).unwrap(), phpredis_zip(minor).unwrap()] {
                let sha = s.sha256.unwrap_or_else(|| panic!("{} {minor}", s.id));
                assert!(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()));
                assert!(s.url.contains(&format!("-{minor}-nts-")), "{}", s.url);
                assert!(
                    seen.insert(sha),
                    "{} {minor}: another file's checksum",
                    s.id
                );
            }
        }
        assert_eq!(
            phpredis_zip("8.4").unwrap().url,
            "https://downloads.php.net/~windows/pecl/releases/redis/6.3.0/php_redis-6.3.0-8.4-nts-vs17-x64.zip"
        );
        assert!(phpredis_zip("../8.4").is_err());
    }
}
