//! The tray icon: Open, the sites that are on (click = turn off), Turn
//! everything off, Quit. Closing the window only hides it.

use crate::AppState;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

const TRAY_ID: &str = "main";

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let on: Vec<String> = app
        .try_state::<AppState>()
        .map(|s| {
            s.sites
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .on
                .iter()
                .cloned()
                .collect()
        })
        .unwrap_or_default();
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
    for name in &on {
        let label = format!("Turn off {name}.bas");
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
    let mut b = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("locaDev")
        .menu(&menu(app)?)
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
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

/// Rebuilds the menu after sites changed.
pub fn refresh(app: &AppHandle) {
    if let (Some(tray), Ok(m)) = (app.tray_by_id(TRAY_ID), menu(app)) {
        let _ = tray.set_menu(Some(m));
    }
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
