//! What should be running, worked out from the config and which sites are on.

use crate::config::{Config, SiteKind};
use crate::services::Service;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Desired {
    /// PHP versions whose pool must run.
    pub pools: BTreeSet<String>,
    /// Names of sites that are on (and exist).
    pub on: BTreeSet<String>,
    /// Services an on site needs (never Mailpit: that one always runs).
    pub services: BTreeSet<Service>,
}

/// `needs`: what each on site uses, from its `.env` when it was turned on.
pub fn desired(
    cfg: &Config,
    on: &BTreeSet<String>,
    needs: &BTreeMap<String, BTreeSet<Service>>,
) -> Desired {
    let mut d = Desired::default();
    for site in cfg.sites.iter().filter(|s| on.contains(&s.name)) {
        d.on.insert(site.name.clone());
        // A Node site is served by its own dev server, a Proxy by whatever
        // runs on its port: not PHP.
        if !matches!(site.kind(), SiteKind::Node | SiteKind::Proxy) {
            d.pools.insert(site.php.clone());
        }
        if let Some(n) = needs.get(&site.name) {
            d.services.extend(n.iter().copied());
        }
    }
    d
}

/// Services to start and to stop, in `Service` order (MariaDB first).
pub fn service_changes(before: &Desired, after: &Desired) -> (Vec<Service>, Vec<Service>) {
    let start = after
        .services
        .difference(&before.services)
        .copied()
        .collect();
    let stop = before
        .services
        .difference(&after.services)
        .copied()
        .collect();
    (start, stop)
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
    use std::collections::BTreeMap;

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
        let d = desired(&cfg(), &set(&["old"]), &BTreeMap::new());
        assert_eq!(d.pools, set(&["8.3"]));
        assert_eq!(d.on, set(&["old"]));
        assert_eq!(
            desired(&cfg(), &set(&[]), &BTreeMap::new()),
            Desired::default()
        );
    }

    #[test]
    fn desired_services_only_for_on_sites() {
        use crate::services::Service;
        let needs = BTreeMap::from([
            ("shop".to_string(), BTreeSet::from([Service::MariaDb])),
            ("old".to_string(), BTreeSet::from([Service::Meilisearch])),
        ]);
        let d = desired(&cfg(), &set(&["shop", "blog"]), &needs);
        assert_eq!(d.services, BTreeSet::from([Service::MariaDb]));
        let all = desired(&cfg(), &set(&["shop", "old"]), &needs);
        assert_eq!(
            service_changes(&d, &all),
            (vec![Service::Meilisearch], vec![])
        );
        assert_eq!(
            service_changes(&all, &Desired::default()),
            (vec![], vec![Service::MariaDb, Service::Meilisearch])
        );
    }

    #[test]
    fn unknown_on_site_is_ignored() {
        let d = desired(&cfg(), &set(&["gone"]), &BTreeMap::new());
        assert_eq!(d, Desired::default());
    }

    #[test]
    fn two_sites_same_php_one_pool() {
        let d = desired(&cfg(), &set(&["shop", "blog"]), &BTreeMap::new());
        assert_eq!(d.pools, set(&["8.4"]));
    }

    #[test]
    fn node_sites_need_no_php_pool() {
        use crate::config::SiteKind;
        let mut c = cfg();
        c.sites[0].kind = Some(SiteKind::Node);
        c.sites[2].kind = Some(SiteKind::Php);
        let d = desired(&c, &set(&["shop"]), &BTreeMap::new());
        assert!(d.pools.is_empty());
        assert_eq!(d.on, set(&["shop"]));
        let d = desired(&c, &set(&["old"]), &BTreeMap::new());
        assert_eq!(d.pools, set(&["8.3"]));
    }

    #[test]
    fn proxy_sites_need_no_php_pool() {
        use crate::config::SiteKind;
        let mut c = cfg();
        c.sites[0].kind = Some(SiteKind::Proxy);
        let d = desired(&c, &set(&["shop"]), &BTreeMap::new());
        assert!(d.pools.is_empty());
    }

    #[test]
    fn pool_changes_start_and_stop() {
        let before = desired(&cfg(), &set(&["shop"]), &BTreeMap::new());
        let after = desired(&cfg(), &set(&["old"]), &BTreeMap::new());
        assert_eq!(
            pool_changes(&before, &after),
            (vec!["8.3".to_string()], vec!["8.4".to_string()])
        );
    }

    #[test]
    fn pool_stays_while_another_site_uses_it() {
        let before = desired(&cfg(), &set(&["shop", "blog"]), &BTreeMap::new());
        let after = desired(&cfg(), &set(&["blog"]), &BTreeMap::new());
        assert_eq!(pool_changes(&before, &after), (vec![], vec![]));
    }
}
