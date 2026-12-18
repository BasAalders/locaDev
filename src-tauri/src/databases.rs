//! The Databases page's commands (§5.5, §6.13). Every data command first checks,
//! under the sites lock, that locaDev's own MariaDB is running, then lets go of
//! the lock and talks to it on a fresh connection. So another MySQL on the same
//! port is never shown or edited.

use crate::AppState;
use crate::commands::{read_sites, with_sites};
use locadev_core::db::{DbError, RowsQuery};
use locadev_core::dbclient::{Db, RowsPage, TableSummary};
use locadev_core::services::{self, Service, proc_name};
use locadev_core::sites::Holder;
use locadev_core::supervisor::{ProcState, ProcStatus};
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// Ok only while locaDev's own MariaDB process is running.
pub fn require_mariadb(status: &[ProcStatus]) -> Result<(), String> {
    let name = proc_name(Service::MariaDb);
    if status
        .iter()
        .any(|p| p.name == name && matches!(p.state, ProcState::Running { .. }))
    {
        Ok(())
    } else {
        Err("MariaDB is off. Start it on this page.".into())
    }
}

#[derive(Serialize)]
pub struct DbStatus {
    /// "on", "off", or "missing" (MariaDB was never set up).
    pub state: &'static str,
    /// Whether this page holds MariaDB (it started it).
    pub held: bool,
}

#[tauri::command]
pub async fn db_status(app: AppHandle) -> DbStatus {
    read_sites(app, |_, sites| {
        let installed = services::spec(&sites.dirs, Service::MariaDb).exe.is_file();
        let on = require_mariadb(&sites.effects.sup.status()).is_ok();
        DbStatus {
            state: match (installed, on) {
                (_, true) => "on",
                (false, false) => "missing",
                (true, false) => "off",
            },
            held: sites.is_held(Service::MariaDb, Holder::Databases),
        }
    })
    .await
}

/// Starts MariaDB for the Databases page and holds it until `db_leave`.
#[tauri::command]
pub async fn db_start(app: AppHandle) -> Result<(), String> {
    with_sites(app, |sites| {
        // A hold whose MariaDB has crashed: let go, so holding starts it again.
        if require_mariadb(&sites.effects.sup.status()).is_err() {
            sites.release(Service::MariaDb, Holder::Databases);
        }
        sites.hold(Service::MariaDb, Holder::Databases)
    })
    .await
}

/// The owner left the Databases page: MariaDB stops unless something else needs it.
#[tauri::command]
pub async fn db_leave(app: AppHandle) {
    with_sites(app, |sites| {
        sites.release(Service::MariaDb, Holder::Databases)
    })
    .await
}

/// Checks locaDev's MariaDB is running (holding the lock only for that), then
/// runs `f` on a fresh connection to it. The connection checks the server's
/// data folder, so another server that took the port meanwhile is refused.
async fn with_db<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut Db) -> Result<T, DbError> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let datadir = {
            let state = app.state::<AppState>();
            let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            require_mariadb(&sites.effects.sup.status())?;
            sites.dirs.data().join("mariadb")
        };
        let mut db = Db::connect_own(services::ports(Service::MariaDb)[0], &datadir)
            .map_err(|e| e.to_string())?;
        f(&mut db).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn db_databases(app: AppHandle) -> Result<Vec<String>, String> {
    with_db(app, |db| db.databases()).await
}

#[tauri::command]
pub async fn db_tables(app: AppHandle, db: String) -> Result<Vec<TableSummary>, String> {
    with_db(app, move |c| c.tables(&db)).await
}

#[tauri::command]
pub async fn db_rows(
    app: AppHandle,
    db: String,
    table: String,
    query: RowsQuery,
) -> Result<RowsPage, String> {
    with_db(app, move |c| c.rows(&db, &table, &query)).await
}

#[tauri::command]
pub async fn db_update(
    app: AppHandle,
    db: String,
    table: String,
    key: Vec<(String, String)>,
    column: String,
    value: Option<String>,
) -> Result<(), String> {
    with_db(app, move |c| {
        c.update_cell(&db, &table, &key, &column, value)
    })
    .await
}

#[tauri::command]
pub async fn db_insert(
    app: AppHandle,
    db: String,
    table: String,
    values: Vec<(String, Option<String>)>,
) -> Result<(), String> {
    with_db(app, move |c| c.insert_row(&db, &table, &values)).await
}

#[tauri::command]
pub async fn db_delete(
    app: AppHandle,
    db: String,
    table: String,
    key: Vec<(String, String)>,
) -> Result<(), String> {
    with_db(app, move |c| c.delete_row(&db, &table, &key)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(state: ProcState) -> Vec<ProcStatus> {
        vec![
            ProcStatus {
                name: "nginx".into(),
                state: ProcState::Running { pid: 1 },
            },
            ProcStatus {
                name: proc_name(Service::MariaDb).into(),
                state,
            },
        ]
    }

    #[test]
    fn db_commands_refuse_when_locadevs_mariadb_is_not_running() {
        let off = Err("MariaDB is off. Start it on this page.".to_string());
        assert_eq!(require_mariadb(&st(ProcState::Stopped)), off);
        assert_eq!(
            require_mariadb(&st(ProcState::Crashed { last_lines: vec![] })),
            off
        );
        assert_eq!(require_mariadb(&st(ProcState::Stopped)[..1]), off);
        assert_eq!(require_mariadb(&[]), off);
        assert_eq!(require_mariadb(&st(ProcState::Running { pid: 9 })), Ok(()));
    }
}
