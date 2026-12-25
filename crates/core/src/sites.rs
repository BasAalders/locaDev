//! Adding, removing and switching sites. What touches the OS (the elevated
//! hosts helper, mkcert, nginx, the PHP pools) goes through `Effects`, so the
//! order of steps and every rollback is tested here on any OS.

use crate::config::{Config, Site, SiteKind};
use crate::devscript::DevProc;
use crate::envswitch;
use crate::names::{NameError, site_name_from_folder, unique_name};
use crate::nginx::{self, SiteCtx};
use crate::paths::DataDirs;
use crate::php;
use crate::plan;
use crate::project::{detect_kind, inspect};
use crate::services::{DbNeed, Service};
use crate::share::{SHARE_PORTS, ShareCtx, link_host, render_share, vite_origin};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Result of running the elevated hosts helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostsSync {
    Done,
    /// The owner said No to the Windows (UAC) prompt.
    Declined,
    Failed(String),
}

pub trait Effects {
    /// Writes the hosts block from `config.json` (with a UAC prompt).
    fn hosts_sync(&mut self) -> HostsSync;
    /// Makes `<name>.bas` certificate files at `cert` and `key`.
    fn ensure_cert(&mut self, name: &str, cert: &Path, key: &Path) -> Result<(), String>;
    /// `nginx -t`: `Err` carries nginx's output.
    fn nginx_test(&mut self) -> Result<(), String>;
    fn nginx_reload(&mut self) -> Result<(), String>;
    fn start_pool(&mut self, php: &str) -> Result<(), String>;
    fn stop_pool(&mut self, php: &str) -> Result<(), String>;
    /// Stops and starts a running pool, so it reads its `php.ini` again.
    fn restart_pool(&mut self, php: &str) -> Result<(), String> {
        self.stop_pool(php)?;
        self.start_pool(php)
    }
    /// Starts MariaDB or Meilisearch (`Ok` if it already runs).
    fn start_service(&mut self, s: Service) -> Result<(), String>;
    fn stop_service(&mut self, s: Service) -> Result<(), String>;
    /// Makes the site's database (and user) on the local MariaDB if missing.
    fn ensure_database(&mut self, n: &DbNeed) -> Result<(), String>;
    /// Starts the site's dev processes. One message per process that could
    /// not start; never fails the turn-on.
    fn start_dev(&mut self, site: &Site, cert: &Path, key: &Path, procs: &[DevProc])
    -> Vec<String>;
    /// Stops every dev process of the site.
    fn stop_dev(&mut self, site: &str);
    /// Starts cloudflared for the site's share server on `port`.
    fn start_tunnel(&mut self, name: &str, port: u16) -> Result<(), String>;
    /// Ends the site's cloudflared (nothing if none runs).
    fn stop_tunnel(&mut self, name: &str);
    /// Nothing listens on `127.0.0.1:<port>`.
    fn port_free(&self, port: u16) -> bool;
}

/// A site's share to phone (design §6.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareState {
    /// cloudflared runs; its link is not known yet. `attempt` tells this
    /// Share from a later one, so an old wait can't finish or end it.
    Starting { port: u16, attempt: u64 },
    /// The share server is up at `port`, reachable at `url`. `vite`: the
    /// site's Vite is proxied.
    On { port: u16, url: String, vite: bool },
}

/// What `begin_share` started: the share server's port and the attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareTicket {
    pub port: u16,
    pub attempt: u64,
}

impl ShareState {
    /// Still starting, as this attempt.
    pub fn is_attempt(&self, attempt: u64) -> bool {
        matches!(self, ShareState::Starting { attempt: a, .. } if *a == attempt)
    }

