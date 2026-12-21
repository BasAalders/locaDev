//! The PATH switch and Restore (design §6.7, §6.14): locaDev's `bin\` first
//! on the user PATH, the system PATH through the elevated helper, and both
//! put back exactly from the snapshot.

use crate::AppState;
use crate::commands::read_sites;
use crate::path_helper;
use crate::sys::{elevate, env_path};
use locadev_core::config::PathSwitch;
use locadev_core::paths::DataDirs;
use locadev_core::pathswitch::{
    Found, RegValue, Snapshot, Tool, load_snapshot, lost_on_restore, save_snapshot, scan, split,
    user_path_on,
};
use locadev_core::shims;
use locadev_core::sites::HostsSync;
use locadev_core::update::Cmd;
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// The registry, behind a trait so the switch's steps are tested with a fake.
pub trait PathStore {
    fn read_user(&self) -> std::io::Result<RegValue>;
    fn write_user(&self, v: &RegValue) -> std::io::Result<()>;
    fn read_system(&self) -> std::io::Result<RegValue>;
    fn broadcast(&self);
}

pub struct Registry;

impl PathStore for Registry {
    fn read_user(&self) -> std::io::Result<RegValue> {
        env_path::read_user()
    }
    fn write_user(&self, v: &RegValue) -> std::io::Result<()> {
        env_path::write_user(v)
    }
    fn read_system(&self) -> std::io::Result<RegValue> {
        env_path::read_system()
    }
    fn broadcast(&self) {
        env_path::broadcast()
    }
}

