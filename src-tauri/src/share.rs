//! Share to phone, the app side: waiting for cloudflared's link, the share
//! commands, and what the window is shown of a share.

use crate::AppState;
use crate::effects::last_lines;
use locadev_core::gate::Work;
use locadev_core::share::{qr_svg, tunnel_url};
use locadev_core::sites::ShareState;
use locadev_core::supervisor::ProcState;
use serde::Serialize;
use std::path::Path;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// How long Cloudflare may take to hand out a link.
pub const LINK_TIMEOUT: Duration = Duration::from_secs(30);

/// A share as the window sees it.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct ShareView {
    /// "starting", "on" or "stopped" (the tunnel process is gone).
    pub state: &'static str,
    pub url: Option<String>,
    /// Only on the details page.
    pub qr_svg: Option<String>,
    /// The site's Vite is proxied.
    pub vite: bool,
    /// Vite runs now but the share started without it: Share again to get styles.
    pub vite_changed: bool,
    /// Why sharing stopped: cloudflared's last lines.
    pub error: Option<String>,
}

/// Waits for the link in cloudflared's log, polling every 200 ms. Gives up
/// when cloudflared exits (`alive` is false) or after `timeout`.
pub fn wait_for_link(
    log: &Path,
    alive: impl Fn() -> bool,
    timeout: Duration,
) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    let read = || {
        let bytes = std::fs::read(log).unwrap_or_default();
        tunnel_url(&String::from_utf8_lossy(&bytes))
    };
    loop {
        if let Some(url) = read() {
            return Ok(url);
        }
        if !alive() {
            // It may have logged the link just before it exited.
            return read().ok_or_else(|| {
                format!(
                    "cloudflared stopped before Cloudflare gave a link. Is the internet reachable?\n{}",
                    last_lines(log, 10).join("\n")
                )
            });
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "Cloudflare gave no link within {} s. Is the internet reachable?\n{}",
                timeout.as_secs_f32().round(),
                last_lines(log, 10).join("\n")
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// `vite_now`: the Vite port `public/hot` names right now.
pub fn share_view(
    state: &ShareState,
    alive: bool,
    log: &Path,
    vite_now: Option<u16>,
    with_qr: bool,
) -> ShareView {
    match state {
        ShareState::Starting { .. } => ShareView {
            state: "starting",
            url: None,
            qr_svg: None,
            vite: false,
            vite_changed: false,
            error: None,
        },
        ShareState::On { url, vite, .. } => {
            let live = alive;
            ShareView {
                state: if live { "on" } else { "stopped" },
                url: Some(url.clone()),
                qr_svg: (live && with_qr).then(|| qr_svg(url)),
                vite: *vite,
                vite_changed: live && !*vite && vite_now.is_some(),
                error: (!live).then(|| last_lines(log, 10).join("\n")),
            }
        }
    }
}

/// The share of `name` as the window sees it, if it has one.
pub fn view_of(
    sites: &locadev_core::sites::Sites<crate::effects::RealEffects>,
    name: &str,
    with_qr: bool,
) -> Option<ShareView> {
    let state = sites.shares.get(name)?;
    let site = sites.cfg.site(name)?;
    let vite_now = std::fs::read_to_string(site.path.join("public").join("hot"))
        .ok()
        .and_then(|hot| locadev_core::share::vite_origin(&hot, name));
    Some(share_view(
        state,
        tunnel_alive(sites, name),
        &sites.dirs.site_logs(name).join("share.log"),
        vite_now,
        with_qr,
    ))
}

fn tunnel_alive(
    sites: &locadev_core::sites::Sites<crate::effects::RealEffects>,
    name: &str,
) -> bool {
    let proc = format!("share:{name}");
    sites
        .effects
        .sup
        .status()
        .iter()
        .any(|p| p.name == proc && matches!(p.state, ProcState::Running { .. }))
}

fn changed(app: &AppHandle) {
    crate::tray::refresh(app);
    let _ = app.emit("sites-changed", ());
}

/// Share: start the tunnel (turning the site on if needed), wait for the
/// link without holding the sites lock, then load the share server.
#[tauri::command]
pub async fn share_site(app: AppHandle, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if state.gate.current() == Some(Work::Update) {
            return Err("locaDev is installing an update. Share after it has restarted.".into());
        }
        let (log, attempt) = {
            let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            // Share again after the tunnel died: clear the dead share first.
            if sites.shares.contains_key(&name) && !tunnel_alive(&sites, &name) {
                let _ = sites.stop_share(&name);
            }
            let ticket = sites.begin_share(&name).map_err(|e| e.to_string())?;
            (
                sites.dirs.site_logs(&name).join("share.log"),
                ticket.attempt,
            )
        };
        changed(&app);
        let alive = || match state.sites.try_lock() {
            Ok(sites) => tunnel_alive(&sites, &name),
            // Busy (another change runs): ask again at the next poll.
            Err(_) => true,
        };
        let link = wait_for_link(&log, alive, LINK_TIMEOUT);
        // A share stopped or replaced meanwhile ends quietly.
        let r = state
            .sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .end_wait(&name, attempt, link)
            .map_err(|e| e.to_string());
        changed(&app);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn stop_share(app: AppHandle, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r = app
            .state::<AppState>()
            .sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .stop_share(&name)
            .map_err(|e| e.to_string());
        changed(&app);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The first Share says once that anyone with the link can open the site.
#[tauri::command]
pub async fn share_notice_needed(app: AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        !app.state::<AppState>()
            .sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cfg
            .settings
            .share_notice_shown
    })
    .await
    .unwrap_or(true)
}

#[tauri::command]
pub async fn share_notice_seen(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        sites.cfg.settings.share_notice_shown = true;
        sites
            .cfg
            .save(&sites.dirs.config_file())
            .map_err(|e| format!("could not save the settings: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const BOX: &str = "2026-12-18T10:00:01Z INF |  https://brave-lion-x7.trycloudflare.com    |\n";

    #[test]
    fn waiting_finds_the_link_once_cloudflared_logs_it() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("share.log");
        std::fs::write(
            &log,
            "INF Requesting new quick Tunnel on trycloudflare.com...\n",
        )
        .unwrap();
        let writer = {
            let log = log.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
                f.write_all(BOX.as_bytes()).unwrap();
            })
        };
        let start = Instant::now();
        let url = wait_for_link(&log, || true, Duration::from_secs(5)).unwrap();
        writer.join().unwrap();
        assert_eq!(url, "https://brave-lion-x7.trycloudflare.com");
        assert!(start.elapsed() >= Duration::from_millis(300));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn waiting_gives_up_when_cloudflared_exits() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("share.log");
        std::fs::write(
            &log,
            "ERR failed to request quick Tunnel: dial tcp: lookup api.trycloudflare.com: no such host\n",
        )
        .unwrap();
        let start = Instant::now();
        let err = wait_for_link(&log, || false, Duration::from_secs(30)).unwrap_err();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(err.contains("Is the internet reachable?"), "{err}");
        assert!(err.contains("no such host"), "{err}");
    }

    #[test]
    fn waiting_gives_up_after_the_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("share.log");
        std::fs::write(
            &log,
            "INF Requesting new quick Tunnel on trycloudflare.com...\n",
        )
        .unwrap();
        let start = Instant::now();
        let err = wait_for_link(&log, || true, Duration::from_millis(500)).unwrap_err();
        assert!(start.elapsed() >= Duration::from_millis(500));
        assert!(err.contains("Cloudflare gave no link within"), "{err}");
        assert!(err.contains("Requesting new quick Tunnel"), "{err}");
    }

    #[test]
    fn a_missing_log_is_waited_for_too() {
        let dir = tempfile::tempdir().unwrap();
        let err = wait_for_link(
            &dir.path().join("none.log"),
            || true,
            Duration::from_millis(300),
        )
        .unwrap_err();
        assert!(err.contains("Cloudflare gave no link within"), "{err}");
    }

    fn on(vite: bool) -> ShareState {
        ShareState::On {
            port: 47900,
            url: "https://brave-lion-x7.trycloudflare.com".into(),
            vite,
        }
    }

    #[test]
    fn share_view_of_a_dead_tunnel_is_stopped_with_its_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("share.log");
        let lines: String = (1..=15).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&log, lines).unwrap();
        let v = share_view(&on(false), false, &log, None, true);
        assert_eq!(v.state, "stopped");
        let err = v.error.unwrap();
        assert!(err.contains("line 15") && err.contains("line 6"), "{err}");
        assert!(!err.contains("line 5\n"), "only the last 10 lines: {err}");
        assert_eq!(v.qr_svg, None, "a dead link gets no QR");
    }

    #[test]
    fn share_view_of_a_live_share() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("share.log");
        let v = share_view(&on(true), true, &log, Some(5174), true);
        assert_eq!(v.state, "on");
        assert_eq!(
            v.url.as_deref(),
            Some("https://brave-lion-x7.trycloudflare.com")
        );
        assert!(v.qr_svg.unwrap().contains("</svg>"));
        assert!(v.vite && !v.vite_changed && v.error.is_none());
        // The list gets no QR.
        assert_eq!(share_view(&on(true), true, &log, None, false).qr_svg, None);
        // Vite started after sharing began.
        assert!(share_view(&on(false), true, &log, Some(5173), false).vite_changed);
        assert!(!share_view(&on(false), true, &log, None, false).vite_changed);
        let s = share_view(
            &ShareState::Starting {
                port: 47900,
                attempt: 1,
            },
            true,
            &log,
            None,
            true,
        );
        assert_eq!((s.state, s.url, s.qr_svg), ("starting", None, None));
    }
}