    pub fn port(&self) -> u16 {
        match self {
            ShareState::Starting { port, .. } | ShareState::On { port, .. } => *port,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SiteError {
    #[error(transparent)]
    Name(#[from] NameError),
    #[error("{0}")]
    Other(String),
}

impl From<String> for SiteError {
    fn from(s: String) -> Self {
        SiteError::Other(s)
    }
}

/// Why `change_and_restart` failed: before the change was saved (nothing
/// changed), or after it (the site is changed but did not turn on again).
enum Restart {
    Before(SiteError),
    After(SiteError),
}

/// Share to phone is for PHP and Laravel sites in M6 (M6 design, Non-goals).
pub fn share_allowed(kind: SiteKind) -> Result<(), String> {
    match kind {
        SiteKind::Node | SiteKind::WordPress => {
            Err("Share to phone is not available for Node and WordPress sites yet.".into())
        }
        SiteKind::Proxy => Err("Share to phone is not available for Proxy sites yet.".into()),
        SiteKind::Laravel | SiteKind::Php => Ok(()),
    }
}

/// Work that is not a site but keeps a service running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Holder {
    /// A New Laravel site run (its Database step and after).
    NewSite,
    /// The Databases page, from Start MariaDB until the owner leaves it.
    Databases,
    /// Bring in a database (and Put the old database back) while it runs.
    Import,
    /// A database snapshot or restore, while it runs.
    Snapshots,
}

pub struct Sites<E: Effects> {
    pub dirs: DataDirs,
    pub cfg: Config,
    pub on: BTreeSet<String>,
    /// The services each on site uses.
    pub needs: BTreeMap<String, BTreeSet<Service>>,
    /// Per site, the dev processes that could not start at the last turn-on.
    pub dev_errors: BTreeMap<String, Vec<String>>,
    /// Services kept running for work that is not a site, and who holds them.
    pub held: BTreeMap<Service, BTreeSet<Holder>>,
    /// Sites being shared or about to be.
    pub shares: BTreeMap<String, ShareState>,
    /// The last Share attempt's number.
    pub share_attempts: u64,
    /// Sites being restored: they stay off, and nothing works in their folder.
    pub locked: BTreeSet<String>,
    /// Sites `git pull` runs in now.
    pub pulling: BTreeSet<String>,
    pub effects: E,
}

impl<E: Effects> Sites<E> {
    /// Loads the config and writes every site's vhost as **off** (every site
    /// starts off, design §5.2).
    pub fn start(dirs: DataDirs, effects: E) -> Result<Self, String> {
        let mut cfg = Config::load(&dirs.config_file()).map_err(|e| e.to_string())?;
        // Sites saved before M6 have no kind: detected once, then saved. A
        // folder that is not there (a drive not ready yet) waits for a later
        // start; meanwhile the site acts as PHP.
        let mut detected = false;
        for site in cfg
            .sites
            .iter_mut()
            .filter(|s| s.kind.is_none() && s.path.is_dir())
        {
            site.kind = Some(detect_kind(&site.path));
            detected = true;
        }
        let sites = Sites {
            dirs,
            cfg,
            on: BTreeSet::new(),
            needs: BTreeMap::new(),
            dev_errors: BTreeMap::new(),
            held: BTreeMap::new(),
            locked: BTreeSet::new(),
            pulling: BTreeSet::new(),
            shares: BTreeMap::new(),
            share_attempts: 0,
            effects,
        };
        // A failed save only means detecting again at the next start.
        if detected {
            let _ = sites.save();
        }
        std::fs::create_dir_all(sites.dirs.nginx_sites()).map_err(io("create the nginx folder"))?;
        // Shares end when locaDev ends: their nginx files go too.
        if let Ok(entries) = std::fs::read_dir(sites.dirs.nginx_sites()) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().ends_with(".share.conf") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        for site in &sites.cfg.sites {
            sites.write_off(site)?;
        }
        Ok(sites)
    }

    fn save(&self) -> Result<(), String> {
        self.cfg
            .save(&self.dirs.config_file())
            .map_err(|e| format!("could not save the settings: {e}"))?;
        // The shims follow the sites; a failure here only affects terminals.
        let _ = crate::shims::write_config(&self.dirs, &self.cfg);
        Ok(())
    }

    fn write_off(&self, site: &Site) -> Result<(), String> {
        std::fs::create_dir_all(self.dirs.nginx_sites()).map_err(io("create the nginx folder"))?;
        self.make_log_dir(&site.name)?;
        std::fs::write(
            self.off_page_file(&site.name),
            nginx::render_off_page(&site.name, &site.token),
        )
        .map_err(io("write the off page"))?;
        self.write_waiting_page(site)?;
        std::fs::write(
            self.vhost_file(&site.name),
            nginx::render_site_off(&self.ctx(site)),
        )
        .map_err(io("write the nginx site file"))
    }

    /// Every site's log folder, for Doctor's `nginx -t` (nginx opens them,
    /// and refuses its settings when one is missing).
    pub fn make_log_dirs(&self) -> Result<(), String> {
        self.cfg
            .sites
            .iter()
            .try_for_each(|s| self.make_log_dir(&s.name))
    }

    /// nginx refuses a site whose log folder is missing (`nginx -t` opens it).
    /// Its nginx logs are cut here when they grew big; a log that can't be
    /// cut is left as it is.
    fn make_log_dir(&self, name: &str) -> Result<(), String> {
        let dir = self.dirs.site_logs(name);
        std::fs::create_dir_all(&dir).map_err(io("create the site's log folder"))?;
        for f in ["nginx-access.log", "nginx-error.log"] {
            let _ =
                crate::logs::trim_file(&dir.join(f), crate::logs::LOG_MAX, crate::logs::LOG_KEEP);
        }
        Ok(())
    }

    /// The page nginx shows while the site's port does not answer: Node's
    /// "starting", a Proxy's "Nothing answers on port N".
    fn write_waiting_page(&self, site: &Site) -> Result<(), String> {
        let page = match (site.kind(), site.port) {
            (SiteKind::Proxy, Some(port)) => nginx::render_noanswer_page(&site.name, port),
            _ => nginx::render_starting_page(&site.name),
        };
        std::fs::write(self.starting_page_file(&site.name), page)
            .map_err(io("write the starting page"))
    }

    fn delete_files(&self, name: &str) {
        let (cert, key) = self.cert_files(name);
        for f in [
            self.vhost_file(name),
            self.off_page_file(name),
            self.starting_page_file(name),
            cert,
            key,
        ] {
            let _ = std::fs::remove_file(f);
        }
    }

    /// What should run for these on sites, plus the held services.
    fn desired(
        &self,
        on: &BTreeSet<String>,
        needs: &BTreeMap<String, BTreeSet<Service>>,
    ) -> plan::Desired {
        let mut d = plan::desired(&self.cfg, on, needs);
        d.services.extend(self.held.keys().copied());
        d
    }

    /// Keeps `s` running (starting it if needed) for `who` until it lets go,
    /// whatever sites turn on or off meanwhile.
    pub fn hold(&mut self, s: Service, who: Holder) -> Result<(), String> {
        if self.is_held(s, who) {
            return Ok(());
        }
        if !self.desired(&self.on, &self.needs).services.contains(&s) {
            self.effects
                .start_service(s)
                .map_err(|e| format!("{} did not start: {e}", s.label()))?;
        }
        self.held.entry(s).or_default().insert(who);
        Ok(())
    }

    /// `who` lets go of `s`: it stops when no holder is left and no site that
    /// is on needs it.
    pub fn release(&mut self, s: Service, who: Holder) {
        let Some(holders) = self.held.get_mut(&s) else {
            return;
        };
        if !holders.remove(&who) {
            return;
        }
        if !holders.is_empty() {
            return;
        }
        self.held.remove(&s);
        if !self.desired(&self.on, &self.needs).services.contains(&s) {
            let _ = self.effects.stop_service(s);
        }
    }

    pub fn is_held(&self, s: Service, who: Holder) -> bool {
        self.held.get(&s).is_some_and(|h| h.contains(&who))
    }

    pub fn vhost_file(&self, name: &str) -> PathBuf {
        self.dirs.nginx_sites().join(format!("{name}.conf"))
    }

    pub fn off_page_file(&self, name: &str) -> PathBuf {
        self.dirs.nginx_sites().join(format!("{name}.off.html"))
    }

    pub fn starting_page_file(&self, name: &str) -> PathBuf {
        self.dirs
            .nginx_sites()
            .join(format!("{name}.starting.html"))
    }

    pub fn cert_files(&self, name: &str) -> (PathBuf, PathBuf) {
        let c = self.dirs.certs();
        (
            c.join(format!("{name}.pem")),
            // `.key`, not `-key.pem`: a site called `x-key` would share `x`'s key file.
            c.join(format!("{name}.key")),
        )
    }

    pub fn ctx(&self, site: &Site) -> SiteCtx {
        let (cert, key) = self.cert_files(&site.name);
        SiteCtx {
            name: site.name.clone(),
            root: nginx::web_root(&site.path, site.kind()),
            cert,
            key,
            php_ports: php::pool_ports(&site.php, php::WORKERS),
            control_port: self.cfg.settings.control_port,
            token: site.token.clone(),
            off_page: self.off_page_file(&site.name),
            serve: match site.kind() {
                SiteKind::Node => nginx::Serve::Node {
                    port: site.port.unwrap_or(*crate::nodeport::NODE_PORTS.start()),
                },
                SiteKind::Proxy => nginx::Serve::Proxy {
                    port: site.port.unwrap_or(80),
                },
                SiteKind::WordPress => nginx::Serve::WordPress,
                _ => nginx::Serve::Php,
            },
            starting_page: self.starting_page_file(&site.name),
            dumps: site.dumps,
            logs: self.dirs.site_logs(&site.name),
        }
    }

    /// Adds `folder` as an off site. `wanted` is the name the owner typed after
    /// a clash. Any failure, a declined UAC prompt included, leaves nothing behind.
    pub fn add(&mut self, folder: &Path, wanted: Option<&str>) -> Result<Site, SiteError> {
        let php = self.cfg.settings.default_php.clone();
        let site = self.prepare(folder, wanted, &[], &php)?;
        self.commit(std::slice::from_ref(&site))
            .map_err(SiteError::Other)?;
        Ok(site)
    }

    /// Adds a site New site made, as an off site with its own PHP and kind.
    pub fn add_new(
        &mut self,
        folder: &Path,
        name: &str,
        php: &str,
        kind: SiteKind,
    ) -> Result<Site, SiteError> {
        let mut site = self.prepare(folder, Some(name), &[], php)?;
        site.kind = Some(kind);
        self.commit(std::slice::from_ref(&site))
            .map_err(SiteError::Other)?;
        Ok(site)
    }

    /// Adds a Proxy site (New site → Proxy): `https://<name>.bas` passes to
    /// `127.0.0.1:<port>`. It gets its own empty folder in the data folder
    /// and is turned on at once: there is nothing to start. `own`: locaDev's
    /// ports, which it may not point at.
    pub fn add_proxy(
        &mut self,
        name: &str,
        port: u32,
        own: &[(u16, String)],
    ) -> Result<Site, SiteError> {
        let port = crate::proxy::check_port(port, own)?;
        let name = unique_name(&self.cfg, name)?;
        let folder = self.dirs.proxies().join(&name);
        std::fs::create_dir_all(&folder).map_err(io("create the site's folder"))?;
        let php = self.cfg.settings.default_php.clone();
        let prepared = self
            .prepare(&folder, Some(&name), &[], &php)
            .and_then(|mut site| {
                site.kind = Some(SiteKind::Proxy);
                site.port = Some(port);
                self.write_off(&site)?;
                Ok(site)
            });
        let site = match prepared {
            Ok(site) => site,
            Err(e) => {
                self.delete_files(&name);
                let _ = std::fs::remove_dir(&folder);
                return Err(e);
            }
        };
        if let Err(e) = self.commit(std::slice::from_ref(&site)) {
            let _ = std::fs::remove_dir(&folder);
            return Err(SiteError::Other(e));
        }
        self.set_on(&name, true).map_err(|e| {
            SiteError::Other(format!("{name}.bas was added, but did not turn on: {e}"))
        })?;
        Ok(site)
    }

    /// A Proxy site's port (its details page). An on site restarts on it.
    pub fn set_proxy_port(
        &mut self,
        name: &str,
        port: u32,
        own: &[(u16, String)],
    ) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name) else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if site.kind() != SiteKind::Proxy {
            return Err(SiteError::Other(format!("{name}.bas is not a Proxy site.")));
        }
        let port = crate::proxy::check_port(port, own)?;
        if site.port == Some(port) {
            return Ok(());
        }
        self.change_and_restart(name, |s| s.port = Some(port))
            .map_err(|e| self.not_restarted(name, &format!("now uses port {port}"), e))?;
        if let Some(site) = self.cfg.site(name) {
            self.write_waiting_page(site)?;
        }
        Ok(())
    }

    /// Adds several folders (dropped together) with one hosts change, so one
    /// Windows prompt. Results are in the folders' order. A folder whose name
    /// is taken or unusable is skipped with its error; the rest go ahead.
    pub fn add_many(&mut self, folders: &[PathBuf]) -> Vec<Result<String, SiteError>> {
        let mut ready: Vec<Site> = Vec::new();
        let mut results: Vec<Result<String, SiteError>> = Vec::new();
        let php = self.cfg.settings.default_php.clone();
        for folder in folders {
            let taken: Vec<String> = ready.iter().map(|s| s.name.clone()).collect();
            match self.prepare(folder, None, &taken, &php) {
                Ok(site) => {
                    results.push(Ok(site.name.clone()));
                    ready.push(site);
                }
                Err(e) => results.push(Err(e)),
            }
        }
        if ready.is_empty() {
            return results;
        }
        if let Err(msg) = self.commit(&ready) {
            for r in results.iter_mut().filter(|r| r.is_ok()) {
                *r = Err(SiteError::Other(msg.clone()));
            }
        }
        results
    }

    /// Checks the folder, picks the name, writes the certificate and the off
    /// vhost and has nginx check them. Nothing is saved; a failure leaves no files.
    fn prepare(
        &mut self,
        folder: &Path,
        wanted: Option<&str>,
        also_taken: &[String],
        php: &str,
    ) -> Result<Site, SiteError> {
        if !folder.is_dir() {
            return Err(SiteError::Other(format!(
                "{} is not a folder that exists",
                folder.display()
            )));
        }
        // nginx reads `$` in a path as the start of a variable, and has no
        // way to escape it.
        if folder.to_string_lossy().contains('$') {
            return Err(SiteError::Other(format!(
                "{} has a $ in its path, which nginx cannot serve. Rename or move the folder, then add it again.",
                folder.display()
            )));
        }
        let name = match wanted {
            Some(w) => unique_name(&self.cfg, w)?,
            None => {
                let folder_name = folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                unique_name(&self.cfg, &site_name_from_folder(&folder_name)?)?
            }
        };
        if also_taken.contains(&name) {
            return Err(SiteError::Name(NameError::Taken(name)));
        }
        let mut site = Site::new(name.clone(), folder.to_path_buf(), php.to_string());
        site.kind = Some(detect_kind(folder));
        let (cert, key) = self.cert_files(&name);
        let checked = self
            .effects
            .ensure_cert(&name, &cert, &key)
            .and_then(|_| self.write_off(&site))
            .and_then(|_| self.effects.nginx_test());
        if let Err(e) = checked {
            self.delete_files(&name);
            return Err(SiteError::Other(e));
        }
        Ok(site)
    }

    /// Saves prepared sites (so the elevated helper sees them), changes the
    /// hosts block once, then reloads nginx. A failed hosts change takes all back.
    fn commit(&mut self, sites: &[Site]) -> Result<(), String> {
        let names: Vec<String> = sites.iter().map(|s| format!("{}.bas", s.name)).collect();
        let what = names.join(", ");
        let were = if sites.len() == 1 { "was" } else { "were" };
        let before = self.cfg.clone();
        self.cfg.sites.extend(sites.iter().cloned());
        let synced = self.save().map(|_| self.effects.hosts_sync());
        let failure = match synced {
            Ok(HostsSync::Done) => None,
            Ok(HostsSync::Declined) => Some(format!(
                "{what} {were} not added: Windows asked for permission to change the hosts file and it was not given."
            )),
            Ok(HostsSync::Failed(e)) => Some(format!(
                "{what} {were} not added: the hosts file could not be changed ({e})."
            )),
            Err(e) => Some(e),
        };
        if let Some(msg) = failure {
            self.cfg = before;
            let _ = self.save();
            for s in sites {
                self.delete_files(&s.name);
            }
            return Err(msg);
        }
        self.effects
            .nginx_reload()
            .map_err(|e| format!("{what} {were} added, but nginx did not reload: {e}"))
    }

    /// Removes a site (turning it off first). A declined UAC prompt keeps it.
    pub fn remove(&mut self, name: &str) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name).cloned() else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        self.check_unlocked(name)?;
        // A forgotten project is not left pointed at locaDev (design §6.12):
        // if its .env can't be put back, the site stays.
        envswitch::check_restore(&self.dirs, &site).map_err(|e| {
            SiteError::Other(format!(
                "{name}.bas was not removed: its .env could not be put back ({e})."
            ))
        })?;
        let _ = self.stop_share(name);
        self.set_on(name, false)?;
        let before = self.cfg.clone();
        self.cfg.sites.retain(|s| s.name != name);
        self.save()?;
        let failure = match self.effects.hosts_sync() {
            HostsSync::Done => None,
            HostsSync::Declined => Some(format!(
                "{name}.bas was not removed: Windows asked for permission to change the hosts file and it was not given."
            )),
            HostsSync::Failed(e) => Some(format!(
                "{name}.bas was not removed: the hosts file could not be changed ({e})."
            )),
        };
        if let Some(msg) = failure {
            self.cfg = before;
            self.save()?;
            return Err(SiteError::Other(msg));
        }
        // The vhost goes before the reload, so nginx forgets the name.
        let _ = std::fs::remove_file(self.vhost_file(name));
        let _ = self.effects.nginx_reload();
        self.delete_files(&site.name);
        if site.kind() == SiteKind::Proxy {
            // Its own folder in the data folder; empty unless the owner put
            // something there, which then stays.
            let _ = std::fs::remove_dir(self.dirs.proxies().join(name));
        }
        // Checked above; if it fails now anyway the kept values stay, and a
        // later site of this name moves them aside, so nothing is lost.
        let _ = envswitch::switch_off(&self.dirs, &site);
        Ok(())
    }

    /// The `.env` switch (design §6.12). Returns the keys Restore left
    /// because the owner changed them. An on site restarts, so its
    /// processes and services follow the new values.
    pub fn set_env_switch(&mut self, name: &str, on: bool) -> Result<Vec<String>, SiteError> {
        let Some(site) = self.cfg.site(name).cloned() else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        self.check_unlocked(name)?;
        // Its keys are Laravel's (M6 design). Turning it off stays possible
        // for any site, so a `.env` is never stuck pointed at locaDev.
        if on && site.kind() != SiteKind::Laravel {
            return Err(SiteError::Other(
                "Use locaDev's services is for Laravel sites only.".into(),
            ));
        }
        if envswitch::is_on(&self.dirs, &site) == on {
            return Ok(Vec::new());
        }
        let left = if on {
            envswitch::switch_on(&self.dirs, &site)?;
            Vec::new()
        } else {
            envswitch::switch_off(&self.dirs, &site)?
        };
        if self.on.contains(name) {
            let restart = self
                .set_on(name, false)
                .and_then(|_| self.set_on(name, true));
            if let Err(e) = restart {
                return Err(SiteError::Other(format!(
                    "the .env was changed, but {name} did not start again: {e}"
                )));
            }
        }
        Ok(left)
    }

    /// The on sites set to PHP `minor`, sorted.
    pub fn on_sites_using(&self, minor: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .cfg
            .sites
            .iter()
            .filter(|s| s.php == minor && self.on.contains(&s.name))
            .map(|s| s.name.clone())
            .collect();
        v.sort();
        v
    }

    /// Restarts PHP `minor`'s pool when an on site uses it, so a changed
    /// `php.ini` takes effect. Returns whether it ran.
    pub fn restart_pool(&mut self, minor: &str) -> Result<bool, SiteError> {
        if self.on_sites_using(minor).is_empty() {
            return Ok(false);
        }
        self.effects
            .restart_pool(minor)
            .map_err(|e| SiteError::Other(format!("PHP {minor} did not start again: {e}")))?;
        Ok(true)
    }

    /// Gives a site another installed PHP version; an on site restarts on it.
    pub fn set_php(
        &mut self,
        name: &str,
        minor: &str,
        installed: &[String],
    ) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name).cloned() else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if site.php == minor {
            return Ok(());
        }
        not_installed(minor, installed)?;
        let was_on = self.on.contains(name);
        if was_on {
            self.set_on(name, false)?;
        }
        self.set_site_php(name, minor);
        if let Err(e) = self.save() {
            self.set_site_php(name, &site.php);
            if was_on {
                let _ = self.set_on(name, true);
            }
            return Err(e.into());
        }
        if was_on && let Err(e) = self.set_on(name, true) {
            return Err(SiteError::Other(format!(
                "{name} now uses PHP {minor}, but did not start again: {e}"
            )));
        }
        Ok(())
    }

    /// Changes a site's type (the details page's Change type). An on site
    /// restarts as the new type. A Laravel site whose `.env` points at
    /// locaDev must have that switch off first, so its `.env` is never left
    /// changed under a type that has no switch.
    pub fn set_kind(&mut self, name: &str, kind: SiteKind) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name).cloned() else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if site.kind() == kind && site.kind.is_some() {
            return Ok(());
        }
        // A Proxy has no project folder, and a project has no target port.
        if site.kind() == SiteKind::Proxy || kind == SiteKind::Proxy {
            return Err(SiteError::Other(
                "A Proxy site keeps its type. Remove it and add the site again.".into(),
            ));
        }
        if envswitch::is_on(&self.dirs, &site) {
            return Err(SiteError::Other(format!(
                "Turn off \"Use locaDev's services\" for {name}.bas first."
            )));
        }
        self.change_and_restart(name, |s| s.kind = Some(kind))
            .map_err(|e| self.not_restarted(name, &format!("is now a {} site", kind.label()), e))
    }

    /// "Start MariaDB with this site" (PHP sites without a `.env`).
    pub fn set_mariadb(&mut self, name: &str, on: bool) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name) else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if site.mariadb == on {
            return Ok(());
        }
        self.change_and_restart(name, |s| s.mariadb = on)
            .map_err(|e| self.not_restarted(name, "was changed", e))
    }

    /// "Run the scheduler" (Laravel sites); an on site restarts.
    pub fn set_scheduler(&mut self, name: &str, on: bool) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name) else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if site.scheduler == on {
            return Ok(());
        }
        if on && site.kind() != SiteKind::Laravel {
            return Err(SiteError::Other(
                "The scheduler is for Laravel sites only.".into(),
            ));
        }
        self.change_and_restart(name, |s| s.scheduler = on)
            .map_err(|e| self.not_restarted(name, "was changed", e))
    }

    /// "Send dumps to locaDev" (PHP, Laravel and WordPress sites). An on
    /// site restarts, so its nginx block and the dump server follow.
    pub fn set_dumps(&mut self, name: &str, on: bool) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name) else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if site.dumps == on {
            return Ok(());
        }
        if on && site.kind() == SiteKind::Node {
            return Err(SiteError::Other(
                "Dumps come from PHP: a Node site has none to send.".into(),
            ));
        }
        if on && site.kind() == SiteKind::Proxy {
            return Err(SiteError::Other(
                "Dumps come from PHP: a Proxy site has none to send.".into(),
            ));
        }
        self.change_and_restart(name, |s| s.dumps = on)
            .map_err(|e| self.not_restarted(name, "was changed", e))
    }

    fn not_restarted(&self, name: &str, what: &str, e: Restart) -> SiteError {
        match e {
            Restart::Before(e) => e,
            Restart::After(e) => {
                SiteError::Other(format!("{name}.bas {what}, but did not start again: {e}"))
            }
        }
    }

    /// Turns the site off if on, applies `change` and saves (undone if the
    /// save fails), then turns it back on.
    fn change_and_restart(
        &mut self,
        name: &str,
        change: impl FnOnce(&mut Site),
    ) -> Result<(), Restart> {
        let was_on = self.on.contains(name);
        if was_on {
            self.set_on(name, false).map_err(Restart::Before)?;
        }
        let Some(i) = self.cfg.sites.iter().position(|s| s.name == name) else {
            return Err(Restart::Before(SiteError::Other(format!(
                "there is no site called {name}"
            ))));
        };
        let before = self.cfg.sites[i].clone();
        change(&mut self.cfg.sites[i]);
        if let Err(e) = self.save() {
            self.cfg.sites[i] = before;
            if was_on {
                let _ = self.set_on(name, true);
            }
            return Err(Restart::Before(e.into()));
        }
        if was_on {
            self.set_on(name, true).map_err(Restart::After)?;
        }
        Ok(())
    }

    fn set_site_php(&mut self, name: &str, minor: &str) {
        if let Some(s) = self.cfg.sites.iter_mut().find(|s| s.name == name) {
            s.php = minor.to_string();
        }
    }

    pub fn set_default_php(&mut self, minor: &str, installed: &[String]) -> Result<(), SiteError> {
        not_installed(minor, installed)?;
        let old = std::mem::replace(&mut self.cfg.settings.default_php, minor.to_string());
        if let Err(e) = self.save() {
            self.cfg.settings.default_php = old;
            return Err(e.into());
        }
        Ok(())
    }

    /// Where New site makes projects. Must be absolute, and its drive must
    /// exist; the folder itself may be missing (New site creates it).
    pub fn set_projects_dir(&mut self, dir: &Path) -> Result<(), SiteError> {
        if dir.as_os_str().is_empty() {
            return Err(SiteError::Other("Choose a folder for new projects.".into()));
        }
        if !dir.is_absolute() {
            return Err(SiteError::Other(format!(
                "\"{}\" is not a full path: choose a folder like C:\\Users\\you\\Sites.",
                dir.display()
            )));
        }
        if let Some(root) = dir.ancestors().last()
            && !root.exists()
        {
            return Err(SiteError::Other(format!(
                "The drive {} is not there.",
                root.display()
            )));
        }
        let old = std::mem::replace(&mut self.cfg.settings.projects_dir, dir.to_path_buf());
        if let Err(e) = self.save() {
            self.cfg.settings.projects_dir = old;
            return Err(e.into());
        }
        Ok(())
    }

    /// The sites whose project is inside the folder of site `name`.
    pub fn sites_within(&self, name: &str) -> Vec<String> {
        let norm = |p: &Path| {
            let p = p.to_string_lossy().replace('\\', "/").to_lowercase();
            format!("{}/", p.trim_end_matches('/'))
        };
        let Some(root) = self.cfg.site(name).map(|s| norm(&s.path)) else {
            return Vec::new();
        };
        self.cfg
            .sites
            .iter()
            .filter(|s| s.name != name && s.kind() != SiteKind::Proxy)
            .filter(|s| norm(&s.path).starts_with(&root))
            .map(|s| s.name.clone())
            .collect()
    }

    /// Refuses work on a site that is being restored.
    pub fn check_unlocked(&self, name: &str) -> Result<(), String> {
        if self.locked.contains(name) {
            return Err(format!(
                "{name}.bas is being restored. Wait until it is done."
            ));
        }
        Ok(())
    }

    /// Turns a site on or off. Never touches the hosts file.
    pub fn set_on(&mut self, name: &str, on: bool) -> Result<(), SiteError> {
        let Some(site) = self.cfg.site(name).cloned() else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        if self.on.contains(name) == on {
            return Ok(());
        }
        if on {
            self.check_unlocked(name)?;
        }
        if !on {
            // The link dies before the site's own off steps.
            let _ = self.stop_share(name);
        }
        let site = if on && site.kind() == SiteKind::Node {
            self.node_port(site)?
        } else {
            site
        };
        let file = self.vhost_file(name);
        let previous = std::fs::read_to_string(&file).ok();
        self.make_log_dir(name)?;
        let ctx = self.ctx(&site);
        let conf = if on {
            nginx::render_site_on(&ctx)
        } else {
            nginx::render_site_off(&ctx)
        };
        let restore = |sites: &Self| match &previous {
            Some(text) => {
                let _ = std::fs::write(&file, text);
            }
            None => {
                let _ = sites.write_off(&site);
            }
        };
        if let Err(e) = std::fs::write(&file, conf).map_err(io("write the nginx site file")) {
            restore(self);
            return Err(e.into());
        }
        if let Err(e) = self.effects.nginx_test() {
            restore(self);
            return Err(SiteError::Other(format!(
                "nginx refused the new settings:\n{e}"
            )));
        }

        if on {
            self.finish_on(&site, restore)
        } else {
            self.finish_off(&site, restore)
        }
    }

    /// A Node site about to turn on gets a free port; a new one is saved.
    fn node_port(&mut self, site: Site) -> Result<Site, SiteError> {
        let effects = &self.effects;
        let Some(port) =
            crate::nodeport::pick_port(&self.cfg, &site.name, |p| effects.port_free(p))
        else {
            return Err(SiteError::Other(format!(
                "No free port between {} and {} for {}.bas.",
                crate::nodeport::NODE_PORTS.start(),
                crate::nodeport::NODE_PORTS.end(),
                site.name
            )));
        };
        if site.port == Some(port) {
            return Ok(site);
        }
        let old = site.port;
        self.set_site_port(&site.name, Some(port));
        if let Err(e) = self.save() {
            self.set_site_port(&site.name, old);
            return Err(e.into());
        }
        Ok(Site {
            port: Some(port),
            ..site
        })
    }

    fn set_site_port(&mut self, name: &str, port: Option<u16>) {
        if let Some(s) = self.cfg.sites.iter_mut().find(|s| s.name == name) {
            s.port = port;
        }
    }

    /// After the on vhost passed `nginx -t`: pools, services, the database,
    /// reload, then the dev processes. A failure before the reload undoes
    /// what this call started and restores the vhost.
    fn finish_on(&mut self, site: &Site, restore: impl Fn(&Self)) -> Result<(), SiteError> {
        let info = inspect(site);
        let mut after_on = self.on.clone();
        after_on.insert(site.name.clone());
        let mut after_needs = self.needs.clone();
        after_needs.insert(site.name.clone(), info.needs.services.clone());
        let before = self.desired(&self.on, &self.needs);
        let after = self.desired(&after_on, &after_needs);
        let (pools, _) = plan::pool_changes(&before, &after);
        let (services, _) = plan::service_changes(&before, &after);

        let mut started_pools: Vec<&String> = Vec::new();
        let mut started_services: Vec<Service> = Vec::new();
        let result = (|| {
            for v in &pools {
                self.effects
                    .start_pool(v)
                    .map_err(|e| format!("PHP {v} did not start: {e}"))?;
                started_pools.push(v);
            }
            for s in &services {
                self.effects
                    .start_service(*s)
                    .map_err(|e| format!("{} did not start: {e}", s.label()))?;
                started_services.push(*s);
            }
            if let Some(db) = &info.needs.db {
                self.effects
                    .ensure_database(db)
                    .map_err(|e| format!("the database {} could not be made: {e}", db.database))?;
            }
            self.effects
                .nginx_reload()
                .map_err(|e| format!("nginx did not reload: {e}"))
        })();
        if let Err(e) = result {
            for s in started_services.iter().rev() {
                let _ = self.effects.stop_service(*s);
            }
            for v in started_pools.iter().rev() {
                let _ = self.effects.stop_pool(v);
            }
            restore(self);
            return Err(SiteError::Other(e));
        }
        self.on = after_on;
        self.needs = after_needs;
        let errors = if info.dev.procs.is_empty() {
            Vec::new()
        } else {
            let (cert, key) = self.cert_files(&site.name);
            self.effects.start_dev(site, &cert, &key, &info.dev.procs)
        };
        self.dev_errors.insert(site.name.clone(), errors);
        Ok(())
    }

    /// After the off vhost passed `nginx -t`: reload, stop the dev processes,
    /// then the pools and services no on site needs any more.
    fn finish_off(&mut self, site: &Site, restore: impl Fn(&Self)) -> Result<(), SiteError> {
        if let Err(e) = self.effects.nginx_reload() {
            restore(self);
            return Err(SiteError::Other(format!("nginx did not reload: {e}")));
        }
        self.effects.stop_dev(&site.name);
        let before = self.desired(&self.on, &self.needs);
        self.on.remove(&site.name);
        self.needs.remove(&site.name);
        self.dev_errors.remove(&site.name);
        let after = self.desired(&self.on, &self.needs);
        let (_, pools) = plan::pool_changes(&before, &after);
        let (_, services) = plan::service_changes(&before, &after);
        for v in &pools {
            let _ = self.effects.stop_pool(v);
        }
        for s in &services {
            let _ = self.effects.stop_service(*s);
        }
        Ok(())
    }
}

