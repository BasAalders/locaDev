//! Which local ports are already taken.

/// The ports in `ports` that cannot be bound on `127.0.0.1` right now.
pub fn check_ports(ports: &[u16]) -> Vec<u16> {
    ports
        .iter()
        .copied()
        .filter(|p| std::net::TcpListener::bind(("127.0.0.1", *p)).is_err())
        .collect()
}

/// Whether a port is free, taken by locaDev's own running service, or by
/// another program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PortState {
    Ours,
    Free,
    Taken,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PortInfo {
    pub port: u16,
    pub what: String,
    pub state: PortState,
}

/// Every port locaDev uses, with what it is for (Settings, design §6.14).
/// Share's ports (47900–47999) are not listed: the page names the range.
pub fn port_list(
    installed_php: &[String],
    control_port: u16,
    sites: &[crate::config::Site],
) -> Vec<(u16, String)> {
    let mut list: Vec<(u16, String)> = [
        (80, "Web server"),
        (443, "Web server"),
        (3306, "MariaDB"),
        (7700, "Meilisearch"),
        (1025, "Mailpit (mail in)"),
        (8025, "Mailpit (inbox)"),
        (6379, "Redis"),
        (9912, "Dump server"),
    ]
    .into_iter()
    .map(|(p, w)| (p, w.to_string()))
    .collect();
    list.push((control_port, "locaDev (Turn on button)".into()));
    for v in installed_php {
        for p in crate::php::pool_ports(v, crate::php::WORKERS) {
            list.push((p, format!("PHP {v} workers")));
        }
    }
    for s in sites {
        if let (crate::config::SiteKind::Node, Some(p)) = (s.kind(), s.port) {
            list.push((p, format!("{}.bas (Node)", s.name)));
        }
    }
    list
}

/// Ports added by services built beside this part (M7: Redis, the dump
/// server). Listed once even when `port_list` names them too.
pub const LATER_PORTS: [(u16, &str); 2] = [(6379, "Redis"), (9912, "Dump server")];

/// Every port locaDev may listen on: `port_list` plus `LATER_PORTS`.
/// A Proxy site may not point at one of these.
pub fn own_ports(
    installed_php: &[String],
    control_port: u16,
    sites: &[crate::config::Site],
) -> Vec<(u16, String)> {
    let mut list = port_list(installed_php, control_port, sites);
    list.extend(LATER_PORTS.iter().map(|(p, w)| (*p, w.to_string())));
    dedup_ports(list)
}

/// The first entry for each port, in order.
pub fn dedup_ports(list: Vec<(u16, String)>) -> Vec<(u16, String)> {
    let mut seen = std::collections::BTreeSet::new();
    list.into_iter().filter(|(p, _)| seen.insert(*p)).collect()
}

/// The supervisor's process name that owns `port`, from `port_list`'s
/// label (`None` for the control port, served inside the app).
fn owner(port: u16, what: &str) -> Option<String> {
    let name = match what {
        "Web server" => "nginx",
        "MariaDB" => "mariadb",
        "Meilisearch" => "meilisearch",
        "Redis" => "redis",
        "Dump server" => "dumps",
        "Mailpit (mail in)" | "Mailpit (inbox)" => "mailpit",
        _ if what.ends_with(".bas (Node)") => {
            let site = what.strip_suffix(".bas (Node)")?;
            return Some(crate::devscript::dev_proc_name(site, "dev"));
        }
        _ => {
            let v = what.strip_prefix("PHP ")?.strip_suffix(" workers")?;
            let i = crate::php::pool_ports(v, crate::php::WORKERS)
                .iter()
                .position(|p| *p == port)?;
            return Some(format!("php-{v}-{i}"));
        }
    };
    Some(name.to_string())
}

