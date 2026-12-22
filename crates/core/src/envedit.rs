//! The `.env` editor (M7 §9): open with a fingerprint, save atomically after
//! a backup, and refuse to save over a file that changed on disk since it
//! was opened.

use crate::paths::DataDirs;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvOpen {
    pub exists: bool,
    pub text: String,
    /// Fingerprint of the file as opened; Save sends it back.
    pub hash: String,
    /// No `.env`, but a `.env.example` to make one from.
    pub example: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EnvError {
    #[error(".env changed outside locaDev since it was opened")]
    Changed,
    #[error("{0}")]
    Other(String),
}

/// The fingerprint of a missing file.
const MISSING: &str = "missing";

pub fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn read(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

/// The text of an env file; one that is not UTF-8 is refused, because saving
/// it from the editor would replace the characters it can't show.
fn text_of(bytes: &[u8], file: &str) -> Result<String, EnvError> {
    std::str::from_utf8(bytes)
        .map(str::to_string)
        .map_err(|_| {
            EnvError::Other(format!(
                "{file} is not saved as UTF-8, so locaDev can't edit it without damaging some characters. Open it in PhpStorm and save it as UTF-8."
            ))
        })
}

/// Copies `old` to `<site>-<stamp>.env`, or `-2`, `-3`… when there is one
/// already: a backup is never written over.
fn back_up(dir: &Path, site: &str, stamp: &str, old: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let mut n = 1;
    loop {
        let name = match n {
            1 => format!("{site}-{stamp}.env"),
            n => format!("{site}-{stamp}-{n}.env"),
        };
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name));
        match file {
            Ok(mut f) => return f.write_all(old),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The project's `.env` as it is now.
pub fn open(folder: &Path) -> Result<EnvOpen, EnvError> {
    let env = read(&folder.join(".env"));
    Ok(EnvOpen {
        exists: env.is_some(),
        text: env
            .as_deref()
            .map(|b| text_of(b, ".env"))
            .transpose()?
            .unwrap_or_default(),
        hash: env
            .as_deref()
            .map(fingerprint)
            .unwrap_or_else(|| MISSING.into()),
        example: env.is_none() && folder.join(".env.example").is_file(),
    })
}

/// Writes `text` to the project's `.env` when the file is still what was
/// opened (`opened_hash`): the old file is copied to
/// `env-backups\<site>-<stamp>.env` first, then the new text is written to
/// a temporary file and renamed over `.env`. Keeps `\r\n` line ends when
/// the old file had them. Returns the new fingerprint.
pub fn save(
    dirs: &DataDirs,
    site: &str,
    folder: &Path,
    text: &str,
    opened_hash: &str,
    stamp: &str,
) -> Result<String, EnvError> {
    let path = folder.join(".env");
    let old = read(&path);
    let now = old
        .as_deref()
        .map(fingerprint)
        .unwrap_or_else(|| MISSING.into());
    if now != opened_hash {
        return Err(EnvError::Changed);
    }
    let other = |what: &str, e: std::io::Error| EnvError::Other(format!("{what}: {e}"));
    if let Some(old) = &old {
        text_of(old, ".env")?;
        back_up(&dirs.env_backups(), site, stamp, old)
            .map_err(|e| other("cannot back up .env", e))?;
    }
    let crlf = old
        .as_deref()
        .is_some_and(|b| b.windows(2).any(|w| w == b"\r\n"));
    let body = if crlf {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_string()
    };
    let tmp = folder.join(".env.locadev-tmp");
    std::fs::write(&tmp, body.as_bytes()).map_err(|e| other("cannot write .env", e))?;
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(other("cannot write .env", e));
    }
    Ok(fingerprint(body.as_bytes()))
}

/// Copies `.env.example` to `.env`; never over an existing `.env`.
pub fn create_from_example(folder: &Path) -> Result<EnvOpen, EnvError> {
    let example = read(&folder.join(".env.example"))
        .ok_or_else(|| EnvError::Other("This project has no .env.example.".into()))?;
    text_of(&example, ".env.example")?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(folder.join(".env"));
    let mut file = match file {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(EnvError::Other("This project already has a .env.".into()));
        }
        Err(e) => return Err(EnvError::Other(format!("cannot make .env: {e}"))),
    };
    use std::io::Write;
    file.write_all(&example)
        .map_err(|e| EnvError::Other(format!("cannot write .env: {e}")))?;
    drop(file);
    open(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn setup() -> (tempfile::TempDir, DataDirs, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path().join("data"));
        let site = tmp.path().join("shop");
        std::fs::create_dir_all(&site).unwrap();
        (tmp, dirs, site)
    }

    #[test]
    fn open_reads_the_file_and_its_fingerprint() {
        let (_t, _d, site) = setup();
        let o = open(&site).unwrap();
        assert!(!o.exists && !o.example && o.text.is_empty());
        std::fs::write(site.join(".env.example"), "APP_NAME=x\n").unwrap();
        assert!(open(&site).unwrap().example);
        std::fs::write(site.join(".env"), "APP_NAME=shop\n").unwrap();
        let o = open(&site).unwrap();
        assert!(o.exists && !o.example);
        assert_eq!(o.text, "APP_NAME=shop\n");
        assert_eq!(o.hash, fingerprint(b"APP_NAME=shop\n"));
        assert_ne!(o.hash, fingerprint(b"APP_NAME=shop"));
    }

    #[test]
    fn save_backs_up_the_old_file_then_writes_the_new_one() {
        let (_t, dirs, site) = setup();
        std::fs::write(site.join(".env"), "A=1\n").unwrap();
        let o = open(&site).unwrap();
        let new_hash = save(&dirs, "shop", &site, "A=2\n", &o.hash, "20261221-130509").unwrap();
        assert_eq!(std::fs::read_to_string(site.join(".env")).unwrap(), "A=2\n");
        assert_eq!(new_hash, fingerprint(b"A=2\n"));
        let backup = dirs.env_backups().join("shop-20261221-130509.env");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "A=1\n");
        // No temporary file is left in the project.
        let names: Vec<_> = std::fs::read_dir(&site)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [".env"]);
    }

    #[test]
    fn save_refuses_a_file_that_changed_since_it_was_opened() {
        let (_t, dirs, site) = setup();
        std::fs::write(site.join(".env"), "A=1\n").unwrap();
        let o = open(&site).unwrap();
        std::fs::write(site.join(".env"), "A=1\nB=from-phpstorm\n").unwrap();
        let e = save(&dirs, "shop", &site, "A=2\n", &o.hash, "20261221-130509").unwrap_err();
        assert_eq!(e, EnvError::Changed);
        assert_eq!(
            std::fs::read_to_string(site.join(".env")).unwrap(),
            "A=1\nB=from-phpstorm\n"
        );
        assert!(!dirs.env_backups().exists());
        // A file deleted since it was opened is a change too.
        std::fs::remove_file(site.join(".env")).unwrap();
        let o2 = open(&std::path::PathBuf::from("/no/such")).unwrap();
        assert_eq!(
            save(&dirs, "shop", &site, "A=2\n", &o.hash, "s").unwrap_err(),
            EnvError::Changed
        );
        assert_ne!(o2.hash, o.hash);
    }

    #[test]
    fn save_keeps_windows_line_ends() {
        let (_t, dirs, site) = setup();
        std::fs::write(site.join(".env"), "A=1\r\nB=2\r\n").unwrap();
        let o = open(&site).unwrap();
        save(&dirs, "shop", &site, "A=1\nB=3\n", &o.hash, "s1").unwrap();
        assert_eq!(
            std::fs::read_to_string(site.join(".env")).unwrap(),
            "A=1\r\nB=3\r\n"
        );
        // Text that already has \r\n is not doubled.
        let o = open(&site).unwrap();
        save(&dirs, "shop", &site, "A=1\r\nB=4\r\n", &o.hash, "s2").unwrap();
        assert_eq!(
            std::fs::read_to_string(site.join(".env")).unwrap(),
            "A=1\r\nB=4\r\n"
        );
    }

    #[test]
    fn create_copies_env_example_once() {
        let (_t, _d, site) = setup();
        assert_eq!(
            create_from_example(&site).unwrap_err(),
            EnvError::Other("This project has no .env.example.".into())
        );
        std::fs::write(site.join(".env.example"), "APP_NAME=Laravel\n").unwrap();
        let o = create_from_example(&site).unwrap();
        assert!(o.exists);
        assert_eq!(o.text, "APP_NAME=Laravel\n");
        assert_eq!(
            std::fs::read_to_string(site.join(".env")).unwrap(),
            "APP_NAME=Laravel\n"
        );
        std::fs::write(site.join(".env"), "MINE=1\n").unwrap();
        assert_eq!(
            create_from_example(&site).unwrap_err(),
            EnvError::Other("This project already has a .env.".into())
        );
        assert_eq!(
            std::fs::read_to_string(site.join(".env")).unwrap(),
            "MINE=1\n"
        );
    }

    #[test]
    fn two_saves_in_the_same_second_keep_both_backups() {
        let (_t, dirs, site) = setup();
        std::fs::write(site.join(".env"), "A=1\n").unwrap();
        let h = open(&site).unwrap().hash;
        let h = save(&dirs, "shop", &site, "A=2\n", &h, "s").unwrap();
        save(&dirs, "shop", &site, "A=3\n", &h, "s").unwrap();
        let read = |n: &str| std::fs::read_to_string(dirs.env_backups().join(n)).unwrap();
        assert_eq!(read("shop-s.env"), "A=1\n");
        assert_eq!(read("shop-s-2.env"), "A=2\n");
    }

    #[test]
    fn a_file_that_is_not_utf8_is_not_opened_or_changed() {
        let (_t, dirs, site) = setup();
        let latin1 = b"APP_NAME=Caf\xe9\n";
        std::fs::write(site.join(".env"), latin1).unwrap();
        let e = open(&site).unwrap_err();
        assert!(e.to_string().contains("UTF-8"), "{e}");
        let hash = fingerprint(latin1);
        assert!(save(&dirs, "shop", &site, "APP_NAME=x\n", &hash, "s").is_err());
        assert_eq!(std::fs::read(site.join(".env")).unwrap(), latin1);
    }

    #[test]
    fn an_example_that_is_not_utf8_makes_no_env() {
        let (_t, _d, site) = setup();
        std::fs::write(site.join(".env.example"), b"A=\xe9\n").unwrap();
        assert!(create_from_example(&site).is_err());
        assert!(!site.join(".env").exists());
    }
}
