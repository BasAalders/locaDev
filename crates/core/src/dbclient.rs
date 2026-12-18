//! Talks to locaDev's own MariaDB for the Databases page (§5.5, §6.13). Every
//! statement comes from `db`; this file only runs them and turns the answers
//! into cells. The caller checks first that locaDev's MariaDB is the one running.

use std::path::Path;
use std::time::Duration;

use mysql::consts::CapabilityFlags;
use mysql::prelude::Queryable;
use mysql::{Conn, OptsBuilder, Params, Value};
use serde::Serialize;

use crate::db::{self, Column, DbError, HIDDEN_DATABASES, RowsQuery, Sql, TableInfo};

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Cell {
    Null,
    Text(String),
    /// A binary value: only its length in bytes.
    Binary(u64),
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct TableSummary {
    pub name: String,
    /// MariaDB's estimate; `None` for views.
    pub rows: Option<u64>,
    pub is_view: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct RowsPage {
    pub info: TableInfo,
    pub read_only: Option<String>,
    pub rows: Vec<Vec<Cell>>,
    pub total: u64,
    pub page: u64,
}

const GONE: &str = "This row is gone or its key changed. Reload the page.";
/// Another server answered on locaDev's port.
pub const NOT_OURS: &str = "The MariaDB on this port isn't locaDev's own, so it isn't shown. Stop the other one and start locaDev's here.";

/// Whether the folder a server reports is `ours`: separators, a trailing
/// slash and (on Windows) case don't count.
pub fn same_dir(reported: &str, ours: &Path, ignore_case: bool) -> bool {
    fn norm(p: &str, ignore_case: bool) -> String {
        let p = p.strip_prefix(r"\\?\").unwrap_or(p).replace('\\', "/");
        let p = p.trim_end_matches('/');
        if ignore_case {
            p.to_lowercase()
        } else {
            p.to_string()
        }
    }
    let r = norm(reported, ignore_case);
    if r.is_empty() {
        return false;
    }
    let mut candidates = vec![ours.to_path_buf()];
    if let Ok(c) = std::fs::canonicalize(ours) {
        candidates.push(c);
    }
    candidates
        .iter()
        .any(|o| norm(&o.to_string_lossy(), ignore_case) == r)
}

pub struct Db {
    conn: Conn,
}

impl Db {
    /// Connects to `127.0.0.1:<port>` as root with no password, over TCP only.
    pub fn connect(port: u16) -> Result<Db, DbError> {
        let opts = OptsBuilder::new()
            .ip_or_hostname(Some("127.0.0.1"))
            .tcp_port(port)
            .user(Some("root"))
            .pass(None::<String>)
            // Never hop to a named pipe or socket: that could be another server.
            .prefer_socket(false)
            .tcp_connect_timeout(Some(Duration::from_secs(3)))
            // An UPDATE that writes the value a cell already has still counts its row.
            .additional_capabilities(CapabilityFlags::CLIENT_FOUND_ROWS);
        let mut conn = Conn::new(opts)
            .map_err(|e| DbError::Server(format!("Can't connect to MariaDB: {}", message(e))))?;
        conn.query_drop("SET NAMES utf8mb4").map_err(server)?;
        Ok(Db { conn })
    }

    /// Connects, then checks the server keeps its data in `datadir`: only
    /// locaDev's own MariaDB does, whoever else may have taken the port.
    pub fn connect_own(port: u16, datadir: &Path) -> Result<Db, DbError> {
        let mut db = Db::connect(port)?;
        let reported: Option<String> = db.conn.query_first("SELECT @@datadir").map_err(server)?;
        match reported {
            Some(r) if same_dir(&r, datadir, cfg!(windows)) => Ok(db),
            _ => Err(DbError::Refused(NOT_OURS.into())),
        }
    }

    /// The owner's databases, sorted, without MariaDB's own.
    pub fn databases(&mut self) -> Result<Vec<String>, DbError> {
        let all: Vec<Vec<u8>> = self.conn.query("SHOW DATABASES").map_err(server)?;
        let mut dbs: Vec<String> = all
            .into_iter()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .filter(|d| !HIDDEN_DATABASES.iter().any(|h| h.eq_ignore_ascii_case(d)))
            .collect();
        dbs.sort();
        Ok(dbs)
    }

    /// Refuses a database that isn't one of the owner's.
    fn check_db(&mut self, db: &str) -> Result<(), DbError> {
        if self.databases()?.iter().any(|d| d == db) {
            Ok(())
        } else {
            Err(DbError::Refused(format!("There is no database {db}.")))
        }
    }

    pub fn tables(&mut self, db: &str) -> Result<Vec<TableSummary>, DbError> {
        self.check_db(db)?;
        let rows: Vec<(String, Option<u64>, String)> = self
            .conn
            .exec(
                "SELECT TABLE_NAME, TABLE_ROWS, TABLE_TYPE FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME",
                (db,),
            )
            .map_err(server)?;
        Ok(rows
            .into_iter()
            .map(|(name, rows, kind)| {
                let is_view = kind == "VIEW";
                TableSummary {
                    name,
                    rows: if is_view { None } else { rows },
                    is_view,
                }
            })
            .collect())
    }

    pub fn table_info(&mut self, db: &str, table: &str) -> Result<TableInfo, DbError> {
        self.check_db(db)?;
        type ColRow = (String, String, String, String, String, Option<String>);
        let cols: Vec<ColRow> = self
            .conn
            .exec(
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, DATA_TYPE, EXTRA, COLUMN_DEFAULT \
                 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? \
                 ORDER BY ORDINAL_POSITION",
                (db, table),
            )
            .map_err(server)?;
        if cols.is_empty() {
            return Err(DbError::Refused(format!(
                "There is no table {table} in {db}."
            )));
        }
        let columns = cols
            .into_iter()
            .map(
                |(name, column_type, nullable, data_type, extra, default)| Column {
                    name,
                    column_type,
                    nullable: nullable == "YES",
                    binary: db::is_binary_type(&data_type),
                    auto_increment: extra.to_ascii_lowercase().contains("auto_increment"),
                    has_default: default.is_some(),
                },
            )
            .collect();
        let primary_key: Vec<String> = self
            .conn
            .exec(
                "SELECT COLUMN_NAME FROM information_schema.STATISTICS \
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND INDEX_NAME = 'PRIMARY' \
                 ORDER BY SEQ_IN_INDEX",
                (db, table),
            )
            .map_err(server)?;
        let kind: Option<String> = self
            .conn
            .exec_first(
                "SELECT TABLE_TYPE FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?",
                (db, table),
            )
            .map_err(server)?;
        Ok(TableInfo {
            columns,
            primary_key,
            is_view: kind.as_deref() == Some("VIEW"),
        })
    }

    pub fn rows(&mut self, db: &str, table: &str, q: &RowsQuery) -> Result<RowsPage, DbError> {
        let info = self.table_info(db, table)?;
        let (rows_sql, count_sql) = db::select_rows(db, table, &info, q)?;
        let raw: Vec<mysql::Row> = self
            .conn
            .exec(rows_sql.text, params(rows_sql.params))
            .map_err(server)?;
        let rows = raw
            .into_iter()
            .map(|row| {
                row.unwrap()
                    .into_iter()
                    .zip(&info.columns)
                    .map(|(v, c)| cell(v, c.binary))
                    .collect()
            })
            .collect();
        let total: Option<u64> = self
            .conn
            .exec_first(count_sql.text, params(count_sql.params))
            .map_err(server)?;
        Ok(RowsPage {
            read_only: db::read_only_reason(&info).map(str::to_string),
            info,
            rows,
            total: total.unwrap_or(0),
            page: q.page,
        })
    }

    pub fn update_cell(
        &mut self,
        db: &str,
        table: &str,
        key: &db::Key,
        column: &str,
        value: Option<String>,
    ) -> Result<(), DbError> {
        let info = self.table_info(db, table)?;
        let sql = db::update_cell(db, table, &info, key, column, value)?;
        self.write_one(sql)
    }

    pub fn insert_row(
        &mut self,
        db: &str,
        table: &str,
        values: &[(String, Option<String>)],
    ) -> Result<(), DbError> {
        let info = self.table_info(db, table)?;
        let sql = db::insert_row(db, table, &info, values)?;
        self.conn
            .exec_drop(sql.text, params(sql.params))
            .map_err(server)
    }

    pub fn delete_row(&mut self, db: &str, table: &str, key: &db::Key) -> Result<(), DbError> {
        let info = self.table_info(db, table)?;
        let sql = db::delete_row(db, table, &info, key)?;
        self.write_one(sql)
    }

    /// Runs an UPDATE or DELETE of one row; no row touched means it is gone.
    fn write_one(&mut self, sql: Sql) -> Result<(), DbError> {
        self.conn
            .exec_drop(sql.text, params(sql.params))
            .map_err(server)?;
        if self.conn.affected_rows() == 0 {
            return Err(DbError::Refused(GONE.into()));
        }
        Ok(())
    }
}

fn params(values: Vec<Option<String>>) -> Params {
    if values.is_empty() {
        return Params::Empty;
    }
    Params::Positional(
        values
            .into_iter()
            .map(|v| v.map_or(Value::NULL, |s| Value::Bytes(s.into_bytes())))
            .collect(),
    )
}

fn cell(v: Value, binary: bool) -> Cell {
    match v {
        Value::NULL => Cell::Null,
        v if binary => Cell::Binary(mysql::from_value_opt::<u64>(v).unwrap_or(0)),
        Value::Bytes(b) => Cell::Text(String::from_utf8_lossy(&b).into_owned()),
        // Every non-binary column is read as CAST(… AS CHAR), so this is rare.
        other => Cell::Text(other.as_sql(true).trim_matches('\'').to_string()),
    }
}

/// MariaDB's own message when there is one, so the owner sees what it said.
fn message(e: mysql::Error) -> String {
    match e {
        mysql::Error::MySqlError(e) => e.message,
        other => other.to_string(),
    }
}

fn server(e: mysql::Error) -> DbError {
    DbError::Server(message(e))
}

/// These tests need a MariaDB on 127.0.0.1:3306 with root and no password:
/// `cargo test -p locadev-core dbclient -- --ignored`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::SortDir;

    /// A database of its own for one test, dropped at the end even on a panic.
    struct TestDb {
        name: String,
        db: Db,
    }

    impl TestDb {
        fn new(setup: &[&str]) -> TestDb {
            let name = format!("locadev_test_{:08x}", rand::random::<u32>());
            let mut db = Db::connect(3306).expect("a MariaDB on 127.0.0.1:3306");
            db.conn
                .query_drop(format!("CREATE DATABASE `{name}`"))
                .unwrap();
            db.conn.query_drop(format!("USE `{name}`")).unwrap();
            for s in setup {
                db.conn.query_drop(*s).unwrap();
            }
            TestDb { name, db }
        }
    }

    impl Drop for TestDb {
        fn drop(&mut self) {
            let _ = self
                .db
                .conn
                .query_drop(format!("DROP DATABASE IF EXISTS `{}`", self.name));
        }
    }

    #[test]
    fn data_folders_compare_without_separators_trailing_slashes_or_case_on_windows() {
        let ours = Path::new(r"C:\Users\bas\AppData\Local\locaDev\data\mariadb");
        assert!(same_dir(
            r"C:\Users\bas\AppData\Local\locaDev\data\mariadb\",
            ours,
            true
        ));
        assert!(same_dir(
            "c:/users/BAS/appdata/local/locadev/data/mariadb/",
            ours,
            true
        ));
        assert!(!same_dir("C:/xampp/mysql/data/", ours, true));
        // A folder whose name only starts with ours is not ours.
        assert!(!same_dir(
            r"C:\Users\bas\AppData\Local\locaDev\data\mariadb2\",
            ours,
            true
        ));
        // Linux keeps case.
        let lin = Path::new("/home/u/locaDev/data/mariadb");
        assert!(same_dir("/home/u/locaDev/data/mariadb/", lin, false));
        assert!(!same_dir("/home/u/locadev/data/mariadb/", lin, false));
        assert!(!same_dir("", lin, false));
    }

    #[test]
    #[ignore = "needs MariaDB on 127.0.0.1:3306 (root, no password)"]
    fn a_server_with_another_data_folder_is_refused() {
        let err = Db::connect_own(3306, Path::new("/nowhere/locaDev/data/mariadb"))
            .err()
            .expect("another server's data folder is refused");
        assert_eq!(err, DbError::Refused(NOT_OURS.into()));
        // The server's own folder is accepted.
        let mut probe = Db::connect(3306).unwrap();
        let dir: String = probe.conn.query_first("SELECT @@datadir").unwrap().unwrap();
        assert!(Db::connect_own(3306, Path::new(&dir)).is_ok());
    }

    fn q(page: u64, sort: Option<(&str, SortDir)>, search: &str) -> RowsQuery {
        RowsQuery {
            page,
            sort: sort.map(|(c, d)| (c.to_string(), d)),
            search: search.into(),
        }
    }

    fn text(s: &str) -> Cell {
        Cell::Text(s.into())
    }

    #[test]
    #[ignore]
    fn lists_databases_without_the_system_ones() {
        let mut t = TestDb::new(&[]);
        let dbs = t.db.databases().unwrap();
        assert!(dbs.contains(&t.name));
        for hidden in HIDDEN_DATABASES {
            assert!(!dbs.iter().any(|d| d == hidden), "{hidden}");
        }
        let mut sorted = dbs.clone();
        sorted.sort();
        assert_eq!(dbs, sorted);
        // MariaDB's own databases can't be opened by name either.
        assert!(matches!(t.db.tables("mysql"), Err(DbError::Refused(_))));
        assert!(matches!(
            t.db.table_info("mysql", "user"),
            Err(DbError::Refused(_))
        ));
        assert!(matches!(
            t.db.tables("no_such_db_here"),
            Err(DbError::Refused(_))
        ));
    }

    #[test]
    #[ignore]
    fn tables_and_views_are_listed_with_a_row_estimate() {
        let mut t = TestDb::new(&[
            "CREATE TABLE users (id INT PRIMARY KEY, name VARCHAR(20))",
            "INSERT INTO users VALUES (1, 'a'), (2, 'b')",
            "CREATE VIEW names AS SELECT name FROM users",
            "ANALYZE TABLE users",
        ]);
        let name = t.name.clone();
        let tables = t.db.tables(&name).unwrap();
        assert_eq!(tables.len(), 2);
        assert_eq!(tables[0].name, "names");
        assert!(tables[0].is_view);
        assert_eq!(tables[0].rows, None);
        assert_eq!(tables[1].name, "users");
        assert!(!tables[1].is_view);
        assert!(tables[1].rows.is_some());
        let view = t.db.table_info(&name, "names").unwrap();
        assert!(view.is_view);
        let page = t.db.rows(&name, "names", &q(0, None, "")).unwrap();
        assert_eq!(
            page.read_only.as_deref(),
            Some("This is a view: it can't be edited here.")
        );
        assert_eq!(page.total, 2);
    }

    #[test]
    #[ignore]
    fn rows_come_back_as_text_sorted_and_searched() {
        let mut t = TestDb::new(&[
            "CREATE TABLE things (id INT AUTO_INCREMENT PRIMARY KEY, name VARCHAR(20) NOT NULL, \
             born DATE NULL, price DECIMAL(8,2) NOT NULL DEFAULT 0, data BLOB NULL)",
        ]);
        let name = t.name.clone();
        for i in 1..=60 {
            let born = if i == 7 {
                "NULL".to_string()
            } else {
                format!("'2024-01-{:02}'", i % 28 + 1)
            };
            t.db.conn
                .query_drop(format!(
                    "INSERT INTO things (name, born, price, data) VALUES ('n{i:02}', {born}, {i}.5, REPEAT('x', {i}))"
                ))
                .unwrap();
        }
        let info = t.db.table_info(&name, "things").unwrap();
        assert_eq!(info.primary_key, vec!["id"]);
        let cols: Vec<(&str, bool, bool, bool, bool)> = info
            .columns
            .iter()
            .map(|c| {
                (
                    c.name.as_str(),
                    c.nullable,
                    c.binary,
                    c.auto_increment,
                    c.has_default,
                )
            })
            .collect();
        assert_eq!(
            cols,
            vec![
                ("id", false, false, true, false),
                ("name", false, false, false, false),
                ("born", true, false, false, true),
                ("price", false, false, false, true),
                ("data", true, true, false, true),
            ]
        );
        assert_eq!(info.columns[3].column_type, "decimal(8,2)");

        let first = t.db.rows(&name, "things", &q(0, None, "")).unwrap();
        assert_eq!(first.total, 60);
        assert_eq!(first.rows.len(), 50);
        assert_eq!(first.read_only, None);
        assert_eq!(
            first.rows[0],
            vec![
                text("1"),
                text("n01"),
                text("2024-01-02"),
                text("1.50"),
                Cell::Binary(1)
            ]
        );
        assert_eq!(first.rows[6][2], Cell::Null);

        let second = t.db.rows(&name, "things", &q(1, None, "")).unwrap();
        assert_eq!(second.rows.len(), 10);
        assert_eq!(second.page, 1);

        let sorted =
            t.db.rows(&name, "things", &q(0, Some(("price", SortDir::Desc)), ""))
                .unwrap();
        assert_eq!(sorted.rows[0][3], text("60.50"));

        let found = t.db.rows(&name, "things", &q(0, None, "n1")).unwrap();
        assert_eq!(found.total, 10); // n10..n19
        assert!(
            found
                .rows
                .iter()
                .all(|r| matches!(&r[1], Cell::Text(s) if s.starts_with("n1")))
        );
    }

    #[test]
    #[ignore]
    fn odd_names_and_values_round_trip() {
        let mut t = TestDb::new(&[
            "CREATE TABLE `we``ird` (id INT AUTO_INCREMENT PRIMARY KEY, `a b` VARCHAR(100) NULL, `select` VARCHAR(20) NULL) CHARSET utf8mb4",
            "INSERT INTO `we``ird` (`a b`, `select`) VALUES ('100% sure', 'a_b'), ('100 sure', 'axb')",
        ]);
        let name = t.name.clone();
        let tbl = "we`ird";
        let evil = "'; DROP TABLE x; --";
        t.db.update_cell(
            &name,
            tbl,
            &[("id".into(), "1".into())],
            "a b",
            Some(evil.into()),
        )
        .unwrap();
        t.db.insert_row(&name, tbl, &[("a b".into(), Some("één 🎉".into()))])
            .unwrap();
        let page = t.db.rows(&name, tbl, &q(0, None, "")).unwrap();
        assert_eq!(page.rows[0][1], text(evil));
        assert_eq!(page.rows[2], vec![text("3"), text("één 🎉"), Cell::Null]);
        // Searches for LIKE wildcards find them as plain characters.
        assert_eq!(t.db.rows(&name, tbl, &q(0, None, "a_b")).unwrap().total, 1);
        assert_eq!(t.db.rows(&name, tbl, &q(0, None, "🎉")).unwrap().total, 1);
        assert_eq!(t.db.rows(&name, tbl, &q(0, None, "DROP")).unwrap().total, 1);
        t.db.update_cell(
            &name,
            tbl,
            &[("id".into(), "2".into())],
            "a b",
            Some("100% sure".into()),
        )
        .unwrap();
        assert_eq!(t.db.rows(&name, tbl, &q(0, None, "100%")).unwrap().total, 1);
        t.db.delete_row(&name, tbl, &[("id".into(), "3".into())])
            .unwrap();
        assert_eq!(t.db.rows(&name, tbl, &q(0, None, "")).unwrap().total, 2);
    }

    #[test]
    #[ignore]
    fn updating_a_row_that_is_gone_says_so() {
        let mut t = TestDb::new(&[
            "CREATE TABLE users (id INT PRIMARY KEY, name VARCHAR(20))",
            "INSERT INTO users VALUES (1, 'a')",
        ]);
        let name = t.name.clone();
        let err = t.db.update_cell(
            &name,
            "users",
            &[("id".into(), "9".into())],
            "name",
            Some("x".into()),
        );
        assert_eq!(err, Err(DbError::Refused(GONE.into())));
        let err =
            t.db.delete_row(&name, "users", &[("id".into(), "9".into())]);
        assert_eq!(err, Err(DbError::Refused(GONE.into())));
    }

    #[test]
    #[ignore]
    fn writing_the_same_value_is_not_an_error() {
        let mut t = TestDb::new(&[
            "CREATE TABLE users (id INT PRIMARY KEY, name VARCHAR(20))",
            "INSERT INTO users VALUES (1, 'a')",
        ]);
        let name = t.name.clone();
        t.db.update_cell(
            &name,
            "users",
            &[("id".into(), "1".into())],
            "name",
            Some("a".into()),
        )
        .unwrap();
    }

    #[test]
    #[ignore]
    fn a_table_without_a_key_is_read_only() {
        let mut t = TestDb::new(&[
            "CREATE TABLE logs (line VARCHAR(20))",
            "INSERT INTO logs VALUES ('a')",
        ]);
        let name = t.name.clone();
        let page = t.db.rows(&name, "logs", &q(0, None, "")).unwrap();
        assert!(page.read_only.unwrap().contains("no primary key"));
        assert!(matches!(
            t.db.insert_row(&name, "logs", &[("line".into(), Some("b".into()))]),
            Err(DbError::Refused(_))
        ));
        assert!(
            matches!(t.db.table_info(&name, "nope"), Err(DbError::Refused(m)) if m == format!("There is no table nope in {name}."))
        );
    }

    #[test]
    #[ignore]
    fn a_missing_default_shows_mariadbs_message() {
        let mut t = TestDb::new(&[
            "SET SESSION sql_mode = 'STRICT_TRANS_TABLES'",
            "CREATE TABLE users (id INT AUTO_INCREMENT PRIMARY KEY, email VARCHAR(50) NOT NULL)",
        ]);
        let name = t.name.clone();
        let err = t.db.insert_row(&name, "users", &[]).unwrap_err();
        match err {
            DbError::Server(m) => assert!(m.contains("doesn't have a default value"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_unused_port_fails_quickly_with_a_message() {
        // Port 1 on 127.0.0.1 is closed: the refusal comes back as text.
        match Db::connect(1) {
            Err(DbError::Server(m)) => assert!(!m.is_empty()),
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("connected to port 1"),
        }
    }
}