/// Ours when the owning process is running (`running` holds supervisor
/// names) or, for the control port, when the app's own server is up;
/// otherwise Taken when the port is in `taken`, else Free.
pub fn classify(
    list: Vec<(u16, String)>,
    running: &[String],
    control_port: u16,
    control_up: bool,
    taken: &[u16],
) -> Vec<PortInfo> {
    list.into_iter()
        .map(|(port, what)| {
            let ours = if port == control_port {
                control_up
            } else {
                owner(port, &what).is_some_and(|n| running.contains(&n))
            };
            let state = if ours {
                PortState::Ours
            } else if taken.contains(&port) {
                PortState::Taken
            } else {
                PortState::Free
            };
            PortInfo { port, what, state }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_has_web_services_control_and_pools() {
        let list = port_list(&["8.4".to_string()], 47801, &[]);
        let what = |p: u16| list.iter().find(|(q, _)| *q == p).map(|(_, w)| w.as_str());
        assert_eq!(what(80), Some("Web server"));
        assert_eq!(what(443), Some("Web server"));
        assert_eq!(what(3306), Some("MariaDB"));
        assert_eq!(what(7700), Some("Meilisearch"));
        assert_eq!(what(1025), Some("Mailpit (mail in)"));
        assert_eq!(what(8025), Some("Mailpit (inbox)"));
        assert_eq!(what(6379), Some("Redis"));
        assert_eq!(what(9912), Some("Dump server"));
        assert_eq!(what(47801), Some("locaDev (Turn on button)"));
        for p in 9840..=9843 {
            assert_eq!(what(p), Some("PHP 8.4 workers"));
        }
        assert_eq!(list.len(), 13);
    }

    #[test]
    fn list_has_node_sites() {
        use crate::config::{Site, SiteKind};
        let mut node = Site::new("shop".into(), "C:/p/shop".into(), "8.4".into());
        node.kind = Some(SiteKind::Node);
        node.port = Some(3101);
        let mut unported = node.clone();
        unported.name = "new".into();
        unported.port = None;
        let mut php = Site::new("blog".into(), "C:/p/blog".into(), "8.4".into());
        php.kind = Some(SiteKind::Php);
        php.port = Some(3150);
        let list = port_list(&[], 47801, &[node, unported, php]);
        let node_rows: Vec<_> = list
            .iter()
            .filter(|(p, _)| (3100..=3199).contains(p))
            .collect();
        assert_eq!(node_rows, [&(3101, "shop.bas (Node)".to_string())]);
        let infos = classify(list, &["site:shop:dev".to_string()], 47801, true, &[3101]);
        let i = infos.iter().find(|i| i.port == 3101).unwrap();
        assert_eq!(i.state, PortState::Ours);
    }

    #[test]
    fn own_ports_add_redis_and_dumps_once() {
        let own = own_ports(&["8.4".to_string()], 47801, &[]);
        let what = |p: u16| own.iter().filter(|(q, _)| *q == p).count();
        assert_eq!(what(6379), 1);
        assert_eq!(what(9912), 1);
        assert_eq!(what(3306), 1);
        assert_eq!(what(9840), 1);
        assert_eq!(what(47801), 1);
        let mut with_redis = port_list(&[], 47801, &[]);
        with_redis.push((6379, "Redis".into()));
        assert_eq!(
            dedup_ports(with_redis)
                .iter()
                .filter(|(p, _)| *p == 6379)
                .count(),
            1
        );
    }

    #[test]
    fn redis_and_dumps_are_ours_while_their_process_runs() {
        let list = LATER_PORTS
            .iter()
            .map(|(p, w)| (*p, w.to_string()))
            .collect();
        let infos = classify(
            list,
            &["redis".to_string(), "dumps".to_string()],
            47801,
            true,
            &[6379, 9912],
        );
        assert!(
            infos.iter().all(|i| i.state == PortState::Ours),
            "{infos:?}"
        );
    }

    #[test]
    fn classify_names_ours_free_and_taken() {
        let list = port_list(&["8.4".to_string()], 47801, &[]);
        let running = vec![
            "nginx".to_string(),
            "php-8.4-1".to_string(),
            "redis".to_string(),
            "dumps".to_string(),
        ];
        let infos = classify(list, &running, 47801, true, &[80, 443, 3306, 9841, 47801]);
        let state = |p: u16| infos.iter().find(|i| i.port == p).unwrap().state;
        assert_eq!(state(80), PortState::Ours);
        assert_eq!(state(443), PortState::Ours);
        assert_eq!(state(3306), PortState::Taken);
        assert_eq!(state(8025), PortState::Free);
        assert_eq!(state(9841), PortState::Ours);
        assert_eq!(state(9840), PortState::Free);
        assert_eq!(state(6379), PortState::Ours);
        assert_eq!(state(9912), PortState::Ours);
        assert_eq!(state(47801), PortState::Ours);
        let infos = classify(port_list(&[], 47801, &[]), &[], 47801, false, &[47801]);
        assert_eq!(
            infos.iter().find(|i| i.port == 47801).unwrap().state,
            PortState::Taken
        );
    }

    #[test]
    fn check_ports_reports_busy() {
        let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let busy_port = busy.local_addr().unwrap().port();
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let free_port = free.local_addr().unwrap().port();
        drop(free);
        assert_eq!(check_ports(&[busy_port, free_port]), vec![busy_port]);
    }
}
