//! The services a site needs (design §6.4): MariaDB and Meilisearch from its
//! `.env`; Mailpit always runs and is never a site's need.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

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

#[cfg(test)]
mod tests {
    use super::*;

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
