//! Dumps (M7 design §4): `dump()` and `dd()` from sites go to locaDev's own
//! dump server (Symfony VarDumper's server protocol on 127.0.0.1:9912),
//! which writes each one as a JSON line to `logs\dumps.jsonl`. This reads
//! that file for the Dumps page.

use crate::paths::DataDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The dump server, written into `tools\dumps` each time it starts.
pub const SERVER_PHP: &str = include_str!("../templates/dump-server.php");

/// What Composer installs into `tools\dumps` on first use. One exact
/// version, so every PC runs the same dump server.
pub const VAR_DUMPER: &str = "symfony/var-dumper:7.4.26";

/// The most dumps the page shows.
pub const KEEP: usize = 500;

/// One dump as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dump {
    /// The site it came from (its name without `.bas`), when known.
    pub site: Option<String>,
    pub file: String,
    pub line: u32,
    /// Unix seconds.
    pub time: f64,
    /// VarDumper's HTML, shown in a sandboxed frame.
    pub html: String,
}

/// One line of `dumps.jsonl`, as the dump server writes it.
#[derive(Deserialize)]
struct Raw {
    time: f64,
    #[serde(default)]
    file: String,
    #[serde(default)]
    line: u32,
    #[serde(default)]
    uri: String,
    html: String,
}

pub fn dir(dirs: &DataDirs) -> PathBuf {
    dirs.tool("dumps")
}

pub fn script(dirs: &DataDirs) -> PathBuf {
    dir(dirs).join("dump-server.php")
}

pub fn log_file(dirs: &DataDirs) -> PathBuf {
    dirs.logs().join("dumps.jsonl")
}

/// VarDumper is installed in `tools\dumps`.
pub fn ready(dirs: &DataDirs) -> bool {
    dir(dirs)
        .join("vendor")
        .join("symfony")
        .join("var-dumper")
        .is_dir()
        && dir(dirs).join("vendor").join("autoload.php").is_file()
}

/// Composer's arguments for the first-use install, run in `tools\dumps`.
pub fn install_args() -> Vec<String> {
    [
        "require",
        VAR_DUMPER,
        "--no-interaction",
        "--no-progress",
        "--no-scripts",
        "--no-plugins",
    ]
    .map(String::from)
    .to_vec()
}

/// Writes the shipped dump server into `tools\dumps`.
pub fn write_server(dirs: &DataDirs) -> std::io::Result<()> {
    std::fs::create_dir_all(dir(dirs))?;
    std::fs::write(script(dirs), SERVER_PHP)
}

/// `C:\Sites\Shop\` → `c:/sites/shop`: Windows paths compare without case.
fn norm(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The site a dump came from: the request's `<name>.bas` host, else the
/// site whose folder holds the file (the deepest one).
fn site_of(uri: &str, file: &str, sites: &[(String, PathBuf)]) -> Option<String> {
    let host = uri
        .split_once("://")
        .map(|(_, rest)| rest)
        .and_then(|rest| rest.split(['/', ':', '?']).next())
        .and_then(|h| h.strip_suffix(".bas"));
    if let Some(name) = host
        && let Some((n, _)) = sites.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))
    {
        return Some(n.clone());
    }
    let file = norm(file);
    sites
        .iter()
        .filter(|(_, path)| {
            let p = norm(&path.to_string_lossy());
            !p.is_empty() && file.starts_with(&format!("{p}/"))
        })
        .max_by_key(|(_, path)| path.as_os_str().len())
        .map(|(n, _)| n.clone())
}

/// The last `KEEP` dumps in `text`, newest first. A line that is not a
/// dump (cut off, or not JSON) is skipped.
pub fn read(text: &str, sites: &[(String, PathBuf)]) -> Vec<Dump> {
    let mut out: Vec<Dump> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Raw>(l).ok())
        .map(|r| Dump {
            site: site_of(&r.uri, &r.file, sites),
            file: r.file,
            line: r.line,
            time: r.time,
            html: r.html,
        })
        .collect();
    let skip = out.len().saturating_sub(KEEP);
    out.drain(..skip);
    out.reverse();
    out
}

/// The file cut to its last `KEEP` lines once it holds twice as many;
/// `None` while it is small enough.
pub fn trimmed(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= KEEP * 2 {
        return None;
    }
    let mut kept = lines[lines.len() - KEEP..].join("\n");
    kept.push('\n');
    Some(kept)
}

/// Reads the dumps file (none when it is missing), trimming it when big.
pub fn load(file: &Path, sites: &[(String, PathBuf)]) -> std::io::Result<Vec<Dump>> {
    let text = match std::fs::read(file) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    if let Some(kept) = trimmed(&text) {
        // A dump that arrives between the read and this write is lost.
        let _ = std::fs::write(file, kept);
    }
    Ok(read(&text, sites))
}

/// The last [`load`], kept while the file's size and time stay the same,
/// so the Dumps page's poll doesn't read the file again for nothing.
#[derive(Default)]
pub struct Cache {
    stamp: Option<(u64, std::time::SystemTime)>,
    sites: Vec<(String, PathBuf)>,
    dumps: Vec<Dump>,
}

