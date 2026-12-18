//! The Dashboard's numbers: one sampler thread reads the process list every
//! few seconds and keeps 15 minutes of history; the `dashboard` command only
//! reads what was stored, so the page never waits for the sites lock.

use crate::SharedSites;
use locadev_core::services::Service;
use locadev_core::usage::{GroupKey, History, ProcSample, SAMPLE_SECS, Sample, Usage, measure};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::Manager;

/// What the sampler needs from the sites, copied out under a short lock.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Roots {
    pub pids: Vec<(String, u32)>,
    pub on_sites: Vec<String>,
    pub used_by: BTreeMap<Service, Vec<String>>,
}

#[derive(Default)]
pub struct UsageState(pub Mutex<History>);

/// Programs the app opened for the owner (PhpStorm, terminals): theirs, so
/// they and what runs under them don't count as locaDev's.
static OPENED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Remembers a program the app opened for the owner.
pub fn opened_for_owner(pid: u32) {
    OPENED.lock().unwrap_or_else(|p| p.into_inner()).push(pid);
}

/// Drops the pids that are no longer running, then returns the rest.
fn still_open(opened: &mut Vec<u32>, procs: &[ProcSample]) -> Vec<u32> {
    opened.retain(|pid| procs.iter().any(|p| p.pid == *pid));
    opened.clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowKind {
    App,
    Server,
    Service,
    Site,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UsageRow {
    pub key: String,
    pub label: String,
    pub kind: RowKind,
    pub cpu: f32,
    pub mem: u64,
    pub used_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DashboardView {
    pub ts: Vec<u64>,
    pub cpu: Vec<f32>,
    pub mem_mb: Vec<f32>,
    pub total: Usage,
    pub rows: Vec<UsageRow>,
}

/// The sites' side of a sample. Never waits: with the lock busy (a UAC
/// prompt, a slow turn-on) it returns `last` again.
pub fn roots_now(sites: &SharedSites, last: &Roots) -> Roots {
    let guard = match sites.try_lock() {
        Ok(g) => g,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return last.clone(),
    };
    let mut used_by: BTreeMap<Service, Vec<String>> = BTreeMap::new();
    for site in &guard.on {
        for s in guard.needs.get(site).into_iter().flatten() {
            // Mailpit always runs and is nobody's need.
            if *s != Service::Mailpit {
                used_by.entry(*s).or_default().push(site.clone());
            }
        }
    }
    Roots {
        pids: guard.effects.running_pids(),
        on_sites: guard.on.iter().cloned().collect(),
        used_by,
    }
}

fn row(key: String, label: String, kind: RowKind, u: Usage, used_by: Vec<String>) -> UsageRow {
    UsageRow {
        key,
        label,
        kind,
        cpu: u.cpu,
        mem: u.mem,
        used_by,
    }
}

/// Rows in a fixed order: locaDev, web server, PHP pools, services, sites.
pub fn view_of(h: &History) -> DashboardView {
    let totals = h.totals();
    let mut view = DashboardView {
        ts: totals.iter().map(|(t, _)| *t).collect(),
        cpu: totals.iter().map(|(_, u)| u.cpu).collect(),
        mem_mb: totals
            .iter()
            .map(|(_, u)| u.mem as f32 / (1024.0 * 1024.0))
            .collect(),
        total: totals.last().map(|(_, u)| *u).unwrap_or_default(),
        rows: vec![],
    };
    let Some(latest) = h.latest() else {
        return view;
    };
    let mut sites: BTreeMap<&str, Usage> = latest
        .on_sites
        .iter()
        .map(|n| (n.as_str(), Usage::default()))
        .collect();
    // `GroupKey`'s order is the row order; sites are merged below.
    for (k, u) in &latest.groups {
        match k {
            GroupKey::App => view.rows.push(row(
                "app".into(),
                "locaDev".into(),
                RowKind::App,
                *u,
                vec![],
            )),
            GroupKey::Web => view.rows.push(row(
                "web".into(),
                "Web server".into(),
                RowKind::Server,
                *u,
                vec![],
            )),
            GroupKey::Php(v) => view.rows.push(row(
                format!("php-{v}"),
                format!("PHP {v}"),
                RowKind::Server,
                *u,
                vec![],
            )),
            GroupKey::Service(s) => view.rows.push(row(
                locadev_core::services::proc_name(*s).into(),
                s.label().into(),
                RowKind::Service,
                *u,
                latest.used_by.get(s).cloned().unwrap_or_default(),
            )),
            GroupKey::Site(n) => {
                sites.insert(n.as_str(), *u);
            }
        }
    }
    for (n, u) in sites {
        view.rows.push(row(
            format!("site:{n}"),
            format!("{n}.bas"),
            RowKind::Site,
            u,
            vec![],
        ));
    }
    view
}

#[tauri::command]
pub fn dashboard(state: tauri::State<'_, UsageState>) -> DashboardView {
    view_of(&state.0.lock().unwrap_or_else(|p| p.into_inner()))
}

/// What each tick reads: CPU and memory of every process, not of its threads.
fn refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .without_tasks()
}

fn read_procs(sys: &System) -> Vec<ProcSample> {
    sys.processes()
        .iter()
        .map(|(pid, p)| ProcSample {
            pid: pid.as_u32(),
            parent: p.parent().map(|q| q.as_u32()),
            start: p.start_time(),
            cpu: p.cpu_usage(),
            mem: p.memory(),
        })
        .collect()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// One thread, one sample every `SAMPLE_SECS`. A tick that fails is skipped.
pub fn start_sampler(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut sys = match System::new() {
            Ok(s) => s,
            Err(e) => {
                crate::warn(
                    &app,
                    format!("The Dashboard can't read process numbers on this PC ({e})."),
                );
                return;
            }
        };
        let kind = refresh_kind();
        let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
        let own = std::process::id();
        let mut roots = Roots::default();
        // CPU needs two readings: the first tick only primes it.
        let mut primed = false;
        loop {
            std::thread::sleep(Duration::from_secs(SAMPLE_SECS));
            let (Some(sites), Some(usage)) = (
                app.try_state::<crate::AppState>().map(|s| s.sites.clone()),
                app.try_state::<UsageState>(),
            ) else {
                continue;
            };
            roots = roots_now(&sites, &roots);
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            if !std::mem::replace(&mut primed, true) {
                continue;
            }
            let procs = read_procs(&sys);
            let opened = still_open(
                &mut OPENED.lock().unwrap_or_else(|p| p.into_inner()),
                &procs,
            );
            let groups = measure(&procs, &roots.pids, own, &opened, cpus);
            usage
                .0
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(Sample {
                    ts: now_secs(),
                    groups,
                    on_sites: roots.on_sites.clone(),
                    used_by: roots.used_by.clone(),
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_programs_are_forgotten_once_they_close() {
        let procs = |pids: &[u32]| -> Vec<ProcSample> {
            pids.iter()
                .map(|&pid| ProcSample {
                    pid,
                    parent: None,
                    start: 0,
                    cpu: 0.0,
                    mem: 0,
                })
                .collect()
        };
        let mut opened = vec![60, 70];
        assert_eq!(still_open(&mut opened, &procs(&[1, 60, 70])), vec![60, 70]);
        // PhpStorm closed; its pid may be reused by one of locaDev's own later.
        assert_eq!(still_open(&mut opened, &procs(&[1, 70])), vec![70]);
        assert_eq!(opened, vec![70]);
    }
    use locadev_core::paths::DataDirs;
    use locadev_core::sites::Sites;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn sample(groups: &[(GroupKey, f32, u64)], on: &[&str]) -> Sample {
        Sample {
            ts: 100,
            groups: groups
                .iter()
                .map(|(k, c, m)| (k.clone(), Usage { cpu: *c, mem: *m }))
                .collect(),
            on_sites: on.iter().map(|s| s.to_string()).collect(),
            used_by: BTreeMap::new(),
        }
    }

    fn history(s: Sample) -> History {
        let mut h = History::default();
        h.push(s);
        h
    }

    #[test]
    fn reading_the_process_list_finds_this_process() {
        let mut sys = System::new().unwrap();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
        let me = std::process::id();
        let procs = read_procs(&sys);
        let mine = procs.iter().find(|p| p.pid == me).unwrap();
        assert!(mine.mem > 0 && mine.start > 0 && mine.parent.is_some());
    }

    #[test]
    fn threads_are_not_counted_as_processes() {
        // On Linux the process list can hold every thread too, each with the
        // whole process's memory: a 185 MB app then read as 14 GB.
        // (Kernel threads are listed as processes of their own; they use no RAM.)
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let t = std::thread::spawn(move || rx.recv());
        let mut sys = System::new().unwrap();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
        let threads = sys
            .processes()
            .values()
            .filter(|p| p.thread_kind() == Some(sysinfo::ThreadKind::Userland))
            .count();
        tx.send(()).unwrap();
        let _ = t.join();
        assert_eq!(threads, 0);
    }

    #[test]
    fn sampling_with_a_busy_lock_keeps_the_last_roots() {
        let dir = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(dir.path().to_path_buf());
        let fx = crate::effects::RealEffects::new(dirs.clone());
        let sites: SharedSites = Arc::new(Mutex::new(Sites::start(dirs, fx).unwrap()));
        let last = Roots {
            pids: vec![("nginx".into(), 7)],
            on_sites: vec!["shop".into()],
            used_by: BTreeMap::new(),
        };
        let _held = sites.lock().unwrap();
        let t = Instant::now();
        assert_eq!(roots_now(&sites, &last), last);
        assert!(t.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn the_view_lists_on_sites_even_without_processes() {
        let v = view_of(&history(sample(&[(GroupKey::App, 1.0, 10)], &["blog"])));
        let row = v.rows.iter().find(|r| r.key == "site:blog").unwrap();
        assert_eq!((row.cpu, row.mem, row.kind), (0.0, 0, RowKind::Site));
        assert_eq!(row.label, "blog.bas");
    }

    #[test]
    fn rows_come_in_a_fixed_order() {
        let v = view_of(&history(sample(
            &[
                (GroupKey::Site("shop".into()), 1.0, 1),
                (GroupKey::Service(Service::Mailpit), 1.0, 1),
                (GroupKey::Php("8.4".into()), 1.0, 1),
                (GroupKey::Web, 1.0, 1),
                (GroupKey::App, 1.0, 1),
                (GroupKey::Service(Service::MariaDb), 1.0, 1),
                (GroupKey::Php("8.3".into()), 1.0, 1),
            ],
            &["shop", "blog"],
        )));
        let keys: Vec<&str> = v.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "app",
                "web",
                "php-8.3",
                "php-8.4",
                "mariadb",
                "mailpit",
                "site:blog",
                "site:shop"
            ]
        );
        let labels: Vec<&str> = v.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels[..4], ["locaDev", "Web server", "PHP 8.3", "PHP 8.4"]);
    }

    #[test]
    fn services_say_who_uses_them() {
        let mut s = sample(&[(GroupKey::Service(Service::MariaDb), 2.0, 5)], &["shop"]);
        s.used_by.insert(Service::MariaDb, vec!["shop".into()]);
        let v = view_of(&history(s));
        let row = v.rows.iter().find(|r| r.key == "mariadb").unwrap();
        assert_eq!(row.used_by, ["shop"]);
        assert_eq!(row.kind, RowKind::Service);
        assert_eq!(row.label, "MariaDB");
    }
}
