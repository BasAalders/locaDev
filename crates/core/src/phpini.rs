//! Reads and changes the managed lines of a `php.ini` in place: the owner's
//! own lines, comments and line endings stay as they are.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct IniSettings {
    pub memory_limit: String,
    pub upload_size: String,
    pub max_execution_time: String,
}

/// Extensions loaded with `zend_extension=` instead of `extension=`.
pub const ZEND: [&str; 2] = ["opcache", "xdebug"];

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Extension {
    pub name: String,
    pub on: bool,
}

/// One line split into its text and its line ending.
fn lines(ini: &str) -> Vec<(&str, &str)> {
    ini.split_inclusive('\n')
        .map(|l| {
            if let Some(t) = l.strip_suffix("\r\n") {
                (t, "\r\n")
            } else if let Some(t) = l.strip_suffix('\n') {
                (t, "\n")
            } else {
                (l, "")
            }
        })
        .collect()
}

fn newline(ini: &str) -> &'static str {
    if ini.contains("\r\n") { "\r\n" } else { "\n" }
}

/// `key = value` of an active line: key lower-cased, value without an
/// inline comment or quotes.
fn key_value(line: &str) -> Option<(String, String)> {
    let t = line.trim_start();
    if t.starts_with(';') || t.starts_with('[') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim().to_ascii_lowercase(), clean_value(v)))
}

fn clean_value(v: &str) -> String {
    let v = v.trim();
    if let Some(rest) = v.strip_prefix('"') {
        return rest.split('"').next().unwrap_or("").to_string();
    }
    v.split(';').next().unwrap_or("").trim().to_string()
}

/// The `key = value` of a commented line (`; extension = intl`).
fn commented_key_value(line: &str) -> Option<(String, String)> {
    let t = line.trim_start();
    let rest = t.strip_prefix(';')?;
    key_value(rest.trim_start_matches(';'))
}

pub fn last_value(ini: &str, key: &str) -> String {
    lines(ini)
        .iter()
        .rev()
        .filter_map(|(l, _)| key_value(l))
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .unwrap_or_default()
}

pub fn read_settings(ini: &str) -> IniSettings {
    IniSettings {
        memory_limit: last_value(ini, "memory_limit"),
        upload_size: last_value(ini, "upload_max_filesize"),
        max_execution_time: last_value(ini, "max_execution_time"),
    }
}

fn size_ok(v: &str) -> bool {
    let digits = v.strip_suffix(['K', 'M', 'G']).unwrap_or(v);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

pub fn validate(s: &IniSettings) -> Result<(), String> {
    if s.memory_limit != "-1" && !size_ok(&s.memory_limit) {
        return Err("Memory limit must be a number with K, M or G, or -1".into());
    }
    if !size_ok(&s.upload_size) {
        return Err("Upload size must be a number with K, M or G".into());
    }
    let t = &s.max_execution_time;
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Max execution time must be a number of seconds".into());
    }
    Ok(())
}

pub fn set_settings(ini: &str, s: &IniSettings) -> String {
    let ini = set_value(ini, "memory_limit", &s.memory_limit);
    let ini = set_value(&ini, "upload_max_filesize", &s.upload_size);
    let ini = set_value(&ini, "post_max_size", &s.upload_size);
    set_value(&ini, "max_execution_time", &s.max_execution_time)
}

fn append_line(ini: &str, line: &str) -> String {
    let nl = newline(ini);
    if ini.is_empty() {
        format!("{line}{nl}")
    } else if ini.ends_with('\n') {
        format!("{ini}{line}{nl}")
    } else {
        format!("{ini}{nl}{line}")
    }
}

pub fn set_value(ini: &str, key: &str, value: &str) -> String {
    let key = key.trim().to_ascii_lowercase();
    let ls = lines(ini);
    let last = ls
        .iter()
        .rposition(|(l, _)| key_value(l).is_some_and(|(k, _)| k == key));
    match last {
        Some(i) => ls
            .iter()
            .enumerate()
            .map(|(j, (l, end))| {
                if j == i {
                    format!("{key} = {value}{end}")
                } else {
                    format!("{l}{end}")
                }
            })
            .collect(),
        None => append_line(ini, &format!("{key} = {value}")),
    }
}

pub fn extension_name(raw: &str) -> String {
    let v = raw.trim().trim_matches('"');
    let file = v
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(v)
        .to_ascii_lowercase();
    let file = file.strip_suffix(".dll").unwrap_or(&file);
    file.strip_prefix("php_").unwrap_or(file).to_string()
}

