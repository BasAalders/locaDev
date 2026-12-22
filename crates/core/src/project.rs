//! What locaDev reads from a project folder (never writes): its `.env`,
//! its dev script, and whether `vendor`/`node_modules` are there.

use crate::config::{Site, SiteKind};
use crate::devscript::{DevPlan, DevProc, Framework, Program, dev_plan, framework, node_dev_proc};
use crate::env::read_env;
use crate::services::{Needs, Service, needs};
use crate::wpconfig::WpDb;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteInfo {
    pub env_found: bool,
    pub needs: Needs,
    pub dev: DevPlan,
    pub missing_vendor: bool,
    pub missing_node_modules: bool,
    /// Node sites only.
    pub framework: Option<Framework>,
}

/// Guesses a folder's kind (M6 design, first match wins). A folder that is
/// not there is PHP.
pub fn detect_kind(path: &Path) -> SiteKind {
    if path.join("artisan").is_file() {
        return SiteKind::Laravel;
    }
    if path.join("wp-config.php").is_file() || path.join("wp-load.php").is_file() {
        return SiteKind::WordPress;
    }
    let npm_dev = std::fs::read_to_string(path.join("package.json"))
        .ok()
        .and_then(|p| serde_json::from_str::<serde_json::Value>(&p).ok())
        .is_some_and(|v| v["scripts"]["dev"].is_string());
    if npm_dev && !path.join("composer.json").is_file() && !path.join("index.php").is_file() {
        return SiteKind::Node;
    }
    SiteKind::Php
}

