// No console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // The elevated hosts helper: no window, no single-instance check.
    if args.get(1).map(String::as_str) == Some("--hosts-sync") {
        std::process::exit(locadev_lib::hosts_helper::main(&args[2..]));
    }
    // The elevated PATH helper's modes: no arguments, no window.
    if matches!(
        args.get(1).map(String::as_str),
        Some("--path-system-on" | "--path-system-restore")
    ) {
        std::process::exit(locadev_lib::path_helper::main(&args[1..]));
    }
    // After a self-update: wait for the old version to exit first, or the
    // single-instance check would hand over to it and quit.
    if args.iter().any(|a| a == "--after-update") {
        locadev_lib::update::AFTER_UPDATE.store(true, std::sync::atomic::Ordering::SeqCst);
        locadev_lib::update::wait_for_pid(&args);
    }
    locadev_lib::run()
}
