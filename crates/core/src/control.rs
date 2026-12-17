//! Checks for the one HTTP control request: the off page's Turn on button (design §7).

use crate::config::Config;

/// The site to turn on, only if the site exists, the request comes from
/// `https://<name>.bas`, and it carries that site's token.
pub fn authorize(
    cfg: &Config,
    site_header: Option<&str>,
    origin: Option<&str>,
    token: Option<&str>,
) -> Option<String> {
    let site = cfg.site(site_header?)?;
    if origin? != format!("https://{}.bas", site.name) {
        return None;
    }
    let token = token?;
    if site.token.is_empty() || !same_secret(token.as_bytes(), site.token.as_bytes()) {
        return None;
    }
    Some(site.name.clone())
}

/// Compares in time that depends only on the lengths.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    fn cfg() -> (Config, String, String) {
        let mut c = Config::default();
        c.sites
            .push(Site::new("shop".into(), "C:/p/shop".into(), "8.4".into()));
        c.sites
            .push(Site::new("blog".into(), "C:/p/blog".into(), "8.4".into()));
        let (a, b) = (c.sites[0].token.clone(), c.sites[1].token.clone());
        (c, a, b)
    }

    #[test]
    fn authorize_ok() {
        let (c, shop, _) = cfg();
        assert_eq!(
            authorize(&c, Some("shop"), Some("https://shop.bas"), Some(&shop)),
            Some("shop".into())
        );
    }

    #[test]
    fn wrong_origin_refused() {
        let (c, shop, _) = cfg();
        for o in [
            Some("https://evil.example"),
            Some("https://blog.bas"),
            Some("http://shop.bas"),
            None,
        ] {
            assert_eq!(authorize(&c, Some("shop"), o, Some(&shop)), None, "{o:?}");
        }
    }

    #[test]
    fn missing_token_refused() {
        let (c, _, _) = cfg();
        assert_eq!(
            authorize(&c, Some("shop"), Some("https://shop.bas"), None),
            None
        );
        assert_eq!(
            authorize(&c, Some("shop"), Some("https://shop.bas"), Some("")),
            None
        );
    }

    #[test]
    fn token_of_other_site_refused() {
        let (c, _, blog) = cfg();
        assert_eq!(
            authorize(&c, Some("shop"), Some("https://shop.bas"), Some(&blog)),
            None
        );
    }

    #[test]
    fn unknown_site_refused() {
        let (c, shop, _) = cfg();
        assert_eq!(
            authorize(&c, Some("gone"), Some("https://gone.bas"), Some(&shop)),
            None
        );
        assert_eq!(
            authorize(&c, None, Some("https://shop.bas"), Some(&shop)),
            None
        );
    }
}
