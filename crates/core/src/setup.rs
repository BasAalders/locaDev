//! First-run setup (design §6.2): which tools are missing, installing a
//! downloaded tool into the data folder, and writing nginx's and PHP's config.

use crate::paths::DataDirs;
use crate::tools::{ToolKind, ToolSpec, extract_zip, php_ini, verify_sha256};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `name.exe` on Windows.
pub fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Nginx,
    Mkcert,
    Php(String),
    NginxConfig,
    /// The local CA is made and trusted by Windows (`mkcert -install` succeeded).
    Ca,
    Composer,
    Node,
    MariaDb,
    Meilisearch,
    Mailpit,
    /// Share to phone (M3).
    Cloudflared,
    /// WordPress sites (M6b).
    WpCli,
    /// Redis for Laravel's cache, sessions and queues (M7).
    Redis,
}

/// A missing web-server part (nginx, mkcert, PHP, nginx's settings, the CA):
/// nothing can be served until setup runs. The tools M2 added only stop
/// their own service, so sites keep being served while they are missing.
pub fn first_run(missing: &[Part]) -> bool {
    missing.iter().any(|p| {
        matches!(
            p,
            Part::Nginx | Part::Mkcert | Part::Php(_) | Part::NginxConfig | Part::Ca
        )
    })
}

/// Written after `mkcert -install` succeeds.
pub fn ca_marker(dirs: &DataDirs) -> PathBuf {
    dirs.certs().join("ca").join("trusted")
}

/// Where a tool is installed: `tools/<id>`, or `tools/php/<minor>` for PHP.
pub fn tool_dir(dirs: &DataDirs, spec: &ToolSpec, php_minor: Option<&str>) -> PathBuf {
    match (spec.id, php_minor) {
        ("php", Some(minor)) => dirs.php(minor),
        _ => dirs.tools().join(spec.id),
    }
}

pub fn missing_parts(dirs: &DataDirs, default_php: &str) -> Vec<Part> {
    let mut out = Vec::new();
    if !dirs.tools().join("nginx").join(exe_name("nginx")).is_file() {
        out.push(Part::Nginx);
    }
    if !dirs
        .tools()
        .join("mkcert")
        .join(exe_name("mkcert"))
        .is_file()
    {
        out.push(Part::Mkcert);
    }
    if !dirs.php(default_php).join(exe_name("php-cgi")).is_file() {
        out.push(Part::Php(default_php.to_string()));
    }
    if !dirs
        .nginx_prefix()
        .join("conf")
        .join("nginx.conf")
        .is_file()
    {
        out.push(Part::NginxConfig);
    }
    if !ca_marker(dirs).is_file() {
        out.push(Part::Ca);
    }
    let tools = [
        (Part::Composer, dirs.tool("composer").join("composer.phar")),
        (Part::Node, dirs.tool("node").join(exe_name("node"))),
        (
            Part::MariaDb,
            dirs.tool("mariadb").join("bin").join(exe_name("mariadbd")),
        ),
        (
            Part::Meilisearch,
            dirs.tool("meilisearch").join(exe_name("meilisearch")),
        ),
        (
            Part::Mailpit,
            dirs.tool("mailpit").join(exe_name("mailpit")),
        ),
        (
            Part::Cloudflared,
            dirs.tool("cloudflared").join(exe_name("cloudflared")),
        ),
        (Part::WpCli, dirs.tool("wp-cli").join("wp-cli.phar")),
        (
            Part::Redis,
            dirs.tool("redis").join(exe_name("redis-server")),
        ),
    ];
    for (part, file) in tools {
        if !file.is_file() {
            out.push(part);
        }
    }
    out
}

/// Checks the download, then replaces the tool's folder. A bad download
/// leaves the installed version untouched.
pub fn install_tool(
    dirs: &DataDirs,
    spec: &ToolSpec,
    php_minor: Option<&str>,
    bytes: &[u8],
) -> Result<()> {
    install_tool_keep(dirs, spec, php_minor, bytes, &[])
}

