//! The real `Effects`: nginx, the php-cgi pools, mkcert and the elevated
//! hosts helper, all as child processes of the app (so inside its Job Object).

use crate::certs;
use crate::sys::elevate;
use locadev_core::config::Site;
use locadev_core::devscript::DevProc;
use locadev_core::paths::DataDirs;
use locadev_core::php::{self, WORKERS};
use locadev_core::services::{DbNeed, Service};
use locadev_core::sites::{Effects, HostsSync};
use locadev_core::spawn::{StdSpawner, quiet};
use locadev_core::supervisor::{ProcSpec, ProcSpecStop, ProcState, Supervisor};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const NGINX: &str = "nginx";

/// How long nginx must stay up after start to count as started.
const START_GRACE: std::time::Duration = std::time::Duration::from_millis(300);

/// The last `n` non-empty lines of a log file (none if it cannot be read).
fn last_lines(path: &Path, n: usize) -> Vec<String> {
    let text = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    lines[lines.len().saturating_sub(n)..].to_vec()
}

pub struct RealEffects {
    pub dirs: DataDirs,
    pub sup: Supervisor<StdSpawner>,
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// nginx wants forward slashes and a trailing `/` on its prefix.
fn slash(p: &Path) -> String {
    let mut s = p.to_string_lossy().replace('\\', "/");
    if !s.ends_with('/') {
        s.push('/');
    }
    s
}

/// Runs a command to the end; `Err` has its output.
pub fn run_capture(exe: &Path, args: &[String], env: &[(&str, &Path)]) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = quiet(&mut cmd)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&out.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stdout));
    Err(text.trim().to_string())
}

impl RealEffects {
    pub fn new(dirs: DataDirs) -> Self {
        RealEffects {
            dirs,
            sup: Supervisor::new(StdSpawner::default()),
        }
    }

    pub fn nginx_exe(&self) -> PathBuf {
        self.dirs.tools().join("nginx").join(exe("nginx"))
    }

    fn nginx_args(&self, extra: &[&str]) -> Vec<String> {
        let mut a = vec![
            "-p".to_string(),
            slash(&self.dirs.nginx_prefix()),
            "-c".into(),
            "conf/nginx.conf".into(),
        ];
        a.extend(extra.iter().map(|s| s.to_string()));
        a
    }

    pub fn nginx_running(&self) -> bool {
        self.sup
            .status()
            .iter()
            .any(|p| p.name == NGINX && matches!(p.state, ProcState::Running { .. }))
    }

    pub fn start_nginx(&mut self) -> Result<(), String> {
        let spec = ProcSpec {
            name: NGINX.into(),
            exe: self.nginx_exe(),
            args: self.nginx_args(&[]),
            cwd: self.dirs.nginx_prefix(),
            env: vec![],
            log: self.dirs.logs().join("nginx.log"),
            graceful: Some(ProcSpecStop {
                exe: self.nginx_exe(),
                args: self.nginx_args(&["-s", "quit"]),
            }),
        };
        self.sup.start(spec).map_err(|e| e.to_string())?;
        // nginx exits at once on a bad config or a taken port; catch that
        // here instead of reporting a server that is not there.
        std::thread::sleep(START_GRACE);
        if self.nginx_running() {
            return Ok(());
        }
        let _ = self.sup.stop(NGINX);
        let mut why = last_lines(&self.dirs.nginx_prefix().join("logs").join("error.log"), 5);
        if why.is_empty() {
            why = last_lines(&self.dirs.logs().join("nginx.log"), 5);
        }
        Err(format!(
            "nginx stopped right after it started: {}",
            why.join("\n")
        ))
    }

    pub fn stop_all(&mut self) {
        self.sup.stop_all();
    }
}

impl Effects for RealEffects {
    fn hosts_sync(&mut self) -> HostsSync {
        elevate::run_hosts_sync(&self.dirs.root)
    }

    fn ensure_cert(&mut self, name: &str, cert: &Path, key: &Path) -> Result<(), String> {
        certs::ensure_site(&self.dirs, name, cert, key)
    }

