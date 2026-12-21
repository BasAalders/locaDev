//! First-run setup: download the tools, write the config, trust the local CA,
//! start nginx. Each step reports progress to the window (`setup-progress`).

use crate::{AppState, certs};
use locadev_core::paths::DataDirs;
use locadev_core::ports::check_ports;
use locadev_core::setup::{
    Part, install_tool, missing_parts, write_cloudflared_config, write_composer_bat,
    write_nginx_conf, write_php_ini,
};
use locadev_core::tools::{ToolSpec, php_from_releases_json, pinned_tools};
use serde::Serialize;
use std::io::Read;
use tauri::{AppHandle, Emitter, Manager};

pub(crate) const PHP_RELEASES: &str = "https://windows.php.net/downloads/releases/releases.json";

#[derive(Serialize, Clone)]
pub struct Progress {
    pub step: String,
    pub done: u32,
    pub total: u32,
    /// Bytes downloaded of this step, and of how many (0 if unknown).
    pub bytes: u64,
    pub size: u64,
}

#[derive(Serialize)]
pub struct PortInUse {
    pub port: u16,
    pub owner: Option<String>,
}

#[derive(Serialize)]
pub struct SetupStatus {
    pub needed: bool,
    /// A web-server part is missing (`setup::first_run`): nothing is served until setup runs.
    pub first_run: bool,
    pub busy_ports: Vec<PortInUse>,
    pub nginx_running: bool,
    pub error: Option<String>,
    /// Problems at start that don't stop the app.
    pub warnings: Vec<String>,
}

/// The ports nginx needs. Not the control port: the app itself holds that one.
pub const WEB_PORTS: [u16; 2] = [80, 443];

/// Web ports another program holds (only meaningful while our nginx is not running).
pub fn busy_ports() -> Vec<PortInUse> {
    check_ports(&WEB_PORTS)
        .into_iter()
        .map(|port| PortInUse { port, owner: None })
        .collect()
}

pub(crate) fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent("locaDev")
        .build()
        .map_err(|e| e.to_string())
}

pub(crate) fn download(
    app: &AppHandle,
    url: &str,
    mut p: Progress,
    event: &str,
) -> Result<Vec<u8>, String> {
    let mut resp = client()?
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("could not download {url}: {e}"))?;
    p.size = resp.content_length().unwrap_or(0);
    let mut out = Vec::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("the download of {url} broke off: {e}"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        p.bytes = out.len() as u64;
        let _ = app.emit(event, p.clone());
    }
    Ok(out)
}

/// Runs every step that is still needed. Blocking: call off the main thread.
pub fn run(app: &AppHandle, dirs: &DataDirs, default_php: &str) -> Result<(), String> {
    let missing = missing_parts(dirs, default_php);
    let mut downloads: Vec<(String, ToolSpec, Option<String>)> = Vec::new();
    for part in &missing {
        match part {
            Part::Nginx => downloads.push(("nginx".into(), pinned("nginx"), None)),
            Part::Mkcert => downloads.push(("mkcert".into(), pinned("mkcert"), None)),
            Part::Php(minor) => {
                let json = client()?
                    .get(PHP_RELEASES)
                    .send()
                    .and_then(|r| r.error_for_status())
                    .and_then(|r| r.text())
                    .map_err(|e| format!("could not read PHP's list of releases: {e}"))?;
                let spec = php_from_releases_json(&json, minor).map_err(|e| e.to_string())?;
                downloads.push((format!("PHP {}", spec.version), spec, Some(minor.clone())));
            }
            Part::Composer => downloads.push(("Composer".into(), pinned("composer"), None)),
            Part::Node => downloads.push(("Node".into(), pinned("node"), None)),
            Part::MariaDb => downloads.push(("MariaDB".into(), pinned("mariadb"), None)),
            Part::Meilisearch => {
                downloads.push(("Meilisearch".into(), pinned("meilisearch"), None))
            }
            Part::Mailpit => downloads.push(("Mailpit".into(), pinned("mailpit"), None)),
            Part::Cloudflared => downloads.push((
                "cloudflared (Share to phone)".into(),
                pinned("cloudflared"),
                None,
            )),
            Part::WpCli => downloads.push(("WP-CLI (WordPress)".into(), pinned("wp-cli"), None)),
            Part::Redis => downloads.push(("Redis".into(), pinned("redis"), None)),
            Part::NginxConfig | Part::Ca => {}
        }
    }
    let total = downloads.len() as u32 + 3;
    let mut done = 0;
    let step = |name: &str, done: u32| Progress {
        step: name.into(),
        done,
        total,
        bytes: 0,
        size: 0,
    };
    for (name, spec, minor) in &downloads {
        let _ = app.emit("setup-progress", step(name, done));
        let bytes = download(app, &spec.url, step(name, done), "setup-progress")?;
        install_tool(dirs, spec, minor.as_deref(), &bytes).map_err(|e| format!("{e:#}"))?;
        done += 1;
    }

    let _ = app.emit("setup-progress", step("Settings", done));
    write_nginx_conf(dirs).map_err(|e| format!("could not write nginx's settings: {e:#}"))?;
    write_php_ini(dirs, default_php).map_err(|e| format!("could not write php.ini: {e:#}"))?;
    if dirs.tool("composer").join("composer.phar").is_file() {
        write_composer_bat(dirs).map_err(|e| format!("could not write composer.bat: {e}"))?;
    }
    if dirs.tool("cloudflared").join("cloudflared.exe").is_file() {
        write_cloudflared_config(dirs)
            .map_err(|e| format!("could not write cloudflared's settings: {e}"))?;
    }
    done += 1;

    let _ = app.emit("setup-progress", step("Local certificate authority", done));
    certs::ensure_ca(dirs)?;
    done += 1;

    let _ = app.emit("setup-progress", step("Web server", done));
    start_services(app)?;
    done += 1;
    let _ = app.emit("setup-progress", step("Done", done));
    Ok(())
}

fn pinned(id: &str) -> ToolSpec {
    pinned_tools()
        .into_iter()
        .find(|t| t.id == id)
        .expect("pinned tool")
}

/// Starts nginx with every site off (after a port check), then Mailpit.
/// Mailpit not starting is a warning, not an error: sites work without it.
pub fn start_services(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    if !sites.effects.nginx_running() {
        start_nginx(&mut sites)?;
    }
    if let Err(e) = sites.effects.start_mailpit() {
        drop(sites);
        crate::warn(app, format!("Mail catching is off: {e}"));
    }
    Ok(())
}

fn start_nginx(
    sites: &mut locadev_core::sites::Sites<crate::effects::RealEffects>,
) -> Result<(), String> {
    let busy = check_ports(&WEB_PORTS);
    if !busy.is_empty() {
        let list: Vec<String> = busy.iter().map(u16::to_string).collect();
        return Err(format!(
            "port {} is already used by another program (IIS, Skype or another dev tool?). Stop it, then try again.",
            list.join(" and ")
        ));
    }
    write_nginx_conf(&sites.dirs)
        .map_err(|e| format!("could not write nginx's settings: {e:#}"))?;
    use locadev_core::sites::Effects;
    sites.effects.nginx_test()?;
    sites.effects.start_nginx()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_control_port_is_never_reported_busy() {
        // The app binds this port itself at start.
        let own = std::net::TcpListener::bind(("127.0.0.1", 47801)).ok();
        assert!(busy_ports().iter().all(|p| p.port != 47801));
        assert_eq!(WEB_PORTS, [80, 443]);
        drop(own);
    }
}
