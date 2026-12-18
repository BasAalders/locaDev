//! Runs this exe elevated as the hosts helper (`locadev --hosts-sync --data <root>`)
//! or the PATH helper (`locadev --path-system-on` / `--path-system-restore`).

use locadev_core::sites::HostsSync;
use std::path::Path;
#[cfg(windows)]
use std::sync::atomic::{AtomicIsize, Ordering};

/// The main window's handle, so Windows shows the prompt in front of it.
#[cfg(windows)]
static OWNER: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
pub fn set_owner_window(hwnd: isize) {
    OWNER.store(hwnd, Ordering::SeqCst);
}

#[cfg(windows)]
pub fn run_hosts_sync(data_root: &Path) -> HostsSync {
    let root = data_root.to_string_lossy();
    if root.contains('"') {
        return HostsSync::Failed("the data folder path contains a quote".into());
    }
    // ShellExecute takes one parameter string; the only value in it is our own
    // data folder, quoted (Windows paths cannot contain `"`).
    run_elevated(
        &format!("--hosts-sync --data \"{root}\""),
        crate::hosts_helper::explain,
    )
}

/// Runs this exe elevated with one of the helper's fixed modes, which take
/// no arguments (`--path-system-on`, `--path-system-restore`).
#[cfg(windows)]
pub fn run_helper(params: &'static str, explain: fn(i32) -> &'static str) -> HostsSync {
    run_elevated(params, explain)
}

#[cfg(not(windows))]
pub fn run_helper(_params: &'static str, _explain: fn(i32) -> &'static str) -> HostsSync {
    HostsSync::Failed("changing the system PATH is only possible on Windows".into())
}

#[cfg(windows)]
fn run_elevated(params: &str, explain: fn(i32) -> &'static str) -> HostsSync {
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
    };
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::PCWSTR;

    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return HostsSync::Failed(format!("cannot find locaDev's own program: {e}")),
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(&exe.to_string_lossy());
    let verb = wide("runas");
    let params = wide(params);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        hwnd: HWND(OWNER.load(Ordering::SeqCst) as *mut core::ffi::c_void),
        ..Default::default()
    };
    // SAFETY: `info` and the strings it points to outlive the calls; the
    // process handle is closed once.
    unsafe {
        // ShellExecuteEx may use COM; Microsoft asks callers to initialise it.
        // This runs on a worker thread, so set it up here and undo it below.
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let _com_guard = Guard(com.is_ok());
        if let Err(e) = ShellExecuteExW(&mut info) {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                return HostsSync::Declined;
            }
            return HostsSync::Failed(e.message());
        }
        if info.hProcess.is_invalid() {
            return HostsSync::Failed("Windows did not start locaDev's helper".into());
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        match got {
            Ok(()) if code == 0 => HostsSync::Done,
            Ok(()) => HostsSync::Failed(format!("{} (code {code})", explain(code as i32))),
            Err(e) => HostsSync::Failed(e.message()),
        }
    }
}

/// Undoes a successful CoInitializeEx when the call ends.
#[cfg(windows)]
struct Guard(bool);

#[cfg(windows)]
impl Drop for Guard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: pairs with the successful CoInitializeEx on this thread.
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

#[cfg(not(windows))]
pub fn run_hosts_sync(_data_root: &Path) -> HostsSync {
    HostsSync::Failed("changing the hosts file is only possible on Windows".into())
}
