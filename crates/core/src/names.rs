//! Site names: derived from the folder name, used as `<name>.bas`.

use crate::config::Config;

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum NameError {
    #[error("this folder name has no letters a-z or digits 0-9 to make a site name from")]
    Empty,
    #[error("a site called \"{0}\" already exists")]
    Taken(String),
}

/// A DNS label is at most 63 characters.
pub const MAX_LEN: usize = 63;

/// Names Windows keeps for devices: a file called `con.pem` cannot exist.
fn is_device_name(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || ((name.starts_with("com") || name.starts_with("lpt"))
            && name.len() == 4
            && matches!(name.as_bytes()[3], b'1'..=b'9'))
}

/// Lower-case; anything other than `a-z`, `0-9`, `-` becomes `-`; runs collapsed; ends trimmed;
/// cut to 63 characters; a Windows device name gets `-site`.
pub fn site_name_from_folder(folder: &str) -> Result<String, NameError> {
    let mut out = String::new();
    for c in folder.chars() {
        let c = c.to_ascii_lowercase();
        let c = if c.is_ascii_lowercase() || c.is_ascii_digit() {
            c
        } else {
            '-'
        };
        if c == '-' && out.ends_with('-') {
            continue;
        }
        out.push(c);
    }
    let mut name = out.trim_matches('-');
    if name.len() > MAX_LEN {
        // ASCII only, so any byte index is a char boundary.
        name = name[..MAX_LEN].trim_end_matches('-');
    }
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if is_device_name(name) {
        return Ok(format!("{name}-site"));
    }
    Ok(name.to_string())
}

/// `wanted` cleaned like a folder name, and not already used by a site.
pub fn unique_name(cfg: &Config, wanted: &str) -> Result<String, NameError> {
    let name = site_name_from_folder(wanted)?;
    if cfg.site(&name).is_some() {
        return Err(NameError::Taken(name));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    #[test]
    fn long_names_are_cut_to_one_dns_label() {
        let long = format!("{}-{}", "a".repeat(62), "b".repeat(10));
        let name = site_name_from_folder(&long).unwrap();
        assert_eq!(name, "a".repeat(62));
        assert!(site_name_from_folder(&"x".repeat(200)).unwrap().len() == 63);
    }

    #[test]
    fn windows_device_names_get_a_suffix() {
        assert_eq!(site_name_from_folder("CON").unwrap(), "con-site");
        assert_eq!(site_name_from_folder("nul").unwrap(), "nul-site");
        assert_eq!(site_name_from_folder("com1").unwrap(), "com1-site");
        assert_eq!(site_name_from_folder("lpt9").unwrap(), "lpt9-site");
        assert_eq!(site_name_from_folder("console").unwrap(), "console");
        assert_eq!(site_name_from_folder("com10").unwrap(), "com10");
    }

    #[test]
    fn name_lowercases_and_replaces() {
        assert_eq!(site_name_from_folder("My Shop!").unwrap(), "my-shop");
    }

    #[test]
    fn name_collapses_and_trims() {
        assert_eq!(site_name_from_folder("--a__b--").unwrap(), "a-b");
    }

    #[test]
    fn name_non_ascii_becomes_dash() {
        assert_eq!(site_name_from_folder("Äpp").unwrap(), "pp");
    }

    #[test]
    fn name_empty_is_error() {
        assert_eq!(site_name_from_folder("---"), Err(NameError::Empty));
    }

    #[test]
    fn taken_name_is_error() {
        let mut cfg = Config::default();
        cfg.sites
            .push(Site::new("shop".into(), "C:/p/shop".into(), "8.4".into()));
        assert_eq!(
            unique_name(&cfg, "Shop"),
            Err(NameError::Taken("shop".into()))
        );
        assert_eq!(unique_name(&cfg, "blog").unwrap(), "blog");
    }
}
