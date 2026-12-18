//! `locadev --path-system-on` and `locadev --path-system-restore`: the
//! elevated helper's PATH modes (design §6.14). They take no arguments, read
//! no file, and work out the change themselves: the conflicting folders from
//! the system PATH, and the backup from `HKLM\SOFTWARE\locaDev`, which only
//! admins can write.

use crate::sys::env_path;
use locadev_core::pathswitch::{RegValue, scan, split, system_path_without};
use std::path::Path;

pub const EXIT_OK: i32 = 0;
pub const EXIT_BAD_MODE: i32 = 2;
pub const EXIT_REGISTRY: i32 = 3;
pub const EXIT_NO_BACKUP: i32 = 4;

pub const SYSTEM_ON: &str = "--path-system-on";
pub const SYSTEM_RESTORE: &str = "--path-system-restore";

/// What an exit code means, for the (unelevated) app's message.
pub fn explain(code: i32) -> &'static str {
    match code {
        EXIT_BAD_MODE => "the PATH helper was started the wrong way",
        EXIT_REGISTRY => "the system PATH could not be read or written in the registry",
        EXIT_NO_BACKUP => "there is no saved system PATH to put back",
        _ => "the PATH helper stopped unexpectedly",
    }
}

/// The new system PATH: without the folders that hold PHP, Composer or Node.
pub fn system_without_tools(system: &RegValue) -> RegValue {
    let old = system.value.clone().unwrap_or_default();
    let var = |n: &str| std::env::var(n).ok();
    let remove: Vec<String> = scan(&[], &split(&old), &var, Path::new(""))
        .into_iter()
        .map(|f| f.entry)
        .collect();
    RegValue {
        value: system
            .value
            .as_ref()
            .map(|v| system_path_without(v, &remove)),
        expand: system.expand,
    }
}

fn system_on() -> i32 {
    let run = || -> std::io::Result<()> {
        let current = env_path::read_system()?;
        // Only the first fix saves a backup: Restore puts back the PATH
        // from before locaDev changed anything.
        if !env_path::backup_exists()? {
            env_path::save_system_backup(&current)?;
        }
        let new = system_without_tools(&current);
        if new != current {
            env_path::write_system(&new)?;
        }
        Ok(())
    };
    match run() {
        Ok(()) => {
            env_path::broadcast();
            EXIT_OK
        }
        Err(_) => EXIT_REGISTRY,
    }
}

fn system_restore() -> i32 {
    match env_path::take_system_backup() {
        Ok(Some(v)) => match env_path::write_system(&v) {
            Ok(()) => {
                env_path::broadcast();
                EXIT_OK
            }
            Err(_) => {
                // Keep the backup, so Restore can be tried again.
                let _ = env_path::save_system_backup(&v);
                EXIT_REGISTRY
            }
        },
        Ok(None) => EXIT_NO_BACKUP,
        Err(_) => EXIT_REGISTRY,
    }
}

/// The process exit code. `args` are the arguments after the program name.
pub fn main(args: &[String]) -> i32 {
    match args {
        [mode] if mode == SYSTEM_ON => system_on(),
        [mode] if mode == SYSTEM_RESTORE => system_restore(),
        _ => EXIT_BAD_MODE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn bad_mode_is_exit_2() {
        assert_eq!(main(&a(&[])), EXIT_BAD_MODE);
        assert_eq!(main(&a(&["--path-system-off"])), EXIT_BAD_MODE);
        assert_eq!(
            main(&a(&[SYSTEM_ON, "C:\\x"])),
            EXIT_BAD_MODE,
            "no arguments"
        );
    }

    #[test]
    fn explain_names_each_code() {
        assert!(explain(EXIT_BAD_MODE).contains("wrong way"));
        assert!(explain(EXIT_REGISTRY).contains("registry"));
        assert!(explain(EXIT_NO_BACKUP).contains("no saved"));
        assert!(explain(99).contains("unexpectedly"));
    }

    #[test]
    fn system_without_tools_drops_tool_folders_only() {
        let tmp = tempfile::tempdir().unwrap();
        let php = tmp.path().join("php");
        let git = tmp.path().join("git");
        std::fs::create_dir_all(&php).unwrap();
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(php.join("php.exe"), "").unwrap();
        std::fs::write(git.join("git.exe"), "").unwrap();
        let old = format!("{};{}", php.display(), git.display());
        let new = system_without_tools(&RegValue {
            value: Some(old),
            expand: false,
        });
        assert_eq!(new.value.unwrap(), git.display().to_string());
        assert!(!new.expand);
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_the_registry_modes_fail_cleanly() {
        assert_eq!(main(&a(&[SYSTEM_ON])), EXIT_REGISTRY);
        assert_eq!(main(&a(&[SYSTEM_RESTORE])), EXIT_REGISTRY);
    }
}