fn bin_text(dirs: &DataDirs) -> String {
    dirs.bin().to_string_lossy().into_owned()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Puts `bin\` first on the user PATH after saving both PATHs. Already on:
/// nothing happens and the first snapshot stays. Returns what to save in
/// the settings.
pub fn switch_on(
    store: &dyn PathStore,
    dirs: &DataDirs,
    current: Option<&PathSwitch>,
    taken: u64,
) -> Result<PathSwitch, String> {
    if let Some(on) = current {
        return Ok(on.clone());
    }
    if !shims::ready(dirs) {
        return Err("Build the PATH tools first.".into());
    }
    let reg = |e: std::io::Error| format!("could not read the PATH from the registry: {e}");
    let user = store.read_user().map_err(reg)?;
    let system = store.read_system().map_err(reg)?;
    let written = user_path_on(user.value.as_deref(), &bin_text(dirs));
    let snapshot = Snapshot {
        taken,
        user: user.clone(),
        system,
        user_written: written.clone(),
    };
    let name = save_snapshot(dirs, &snapshot)
        .map_err(|e| format!("could not save the PATH before changing it: {e:#}"))?;
    store
        .write_user(&RegValue {
            value: Some(written),
            // A new value, or one that was REG_EXPAND_SZ, stays expandable.
            expand: user.value.is_none() || user.expand,
        })
        .map_err(|e| format!("could not change your PATH: {e}"))?;
    store.broadcast();
    Ok(PathSwitch {
        snapshot: name,
        system_changed: false,
    })
}

/// Puts the user PATH back exactly as the snapshot has it. A missing
/// snapshot changes nothing.
pub fn restore_user(store: &dyn PathStore, dirs: &DataDirs, on: &PathSwitch) -> Result<(), String> {
    let snap = load_snapshot(dirs, &on.snapshot).map_err(|e| format!("{e:#}"))?;
    store
        .write_user(&snap.user)
        .map_err(|e| format!("could not put your PATH back: {e}"))?;
    store.broadcast();
    Ok(())
}

#[derive(Serialize)]
pub struct FoundView {
    pub found: Found,
    pub version: Option<String>,
}

#[derive(Serialize)]
pub struct PathStatus {
    pub on: bool,
    pub system_changed: bool,
    pub shims_ready: bool,
    pub can_build_shims: bool,
    pub found: Vec<FoundView>,
    /// Tools on the system PATH, which wins over `bin\` on the user PATH.
    pub shadowed: Vec<String>,
    pub system_conflicts: Vec<Found>,
    pub lost_on_restore: Vec<String>,
    pub error: Option<String>,
}

pub(crate) fn tool_label(t: Tool) -> &'static str {
    match t {
        Tool::Php => "PHP",
        Tool::Composer => "Composer",
        Tool::Node => "Node",
    }
}

/// The first line a tool prints about its version, within 5 seconds.
fn version_of(f: &Found) -> Option<String> {
    let (exe, args): (&str, &[&str]) = if f.tools.contains(&Tool::Php) {
        ("php.exe", &["-n", "-v"])
    } else if f.tools.contains(&Tool::Node) {
        ("node.exe", &["-v"])
    } else {
        return None;
    };
    let c = Cmd {
        program: f.dir.join(exe).to_string_lossy().into_owned(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: std::env::temp_dir(),
        env: vec![],
    };
    let out = crate::update::capture_within(&c, Duration::from_secs(5)).ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
}

fn status(dirs: &DataDirs, on: Option<&PathSwitch>) -> PathStatus {
    let mut st = PathStatus {
        on: on.is_some(),
        system_changed: on.is_some_and(|o| o.system_changed),
        shims_ready: shims::ready(dirs),
        can_build_shims: dirs.source().join("Cargo.toml").is_file(),
        found: Vec::new(),
        shadowed: Vec::new(),
        system_conflicts: Vec::new(),
        lost_on_restore: Vec::new(),
        error: None,
    };
    let (user, system) = match (env_path::read_user(), env_path::read_system()) {
        (Ok(u), Ok(s)) => (u, s),
        (Err(e), _) | (_, Err(e)) => {
            st.error = Some(format!("could not read the PATH from the registry: {e}"));
            return st;
        }
    };
    let var = |n: &str| std::env::var(n).ok();
    let found = scan(
        &split(user.value.as_deref().unwrap_or("")),
        &split(system.value.as_deref().unwrap_or("")),
        &var,
        &dirs.root,
    );
    for f in found.iter().filter(|f| f.system) {
        for t in &f.tools {
            let label = tool_label(*t).to_string();
            if !st.shadowed.contains(&label) {
                st.shadowed.push(label);
            }
        }
    }
    st.system_conflicts = found.iter().filter(|f| f.system).cloned().collect();
    if let Some(o) = on
        && let Ok(snap) = load_snapshot(dirs, &o.snapshot)
    {
        st.lost_on_restore =
            lost_on_restore(&snap, user.value.as_deref().unwrap_or(""), &bin_text(dirs));
    }
    st.found = found
        .into_iter()
        .map(|f| FoundView {
            version: version_of(&f),
            found: f,
        })
        .collect();
    st
}

fn dirs_and_switch(app: &AppHandle) -> (DataDirs, Option<PathSwitch>) {
    let state = app.state::<AppState>();
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    (sites.dirs.clone(), sites.cfg.settings.path_switch.clone())
}

fn save_switch(app: &AppHandle, value: Option<PathSwitch>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    sites.cfg.settings.path_switch = value;
    sites
        .cfg
        .save(&sites.dirs.config_file())
        .map_err(|e| format!("could not save the settings: {e}"))
}

#[tauri::command]
pub async fn path_status(app: AppHandle) -> PathStatus {
    let (dirs, on) = read_sites(app, |_, s| {
        (s.dirs.clone(), s.cfg.settings.path_switch.clone())
    })
    .await;
    tauri::async_runtime::spawn_blocking(move || status(&dirs, on.as_ref()))
        .await
        .unwrap_or_else(|e| PathStatus {
            on: false,
            system_changed: false,
            shims_ready: false,
            can_build_shims: false,
            found: Vec::new(),
            shadowed: Vec::new(),
            system_conflicts: Vec::new(),
            lost_on_restore: Vec::new(),
            error: Some(e.to_string()),
        })
}

#[tauri::command]
pub async fn path_switch_on(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dirs, on) = dirs_and_switch(&app);
        if on.is_some() {
            return Ok(());
        }
        let new = switch_on(&Registry, &dirs, None, now_secs())?;
        save_switch(&app, Some(new))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn path_fix_system(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, on) = dirs_and_switch(&app);
        let Some(mut on) = on else {
            return Err(
                "Put locaDev's tools first on your PATH before fixing the system PATH.".into(),
            );
        };
        match elevate::run_helper(path_helper::SYSTEM_ON, path_helper::explain) {
            HostsSync::Done => {
                on.system_changed = true;
                save_switch(&app, Some(on))
            }
            HostsSync::Declined => Err(
                "Windows asked for permission and it was not given; the system PATH is unchanged."
                    .into(),
            ),
            HostsSync::Failed(e) => Err(format!("The system PATH was not changed: {e}")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn path_restore(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dirs, on) = dirs_and_switch(&app);
        let Some(mut on) = on else {
            return Ok(());
        };
        // The user PATH first; a snapshot that is gone stops everything.
        // (After a declined system restore the snapshot is already used.)
        if !on.snapshot.is_empty() {
            restore_user(&Registry, &dirs, &on)?;
        }
        if on.system_changed {
            if !on.snapshot.is_empty() {
                on.snapshot = String::new();
                save_switch(&app, Some(on.clone()))?;
            }
            match elevate::run_helper(path_helper::SYSTEM_RESTORE, path_helper::explain) {
                HostsSync::Done => {}
                HostsSync::Declined => {
                    return Err("Your PATH is back, but the system PATH is still changed: Windows asked for permission and it was not given. Press Restore again to put it back.".into());
                }
                HostsSync::Failed(e) => {
                    return Err(format!(
                        "Your PATH is back, but the system PATH is still changed: {e}"
                    ));
                }
            }
        }
        save_switch(&app, None)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        user: RefCell<Option<RegValue>>,
        writes: RefCell<Vec<RegValue>>,
        broadcasts: RefCell<u32>,
    }

    impl PathStore for Fake {
        fn read_user(&self) -> std::io::Result<RegValue> {
            Ok(self.user.borrow().clone().unwrap_or(RegValue {
                value: None,
                expand: true,
            }))
        }
        fn write_user(&self, v: &RegValue) -> std::io::Result<()> {
            self.writes.borrow_mut().push(v.clone());
            *self.user.borrow_mut() = Some(v.clone());
            Ok(())
        }
        fn read_system(&self) -> std::io::Result<RegValue> {
            Ok(RegValue {
                value: Some(r"C:\Windows\system32".into()),
                expand: true,
            })
        }
        fn broadcast(&self) {
            *self.broadcasts.borrow_mut() += 1;
        }
    }

    fn ready_dirs(tmp: &std::path::Path) -> DataDirs {
        let d = DataDirs::new(tmp.join("locaDev"));
        std::fs::create_dir_all(d.bin()).unwrap();
        for n in ["php.exe", "node.exe", "shims.json"] {
            std::fs::write(d.bin().join(n), "").unwrap();
        }
        d
    }

    #[test]
    fn restore_without_snapshot_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let d = ready_dirs(tmp.path());
        let fake = Fake::default();
        let on = PathSwitch {
            snapshot: "100.json".into(),
            system_changed: false,
        };
        let e = restore_user(&fake, &d, &on).unwrap_err();
        assert!(e.contains("is gone; nothing was changed"), "{e}");
        assert!(fake.writes.borrow().is_empty());
        assert_eq!(*fake.broadcasts.borrow(), 0);
    }

    #[test]
    fn switch_on_twice_keeps_first_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let d = ready_dirs(tmp.path());
        let fake = Fake::default();
        *fake.user.borrow_mut() = Some(RegValue {
            value: Some(r"C:\php".into()),
            expand: false,
        });
        let first = switch_on(&fake, &d, None, 100).unwrap();
        assert_eq!(first.snapshot, "100.json");
        let written = fake.writes.borrow()[0].clone();
        assert_eq!(
            written.value.unwrap(),
            format!(r"{};C:\php", d.bin().display())
        );
        assert!(!written.expand, "REG_SZ stays REG_SZ");
        let again = switch_on(&fake, &d, Some(&first), 200).unwrap();
        assert_eq!(again, first);
        assert_eq!(fake.writes.borrow().len(), 1);
        assert_eq!(std::fs::read_dir(d.path_backups()).unwrap().count(), 1);
        // Restore puts the user PATH back exactly.
        restore_user(&fake, &d, &first).unwrap();
        assert_eq!(
            fake.user.borrow().clone().unwrap(),
            RegValue {
                value: Some(r"C:\php".into()),
                expand: false
            }
        );
    }

    #[test]
    fn switch_on_from_a_missing_user_path_and_restore_deletes_it_again() {
        let tmp = tempfile::tempdir().unwrap();
        let d = ready_dirs(tmp.path());
        let fake = Fake::default();
        let on = switch_on(&fake, &d, None, 7).unwrap();
        let w = fake.writes.borrow()[0].clone();
        assert_eq!(w.value.unwrap(), d.bin().display().to_string());
        assert!(w.expand);
        restore_user(&fake, &d, &on).unwrap();
        assert_eq!(fake.user.borrow().clone().unwrap().value, None);
    }

    #[test]
    fn switch_on_needs_the_shims() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().join("locaDev"));
        let fake = Fake::default();
        assert!(
            switch_on(&fake, &d, None, 1)
                .unwrap_err()
                .contains("Build the PATH tools")
        );
        assert!(fake.writes.borrow().is_empty());
    }
}
