// No console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // The elevated hosts helper: no window, no single-instance check.
    if args.get(1).map(String::as_str) == Some("--hosts-sync") {
        std::process::exit(locadev_lib::hosts_helper::main(&args[2..]));
    }
    locadev_lib::run()
}