impl<E: Effects> Sites<E> {
    /// `nginx/sites/<name>.share.conf`. Names have no dot, so this never
    /// clashes with a site's own `<name>.conf`.
    pub fn share_file(&self, name: &str) -> PathBuf {
        self.dirs.nginx_sites().join(format!("{name}.share.conf"))
    }

    /// Step 1 of Share, under the sites lock: turns the site on if it is off,
    /// picks a free port and starts cloudflared. The link comes later
    /// (`finish_share`, or `abandon_share` when none comes).
    pub fn begin_share(&mut self, name: &str) -> Result<ShareTicket, SiteError> {
        let Some(site) = self.cfg.site(name) else {
            return Err(SiteError::Other(format!("there is no site called {name}")));
        };
        share_allowed(site.kind())?;
        if self.shares.contains_key(name) {
            return Err(SiteError::Other(format!("{name}.bas is already shared")));
        }
        let taken: BTreeSet<u16> = self.shares.values().map(ShareState::port).collect();
        let port = SHARE_PORTS
            .clone()
            .find(|p| !taken.contains(p) && self.effects.port_free(*p))
            .ok_or_else(|| {
                SiteError::Other(format!(
                    "no free port for sharing: {} to {} are all in use",
                    SHARE_PORTS.start(),
                    SHARE_PORTS.end()
                ))
            })?;
        self.set_on(name, true)?;
        self.effects
            .start_tunnel(name, port)
            .map_err(|e| SiteError::Other(format!("cloudflared did not start: {e}")))?;
        self.share_attempts += 1;
        let attempt = self.share_attempts;
        self.shares
            .insert(name.to_string(), ShareState::Starting { port, attempt });
        Ok(ShareTicket { port, attempt })
    }

