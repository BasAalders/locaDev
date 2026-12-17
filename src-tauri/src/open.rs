//! Opens a site in the browser or its folder in Explorer.
//!
//! The app sits in its own Job Object, and a process it starts joins that job
//! and dies when the app quits. A browser that was not running yet would be
//! one, so the open goes through `explorer.exe` started outside the job.

use std::process::Command;

/// The command that opens `target` (an https URL or an absolute folder path).
pub fn open_command(target: &str) -> Command {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    let mut cmd = Command::new(program);
    cmd.arg(target);
    cmd
}

/// Mailpit's inbox: the one plain-http address that may be opened.
pub const MAIL_INBOX: &str = "http://127.0.0.1:8025";

/// Only an https URL, a drive path (`C:\…`), a share (`\\server\…`) or the
/// mail inbox: nothing explorer.exe could take as a switch.
fn allowed(target: &str) -> bool {
    let b = target.as_bytes();
    target == MAIL_INBOX
        || target.starts_with("https://")
        || target.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (b[2] == b'\\' || b[2] == b'/'))
}

/// Starts `cmd` outside the app's Job Object, so it outlives the app; with
/// `console`, in a console window of its own. Only for the owner's own
/// programs (browser, Explorer, terminal, PhpStorm), never a site's processes.
pub fn detached(cmd: &mut Command, console: bool) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        let flags = if console {
            CREATE_BREAKAWAY_FROM_JOB | CREATE_NEW_CONSOLE
        } else {
            CREATE_BREAKAWAY_FROM_JOB
        };
        cmd.creation_flags(flags);
    }
    #[cfg(not(windows))]
    let _ = console;
    cmd
}

/// Opens `target` outside the app's Job Object, so it outlives the app.
pub fn open(target: &str) -> Result<(), String> {
    if !allowed(target) {
        return Err(format!("cannot open {target}"));
    }
    let mut cmd = open_command(target);
    detached(&mut cmd, false);
    // explorer.exe exits with 1 even when it worked; only a failed start counts.
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot open {target}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_through_explorer_with_the_target_as_one_argument() {
        let cmd = open_command("C:\\Users\\me\\My Sites\\shop");
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["C:\\Users\\me\\My Sites\\shop"]);
        if cfg!(windows) {
            assert_eq!(cmd.get_program(), "explorer.exe");
        }
    }

    #[test]
    fn refuses_targets_that_could_be_read_as_switches() {
        assert!(open("/e,C:\\Windows").is_err());
        assert!(open("relative\\folder").is_err());
        assert!(open("http://shop.bas").is_err());
        assert!(allowed("https://shop.bas"));
        assert!(allowed("C:\\Users\\me\\shop"));
        assert!(allowed("D:/work/shop"));
        assert!(allowed("\\\\nas\\sites\\shop"));
    }

    #[test]
    fn detached_keeps_the_program_and_arguments() {
        let mut cmd = Command::new("phpstorm64.exe");
        cmd.arg("C:\\Sites\\shop");
        detached(&mut cmd, true);
        assert_eq!(cmd.get_program(), "phpstorm64.exe");
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["C:\\Sites\\shop"]);
    }

    #[test]
    fn the_mail_inbox_is_the_one_http_target() {
        assert!(allowed(MAIL_INBOX));
        assert_eq!(MAIL_INBOX, "http://127.0.0.1:8025");
        assert!(!allowed("http://127.0.0.1:8025/../x"));
        assert!(!allowed("http://127.0.0.1:80"));
        assert!(!allowed("http://127.0.0.1:8025.evil"));
    }
}
