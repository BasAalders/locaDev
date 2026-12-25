//! The Commands tab (M7 §7): one command per site at a time, its output in
//! the site's `command.log` (the window reads it like the other tabs), and
//! Stop kills its whole process tree.

use crate::AppState;
use crate::commands::{read_sites, with_sites};
use locadev_core::sitecmd::{Script, SiteCommand, command_spec, scripts};
use locadev_core::spawn::{RunError, run_to_end};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct CommandView {
    /// `npm run build`, `php artisan migrate`.
    pub label: String,
    pub running: bool,
    /// How it ended: true, false, or null while running or when stopped.
    pub ok: Option<bool>,
    pub stopped: bool,
}

struct Entry {
    view: CommandView,
    cancel: Arc<AtomicBool>,
}

/// The last command per site.
#[derive(Default)]
pub struct Commands(Mutex<BTreeMap<String, Entry>>);

impl Commands {
    /// Marks a command as running; refuses a second one for the same site.
    pub fn begin(&self, site: &str, label: &str) -> Result<Arc<AtomicBool>, String> {
        let mut all = self.0.lock().unwrap();
        if let Some(e) = all.get(site).filter(|e| e.view.running) {
            return Err(format!("{} is still running. Stop it first.", e.view.label));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        all.insert(
            site.to_string(),
            Entry {
                view: CommandView {
                    label: label.to_string(),
                    running: true,
                    ok: None,
                    stopped: false,
                },
                cancel: cancel.clone(),
            },
        );
        Ok(cancel)
    }

    /// Asks the site's running command to stop; false when none runs.
    pub fn stop(&self, site: &str) -> bool {
        match self.0.lock().unwrap().get(site).filter(|e| e.view.running) {
            Some(e) => {
                e.cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// A site that was turned off (or removed) stops its command too.
    pub fn after_switch<E>(&self, site: &str, on: bool, r: &Result<(), E>) {
        if !on && r.is_ok() {
            self.stop(site);
        }
    }

    pub fn finish(&self, site: &str, r: Result<(), RunError>) {
        if let Some(e) = self.0.lock().unwrap().get_mut(site) {
            e.view.running = false;
            e.view.stopped = matches!(r, Err(RunError::Cancelled));
            e.view.ok = match r {
                Ok(()) => Some(true),
                Err(RunError::Failed(_)) => Some(false),
                Err(RunError::Cancelled) => None,
            };
        }
    }

    pub fn view(&self, site: &str) -> Option<CommandView> {
        self.0.lock().unwrap().get(site).map(|e| e.view.clone())
    }
}

#[derive(Serialize, Clone)]
struct Done {
    name: String,
    label: String,
    ok: bool,
    stopped: bool,
}

/// The scripts the Commands tab offers for a site.
#[tauri::command]
pub async fn site_scripts(app: AppHandle, name: String) -> Result<Vec<Script>, String> {
    let path = read_sites(app, move |_, sites| {
        sites
            .cfg
            .site(&name)
            .map(|s| s.path.clone())
            .ok_or_else(|| "there is no such site".to_string())
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || scripts(&path))
        .await
        .map_err(|e| e.to_string())
}

/// Runs one command for a site on its own thread; its output goes to the
/// `command` tab. Ends with a `site-command-done` event.
#[tauri::command]
pub async fn run_site_command(
    app: AppHandle,
    name: String,
    command: SiteCommand,
) -> Result<(), String> {
    let app2 = app.clone();
    let site = name.clone();
    let (spec, cancel, label) = read_sites(app, move |state, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        sites.check_unlocked(&name)?;
        let base_path = std::env::var_os("PATH").unwrap_or_default();
        let spec = command_spec(&sites.dirs, site, &command, &base_path)?;
        let label = command.label();
        let cancel = state.commands.begin(&site.name, &label)?;
        Ok::<_, String>((spec, cancel, label))
    })
    .await?;
    if let Some(dir) = spec.log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Each run starts a fresh tab with the command on top.
    let _ = std::fs::write(&spec.log, format!("> {label}\n"));
    std::thread::spawn(move || {
        let r = run_to_end(&spec, &cancel);
        let ok = r.is_ok();
        let stopped = matches!(r, Err(RunError::Cancelled));
        app2.state::<AppState>().commands.finish(&site, r);
        let _ = app2.emit(
            "site-command-done",
            Done {
                name: site,
                label,
                ok,
                stopped,
            },
        );
    });
    Ok(())
}

#[tauri::command]
pub async fn stop_site_command(app: AppHandle, name: String) -> Result<(), String> {
    read_sites(app, move |state, _| {
        if state.commands.stop(&name) {
            Ok(())
        } else {
            Err("No command is running.".to_string())
        }
    })
    .await
}

/// "Run the scheduler"; an on site restarts.
#[tauri::command]
pub async fn set_site_scheduler(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    with_sites(app, move |s| {
        s.set_scheduler(&name, on).map_err(|e| e.to_string())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_command_for_the_same_site_is_refused() {
        let c = Commands::default();
        c.begin("shop", "npm run build").unwrap();
        assert_eq!(
            c.begin("shop", "php artisan migrate").unwrap_err(),
            "npm run build is still running. Stop it first."
        );
        c.begin("blog", "php artisan migrate").unwrap();
        c.finish("shop", Ok(()));
        c.begin("shop", "php artisan migrate").unwrap();
    }

    #[test]
    fn stop_cancels_the_running_command_and_finish_records_how_it_went() {
        let c = Commands::default();
        let cancel = c.begin("shop", "npm run build").unwrap();
        assert!(!c.stop("blog"));
        assert!(c.stop("shop"));
        assert!(cancel.load(Ordering::SeqCst));
        c.finish("shop", Err(RunError::Cancelled));
        let v = c.view("shop").unwrap();
        assert!(!v.running && v.stopped && v.ok.is_none());
        assert!(!c.stop("shop"));
        c.begin("shop", "npm run build").unwrap();
        c.finish("shop", Err(RunError::Failed("exit code: 1".into())));
        assert_eq!(c.view("shop").unwrap().ok, Some(false));
    }

    #[test]
    fn turning_a_site_off_stops_its_command() {
        let c = Commands::default();
        let shop = c.begin("shop", "npm run build").unwrap();
        let blog = c.begin("blog", "npm run build").unwrap();
        c.after_switch("shop", true, &Ok::<_, String>(()));
        c.after_switch("shop", false, &Err("nginx refused".to_string()));
        assert!(!shop.load(Ordering::SeqCst), "still on");
        c.after_switch("shop", false, &Ok::<_, String>(()));
        assert!(shop.load(Ordering::SeqCst));
        assert!(!blog.load(Ordering::SeqCst), "another site's");
    }
}
