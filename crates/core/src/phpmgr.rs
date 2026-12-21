//! What the PHP page may do with an installed version: update it, remove it.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PhpVersion {
    /// `8.4`: the folder name under `tools\php`.
    pub minor: String,
    /// `8.4.15`, read from `php.exe`; `None` when it could not be read.
    pub version: Option<String>,
    /// php.ini loads Xdebug (the PHP page's switch).
    pub xdebug: bool,
    pub default: bool,
    /// Sites set to this version, sorted.
    pub sites: Vec<String>,
    /// Those of them that are on.
    pub on_sites: Vec<String>,
    /// The newer patch release PHP's list offers, if any.
    pub update: Option<String>,
}

fn parts(v: &str) -> Option<Vec<u64>> {
    v.trim().split('.').map(|p| p.parse().ok()).collect()
}

/// `latest` is a newer patch than `installed` (`8.4.9` < `8.4.10`).
pub fn newer_patch(installed: &str, latest: &str) -> bool {
    match (parts(installed), parts(latest)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub fn can_remove(v: &PhpVersion) -> Result<(), String> {
    if v.default {
        return Err(format!(
            "PHP {} is the default; make another version the default first",
            v.minor
        ));
    }
    if !v.sites.is_empty() {
        let verb = if v.sites.len() == 1 { "uses" } else { "use" };
        let them = if v.sites.len() == 1 { "it" } else { "them" };
        return Err(format!(
            "{} {verb} PHP {}; give {them} another version first",
            and_list(&v.sites),
            v.minor
        ));
    }
    Ok(())
}

pub fn can_update(v: &PhpVersion) -> Result<(), String> {
    if !v.on_sites.is_empty() {
        let verb = if v.on_sites.len() == 1 {
            "it is"
        } else {
            "they are"
        };
        return Err(format!(
            "Turn off {} first: {verb} running on PHP {}",
            and_list(&v.on_sites),
            v.minor
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(default: bool, sites: &[&str], on: &[&str]) -> PhpVersion {
        PhpVersion {
            xdebug: false,
            minor: "8.3".into(),
            version: Some("8.3.28".into()),
            default,
            sites: sites.iter().map(|s| s.to_string()).collect(),
            on_sites: on.iter().map(|s| s.to_string()).collect(),
            update: None,
        }
    }

    #[test]
    fn newer_patch_compares_numbers() {
        assert!(newer_patch("8.4.9", "8.4.10"));
        assert!(newer_patch("8.4.15", "8.4.16"));
        assert!(!newer_patch("8.4.16", "8.4.16"));
        assert!(!newer_patch("8.4.16", "8.4.9"));
        assert!(!newer_patch("8.4.x", "8.4.16"));
        assert!(!newer_patch("8.4.1", "RC1"));
    }

    #[test]
    fn remove_refused_for_default_and_used() {
        let e = can_remove(&v(true, &[], &[])).unwrap_err();
        assert!(e.contains("PHP 8.3 is the default"), "{e}");
        let e = can_remove(&v(false, &["blog", "shop"], &[])).unwrap_err();
        assert_eq!(
            e,
            "blog and shop use PHP 8.3; give them another version first"
        );
        let e = can_remove(&v(false, &["shop"], &[])).unwrap_err();
        assert_eq!(e, "shop uses PHP 8.3; give it another version first");
        assert!(can_remove(&v(false, &[], &[])).is_ok());
    }

    #[test]
    fn update_refused_while_on() {
        let e = can_update(&v(true, &["shop"], &["shop"])).unwrap_err();
        assert_eq!(e, "Turn off shop first: it is running on PHP 8.3");
        let e = can_update(&v(false, &["a", "b", "c"], &["a", "b", "c"])).unwrap_err();
        assert!(e.starts_with("Turn off a, b and c first: they are"), "{e}");
        assert!(can_update(&v(true, &["shop"], &[])).is_ok());
    }
}
