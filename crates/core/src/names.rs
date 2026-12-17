//! Site names: derived from the folder name, used as `<name>.bas`.

use crate::config::Config;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NameError {
    #[error("this folder name has no letters or digits to make a site name from")]
    Empty,
    #[error("a site called \"{0}\" already exists")]
    Taken(String),
}

/// Lower-case; anything other than `a-z`, `0-9`, `-` becomes `-`; runs collapsed; ends trimmed.
pub fn site_name_from_folder(folder: &str) -> Result<String, NameError> {
    todo!("{folder}")
}

/// `wanted` cleaned like a folder name, and not already used by a site.
pub fn unique_name(cfg: &Config, wanted: &str) -> Result<String, NameError> {
    todo!("{cfg:?}{wanted}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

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
        cfg.sites.push(Site::new("shop".into(), "C:/p/shop".into(), "8.4".into()));
        assert_eq!(unique_name(&cfg, "Shop"), Err(NameError::Taken("shop".into())));
        assert_eq!(unique_name(&cfg, "blog").unwrap(), "blog");
    }
}
