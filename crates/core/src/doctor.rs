//! Doctor (M7 design, feature 11): plain facts the app gathers in, checks
//! with ok / warning / problem and a fix out. Nothing here looks at the PC.

use crate::ports::{PortInfo, PortState};
use crate::setup::Part;
use serde::Serialize;
use std::collections::BTreeSet;

/// The ports Doctor checks, with what they are for.
pub const DOCTOR_PORTS: [(u16, &str); 8] = [
    (80, "Web server"),
    (443, "Web server"),
    (3306, "MariaDB"),
    (6379, "Redis"),
    (7700, "Meilisearch"),
    (1025, "Mailpit (mail in)"),
    (8025, "Mailpit (inbox)"),
    (9912, "Dump server"),
];

/// Below this, the data folder's drive gets a warning.
pub const MIN_FREE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// A certificate ending within this many days gets a warning.
pub const CERT_WARN_DAYS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Ok,
    Warn,
    Problem,
}

/// What a check's fix button does; the app runs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixId {
    RestartWebServer,
    WriteHosts,
    RenewCerts,
    /// Opens Setup (the window goes there; nothing runs here).
    SetUp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub title: &'static str,
    pub state: State,
    pub detail: String,
    pub fix: Option<FixId>,
}

/// One site's certificate: whole days until it ends, `None` when the file
/// is missing or can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertFact {
    pub site: String,
    pub days_left: Option<i64>,
}

/// What the app saw. `None` where it could not look.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    pub nginx_running: bool,
    /// `nginx -t`'s complaint, if it failed.
    pub nginx_test_error: Option<String>,
    /// `DOCTOR_PORTS`, classified.
    pub ports: Vec<PortInfo>,
    pub sites: Vec<String>,
    /// Names mapped to 127.0.0.1 in the hosts file; `None`: it can't be read.
    pub hosts_names: Option<BTreeSet<String>>,
    pub ca_trusted: bool,
    pub certs: Vec<CertFact>,
    /// Labels of the setup parts that are missing.
    pub missing_parts: Vec<String>,
    /// `(site, php)` of each site PHP serves.
    pub site_php: Vec<(String, String)>,
    pub installed_php: Vec<String>,
    pub path_switch_on: bool,
    /// locaDev's `bin` is the user PATH's first entry; `None`: unreadable.
    pub bin_first: Option<bool>,
    /// Tools on the system PATH that win over `bin`.
    pub shadowed: Vec<String>,
    pub disk_free: Option<u64>,
}

/// Every check, in the page's order.
pub fn run(f: &Facts) -> Vec<Check> {
    vec![
        web(f),
        ports(f),
        hosts(f),
        certs(f),
        tools(f),
        php(f),
        path(f),
        disk(f),
    ]
}

fn check(id: &'static str, title: &'static str, state: State, detail: String) -> Check {
    Check {
        id,
        title,
        state,
        detail,
        fix: None,
    }
}

fn with_fix(mut c: Check, fix: FixId) -> Check {
    c.fix = Some(fix);
    c
}