fn names_extension(kv: Option<(String, String)>, name: &str) -> bool {
    kv.is_some_and(|(k, v)| {
        (k == "extension" || k == "zend_extension") && extension_name(&v) == name
    })
}

pub fn extensions(ini: &str, dlls: &[String]) -> Vec<Extension> {
    let ls = lines(ini);
    let mut list: Vec<Extension> = dlls
        .iter()
        .filter_map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.strip_prefix("php_")?.strip_suffix(".dll")?;
            Some(extension_name(&lower))
        })
        // The PHP page has its own Xdebug switch.
        .filter(|name| name != "xdebug")
        .map(|name| {
            let on = ls.iter().any(|(l, _)| names_extension(key_value(l), &name));
            Extension { name, on }
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list.dedup_by(|a, b| a.name == b.name);
    list
}

/// Whether php.ini loads extension `name`.
pub fn extension_on(ini: &str, name: &str) -> bool {
    lines(ini)
        .iter()
        .any(|(l, _)| names_extension(key_value(l), name))
}

pub fn set_extension(ini: &str, name: &str, on: bool) -> String {
    let name = extension_name(name);
    let ls = lines(ini);
    if on {
        if ls.iter().any(|(l, _)| names_extension(key_value(l), &name)) {
            return ini.to_string();
        }
        let commented = ls
            .iter()
            .rposition(|(l, _)| names_extension(commented_key_value(l), &name));
        match commented {
            Some(i) => ls
                .iter()
                .enumerate()
                .map(|(j, (l, end))| {
                    if j == i {
                        let t = l.trim_start().trim_start_matches(';').trim_start();
                        format!("{t}{end}")
                    } else {
                        format!("{l}{end}")
                    }
                })
                .collect(),
            None => {
                let key = if ZEND.contains(&name.as_str()) {
                    "zend_extension"
                } else {
                    "extension"
                };
                append_line(ini, &format!("{key}={name}"))
            }
        }
    } else {
        ls.iter()
            .map(|(l, end)| {
                if names_extension(key_value(l), &name) {
                    format!(";{l}{end}")
                } else {
                    format!("{l}{end}")
                }
            })
            .collect()
    }
}

/// The settings the Xdebug switch writes (M7 design §1).
const XDEBUG_SETTINGS: [(&str, &str); 4] = [
    ("xdebug.mode", "debug,develop"),
    ("xdebug.start_with_request", "trigger"),
    ("xdebug.client_host", "127.0.0.1"),
    ("xdebug.client_port", "9003"),
];

/// Xdebug is loaded by an active `zend_extension` line.
pub fn xdebug_on(ini: &str) -> bool {
    extension_on(ini, "xdebug")
}

/// The Xdebug switch: on loads it with locaDev's settings (step debugging
/// on a trigger, to PhpStorm on 127.0.0.1:9003); off comments the
/// `zend_extension` line out and leaves the settings, which do nothing then.
pub fn set_xdebug(ini: &str, on: bool) -> String {
    let mut out = set_extension(ini, "xdebug", on);
    if on {
        for (k, v) in XDEBUG_SETTINGS {
            out = set_value(&out, k, v);
        }
    }
    out
}

pub fn startup_errors(stdout: &str, stderr: &str) -> Option<String> {
    stderr
        .lines()
        .chain(stdout.lines())
        .find(|l| {
            l.contains("Unable to load")
                || l.contains("PHP Startup:")
                || l.contains("Failed loading")
        })
        .map(|l| l.trim().to_string())
}

/// `log_errors = On` and `error_log = "<path>"`, unless the owner already
/// set an `error_log` of their own.
pub fn ensure_error_log(ini: &str, path: &std::path::Path) -> String {
    if lines(ini)
        .iter()
        .any(|(l, _)| key_value(l).is_some_and(|(k, _)| k == "error_log"))
    {
        return ini.to_string();
    }
    let p = path.to_string_lossy().replace('\\', "/");
    let ini = set_value(ini, "log_errors", "On");
    append_line(&ini, &format!("error_log = \"{p}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(m: &str, u: &str, t: &str) -> IniSettings {
        IniSettings {
            memory_limit: m.into(),
            upload_size: u.into(),
            max_execution_time: t.into(),
        }
    }

    #[test]
    fn error_log_is_added_once_and_the_owners_own_is_kept() {
        let ini = "memory_limit = 512M\r\n";
        let p = std::path::Path::new(r"C:\data\logs\php\8.4\php-errors.log");
        let once = ensure_error_log(ini, p);
        assert!(once.starts_with("memory_limit = 512M\r\n"));
        assert!(once.contains("log_errors = On\r\n"), "{once}");
        assert!(
            once.contains(r#"error_log = "C:/data/logs/php/8.4/php-errors.log""#),
            "{once}"
        );
        assert_eq!(ensure_error_log(&once, p), once, "idempotent");
        let own = "error_log = D:/mine.log\n";
        assert_eq!(ensure_error_log(own, p), own);
        // A commented-out line is not the owner's choice.
        let commented = ";error_log = php_errors.log\n";
        assert!(ensure_error_log(commented, p).contains("php-errors.log\""));
    }

    #[test]
    fn read_takes_last_active_line() {
        let ini = "memory_limit = 128M\n;memory_limit = 1G\nmemory_limit=512M\n";
        let r = read_settings(ini);
        assert_eq!(r.memory_limit, "512M");
        assert_eq!(r.upload_size, "");
        assert_eq!(r.max_execution_time, "");
    }

    #[test]
    fn set_value_keeps_crlf_and_other_lines() {
        let ini = "[PHP]\r\n; my note\r\nmemory_limit = 128M\r\nfoo = bar\r\n";
        let out = set_value(ini, "memory_limit", "1G");
        assert_eq!(
            out,
            "[PHP]\r\n; my note\r\nmemory_limit = 1G\r\nfoo = bar\r\n"
        );
        assert!(!out.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn set_value_changes_only_last_active_line() {
        let ini = "memory_limit = 64M\n;memory_limit = 2G\nmemory_limit = 128M\n";
        let out = set_value(ini, "Memory_Limit", "1G");
        assert_eq!(
            out,
            "memory_limit = 64M\n;memory_limit = 2G\nmemory_limit = 1G\n"
        );
    }

    #[test]
    fn set_value_appends_missing_key() {
        assert_eq!(set_value("a = 1\n", "b", "2"), "a = 1\nb = 2\n");
        assert_eq!(set_value("a = 1", "b", "2"), "a = 1\nb = 2");
        assert_eq!(set_value("a = 1\r\n", "b", "2"), "a = 1\r\nb = 2\r\n");
        assert_eq!(set_value("", "b", "2"), "b = 2\n");
    }

    #[test]
    fn upload_size_sets_post_max_size_too() {
        let out = set_settings("post_max_size = 8M\n", &s("256M", "64M", "60"));
        let r = read_settings(&out);
        assert_eq!(r, s("256M", "64M", "60"));
        assert!(out.contains("post_max_size = 64M"));
        assert!(!out.contains("8M"));
    }

    #[test]
    fn validate_rejects_bad_values() {
        assert!(validate(&s("512", "2G", "30")).is_ok());
        assert!(validate(&s("-1", "2M", "0")).is_ok());
        assert!(
            validate(&s("lots", "2M", "30"))
                .unwrap_err()
                .contains("Memory limit")
        );
        assert!(validate(&s("1T", "2M", "30")).is_err());
        assert!(validate(&s("-5", "2M", "30")).is_err());
        assert!(validate(&s("", "2M", "30")).is_err());
        assert!(
            validate(&s("1G", "-1", "30"))
                .unwrap_err()
                .contains("Upload size")
        );
        assert!(
            validate(&s("1G", "2M", "30s"))
                .unwrap_err()
                .contains("execution time")
        );
    }

    #[test]
    fn extension_names_normalise() {
        assert_eq!(extension_name("gd"), "gd");
        assert_eq!(extension_name("php_gd.dll"), "gd");
        assert_eq!(extension_name("\"GD\""), "gd");
        assert_eq!(extension_name(r"C:\php\ext\php_gd.dll"), "gd");
    }

    #[test]
    fn extensions_list_follows_dlls() {
        let dlls: Vec<String> = [
            "php_opcache.dll",
            "php_intl.dll",
            "php_gd.dll",
            "readme.txt",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let ini = "extension=gd\n;extension=intl\nzend_extension = \"php_opcache.dll\" ; fast\n";
        let list = extensions(ini, &dlls);
        assert_eq!(
            list,
            vec![
                Extension {
                    name: "gd".into(),
                    on: true
                },
                Extension {
                    name: "intl".into(),
                    on: false
                },
                Extension {
                    name: "opcache".into(),
                    on: true
                },
            ]
        );
    }

    #[test]
    fn turn_on_uncomments_then_appends() {
        assert_eq!(
            set_extension(";extension=intl\n", "intl", true),
            "extension=intl\n"
        );
        assert_eq!(
            set_extension("; extension = intl\n", "intl", true),
            "extension = intl\n"
        );
        assert_eq!(
            set_extension("a=1\n", "intl", true),
            "a=1\nextension=intl\n"
        );
        assert_eq!(
            set_extension("", "opcache", true),
            "zend_extension=opcache\n"
        );
        // already on: unchanged
        assert_eq!(
            set_extension("extension=intl\n", "intl", true),
            "extension=intl\n"
        );
    }

    #[test]
    fn turn_off_comments_every_active_line() {
        let out = set_extension("extension=gd\nx=1\r\nextension=php_gd.dll\n", "gd", false);
        assert_eq!(out, ";extension=gd\nx=1\r\n;extension=php_gd.dll\n");
    }

    const XDEBUG_LINES: [&str; 5] = [
        "zend_extension=xdebug",
        "xdebug.mode = debug,develop",
        "xdebug.start_with_request = trigger",
        "xdebug.client_host = 127.0.0.1",
        "xdebug.client_port = 9003",
    ];

    #[test]
    fn xdebug_on_writes_the_five_lines() {
        let out = set_xdebug("memory_limit = 512M\nextension=gd\n", true);
        for l in XDEBUG_LINES {
            assert!(out.lines().any(|x| x == l), "missing {l}:\n{out}");
        }
        assert!(
            out.starts_with("memory_limit = 512M\nextension=gd\n"),
            "{out}"
        );
        assert!(xdebug_on(&out));
    }

    #[test]
    fn xdebug_on_twice_changes_nothing() {
        let once = set_xdebug("a = 1\n", true);
        assert_eq!(set_xdebug(&once, true), once);
        let off = set_xdebug(&once, false);
        assert_eq!(set_xdebug(&off, false), off);
        assert_eq!(set_xdebug(&off, true), once);
    }

    #[test]
    fn xdebug_off_comments_the_extension_out() {
        let on = set_xdebug("a = 1\r\nextension=gd\r\n", true);
        let off = set_xdebug(&on, false);
        assert!(off.contains(";zend_extension=xdebug\r\n"), "{off}");
        assert!(!xdebug_on(&off));
        assert!(off.starts_with("a = 1\r\nextension=gd\r\n"), "{off}");
        assert!(
            !off.replace("\r\n", "").contains('\n'),
            "line endings kept: {off:?}"
        );
    }

    #[test]
    fn xdebug_on_replaces_an_owners_mode() {
        let out = set_xdebug("xdebug.mode=coverage\nxdebug.client_port = 9000\n", true);
        assert!(!out.contains("coverage"), "{out}");
        assert!(!out.contains("9000"), "{out}");
        assert!(out.contains("xdebug.client_port = 9003"), "{out}");
    }

    #[test]
    fn xdebug_is_not_in_the_extension_list() {
        let dlls: Vec<String> = ["php_gd.dll", "php_xdebug.dll"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let list = extensions("zend_extension=xdebug\n", &dlls);
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0].name, "gd");
    }

    #[test]
    fn a_zend_extension_that_fails_to_load_is_a_startup_error() {
        let e = "Failed loading Zend extension 'xdebug' (tried: C:/php/ext/xdebug (x))\n";
        assert!(startup_errors(e, "").unwrap().contains("Failed loading"));
    }

    #[test]
    fn startup_errors_found() {
        let e = "PHP Warning:  PHP Startup: Unable to load dynamic library 'foo'\n";
        assert!(startup_errors("", e).unwrap().contains("Unable to load"));
        assert!(startup_errors("Warning: Unable to load x\n[PHP Modules]", "").is_some());
        assert_eq!(startup_errors("[PHP Modules]\ncore\n", ""), None);
    }

    #[test]
    fn an_extension_is_on_when_an_active_line_loads_it() {
        assert!(extension_on("extension=redis\n", "redis"));
        assert!(extension_on("extension = php_redis.dll\n", "redis"));
        assert!(!extension_on(";extension=redis\n", "redis"));
        assert!(!extension_on("extension=gd\n", "redis"));
    }
}
