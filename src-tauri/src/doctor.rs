//! The Doctor page (M7 design, feature 11): gathers the facts, lets the core
//! judge them, and runs the fixes it offers.

use crate::commands::{read_sites, with_sites};
use crate::sys::env_path;
use locadev_core::certinfo::{days_left, not_after};
use locadev_core::config::{Config, SiteKind};
use locadev_core::doctor::{self, CertFact, Check, DOCTOR_PORTS, Facts, FixId};
use locadev_core::paths::DataDirs;
use locadev_core::ports;
use locadev_core::sites::{Effects, HostsSync};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Free bytes on the drive that holds `dir`: the disk with the longest
/// mount point `dir` is under.
pub(crate) fn disk_free(dir: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    let dir = dir.to_string_lossy().to_ascii_lowercase();
    disks
        .iter()
        .filter(|d| dir.starts_with(&d.mount_point().to_string_lossy().to_ascii_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// The PATH facts: is `bin` first on the user PATH, and which tools on the
/// system PATH win over it.
fn path_facts(dirs: &DataDirs) -> (Option<bool>, Vec<String>) {
    use locadev_core::pathswitch::{scan, split};
    let (Ok(user), Ok(system)) = (env_path::read_user(), env_path::read_system()) else {
        return (None, Vec::new());
    };
    let var = |n: &str| std::env::var(n).ok();
    let user = user.value.unwrap_or_default();
    let first = doctor::bin_is_first(&user, &dirs.bin().to_string_lossy(), &var);
    let mut shadowed: Vec<String> = Vec::new();
    let found = scan(
        &split(&user),
        &split(system.value.as_deref().unwrap_or("")),
        &var,
        &dirs.root,
    );
    for t in found
        .iter()
        .filter(|f| f.system)
        .flat_map(|f| f.tools.iter())
    {
        let label = crate::pathcmd::tool_label(*t).to_string();
        if !shadowed.contains(&label) {
            shadowed.push(label);
        }
    }
    (Some(first), shadowed)
}

/// What only the running app knows, taken under the sites lock.
struct Gathered {
    cfg: Config,
    dirs: DataDirs,
    cert_files: Vec<(String, PathBuf)>,
    running: Vec<String>,
    control_up: bool,
    nginx_running: bool,
    nginx_test_error: Option<String>,
}

#[tauri::command]
pub async fn doctor_checks(app: AppHandle) -> Vec<Check> {
    // Under the sites lock only what needs it: the config, what runs, and
    // nginx -t (a site switching meanwhile would show half-written files).
    let g = read_sites(app, |state, sites| Gathered {
        cfg: sites.cfg.clone(),
        dirs: sites.dirs.clone(),
        cert_files: sites
            .cfg
            .sites
            .iter()
            .map(|s| (s.name.clone(), sites.cert_files(&s.name).0))
            .collect(),
        running: sites
            .effects
            .running_pids()
            .into_iter()
            .map(|(n, _)| n)
            .collect(),
        control_up: state.control_up.load(std::sync::atomic::Ordering::Relaxed),
        nginx_running: sites.effects.nginx_running(),
        // As starting nginx does: its log folders first, or -t fails.
        nginx_test_error: sites
            .make_log_dirs()
            .and_then(|()| sites.effects.nginx_check())
            .err(),
    })
    .await;
    let facts = tauri::async_runtime::spawn_blocking(move || facts(g))
        .await
        .expect("Doctor's checks don't panic");
    doctor::run(&facts)
}

/// The rest of the facts: ports, certificates, the hosts file, PATH, disk.
fn facts(g: Gathered) -> Facts {
    let (cfg, dirs) = (&g.cfg, &g.dirs);
    let list: Vec<(u16, String)> = DOCTOR_PORTS
        .iter()
        .map(|(p, w)| (*p, w.to_string()))
        .collect();
    let all: Vec<u16> = list.iter().map(|(p, _)| *p).collect();
    let now = now_secs();
    let certs = g
        .cert_files
        .into_iter()
        .map(|(site, file)| CertFact {
            site,
            days_left: std::fs::read_to_string(file)
                .ok()
                .and_then(|pem| not_after(&pem))
                .map(|end| days_left(end, now)),
        })
        .collect();
    let hosts_names = std::fs::read_to_string(locadev_core::hosts_file::system_hosts_path())
        .ok()
        .map(|t| doctor::names_on_localhost(&t));
    let path_switch_on = cfg.settings.path_switch.is_some();
    let (bin_first, shadowed) = if path_switch_on {
        path_facts(dirs)
    } else {
        (None, Vec::new())
    };
    Facts {
        nginx_running: g.nginx_running,
        nginx_test_error: g.nginx_test_error,
        ports: ports::classify(
            list,
            &g.running,
            cfg.settings.control_port,
            g.control_up,
            &ports::check_ports(&all),
        ),
        sites: cfg.sites.iter().map(|s| s.name.clone()).collect(),
        hosts_names,
        ca_trusted: locadev_core::setup::ca_marker(dirs).is_file(),
        certs,
        missing_parts: locadev_core::setup::missing_parts(dirs, &cfg.settings.default_php)
            .iter()
            .map(doctor::part_label)
            .collect(),
        site_php: cfg
            .sites
            .iter()
            .filter(|s| !matches!(s.kind(), SiteKind::Node | SiteKind::Proxy))
            .map(|s| (s.name.clone(), s.php.clone()))
            .collect(),
        installed_php: crate::php::installed_php(dirs),
        path_switch_on,
        bin_first,
        shadowed,
        disk_free: disk_free(&dirs.root),
    }
}

/// Runs the fix of a check. Set up is not one: the window opens Setup.
#[tauri::command]
pub async fn doctor_fix(app: AppHandle, fix: FixId) -> Result<(), String> {
    match fix {
        FixId::SetUp => Err("Set up runs on the Setup page.".into()),
        FixId::RestartWebServer => {
            with_sites(app, |sites| {
                sites.make_log_dirs()?;
                sites.effects.restart_nginx()
            })
            .await
        }
        FixId::WriteHosts => {
            with_sites(app, |sites| match sites.effects.hosts_sync() {
                HostsSync::Done => Ok(()),
                HostsSync::Declined => Err(
                    "Windows asked for permission to change the hosts file and it was not given."
                        .into(),
                ),
                HostsSync::Failed(e) => Err(format!("The hosts file could not be changed: {e}")),
            })
            .await
        }
        FixId::RenewCerts => {
            with_sites(app, |sites| {
                let names: Vec<String> = sites.cfg.sites.iter().map(|s| s.name.clone()).collect();
                for name in &names {
                    let (cert, key) = sites.cert_files(name);
                    sites.effects.ensure_cert(name, &cert, &key)?;
                }
                sites
                    .effects
                    .nginx_test()
                    .map_err(|e| format!("nginx refused the new certificates:\n{e}"))?;
                if sites.effects.nginx_running() {
                    sites
                        .effects
                        .nginx_reload()
                        .map_err(|e| format!("nginx did not reload: {e}"))?;
                }
                Ok(())
            })
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_free_finds_the_drive_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(disk_free(dir.path()).is_some_and(|b| b > 0));
    }
}