fn names(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn web(f: &Facts) -> Check {
    const T: &str = "Web server";
    if let Some(e) = &f.nginx_test_error {
        // A restart can't help while nginx refuses its settings.
        return check(
            "web",
            T,
            State::Problem,
            format!("nginx refuses its settings:\n{e}"),
        );
    }
    if !f.nginx_running {
        return with_fix(
            check(
                "web",
                T,
                State::Problem,
                "nginx is not running, so no site answers.".into(),
            ),
            FixId::RestartWebServer,
        );
    }
    check(
        "web",
        T,
        State::Ok,
        "nginx is running and its settings pass nginx -t.".into(),
    )
}

fn ports(f: &Facts) -> Check {
    const T: &str = "Ports";
    let taken: Vec<&PortInfo> = f
        .ports
        .iter()
        .filter(|p| p.state == PortState::Taken)
        .collect();
    if taken.is_empty() {
        return check(
            "ports",
            T,
            State::Ok,
            "Every port locaDev needs is free or locaDev's own.".into(),
        );
    }
    let list: Vec<String> = taken
        .iter()
        .map(|p| format!("{} ({})", p.port, p.what))
        .collect();
    let web = taken.iter().any(|p| p.port == 80 || p.port == 443);
    check(
        "ports",
        T,
        if web { State::Problem } else { State::Warn },
        format!(
            "Used by another program: {}. Close that program, or locaDev's {} can't start.",
            names(&list),
            if taken.len() == 1 {
                "service"
            } else {
                "services"
            }
        ),
    )
}

fn hosts(f: &Facts) -> Check {
    const T: &str = "Hosts file";
    let Some(mapped) = &f.hosts_names else {
        return check(
            "hosts",
            T,
            State::Warn,
            "The hosts file could not be read.".into(),
        );
    };
    let missing: Vec<String> = f
        .sites
        .iter()
        .map(|s| format!("{s}.bas"))
        .filter(|n| !mapped.contains(n))
        .collect();
    if missing.is_empty() {
        let detail = if f.sites.is_empty() {
            "No sites yet.".into()
        } else {
            "Every site's name points at this PC.".into()
        };
        return check("hosts", T, State::Ok, detail);
    }
    with_fix(
        check(
            "hosts",
            T,
            State::Problem,
            format!(
                "Not in the hosts file: {}. The browser can't find {}.",
                names(&missing),
                if missing.len() == 1 { "it" } else { "them" }
            ),
        ),
        FixId::WriteHosts,
    )
}

fn certs(f: &Facts) -> Check {
    const T: &str = "Certificates";
    if !f.ca_trusted {
        return with_fix(
            check(
                "certs",
                T,
                State::Problem,
                "Windows does not trust locaDev's certificate authority yet, so browsers warn on every site.".into(),
            ),
            FixId::SetUp,
        );
    }
    let missing: Vec<String> = f
        .certs
        .iter()
        .filter(|c| c.days_left.is_none_or(|d| d < 0))
        .map(|c| format!("{}.bas", c.site))
        .collect();
    let soon: Vec<String> = f
        .certs
        .iter()
        .filter(|c| {
            c.days_left
                .is_some_and(|d| (0..=CERT_WARN_DAYS).contains(&d))
        })
        .map(|c| format!("{}.bas", c.site))
        .collect();
    if !missing.is_empty() {
        return with_fix(
            check(
                "certs",
                T,
                State::Problem,
                format!("Missing or ended: {}.", names(&missing)),
            ),
            FixId::RenewCerts,
        );
    }
    if !soon.is_empty() {
        return with_fix(
            check(
                "certs",
                T,
                State::Warn,
                format!("Ends within {CERT_WARN_DAYS} days: {}.", names(&soon)),
            ),
            FixId::RenewCerts,
        );
    }
    check(
        "certs",
        T,
        State::Ok,
        "The certificate authority is trusted and every site's certificate is valid.".into(),
    )
}

fn tools(f: &Facts) -> Check {
    const T: &str = "Tools";
    if f.missing_parts.is_empty() {
        return check(
            "tools",
            T,
            State::Ok,
            "Every part of setup is there.".into(),
        );
    }
    with_fix(
        check(
            "tools",
            T,
            State::Problem,
            format!("Missing: {}.", names(&f.missing_parts)),
        ),
        FixId::SetUp,
    )
}

fn php(f: &Facts) -> Check {
    const T: &str = "PHP";
    let mut missing: Vec<String> = f
        .site_php
        .iter()
        .filter(|(_, v)| !f.installed_php.contains(v))
        .map(|(s, v)| format!("{s}.bas (PHP {v})"))
        .collect();
    missing.sort();
    if missing.is_empty() {
        return check(
            "php",
            T,
            State::Ok,
            "Every site's PHP version is installed.".into(),
        );
    }
    check(
        "php",
        T,
        State::Problem,
        format!(
            "Not installed for {}. Install it on the PHP page, or pick another version on the site's page.",
            names(&missing)
        ),
    )
}

fn path(f: &Facts) -> Check {
    const T: &str = "PATH switch";
    if !f.path_switch_on {
        return check(
            "path",
            T,
            State::Ok,
            "Off: terminals use the PHP, Composer and Node they find.".into(),
        );
    }
    match f.bin_first {
        None => check(
            "path",
            T,
            State::Warn,
            "The PATH could not be read.".into(),
        ),
        Some(false) => check(
            "path",
            T,
            State::Problem,
            "locaDev's bin folder is no longer first on your PATH. Turn the switch off and on again on the PHP page.".into(),
        ),
        Some(true) if !f.shadowed.is_empty() => check(
            "path",
            T,
            State::Warn,
            format!(
                "The system PATH has {}, which win over locaDev's. The PHP page can fix that.",
                names(&f.shadowed)
            ),
        ),
        Some(true) => check(
            "path",
            T,
            State::Ok,
            "locaDev's bin folder is first on your PATH.".into(),
        ),
    }
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

fn disk(f: &Facts) -> Check {
    const T: &str = "Disk space";
    match f.disk_free {
        None => check(
            "disk",
            T,
            State::Warn,
            "The free space of the data folder's drive could not be read.".into(),
        ),
        Some(b) if b < MIN_FREE_BYTES => check(
            "disk",
            T,
            State::Warn,
            format!(
                "Only {} free on the data folder's drive. Databases and downloads need room.",
                gb(b)
            ),
        ),
        Some(b) => check(
            "disk",
            T,
            State::Ok,
            format!("{} free on the data folder's drive.", gb(b)),
        ),
    }
}

/// Names mapped to `127.0.0.1` anywhere in a hosts file (comments skipped).
pub fn names_on_localhost(hosts: &str) -> BTreeSet<String> {
    hosts
        .lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            (words.next() == Some("127.0.0.1")).then_some(words)
        })
        .flatten()
        .map(|n| n.to_ascii_lowercase())
        .collect()
}

