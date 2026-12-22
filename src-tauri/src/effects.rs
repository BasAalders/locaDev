//! The real `Effects`: nginx, the php-cgi pools, mkcert and the elevated
//! hosts helper, all as child processes of the app (so inside its Job Object).

use crate::certs;
use crate::sys::elevate;
use locadev_core::config::Site;
use locadev_core::devscript::DevProc;
use locadev_core::devscript::{dev_proc_name, dev_spec};
use locadev_core::paths::DataDirs;
use locadev_core::php::{self, WORKERS};
use locadev_core::ports::check_ports;
use locadev_core::services::{
    self, DbNeed, Service, busy_message, ensure_db_sql, mariadb_data_ready, mariadb_install,
    proc_name,
};
use locadev_core::sites::{Effects, HostsSync};
use locadev_core::spawn::{StdSpawner, quiet};
use locadev_core::supervisor::{ProcSpec, ProcSpecStop, ProcState, Supervisor};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::process::Stdio;
use std::time::{Duration, Instant};

pub const NGINX: &str = "nginx";

/// How long nginx must stay up after start to count as started.
const START_GRACE: std::time::Duration = std::time::Duration::from_millis(300);

/// The last `n` non-empty lines of a log file (none if it cannot be read).
pub(crate) fn last_lines(path: &Path, n: usize) -> Vec<String> {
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

/// Waits until something listens on `127.0.0.1:port`. Gives up at once when
/// `pid_alive` says the process is gone, or after `timeout`.
pub fn wait_for_port(
    port: u16,
    pid_alive: impl Fn() -> bool,
    timeout: Duration,
) -> Result<(), String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let probe = || std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok();
    wait_until(port, probe, pid_alive, timeout)
}

