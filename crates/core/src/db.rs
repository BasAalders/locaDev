//! SQL for the Databases page (§5.5, §6.13). Every statement is built here, from
//! names that were found on the server, quoted with backticks. Values are always
//! parameters: nothing the owner types ever becomes part of the SQL text.

use serde::{Deserialize, Serialize};

/// Rows on one page of the grid.
pub const PAGE_ROWS: u64 = 50;

/// MariaDB's own databases, never shown.
pub const HIDDEN_DATABASES: [&str; 4] =
    ["information_schema", "mysql", "performance_schema", "sys"];

/// Quotes a database, table or column name: `` a`b `` becomes `` `a``b` ``.
pub fn quote_ident(s: &str) -> String {
    format!("`{}`", s.replace('`', "``"))
}

/// Whether a column of this `DATA_TYPE` holds bytes rather than text.
pub fn is_binary_type(data_type: &str) -> bool {
    const BINARY: [&str; 15] = [
        "binary",
        "varbinary",
        "tinyblob",
        "blob",
        "mediumblob",
        "longblob",
        "bit",
        "geometry",
        "point",
        "linestring",
        "polygon",
        "multipoint",
        "multilinestring",
        "multipolygon",
        "geometrycollection",
    ];
    let t = data_type.trim().to_ascii_lowercase();
    BINARY.contains(&t.as_str())
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub column_type: String,
    pub nullable: bool,
    pub binary: bool,
    pub auto_increment: bool,
    pub has_default: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TableInfo {
    pub columns: Vec<Column>,
    pub primary_key: Vec<String>,
    pub is_view: bool,
}

/// Why rows of this table can't be changed here, or `None` when they can.
pub fn read_only_reason(t: &TableInfo) -> Option<&'static str> {
    if t.is_view {
        return Some("This is a view: it can't be edited here.");
    }
    if t.primary_key.is_empty() {
        return Some(
            "This table has no primary key, so a row can't be picked out safely: it is read-only.",
        );
    }
    let binary_key = t
        .primary_key
        .iter()
        .any(|k| t.columns.iter().any(|c| &c.name == k && c.binary));
    if binary_key {
        return Some("This table's key is binary: it is read-only here.");
    }
    None
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct RowsQuery {
    /// Starts at 0.
    pub page: u64,
    pub sort: Option<(String, SortDir)>,
    pub search: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sql {
    pub text: String,
    pub params: Vec<Option<String>>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum DbError {
    /// locaDev refused before asking the server.
    #[error("{0}")]
    Refused(String),
    /// The server's own message.
    #[error("{0}")]
    Server(String),
}

/// The rows of one page, and the count of all rows that match the search.
pub fn select_rows(
    db: &str,
    table: &str,
    t: &TableInfo,
    q: &RowsQuery,
) -> Result<(Sql, Sql), DbError> {
    let from = format!("{}.{}", quote_ident(db), quote_ident(table));
    let list = t
        .columns
        .iter()
        .map(|c| {
            if c.binary {
                format!("OCTET_LENGTH({})", quote_ident(&c.name))
            } else {
                format!("CAST({} AS CHAR)", quote_ident(&c.name))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");

    let mut params = Vec::new();
    let mut filter = String::new();
    if !q.search.is_empty() {
        let text: Vec<&Column> = t.columns.iter().filter(|c| !c.binary).collect();
        if text.is_empty() {
            filter = " WHERE 0".into();
        } else {
            let pattern = format!("%{}%", escape_like(&q.search));
            let parts: Vec<String> = text
                .iter()
                .map(|c| format!("CAST({} AS CHAR) LIKE ?", quote_ident(&c.name)))
                .collect();
            params = vec![Some(pattern); parts.len()];
            filter = format!(" WHERE ({})", parts.join(" OR "));
        }
    }

    let mut order: Vec<String> = Vec::new();
    if let Some((name, dir)) = &q.sort {
        let c = find_column(t, name)?;
        let dir = match dir {
            SortDir::Asc => "",
            SortDir::Desc => " DESC",
        };
        order.push(format!("{}{dir}", quote_ident(&c.name)));
    }
    // The key keeps the order stable, so pages never overlap or skip rows.
    let sorted_by_key =
        matches!(&q.sort, Some((n, _)) if t.primary_key.len() == 1 && &t.primary_key[0] == n);
    if !sorted_by_key {
        order.extend(t.primary_key.iter().map(|k| quote_ident(k)));
    }
    let order = if order.is_empty() {
        String::new()
    } else {
        format!(" ORDER BY {}", order.join(", "))
    };

    let offset = q
        .page
        .checked_mul(PAGE_ROWS)
        .ok_or_else(|| DbError::Refused("That page is out of range.".into()))?;
    let rows = Sql {
        text: format!("SELECT {list} FROM {from}{filter}{order} LIMIT {PAGE_ROWS} OFFSET {offset}"),
        params: params.clone(),
    };
    let count = Sql {
        text: format!("SELECT COUNT(*) FROM {from}{filter}"),
        params,
    };
    Ok((rows, count))
}

/// Escapes `\`, `%` and `_` so a search finds them as plain characters.
fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn find_column<'a>(t: &'a TableInfo, name: &str) -> Result<&'a Column, DbError> {
    t.columns
        .iter()
        .find(|c| c.name == name)
        .ok_or_else(|| DbError::Refused(format!("There is no column {name} in this table.")))
}

/// A row's primary key as (column, value) pairs, in key order.
pub type Key = [(String, String)];

/// Checks the table can be written and the key names this table's key columns,
/// in order, so a row picked elsewhere can't land here; returns the WHERE.
fn key_filter(t: &TableInfo, key: &Key) -> Result<String, DbError> {
    if let Some(reason) = read_only_reason(t) {
        return Err(DbError::Refused(reason.into()));
    }
    let names_match = key.len() == t.primary_key.len()
        && key.iter().zip(&t.primary_key).all(|((n, _), k)| n == k);
    if !names_match {
        return Err(DbError::Refused(
            "That row's key doesn't match this table. Reload the page.".into(),
        ));
    }
    Ok(t.primary_key
        .iter()
        .map(|k| format!("{} = ?", quote_ident(k)))
        .collect::<Vec<_>>()
        .join(" AND "))
}

/// Checks a value may be written to this column.
fn writable<'a>(
    t: &'a TableInfo,
    name: &str,
    value: &Option<String>,
) -> Result<&'a Column, DbError> {
    let c = find_column(t, name)?;
    if c.binary {
        return Err(DbError::Refused(format!(
            "{name} holds binary data: it can't be set here."
        )));
    }
    if value.is_none() && !c.nullable {
        return Err(DbError::Refused(format!("{name} can't be NULL.")));
    }
    Ok(c)
}

/// Sets one cell of the row whose primary key is `key`.
pub fn update_cell(
    db: &str,
    table: &str,
    t: &TableInfo,
    key: &Key,
    column: &str,
    value: Option<String>,
) -> Result<Sql, DbError> {
    let filter = key_filter(t, key)?;
    let c = writable(t, column, &value)?;
    let mut params = vec![value];
    params.extend(key.iter().map(|(_, v)| Some(v.clone())));
    Ok(Sql {
        text: format!(
            "UPDATE {}.{} SET {} = ? WHERE {filter} LIMIT 1",
            quote_ident(db),
            quote_ident(table),
            quote_ident(&c.name)
        ),
        params,
    })
}

/// Adds a row. Columns not in `values` are left out, so they get their default.
pub fn insert_row(
    db: &str,
    table: &str,
    t: &TableInfo,
    values: &[(String, Option<String>)],
) -> Result<Sql, DbError> {
    if let Some(reason) = read_only_reason(t) {
        return Err(DbError::Refused(reason.into()));
    }
    let mut names = Vec::new();
    let mut params = Vec::new();
    for (name, value) in values {
        let c = writable(t, name, value)?;
        let quoted = quote_ident(&c.name);
        if names.contains(&quoted) {
            return Err(DbError::Refused(format!("{name} is given twice.")));
        }
        names.push(quoted);
        params.push(value.clone());
    }
    let marks = vec!["?"; names.len()].join(", ");
    Ok(Sql {
        text: format!(
            "INSERT INTO {}.{} ({}) VALUES ({marks})",
            quote_ident(db),
            quote_ident(table),
            names.join(", ")
        ),
        params,
    })
}

/// Deletes the row whose primary key is `key`.
pub fn delete_row(db: &str, table: &str, t: &TableInfo, key: &Key) -> Result<Sql, DbError> {
    let filter = key_filter(t, key)?;
    Ok(Sql {
        text: format!(
            "DELETE FROM {}.{} WHERE {filter} LIMIT 1",
            quote_ident(db),
            quote_ident(table)
        ),
        params: key.iter().map(|(_, v)| Some(v.clone())).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, ty: &str) -> Column {
        Column {
            name: name.into(),
            column_type: ty.into(),
            nullable: false,
            binary: is_binary_type(ty.split('(').next().unwrap()),
            auto_increment: false,
            has_default: false,
        }
    }

    fn users() -> TableInfo {
        let mut id = col("id", "bigint(20) unsigned");
        id.auto_increment = true;
        let mut email = col("email", "varchar(255)");
        email.nullable = true;
        TableInfo {
            columns: vec![
                id,
                col("name", "varchar(255)"),
                email,
                col("avatar", "blob"),
            ],
            primary_key: vec!["id".into()],
            is_view: false,
        }
    }

    fn q(page: u64, sort: Option<(&str, SortDir)>, search: &str) -> RowsQuery {
        RowsQuery {
            page,
            sort: sort.map(|(c, d)| (c.to_string(), d)),
            search: search.into(),
        }
    }

    fn refused(r: Result<Sql, DbError>) -> String {
        match r {
            Err(DbError::Refused(m)) => m,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn quote_ident_doubles_backticks() {
        assert_eq!(quote_ident("a`b"), "`a``b`");
        assert_eq!(quote_ident("a b"), "`a b`");
    }

    #[test]
    fn binary_types_in_any_case() {
        for ty in [
            "binary",
            "VARBINARY",
            "tinyblob",
            "blob",
            "MediumBlob",
            "longblob",
            "bit",
            "geometry",
            "point",
            "linestring",
            "polygon",
            "multipoint",
            "multilinestring",
            "multipolygon",
            "geometrycollection",
        ] {
            assert!(is_binary_type(ty), "{ty}");
        }
        for ty in ["varchar", "text", "int", "date", "decimal", "json", "enum"] {
            assert!(!is_binary_type(ty), "{ty}");
        }
    }

    #[test]
    fn names_are_quoted_and_values_are_parameters() {
        let t = TableInfo {
            columns: vec![col("id", "int(11)"), col("select", "varchar(50)")],
            primary_key: vec!["id".into()],
            is_view: false,
        };
        let value = "'; DROP TABLE users; --";
        let sql = update_cell(
            "shop",
            "we`ird",
            &t,
            &[("id".into(), "1".into())],
            "select",
            Some(value.into()),
        )
        .unwrap();
        assert_eq!(
            sql.text,
            "UPDATE `shop`.`we``ird` SET `select` = ? WHERE `id` = ? LIMIT 1"
        );
        assert_eq!(
            sql.params,
            vec![Some(value.to_string()), Some("1".to_string())]
        );
        assert!(!sql.text.contains(value));
    }

    #[test]
    fn search_escapes_like_wildcards() {
        let (rows, count) = select_rows("shop", "users", &users(), &q(0, None, "100%_\\")).unwrap();
        let p = Some("%100\\%\\_\\\\%".to_string());
        // id, name and email are searched; avatar (blob) is not.
        assert_eq!(rows.params, vec![p.clone(), p.clone(), p.clone()]);
        assert_eq!(count.params, rows.params);
        for c in ["id", "name", "email"] {
            let needle = format!("CAST(`{c}` AS CHAR) LIKE ?");
            assert_eq!(
                rows.text.matches(&needle).count(),
                1,
                "{c} in {}",
                rows.text
            );
        }
        assert!(rows.text.contains(
            "WHERE (CAST(`id` AS CHAR) LIKE ? OR CAST(`name` AS CHAR) LIKE ? OR CAST(`email` AS CHAR) LIKE ?)"
        ));
    }

    #[test]
    fn rows_page_two_sorted_desc() {
        let (rows, count) = select_rows(
            "shop",
            "users",
            &users(),
            &q(1, Some(("name", SortDir::Desc)), "x"),
        )
        .unwrap();
        // The key follows the sort column, so pages never overlap when names repeat.
        assert!(
            rows.text
                .ends_with("ORDER BY `name` DESC, `id` LIMIT 50 OFFSET 50"),
            "{}",
            rows.text
        );
        assert!(rows.text.starts_with(
            "SELECT CAST(`id` AS CHAR), CAST(`name` AS CHAR), CAST(`email` AS CHAR), OCTET_LENGTH(`avatar`) FROM `shop`.`users` WHERE ("
        ));
        let where_part = |s: &str| {
            s[s.find("WHERE").unwrap()..]
                .split(" ORDER")
                .next()
                .unwrap()
                .to_string()
        };
        assert!(
            count
                .text
                .starts_with("SELECT COUNT(*) FROM `shop`.`users` WHERE (")
        );
        assert_eq!(where_part(&count.text), where_part(&rows.text));
        assert!(!count.text.contains("LIMIT"));
        assert!(!count.text.contains("ORDER"));
    }

    #[test]
    fn rows_without_sort_or_search_come_in_key_order() {
        let (rows, count) = select_rows("shop", "users", &users(), &q(0, None, "")).unwrap();
        assert!(
            rows.text
                .ends_with("FROM `shop`.`users` ORDER BY `id` LIMIT 50 OFFSET 0"),
            "{}",
            rows.text
        );
        assert!(rows.params.is_empty());
        assert_eq!(count.text, "SELECT COUNT(*) FROM `shop`.`users`");
    }

    #[test]
    fn sorting_by_the_key_itself_adds_nothing() {
        let (rows, _) = select_rows(
            "shop",
            "users",
            &users(),
            &q(0, Some(("id", SortDir::Desc)), ""),
        )
        .unwrap();
        assert!(
            rows.text.ends_with("ORDER BY `id` DESC LIMIT 50 OFFSET 0"),
            "{}",
            rows.text
        );
    }

    #[test]
    fn binary_columns_are_lengths_and_never_searched() {
        let (rows, _) = select_rows("shop", "users", &users(), &q(0, None, "a")).unwrap();
        assert!(rows.text.contains("OCTET_LENGTH(`avatar`)"));
        assert!(!rows.text.contains("CAST(`avatar`"));
        // A table with only binary columns: a search matches nothing.
        let t = TableInfo {
            columns: vec![col("data", "blob")],
            primary_key: vec![],
            is_view: false,
        };
        let (rows, count) = select_rows("shop", "files", &t, &q(0, None, "a")).unwrap();
        assert!(rows.text.contains("WHERE 0"), "{}", rows.text);
        assert!(count.text.ends_with("WHERE 0"));
        assert!(rows.params.is_empty());
        // No key and no sort: no ORDER BY at all.
        assert!(!rows.text.contains("ORDER BY"));
    }

    #[test]
    fn a_composite_key_names_every_part() {
        let mut note = col("note", "text");
        note.nullable = true;
        let t = TableInfo {
            columns: vec![col("user_id", "int(11)"), col("role_id", "int(11)"), note],
            primary_key: vec!["user_id".into(), "role_id".into()],
            is_view: false,
        };
        let key = vec![
            ("user_id".to_string(), "3".to_string()),
            ("role_id".to_string(), "7".to_string()),
        ];
        let up = update_cell("shop", "role_user", &t, &key, "note", None).unwrap();
        assert!(
            up.text
                .ends_with("WHERE `user_id` = ? AND `role_id` = ? LIMIT 1")
        );
        assert_eq!(up.params, vec![None, Some("3".into()), Some("7".into())]);
        let del = delete_row("shop", "role_user", &t, &key).unwrap();
        assert_eq!(
            del.text,
            "DELETE FROM `shop`.`role_user` WHERE `user_id` = ? AND `role_id` = ? LIMIT 1"
        );
        assert_eq!(del.params, vec![Some("3".into()), Some("7".into())]);
        let (rows, _) = select_rows("shop", "role_user", &t, &q(0, None, "")).unwrap();
        assert!(rows.text.contains("ORDER BY `user_id`, `role_id` LIMIT"));
    }

    #[test]
    fn a_key_must_name_the_tables_key_columns() {
        // A row picked in another table with the same number of key parts.
        let t = users();
        let wrong = vec![("user_id".to_string(), "5".to_string())];
        let msg = "That row's key doesn't match this table. Reload the page.";
        assert_eq!(
            refused(update_cell(
                "d",
                "users",
                &t,
                &wrong,
                "name",
                Some("x".into())
            )),
            msg
        );
        assert_eq!(refused(delete_row("d", "users", &t, &wrong)), msg);
        // The parts of a composite key, swapped.
        let rt = TableInfo {
            columns: vec![col("user_id", "int(11)"), col("role_id", "int(11)")],
            primary_key: vec!["user_id".into(), "role_id".into()],
            is_view: false,
        };
        let swapped = vec![
            ("role_id".to_string(), "7".to_string()),
            ("user_id".to_string(), "3".to_string()),
        ];
        assert_eq!(refused(delete_row("d", "role_user", &rt, &swapped)), msg);
    }

    #[test]
    fn read_only_tables_refuse_writes() {
        let mut view = users();
        view.is_view = true;
        let mut no_key = users();
        no_key.primary_key.clear();
        let bin_key = TableInfo {
            columns: vec![col("uuid", "binary(16)"), col("name", "varchar(20)")],
            primary_key: vec!["uuid".into()],
            is_view: false,
        };
        assert_eq!(read_only_reason(&users()), None);
        for (t, reason) in [
            (&view, "This is a view: it can't be edited here."),
            (
                &no_key,
                "This table has no primary key, so a row can't be picked out safely: it is read-only.",
            ),
            (
                &bin_key,
                "This table's key is binary: it is read-only here.",
            ),
        ] {
            assert_eq!(read_only_reason(t), Some(reason));
            let key: Vec<(String, String)> = t
                .primary_key
                .iter()
                .map(|k| (k.clone(), "1".to_string()))
                .collect();
            assert_eq!(
                refused(update_cell("d", "t", t, &key, "name", Some("x".into()))),
                reason
            );
            assert_eq!(
                refused(insert_row(
                    "d",
                    "t",
                    t,
                    &[("name".into(), Some("x".into()))]
                )),
                reason
            );
            assert_eq!(refused(delete_row("d", "t", t, &key)), reason);
        }
    }

    #[test]
    fn unknown_columns_and_bad_input_are_refused() {
        let t = users();
        let k = vec![("id".to_string(), "1".to_string())];
        // A column that isn't in the table.
        refused(update_cell("d", "users", &t, &k, "nope", Some("x".into())));
        refused(insert_row(
            "d",
            "users",
            &t,
            &[("nope".into(), Some("x".into()))],
        ));
        // A sort column that isn't in the table.
        assert!(matches!(
            select_rows("d", "users", &t, &q(0, Some(("nope", SortDir::Asc)), "")),
            Err(DbError::Refused(_))
        ));
        // A binary column in an update or insert.
        refused(update_cell(
            "d",
            "users",
            &t,
            &k,
            "avatar",
            Some("x".into()),
        ));
        refused(insert_row(
            "d",
            "users",
            &t,
            &[("avatar".into(), Some("x".into()))],
        ));
        // A key of the wrong length.
        refused(update_cell("d", "users", &t, &[], "name", Some("x".into())));
        refused(delete_row(
            "d",
            "users",
            &t,
            &[("id".into(), "1".into()), ("id".into(), "2".into())],
        ));
        // NULL for a non-null column; nullable is fine.
        refused(update_cell("d", "users", &t, &k, "name", None));
        refused(insert_row("d", "users", &t, &[("name".into(), None)]));
        assert!(update_cell("d", "users", &t, &k, "email", None).is_ok());
        // The same column twice in an insert.
        refused(insert_row(
            "d",
            "users",
            &t,
            &[
                ("name".into(), Some("a".into())),
                ("name".into(), Some("b".into())),
            ],
        ));
        // A page so far out its offset can't be counted.
        assert!(matches!(
            select_rows("d", "users", &t, &q(u64::MAX, None, "")),
            Err(DbError::Refused(_))
        ));
    }

    #[test]
    fn insert_leaves_out_default_columns() {
        let sql = insert_row(
            "shop",
            "users",
            &users(),
            &[("name".into(), Some("Bas".into()))],
        )
        .unwrap();
        assert_eq!(sql.text, "INSERT INTO `shop`.`users` (`name`) VALUES (?)");
        assert_eq!(sql.params, vec![Some("Bas".into())]);
        let empty = insert_row("shop", "users", &users(), &[]).unwrap();
        assert_eq!(empty.text, "INSERT INTO `shop`.`users` () VALUES ()");
        assert!(empty.params.is_empty());
    }
}
