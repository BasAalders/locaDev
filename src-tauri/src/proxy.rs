//! Proxy sites (M7 design, feature 6): New site → Proxy and the details
//! page's port editor.

use crate::commands::{read_sites, with_sites};
use locadev_core::config::Site;
use locadev_core::names::unique_name;
use locadev_core::sites::Sites;
use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ProxyTarget {
    pub name: String,
    pub url: String,
}

/// locaDev's own ports, which a Proxy may not point at. `except`: the site
/// being changed (its own stored port is not a clash).
pub fn own_ports<E: locadev_core::sites::Effects>(
    sites: &Sites<E>,
    except: Option<&str>,
) -> Vec<(u16, String)> {
    let installed = crate::php::installed_php(&sites.dirs);
    let others: Vec<Site> = sites
        .cfg
        .sites
        .iter()
        .filter(|s| Some(s.name.as_str()) != except)
        .cloned()
        .collect();
    locadev_core::ports::own_ports(&installed, sites.cfg.settings.control_port, &others)
}

/// The name check for New site → Proxy: cleaned and not taken.
#[tauri::command]
pub async fn proxy_check(app: AppHandle, name: String) -> Result<ProxyTarget, String> {
    read_sites(app, move |_, sites| {
        let name = unique_name(&sites.cfg, &name).map_err(|e| e.to_string())?;
        Ok(ProxyTarget {
            url: format!("https://{name}.bas"),
            name,
        })
    })
    .await
}

/// Adds the Proxy site and turns it on. Returns its name.
#[tauri::command]
pub async fn add_proxy_site(app: AppHandle, name: String, port: u32) -> Result<String, String> {
    with_sites(app, move |sites| {
        let own = own_ports(sites, None);
        sites
            .add_proxy(&name, port, &own)
            .map(|s| s.name)
            .map_err(|e| e.to_string())
    })
    .await
}

/// The details page's port editor.
#[tauri::command]
pub async fn set_proxy_port(app: AppHandle, name: String, port: u32) -> Result<(), String> {
    with_sites(app, move |sites| {
        let own = own_ports(sites, Some(&name));
        sites
            .set_proxy_port(&name, port, &own)
            .map_err(|e| e.to_string())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_target_serializes_for_the_window() {
        let t = ProxyTarget {
            name: "api".into(),
            url: "https://api.bas".into(),
        };
        assert_eq!(
            serde_json::to_value(t).unwrap(),
            serde_json::json!({ "name": "api", "url": "https://api.bas" })
        );
    }
}
