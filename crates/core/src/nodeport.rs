//! A Node site's dev server port (M6 design, "Node sites").

use crate::config::Config;

pub const NODE_PORTS: std::ops::RangeInclusive<u16> = 3100..=3199;

/// The port site `name` runs on: its stored one while that is free and no
/// other site stores it, else the first such port in `NODE_PORTS`.
pub fn pick_port(cfg: &Config, name: &str, free: impl Fn(u16) -> bool) -> Option<u16> {
    let others: Vec<u16> = cfg
        .sites
        .iter()
        .filter(|s| s.name != name)
        .filter_map(|s| s.port)
        .collect();
    let usable = |p: u16| !others.contains(&p) && free(p);
    let own = cfg.site(name).and_then(|s| s.port);
    own.filter(|p| usable(*p))
        .or_else(|| NODE_PORTS.clone().find(|p| usable(*p)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    fn cfg(ports: &[(&str, Option<u16>)]) -> Config {
        let mut c = Config::default();
        for (n, p) in ports {
            let mut s = Site::new(n.to_string(), format!("C:/p/{n}").into(), "8.4".into());
            s.port = *p;
            c.sites.push(s);
        }
        c
    }

    #[test]
    fn node_port_keeps_its_own_when_free() {
        let c = cfg(&[("a", Some(3105))]);
        assert_eq!(pick_port(&c, "a", |_| true), Some(3105));
    }

    #[test]
    fn node_port_moves_when_taken_and_skips_other_sites() {
        let c = cfg(&[("a", Some(3100)), ("b", None)]);
        assert_eq!(pick_port(&c, "b", |p| p != 3101), Some(3102));
        // Its own stored port taken by another program: the next free one.
        let c = cfg(&[("a", Some(3100)), ("b", Some(3101))]);
        assert_eq!(pick_port(&c, "b", |p| p != 3101), Some(3102));
    }

    #[test]
    fn node_port_none_when_all_taken() {
        let c = cfg(&[("a", None)]);
        assert_eq!(pick_port(&c, "a", |_| false), None);
    }
}
