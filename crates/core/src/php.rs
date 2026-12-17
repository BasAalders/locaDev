//! PHP pools: `php-cgi` workers per PHP version.

/// Workers per PHP version (design §5.3).
pub const WORKERS: u16 = 4;

/// Ports of a version's pool: base `9000 + major*100 + minor*10` (8.4 → 9840..=9843).
pub fn pool_ports(version: &str, workers: u16) -> Vec<u16> {
    let mut parts = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let base = 9000 + major * 100 + minor * 10;
    (0..workers).map(|i| base + i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_ports_84() {
        assert_eq!(pool_ports("8.4", 4), vec![9840, 9841, 9842, 9843]);
    }

    #[test]
    fn pool_ports_differ_per_version() {
        assert_eq!(pool_ports("8.3", 2), vec![9830, 9831]);
        assert_eq!(pool_ports("7.4", 1), vec![9740]);
    }
}
