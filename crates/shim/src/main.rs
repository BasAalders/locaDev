//! `locadev-shim`: copied to `bin\php.exe` and `bin\node.exe`. Runs the
//! real program with all arguments, passes the console through, waits, and
//! exits with its exit code (design §6.14).

mod pick;

use std::path::PathBuf;
use std::process::Command;

fn tool_name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.file_stem()?.to_string_lossy().to_ascii_lowercase())
}

fn config_file() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("shims.json"))
}

/// Ctrl+C goes to every program in the console: the shim ignores it and
/// waits, so the real program decides what Ctrl+C does.
#[cfg(windows)]
fn ignore_ctrl_c() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    // SAFETY: a null handler with TRUE only sets this process's flag to
    // ignore Ctrl+C; it takes no pointers.
    unsafe {
        SetConsoleCtrlHandler(None, 1);
    }
}

#[cfg(not(windows))]
fn ignore_ctrl_c() {}

fn run() -> Result<i32, String> {
    let tool = tool_name().ok_or("locaDev: the shim cannot tell its own name")?;
    let file = config_file().ok_or("locaDev: the shim cannot find its folder")?;
    let text = std::fs::read_to_string(&file).map_err(|e| {
        format!(
            "locaDev: cannot read {} ({e}). Start locaDev once to write it.",
            file.display()
        )
    })?;
    let cfg: pick::ShimConfig = serde_json::from_str(&text)
        .map_err(|e| format!("locaDev: {} is damaged ({e})", file.display()))?;
    let cwd = std::env::current_dir().map_err(|e| format!("locaDev: no current folder ({e})"))?;
    let launch = pick::launch(&tool, &cfg, &cwd)?;
    ignore_ctrl_c();
    let status = Command::new(&launch.exe)
        .args(std::env::args_os().skip(1))
        .envs(launch.env)
        .status()
        .map_err(|e| format!("locaDev: cannot run {}: {e}", launch.exe.display()))?;
    Ok(status.code().unwrap_or(1))
}

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