    /// Step 3 of Share, under the sites lock: the share server for the link
    /// cloudflared gave. Any failure leaves no file, no tunnel and no share.
    pub fn finish_share(&mut self, name: &str, attempt: u64, url: &str) -> Result<(), SiteError> {
        let Some(ShareState::Starting { port, .. }) = self
            .shares
            .get(name)
            .filter(|s| s.is_attempt(attempt))
            .cloned()
        else {
            return Err(SiteError::Other(format!("sharing {name}.bas was stopped")));
        };
        let result = self.write_share(name, port, url);
        match result {
            Ok(vite) => {
                self.shares.insert(
                    name.to_string(),
                    ShareState::On {
                        port,
                        url: url.to_string(),
                        vite,
                    },
                );
                Ok(())
            }
            Err(e) => {
                let _ = std::fs::remove_file(self.share_file(name));
                self.effects.stop_tunnel(name);
                self.shares.remove(name);
                Err(SiteError::Other(e))
            }
        }
    }

    /// Writes, tests and loads the share server. `Ok(true)`: Vite is proxied.
    fn write_share(&mut self, name: &str, port: u16, url: &str) -> Result<bool, String> {
        let host = link_host(url)
            .ok_or_else(|| format!("Cloudflare gave a link locaDev does not use: {url}"))?
            .to_string();
        let site = self
            .cfg
            .site(name)
            .cloned()
            .ok_or_else(|| format!("there is no site called {name}"))?;
        let vite_port = std::fs::read_to_string(site.path.join("public").join("hot"))
            .ok()
            .and_then(|hot| vite_origin(&hot, name));
        let ctx = ShareCtx {
            name: site.name.clone(),
            root: nginx::web_root(&site.path, site.kind()),
            php_ports: php::pool_ports(&site.php, php::WORKERS),
            port,
            host,
            vite_port,
        };
        std::fs::write(self.share_file(name), render_share(&ctx))
            .map_err(io("write the share's nginx file"))?;
        self.effects
            .nginx_test()
            .map_err(|e| format!("nginx refused the share's settings:\n{e}"))?;
        self.effects
            .nginx_reload()
            .map_err(|e| format!("nginx did not reload: {e}"))?;
        Ok(vite_port.is_some())
    }

    /// No link came: ends cloudflared and forgets the share. A share that is
    /// already on is left alone. The site stays on.
    pub fn abandon_share(&mut self, name: &str, attempt: u64) {
        if self.shares.get(name).is_some_and(|s| s.is_attempt(attempt)) {
            self.shares.remove(name);
            self.effects.stop_tunnel(name);
        }
    }

    /// Step 3 of Share: the wait's outcome. Only the attempt still starting
    /// is finished or ended; one that was stopped (Stop sharing, turned off,
    /// removed) or replaced by a newer Share ends quietly.
    pub fn end_wait(
        &mut self,
        name: &str,
        attempt: u64,
        link: Result<String, String>,
    ) -> Result<(), SiteError> {
        if !self.shares.get(name).is_some_and(|s| s.is_attempt(attempt)) {
            return Ok(());
        }
        match link {
            Ok(url) => self.finish_share(name, attempt, &url),
            Err(e) => {
                self.abandon_share(name, attempt);
                Err(SiteError::Other(e))
            }
        }
    }

    /// Stop sharing: the share server goes, then the tunnel. The site stays on.
    pub fn stop_share(&mut self, name: &str) -> Result<(), SiteError> {
        let Some(state) = self.shares.remove(name) else {
            return Ok(());
        };
        let mut reload = Ok(());
        if let ShareState::On { .. } = state {
            let _ = std::fs::remove_file(self.share_file(name));
            reload = self
                .effects
                .nginx_test()
                .map_err(|e| format!("nginx refused the settings without the share:\n{e}"))
                .and_then(|()| {
                    self.effects
                        .nginx_reload()
                        .map_err(|e| format!("nginx did not reload: {e}"))
                });
        }
        // The tunnel goes whatever nginx said: the link dies either way.
        self.effects.stop_tunnel(name);
        reload.map_err(SiteError::Other)
    }
}

fn not_installed(minor: &str, installed: &[String]) -> Result<(), SiteError> {
    if installed.iter().any(|v| v == minor) {
        Ok(())
    } else {
        Err(SiteError::Other(format!(
            "PHP {minor} is not installed; install it on the PHP page first"
        )))
    }
}