/// What a site runs when turned on, by its kind (M6 design, "Site types").
pub fn inspect(site: &Site) -> SiteInfo {
    let path = site.path.as_path();
    let env = read_env(path);
    let env_found = env.is_some();
    let env_needs = env.as_ref().map(needs);
    let composer = std::fs::read_to_string(path.join("composer.json")).ok();
    let package = std::fs::read_to_string(path.join("package.json")).ok();
    let has_npm_dev = package
        .as_deref()
        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        .is_some_and(|v| v["scripts"]["dev"].is_string());
    let has_artisan = path.join("artisan").is_file();
    let mut framework_seen = None;
    let (mut needs, dev) = match site.kind() {
        SiteKind::Laravel => {
            let mut dev = dev_plan(composer.as_deref(), has_artisan, has_npm_dev);
            if site.scheduler && has_artisan {
                dev.procs.push(DevProc {
                    name: "scheduler".into(),
                    program: Program::Php,
                    args: ["artisan", "schedule:work"].map(String::from).to_vec(),
                    env: vec![],
                });
            }
            (env_needs.unwrap_or_default(), dev)
        }
        SiteKind::Php => {
            let needs = env_needs.unwrap_or_else(|| {
                let mut n = Needs::default();
                if site.mariadb {
                    n.services.insert(Service::MariaDb);
                }
                n
            });
            (needs, DevPlan::default())
        }
        SiteKind::WordPress => {
            let mut n = Needs::default();
            match crate::wpconfig::read(path)
                .as_ref()
                .and_then(crate::wpconfig::db)
            {
                Some(WpDb::Remote(host)) => n
                    .notes
                    .push(format!("The database is on {host}, not on this PC.")),
                Some(WpDb::Local(db)) => {
                    n.services.insert(Service::MariaDb);
                    n.db = Some(db);
                }
                None => {
                    n.services.insert(Service::MariaDb);
                }
            }
            (n, DevPlan::default())
        }
        SiteKind::Proxy => (Needs::default(), DevPlan::default()),
        SiteKind::Node => {
            let fw = package
                .as_deref()
                .map(framework)
                .unwrap_or(Framework::Unknown);
            framework_seen = Some(fw);
            let proc = node_dev_proc(site, site.port.unwrap_or(3100), fw);
            (
                env_needs.unwrap_or_default(),
                DevPlan {
                    procs: vec![proc],
                    ..DevPlan::default()
                },
            )
        }
    };
    if site.dumps && !matches!(site.kind(), SiteKind::Node | SiteKind::Proxy) {
        needs.services.insert(Service::Dumps);
    }
    SiteInfo {
        env_found,
        needs,
        dev,
        missing_vendor: composer.is_some() && !path.join("vendor").is_dir(),
        missing_node_modules: package.is_some() && !path.join("node_modules").is_dir(),
        framework: framework_seen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn inspect_reports_missing_parts() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("composer.json"), "{}").unwrap();
        std::fs::write(p.join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        std::fs::write(p.join("artisan"), "").unwrap();
        std::fs::write(p.join(".env"), "DB_CONNECTION=mysql\n").unwrap();
        let i = inspect(&site_at(p, SiteKind::Laravel));
        assert!(i.env_found);
        assert!(i.missing_vendor && i.missing_node_modules);
        assert_eq!(i.needs.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(i.dev.procs.len(), 2);
        std::fs::create_dir(p.join("vendor")).unwrap();
        std::fs::create_dir(p.join("node_modules")).unwrap();
        let i = inspect(&site_at(p, SiteKind::Laravel));
        assert!(!i.missing_vendor && !i.missing_node_modules);
    }

    #[test]
    fn detect_kind_follows_the_spec_order() {
        let dev = r#"{"scripts":{"dev":"vite"}}"#;
        let cases: &[(&[(&str, &str)], SiteKind)] = &[
            (&[("artisan", ""), ("wp-config.php", "")], SiteKind::Laravel),
            (&[("wp-load.php", "")], SiteKind::WordPress),
            (&[("package.json", dev)], SiteKind::Node),
            (&[("package.json", dev), ("index.php", "")], SiteKind::Php),
            (
                &[("package.json", dev), ("composer.json", "{}")],
                SiteKind::Php,
            ),
            (&[("package.json", r#"{"scripts":{}}"#)], SiteKind::Php),
            (&[("package.json", "not json")], SiteKind::Php),
            (&[], SiteKind::Php),
            (&[("site/wp-config.php", "")], SiteKind::Php),
        ];
        for (files, want) in cases {
            let dir = tempfile::tempdir().unwrap();
            for (f, text) in *files {
                let p = dir.path().join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, text).unwrap();
            }
            assert_eq!(detect_kind(dir.path()), *want, "{files:?}");
        }
        assert_eq!(detect_kind(Path::new("/no/such/folder")), SiteKind::Php);
    }

    fn site_at(p: &Path, kind: SiteKind) -> Site {
        let mut s = Site::new("shop".into(), p.to_path_buf(), "8.4".into());
        s.kind = Some(kind);
        s
    }

    #[test]
    fn each_kind_runs_its_own_processes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(
            p.join("composer.json"),
            r#"{"scripts":{"dev":"npx concurrently \"php artisan queue:listen\" \"npm run dev\""}}"#,
        )
        .unwrap();
        std::fs::write(
            p.join("package.json"),
            r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"7"}}"#,
        )
        .unwrap();
        std::fs::write(p.join("artisan"), "").unwrap();
        let laravel = inspect(&site_at(p, SiteKind::Laravel));
        assert_eq!(laravel.dev.procs.len(), 2);
        let php = inspect(&site_at(p, SiteKind::Php));
        assert!(php.dev.procs.is_empty() && php.dev.skipped.is_empty());
        let wp = inspect(&site_at(p, SiteKind::WordPress));
        assert!(wp.dev.procs.is_empty());
        assert_eq!(wp.needs.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(wp.needs.db, None);
        let mut node = site_at(p, SiteKind::Node);
        node.port = Some(3100);
        let n = inspect(&node);
        assert_eq!(n.dev.procs.len(), 1);
        assert_eq!(n.dev.procs[0].name, "dev");
        assert_eq!(n.dev.procs[0].program, Program::Npm);
        assert_eq!(n.framework, Some(Framework::Vite));
        assert_eq!(laravel.framework, None);
    }

    #[test]
    fn php_site_mariadb_switch_only_without_env() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let mut s = site_at(p, SiteKind::Php);
        s.mariadb = true;
        let i = inspect(&s);
        assert_eq!(i.needs.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(i.needs.db, None);
        s.mariadb = false;
        assert_eq!(inspect(&s).needs, Needs::default());
        std::fs::write(p.join(".env"), "DB_CONNECTION=mysql\nDB_DATABASE=shop\n").unwrap();
        for on in [true, false] {
            s.mariadb = on;
            let i = inspect(&s);
            assert_eq!(i.needs.services, BTreeSet::from([Service::MariaDb]));
            assert_eq!(
                i.needs.db.as_ref().map(|d| d.database.as_str()),
                Some("shop")
            );
        }
    }

    #[test]
    fn send_dumps_needs_the_dump_server_except_on_node() {
        let dir = tempfile::tempdir().unwrap();
        for kind in [
            SiteKind::Laravel,
            SiteKind::Php,
            SiteKind::WordPress,
            SiteKind::Node,
            SiteKind::Proxy,
        ] {
            let mut s = site_at(dir.path(), kind);
            assert!(!inspect(&s).needs.services.contains(&Service::Dumps));
            s.dumps = true;
            let has = inspect(&s).needs.services.contains(&Service::Dumps);
            let php = !matches!(kind, SiteKind::Node | SiteKind::Proxy);
            assert_eq!(has, php, "{kind:?}");
        }
    }

    #[test]
    fn wordpress_db_comes_from_wp_config() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let s = site_at(p, SiteKind::WordPress);
        let i = inspect(&s);
        assert_eq!(i.needs.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(i.needs.db, None);
        std::fs::write(
            p.join("wp-config.php"),
            "<?php\ndefine('DB_NAME', 'blog');\ndefine('DB_USER', 'wp');\ndefine('DB_PASSWORD', 'pw');\ndefine('DB_HOST', 'localhost');\n",
        )
        .unwrap();
        let i = inspect(&s);
        assert_eq!(
            i.needs.db,
            Some(crate::services::DbNeed {
                database: "blog".into(),
                user: "wp".into(),
                password: "pw".into(),
                from_wp_config: true,
            })
        );
        assert_eq!(i.needs.services, BTreeSet::from([Service::MariaDb]));
        assert!(i.needs.notes.is_empty());
        std::fs::write(
            p.join("wp-config.php"),
            "<?php\ndefine('DB_NAME', 'blog');\ndefine('DB_HOST', 'db.example.com');\n",
        )
        .unwrap();
        let i = inspect(&s);
        assert_eq!(i.needs.db, None);
        assert!(i.needs.services.is_empty());
        assert_eq!(
            i.needs.notes,
            ["The database is on db.example.com, not on this PC."]
        );
    }

    #[test]
    fn an_empty_folder_needs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let i = inspect(&site_at(dir.path(), SiteKind::Laravel));
        assert!(!i.env_found);
        assert_eq!(i.needs, Needs::default());
        assert!(i.dev.procs.is_empty());
        assert!(!i.missing_vendor && !i.missing_node_modules);
    }

    #[test]
    fn the_scheduler_runs_only_for_a_laravel_site_that_has_it_on() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("artisan"), "").unwrap();
        let mut s = site_at(p, SiteKind::Laravel);
        let names = |s: &Site| -> Vec<String> {
            inspect(s)
                .dev
                .procs
                .iter()
                .map(|p| p.name.clone())
                .collect()
        };
        assert_eq!(names(&s), ["queue"]);
        s.scheduler = true;
        let i = inspect(&s);
        let sched = i.dev.procs.iter().find(|p| p.name == "scheduler").unwrap();
        assert_eq!(sched.program, Program::Php);
        assert_eq!(sched.args, ["artisan", "schedule:work"]);
        s.kind = Some(SiteKind::Php);
        assert!(names(&s).is_empty());
        std::fs::remove_file(p.join("artisan")).unwrap();
        s.kind = Some(SiteKind::Laravel);
        assert!(!names(&s).contains(&"scheduler".to_string()));
    }

    #[test]
    fn package_json_without_dev_runs_no_vite() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(
            p.join("package.json"),
            r#"{"scripts":{"build":"vite build"}}"#,
        )
        .unwrap();
        std::fs::write(p.join("artisan"), "").unwrap();
        let i = inspect(&site_at(p, SiteKind::Laravel));
        let names: Vec<_> = i.dev.procs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["queue"]);
    }
}
