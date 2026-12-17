//! What should be running, worked out from the config and which sites are on.

use crate::config::Config;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desired {
    /// PHP versions whose pool must run.
    pub pools: BTreeSet<String>,
    /// Names of sites that are on (and exist).
    pub on: BTreeSet<String>,
}

pub fn desired(cfg: &Config, on: &BTreeSet<String>) -> Desired {
    let mut d = Desired::default();
    for site in cfg.sites.iter().filter(|s| on.contains(&s.name)) {
        d.on.insert(site.name.clone());
        d.pools.insert(site.php.clone());
    }
    d
}

/// Pools to start and to stop to get from `before` to `after`.
pub fn pool_changes(before: &Desired, after: &Desired) -> (Vec<String>, Vec<String>) {
    let start = after.pools.difference(&before.pools).cloned().collect();
    let stop = before.pools.difference(&after.pools).cloned().collect();
    (start, stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    fn cfg() -> Config {
        let mut c = Config::default();
        for (n, php) in [("shop", "8.4"), ("blog", "8.4"), ("old", "8.3")] {
            c.sites
                .push(Site::new(n.into(), format!("C:/p/{n}").into(), php.into()));
        }
        c
    }

    fn set(n: &[&str]) -> BTreeSet<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn desired_pools_only_for_on_sites() {
        let d = desired(&cfg(), &set(&["old"]));
        assert_eq!(d.pools, set(&["8.3"]));
        assert_eq!(d.on, set(&["old"]));
        assert_eq!(desired(&cfg(), &set(&[])), Desired::default());
    }

    #[test]
    fn unknown_on_site_is_ignored() {
        let d = desired(&cfg(), &set(&["gone"]));
        assert_eq!(d, Desired::default());
    }

    #[test]
    fn two_sites_same_php_one_pool() {
        let d = desired(&cfg(), &set(&["shop", "blog"]));
        assert_eq!(d.pools, set(&["8.4"]));
    }

    #[test]
    fn pool_changes_start_and_stop() {
        let before = desired(&cfg(), &set(&["shop"]));
        let after = desired(&cfg(), &set(&["old"]));
        assert_eq!(
            pool_changes(&before, &after),
            (vec!["8.3".to_string()], vec!["8.4".to_string()])
        );
    }

    #[test]
    fn pool_stays_while_another_site_uses_it() {
        let before = desired(&cfg(), &set(&["shop", "blog"]));
        let after = desired(&cfg(), &set(&["blog"]));
        assert_eq!(pool_changes(&before, &after), (vec![], vec![]));
    }
}