fn io(what: &'static str) -> impl Fn(std::io::Error) -> String {
    move |e| format!("could not {what}: {e}")
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::config::SiteKind;
    use crate::devscript::DevProc;
    use crate::services::{DbNeed, Service, proc_name};

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        hosts: Option<HostsSync>,
        nginx_test_fails: bool,
        fail_service: Option<Service>,
        dev_errors: Vec<String>,
        busy_ports: Vec<u16>,
        dbs: Vec<DbNeed>,
    }

    impl Effects for Fake {
        fn hosts_sync(&mut self) -> HostsSync {
            self.calls.push("hosts".into());
            self.hosts.clone().unwrap_or(HostsSync::Done)
        }
        fn ensure_cert(&mut self, name: &str, cert: &Path, key: &Path) -> Result<(), String> {
            self.calls.push(format!("cert {name}"));
            std::fs::create_dir_all(cert.parent().unwrap()).unwrap();
            std::fs::write(cert, "c").unwrap();
            std::fs::write(key, "k").unwrap();
            Ok(())
        }
        fn nginx_test(&mut self) -> Result<(), String> {
            self.calls.push("nginx -t".into());
            if self.nginx_test_fails {
                Err("nginx: [emerg] bad".into())
            } else {
                Ok(())
            }
        }
        fn nginx_reload(&mut self) -> Result<(), String> {
            self.calls.push("reload".into());
            Ok(())
        }
        fn start_pool(&mut self, php: &str) -> Result<(), String> {
            self.calls.push(format!("start {php}"));
            Ok(())
        }
        fn stop_pool(&mut self, php: &str) -> Result<(), String> {
            self.calls.push(format!("stop {php}"));
            Ok(())
        }
        fn start_service(&mut self, s: Service) -> Result<(), String> {
            self.calls.push(format!("start {}", proc_name(s)));
            if self.fail_service == Some(s) {
                Err("port 3306 is taken".into())
            } else {
                Ok(())
            }
        }
        fn stop_service(&mut self, s: Service) -> Result<(), String> {
            self.calls.push(format!("stop {}", proc_name(s)));
            Ok(())
        }
        fn ensure_database(&mut self, n: &DbNeed) -> Result<(), String> {
            self.calls.push(format!("ensure db {}", n.database));
            self.dbs.push(n.clone());
            Ok(())
        }
        fn start_dev(
            &mut self,
            site: &Site,
            cert: &Path,
            key: &Path,
            procs: &[DevProc],
        ) -> Vec<String> {
            assert!(
                cert.to_string_lossy()
                    .ends_with(&format!("{}.pem", site.name))
            );
            assert!(
                key.to_string_lossy()
                    .ends_with(&format!("{}.key", site.name))
            );
            let names: Vec<&str> = procs.iter().map(|p| p.name.as_str()).collect();
            self.calls
                .push(format!("dev {} {}", site.name, names.join(",")));
            self.dev_errors.clone()
        }
        fn stop_dev(&mut self, site: &str) {
            self.calls.push(format!("stop dev {site}"));
        }
        fn start_tunnel(&mut self, name: &str, port: u16) -> Result<(), String> {
            self.calls.push(format!("tunnel {name} {port}"));
            Ok(())
        }
        fn stop_tunnel(&mut self, name: &str) {
            self.calls.push(format!("untunnel {name}"));
        }
        fn port_free(&self, port: u16) -> bool {
            !self.busy_ports.contains(&port)
        }
    }

    const LARAVEL: &str = r##"{"scripts":{"dev":["Composer\\Config::disableProcessTimeout",
 "npx concurrently -c \"#93c5fd,#c4b5fd,#fb7185,#fdba74\" \"php artisan serve\" \"php artisan queue:listen --tries=1 --timeout=0\" \"php artisan pail --timeout=0\" \"npm run dev\" --names=server,queue,logs,vite --kill-others"]}}"##;

    /// A Laravel project: `.env` (if given), composer.json, package.json, artisan.
    fn laravel(dir: &Path, env: Option<&str>) {
        std::fs::create_dir_all(dir).unwrap();
        if let Some(e) = env {
            std::fs::write(dir.join(".env"), e).unwrap();
        }
        std::fs::write(dir.join("composer.json"), LARAVEL).unwrap();
        std::fs::write(dir.join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        std::fs::write(dir.join("artisan"), "").unwrap();
    }

    fn after_test(calls: &[String]) -> Vec<&str> {
        let i = calls.iter().position(|c| c == "nginx -t").unwrap();
        calls[i + 1..].iter().map(String::as_str).collect()
    }

    #[test]
    fn a_held_service_survives_the_last_site_turning_off() {
        let mut t = setup();
        laravel(
            &t.projects.join("a"),
            Some("DB_CONNECTION=mysql\nDB_DATABASE=a\n"),
        );
        t.sites.add(&t.projects.join("a"), None).unwrap();
        t.sites.effects.calls.clear();
        t.sites.hold(Service::MariaDb, Holder::NewSite).unwrap();
        assert_eq!(t.sites.effects.calls, ["start mariadb"]);
        t.sites.set_on("a", true).unwrap();
        t.sites.set_on("a", false).unwrap();
        let starts = t
            .sites
            .effects
            .calls
            .iter()
            .filter(|c| *c == "start mariadb")
            .count();
        assert_eq!(starts, 1, "{:?}", t.sites.effects.calls);
        assert!(!t.sites.effects.calls.contains(&"stop mariadb".to_string()));
        t.sites.release(Service::MariaDb, Holder::NewSite);
        assert_eq!(t.sites.effects.calls.last().unwrap(), "stop mariadb");
    }

    #[test]
    fn releasing_keeps_a_service_an_on_site_needs() {
        let mut t = setup();
        laravel(
            &t.projects.join("a"),
            Some("DB_CONNECTION=mysql\nDB_DATABASE=a\n"),
        );
        t.sites.add(&t.projects.join("a"), None).unwrap();
        t.sites.set_on("a", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.hold(Service::MariaDb, Holder::NewSite).unwrap();
        t.sites.release(Service::MariaDb, Holder::NewSite);
        assert!(
            t.sites.effects.calls.is_empty(),
            "{:?}",
            t.sites.effects.calls
        );
    }

    #[test]
    fn a_hold_that_cannot_start_is_not_kept() {
        let mut t = setup();
        t.sites.effects.fail_service = Some(Service::MariaDb);
        assert!(t.sites.hold(Service::MariaDb, Holder::NewSite).is_err());
        t.sites.effects.fail_service = None;
        t.sites.effects.calls.clear();
        t.sites.release(Service::MariaDb, Holder::NewSite);
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn holders_let_go_independently() {
        let mut t = setup();
        t.sites.hold(Service::MariaDb, Holder::NewSite).unwrap();
        t.sites.hold(Service::MariaDb, Holder::Databases).unwrap();
        let starts = |t: &T| {
            t.sites
                .effects
                .calls
                .iter()
                .filter(|c| *c == "start mariadb")
                .count()
        };
        assert_eq!(starts(&t), 1, "{:?}", t.sites.effects.calls);
        t.sites.effects.calls.clear();
        t.sites.release(Service::MariaDb, Holder::NewSite);
        assert!(
            t.sites.effects.calls.is_empty(),
            "{:?}",
            t.sites.effects.calls
        );
        t.sites.release(Service::MariaDb, Holder::Databases);
        assert_eq!(t.sites.effects.calls, ["stop mariadb"]);
        // The other order.
        t.sites.hold(Service::MariaDb, Holder::Databases).unwrap();
        t.sites.hold(Service::MariaDb, Holder::NewSite).unwrap();
        t.sites.effects.calls.clear();
        t.sites.release(Service::MariaDb, Holder::Databases);
        assert!(
            t.sites.effects.calls.is_empty(),
            "{:?}",
            t.sites.effects.calls
        );
        t.sites.release(Service::MariaDb, Holder::NewSite);
        assert_eq!(t.sites.effects.calls, ["stop mariadb"]);
    }

    #[test]
    fn releasing_what_you_never_held_does_nothing() {
        let mut t = setup();
        t.sites.hold(Service::MariaDb, Holder::NewSite).unwrap();
        t.sites.effects.calls.clear();
        t.sites.release(Service::MariaDb, Holder::Databases);
        t.sites.release(Service::Meilisearch, Holder::NewSite);
        assert!(
            t.sites.effects.calls.is_empty(),
            "{:?}",
            t.sites.effects.calls
        );
        assert!(t.sites.is_held(Service::MariaDb, Holder::NewSite));
        assert!(!t.sites.is_held(Service::MariaDb, Holder::Databases));
    }

    #[test]
    fn start_detects_kinds_once_and_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let lara = tmp.path().join("lara");
        laravel(&lara, None);
        let gone = tmp.path().join("gone");
        let dirs = DataDirs::new(tmp.path().join("data"));
        let mut cfg = Config::default();
        cfg.sites.push(Site::new("lara".into(), lara, "8.4".into()));
        cfg.sites.push(Site::new("gone".into(), gone, "8.4".into()));
        cfg.save(&dirs.config_file()).unwrap();
        let sites = Sites::start(dirs.clone(), Fake::default()).unwrap();
        assert_eq!(sites.cfg.sites[0].kind, Some(SiteKind::Laravel));
        let text = std::fs::read_to_string(dirs.config_file()).unwrap();
        assert!(text.contains("\"kind\": \"laravel\""), "{text}");
        // A folder that is not there yet (a drive not ready at sign-in) is
        // not decided: it stays kind-less and acts as PHP until it is back.
        assert_eq!(sites.cfg.sites[1].kind, None);
        assert!(!text.contains("\"kind\": \"php\""), "{text}");
        drop(sites);
        let before = std::fs::metadata(dirs.config_file())
            .unwrap()
            .modified()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let _again = Sites::start(dirs.clone(), Fake::default()).unwrap();
        assert_eq!(std::fs::read_to_string(dirs.config_file()).unwrap(), text);
        let after = std::fs::metadata(dirs.config_file())
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after, "a second start saves nothing");
    }

    #[test]
    fn a_folder_back_at_the_next_start_is_detected_then() {
        let tmp = tempfile::tempdir().unwrap();
        let later = tmp.path().join("later");
        let dirs = DataDirs::new(tmp.path().join("data"));
        let mut cfg = Config::default();
        cfg.sites
            .push(Site::new("later".into(), later.clone(), "8.4".into()));
        cfg.save(&dirs.config_file()).unwrap();
        drop(Sites::start(dirs.clone(), Fake::default()).unwrap());
        laravel(&later, None);
        let sites = Sites::start(dirs.clone(), Fake::default()).unwrap();
        assert_eq!(sites.cfg.sites[0].kind, Some(SiteKind::Laravel));
        assert_eq!(saved_at(&dirs).sites[0].kind, Some(SiteKind::Laravel));
    }

    #[test]
    fn a_failed_detection_save_does_not_stop_start() {
        let tmp = tempfile::tempdir().unwrap();
        let lara = tmp.path().join("lara");
        laravel(&lara, None);
        let dirs = DataDirs::new(tmp.path().join("data"));
        let mut cfg = Config::default();
        cfg.sites.push(Site::new("lara".into(), lara, "8.4".into()));
        cfg.save(&dirs.config_file()).unwrap();
        // The save goes through config.json.tmp: a folder there makes it fail.
        std::fs::create_dir(dirs.config_file().with_file_name("config.json.tmp")).unwrap();
        let sites = Sites::start(dirs.clone(), Fake::default()).unwrap();
        assert_eq!(sites.cfg.sites[0].kind, Some(SiteKind::Laravel));
    }

    #[test]
    fn add_sets_the_detected_kind() {
        let mut t = setup();
        let p = t.projects.join("shop");
        std::fs::write(p.join("package.json"), r#"{"scripts":{"dev":"next dev"}}"#).unwrap();
        let site = t.sites.add(&p, None).unwrap();
        assert_eq!(site.kind, Some(SiteKind::Node));
        assert_eq!(saved(&t).sites[0].kind, Some(SiteKind::Node));
    }

    fn node_site(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"7"}}"#,
        )
        .unwrap();
    }

    #[test]
    fn turning_a_node_site_on_saves_its_port() {
        let mut t = setup();
        node_site(&t.projects.join("shop"));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        assert_eq!(saved(&t).sites[0].port, Some(3100));
        assert_eq!(t.sites.cfg.sites[0].port, Some(3100));
    }

    #[test]
    fn node_site_with_no_free_port_does_not_turn_on() {
        let mut t = setup();
        node_site(&t.projects.join("shop"));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.busy_ports = crate::nodeport::NODE_PORTS.collect();
        let e = t.sites.set_on("shop", true).unwrap_err();
        assert_eq!(
            e.to_string(),
            "No free port between 3100 and 3199 for shop.bas."
        );
        assert!(t.sites.on.is_empty());
    }

    #[test]
    fn node_vhost_uses_the_saved_port() {
        let mut t = setup();
        node_site(&t.projects.join("shop"));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.busy_ports = vec![3100];
        t.sites.set_on("shop", true).unwrap();
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(conf.contains("proxy_pass http://127.0.0.1:3101;"), "{conf}");
        assert_eq!(saved(&t).sites[0].port, Some(3101));
        assert!(
            !t.sites
                .effects
                .calls
                .iter()
                .any(|c| c.starts_with("start 8."))
        );
    }

    #[test]
    fn node_site_without_node_modules_reports_and_shows_install() {
        let mut t = setup();
        node_site(&t.projects.join("shop"));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        // `npm run dev` starts and then ends: the turn-on does not wait or
        // fail. The details page shows the Install button (missing
        // node_modules) and the process's last lines; nginx shows the
        // starting page, which points there.
        t.sites.set_on("shop", true).unwrap();
        assert!(t.sites.on.contains("shop"));
        assert!(t.sites.effects.calls.contains(&"dev shop dev".to_string()));
        assert!(inspect(&t.sites.cfg.sites[0]).missing_node_modules);
        let page = std::fs::read_to_string(t.sites.starting_page_file("shop")).unwrap();
        assert!(page.contains("details page"), "{page}");
    }

    #[test]
    fn starting_page_written_and_removed_with_the_site() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let page = t.sites.starting_page_file("shop");
        assert!(page.ends_with("shop.starting.html"));
        assert!(std::fs::read_to_string(&page).unwrap().contains("shop.bas"));
        t.sites.remove("shop").unwrap();
        assert!(!page.exists());
    }

    #[test]
    fn set_kind_restarts_an_on_site_as_the_new_kind() {
        let mut t = setup();
        node_site(&t.projects.join("shop"));
        std::fs::write(t.projects.join("shop/index.php"), "").unwrap();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        assert_eq!(t.sites.cfg.sites[0].kind, Some(SiteKind::Php));
        t.sites.set_on("shop", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_kind("shop", SiteKind::Node).unwrap();
        let c = &t.sites.effects.calls;
        assert!(c.contains(&"stop 8.4".to_string()), "{c:?}");
        assert!(c.contains(&"dev shop dev".to_string()), "{c:?}");
        assert!(t.sites.on.contains("shop"));
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(conf.contains("proxy_pass http://127.0.0.1:3100;"));
        assert_eq!(saved(&t).sites[0].kind, Some(SiteKind::Node));
    }

    #[test]
    fn set_kind_refused_while_env_switch_on() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_env_switch("shop", true).unwrap();
        let e = t.sites.set_kind("shop", SiteKind::Php).unwrap_err();
        assert_eq!(
            e.to_string(),
            "Turn off \"Use locaDev's services\" for shop.bas first."
        );
        assert_eq!(t.sites.cfg.sites[0].kind, Some(SiteKind::Laravel));
    }

    #[test]
    fn set_kind_rolls_back_when_save_fails() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let cfg = t.sites.dirs.config_file();
        std::fs::remove_file(&cfg).unwrap();
        std::fs::create_dir(&cfg).unwrap();
        assert!(t.sites.set_kind("shop", SiteKind::Node).is_err());
        assert_eq!(t.sites.cfg.sites[0].kind, Some(SiteKind::Php));
    }

    #[test]
    fn set_mariadb_restarts_an_on_php_site() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_mariadb("shop", true).unwrap();
        assert_eq!(t.sites.needs["shop"], BTreeSet::from([Service::MariaDb]));
        assert!(t.sites.effects.calls.contains(&"start mariadb".to_string()));
        assert!(saved(&t).sites[0].mariadb);
    }

    #[test]
    fn set_scheduler_restarts_an_on_laravel_site_with_the_scheduler() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), None);
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_scheduler("shop", true).unwrap();
        assert!(
            t.sites
                .effects
                .calls
                .contains(&"dev shop queue,vite,scheduler".to_string()),
            "{:?}",
            t.sites.effects.calls
        );
        assert!(saved(&t).sites[0].scheduler);
    }

    #[test]
    fn set_scheduler_only_for_laravel() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let e = t.sites.set_scheduler("shop", true).unwrap_err();
        assert_eq!(e.to_string(), "The scheduler is for Laravel sites only.");
        assert!(t.sites.set_scheduler("shop", false).is_ok());
    }

    #[test]
    fn send_dumps_rewrites_an_on_site_and_starts_the_dump_server() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_dumps("shop", true).unwrap();
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(conf.contains("VAR_DUMPER_SERVER 127.0.0.1:9912"), "{conf}");
        assert!(t.sites.effects.calls.contains(&"start dumps".to_string()));
        assert!(saved(&t).sites[0].dumps);
        t.sites.set_dumps("shop", false).unwrap();
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(!conf.contains("VAR_DUMPER"), "{conf}");
        assert!(t.sites.effects.calls.contains(&"stop dumps".to_string()));
        assert!(!saved(&t).sites[0].dumps);
    }

    #[test]
    fn send_dumps_is_refused_for_node_sites() {
        let mut t = setup();
        node_site(&t.projects.join("app"));
        t.sites.add(&t.projects.join("app"), None).unwrap();
        let e = t.sites.set_dumps("app", true).unwrap_err().to_string();
        assert!(e.contains("PHP"), "{e}");
        assert!(!saved(&t).sites[0].dumps);
    }

    #[test]
    fn env_switch_only_for_laravel() {
        let mut t = setup();
        std::fs::write(t.projects.join("shop/.env"), SAIL_ENV).unwrap();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let e = t.sites.set_env_switch("shop", true).unwrap_err();
        assert_eq!(
            e.to_string(),
            "Use locaDev's services is for Laravel sites only."
        );
    }

    #[test]
    fn share_refused_for_node_and_wordpress() {
        let mut t = setup();
        node_site(&t.projects.join("shop"));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let e = t.sites.begin_share("shop").unwrap_err();
        assert_eq!(
            e.to_string(),
            "Share to phone is not available for Node and WordPress sites yet."
        );
        assert!(share_allowed(SiteKind::WordPress).is_err());
        assert!(share_allowed(SiteKind::Laravel).is_ok());
        t.sites.add(&t.projects.join("blog"), None).unwrap();
        assert!(t.sites.begin_share("blog").is_ok());
    }

    fn own() -> Vec<(u16, String)> {
        vec![(3306, "MariaDB".into())]
    }

    #[test]
    fn add_proxy_adds_an_on_site_with_its_port_and_no_php() {
        let mut t = setup();
        let site = t.sites.add_proxy("api", 8080, &own()).unwrap();
        assert_eq!(site.kind, Some(SiteKind::Proxy));
        assert_eq!(site.port, Some(8080));
        assert_eq!(site.path, t.sites.dirs.proxies().join("api"));
        assert!(site.path.is_dir(), "its own empty folder");
        assert_eq!(saved(&t).sites[0].kind, Some(SiteKind::Proxy));
        assert!(t.sites.on.contains("api"), "added on");
        let conf = std::fs::read_to_string(t.sites.vhost_file("api")).unwrap();
        assert!(conf.contains("proxy_pass http://127.0.0.1:8080;"), "{conf}");
        let page = std::fs::read_to_string(t.sites.starting_page_file("api")).unwrap();
        assert!(page.contains("Nothing answers on port 8080"), "{page}");
        let c = &t.sites.effects.calls;
        assert!(c.contains(&"hosts".to_string()), "{c:?}");
        assert!(!c.iter().any(|c| c.starts_with("start ")), "{c:?}");
        assert!(!c.iter().any(|c| c.starts_with("dev ")), "{c:?}");
        assert!(share_allowed(SiteKind::Proxy).is_err());
    }

    #[test]
    fn add_proxy_refuses_a_bad_port_before_anything_runs() {
        let mut t = setup();
        let e = t.sites.add_proxy("api", 3306, &own()).unwrap_err();
        assert_eq!(
            e.to_string(),
            "Port 3306 is locaDev's own (MariaDB). Choose another."
        );
        assert!(t.sites.add_proxy("api", 0, &own()).is_err());
        assert!(t.sites.effects.calls.is_empty());
        assert!(t.sites.cfg.sites.is_empty());
    }

    #[test]
    fn add_proxy_declined_leaves_nothing() {
        let mut t = setup();
        t.sites.effects.hosts = Some(HostsSync::Declined);
        assert!(t.sites.add_proxy("api", 8080, &own()).is_err());
        assert!(t.sites.cfg.sites.is_empty());
        assert!(!t.sites.dirs.proxies().join("api").exists());
        assert!(!t.sites.vhost_file("api").exists());
    }

    #[test]
    fn add_proxy_name_clash_is_taken() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let e = t.sites.add_proxy("shop", 8080, &own()).unwrap_err();
        assert_eq!(e, SiteError::Name(NameError::Taken("shop".into())));
    }

    #[test]
    fn set_proxy_port_restarts_an_on_proxy_on_the_new_port() {
        let mut t = setup();
        t.sites.add_proxy("api", 8080, &own()).unwrap();
        t.sites.set_proxy_port("api", 9000, &own()).unwrap();
        assert_eq!(saved(&t).sites[0].port, Some(9000));
        assert!(t.sites.on.contains("api"));
        let conf = std::fs::read_to_string(t.sites.vhost_file("api")).unwrap();
        assert!(conf.contains("proxy_pass http://127.0.0.1:9000;"), "{conf}");
        let page = std::fs::read_to_string(t.sites.starting_page_file("api")).unwrap();
        assert!(page.contains("port 9000"));
        assert!(t.sites.set_proxy_port("api", 3306, &own()).is_err());
        assert_eq!(t.sites.cfg.sites[0].port, Some(9000));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        assert_eq!(
            t.sites
                .set_proxy_port("shop", 9000, &own())
                .unwrap_err()
                .to_string(),
            "shop.bas is not a Proxy site."
        );
    }

    #[test]
    fn m7a_and_m7c_switches_do_not_apply_to_a_proxy() {
        let mut t = setup();
        t.sites.add_proxy("api", 8080, &own()).unwrap();
        let e = t.sites.set_dumps("api", true).unwrap_err().to_string();
        assert!(e.contains("Proxy"), "{e}");
        assert!(t.sites.set_scheduler("api", true).is_err());
        let site = t.sites.cfg.site("api").unwrap();
        assert!(!site.dumps && !site.scheduler);
        let conf = std::fs::read_to_string(t.sites.vhost_file("api")).unwrap();
        assert!(!conf.contains("VAR_DUMPER"), "{conf}");
    }

    #[test]
    fn a_proxy_keeps_its_type_and_others_cannot_become_one() {
        let mut t = setup();
        t.sites.add_proxy("api", 8080, &own()).unwrap();
        assert!(t.sites.set_kind("api", SiteKind::Php).is_err());
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        assert!(t.sites.set_kind("shop", SiteKind::Proxy).is_err());
        assert_eq!(t.sites.cfg.site("api").unwrap().kind, Some(SiteKind::Proxy));
        assert_eq!(t.sites.cfg.site("shop").unwrap().kind, Some(SiteKind::Php));
    }

    #[test]
    fn removing_a_proxy_removes_its_folder() {
        let mut t = setup();
        t.sites.add_proxy("api", 8080, &own()).unwrap();
        t.sites.remove("api").unwrap();
        assert!(!t.sites.dirs.proxies().join("api").exists());
        assert!(!t.sites.vhost_file("api").exists());
    }

    #[test]
    fn add_new_uses_the_chosen_php() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), None);
        let site = t
            .sites
            .add_new(&t.projects.join("shop"), "shop", "8.3", SiteKind::Laravel)
            .unwrap();
        assert_eq!(site.php, "8.3");
        assert_eq!(t.sites.cfg.site("shop").unwrap().php, "8.3");
        assert!(!t.sites.on.contains("shop"));
    }

    fn installed() -> Vec<String> {
        vec!["8.3".into(), "8.4".into()]
    }

    #[test]
    fn set_php_restarts_an_on_site() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), None);
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        assert_eq!(t.sites.on_sites_using("8.4"), ["shop"]);
        t.sites.effects.calls.clear();
        t.sites.set_php("shop", "8.3", &installed()).unwrap();
        let calls = &t.sites.effects.calls;
        let stop = calls.iter().position(|c| c == "stop 8.4");
        let start = calls.iter().position(|c| c == "start 8.3");
        assert!(
            stop.is_some() && start.is_some() && stop < start,
            "{calls:?}"
        );
        assert!(t.sites.on.contains("shop"));
        assert_eq!(saved(&t).site("shop").unwrap().php, "8.3");
        assert_eq!(t.sites.on_sites_using("8.3"), ["shop"]);
        assert!(t.sites.on_sites_using("8.4").is_empty());
        // Same version: nothing happens.
        t.sites.effects.calls.clear();
        t.sites.set_php("shop", "8.3", &installed()).unwrap();
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn restart_pool_only_when_a_site_uses_it() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), None);
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        assert!(!t.sites.restart_pool("8.4").unwrap());
        assert!(t.sites.effects.calls.is_empty());
        t.sites.set_on("shop", true).unwrap();
        t.sites.effects.calls.clear();
        assert!(t.sites.restart_pool("8.4").unwrap());
        assert_eq!(t.sites.effects.calls, ["stop 8.4", "start 8.4"]);
        assert!(!t.sites.restart_pool("8.3").unwrap());
    }

    #[test]
    fn set_php_on_an_off_site_starts_nothing() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_php("shop", "8.3", &installed()).unwrap();
        assert!(t.sites.effects.calls.is_empty());
        assert!(!t.sites.on.contains("shop"));
        assert_eq!(saved(&t).site("shop").unwrap().php, "8.3");
    }

    #[test]
    fn set_php_refuses_uninstalled() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let e = t.sites.set_php("shop", "7.4", &installed()).unwrap_err();
        assert!(e.to_string().contains("PHP 7.4 is not installed"), "{e}");
        assert!(t.sites.set_php("gone", "8.3", &installed()).is_err());
        assert_eq!(saved(&t).site("shop").unwrap().php, "8.4");
    }

    #[test]
    fn projects_dir_refuses_relative_and_empty() {
        let mut t = setup();
        let before = saved(&t).settings.projects_dir;
        let e = t.sites.set_projects_dir(Path::new("")).unwrap_err();
        assert!(e.to_string().contains("Choose a folder"), "{e}");
        let e = t.sites.set_projects_dir(Path::new("Sites")).unwrap_err();
        assert!(e.to_string().contains("full path"), "{e}");
        assert_eq!(saved(&t).settings.projects_dir, before);
    }

    #[cfg(windows)]
    #[test]
    fn projects_dir_on_missing_drive_refused() {
        let mut t = setup();
        let drive = ('D'..='Z')
            .rev()
            .find(|d| !Path::new(&format!("{d}:\\")).exists())
            .expect("a free drive letter");
        let e = t
            .sites
            .set_projects_dir(Path::new(&format!("{drive}:\\Sites")))
            .unwrap_err();
        assert!(e.to_string().contains("drive"), "{e}");
    }

    #[test]
    fn projects_dir_saved() {
        let mut t = setup();
        let dir = t.projects.join("not made yet");
        t.sites.set_projects_dir(&dir).unwrap();
        assert_eq!(saved(&t).settings.projects_dir, dir);
        assert_eq!(t.sites.cfg.settings.projects_dir, dir);
    }

    #[test]
    fn set_default_php_saves() {
        let mut t = setup();
        t.sites.set_default_php("8.3", &installed()).unwrap();
        assert_eq!(saved(&t).settings.default_php, "8.3");
        let shims = std::fs::read_to_string(t.sites.dirs.bin().join("shims.json")).unwrap();
        assert!(shims.contains("\"default_php\": \"8.3\""), "{shims}");
        assert!(t.sites.set_default_php("7.4", &installed()).is_err());
        assert_eq!(saved(&t).settings.default_php, "8.3");
    }

    #[test]
    fn turning_on_a_wordpress_site_makes_its_database() {
        let mut t = setup();
        let dir = t.projects.join("blog");
        std::fs::create_dir_all(dir.join("public")).unwrap();
        std::fs::write(
            dir.join("wp-config.php"),
            "<?php\ndefine( \"DB_NAME\", \"blogdb\" );\ndefine('DB_USER','wp');\ndefine('DB_PASSWORD','pw');\ndefine('DB_HOST','127.0.0.1');\n",
        )
        .unwrap();
        t.sites.add(&dir, None).unwrap();
        t.sites.set_on("blog", true).unwrap();
        assert_eq!(
            t.sites.effects.dbs,
            [DbNeed {
                database: "blogdb".into(),
                user: "wp".into(),
                password: "pw".into(),
                from_wp_config: true,
            }]
        );
        let conf = std::fs::read_to_string(t.sites.vhost_file("blog")).unwrap();
        assert!(conf.contains("/index.php?$args;"), "{conf}");
        let root = dir.to_string_lossy().replace('\\', "/");
        assert!(conf.contains(&format!("root \"{root}\";")), "{conf}");
    }

    #[test]
    fn turning_on_starts_services_then_reloads_then_dev() {
        let mut t = setup();
        laravel(
            &t.projects.join("shop"),
            Some("DB_CONNECTION=mysql\nDB_DATABASE=shop\n"),
        );
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", true).unwrap();
        assert_eq!(
            after_test(&t.sites.effects.calls),
            [
                "start 8.4",
                "start mariadb",
                "ensure db shop",
                "reload",
                "dev shop queue,vite"
            ]
        );
        assert_eq!(t.sites.needs["shop"], BTreeSet::from([Service::MariaDb]));
        assert!(t.sites.dev_errors["shop"].is_empty());
    }

    #[test]
    fn a_laravel_site_on_redis_starts_redis_and_stops_it_after() {
        let mut t = setup();
        laravel(
            &t.projects.join("shop"),
            Some("CACHE_STORE=redis\nREDIS_CLIENT=predis\n"),
        );
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", true).unwrap();
        assert!(t.sites.effects.calls.contains(&"start redis".to_string()));
        assert_eq!(t.sites.needs["shop"], BTreeSet::from([Service::Redis]));
        t.sites.set_on("shop", false).unwrap();
        assert_eq!(t.sites.effects.calls.last().unwrap(), "stop redis");
    }

    #[test]
    fn a_service_that_fails_rolls_back() {
        let mut t = setup();
        laravel(
            &t.projects.join("shop"),
            Some("DB_CONNECTION=mysql\nSCOUT_DRIVER=meilisearch\n"),
        );
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let off = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        t.sites.effects.calls.clear();
        t.sites.effects.fail_service = Some(Service::Meilisearch);
        let err = t.sites.set_on("shop", true).unwrap_err().to_string();
        assert!(
            err.contains("Meilisearch") && err.contains("3306 is taken"),
            "{err}"
        );
        let calls = &t.sites.effects.calls;
        assert!(calls.contains(&"stop mariadb".to_string()), "{calls:?}");
        assert!(calls.contains(&"stop 8.4".to_string()), "{calls:?}");
        assert!(
            calls.iter().position(|c| c == "stop mariadb")
                < calls.iter().position(|c| c == "stop 8.4"),
            "services stop before pools: {calls:?}"
        );
        assert!(!calls.contains(&"reload".to_string()));
        assert!(!calls.iter().any(|c| c.starts_with("dev ")));
        assert_eq!(
            std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap(),
            off
        );
        assert!(t.sites.on.is_empty());
        assert!(t.sites.needs.is_empty());
    }

    #[test]
    fn dev_failures_do_not_stop_the_site() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), None);
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.dev_errors = vec!["vite: cannot start".into()];
        t.sites.set_on("shop", true).unwrap();
        assert!(t.sites.on.contains("shop"));
        assert_eq!(t.sites.dev_errors["shop"], ["vite: cannot start"]);
    }

    #[test]
    fn a_shared_service_stays_for_the_other_site() {
        let mut t = setup();
        laravel(
            &t.projects.join("shop"),
            Some("DB_CONNECTION=mysql\nDB_DATABASE=shop\n"),
        );
        laravel(
            &t.projects.join("blog"),
            Some("DB_CONNECTION=mariadb\nDB_DATABASE=blog\n"),
        );
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.add(&t.projects.join("blog"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.set_on("blog", true).unwrap();
        assert_eq!(
            t.sites
                .effects
                .calls
                .iter()
                .filter(|c| *c == "start mariadb")
                .count(),
            1,
            "{:?}",
            t.sites.effects.calls
        );
        assert!(
            t.sites
                .effects
                .calls
                .contains(&"ensure db blog".to_string())
        );
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", false).unwrap();
        assert_eq!(
            t.sites.effects.calls,
            ["nginx -t", "reload", "stop dev shop"]
        );
        t.sites.effects.calls.clear();
        t.sites.set_on("blog", false).unwrap();
        assert_eq!(
            t.sites.effects.calls,
            [
                "nginx -t",
                "reload",
                "stop dev blog",
                "stop 8.4",
                "stop mariadb"
            ]
        );
        assert!(t.sites.needs.is_empty());
        assert!(!t.sites.dev_errors.contains_key("blog"));
    }

    #[test]
    fn a_site_without_env_starts_no_services() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), None);
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", true).unwrap();
        assert_eq!(
            after_test(&t.sites.effects.calls),
            ["start 8.4", "reload", "dev shop queue,vite"]
        );
    }

    struct T {
        _tmp: tempfile::TempDir,
        projects: PathBuf,
        sites: Sites<Fake>,
    }

    fn setup() -> T {
        let tmp = tempfile::tempdir().unwrap();
        let projects = tmp.path().join("My Projects");
        for p in ["shop", "blog", "Shop!"] {
            std::fs::create_dir_all(projects.join(p)).unwrap();
        }
        let dirs = DataDirs::new(tmp.path().join("data"));
        let sites = Sites::start(dirs, Fake::default()).unwrap();
        T {
            _tmp: tmp,
            projects,
            sites,
        }
    }

    fn saved_at(dirs: &DataDirs) -> Config {
        Config::load(&dirs.config_file()).unwrap()
    }

    fn saved(t: &T) -> Config {
        Config::load(&t.sites.dirs.config_file()).unwrap()
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|r| {
                r.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn add_site_writes_off_vhost_and_saves() {
        let mut t = setup();
        let site = t.sites.add(&t.projects.join("shop"), None).unwrap();
        assert_eq!(site.name, "shop");
        assert_eq!(site.php, "8.4");
        assert_eq!(saved(&t).sites, vec![site.clone()]);
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(conf.contains("location = /__locadev/turn-on"), "starts off");
        let page = std::fs::read_to_string(t.sites.off_page_file("shop")).unwrap();
        assert!(page.contains(&site.token));
        assert_eq!(
            t.sites.effects.calls,
            ["cert shop", "nginx -t", "hosts", "reload"]
        );
        assert!(t.sites.on.is_empty());
    }

    #[test]
    fn the_sites_log_folder_is_there_before_nginx_checks_it() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let logs = t.sites.dirs.site_logs("shop");
        assert!(logs.is_dir());
        std::fs::remove_dir_all(&logs).unwrap();
        t.sites.set_on("shop", true).unwrap();
        assert!(logs.is_dir(), "made again before the on vhost is tested");
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(conf.contains("nginx-error.log"), "{conf}");
    }

    #[test]
    fn doctors_nginx_check_makes_the_log_folders_first() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let logs = t.sites.dirs.site_logs("shop");
        std::fs::remove_dir_all(&logs).unwrap();
        t.sites.make_log_dirs().unwrap();
        assert!(logs.is_dir());
    }

    #[test]
    fn dropping_several_folders_asks_windows_once() {
        let mut t = setup();
        let folders = [t.projects.join("shop"), t.projects.join("blog")];
        let r = t.sites.add_many(&folders);
        assert_eq!(
            r.iter()
                .map(|x| x.as_ref().unwrap().as_str())
                .collect::<Vec<_>>(),
            ["shop", "blog"]
        );
        assert_eq!(
            t.sites.effects.calls,
            [
                "cert shop",
                "nginx -t",
                "cert blog",
                "nginx -t",
                "hosts",
                "reload"
            ]
        );
        assert_eq!(saved(&t).sites.len(), 2);
    }

    #[test]
    fn a_batch_skips_taken_names_and_adds_the_rest() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        // "Shop!" also makes "shop": taken, so only blog is added.
        let folders = [t.projects.join("Shop!"), t.projects.join("blog")];
        let r = t.sites.add_many(&folders);
        assert!(matches!(&r[0], Err(SiteError::Name(NameError::Taken(n))) if n == "shop"));
        assert_eq!(r[1].as_deref().unwrap(), "blog");
        assert_eq!(
            t.sites
                .effects
                .calls
                .iter()
                .filter(|c| *c == "hosts")
                .count(),
            1
        );
    }

    #[test]
    fn a_declined_batch_adds_nothing() {
        let mut t = setup();
        t.sites.effects.hosts = Some(HostsSync::Declined);
        let folders = [t.projects.join("shop"), t.projects.join("blog")];
        let r = t.sites.add_many(&folders);
        assert!(r.iter().all(|x| x.is_err()));
        assert!(saved(&t).sites.is_empty());
        assert!(files_in(&t.sites.dirs.certs()).is_empty());
        assert!(!t.sites.vhost_file("shop").exists());
    }

    #[test]
    fn add_site_rolls_back_when_uac_declined() {
        let mut t = setup();
        t.sites.add(&t.projects.join("blog"), None).unwrap();
        let before = saved(&t);
        t.sites.effects.hosts = Some(HostsSync::Declined);
        let err = t.sites.add(&t.projects.join("shop"), None).unwrap_err();
        assert!(err.to_string().contains("Windows"), "plain message: {err}");
        assert_eq!(saved(&t), before, "config unchanged");
        assert_eq!(t.sites.cfg, before);
        assert!(!t.sites.vhost_file("shop").exists());
        assert!(!t.sites.off_page_file("shop").exists());
        let (cert, key) = t.sites.cert_files("shop");
        assert!(!cert.exists() && !key.exists());
        assert_eq!(files_in(&t.sites.dirs.certs()), ["blog.key", "blog.pem"]);
    }

    #[test]
    fn add_site_rolls_back_when_hosts_helper_fails() {
        let mut t = setup();
        t.sites.effects.hosts = Some(HostsSync::Failed("access denied".into()));
        let err = t.sites.add(&t.projects.join("shop"), None).unwrap_err();
        assert!(err.to_string().contains("access denied"));
        assert!(saved(&t).sites.is_empty());
        assert!(files_in(&t.sites.dirs.nginx_sites()).is_empty());
    }

    #[test]
    fn add_site_nginx_test_failure_rolls_back() {
        let mut t = setup();
        t.sites.effects.nginx_test_fails = true;
        let err = t.sites.add(&t.projects.join("shop"), None).unwrap_err();
        assert!(err.to_string().contains("[emerg] bad"));
        assert!(saved(&t).sites.is_empty());
        assert!(files_in(&t.sites.dirs.nginx_sites()).is_empty());
        assert!(files_in(&t.sites.dirs.certs()).is_empty());
        assert!(
            !t.sites.effects.calls.contains(&"hosts".to_string()),
            "no UAC prompt"
        );
    }

    #[test]
    fn add_site_name_clash_returns_taken() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let err = t.sites.add(&t.projects.join("Shop!"), None).unwrap_err();
        assert_eq!(err, SiteError::Name(NameError::Taken("shop".into())));
        let s = t
            .sites
            .add(&t.projects.join("Shop!"), Some("shop-2"))
            .unwrap();
        assert_eq!(s.name, "shop-2");
        assert_eq!(s.path, t.projects.join("Shop!"));
    }

    #[test]
    fn a_name_ending_in_key_never_shares_another_sites_files() {
        let mut t = setup();
        for p in ["api", "api-key"] {
            std::fs::create_dir_all(t.projects.join(p)).unwrap();
        }
        t.sites.add(&t.projects.join("api"), None).unwrap();
        t.sites.add(&t.projects.join("api-key"), None).unwrap();
        let (c1, k1) = t.sites.cert_files("api");
        let (c2, k2) = t.sites.cert_files("api-key");
        let all = [&c1, &k1, &c2, &k2];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        t.sites.remove("api-key").unwrap();
        assert!(k1.exists() && c1.exists(), "api keeps its key");
    }

    #[test]
    fn a_folder_path_with_a_dollar_is_refused_before_anything_runs() {
        let mut t = setup();
        let odd = t.projects.join("price$list");
        std::fs::create_dir_all(&odd).unwrap();
        let err = t.sites.add(&odd, None).unwrap_err().to_string();
        assert!(err.contains('$'), "{err}");
        assert!(t.sites.effects.calls.is_empty());
        assert!(t.sites.cfg.sites.is_empty());
    }

    #[test]
    fn add_missing_folder_is_error() {
        let mut t = setup();
        assert!(t.sites.add(&t.projects.join("nope"), None).is_err());
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn set_on_starts_pool_and_writes_on_vhost() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", true).unwrap();
        let conf = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        assert!(conf.contains("fastcgi_pass php_shop;"));
        assert_eq!(t.sites.effects.calls, ["nginx -t", "start 8.4", "reload"]);
        assert!(t.sites.on.contains("shop"));
        // Already on: nothing to do.
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", true).unwrap();
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn set_off_stops_pool_after_reload() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.add(&t.projects.join("blog"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.set_on("blog", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", false).unwrap();
        assert_eq!(
            t.sites.effects.calls,
            ["nginx -t", "reload", "stop dev shop"],
            "blog still uses 8.4"
        );
        t.sites.effects.calls.clear();
        t.sites.set_on("blog", false).unwrap();
        assert_eq!(
            t.sites.effects.calls,
            ["nginx -t", "reload", "stop dev blog", "stop 8.4"]
        );
        assert!(!t.sites.effects.calls.contains(&"hosts".to_string()));
    }

    #[test]
    fn set_on_restores_previous_vhost_when_nginx_test_fails() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let before = std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap();
        t.sites.effects.nginx_test_fails = true;
        t.sites.effects.calls.clear();
        let err = t.sites.set_on("shop", true).unwrap_err();
        assert!(err.to_string().contains("[emerg] bad"));
        assert_eq!(
            std::fs::read_to_string(t.sites.vhost_file("shop")).unwrap(),
            before
        );
        assert!(t.sites.on.is_empty());
        assert_eq!(t.sites.effects.calls, ["nginx -t"], "no pool started");
    }

    #[test]
    fn set_on_unknown_site_is_error() {
        let mut t = setup();
        assert!(t.sites.set_on("gone", true).is_err());
    }

    #[test]
    fn remove_site_turns_off_and_deletes_files() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.remove("shop").unwrap();
        assert!(saved(&t).sites.is_empty());
        assert!(files_in(&t.sites.dirs.nginx_sites()).is_empty());
        assert!(files_in(&t.sites.dirs.certs()).is_empty());
        assert!(t.sites.on.is_empty());
        assert!(t.sites.effects.calls.contains(&"stop 8.4".to_string()));
        assert!(t.sites.effects.calls.contains(&"hosts".to_string()));
    }

    #[test]
    fn remove_site_declined_keeps_site() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let before = saved(&t);
        t.sites.effects.hosts = Some(HostsSync::Declined);
        assert!(t.sites.remove("shop").is_err());
        assert_eq!(saved(&t), before);
        assert!(t.sites.vhost_file("shop").exists());
        assert!(t.sites.cert_files("shop").0.exists());
    }

    #[test]
    fn startup_renders_all_off() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        let dirs = t.sites.dirs.clone();
        let again = Sites::start(dirs, Fake::default()).unwrap();
        assert!(again.on.is_empty());
        let conf = std::fs::read_to_string(again.vhost_file("shop")).unwrap();
        assert!(conf.contains("location = /__locadev/turn-on"));
        assert!(
            again.effects.calls.is_empty(),
            "nginx is not running yet at start"
        );
    }

    const LINK: &str = "https://brave-lion-x7.trycloudflare.com";

    fn share_files(t: &T) -> Vec<String> {
        files_in(&t.sites.dirs.nginx_sites())
            .into_iter()
            .filter(|f| f.ends_with(".share.conf"))
            .collect()
    }

    #[test]
    fn sharing_an_off_site_turns_it_on_first() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        assert_eq!(t.sites.begin_share("shop").unwrap().port, 47900);
        assert_eq!(
            t.sites.effects.calls,
            ["nginx -t", "start 8.4", "reload", "tunnel shop 47900"]
        );
        assert!(t.sites.on.contains("shop"));
        assert_eq!(
            t.sites.shares.get("shop"),
            Some(&ShareState::Starting {
                port: 47900,
                attempt: 1
            })
        );
    }

    #[test]
    fn a_busy_share_port_is_skipped() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.add(&t.projects.join("blog"), None).unwrap();
        t.sites.effects.busy_ports = vec![47900];
        assert_eq!(t.sites.begin_share("shop").unwrap().port, 47901);
        assert_eq!(t.sites.begin_share("blog").unwrap().port, 47902);
    }

    #[test]
    fn finish_writes_the_share_file_tests_and_reloads() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.effects.calls.clear();
        t.sites.finish_share("shop", a, LINK).unwrap();
        let conf = std::fs::read_to_string(t.sites.share_file("shop")).unwrap();
        assert!(conf.contains("fastcgi_param HTTP_HOST brave-lion-x7.trycloudflare.com;"));
        assert!(conf.contains("listen 127.0.0.1:47900;"));
        assert_eq!(t.sites.effects.calls, ["nginx -t", "reload"]);
        assert_eq!(
            t.sites.shares.get("shop"),
            Some(&ShareState::On {
                port: 47900,
                url: LINK.into(),
                vite: false
            })
        );
    }

    #[test]
    fn a_share_refused_by_nginx_leaves_nothing() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.effects.nginx_test_fails = true;
        t.sites.effects.calls.clear();
        let err = t.sites.finish_share("shop", a, LINK).unwrap_err();
        assert!(err.to_string().contains("[emerg] bad"), "{err}");
        assert!(share_files(&t).is_empty());
        assert!(t.sites.effects.calls.contains(&"untunnel shop".to_string()));
        assert!(t.sites.shares.is_empty());
        assert!(t.sites.on.contains("shop"), "the site stays on");
    }

    #[test]
    fn a_share_without_a_link_leaves_nothing() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.effects.calls.clear();
        t.sites.abandon_share("shop", a);
        assert_eq!(t.sites.effects.calls, ["untunnel shop"]);
        assert!(share_files(&t).is_empty());
        assert!(t.sites.shares.is_empty());
        assert!(
            t.sites.on.contains("shop"),
            "Share turned it on; it stays on"
        );
    }

    #[test]
    fn abandon_leaves_a_share_that_is_on() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        t.sites.effects.calls.clear();
        t.sites.abandon_share("shop", a);
        assert!(t.sites.effects.calls.is_empty());
        assert_eq!(share_files(&t), ["shop.share.conf"]);
    }

    #[test]
    fn a_bad_link_is_refused() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.effects.calls.clear();
        assert!(t.sites.finish_share("shop", a, "https://evil.com").is_err());
        assert!(share_files(&t).is_empty());
        assert_eq!(t.sites.effects.calls, ["untunnel shop"]);
        assert!(t.sites.shares.is_empty());
    }

    #[test]
    fn finishing_a_share_that_was_stopped_is_refused() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.stop_share("shop").unwrap();
        assert!(t.sites.finish_share("shop", a, LINK).is_err());
        assert!(share_files(&t).is_empty());
        assert!(t.sites.shares.is_empty());
    }

    #[test]
    fn turning_off_ends_the_share() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_on("shop", false).unwrap();
        let c = &t.sites.effects.calls;
        let untunnel = c.iter().position(|x| x == "untunnel shop").unwrap();
        // The site's own off steps come after the share's test and reload.
        let test = c.iter().rposition(|x| x == "nginx -t").unwrap();
        assert!(untunnel < test, "{c:?}");
        assert!(share_files(&t).is_empty());
        assert!(t.sites.shares.is_empty());
    }

    const SAIL_ENV: &str = "DB_CONNECTION=mysql\nDB_HOST=mysql\nDB_DATABASE=shop\n";

    #[test]
    fn env_switch_on_an_off_site_changes_the_env_and_starts_nothing() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.effects.calls.clear();
        assert!(t.sites.set_env_switch("shop", true).unwrap().is_empty());
        let env = std::fs::read_to_string(t.projects.join("shop/.env")).unwrap();
        assert!(env.contains("DB_HOST=127.0.0.1\n"), "{env}");
        assert!(t.sites.effects.calls.is_empty());
        assert!(t.sites.on.is_empty());
        t.sites.set_env_switch("shop", false).unwrap();
        assert_eq!(
            std::fs::read_to_string(t.projects.join("shop/.env")).unwrap(),
            SAIL_ENV
        );
    }

    #[test]
    fn env_switch_restarts_an_on_site_so_it_uses_mariadb() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        assert!(!t.sites.needs["shop"].contains(&Service::MariaDb));
        t.sites.effects.calls.clear();
        t.sites.set_env_switch("shop", true).unwrap();
        let c = &t.sites.effects.calls;
        let off = c.iter().position(|x| x == "stop dev shop").unwrap();
        let db = c.iter().position(|x| x == "start mariadb").unwrap();
        assert!(off < db, "{c:?}");
        assert!(c.contains(&"ensure db shop".to_string()));
        assert!(t.sites.on.contains("shop"));
        assert!(t.sites.needs["shop"].contains(&Service::MariaDb));
    }

    #[test]
    fn env_switch_for_an_unknown_site_is_an_error() {
        let mut t = setup();
        assert!(t.sites.set_env_switch("gone", true).is_err());
    }

    #[test]
    fn removing_a_site_restores_its_env() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_env_switch("shop", true).unwrap();
        t.sites.remove("shop").unwrap();
        assert_eq!(
            std::fs::read_to_string(t.projects.join("shop/.env")).unwrap(),
            SAIL_ENV
        );
        assert!(files_in(&t.sites.dirs.env_backups()).is_empty());
    }

    #[test]
    fn a_remove_that_cannot_put_the_env_back_is_refused() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_env_switch("shop", true).unwrap();
        std::fs::write(t.projects.join("shop/.env"), b"DB_HOST=\xff\n").unwrap();
        t.sites.effects.calls.clear();
        let e = t.sites.remove("shop").unwrap_err().to_string();
        assert!(e.contains(".env"), "{e}");
        assert!(t.sites.cfg.site("shop").is_some());
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn switching_to_the_state_it_is_in_restarts_nothing() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_on("shop", true).unwrap();
        t.sites.set_env_switch("shop", true).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_env_switch("shop", true).unwrap();
        t.sites.set_env_switch("shop", false).unwrap();
        t.sites.effects.calls.clear();
        t.sites.set_env_switch("shop", false).unwrap();
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn a_declined_remove_keeps_the_switch_on() {
        let mut t = setup();
        laravel(&t.projects.join("shop"), Some(SAIL_ENV));
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.set_env_switch("shop", true).unwrap();
        t.sites.effects.hosts = Some(HostsSync::Declined);
        assert!(t.sites.remove("shop").is_err());
        let site = t.sites.cfg.site("shop").unwrap().clone();
        assert!(crate::envswitch::is_on(&t.sites.dirs, &site));
    }

    #[test]
    fn removing_ends_the_share() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        t.sites.effects.calls.clear();
        t.sites.remove("shop").unwrap();
        let c = &t.sites.effects.calls;
        let untunnel = c.iter().position(|x| x == "untunnel shop").unwrap();
        // The site's own off steps come after the share's test and reload.
        let test = c.iter().rposition(|x| x == "nginx -t").unwrap();
        assert!(untunnel < test, "{c:?}");
        assert!(files_in(&t.sites.dirs.nginx_sites()).is_empty());
        assert!(t.sites.shares.is_empty());
    }

    #[test]
    fn start_removes_stale_share_files() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        let dirs = t.sites.dirs.clone();
        let again = Sites::start(dirs, Fake::default()).unwrap();
        assert!(!again.share_file("shop").exists());
        assert!(again.vhost_file("shop").exists());
        assert!(again.shares.is_empty());
    }

    #[test]
    fn vite_is_proxied_only_from_this_sites_hot_file() {
        let mut t = setup();
        let shop = t.projects.join("shop");
        std::fs::create_dir_all(shop.join("public")).unwrap();
        std::fs::write(shop.join("public/hot"), "https://shop.bas:5174").unwrap();
        t.sites.add(&shop, None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        let conf = std::fs::read_to_string(t.sites.share_file("shop")).unwrap();
        assert!(conf.contains("proxy_pass https://127.0.0.1:5174;"));
        assert!(matches!(
            t.sites.shares.get("shop"),
            Some(ShareState::On { vite: true, .. })
        ));
        t.sites.stop_share("shop").unwrap();

        std::fs::write(shop.join("public/hot"), "https://blog.bas:5174").unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        let conf = std::fs::read_to_string(t.sites.share_file("shop")).unwrap();
        assert!(!conf.contains("proxy_pass"));
        assert!(matches!(
            t.sites.shares.get("shop"),
            Some(ShareState::On { vite: false, .. })
        ));
    }

    #[test]
    fn sharing_twice_is_refused() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.effects.calls.clear();
        assert!(t.sites.begin_share("shop").is_err());
        assert!(t.sites.effects.calls.is_empty());
        t.sites.finish_share("shop", a, LINK).unwrap();
        assert!(t.sites.begin_share("shop").is_err());
    }

    #[test]
    fn stop_share_removes_the_file_reloads_and_ends_the_tunnel() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.finish_share("shop", a, LINK).unwrap();
        t.sites.effects.calls.clear();
        t.sites.stop_share("shop").unwrap();
        assert_eq!(
            t.sites.effects.calls,
            ["nginx -t", "reload", "untunnel shop"]
        );
        assert!(share_files(&t).is_empty());
        assert!(t.sites.on.contains("shop"), "the site stays on");
    }

    #[test]
    fn sharing_an_unknown_site_is_refused() {
        let mut t = setup();
        assert!(t.sites.begin_share("gone").is_err());
        assert!(t.sites.effects.calls.is_empty());
    }

    #[test]
    fn a_newer_share_is_not_finished_or_abandoned_by_an_older_wait() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let old = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.stop_share("shop").unwrap();
        let new = t.sites.begin_share("shop").unwrap().attempt;
        assert_ne!(old, new);
        t.sites.effects.calls.clear();
        assert!(t.sites.finish_share("shop", old, LINK).is_err());
        t.sites.abandon_share("shop", old);
        assert!(
            t.sites.effects.calls.is_empty(),
            "the newer tunnel is left alone"
        );
        assert!(share_files(&t).is_empty());
        t.sites.finish_share("shop", new, LINK).unwrap();
        assert!(matches!(
            t.sites.shares.get("shop"),
            Some(ShareState::On { .. })
        ));
    }

    #[test]
    fn a_wait_for_a_share_that_was_stopped_ends_quietly() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.set_on("shop", false).unwrap();
        t.sites.effects.calls.clear();
        // cloudflared was stopped by the turn-off, so the wait failed.
        let r = t.sites.end_wait(
            "shop",
            a,
            Err("cloudflared stopped before Cloudflare gave a link".into()),
        );
        assert_eq!(r, Ok(()));
        assert!(t.sites.effects.calls.is_empty());
        // A link that comes for a stopped share is not used either.
        assert_eq!(t.sites.end_wait("shop", a, Ok(LINK.into())), Ok(()));
        assert!(share_files(&t).is_empty());
    }

    #[test]
    fn end_wait_finishes_or_abandons_the_current_attempt() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let a = t.sites.begin_share("shop").unwrap().attempt;
        let err = t
            .sites
            .end_wait("shop", a, Err("no link".into()))
            .unwrap_err();
        assert_eq!(err, SiteError::Other("no link".into()));
        assert!(t.sites.shares.is_empty());
        assert!(t.sites.effects.calls.contains(&"untunnel shop".to_string()));
        let a = t.sites.begin_share("shop").unwrap().attempt;
        t.sites.end_wait("shop", a, Ok(LINK.into())).unwrap();
        assert_eq!(share_files(&t), ["shop.share.conf"]);
    }

    #[test]
    fn turning_a_site_on_cuts_its_big_nginx_logs() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        let dir = t.sites.dirs.site_logs("shop");
        let line = "a line of the log\n";
        let big = line.repeat(crate::logs::LOG_MAX as usize / line.len() + 1);
        for f in ["nginx-access.log", "nginx-error.log"] {
            std::fs::write(dir.join(f), &big).unwrap();
        }
        t.sites.set_on("shop", true).unwrap();
        for f in ["nginx-access.log", "nginx-error.log"] {
            let len = std::fs::metadata(dir.join(f)).unwrap().len();
            assert!(len > 0 && len <= crate::logs::LOG_KEEP, "{f}: {len}");
        }
    }

    #[test]
    fn a_site_being_restored_stays_off_and_is_not_removed() {
        let mut t = setup();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.locked.insert("shop".into());
        let e = t.sites.set_on("shop", true).unwrap_err().to_string();
        assert!(e.contains("being restored"), "{e}");
        assert!(!t.sites.on.contains("shop"));
        assert!(t.sites.remove("shop").is_err());
        assert!(t.sites.set_env_switch("shop", true).is_err());
        assert!(t.sites.cfg.site("shop").is_some());
        t.sites.locked.clear();
        t.sites.set_on("shop", true).unwrap();
    }

    #[test]
    fn a_project_inside_another_sites_folder_is_found() {
        let mut t = setup();
        let inner = t.projects.join("shop").join("packages").join("blog");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir_all(t.projects.join("shop2")).unwrap();
        t.sites.add(&t.projects.join("shop"), None).unwrap();
        t.sites.add(&inner, None).unwrap();
        t.sites.add(&t.projects.join("shop2"), None).unwrap();
        assert_eq!(t.sites.sites_within("shop"), ["blog"]);
        assert!(t.sites.sites_within("blog").is_empty());
    }
}