impl Cache {
    pub fn load(&mut self, file: &Path, sites: &[(String, PathBuf)]) -> std::io::Result<Vec<Dump>> {
        let stamp = || {
            std::fs::metadata(file)
                .ok()
                .and_then(|m| Some((m.len(), m.modified().ok()?)))
        };
        let now = stamp();
        if now.is_some() && now == self.stamp && self.sites == sites {
            return Ok(self.dumps.clone());
        }
        let dumps = load(file, sites)?;
        // After load: it may have trimmed the file.
        self.stamp = stamp();
        self.sites = sites.to_vec();
        self.dumps = dumps.clone();
        Ok(dumps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(time: f64, file: &str, uri: &str, html: &str) -> String {
        serde_json::json!({"time": time, "file": file, "line": 7, "uri": uri, "html": html})
            .to_string()
    }

    #[test]
    fn cache_skips_reading_when_size_and_time_are_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("dumps.jsonl");
        std::fs::write(&f, line(1.0, "/a.php", "", "one") + "\n").unwrap();
        let mut cache = Cache::default();
        let first = cache.load(&f, &sites()).unwrap();
        assert_eq!(first[0].html, "one");
        // Same size, same time: not read again.
        let when = std::fs::metadata(&f).unwrap().modified().unwrap();
        std::fs::write(&f, line(1.0, "/a.php", "", "two") + "\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(when)
            .unwrap();
        assert_eq!(cache.load(&f, &sites()).unwrap()[0].html, "one");
        // A new dump changes the size.
        let more = line(1.0, "/a.php", "", "two") + "\n" + &line(2.0, "/a.php", "", "three") + "\n";
        std::fs::write(&f, more).unwrap();
        assert_eq!(cache.load(&f, &sites()).unwrap()[0].html, "three");
        // Cleared or gone: empty.
        std::fs::remove_file(&f).unwrap();
        assert!(cache.load(&f, &sites()).unwrap().is_empty());
    }

    fn sites() -> Vec<(String, PathBuf)> {
        vec![
            ("shop".into(), PathBuf::from(r"C:\Sites\shop")),
            ("api".into(), PathBuf::from(r"C:\Sites\shop\api")),
            ("blog".into(), PathBuf::from(r"C:\Sites\blog")),
        ]
    }

    #[test]
    fn reads_dumps_newest_first() {
        let text = format!(
            "{}\n{}\n",
            line(1.0, r"C:\Sites\blog\index.php", "", "<pre>a</pre>"),
            line(
                2.0,
                r"C:\Sites\shop\app\Http\X.php",
                "https://shop.bas/x",
                "<pre>b</pre>"
            ),
        );
        let d = read(&text, &sites());
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].html, "<pre>b</pre>");
        assert_eq!(d[0].site.as_deref(), Some("shop"));
        assert_eq!(d[0].line, 7);
        assert_eq!(d[0].time, 2.0);
        assert_eq!(d[1].site.as_deref(), Some("blog"));
        assert_eq!(d[1].file, r"C:\Sites\blog\index.php");
    }

    #[test]
    fn the_site_comes_from_the_host_then_the_deepest_folder() {
        let s = sites();
        assert_eq!(
            site_of("https://BLOG.bas:443/a?b", "", &s).as_deref(),
            Some("blog")
        );
        assert_eq!(
            site_of("", r"c:/sites/SHOP/api/routes/web.php", &s).as_deref(),
            Some("api")
        );
        assert_eq!(
            site_of("", r"C:\Sites\shop\routes\web.php", &s).as_deref(),
            Some("shop")
        );
        assert_eq!(
            site_of("", r"C:\Sites\shopping\x.php", &s),
            None,
            "not a prefix match"
        );
        assert_eq!(site_of("https://other.bas/", r"D:\x.php", &s), None);
        assert_eq!(
            site_of("http://localhost/", r"C:\Sites\blog\x.php", &s).as_deref(),
            Some("blog")
        );
    }

    #[test]
    fn a_bad_line_is_skipped() {
        let text = format!(
            "{}\nnot json\n{{\"time\":1}}\n{}",
            line(1.0, "a", "", "x"),
            r#"{"time": 3, "html": "cut"#
        );
        let d = read(&text, &[]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].html, "x");
        assert_eq!(d[0].site, None);
    }

    #[test]
    fn only_the_last_500_are_kept() {
        let text: String = (0..KEEP + 20)
            .map(|i| line(i as f64, "f", "", &i.to_string()) + "\n")
            .collect();
        let d = read(&text, &[]);
        assert_eq!(d.len(), KEEP);
        assert_eq!(d[0].html, (KEEP + 19).to_string());
        assert_eq!(d[KEEP - 1].html, "20");
        assert_eq!(trimmed(&text), None, "small enough");
        let big: String = (0..KEEP * 2 + 1).map(|i| format!("{i}\n")).collect();
        let kept = trimmed(&big).unwrap();
        assert_eq!(kept.lines().count(), KEEP);
        assert!(kept.starts_with(&format!("{}\n", KEEP + 1)));
        assert!(kept.ends_with(&format!("{}\n", KEEP * 2)));
    }

    #[test]
    fn a_missing_file_is_no_dumps() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(
            load(&tmp.path().join("dumps.jsonl"), &[])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn ready_needs_var_dumper_and_the_autoloader() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        assert!(!ready(&d));
        std::fs::create_dir_all(dir(&d).join("vendor/symfony/var-dumper")).unwrap();
        assert!(!ready(&d));
        std::fs::write(dir(&d).join("vendor/autoload.php"), "").unwrap();
        assert!(ready(&d));
        write_server(&d).unwrap();
        assert_eq!(std::fs::read_to_string(script(&d)).unwrap(), SERVER_PHP);
    }

    #[test]
    fn composer_installs_one_exact_version_without_scripts() {
        let a = install_args();
        assert_eq!(a[0], "require");
        assert_eq!(a[1], "symfony/var-dumper:7.4.26");
        assert!(a.contains(&"--no-scripts".to_string()));
        assert!(a.contains(&"--no-plugins".to_string()));
    }
}
