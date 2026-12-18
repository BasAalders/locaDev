//! The services a site needs (design §6.4): MariaDB and Meilisearch from its
//! `.env`; Mailpit always runs and is never a site's need.

use crate::paths::DataDirs;
use crate::setup::exe_name;
use crate::supervisor::{ProcSpec, ProcSpecStop};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    MariaDb,
    Meilisearch,
    Mailpit,
}

impl Service {
    pub fn label(self) -> &'static str {
        match self {
            Service::MariaDb => "MariaDB",
            Service::Meilisearch => "Meilisearch",
            Service::Mailpit => "Mailpit",
        }
    }
}

/// The database a site's `.env` names, made on the local MariaDB if missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbNeed {
    pub database: String,
    pub user: String,
    pub password: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    pub services: BTreeSet<Service>,
    pub db: Option<DbNeed>,
    /// Why something the `.env` mentions is not started.
    pub notes: Vec<String>,
}

pub fn needs(env: &BTreeMap<String, String>) -> Needs {
    let get = |k: &str| env.get(k).map(|v| v.trim()).filter(|v| !v.is_empty());
    let mut n = Needs::default();
    let conn = get("DB_CONNECTION").unwrap_or("").to_ascii_lowercase();
    if conn == "mysql" || conn == "mariadb" {
        let host = get("DB_HOST");
        let port = get("DB_PORT");
        if let Some(h) = host.filter(|h| !matches!(*h, "127.0.0.1" | "localhost")) {
            n.notes.push(format!(
                "DB_HOST is \"{h}\", not this PC: locaDev does not start MariaDB for it"
            ));
        } else if let Some(p) = port.filter(|p| *p != "3306") {
            n.notes.push(format!(
                "DB_PORT is \"{p}\", not 3306: locaDev does not start MariaDB for it"
            ));
        } else {
            n.services.insert(Service::MariaDb);
            n.db = Some(DbNeed {
                database: get("DB_DATABASE").unwrap_or("laravel").to_string(),
                user: get("DB_USERNAME").unwrap_or("root").to_string(),
                // A password may be spaces on purpose: keep it as written.
                password: env.get("DB_PASSWORD").cloned().unwrap_or_default(),
            });
        }
    }
    if get("SCOUT_DRIVER").is_some_and(|d| d.eq_ignore_ascii_case("meilisearch")) {
        n.services.insert(Service::Meilisearch);
    }
    n
}

/// The ports a service listens on, all on `127.0.0.1`.
pub fn ports(s: Service) -> &'static [u16] {
    match s {
        Service::MariaDb => &[3306],
        Service::Meilisearch => &[7700],
        Service::Mailpit => &[1025, 8025],
    }
}

/// The service's name in the supervisor.
pub fn proc_name(s: Service) -> &'static str {
    match s {
        Service::MariaDb => "mariadb",
        Service::Meilisearch => "meilisearch",
        Service::Mailpit => "mailpit",
    }
}

pub fn busy_message(s: Service, port: u16) -> String {
    let likely = match s {
        Service::MariaDb => "an installed MySQL service?",
        Service::Meilisearch => "another Meilisearch?",
        Service::Mailpit => "another Mailpit or mail catcher?",
    };
    format!("port {port} is already used by another program ({likely}). Stop it, then try again.")
}