/// As `install_tool`, but carries each of `keep` over from the old folder.
pub fn install_tool_keep(
    dirs: &DataDirs,
    spec: &ToolSpec,
    php_minor: Option<&str>,
    bytes: &[u8],
    keep: &[&str],
) -> Result<()> {
    if let Some(expected) = &spec.sha256 {
        verify_sha256(bytes, expected).with_context(|| format!("{} {}", spec.id, spec.version))?;
    }
    let dest = tool_dir(dirs, spec, php_minor);
    let parent = dest.parent().context("tool folder has no parent")?;
    std::fs::create_dir_all(parent)?;
    // Unpack beside the old version, then swap, so a failure keeps the old one.
    let fresh = with_suffix(&dest, ".new");
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh)?;
    let unpacked = match &spec.kind {
        ToolKind::Zip { strip_top_dir } => extract_zip(bytes, &fresh, *strip_top_dir),
        ToolKind::Exe { file_name } => {
            std::fs::write(fresh.join(file_name), bytes).map_err(Into::into)
        }
    };
    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&fresh);
        return Err(e.context(format!(
            "{} {} could not be unpacked",
            spec.id, spec.version
        )));
    }
    for name in keep {
        let from = dest.join(name);
        if from.is_file()
            && let Err(e) = std::fs::copy(&from, fresh.join(name))
        {
            let _ = std::fs::remove_dir_all(&fresh);
            return Err(anyhow::anyhow!("could not keep {name}: {e}"));
        }
    }
    let old = with_suffix(&dest, ".old");
    let _ = std::fs::remove_dir_all(&old);
    if dest.exists() {
        std::fs::rename(&dest, &old)?;
    }
    if let Err(e) = std::fs::rename(&fresh, &dest) {
        if old.exists() {
            let _ = std::fs::rename(&old, &dest);
        }
        return Err(e.into());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// nginx's prefix folder: `conf/` (with nginx's own mime.types and
/// fastcgi_params), `logs/`, `temp/`, `sites/`, and `conf/nginx.conf`.
pub fn write_nginx_conf(dirs: &DataDirs) -> Result<()> {
    let prefix = dirs.nginx_prefix();
    let conf = prefix.join("conf");
    for sub in ["conf", "logs", "temp", "sites"] {
        std::fs::create_dir_all(prefix.join(sub))?;
    }
    let shipped = dirs.tools().join("nginx").join("conf");
    for f in ["mime.types", "fastcgi_params"] {
        copy(&shipped.join(f), &conf.join(f))?;
    }
    let main = crate::nginx::render_main(&conf.join("mime.types"), &dirs.nginx_sites());
    std::fs::write(conf.join("nginx.conf"), main)?;
    Ok(())
}

/// Where the Xdebug switch puts Xdebug for PHP `minor`.
pub fn xdebug_file(dirs: &DataDirs, minor: &str) -> PathBuf {
    dirs.php(minor).join("ext").join("php_xdebug.dll")
}

/// Checks the download, then puts it in PHP `minor`'s `ext` folder in one
/// rename. A bad download leaves the old DLL.
pub fn install_xdebug(dirs: &DataDirs, minor: &str, spec: &ToolSpec, bytes: &[u8]) -> Result<()> {
    if let Some(expected) = &spec.sha256 {
        verify_sha256(bytes, expected).with_context(|| format!("Xdebug {}", spec.version))?;
    }
    put_ext_dll(&xdebug_file(dirs, minor), minor, bytes)
}

/// Puts an extension's DLL in PHP `minor`'s `ext` folder in one rename.
fn put_ext_dll(file: &Path, minor: &str, bytes: &[u8]) -> Result<()> {
    let ext = file.parent().context("the ext folder has no parent")?;
    if !ext.is_dir() {
        anyhow::bail!("PHP {minor} is not installed");
    }
    let fresh = with_suffix(file, ".new");
    std::fs::write(&fresh, bytes).with_context(|| format!("cannot write {}", fresh.display()))?;
    std::fs::rename(&fresh, file).map_err(|e| {
        let _ = std::fs::remove_file(&fresh);
        anyhow::anyhow!("cannot put {} in place: {e}", file.display())
    })
}

/// Where phpredis goes for PHP `minor`.
pub fn phpredis_file(dirs: &DataDirs, minor: &str) -> PathBuf {
    dirs.php(minor).join("ext").join("php_redis.dll")
}

/// Checks the download, then puts its `php_redis.dll` in PHP `minor`'s
/// `ext` folder. A bad download leaves what is there.
pub fn install_phpredis(dirs: &DataDirs, minor: &str, spec: &ToolSpec, bytes: &[u8]) -> Result<()> {
    use std::io::Read;
    if let Some(expected) = &spec.sha256 {
        verify_sha256(bytes, expected).with_context(|| format!("phpredis {}", spec.version))?;
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut dll = Vec::new();
    zip.by_name("php_redis.dll")
        .context("the download has no php_redis.dll")?
        .read_to_end(&mut dll)?;
    put_ext_dll(&phpredis_file(dirs, minor), minor, &dll)
}

/// `tools/php/8.4` → `tools/php/8.4.new` (not `8.new`).
fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    std::fs::copy(from, to)
        .map(|_| ())
        .with_context(|| format!("cannot copy {}", from.display()))
}

/// `tools\composer\composer.bat`, so `composer` works in a terminal whose
/// PATH has that folder and a `php` (Open terminal here).
/// cloudflared's own empty config (`{}`): an empty file is logged as an error.
pub fn write_cloudflared_config(dirs: &DataDirs) -> std::io::Result<()> {
    let file = dirs.cloudflared_config();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, "{}\n")
}

