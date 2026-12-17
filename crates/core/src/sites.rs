//! Adding, removing and switching sites. What touches the OS (the elevated
//! hosts helper, mkcert, nginx, the PHP pools) goes through `Effects`, so the
//! order of steps and every rollback is tested here on any OS.

use crate::config::{Config, Site};
use crate::names::{NameError, site_name_from_folder, unique_name};
use crate::nginx::{self, SiteCtx};
use crate::paths::DataDirs;
use crate::php;
use crate::plan;
use std::collections::BTreeSet;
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

pub struct Sites<E: Effects> {
    pub dirs: DataDirs,
    pub cfg: Config,
    pub on: BTreeSet<String>,
    pub effects: E,
}

impl<E: Effects> Sites<E> {
    /// Loads the config and writes every site's vhost as **off** (every site
    /// starts off, design §5.2).
    pub fn start(dirs: DataDirs, effects: E) -> Result<Self, String> {
        let cfg = Config::load(&dirs.config_file()).map_err(|e| e.to_string())?;
        let sites = Sites {
            dirs,
            cfg,
            on: BTreeSet::new(),
            effects,
        };
        std::fs::create_dir_all(sites.dirs.nginx_sites()).map_err(io("create the nginx folder"))?;
        for site in &sites.cfg.sites {
            sites.write_off(site)?;
        }
        Ok(sites)
    }

    fn save(&self) -> Result<(), String> {
        self.cfg
            .save(&self.dirs.config_file())
            .map_err(|e| format!("could not save the settings: {e}"))
    }

    fn write_off(&self, site: &Site) -> Result<(), String> {
        std::fs::create_dir_all(self.dirs.nginx_sites()).map_err(io("create the nginx folder"))?;
        std::fs::write(
            self.off_page_file(&site.name),
            nginx::render_off_page(&site.name, &site.token),
        )
        .map_err(io("write the off page"))?;
        std::fs::write(
            self.vhost_file(&site.name),
            nginx::render_site_off(&self.ctx(site)),
        )
        .map_err(io("write the nginx site file"))
    }

    fn delete_files(&self, name: &str) {
        let (cert, key) = self.cert_files(name);
        for f in [self.vhost_file(name), self.off_page_file(name), cert, key] {
            let _ = std::fs::remove_file(f);
        }
    }

    pub fn vhost_file(&self, name: &str) -> PathBuf {
        self.dirs.nginx_sites().join(format!("{name}.conf"))
    }

    pub fn off_page_file(&self, name: &str) -> PathBuf {
        self.dirs.nginx_sites().join(format!("{name}.off.html"))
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
            root: nginx::web_root(&site.path),
            cert,
            key,
            php_ports: php::pool_ports(&site.php, php::WORKERS),
            control_port: self.cfg.settings.control_port,
            token: site.token.clone(),
            off_page: self.off_page_file(&site.name),
        }
    }

    /// Adds `folder` as an off site. `wanted` is the name the owner typed after
    /// a clash. Any failure, a declined UAC prompt included, leaves nothing behind.
    pub fn add(&mut self, folder: &Path, wanted: Option<&str>) -> Result<Site, SiteError> {
        let site = self.prepare(folder, wanted, &[])?;
        self.commit(std::slice::from_ref(&site))
            .map_err(SiteError::Other)?;
        Ok(site)
    }

    /// Adds several folders (dropped together) with one hosts change, so one
    /// Windows prompt. Results are in the folders' order. A folder whose name
    /// is taken or unusable is skipped with its error; the rest go ahead.
    pub fn add_many(&mut self, folders: &[PathBuf]) -> Vec<Result<String, SiteError>> {
        let mut ready: Vec<Site> = Vec::new();
        let mut results: Vec<Result<String, SiteError>> = Vec::new();
        for folder in folders {
            let taken: Vec<String> = ready.iter().map(|s| s.name.clone()).collect();
            match self.prepare(folder, None, &taken) {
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
        let site = Site::new(
            name.clone(),
            folder.to_path_buf(),
            self.cfg.settings.default_php.clone(),
        );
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
        let file = self.vhost_file(name);
        let previous = std::fs::read_to_string(&file).ok();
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

        let mut after_on = self.on.clone();
        if on {
            after_on.insert(name.to_string());
        } else {
            after_on.remove(name);
        }
        let before = plan::desired(&self.cfg, &self.on);
        let after = plan::desired(&self.cfg, &after_on);
        let (start, stop) = plan::pool_changes(&before, &after);
        for (i, v) in start.iter().enumerate() {
            if let Err(e) = self.effects.start_pool(v) {
                for started in &start[..i] {
                    let _ = self.effects.stop_pool(started);
                }
                restore(self);
                return Err(SiteError::Other(format!("PHP {v} did not start: {e}")));
            }
        }
        if let Err(e) = self.effects.nginx_reload() {
            for v in &start {
                let _ = self.effects.stop_pool(v);
            }
            restore(self);
            return Err(SiteError::Other(format!("nginx did not reload: {e}")));
        }
        self.on = after_on;
        for v in &stop {
            let _ = self.effects.stop_pool(v);
        }
        Ok(())
    }
}

fn io(what: &'static str) -> impl Fn(std::io::Error) -> String {
    move |e| format!("could not {what}: {e}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        hosts: Option<HostsSync>,
        nginx_test_fails: bool,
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
            ["nginx -t", "reload"],
            "blog still uses 8.4"
        );
        t.sites.effects.calls.clear();
        t.sites.set_on("blog", false).unwrap();
        assert_eq!(t.sites.effects.calls, ["nginx -t", "reload", "stop 8.4"]);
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
}