fn path_arg(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

/// How the service runs: its own exe from the data folder, bound to `127.0.0.1`.
pub fn spec(dirs: &DataDirs, s: Service) -> ProcSpec {
    let tool = dirs.tool(proc_name(s));
    let data = dirs.data();
    let (exe, args, graceful) = match s {
        Service::MariaDb => {
            let bin = tool.join("bin");
            (
                bin.join(exe_name("mariadbd")),
                vec![
                    format!("--datadir={}", path_arg(data.join("mariadb"))),
                    "--bind-address=127.0.0.1".into(),
                    "--port=3306".into(),
                    "--console".into(),
                ],
                Some(ProcSpecStop {
                    exe: bin.join(exe_name("mariadb-admin")),
                    args: ["-u", "root", "--host=127.0.0.1", "--port=3306", "shutdown"]
                        .map(String::from)
                        .to_vec(),
                }),
            )
        }
        Service::Meilisearch => (
            tool.join(exe_name("meilisearch")),
            vec![
                "--db-path".into(),
                path_arg(data.join("meilisearch")),
                "--http-addr".into(),
                "127.0.0.1:7700".into(),
                "--env".into(),
                "development".into(),
                "--no-analytics".into(),
            ],
            None,
        ),
        Service::Mailpit => (
            tool.join(exe_name("mailpit")),
            vec![
                "--smtp".into(),
                "127.0.0.1:1025".into(),
                "--listen".into(),
                "127.0.0.1:8025".into(),
                "--database".into(),
                path_arg(data.join("mailpit").join("mailpit.db")),
            ],
            None,
        ),
    };
    ProcSpec {
        name: proc_name(s).into(),
        exe,
        args,
        cwd: tool,
        env: vec![],
        env_drop_prefixes: vec![],
        log: dirs.logs().join(format!("{}.log", proc_name(s))),
        graceful,
    }
}

/// The first-run command that makes MariaDB's data folder (`root`, no password).
pub fn mariadb_install(dirs: &DataDirs) -> (PathBuf, Vec<String>) {
    (
        dirs.tool("mariadb")
            .join("bin")
            .join(exe_name("mariadb-install-db")),
        vec![format!(
            "--datadir={}",
            path_arg(dirs.data().join("mariadb"))
        )],
    )
}

pub fn mariadb_data_ready(dirs: &DataDirs) -> bool {
    dirs.data().join("mariadb").join("mysql").is_dir()
}

fn ident(s: &str) -> String {
    format!("`{}`", s.replace('`', "``"))
}

fn string(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// SQL that makes the site's database, and its user when that is not `root`.
/// Never drops or changes what exists.
pub fn ensure_db_sql(n: &DbNeed) -> Result<String, String> {
    if n.database.trim().is_empty() {
        return Err("DB_DATABASE is empty in .env".into());
    }
    if n.user.trim().is_empty() {
        return Err("DB_USERNAME is empty in .env".into());
    }
    let db = ident(&n.database);
    let mut sql = format!(
        "CREATE DATABASE IF NOT EXISTS {db} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;\n"
    );
    if n.user != "root" {
        for host in ["localhost", "127.0.0.1"] {
            let who = format!("{}@{}", string(&n.user), string(host));
            sql.push_str(&format!(
                "CREATE USER IF NOT EXISTS {who} IDENTIFIED BY {};\n",
                string(&n.password)
            ));
            sql.push_str(&format!("GRANT ALL PRIVILEGES ON {db}.* TO {who};\n"));
        }
    }
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mariadb_spec_listens_on_localhost_only() {
        let d = DataDirs::new("/data".into());
        let s = spec(&d, Service::MariaDb);
        assert!(s.args.contains(&"--bind-address=127.0.0.1".to_string()));
        assert!(s.args.contains(&"--port=3306".to_string()));
        assert!(
            s.exe
                .ends_with(format!("mariadb/bin/{}", exe_name("mariadbd")))
        );
        let g = s.graceful.unwrap();
        assert_eq!(g.args.last().unwrap(), "shutdown");
        assert!(
            g.exe
                .ends_with(format!("bin/{}", exe_name("mariadb-admin")))
        );
        assert_eq!(s.log, d.logs().join("mariadb.log"));
        let (exe, args) = mariadb_install(&d);
        assert!(exe.ends_with(format!("bin/{}", exe_name("mariadb-install-db"))));
        assert_eq!(
            args,
            vec![format!("--datadir={}", d.data().join("mariadb").display())]
        );
    }

    #[test]
    fn mariadb_data_ready_needs_the_mysql_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let d = DataDirs::new(tmp.path().into());
        assert!(!mariadb_data_ready(&d));
        std::fs::create_dir_all(d.data().join("mariadb/mysql")).unwrap();
        assert!(mariadb_data_ready(&d));
    }

    #[test]
    fn busy_ports_name_the_likely_program() {
        let m = busy_message(Service::MariaDb, 3306);
        assert!(m.contains("3306") && m.contains("MySQL"), "{m}");
        assert!(busy_message(Service::Meilisearch, 7700).contains("Meilisearch"));
        assert!(busy_message(Service::Mailpit, 1025).contains("Mailpit"));
        assert_eq!(ports(Service::Mailpit), &[1025, 8025]);
        assert_eq!(proc_name(Service::Meilisearch), "meilisearch");
    }

    #[test]
    fn every_service_binds_127() {
        let d = DataDirs::new("/data".into());
        for s in [Service::MariaDb, Service::Meilisearch, Service::Mailpit] {
            let a = spec(&d, s).args.join(" ");
            assert!(a.contains("127.0.0.1"), "{s:?}: {a}");
            assert!(!a.contains("0.0.0.0"), "{s:?}: {a}");
        }
    }

    #[test]
    fn ensure_db_sql_quotes_everything() {
        let sql = ensure_db_sql(&DbNeed {
            database: "we`ird".into(),
            user: "o'brien".into(),
            password: "p\\'x".into(),
        })
        .unwrap();
        assert!(sql.contains("`we``ird`"), "{sql}");
        assert!(sql.contains("'o\\'brien'@'localhost'"), "{sql}");
        assert!(sql.contains("'o\\'brien'@'127.0.0.1'"), "{sql}");
        assert!(sql.contains("'p\\\\\\'x'"), "{sql}");
        let upper = sql.to_uppercase();
        assert!(!upper.contains("DROP") && !upper.contains("ALTER"), "{sql}");
        let root = ensure_db_sql(&DbNeed {
            database: "shop".into(),
            user: "root".into(),
            password: "".into(),
        })
        .unwrap();
        assert_eq!(root.matches(';').count(), 1, "{root}");
        assert!(root.starts_with("CREATE DATABASE IF NOT EXISTS `shop`"));
        assert!(
            ensure_db_sql(&DbNeed {
                database: "".into(),
                user: "root".into(),
                password: "".into()
            })
            .is_err()
        );
    }

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn mysql_and_mariadb_need_mariadb() {
        let n = needs(&env(&[("DB_CONNECTION", "MySQL")]));
        assert_eq!(n.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(
            n.db,
            Some(DbNeed {
                database: "laravel".into(),
                user: "root".into(),
                password: "".into()
            })
        );
        let n = needs(&env(&[
            ("DB_CONNECTION", "mariadb"),
            ("DB_HOST", "localhost"),
            ("DB_PORT", "3306"),
            ("DB_DATABASE", "shop"),
            ("DB_USERNAME", "sail"),
            ("DB_PASSWORD", "password"),
        ]));
        assert_eq!(n.services, BTreeSet::from([Service::MariaDb]));
        assert_eq!(
            n.db,
            Some(DbNeed {
                database: "shop".into(),
                user: "sail".into(),
                password: "password".into()
            })
        );
        assert!(n.notes.is_empty());
    }

    #[test]
    fn sqlite_needs_nothing() {
        let n = needs(&env(&[("DB_CONNECTION", "sqlite")]));
        assert!(n.services.is_empty());
        assert!(n.db.is_none());
        assert!(n.notes.is_empty());
    }

    #[test]
    fn sail_host_is_not_this_pc() {
        let n = needs(&env(&[("DB_CONNECTION", "mysql"), ("DB_HOST", "mysql")]));
        assert!(n.services.is_empty());
        assert!(n.db.is_none());
        assert!(n.notes[0].contains("DB_HOST is \"mysql\""), "{:?}", n.notes);
        let n = needs(&env(&[("DB_CONNECTION", "mysql"), ("DB_PORT", "3307")]));
        assert!(n.services.is_empty());
        assert!(n.notes[0].contains("3307"), "{:?}", n.notes);
    }

    #[test]
    fn scout_meilisearch_needs_meilisearch() {
        let n = needs(&env(&[("SCOUT_DRIVER", "meilisearch")]));
        assert_eq!(n.services, BTreeSet::from([Service::Meilisearch]));
        assert!(!n.services.contains(&Service::Mailpit));
    }
}
