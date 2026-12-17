//! What locaDev reads from a project folder (never writes): its `.env`,
//! its dev script, and whether `vendor`/`node_modules` are there.

use crate::devscript::{DevPlan, dev_plan};
use crate::env::read_env;
use crate::services::{Needs, needs};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteInfo {
    pub env_found: bool,
    pub needs: Needs,
    pub dev: DevPlan,
    pub missing_vendor: bool,
    pub missing_node_modules: bool,
}

pub fn inspect(path: &Path) -> SiteInfo {
    let env = read_env(path);
    let env_found = env.is_some();
    let needs = env.as_ref().map(needs).unwrap_or_default();
    let composer = std::fs::read_to_string(path.join("composer.json")).ok();
    let package = std::fs::read_to_string(path.join("package.json")).ok();
    let has_npm_dev = package
        .as_deref()
        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        .is_some_and(|v| v["scripts"]["dev"].is_string());
    let has_artisan = path.join("artisan").is_file();
    SiteInfo {
        env_found,
        needs,
        dev: dev_plan(composer.as_deref(), has_artisan, has_npm_dev),
        missing_vendor: composer.is_some() && !path.join("vendor").is_dir(),
        missing_node_modules: package.is_some() && !path.join("node_modules").is_dir(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Service;
    use std::collections::BTreeSet;

    #[test]
    fn inspect_reports_missing_parts() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("composer.json"), "{}").unwrap();
        std::fs::write(p.join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        std::fs::write(p.join("artisan"), "").unwrap();
        std::fs::write(p.join(".env"), "DB_CONNECTION=mysql\n").unwrap();
        let i = inspect(p);
        assert!(i.env_found);
        assert!(i.missing_vendor && i.missing_node_modules);
        assert_eq!(i.needs.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(i.dev.procs.len(), 2);
        std::fs::create_dir(p.join("vendor")).unwrap();
        std::fs::create_dir(p.join("node_modules")).unwrap();
        let i = inspect(p);
        assert!(!i.missing_vendor && !i.missing_node_modules);
    }

    #[test]
    fn an_empty_folder_needs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let i = inspect(dir.path());
        assert!(!i.env_found);
        assert_eq!(i.needs, Needs::default());
        assert!(i.dev.procs.is_empty());
        assert!(!i.missing_vendor && !i.missing_node_modules);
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
        let i = inspect(p);
        let names: Vec<_> = i.dev.procs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["queue"]);
    }
}