    fn nginx_test(&mut self) -> Result<(), String> {
        run_capture(&self.nginx_exe(), &self.nginx_args(&["-t"]), &[])
    }

    fn nginx_reload(&mut self) -> Result<(), String> {
        if !self.nginx_running() {
            return self.start_nginx();
        }
        run_capture(&self.nginx_exe(), &self.nginx_args(&["-s", "reload"]), &[])
    }

    fn start_pool(&mut self, version: &str) -> Result<(), String> {
        let dir = self.dirs.php(version);
        let ports = php::pool_ports(version, WORKERS);
        let busy = locadev_core::ports::check_ports(&ports);
        if !busy.is_empty() {
            return Err(format!("port {busy:?} is already used by another program"));
        }
        for (i, port) in ports.iter().enumerate() {
            let spec = ProcSpec {
                name: format!("php-{version}-{i}"),
                exe: dir.join(exe("php-cgi")),
                args: vec![
                    "-b".into(),
                    format!("127.0.0.1:{port}"),
                    "-c".into(),
                    dir.join("php.ini").to_string_lossy().into_owned(),
                ],
                cwd: dir.clone(),
                env: vec![("PHP_FCGI_MAX_REQUESTS".into(), "0".into())],
                log: self.dirs.logs().join(format!("php-{version}-{i}.log")),
                graceful: None,
            };
            if let Err(e) = self.sup.start(spec) {
                let _ = self.stop_pool(version);
                return Err(e.to_string());
            }
        }
        Ok(())
    }

    fn stop_pool(&mut self, version: &str) -> Result<(), String> {
        for i in 0..WORKERS {
            self.sup
                .stop(&format!("php-{version}-{i}"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn start_service(&mut self, _s: Service) -> Result<(), String> {
        Err("not yet".into())
    }

    fn stop_service(&mut self, _s: Service) -> Result<(), String> {
        Err("not yet".into())
    }

    fn ensure_database(&mut self, _n: &DbNeed) -> Result<(), String> {
        Err("not yet".into())
    }

    fn start_dev(
        &mut self,
        _site: &Site,
        _cert: &Path,
        _key: &Path,
        procs: &[DevProc],
    ) -> Vec<String> {
        procs
            .iter()
            .map(|p| format!("{}: not yet", p.name))
            .collect()
    }

    fn stop_dev(&mut self, _site: &str) {}
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn fake_nginx(script: &str) -> (tempfile::TempDir, RealEffects) {
        let dir = tempfile::tempdir().unwrap();
        let mut fx = RealEffects::new(DataDirs::new(dir.path().to_path_buf()));
        fx.sup =
            Supervisor::new(StdSpawner::default()).with_stop_timeout(Duration::from_millis(200));
        std::fs::create_dir_all(fx.nginx_exe().parent().unwrap()).unwrap();
        std::fs::create_dir_all(fx.dirs.logs()).unwrap();
        std::fs::create_dir_all(fx.dirs.nginx_prefix().join("logs")).unwrap();
        std::fs::write(
            fx.nginx_exe(),
            format!("#!/bin/sh\ncase \"$*\" in *-s*) exit 0;; esac\n{script}\n"),
        )
        .unwrap();
        std::fs::set_permissions(fx.nginx_exe(), std::fs::Permissions::from_mode(0o755)).unwrap();
        (dir, fx)
    }

    #[test]
    fn nginx_that_dies_at_start_is_an_error_with_its_log() {
        let (_d, mut fx) = fake_nginx(
            "echo '[emerg] bind() to 127.0.0.1:443 failed' >> \"$(dirname \"$0\")/../../nginx/logs/error.log\"; exit 1",
        );
        let err = fx.start_nginx().unwrap_err();
        assert!(err.contains("bind() to 127.0.0.1:443 failed"), "{err}");
    }

    #[test]
    fn nginx_that_keeps_running_is_started() {
        let (_d, mut fx) = fake_nginx("exec sleep 30");
        fx.start_nginx().unwrap();
        assert!(fx.nginx_running());
        fx.stop_all();
    }
}
