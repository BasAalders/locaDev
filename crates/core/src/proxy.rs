//! Proxy sites (M7 design, feature 6): `https://<name>.bas` → a port on
//! this PC that something else already serves. Never detected, only chosen.

use crate::share::SHARE_PORTS;

/// The port the owner typed, if it is one a proxy may point at: 1–65535 and
/// not one of locaDev's own (`own`: port and what it is for, as the
/// Settings ports list names it).
pub fn check_port(port: u32, own: &[(u16, String)]) -> Result<u16, String> {
    let p = u16::try_from(port)
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| "Choose a port from 1 to 65535.".to_string())?;
    if let Some((_, what)) = own.iter().find(|(q, _)| *q == p) {
        return Err(format!(
            "Port {p} is locaDev's own ({what}). Choose another."
        ));
    }
    if SHARE_PORTS.contains(&p) {
        return Err(format!(
            "Ports {} to {} are locaDev's own (Share to phone). Choose another.",
            SHARE_PORTS.start(),
            SHARE_PORTS.end()
        ));
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Vec<(u16, String)> {
        vec![
            (3306, "MariaDB".into()),
            (47801, "locaDev (Turn on button)".into()),
        ]
    }

    #[test]
    fn proxy_port_zero_and_too_big_are_refused() {
        for bad in [0, 65536, 100_000] {
            assert_eq!(
                check_port(bad, &own()).unwrap_err(),
                "Choose a port from 1 to 65535."
            );
        }
    }

    #[test]
    fn proxy_port_of_locadev_is_refused_with_what_it_is() {
        assert_eq!(
            check_port(3306, &own()).unwrap_err(),
            "Port 3306 is locaDev's own (MariaDB). Choose another."
        );
        assert!(check_port(47801, &own()).is_err());
        assert!(
            check_port(47950, &own())
                .unwrap_err()
                .contains("Share to phone")
        );
    }

    #[test]
    fn proxy_port_good_ones_pass() {
        assert_eq!(check_port(8080, &own()), Ok(8080));
        assert_eq!(check_port(1, &own()), Ok(1));
        assert_eq!(check_port(65535, &own()), Ok(65535));
    }
}
