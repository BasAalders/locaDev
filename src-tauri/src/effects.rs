//! The real `Effects`: nginx, the php-cgi pools, mkcert and the elevated
//! hosts helper, all as child processes of the app (so inside its Job Object).

use crate::certs;
use crate::sys::elevate;
use locadev_core::paths::DataDirs;
use locadev_core::php::{self, WORKERS};
use locadev_core::sites::{Effects, HostsSync};
use locadev_core::spawn::{StdSpawner, quiet};
use locadev_core::supervisor::{ProcSpec, ProcSpecStop, ProcState, Supervisor};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const NGINX: &str = "nginx";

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
        self.sup.start(spec).map_err(|e| e.to_string())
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
}
