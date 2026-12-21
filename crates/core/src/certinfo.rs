//! When a site's certificate ends (Doctor, M7 feature 11): just enough of
//! PEM and DER to read the first certificate's `notAfter`.

/// The first certificate's end, in seconds since 1970 (UTC).
pub fn not_after(pem: &str) -> Option<i64> {
    let der = pem_der(pem)?;
    // Certificate ::= SEQUENCE { tbsCertificate SEQUENCE { [0] version
    // OPTIONAL, serial, signature, issuer, validity, ... } ... }
    let (cert, _) = tlv(&der, 0x30)?;
    let (mut tbs, _) = tlv(cert, 0x30)?;
    if tbs.first() == Some(&0xA0) {
        tbs = skip(tbs)?;
    }
    for _ in 0..3 {
        tbs = skip(tbs)?; // serial, signature, issuer
    }
    let (validity, _) = tlv(tbs, 0x30)?;
    let after_before = skip(validity)?;
    let tag = *after_before.first()?;
    let (time, _) = tlv(after_before, tag)?;
    asn1_time(tag, time)
}

/// Whole days from `now` to `end`, rounded down (negative once ended).
pub fn days_left(end: i64, now: i64) -> i64 {
    (end - now).div_euclid(86_400)
}

/// The base64 between the first BEGIN/END CERTIFICATE lines, decoded.
fn pem_der(pem: &str) -> Option<Vec<u8>> {
    let start = pem.find("-----BEGIN CERTIFICATE-----")?;
    let body = &pem[start..];
    let body = &body[body.find('\n')? + 1..];
    let end = body.find("-----END CERTIFICATE-----")?;
    base64(&body[..end])
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The contents of the DER element at the start of `b` (which must have
/// `tag`), and what follows it.
fn tlv(b: &[u8], tag: u8) -> Option<(&[u8], &[u8])> {
    if *b.first()? != tag {
        return None;
    }
    let first = *b.get(1)?;
    let (len, head) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | usize::from(*b.get(2 + i)?);
        }
        (len, 2 + n)
    };
    let end = head.checked_add(len)?;
    Some((b.get(head..end)?, b.get(end..)?))
}

/// What follows the element at the start of `b`, whatever its tag.
fn skip(b: &[u8]) -> Option<&[u8]> {
    tlv(b, *b.first()?).map(|(_, rest)| rest)
}

/// UTCTime (0x17, `YYMMDDHHMMSSZ`) or GeneralizedTime (0x18,
/// `YYYYMMDDHHMMSSZ`) as seconds since 1970.
fn asn1_time(tag: u8, b: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(b).ok()?.strip_suffix('Z')?;
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (year, rest) = match (tag, s.len()) {
        (0x17, 12) => {
            let yy: i64 = s[..2].parse().ok()?;
            (if yy < 50 { 2000 + yy } else { 1900 + yy }, &s[2..])
        }
        (0x18, 14) => (s[..4].parse().ok()?, &s[4..]),
        _ => return None,
    };
    let n = |i: usize| rest[i..i + 2].parse::<i64>().ok();
    let (month, day, h, m, sec) = (n(0)?, n(2)?, n(4)?, n(6)?, n(8)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + sec)
}

/// Days since 1970-01-01 of a date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEM: &str = "-----BEGIN CERTIFICATE-----
MIIBezCCASGgAwIBAgIUDmV+dIWiV+hJNaQ8UAvZY3latIAwCgYIKoZIzj0EAwIw
EzERMA8GA1UEAwwIc2hvcC5iYXMwHhcNMjYxMjIxMjMyNDM3WhcNMjkwMjI4MjMy
NDM3WjATMREwDwYDVQQDDAhzaG9wLmJhczBZMBMGByqGSM49AgEGCCqGSM49AwEH
A0IABFL95WagL5Sna0lKBNbfa91oOtV++DSs2Vj13FwihC6SSYWNPSPwzH2/3U8w
Obgs9WI5WNW3Wk3FR6l5WRxq7gWjUzBRMB0GA1UdDgQWBBQ/1uXW2NyttdGdzAaE
RdUC/fK/cTAfBgNVHSMEGDAWgBQ/1uXW2NyttdGdzAaERdUC/fK/cTAPBgNVHRMB
Af8EBTADAQH/MAoGCCqGSM49BAMCA0gAMEUCICtsXFWDmN7gMgtouVi6xyc3OAwW
GQKBhE0fPSDX/weLAiEA6PmNNISnQhvcy6nEV90ONI07shD+/S5Ghj5jDXGRn2k=
-----END CERTIFICATE-----
";

    #[test]
    fn cert_not_after_is_read_from_the_pem() {
        // openssl: notAfter=Feb 28 23:24:37 2029 GMT
        assert_eq!(not_after(PEM), Some(1_867_015_477));
        // Windows line endings, as a file written on Windows may have.
        assert_eq!(not_after(&PEM.replace('\n', "\r\n")), Some(1_867_015_477));
    }

    #[test]
    fn cert_garbage_is_none() {
        assert_eq!(not_after(""), None);
        assert_eq!(
            not_after("-----BEGIN CERTIFICATE-----\n!!!\n-----END CERTIFICATE-----\n"),
            None
        );
        assert_eq!(
            not_after("-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n"),
            None
        );
    }

    #[test]
    fn cert_times_utc_and_generalized() {
        assert_eq!(asn1_time(0x17, b"700101000000Z"), Some(0));
        assert_eq!(asn1_time(0x17, b"290228232437Z"), Some(1_867_015_477));
        // UTCTime years 50-99 are 1950-1999.
        assert_eq!(asn1_time(0x17, b"991231235959Z"), Some(946_684_799));
        assert_eq!(asn1_time(0x18, b"20500101000000Z"), Some(2_524_608_000));
        assert_eq!(asn1_time(0x17, b"2902282324Z"), None);
    }

    #[test]
    fn cert_days_left_rounds_down() {
        assert_eq!(days_left(86_400 * 31, 0), 31);
        assert_eq!(days_left(86_400 * 31 - 1, 0), 30);
        assert_eq!(days_left(0, 86_400 * 2), -2);
    }
}
