//! CPU and RAM per group of processes (design §5.4, §6.13). Pure: the app
//! reads the process list, this decides who each process belongs to.

use crate::services::{Service, proc_name};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Samples kept: 15 minutes at one every `SAMPLE_SECS`.
pub const HISTORY_LEN: usize = 180;
pub const SAMPLE_SECS: u64 = 5;
/// Longest parent chain followed.
const MAX_STEPS: usize = 64;

/// One process as the OS reports it. `start` is seconds since the epoch,
/// `cpu` a percent of one core, `mem` bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcSample {
    pub pid: u32,
    pub parent: Option<u32>,
    pub start: u64,
    pub cpu: f32,
    pub mem: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum GroupKey {
    App,
    Web,
    Php(String),
    Service(Service),
    Site(String),
}

/// `cpu` is a percent of the whole PC, `mem` bytes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Usage {
    pub cpu: f32,
    pub mem: u64,
}

/// The group a supervisor process name belongs to.
pub fn group_of(name: &str) -> Option<GroupKey> {
    if name == "nginx" {
        return Some(GroupKey::Web);
    }
    if let Some(rest) = name.strip_prefix("php-") {
        // "php-8.4-0": the version is everything before the worker number.
        let version = rest.rsplit_once('-')?.0;
        return (!version.is_empty()).then(|| GroupKey::Php(version.to_string()));
    }
    if let Some(site) = name.strip_prefix("share:") {
        return (!site.is_empty()).then(|| GroupKey::Site(site.to_string()));
    }
    if let Some(rest) = name.strip_prefix("site:") {
        let site = rest.split_once(':')?.0;
        return (!site.is_empty()).then(|| GroupKey::Site(site.to_string()));
    }
    Service::ALL
        .into_iter()
        .find(|s| proc_name(*s) == name)
        .map(GroupKey::Service)
}