pub fn write_composer_bat(dirs: &DataDirs) -> std::io::Result<()> {
    let dir = dirs.tool("composer");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("composer.bat"),
        "@php \"%~dp0composer.phar\" %*\r\n",
    )
}

/// `php.ini` next to `php-cgi`, enabling the extensions that ship with it
/// and pointing curl and openssl at the CA bundle.
pub fn write_php_ini(dirs: &DataDirs, minor: &str) -> Result<()> {
    let dir = dirs.php(minor);
    let ext = dir.join("ext");
    let available: Vec<String> = std::fs::read_dir(&ext)
        .map(|r| {
            r.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let bundle = crate::cabundle::write_bundle(dirs)?;
    let ini = crate::cabundle::ini_with_ca(&php_ini(&ext, &available), &bundle);
    std::fs::write(dir.join("php.ini"), ini)?;
    ensure_php_error_log(dirs, minor)
}

/// Points an existing `php.ini` of `minor` at its `php-errors.log` (once;
/// the owner's own `error_log` stays) and makes the log's folder.
pub fn ensure_php_error_log(dirs: &DataDirs, minor: &str) -> Result<()> {
    let file = dirs.php(minor).join("php.ini");
    let Ok(ini) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    let log = dirs.php_errors_log(minor);
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let new = crate::phpini::ensure_error_log(&ini, &log);
    if new != ini {
        std::fs::write(&file, new)?;
    }
    Ok(())
}

/// `write_php_ini` for a PHP version that has none yet (only the default
/// version gets one at setup); an existing `php.ini` is left as it is.
pub fn ensure_php_ini(dirs: &DataDirs, minor: &str) -> Result<()> {
    if dirs.php(minor).join("php.ini").is_file() {
        return Ok(());
    }
    write_php_ini(dirs, minor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::pinned_tools;
    use std::io::Write;

    #[test]
    fn php_error_log_goes_into_an_existing_ini_and_its_folder_is_made() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path().to_path_buf());
        // No php.ini yet: nothing to do.
        ensure_php_error_log(&dirs, "8.4").unwrap();
        assert!(!dirs.php("8.4").join("php.ini").exists());
        std::fs::create_dir_all(dirs.php("8.4")).unwrap();
        std::fs::write(dirs.php("8.4").join("php.ini"), "memory_limit = 1G\n").unwrap();
        ensure_php_error_log(&dirs, "8.4").unwrap();
        let ini = std::fs::read_to_string(dirs.php("8.4").join("php.ini")).unwrap();
        assert!(ini.contains("error_log = "), "{ini}");
        assert!(ini.contains("php-errors.log"));
        assert!(dirs.php_errors_log("8.4").parent().unwrap().is_dir());
        assert_eq!(
            dirs.php_errors_log("8.4"),
            tmp.path()
                .join("logs")
                .join("php")
                .join("8.4")
                .join("php-errors.log")
        );
    }

    fn zip_of(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in entries {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn sha(b: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(b)
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect()
    }

    fn spec(id: &'static str) -> ToolSpec {
        pinned_tools().into_iter().find(|t| t.id == id).unwrap()
    }

    fn php_spec() -> ToolSpec {
        ToolSpec {
            id: "php",
            version: "8.4.15".into(),
            url: "x".into(),
            sha256: None,
            kind: ToolKind::Zip {
                strip_top_dir: false,
            },
        }
    }

    #[test]
    fn composer_bat_calls_the_phar_next_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let d = DataDirs::new(dir.path().into());
        write_composer_bat(&d).unwrap();
        let text = std::fs::read_to_string(d.tool("composer").join("composer.bat")).unwrap();
        assert_eq!(text, "@php \"%~dp0composer.phar\" %*\r\n");
    }

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x").unwrap();
    }

    #[test]
    fn everything_missing_on_a_new_pc_then_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        assert_eq!(
            missing_parts(&d, "8.4"),
            vec![
                Part::Nginx,
                Part::Mkcert,
                Part::Php("8.4".into()),
                Part::NginxConfig,
                Part::Ca,
                Part::Composer,
                Part::Node,
                Part::MariaDb,
                Part::Meilisearch,
                Part::Mailpit,
                Part::Cloudflared,
                Part::WpCli,
                Part::Redis
            ]
        );
        touch(&d.tool("composer").join("composer.phar"));
        touch(&d.tool("node").join(exe_name("node")));
        touch(&d.tool("mariadb").join("bin").join(exe_name("mariadbd")));
        touch(&d.tool("meilisearch").join(exe_name("meilisearch")));
        touch(&d.tool("mailpit").join(exe_name("mailpit")));
        touch(&d.tool("cloudflared").join(exe_name("cloudflared")));
        touch(&d.tool("wp-cli").join("wp-cli.phar"));
        touch(&d.tool("redis").join(exe_name("redis-server")));
        touch(&d.tools().join("nginx").join(exe_name("nginx")));
        touch(&d.tools().join("mkcert").join(exe_name("mkcert")));
        touch(&d.php("8.4").join(exe_name("php-cgi")));
        touch(&d.nginx_prefix().join("conf/nginx.conf"));
        assert_eq!(
            missing_parts(&d, "8.4"),
            vec![Part::Ca],
            "CA not trusted yet"
        );
        touch(&ca_marker(&d));
        assert!(missing_parts(&d, "8.4").is_empty());
    }

    #[test]
    fn missing_parts_lists_the_m2a_tools() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        touch(&d.tools().join("nginx").join(exe_name("nginx")));
        touch(&d.tools().join("mkcert").join(exe_name("mkcert")));
        touch(&d.php("8.4").join(exe_name("php-cgi")));
        touch(&d.nginx_prefix().join("conf/nginx.conf"));
        touch(&ca_marker(&d));
        assert_eq!(
            missing_parts(&d, "8.4"),
            vec![
                Part::Composer,
                Part::Node,
                Part::MariaDb,
                Part::Meilisearch,
                Part::Mailpit,
                Part::Cloudflared,
                Part::WpCli,
                Part::Redis
            ]
        );
        touch(&d.tool("composer").join("composer.phar"));
        touch(&d.tool("node").join(exe_name("node")));
        touch(&d.tool("mariadb").join("bin").join(exe_name("mariadbd")));
        touch(&d.tool("meilisearch").join(exe_name("meilisearch")));
        touch(&d.tool("mailpit").join(exe_name("mailpit")));
        touch(&d.tool("cloudflared").join(exe_name("cloudflared")));
        touch(&d.tool("wp-cli").join("wp-cli.phar"));
        touch(&d.tool("redis").join(exe_name("redis-server")));
        assert!(missing_parts(&d, "8.4").is_empty());
    }

    #[test]
    fn a_missing_cloudflared_is_a_part_but_not_a_first_run() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        assert!(missing_parts(&d, "8.4").contains(&Part::Cloudflared));
        touch(&d.tool("cloudflared").join(exe_name("cloudflared")));
        assert!(!missing_parts(&d, "8.4").contains(&Part::Cloudflared));
        assert!(!first_run(&[Part::Cloudflared]));
        write_cloudflared_config(&d).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.cloudflared_config()).unwrap(),
            "{}\n"
        );
        assert_eq!(
            d.cloudflared_config(),
            d.root.join("cloudflared").join("config.yml")
        );
    }

    #[test]
    fn missing_parts_lists_wp_cli() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        assert!(missing_parts(&d, "8.4").contains(&Part::WpCli));
        touch(&d.tool("wp-cli").join("wp-cli.phar"));
        assert!(!missing_parts(&d, "8.4").contains(&Part::WpCli));
        assert!(!first_run(&[Part::WpCli]));
    }

    #[test]
    fn missing_parts_lists_redis() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        assert!(missing_parts(&d, "8.4").contains(&Part::Redis));
        touch(&d.tool("redis").join(exe_name("redis-server")));
        assert!(!missing_parts(&d, "8.4").contains(&Part::Redis));
        assert!(!first_run(&[Part::Redis]));
    }

    #[test]
    fn only_the_web_server_parts_make_a_first_run() {
        assert!(!first_run(&[
            Part::Composer,
            Part::Node,
            Part::MariaDb,
            Part::Meilisearch,
            Part::Mailpit
        ]));
        assert!(!first_run(&[]));
        for p in [
            Part::Nginx,
            Part::Mkcert,
            Part::Php("8.4".into()),
            Part::NginxConfig,
            Part::Ca,
        ] {
            assert!(first_run(&[Part::Mailpit, p.clone()]), "{p:?}");
        }
    }

    #[test]
    fn data_dirs_for_tools_and_site_logs() {
        let d = DataDirs::new("/data".into());
        assert_eq!(d.tool("node"), d.tools().join("node"));
        assert_eq!(d.site_logs("shop"), d.logs().join("sites").join("shop"));
    }

    #[test]
    fn tool_dirs() {
        let d = DataDirs::new("/data".into());
        assert_eq!(tool_dir(&d, &spec("nginx"), None), d.tools().join("nginx"));
        assert_eq!(tool_dir(&d, &php_spec(), Some("8.4")), d.php("8.4"));
    }

    #[test]
    fn install_zip_replaces_old_version() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        touch(&d.tools().join("nginx/old.txt"));
        let z = zip_of(&[
            ("nginx-1.28.0/nginx.exe", "new"),
            ("nginx-1.28.0/conf/mime.types", "m"),
        ]);
        // A test zip: its checksum is not nginx's real one.
        let s = ToolSpec {
            sha256: None,
            ..spec("nginx")
        };
        install_tool(&d, &s, None, &z).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.tools().join("nginx/nginx.exe")).unwrap(),
            "new"
        );
        assert!(!d.tools().join("nginx/old.txt").exists());
    }

    #[test]
    fn bad_download_keeps_installed_version() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        touch(&d.php("8.4").join("php-cgi.exe"));
        let mut s = php_spec();
        s.sha256 = Some("00".repeat(32));
        assert!(install_tool(&d, &s, Some("8.4"), &zip_of(&[("php-cgi.exe", "new")])).is_err());
        assert_eq!(
            std::fs::read_to_string(d.php("8.4").join("php-cgi.exe")).unwrap(),
            "x"
        );
        // A damaged zip with a good checksum: also untouched.
        let junk = b"not a zip".to_vec();
        s.sha256 = Some(sha(&junk));
        assert!(install_tool(&d, &s, Some("8.4"), &junk).is_err());
        assert_eq!(
            std::fs::read_to_string(d.php("8.4").join("php-cgi.exe")).unwrap(),
            "x"
        );
    }

    #[test]
    fn update_keeps_php_ini() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let s = php_spec();
        install_tool(&d, &s, Some("8.4"), &zip_of(&[("php-cgi.exe", "old")])).unwrap();
        std::fs::write(d.php("8.4").join("php.ini"), "mine").unwrap();
        let newer = zip_of(&[("php-cgi.exe", "new")]);
        // A bad checksum: both old files stay.
        let bad = ToolSpec {
            sha256: Some("00".repeat(32)),
            ..php_spec()
        };
        assert!(install_tool_keep(&d, &bad, Some("8.4"), &newer, &["php.ini"]).is_err());
        assert_eq!(
            std::fs::read_to_string(d.php("8.4").join("php-cgi.exe")).unwrap(),
            "old"
        );
        assert_eq!(
            std::fs::read_to_string(d.php("8.4").join("php.ini")).unwrap(),
            "mine"
        );
        // A good one: the new exe, the kept ini.
        install_tool_keep(&d, &s, Some("8.4"), &newer, &["php.ini", "missing.txt"]).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.php("8.4").join("php-cgi.exe")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(d.php("8.4").join("php.ini")).unwrap(),
            "mine"
        );
        assert!(!d.php("8.4").join("missing.txt").exists());
    }

    #[test]
    fn install_exe_checks_sha_and_writes_file() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let mut s = spec("mkcert");
        assert!(install_tool(&d, &s, None, b"wrong").is_err());
        assert!(!d.tools().join("mkcert/mkcert.exe").exists());
        s.sha256 = Some(sha(b"exe"));
        install_tool(&d, &s, None, b"exe").unwrap();
        assert_eq!(
            std::fs::read(d.tools().join("mkcert/mkcert.exe")).unwrap(),
            b"exe"
        );
    }

    #[test]
    fn nginx_conf_uses_nginx_own_files() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        std::fs::create_dir_all(d.tools().join("nginx/conf")).unwrap();
        std::fs::write(d.tools().join("nginx/conf/mime.types"), "types {}").unwrap();
        std::fs::write(
            d.tools().join("nginx/conf/fastcgi_params"),
            "fastcgi_param A b;",
        )
        .unwrap();
        write_nginx_conf(&d).unwrap();
        let p = d.nginx_prefix();
        assert_eq!(
            std::fs::read_to_string(p.join("conf/fastcgi_params")).unwrap(),
            "fastcgi_param A b;"
        );
        assert!(p.join("conf/mime.types").exists());
        for sub in ["logs", "temp", "sites"] {
            assert!(p.join(sub).is_dir(), "{sub}");
        }
        let main = std::fs::read_to_string(p.join("conf/nginx.conf")).unwrap();
        assert!(main.contains("sites/*.conf"));
        assert!(main.contains("conf/mime.types"));
    }

    #[test]
    fn php_ini_lists_shipped_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        touch(&d.php("8.4").join("ext/php_curl.dll"));
        touch(&d.php("8.4").join("ext/php_mbstring.dll"));
        write_php_ini(&d, "8.4").unwrap();
        let ini = std::fs::read_to_string(d.php("8.4").join("php.ini")).unwrap();
        assert!(ini.contains("extension=curl") && ini.contains("extension=mbstring"));
        assert!(!ini.contains("extension=gd"));
        assert!(ini.contains("curl.cainfo = ") && ini.contains("openssl.cafile = "));
        assert!(crate::cabundle::bundle_path(&d).is_file());
    }

    #[test]
    fn a_php_without_its_ini_gets_one_and_an_existing_ini_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        touch(&d.php("8.3").join("ext/php_openssl.dll"));
        ensure_php_ini(&d, "8.3").unwrap();
        let ini = d.php("8.3").join("php.ini");
        assert!(
            std::fs::read_to_string(&ini)
                .unwrap()
                .contains("extension=openssl")
        );

        std::fs::write(&ini, "; the owner's own\n").unwrap();
        ensure_php_ini(&d, "8.3").unwrap();
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            "; the owner's own\n"
        );
    }

    fn xdebug_spec(sha: Option<String>) -> ToolSpec {
        ToolSpec {
            sha256: sha,
            ..crate::tools::xdebug_dll("8.4").unwrap()
        }
    }

    #[test]
    fn xdebug_goes_into_the_versions_ext_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        std::fs::create_dir_all(d.php("8.4").join("ext")).unwrap();
        install_xdebug(&d, "8.4", &xdebug_spec(Some(sha(b"dll"))), b"dll").unwrap();
        assert_eq!(std::fs::read(xdebug_file(&d, "8.4")).unwrap(), b"dll");
        assert!(xdebug_file(&d, "8.4").ends_with("php/8.4/ext/php_xdebug.dll"));
    }

    #[test]
    fn a_bad_xdebug_download_leaves_the_old_dll() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        std::fs::create_dir_all(d.php("8.4").join("ext")).unwrap();
        std::fs::write(xdebug_file(&d, "8.4"), b"old").unwrap();
        assert!(install_xdebug(&d, "8.4", &xdebug_spec(Some(sha(b"good"))), b"evil").is_err());
        assert_eq!(std::fs::read(xdebug_file(&d, "8.4")).unwrap(), b"old");
    }

    #[test]
    fn xdebug_needs_the_php_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        assert!(install_xdebug(&d, "8.4", &xdebug_spec(None), b"dll").is_err());
        assert!(!d.php("8.4").exists());
    }

    #[test]
    fn phpredis_takes_only_the_dll_from_its_zip() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        let ext = d.php("8.4").join("ext");
        std::fs::create_dir_all(&ext).unwrap();
        let spec = |bytes: &[u8]| ToolSpec {
            id: "phpredis",
            version: "6.3.0".into(),
            url: String::new(),
            sha256: Some(sha(bytes)),
            kind: ToolKind::Zip {
                strip_top_dir: false,
            },
        };
        let good = zip_of(&[("README.md", "r"), ("php_redis.dll", "dll")]);
        install_phpredis(&d, "8.4", &spec(&good), &good).unwrap();
        assert_eq!(std::fs::read(phpredis_file(&d, "8.4")).unwrap(), b"dll");
        assert_eq!(std::fs::read_dir(&ext).unwrap().count(), 1);
        // Changed, or without the DLL: the one in place stays.
        let evil = zip_of(&[("php_redis.dll", "evil")]);
        assert!(install_phpredis(&d, "8.4", &spec(&good), &evil).is_err());
        let none = zip_of(&[("README.md", "r")]);
        assert!(install_phpredis(&d, "8.4", &spec(&none), &none).is_err());
        assert_eq!(std::fs::read(phpredis_file(&d, "8.4")).unwrap(), b"dll");
        assert!(install_phpredis(&d, "8.3", &spec(&good), &good).is_err());
    }
}