/// `wait_for_port`'s loop, with the network probe passed in.
fn wait_until(
    port: u16,
    probe: impl Fn() -> bool,
    pid_alive: impl Fn() -> bool,
    timeout: Duration,
) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        if probe() {
            return Ok(());
        }
        if !pid_alive() {
            return Err("the process stopped".into());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "nothing answered on port {port} within {} s",
                timeout.as_secs_f32().round()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// How long a service may take to open its port.
fn service_timeout(s: Service) -> Duration {
    match s {
        Service::MariaDb => Duration::from_secs(20),
        Service::Meilisearch => Duration::from_secs(10),
        Service::Mailpit => Duration::from_secs(5),
        Service::Redis => Duration::from_secs(10),
        Service::Dumps => Duration::from_secs(5),
    }
}

/// Runs a command to the end; `Err` has its output.
pub fn run_capture(exe: &Path, args: &[String], env: &[(&str, &Path)]) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = locadev_core::spawn::start(quiet(&mut cmd))
        .and_then(|c| c.wait_with_output())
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

    /// `nginx -t` without changing anything (Doctor reads it).
    pub fn nginx_check(&self) -> Result<(), String> {
        run_capture(&self.nginx_exe(), &self.nginx_args(&["-t"]), &[])
    }

    /// Stops nginx (if it runs) and starts it again (Doctor's fix).
    pub fn restart_nginx(&mut self) -> Result<(), String> {
        self.nginx_check()
            .map_err(|e| format!("nginx refuses its settings:\n{e}"))?;
        if self.nginx_running() {
            self.sup.stop(NGINX).map_err(|e| e.to_string())?;
        }
        self.start_nginx()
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
            env_drop_prefixes: vec![],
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

    /// `(name, pid)` of every process the supervisor has running.
    pub fn running_pids(&self) -> Vec<(String, u32)> {
        self.sup
            .status()
            .into_iter()
            .filter_map(|p| match p.state {
                ProcState::Running { pid } => Some((p.name, pid)),
                _ => None,
            })
            .collect()
    }

    fn is_running(&self, name: &str) -> bool {
        self.sup
            .status()
            .iter()
            .any(|p| p.name == name && matches!(p.state, ProcState::Running { .. }))
    }

    /// Mailpit runs while the app runs (design §6.4).
    pub fn start_mailpit(&mut self) -> Result<(), String> {
        self.start_service(Service::Mailpit)
    }

    /// Port check, MariaDB's first-run init, start, then wait for its port.
    fn start_checked(&mut self, s: Service) -> Result<(), String> {
        let name = proc_name(s);
        if self.is_running(name) {
            return Ok(());
        }
        if s == Service::Dumps {
            if services::newest_php(&self.dirs).is_none() {
                return Err("The dump server needs PHP: install a PHP version first.".into());
            }
            if !locadev_core::dumps::ready(&self.dirs) {
                return Err(
                    "VarDumper is missing: turn Send dumps to locaDev off and on again.".into(),
                );
            }
            locadev_core::dumps::write_server(&self.dirs)
                .map_err(|e| format!("could not write the dump server: {e}"))?;
        }
        let spec = services::spec(&self.dirs, s);
        if !spec.exe.is_file() {
            return Err(format!(
                "{} is not installed yet. Open Setup (on the Sites page) to download it.",
                s.label()
            ));
        }
        if let Some(port) = check_ports(services::ports(s)).first() {
            return Err(busy_message(s, *port));
        }
        if s == Service::MariaDb && !mariadb_data_ready(&self.dirs) {
            let (exe, args) = mariadb_install(&self.dirs);
            if let Err(e) = run_capture(&exe, &args, &[]) {
                // Half-made data would stop the next try: start clean then.
                let _ = std::fs::remove_dir_all(self.dirs.data().join("mariadb"));
                return Err(format!("its data folder could not be made: {e}"));
            }
        }
        for dir in [self.dirs.data().join(name), spec.cwd.clone()] {
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        }
        let log = spec.log.clone();
        self.sup.start(spec).map_err(|e| format!("{e:#}"))?;
        let port = services::ports(s)[services::ports(s).len() - 1];
        if let Err(why) = wait_for_port(port, || self.is_running(name), service_timeout(s)) {
            let crashed = !self.is_running(name);
            let _ = self.sup.stop(name);
            let lines = last_lines(&log, 5).join("\n");
            return Err(if crashed {
                format!("{} stopped right after it started: {lines}", s.label())
            } else {
                format!("{} did not start: {why}. {lines}", s.label())
            });
        }
        Ok(())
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
        self.nginx_check()
    }

    fn nginx_reload(&mut self) -> Result<(), String> {
        if !self.nginx_running() {
            return self.start_nginx();
        }
        run_capture(&self.nginx_exe(), &self.nginx_args(&["-s", "reload"]), &[])
    }

    fn start_pool(&mut self, version: &str) -> Result<(), String> {
        let dir = self.dirs.php(version);
        // PHP's errors go to its own php-errors.log (the Logs card).
        locadev_core::setup::ensure_php_error_log(&self.dirs, version)
            .map_err(|e| format!("could not set PHP's error log: {e:#}"))?;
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
                env_drop_prefixes: vec![],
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

    fn start_service(&mut self, s: Service) -> Result<(), String> {
        self.start_checked(s)
    }

    fn stop_service(&mut self, s: Service) -> Result<(), String> {
        self.sup.stop(proc_name(s)).map_err(|e| e.to_string())
    }

    fn ensure_database(&mut self, n: &DbNeed) -> Result<(), String> {
        let sql = ensure_db_sql(n)?;
        let exe = self.dirs.tool("mariadb").join("bin").join(exe("mariadb"));
        let mut cmd = Command::new(&exe);
        cmd.args(["-u", "root", "--host=127.0.0.1", "--port=3306"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = locadev_core::spawn::start(quiet(&mut cmd))
            .map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
        if let Some(mut stdin) = child.stdin.take() {
            // Dropped at the end of this block, so the client sees the end of input.
            if let Err(e) = stdin.write_all(sql.as_bytes()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("cannot talk to MariaDB: {e}"));
            }
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("cannot talk to MariaDB: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn start_dev(
        &mut self,
        site: &Site,
        cert: &Path,
        key: &Path,
        procs: &[DevProc],
    ) -> Vec<String> {
        self.stop_dev(&site.name);
        let base_path = std::env::var_os("PATH").unwrap_or_default();
        let mut errors = Vec::new();
        for p in procs {
            let spec = dev_spec(&self.dirs, site, cert, key, p, &base_path);
            // Each start shows only this run's output.
            if let Some(dir) = spec.log.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&spec.log, "");
            if let Err(e) = self.sup.start(spec) {
                errors.push(format!("{}: {e:#}", p.name));
            }
        }
        errors
    }

    fn stop_dev(&mut self, site: &str) {
        let prefix = dev_proc_name(site, "");
        let names: Vec<String> = self
            .sup
            .status()
            .into_iter()
            .map(|p| p.name)
            .filter(|n| n.starts_with(&prefix))
            .collect();
        for n in names.iter().rev() {
            let _ = self.sup.stop(n);
        }
    }

    fn start_tunnel(&mut self, name: &str, port: u16) -> Result<(), String> {
        let spec = locadev_core::share::tunnel_spec(&self.dirs, name, port);
        if !spec.exe.is_file() {
            return Err("cloudflared is not installed yet: open Setup to download it".into());
        }
        // Its own empty config, so one in ~/.cloudflared is never read.
        let config = self.dirs.cloudflared_config();
        if !config.is_file() {
            locadev_core::setup::write_cloudflared_config(&self.dirs)
                .map_err(|e| format!("could not write cloudflared's settings: {e}"))?;
        }
        // Each share's log holds only this run, so an old link is never read.
        if let Some(dir) = spec.log.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&spec.log, "");
        self.sup.start(spec).map_err(|e| format!("{e:#}"))
    }

    fn stop_tunnel(&mut self, name: &str) {
        let _ = self.sup.stop(&format!("share:{name}"));
    }

    fn port_free(&self, port: u16) -> bool {
        check_ports(&[port]).is_empty()
    }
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

    /// The port check binds the service's port for a moment: tests that
    /// start services must not run it at the same time.
    static PORTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn ports_lock() -> std::sync::MutexGuard<'static, ()> {
        PORTS.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn sleeper(fx: &RealEffects, name: &str) -> ProcSpec {
        ProcSpec {
            name: name.into(),
            exe: "/bin/sh".into(),
            args: vec!["-c".into(), "exec sleep 30".into()],
            cwd: fx.dirs.root.clone(),
            env: vec![],
            env_drop_prefixes: vec![],
            log: fx
                .dirs
                .logs()
                .join(format!("{}.log", name.replace(':', "_"))),
            graceful: None,
        }
    }

    fn running(fx: &RealEffects) -> Vec<String> {
        fx.sup
            .status()
            .into_iter()
            .filter(|p| matches!(p.state, ProcState::Running { .. }))
            .map(|p| p.name)
            .collect()
    }

    #[test]
    fn wait_for_port_sees_a_listener() {
        let _ports = ports_lock();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        wait_for_port(port, || true, Duration::from_secs(2)).unwrap();
    }

    // The waiting is tested with a probe that never answers: a freed random
    // port could be taken by any program on the machine.
    #[test]
    fn wait_for_port_fails_when_the_process_dies() {
        let t = std::time::Instant::now();
        let err = wait_until(7700, || false, || false, Duration::from_secs(5)).unwrap_err();
        assert_eq!(err, "the process stopped");
        assert!(
            t.elapsed() < Duration::from_millis(100),
            "{:?}",
            t.elapsed()
        );
    }

    #[test]
    fn wait_for_port_gives_up_after_the_timeout() {
        let t = std::time::Instant::now();
        let err = wait_until(7700, || false, || true, Duration::from_millis(300)).unwrap_err();
        assert!(err.contains("7700"), "{err}");
        assert!(t.elapsed() >= Duration::from_millis(300));
    }

    #[test]
    fn wait_for_port_stops_waiting_once_the_probe_answers() {
        let tries = std::cell::Cell::new(0);
        let probe = || {
            tries.set(tries.get() + 1);
            tries.get() == 3
        };
        wait_until(7700, probe, || true, Duration::from_secs(5)).unwrap();
        assert_eq!(tries.get(), 3);
    }

    #[test]
    fn a_failed_mariadb_init_leaves_no_data_folder() {
        let _ports = ports_lock();
        let (_d, mut fx) = fake_nginx("exit 0");
        let bin = fx.dirs.tool("mariadb").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("mariadbd"), "#!/bin/sh\nexit 1\n").unwrap();
        let init = bin.join("mariadb-install-db");
        std::fs::write(
            &init,
            r#"#!/bin/sh
d="${1#--datadir=}"
mkdir -p "$d" && touch "$d/x"
echo 'cannot init' >&2
exit 1
"#,
        )
        .unwrap();
        std::fs::set_permissions(&init, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = fx.start_service(Service::MariaDb).unwrap_err();
        assert!(err.contains("cannot init"), "{err}");
        assert!(!fx.dirs.data().join("mariadb").exists());
        assert!(running(&fx).is_empty());
    }

    #[test]
    fn a_service_that_dies_at_once_says_so_with_its_log() {
        let _ports = ports_lock();
        let (_d, mut fx) = fake_nginx("exit 0");
        let exe = fx.dirs.tool("meilisearch").join("meilisearch");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(
            &exe,
            "#!/bin/sh
echo 'bad db version'
exit 1
",
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = fx.start_service(Service::Meilisearch).unwrap_err();
        assert!(
            err.contains("Meilisearch stopped right after it started"),
            "{err}"
        );
        assert!(err.contains("bad db version"), "{err}");
    }

    #[test]
    fn a_service_that_is_not_downloaded_yet_says_so() {
        let _ports = ports_lock();
        let (_d, mut fx) = fake_nginx("exit 0");
        let err = fx.start_service(Service::Meilisearch).unwrap_err();
        assert!(err.contains("Meilisearch is not installed yet"), "{err}");
        assert!(err.contains("Setup"), "{err}");
    }

    #[test]
    fn a_dump_server_without_var_dumper_says_how_to_fix_it() {
        let _ports = ports_lock();
        let (_d, mut fx) = fake_nginx("exit 0");
        let php = fx.dirs.php("8.4");
        std::fs::create_dir_all(&php).unwrap();
        std::fs::write(php.join("php"), "").unwrap();
        let err = fx.start_service(Service::Dumps).unwrap_err();
        assert!(err.contains("Send dumps to locaDev"), "{err}");
        assert!(running(&fx).is_empty());
    }

    #[test]
    fn a_dump_server_without_php_says_so() {
        let _ports = ports_lock();
        let (_d, mut fx) = fake_nginx("exit 0");
        let err = fx.start_service(Service::Dumps).unwrap_err();
        assert!(err.contains("needs PHP"), "{err}");
    }

    /// The real thing on Linux: Composer installs VarDumper with the app's
    /// own command, the dump server starts from its spec, a PHP script's
    /// `dump()` arrives in dumps.jsonl. Needs php, composer and the network:
    /// `cargo test -p locadev --lib real_dump_round_trip -- --ignored`.
    /// PHP 8.3 from the system and VarDumper installed with the app's own
    /// Composer command (needs php, composer and the network or its cache).
    fn real_dumps_setup() -> (tempfile::TempDir, RealEffects) {
        use locadev_core::dumps;
        let (d, fx) = fake_nginx("exit 0");
        let ext = "/usr/lib/php/20230831";
        let php = fx.dirs.php("8.3");
        std::fs::create_dir_all(&php).unwrap();
        std::os::unix::fs::symlink("/usr/bin/php", php.join("php")).unwrap();
        std::os::unix::fs::symlink(ext, php.join("ext")).unwrap();
        let mods = [
            "phar",
            "mbstring",
            "iconv",
            "curl",
            "ctype",
            "tokenizer",
            "zip",
            "xml",
            "dom",
        ];
        let ini: String = std::iter::once(format!("extension_dir={ext}\n"))
            .chain(mods.iter().map(|m| format!("extension={m}\n")))
            .collect();
        std::fs::write(php.join("php.ini"), ini).unwrap();
        std::fs::create_dir_all(fx.dirs.tool("composer")).unwrap();
        std::fs::copy(
            "/usr/local/bin/composer",
            fx.dirs.tool("composer").join("composer.phar"),
        )
        .unwrap();

        let spec =
            crate::dumps::install_spec(&fx.dirs, &std::env::var_os("PATH").unwrap()).unwrap();
        std::fs::create_dir_all(&spec.cwd).unwrap();
        let never = std::sync::atomic::AtomicBool::new(false);
        let r = locadev_core::spawn::run_to_end(&spec, &never);
        assert!(r.is_ok(), "{}", std::fs::read_to_string(&spec.log).unwrap());
        assert!(dumps::ready(&fx.dirs));
        (d, fx)
    }

    #[test]
    #[ignore]
    fn real_dump_round_trip() {
        use locadev_core::dumps;
        let _ports = ports_lock();
        let (_d, mut fx) = real_dumps_setup();

        fx.start_service(Service::Dumps).unwrap();
        let client = fx.dirs.root.join("client.php");
        std::fs::write(
            &client,
            format!(
                "<?php require '{}/vendor/autoload.php'; dump(['hello' => 'locaDev']); echo 'sent';",
                dumps::dir(&fx.dirs).display()
            ),
        )
        .unwrap();
        let out = Command::new("php")
            .arg(&client)
            .env("VAR_DUMPER_FORMAT", "server")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "sent",
            "dumped in the page, not sent"
        );
        let mut got = Vec::new();
        for _ in 0..50 {
            got = dumps::load(&dumps::log_file(&fx.dirs), &[]).unwrap();
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        fx.stop_service(Service::Dumps).unwrap();
        assert_eq!(
            got.len(),
            1,
            "{:?}",
            last_lines(&fx.dirs.logs().join("dumps.log"), 5)
        );
        assert!(got[0].html.contains("locaDev"));
        assert!(got[0].html.contains("<style"), "styles kept");
        assert!(!got[0].html.contains("<script"), "scripts dropped");
        assert_eq!(got[0].file, client.to_string_lossy());
        assert_eq!(got[0].line, 1);
    }

    /// A web page can POST to 127.0.0.1:9912. The dump server drops an
    /// HTTP request, a header line, a line cut at the cap, and stops
    /// appending while dumps.jsonl is over 20 MB; a real dump() arrives.
    /// `cargo test -p locadev --lib real_dump_server_refuses_http -- --ignored`.
    #[test]
    #[ignore]
    fn real_dump_server_refuses_http() {
        use locadev_core::dumps;
        use std::io::Write;
        let _ports = ports_lock();
        let (_d, mut fx) = real_dumps_setup();
        let autoload = format!("{}/vendor/autoload.php", dumps::dir(&fx.dirs).display());
        let script = fx.dirs.root.join("script.php");
        let php = |code: &str| {
            let f = &script;
            std::fs::write(f, format!("<?php require '{autoload}'; {code}")).unwrap();
            let out = Command::new("php")
                .arg(f)
                .env("VAR_DUMPER_FORMAT", "server")
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        // A real payload, as VarDumper's client sends it.
        let planted = php(
            "echo base64_encode(serialize([(new Symfony\\Component\\VarDumper\\Cloner\\VarCloner)->cloneVar('planted'), ['timestamp' => 1.0]]));",
        );
        assert!(planted.len() > 20, "{planted}");
        let log = dumps::log_file(&fx.dirs);
        fx.start_service(Service::Dumps).unwrap();
        let send = |bytes: &[u8]| {
            let mut c = std::net::TcpStream::connect("127.0.0.1:9912").unwrap();
            let _ = c.write_all(bytes);
            std::thread::sleep(Duration::from_millis(300));
        };
        let body = format!("{planted}\n");
        send(
            format!(
                "POST / HTTP/1.1\r\nHost: 127.0.0.1:9912\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        send(format!("Host: 127.0.0.1:9912\n{body}").as_bytes());
        let mut long = vec![b'A'; 9 << 20];
        long.push(b'\n');
        long.extend_from_slice(body.as_bytes());
        send(&long);
        assert!(
            dumps::load(&log, &[]).unwrap_or_default().is_empty(),
            "a planted dump was written"
        );

        assert_eq!(php("dump(['hello' => 'locaDev']); echo 'sent';"), "sent");
        let mut got = Vec::new();
        for _ in 0..50 {
            got = dumps::load(&log, &[]).unwrap_or_default();
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            got.len(),
            1,
            "{:?}",
            last_lines(&fx.dirs.logs().join("dumps.log"), 5)
        );
        assert!(got[0].html.contains("locaDev"));

        // Over 20 MB: nothing more is appended.
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        f.write_all(&vec![b' '; 21 << 20]).unwrap();
        drop(f);
        let size = std::fs::metadata(&log).unwrap().len();
        assert_eq!(php("dump('more'); echo 'sent';"), "sent");
        std::thread::sleep(Duration::from_millis(500));
        fx.stop_service(Service::Dumps).unwrap();
        assert_eq!(std::fs::metadata(&log).unwrap().len(), size);
    }

    #[test]
    fn stop_dev_stops_only_that_sites_processes() {
        let (_d, mut fx) = fake_nginx("exit 0");
        for n in [
            "site:shop:queue",
            "site:shop:vite",
            "site:shop-2:queue",
            "site:blog:queue",
        ] {
            let spec = sleeper(&fx, n);
            fx.sup.start(spec).unwrap();
        }
        fx.stop_dev("shop");
        let mut left = running(&fx);
        left.sort();
        assert_eq!(left, ["site:blog:queue", "site:shop-2:queue"]);
        fx.stop_all();
    }

    #[test]
    fn nginx_that_keeps_running_is_started() {
        let (_d, mut fx) = fake_nginx("exec sleep 30");
        fx.start_nginx().unwrap();
        assert!(fx.nginx_running());
        fx.stop_all();
    }
}