/// Sums CPU (as a share of the whole PC) and RAM per group. A process counts
/// once, in the group of its nearest ancestor that is `own_pid` or one of the
/// supervisor's running `roots`; a process under neither is not ours. Nor is a
/// process at or under one of `opened`: programs the app opened for the owner
/// (PhpStorm, a terminal), which are theirs, not locaDev's.
pub fn measure(
    procs: &[ProcSample],
    roots: &[(String, u32)],
    own_pid: u32,
    opened: &[u32],
    cpus: usize,
) -> BTreeMap<GroupKey, Usage> {
    let cpus = cpus.max(1) as f32;
    let by_pid: HashMap<u32, &ProcSample> = procs.iter().map(|p| (p.pid, p)).collect();
    let root_group: HashMap<u32, GroupKey> = roots
        .iter()
        .filter_map(|(name, pid)| group_of(name).map(|g| (*pid, g)))
        .collect();
    let mut out: BTreeMap<GroupKey, Usage> = BTreeMap::new();
    for p in procs {
        let mut cur = p;
        let mut found = None;
        for _ in 0..MAX_STEPS {
            if opened.contains(&cur.pid) {
                break;
            }
            if cur.pid == own_pid {
                found = Some(GroupKey::App);
                break;
            }
            if let Some(g) = root_group.get(&cur.pid) {
                found = Some(g.clone());
                break;
            }
            // A parent that started after its child is a reused pid.
            match cur.parent.and_then(|pp| by_pid.get(&pp)) {
                Some(parent) if parent.start <= cur.start => cur = parent,
                _ => break,
            }
        }
        if let Some(g) = found {
            let u = out.entry(g).or_default();
            u.cpu += p.cpu / cpus;
            u.mem += p.mem;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub ts: u64,
    pub groups: BTreeMap<GroupKey, Usage>,
    pub on_sites: Vec<String>,
    pub used_by: BTreeMap<Service, Vec<String>>,
}

#[derive(Debug, Default)]
pub struct History {
    samples: Vec<Sample>,
}

impl History {
    pub fn push(&mut self, s: Sample) {
        self.samples.push(s);
        if self.samples.len() > HISTORY_LEN {
            self.samples.remove(0);
        }
    }

    pub fn latest(&self) -> Option<&Sample> {
        self.samples.last()
    }

    /// The sum of all groups per sample, oldest first.
    pub fn totals(&self) -> Vec<(u64, Usage)> {
        self.samples
            .iter()
            .map(|s| {
                let mut t = Usage::default();
                for u in s.groups.values() {
                    t.cpu += u.cpu;
                    t.mem += u.mem;
                }
                (s.ts, t)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: Option<u32>, start: u64, cpu: f32, mem: u64) -> ProcSample {
        ProcSample {
            pid,
            parent,
            start,
            cpu,
            mem,
        }
    }

    fn roots() -> Vec<(String, u32)> {
        vec![("site:shop:vite".into(), 10), ("nginx".into(), 20)]
    }

    #[test]
    fn group_of_names_every_kind() {
        assert_eq!(group_of("nginx"), Some(GroupKey::Web));
        assert_eq!(group_of("php-8.4-0"), Some(GroupKey::Php("8.4".into())));
        assert_eq!(group_of("php-8.3-3"), Some(GroupKey::Php("8.3".into())));
        assert_eq!(
            group_of("mariadb"),
            Some(GroupKey::Service(Service::MariaDb))
        );
        assert_eq!(
            group_of("meilisearch"),
            Some(GroupKey::Service(Service::Meilisearch))
        );
        assert_eq!(group_of("redis"), Some(GroupKey::Service(Service::Redis)));
        assert_eq!(
            group_of("mailpit"),
            Some(GroupKey::Service(Service::Mailpit))
        );
        assert_eq!(
            group_of("site:shop:vite"),
            Some(GroupKey::Site("shop".into()))
        );
        assert_eq!(group_of("share:shop"), Some(GroupKey::Site("shop".into())));
        for none in ["site:shop", "php-", "share:", "tunnel", ""] {
            assert_eq!(group_of(none), None, "{none}");
        }
        // The names the supervisor uses stay in step with `services`.
        assert_eq!(proc_name(Service::MariaDb), "mariadb");
    }

    #[test]
    fn children_count_in_their_nearest_tracked_ancestor() {
        let procs = [
            p(1, None, 0, 1.0, 100),
            p(10, Some(1), 5, 2.0, 200),
            p(11, Some(10), 6, 3.0, 300),
            p(12, Some(11), 7, 4.0, 400),
            p(20, Some(1), 5, 1.0, 50),
            p(21, Some(20), 6, 1.0, 60),
            p(30, Some(1), 5, 1.0, 70),
        ];
        let m = measure(&procs, &roots(), 1, &[], 1);
        assert_eq!(m[&GroupKey::Site("shop".into())].mem, 200 + 300 + 400);
        assert_eq!(m[&GroupKey::Site("shop".into())].cpu, 9.0);
        assert_eq!(m[&GroupKey::Web].mem, 110);
        assert_eq!(m[&GroupKey::App].mem, 100 + 70);
    }

    #[test]
    fn cpu_is_a_share_of_the_whole_pc() {
        let procs = [p(1, None, 0, 0.0, 1), p(20, Some(1), 1, 200.0, 1)];
        let m = measure(&procs, &roots(), 1, &[], 8);
        assert_eq!(m[&GroupKey::Web].cpu, 25.0);
        // No CPUs reported counts as one.
        let m = measure(&procs, &roots(), 1, &[], 0);
        assert_eq!(m[&GroupKey::Web].cpu, 200.0);
    }

    #[test]
    fn a_reused_pid_is_not_a_child() {
        // Pid 40 names the root 10 as its parent but started before it.
        let procs = [
            p(1, None, 0, 0.0, 1),
            p(10, Some(1), 50, 1.0, 10),
            p(40, Some(10), 5, 9.0, 999),
        ];
        let m = measure(&procs, &roots(), 1, &[], 1);
        assert_eq!(m[&GroupKey::Site("shop".into())].mem, 10);
        assert!(!m.values().any(|u| u.mem == 999));
    }

    #[test]
    fn a_process_outside_the_app_is_not_counted() {
        let procs = [
            p(1, None, 0, 0.0, 1),
            p(999, None, 0, 50.0, 5000),
            p(1000, Some(999), 1, 50.0, 5000),
        ];
        let m = measure(&procs, &roots(), 1, &[], 1);
        assert!(!m.values().any(|u| u.mem >= 5000));
    }

    #[test]
    fn programs_opened_for_the_owner_and_their_children_are_not_locadev() {
        // PhpStorm (60) and a terminal (70) are started by the app; a composer
        // run (71) in that terminal is the owner's too.
        let procs = [
            p(1, None, 0, 1.0, 100),
            p(60, Some(1), 5, 30.0, 3000),
            p(70, Some(1), 5, 1.0, 10),
            p(71, Some(70), 6, 50.0, 400),
            p(80, Some(1), 5, 1.0, 20),
        ];
        let m = measure(&procs, &roots(), 1, &[60, 70], 1);
        assert_eq!(m[&GroupKey::App].mem, 100 + 20);
        assert_eq!(m[&GroupKey::App].cpu, 2.0);
    }

    #[test]
    fn a_parent_loop_ends() {
        let procs = [
            p(1, None, 0, 0.0, 1),
            p(50, Some(51), 1, 5.0, 777),
            p(51, Some(50), 1, 5.0, 777),
        ];
        let m = measure(&procs, &roots(), 1, &[], 1);
        assert!(!m.values().any(|u| u.mem == 777));
    }

    fn sample(ts: u64, mem: u64) -> Sample {
        let mut groups = BTreeMap::new();
        groups.insert(GroupKey::App, Usage { cpu: 1.0, mem });
        groups.insert(GroupKey::Web, Usage { cpu: 2.0, mem });
        Sample {
            ts,
            groups,
            on_sites: vec![],
            used_by: BTreeMap::new(),
        }
    }

    #[test]
    fn history_keeps_fifteen_minutes() {
        let mut h = History::default();
        for i in 0..=HISTORY_LEN as u64 {
            h.push(sample(i, i));
        }
        let t = h.totals();
        assert_eq!(t.len(), HISTORY_LEN);
        assert_eq!(t[0].0, 1, "the oldest sample is dropped");
        assert_eq!(t[0].1, Usage { cpu: 3.0, mem: 2 });
        assert_eq!(h.latest().unwrap().ts, HISTORY_LEN as u64);
    }
}