/// locaDev's `bin` is the first entry of the user PATH `user_path`.
pub fn bin_is_first(user_path: &str, bin: &str, var: &dyn Fn(&str) -> Option<String>) -> bool {
    use crate::pathswitch::{expand, same_dir, split};
    split(user_path)
        .first()
        .is_some_and(|e| same_dir(&expand(e, var), bin))
}

/// A setup part as the owner knows it.
pub fn part_label(p: &Part) -> String {
    match p {
        Part::Nginx => "nginx".into(),
        Part::Mkcert => "mkcert".into(),
        Part::Php(v) => format!("PHP {v}"),
        Part::NginxConfig => "nginx's settings".into(),
        Part::Ca => "the certificate authority".into(),
        Part::Composer => "Composer".into(),
        Part::Node => "Node".into(),
        Part::MariaDb => "MariaDB".into(),
        Part::Meilisearch => "Meilisearch".into(),
        Part::Mailpit => "Mailpit".into(),
        Part::Cloudflared => "cloudflared".into(),
        Part::WpCli => "WP-CLI".into(),
        Part::Redis => "Redis".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Facts {
        Facts {
            nginx_running: true,
            nginx_test_error: None,
            ports: DOCTOR_PORTS
                .iter()
                .map(|(p, w)| PortInfo {
                    port: *p,
                    what: w.to_string(),
                    state: PortState::Free,
                })
                .collect(),
            sites: vec!["shop".into(), "blog".into()],
            hosts_names: Some(names_on_localhost(
                "# locaDev start\r\n127.0.0.1 blog.bas\r\n127.0.0.1 shop.bas\r\n# locaDev end\r\n",
            )),
            ca_trusted: true,
            certs: vec![
                CertFact {
                    site: "shop".into(),
                    days_left: Some(800),
                },
                CertFact {
                    site: "blog".into(),
                    days_left: Some(31),
                },
            ],
            missing_parts: vec![],
            site_php: vec![("shop".into(), "8.4".into())],
            installed_php: vec!["8.4".into()],
            path_switch_on: false,
            bin_first: None,
            shadowed: vec![],
            disk_free: Some(50 * 1024 * 1024 * 1024),
        }
    }

    fn one(f: &Facts, id: &str) -> Check {
        run(f).into_iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn doctor_all_good_is_all_ok_in_order() {
        let checks = run(&good());
        let ids: Vec<_> = checks.iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            [
                "web", "ports", "hosts", "certs", "tools", "php", "path", "disk"
            ]
        );
        for c in &checks {
            assert_eq!(c.state, State::Ok, "{c:?}");
            assert_eq!(c.fix, None, "{c:?}");
        }
        assert_eq!(
            one(&good(), "disk").detail,
            "50.0 GB free on the data folder's drive."
        );
    }

    #[test]
    fn doctor_web_server() {
        let mut f = good();
        f.nginx_running = false;
        let c = one(&f, "web");
        assert_eq!(
            (c.state, c.fix),
            (State::Problem, Some(FixId::RestartWebServer))
        );
        f.nginx_test_error = Some("unknown directive \"x\"".into());
        let c = one(&f, "web");
        assert_eq!((c.state, c.fix), (State::Problem, None));
        assert!(c.detail.contains("unknown directive"));
    }

    #[test]
    fn doctor_ports_taken_by_others() {
        let mut f = good();
        f.ports[2].state = PortState::Taken; // 3306
        f.ports[3].state = PortState::Ours; // 6379
        let c = one(&f, "ports");
        assert_eq!(c.state, State::Warn);
        assert_eq!(
            c.detail,
            "Used by another program: 3306 (MariaDB). Close that program, or locaDev's service can't start."
        );
        f.ports[0].state = PortState::Taken; // 80
        let c = one(&f, "ports");
        assert_eq!(c.state, State::Problem);
        assert!(
            c.detail
                .starts_with("Used by another program: 80 (Web server) and 3306 (MariaDB).")
        );
    }

    #[test]
    fn doctor_ports_list_has_redis_and_dumps() {
        let ports: Vec<u16> = DOCTOR_PORTS.iter().map(|(p, _)| *p).collect();
        assert_eq!(ports, [80, 443, 3306, 6379, 7700, 1025, 8025, 9912]);
    }

    #[test]
    fn doctor_hosts() {
        let mut f = good();
        f.sites.push("api".into());
        let c = one(&f, "hosts");
        assert_eq!((c.state, c.fix), (State::Problem, Some(FixId::WriteHosts)));
        assert_eq!(
            c.detail,
            "Not in the hosts file: api.bas. The browser can't find it."
        );
        f.hosts_names = None;
        assert_eq!(one(&f, "hosts").state, State::Warn);
        f.sites.clear();
        f.hosts_names = Some(BTreeSet::new());
        assert_eq!(one(&f, "hosts").detail, "No sites yet.");
    }

    #[test]
    fn hosts_names_skip_comments_and_other_addresses() {
        let n = names_on_localhost(
            "127.0.0.1 localhost\n# 127.0.0.1 old.bas\n::1 six.bas\n10.0.0.1 lan.bas\n127.0.0.1\tA.bas b.bas # note\n",
        );
        let want: BTreeSet<String> = ["localhost", "a.bas", "b.bas"].map(String::from).into();
        assert_eq!(n, want);
    }

    #[test]
    fn doctor_certs() {
        let mut f = good();
        f.certs[1].days_left = Some(30);
        let c = one(&f, "certs");
        assert_eq!((c.state, c.fix), (State::Warn, Some(FixId::RenewCerts)));
        assert_eq!(c.detail, "Ends within 30 days: blog.bas.");
        f.certs[0].days_left = None;
        let c = one(&f, "certs");
        assert_eq!((c.state, c.fix), (State::Problem, Some(FixId::RenewCerts)));
        assert_eq!(c.detail, "Missing or ended: shop.bas.");
        f.certs[0].days_left = Some(-1);
        assert_eq!(one(&f, "certs").state, State::Problem);
        f.ca_trusted = false;
        let c = one(&f, "certs");
        assert_eq!((c.state, c.fix), (State::Problem, Some(FixId::SetUp)));
    }

    #[test]
    fn doctor_tools_and_php() {
        let mut f = good();
        f.missing_parts = vec!["Composer".into(), "Mailpit".into()];
        let c = one(&f, "tools");
        assert_eq!((c.state, c.fix), (State::Problem, Some(FixId::SetUp)));
        assert_eq!(c.detail, "Missing: Composer and Mailpit.");
        f.site_php.push(("blog".into(), "8.2".into()));
        let c = one(&f, "php");
        assert_eq!((c.state, c.fix), (State::Problem, None));
        assert!(
            c.detail
                .starts_with("Not installed for blog.bas (PHP 8.2)."),
            "{}",
            c.detail
        );
    }

    #[test]
    fn doctor_path_switch() {
        let mut f = good();
        f.path_switch_on = true;
        f.bin_first = Some(true);
        assert_eq!(one(&f, "path").state, State::Ok);
        f.shadowed = vec!["PHP".into()];
        assert_eq!(one(&f, "path").state, State::Warn);
        f.bin_first = Some(false);
        assert_eq!(one(&f, "path").state, State::Problem);
        f.bin_first = None;
        assert_eq!(one(&f, "path").state, State::Warn);
    }

    #[test]
    fn bin_first_on_the_user_path() {
        let var = |n: &str| (n == "LOCALAPPDATA").then(|| r"C:\Users\b\AppData\Local".to_string());
        let bin = r"C:\Users\b\AppData\Local\locaDev\bin";
        assert!(bin_is_first(r"%LOCALAPPDATA%\locaDev\bin;C:\x", bin, &var));
        assert!(bin_is_first(
            r"c:\users\b\appdata\local\locadev\bin\;C:\x",
            bin,
            &var
        ));
        assert!(!bin_is_first(
            r"C:\x;C:\Users\b\AppData\Local\locaDev\bin",
            bin,
            &var
        ));
        assert!(!bin_is_first("", bin, &var));
    }

    #[test]
    fn doctor_disk_space() {
        let mut f = good();
        f.disk_free = Some(MIN_FREE_BYTES - 1);
        let c = one(&f, "disk");
        assert_eq!(c.state, State::Warn);
        assert!(c.detail.starts_with("Only 2.0 GB free"), "{}", c.detail);
        f.disk_free = None;
        assert_eq!(one(&f, "disk").state, State::Warn);
    }

    #[test]
    fn doctor_serializes_for_the_window() {
        let c = with_fix(
            check("web", "Web server", State::Warn, "x".into()),
            FixId::RestartWebServer,
        );
        assert_eq!(
            serde_json::to_value(c).unwrap(),
            serde_json::json!({ "id": "web", "title": "Web server", "state": "warn", "detail": "x", "fix": "restart-web-server" })
        );
        assert_eq!(part_label(&Part::Php("8.4".into())), "PHP 8.4");
        assert_eq!(part_label(&Part::Redis), "Redis");
        assert_eq!(part_label(&Part::WpCli), "WP-CLI");
    }
}
