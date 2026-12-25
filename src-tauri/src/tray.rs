//! The tray icon: Open, the sites that are on (click = turn off), Turn
//! everything off, Quit. Closing the window only hides it.

use crate::AppState;
use locadev_core::gate::Work;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

const TRAY_ID: &str = "main";

/// The sites that are on, each with whether it is shared.
fn on_names(app: &AppHandle) -> Vec<(String, bool)> {
    app.try_state::<AppState>()
        .map(|s| {
            let sites = s.sites.lock().unwrap_or_else(|p| p.into_inner());
            sites
                .on
                .iter()
                .map(|n| (n.clone(), sites.shares.contains_key(n)))
                .collect()
        })
        .unwrap_or_default()
}

/// "Turn off shop.bas", or "Turn off shop.bas (shared)".
fn off_label(name: &str, shared: bool) -> String {
    if shared {
        format!("Turn off {name}.bas (shared)")
    } else {
        format!("Turn off {name}.bas")
    }
}

/// The tray's hover text: how many sites are on.
fn tooltip(on: usize) -> String {
    match on {
        0 => "locaDev · no sites on".into(),
        1 => "locaDev · 1 site on".into(),
        n => format!("locaDev · {n} sites on"),
    }
}

/// The plain icon when nothing is on; with a green dot when something is.
fn icon(app: &AppHandle, on: usize) -> Option<Image<'static>> {
    if on == 0 {
        return app.default_window_icon().map(|i| i.clone().to_owned());
    }
    Image::from_bytes(include_bytes!("../icons/tray-on.png")).ok()
}

fn menu(app: &AppHandle, on: &[(String, bool)]) -> tauri::Result<Menu<Wry>> {
    let m = Menu::new(app)?;
    m.append(&MenuItem::with_id(
        app,
        "open",
        "Open locaDev",
        true,
        None::<&str>,
    )?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    if on.is_empty() {
        m.append(&MenuItem::with_id(
            app,
            "none",
            "No sites are on",
            false,
            None::<&str>,
        )?)?;
    }
    for (name, shared) in on {
        let label = off_label(name, *shared);
        m.append(&MenuItem::with_id(
            app,
            format!("off:{name}"),
            label,
            true,
            None::<&str>,
        )?)?;
    }
    m.append(&MenuItem::with_id(
        app,
        "all-off",
        "Turn everything off",
        !on.is_empty(),
        None::<&str>,
    )?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(
        app,
        "quit",
        "Quit locaDev",
        true,
        None::<&str>,
    )?)?;
    Ok(m)
}

pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let on = on_names(app);
    let mut b = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip(on.len()))
        .menu(&menu(app, &on)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(i) = icon(app, on.len()) {
        b = b.icon(i);
    }
    b.build(app)?;
    Ok(())
}

/// Rebuilds the menu after sites changed.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let on = on_names(app);
    if let Ok(m) = menu(app, &on) {
        let _ = tray.set_menu(Some(m));
    }
    let _ = tray.set_tooltip(Some(tooltip(on.len())));
    let _ = tray.set_icon(icon(app, on.len()));
}

/// Turns `names` off, or every site that is on for `None`. On its own thread:
/// the menu handler runs on the main thread and the lock can be busy.
fn turn_off(app: &AppHandle, names: Option<Vec<String>>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let names = names.unwrap_or_else(|| {
            let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            sites.on.iter().cloned().collect()
        });
        for name in names {
            let r = state
                .sites
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .set_on(&name, false);
            state.commands.after_switch(&name, false, &r);
            if let Err(e) = r {
                let _ = app.emit("site-error", e.to_string());
            }
        }
        refresh(&app);
        let _ = app.emit("sites-changed", ());
    });
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open" => show_window(app),
        "quit" => {
            // Half a restore must not be left behind.
            if app.state::<AppState>().gate.current() == Some(Work::Backup) {
                show_window(app);
                let _ = app.emit(
                    "site-error",
                    "A site is being backed up or restored. Quit when it is done.",
                );
                return;
            }
            // RunEvent::Exit stops every process (lib.rs).
            app.exit(0);
        }
        "all-off" => turn_off(app, None),
        other => {
            if let Some(name) = other.strip_prefix("off:") {
                turn_off(app, Some(vec![name.to_string()]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_shows_whether_sites_are_on() {
        assert_eq!(tooltip(0), "locaDev · no sites on");
        assert_eq!(tooltip(1), "locaDev · 1 site on");
        assert_eq!(tooltip(3), "locaDev · 3 sites on");
    }

    #[test]
    fn a_shared_site_says_so_in_the_tray() {
        assert_eq!(off_label("shop", false), "Turn off shop.bas");
        assert_eq!(off_label("shop", true), "Turn off shop.bas (shared)");
    }
}
