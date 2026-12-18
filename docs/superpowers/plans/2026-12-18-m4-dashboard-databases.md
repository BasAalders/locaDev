# M4 — Dashboard + Databases: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A **Dashboard** page shows the CPU and RAM that locaDev and everything it started use, per service and per site that is on, with a 15-minute graph. A **Databases** page lets the owner pick a database and table on locaDev's own MariaDB, page through rows (sort, search), edit cells, add rows and delete rows.

**Architecture:**
- **Dashboard.**
  - `crates/core/src/usage.rs` (pure, tested anywhere) gets a snapshot of the processes and the supervisor's running processes. It puts each process in a group by walking up its parents to the nearest tracked process: the web server, a PHP pool, a service, a site, or locaDev itself. It also keeps the 15-minute history.
  - `src-tauri/src/usage.rs` runs one sampler thread. Every 5 s it reads the processes with `sysinfo`, then measures and stores the sample.
  - The sampler never waits for the sites lock (`try_lock`; when the lock is busy it reuses the last list), and the `dashboard` command reads only the stored samples. So the page never hangs behind a UAC prompt or a slow turn-on.
- **Databases.**
  - `crates/core/src/db.rs` (pure) builds every SQL statement from checked names. Names are backtick-quoted, and values are always parameters.
  - `crates/core/src/dbclient.rs` runs those statements over the `mysql` crate against `127.0.0.1:3306`, as `root` with no password.
  - Each command first checks, under the sites lock, that **locaDev's own** MariaDB process is running. Then it lets go of the lock and opens a fresh connection. So another MySQL on port 3306 is never shown or edited.
  - The Databases page can start MariaDB. It holds MariaDB through a holder-aware `Sites::hold`, until the owner leaves the page.

**Tech Stack:** As M3. New crates:
- `sysinfo = { version = "0.40", default-features = false, features = ["system"] }` in `src-tauri`.
- `mysql = { version = "28", default-features = false, features = ["minimal-rust"] }` in `crates/core`. Pure-Rust compression, so `cargo check --target x86_64-pc-windows-msvc` needs no C compiler. No TLS: the connection never leaves 127.0.0.1.

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md`. M4 is §10 item 4. The details are in §2 items 8–9, §3 (non-goals: no SQL console, no structure editing, no import/export), §5.1 (nav), §5.4, §5.5, §6.1 (CPU/RAM per process tree with `sysinfo`), §6.4 (MariaDB), §6.9, §8 (performance budget) and §12. The M1b–M3 rulings still hold. §6.13 (added with this plan) records the calls below in the spec.

**Model:** Opus for Tasks 3–5 (SQL that writes the owner's databases), and for Tasks 6–7 (UI design, with the `frontend-design` skill). Sonnet is fine for Tasks 1–2. Task 8's review is Opus.

## Facts checked on 2026-12-18

- `mysql` 28.0.4 is the newest. Its `minimal` feature pulls zlib through C. `minimal-rust` is the pure-Rust choice.
  - Use `OptsBuilder::client_found_rows(true)`, so an UPDATE that writes the value a cell already has still reports 1 row.
- `sysinfo` 0.40.5 is the newest.
  - Process CPU is a percent of **one** core, and needs two refreshes before it means anything.
  - Memory is in bytes: the working set on Windows.
  - The process list gives `parent()` and `start_time()`.
- family-ui (pinned `de44a23`) already has `StatTile`, `LineChart` (`unit: '%' | 'B/s' | ''`, `yMax`, `bucketSecs`, several series), `Card`, `Badge`, `Modal`, `Input`, `EmptyState`, `Skeleton` and `Alert`. It has no table or select component. The rows grid is a plain `<table>` styled with family-ui tokens.

## Small calls in this plan *(my call, the owner may override; recorded in spec §6.13)*

**Dashboard**
- **Sampling:** every **5 s**, always, keeping the last **180** samples (15 min). One `sysinfo` refresh of the process list costs a few ms, which keeps the idle app at ~0% CPU (§8). The first sample after start has no CPU numbers and is not stored.
- **CPU %** is a percent of the **whole PC**, like Task Manager: the process's one-core percent divided by the number of logical CPUs. **RAM** is the working set, summed per group.
- **Groups (rows):**
  - **locaDev**: the app itself, and its children that aren't tracked (the WebView2 window, Install and New site runs).
  - **Web server** (nginx).
  - **PHP 8.4**: one row per PHP pool. A pool is shared by sites, so it is not split between them.
  - **MariaDB**, **Meilisearch** and **Mailpit**.
  - **One row per site that is on**: its Vite, queue and tunnel. A site that is on with no processes still gets a row, at 0.
  - Each process counts once, in the group of its nearest tracked ancestor. A child counts as a child only if it started no earlier than its parent, so a reused PID never pulls a stranger in.
- **Switches:** site rows have their on/off switch (`set_site_on`). Service rows have **no switch**: services follow the sites that need them (§6.4). Instead, a service row says "Used by shop, blog". The PHP rows and the web server have no switch either. **Owner to confirm:** §5.4 says "each with its switch".
- **Graph:** two `LineChart`s over 15 minutes: total CPU % (`yMax` 100) and total RAM in MB. A gap means the app was busy or just started (`bucketSecs` 5).
- **Nav:** Dashboard · Sites · Databases · Mail · Settings, the spec's order. The app still opens on Sites (`/`), and the Dashboard is `/dashboard`.

**Databases**
- **Only locaDev's MariaDB.** If its process isn't running, the page says "MariaDB is off" with **Start MariaDB**. If MariaDB was never set up, it says so and links to the Sites page's Set up. If port 3306 belongs to another program, starting fails with §6.4's busy message.
- **Start MariaDB** holds it for the Databases page. Leaving the page lets it go: it stops unless a site that is on, or a New site run, needs it. Holds now name their holder (`Holder::NewSite`, `Holder::Databases`), so one holder letting go can't stop MariaDB under another. Closing the window to the tray while on the page keeps MariaDB running until the page is left or the app quits.
- **Hidden databases:** `information_schema`, `mysql`, `performance_schema` and `sys`.
- **Table list:** name, an approximate row count from `information_schema.TABLES`, and "view" for views. Views are read-only.
- **Rows grid:**
  - **50 rows** a page, with "Rows 51–100 of 1,234".
  - Click a column header to cycle its sort: ascending, descending, none. Without a sort, rows come in primary-key order.
  - **Search** finds rows where any non-binary column contains the text: `CAST(col AS CHAR) LIKE ?`, with `\ % _` escaped. The page goes back to 1 when the search changes.
  - Every non-binary cell is read as `CAST(col AS CHAR)`, so dates, numbers and decimals arrive exactly as MariaDB writes them.
- **Binary columns** (`binary`, `varbinary`, `tinyblob`, `blob`, `mediumblob`, `longblob`, `bit`, `geometry` and the other spatial types) show "(binary, N bytes)" and can't be edited, searched or set when adding a row.
- **Read-only tables:**
  - a table without a primary key (§5.5);
  - a view;
  - a table whose primary key has a binary column (`binary(16)` UUIDs): its rows can't be named in text.

  The page says which of these applies.
- **Edit a cell:** click it. A modal offers a text area with the full value and a **NULL** checkbox (for nullable columns only). It writes `UPDATE … SET col = ? WHERE pk = ? … LIMIT 1`. If 0 rows were affected, it says "This row is gone or its key changed. Reload the page." and changes nothing.
- **Add row:** a modal with one field per non-binary column. Each field is left at **Default** (the column is left out of the INSERT, so auto-increment and defaults work), or set to a value, or set to NULL for nullable columns. MariaDB's own error is shown as it is, e.g. "Field 'email' doesn't have a default value".
- **Delete row:** asks "Delete this row from users? This can't be undone." Then it runs `DELETE … WHERE pk = ? … LIMIT 1`.
- **Errors** from MariaDB are shown in plain text on the page. They are never swallowed.

## Global Constraints

- Everything listens on `127.0.0.1`. The database client connects only to `127.0.0.1:3306`, and only while locaDev's own `mariadb` process is running.
- Never build shell command strings: `std::process::Command` with argument lists. (M4 starts no new commands.)
- SQL: values are **always** parameters. Database, table and column names are used only after they are found in `SHOW DATABASES` or `information_schema`, and they are always quoted with backticks (`` ` `` doubled). Numbers in `LIMIT`/`OFFSET` come from `u32`/`u64` only.
- Writes target exactly one row by its full primary key, with `LIMIT 1`.
- No SQL console, no structure editing, no import/export (§3 non-goals).
- Idle budget (§8): the sampler must stay at ~0% CPU. No sampling faster than every 5 s.
- Every child process stays in the Job Object. M4 adds none.
- Before every commit:
  - `cargo fmt --all`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
  - `cargo check -p locadev --target x86_64-pc-windows-msvc`
  - `cd frontend && npm run check && npm run build && npm test`
- UI: family-ui components and tokens only. Every new screen has empty, loading and error states. Plain-language messages.

## Review Focus

1. **Odd names and values:** a table called ``we`ird``, a column called `select` or `a b`, a value of `'; DROP TABLE users; --`, a search for `100%` or `a_b`, and emoji or Dutch characters (`één`). Expected: every one works as plain text, and the search finds exactly the rows that contain it. Owned by Task 3 (`names_are_quoted_and_values_are_parameters`, `search_escapes_like_wildcards`) and Task 4 (`odd_names_and_values_round_trip` against real MariaDB).
2. **Another MySQL on port 3306** while locaDev's MariaDB is off (an installed MySQL service). Expected: the page says MariaDB is off and shows nothing from the other server; Start MariaDB gives the busy-port message. Owned by Task 5 (`db_commands_refuse_when_locadevs_mariadb_is_not_running`).
3. **The row changed under the page:** it was deleted in PhpStorm, or its key was edited, or someone edits a cell to the value it already has. Expected: the first two say "This row is gone…", and the third succeeds quietly. Owned by Task 4 (`updating_a_row_that_is_gone_says_so`, `writing_the_same_value_is_not_an_error`).
4. **A PID reused by an unrelated program**, a process whose parent has died, and the sites lock held for a minute (a UAC prompt). Expected: no stranger's CPU in locaDev's totals, orphaned children land in "locaDev" or nowhere, and the dashboard keeps updating. Owned by Task 1 (`a_reused_pid_is_not_a_child`, `a_process_outside_the_app_is_not_counted`) and Task 2 (`sampling_with_a_busy_lock_keeps_the_last_roots`).
5. **Leaving the Databases page while a New Laravel site run also holds MariaDB.** And the other way round: the run ends while the page is open. Expected: MariaDB keeps running while any holder or on site needs it. Owned by Task 5 (`holders_let_go_independently`).

---

### Task 1: Measuring usage (core)

**Files:**
- Create: `crates/core/src/usage.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub struct ProcSample { pub pid: u32, pub parent: Option<u32>, pub start: u64, pub cpu: f32, pub mem: u64 }`. `start` is in seconds since the epoch, `cpu` is a percent of one core, and `mem` is in bytes.
  - `#[derive(Ord, Serialize, …)] pub enum GroupKey { App, Web, Php(String), Service(Service), Site(String) }`.
  - `pub fn group_of(proc_name: &str) -> Option<GroupKey>`:
    - `"nginx"` → `Web`;
    - `"php-8.4-0"` → `Php("8.4")`;
    - `"mariadb"`, `"meilisearch"` and `"mailpit"` → `Service(_)` (via `services::proc_name`);
    - `"site:shop:vite"` and `"share:shop"` → `Site("shop")`;
    - anything else → `None`.
  - `#[derive(Default, Clone, Copy, Serialize)] pub struct Usage { pub cpu: f32, pub mem: u64 }`. Here `cpu` is a percent of the whole PC.
  - `pub fn measure(procs: &[ProcSample], roots: &[(String, u32)], own_pid: u32, cpus: usize) -> BTreeMap<GroupKey, Usage>`.
    - `roots` are the supervisor's running `(name, pid)` pairs.
    - Each process walks up its parents. It stops at the first pid that is a root (→ that root's group) or `own_pid` (→ `App`). It is dropped if it reaches neither within 64 steps.
    - A parent link counts only if the parent's `start <= child.start`.
    - A root process itself belongs to its own group. `own_pid` belongs to `App`.
    - `cpus == 0` is treated as 1.
  - `pub struct Sample { pub ts: u64, pub groups: BTreeMap<GroupKey, Usage>, pub on_sites: Vec<String>, pub used_by: BTreeMap<Service, Vec<String>> }`. `ts` is in seconds since the epoch.
  - `pub struct History { … }` with `pub const HISTORY_LEN: usize = 180;`, `pub const SAMPLE_SECS: u64 = 5;`, `History::push(&mut self, s: Sample)` (drops the oldest past `HISTORY_LEN`), `History::latest(&self) -> Option<&Sample>`, and `History::totals(&self) -> Vec<(u64, Usage)>` (the sum of all groups per sample).

- [ ] **Step 1: Failing tests** in `usage.rs`:
  - `group_of_names_every_kind`: covers each mapping above. `"site:shop"`, `"php-"`, `"share:"` and `"tunnel"` give `None`.
  - `children_count_in_their_nearest_tracked_ancestor`:
    - app 1 → `site:shop:vite` 10 → node 11 → esbuild 12;
    - app 1 → nginx 20 → worker 21;
    - app 1 → msedgewebview2 30.
    - Expected: `Site("shop")` has 10+11+12, `Web` has 20+21, and `App` has 1+30.
  - `cpu_is_a_share_of_the_whole_pc`: one process at 200% of one core with `cpus = 8` gives `25.0`.
  - `a_reused_pid_is_not_a_child`: pid 40 names parent 10 (a root), but started before it. Expected: 40 is not in `Site("shop")`, and not counted at all.
  - `a_process_outside_the_app_is_not_counted`: a process under pid 999 (explorer) adds nothing to any group.
  - `a_parent_loop_ends`: 50 → 51 → 50 doesn't hang and adds nothing.
  - `history_keeps_fifteen_minutes`: 181 pushes keep 180, the oldest is dropped, and `totals` sums the groups.
- [ ] **Step 2: Run** `cargo test -p locadev-core usage`. Expected: FAIL (no module).
- [ ] **Step 3: Implement** the items above in `usage.rs`. Use a `HashMap<u32, &ProcSample>` for the parent walk.
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes.
- [ ] **Step 5: Commit** "dashboard: measure CPU and RAM per group".

### Task 2: The sampler and the `dashboard` command (app)

**Files:**
- Create: `src-tauri/src/usage.rs`
- Modify: `src-tauri/Cargo.toml` (`sysinfo`), `src-tauri/src/lib.rs` (manage `UsageState`, start the sampler in `setup`, register the command), `src-tauri/src/effects.rs` (`running_pids`)

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `RealEffects::running_pids(&self) -> Vec<(String, u32)>`: the supervisor's `Running` entries.
  - `pub struct UsageState(pub Mutex<History>)`, plus `pub fn start_sampler(app: AppHandle)`, which runs a thread every `SAMPLE_SECS`.
  - `fn roots_now(sites: &SharedSites, last: &mut Roots) -> Roots`, where `struct Roots { pids: Vec<(String, u32)>, on_sites: Vec<String>, used_by: BTreeMap<Service, Vec<String>> }`.
    - It uses `try_lock`. When the lock is busy, it returns a clone of `last`.
    - `used_by` comes from `sites.needs` for the sites in `sites.on`. Mailpit's list is empty.
  - The command `dashboard() -> DashboardView` reads only `UsageState`:
    ```
    DashboardView {
      ts: Vec<u64>, cpu: Vec<f32>, mem_mb: Vec<f32>,   // totals per sample, oldest first
      total: Usage,                                    // latest sample
      rows: Vec<UsageRow>,
    }
    UsageRow {
      key: String,                                     // "app", "web", "php-8.4", "mariadb", "site:shop"
      label: String,                                   // "locaDev", "Web server", "PHP 8.4", "MariaDB", "shop.bas"
      kind: "app" | "server" | "service" | "site",
      cpu: f32, mem: u64,
      used_by: Vec<String>,                            // services only
    }
    ```
    Row order: locaDev, Web server, the PHP pools (version order), the services (`Service` order), then the sites (name order). Every on site from `on_sites` gets a row, even with no group. Rows for stopped services aren't shown.

- [ ] **Step 1: Failing tests** in `src-tauri/src/usage.rs`:
  - `sampling_with_a_busy_lock_keeps_the_last_roots`: lock the `SharedSites` mutex in the test thread. `roots_now` must return the given `last` within 100 ms.
  - `the_view_lists_on_sites_even_without_processes`: a `History` whose latest sample has `on_sites = ["blog"]` and no `Site("blog")` group gives a `site:blog` row at 0.
  - `rows_come_in_a_fixed_order`: covers the order above.
  - `services_say_who_uses_them`: `used_by[MariaDb] = ["shop"]` gives the MariaDB row `used_by == ["shop"]`.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.**
  - The sampler keeps one `sysinfo::System`. Each tick it refreshes processes with CPU and memory only, builds `ProcSample`s, calls `measure` with `std::process::id()` and `available_parallelism()`, and pushes a `Sample`.
  - It skips the first tick's push (no CPU yet).
  - It never panics the thread. Errors skip a tick.
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes. Run the app under Xvfb for 2 minutes with a site on. `dashboard` shows rows for locaDev, Web server, Mailpit and the site. `top` shows locadev under 1% CPU on average.
- [ ] **Step 5: Commit** "dashboard: sample every 5 s, dashboard command".

### Task 3: Building the SQL (core, Opus)

**Files:**
- Create: `crates/core/src/db.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub const PAGE_ROWS: u64 = 50;` and `pub const HIDDEN_DATABASES: [&str; 4] = ["information_schema", "mysql", "performance_schema", "sys"];`
  - `pub fn quote_ident(s: &str) -> String`: `` `a``b` `` for ``a`b``.
  - `pub fn is_binary_type(data_type: &str) -> bool`: covers the types listed in the small calls, in any case.
  - `#[derive(Serialize, Clone)] pub struct Column { pub name: String, pub column_type: String, pub nullable: bool, pub binary: bool, pub auto_increment: bool, pub has_default: bool }`.
  - `#[derive(Serialize, Clone)] pub struct TableInfo { pub columns: Vec<Column>, pub primary_key: Vec<String>, pub is_view: bool }`.
  - `pub fn read_only_reason(t: &TableInfo) -> Option<&'static str>`:
    - "This is a view: it can't be edited here.";
    - "This table has no primary key, so a row can't be picked out safely: it is read-only.";
    - "This table's key is binary: it is read-only here.".
  - `#[derive(Deserialize)] pub enum SortDir { Asc, Desc }`, and `#[derive(Deserialize)] pub struct RowsQuery { pub page: u64, pub sort: Option<(String, SortDir)>, pub search: String }`. Page numbers start at 0.
  - `pub struct Sql { pub text: String, pub params: Vec<Option<String>> }`.
  - `#[derive(Debug, thiserror::Error, PartialEq)] pub enum DbError { #[error("{0}")] Refused(String), #[error("{0}")] Server(String) }`.
  - `pub fn select_rows(db: &str, table: &str, t: &TableInfo, q: &RowsQuery) -> Result<(Sql, Sql), DbError>`. It returns (rows, count).
    - Rows: non-binary columns as ``CAST(`c` AS CHAR)``, binary columns as ``OCTET_LENGTH(`c`)``, in column order.
    - The search becomes `WHERE (CAST(`a` AS CHAR) LIKE ? OR …)` over the non-binary columns. With no such column, the search matches nothing.
    - `ORDER BY` the sort column, or else the primary key columns.
    - `LIMIT 50 OFFSET page*50`.
  - `pub fn update_cell(db, table, t, key: &[String], column: &str, value: Option<String>) -> Result<Sql, DbError>`.
  - `pub fn insert_row(db, table, t, values: &[(String, Option<String>)]) -> Result<Sql, DbError>`. An empty `values` gives `INSERT INTO … () VALUES ()`.
  - `pub fn delete_row(db, table, t, key: &[String]) -> Result<Sql, DbError>`.
  - Refusals (`DbError::Refused`):
    - a column, or a sort column, that isn't in `t`;
    - a write on a read-only table;
    - a binary column in an update or insert;
    - a key of the wrong length;
    - NULL for a non-null column.

- [ ] **Step 1: Failing tests** in `db.rs`:
  - `names_are_quoted_and_values_are_parameters`:
    - The table ``we`ird``, column `select`, key `["1"]` and value `'; DROP TABLE users; --` give exactly ``UPDATE `shop`.`we``ird` SET `select` = ? WHERE `id` = ? LIMIT 1``.
    - The params are `[Some(value), Some("1")]`.
    - The value appears nowhere in `text`.
  - `search_escapes_like_wildcards`: the search `100%_\` gives the param `%100\%\_\\%`, and every non-binary column appears once in the `WHERE`.
  - `rows_page_two_sorted_desc`: page 1 sorted by `name` descending gives ``ORDER BY `name` DESC LIMIT 50 OFFSET 50``. The count SQL has the same `WHERE` and no `LIMIT`.
  - `binary_columns_are_lengths_and_never_searched`.
  - `a_composite_key_names_every_part`: the key `(user_id, role_id)` gives ``WHERE `user_id` = ? AND `role_id` = ? LIMIT 1``.
  - `read_only_tables_refuse_writes`: no key, a view, and a `binary(16)` key all refuse update, insert and delete with their reason.
  - `unknown_columns_and_bad_input_are_refused`: covers each refusal above.
  - `insert_leaves_out_default_columns`: `[("name", Some("Bas"))]` gives ``INSERT INTO `shop`.`users` (`name`) VALUES (?)``.
- [ ] **Step 2: Run** `cargo test -p locadev-core db::`. Expected: FAIL.
- [ ] **Step 3: Implement** the items above. LIKE escaping replaces `\` first, then `%` and `_`.
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes.
- [ ] **Step 5: Commit** "databases: build SQL from checked names, values as parameters".

### Task 4: Talking to MariaDB (core, Opus)

**Files:**
- Create: `crates/core/src/dbclient.rs`
- Modify: `crates/core/Cargo.toml` (`mysql`), `crates/core/src/lib.rs`

**Interfaces:**
- Consumes: Task 3.
- Produces:
  - `#[derive(Serialize)] #[serde(tag = "kind", content = "value", rename_all = "lowercase")] pub enum Cell { Null, Text(String), Binary(u64) }`.
  - `#[derive(Serialize)] pub struct TableSummary { pub name: String, pub rows: Option<u64>, pub is_view: bool }`.
  - `#[derive(Serialize)] pub struct RowsPage { pub info: TableInfo, pub read_only: Option<String>, pub rows: Vec<Vec<Cell>>, pub total: u64, pub page: u64 }`.
  - `pub struct Db` with:
    - `Db::connect(port: u16) -> Result<Db, DbError>`: `127.0.0.1`, user `root`, no password, `client_found_rows(true)`, `SET NAMES utf8mb4`, a 3 s connect timeout.
    - `databases(&mut self) -> Result<Vec<String>, DbError>`: sorted, without `HIDDEN_DATABASES`.
    - `tables(&mut self, db: &str) -> Result<Vec<TableSummary>, DbError>`: refuses a db that isn't in `databases()`.
    - `table_info(&mut self, db: &str, table: &str) -> Result<TableInfo, DbError>`.
      - The columns come from `information_schema.COLUMNS`, by `ORDINAL_POSITION`.
      - The key comes from `information_schema.STATISTICS`, where `INDEX_NAME = 'PRIMARY'`, by `SEQ_IN_INDEX`.
      - `is_view` comes from `information_schema.TABLES.TABLE_TYPE = 'VIEW'`.
      - A table with no columns is refused as "There is no table <name> in <db>."
    - `rows(&mut self, db, table, q: &RowsQuery) -> Result<RowsPage, DbError>`.
    - `update_cell(…) -> Result<(), DbError>`, `insert_row(…) -> Result<(), DbError>` and `delete_row(…) -> Result<(), DbError>`. Each one calls `table_info` first, so the names are checked against the server.
      - An update or delete that affects 0 rows gives `Refused("This row is gone or its key changed. Reload the page.")`.
  - MariaDB errors become `DbError::Server(<the server's message>)`.

- [ ] **Step 1: Failing tests**, marked `#[ignore]` (they need a MariaDB on 127.0.0.1:3306 with root and no password). Each one makes its own database `locadev_test_<random>` and drops it at the end.
  - `lists_databases_without_the_system_ones`.
  - `tables_and_views_are_listed_with_a_row_estimate`.
  - `rows_come_back_as_text_sorted_and_searched`: covers a `DATE`, a `DECIMAL(8,2)`, a `NULL`, and a `BLOB` (as `Binary(n)`); sorts by a column, searches, and checks paging totals.
  - `odd_names_and_values_round_trip`: covers the table ``we`ird``, the column `a b`, the value `'; DROP TABLE x; --`, and `één 🎉`. Update, read back, insert, delete.
  - `updating_a_row_that_is_gone_says_so`.
  - `writing_the_same_value_is_not_an_error`.
  - `a_table_without_a_key_is_read_only`.
  - `a_missing_default_shows_mariadbs_message`.
- [ ] **Step 2: Run them.** Install MariaDB first: `apt-get install -y mariadb-server`, start it, and give root an empty password on TCP:

  ```bash
  mariadb -e "ALTER USER root@localhost IDENTIFIED VIA mysql_native_password USING PASSWORD(''); FLUSH PRIVILEGES;"
  ```

  Then run `cargo test -p locadev-core dbclient -- --ignored`. Expected: FAIL (no module).
- [ ] **Step 3: Implement** with `mysql::Conn` and `exec_iter`/`exec_drop` with positional params. A non-binary column's value is `Value::Bytes` → `Cell::Text` (`String::from_utf8_lossy`). A binary column's value is a length → `Cell::Binary`.
- [ ] **Step 4:** The ignored tests pass against real MariaDB. The plain `cargo test` still passes without MariaDB, and the full pre-commit list passes.
- [ ] **Step 5: Commit** "databases: client for locaDev's MariaDB".

### Task 5: Holders and the database commands (app, Opus)

**Files:**
- Create: `src-tauri/src/databases.rs`
- Modify:
  - `crates/core/src/sites.rs` (holders);
  - `src-tauri/src/newsite.rs` (`Holder::NewSite`);
  - `crates/core/src/newsite.rs`, only if its `Fx` trait passes `hold`/`release` through;
  - `src-tauri/src/lib.rs` (register the commands).

**Interfaces:**
- Consumes: Task 4.
- Produces:
  - In core:
    - `#[derive(Ord, …)] pub enum Holder { NewSite, Databases }`.
    - `Sites::held: BTreeMap<Service, BTreeSet<Holder>>`.
    - `Sites::hold(&mut self, s: Service, who: Holder) -> Result<(), String>` and `Sites::release(&mut self, s: Service, who: Holder)`.
    - A service stops on release only when no holder is left and no site that is on needs it. `desired()` counts every held service.
  - The commands in `src-tauri/src/databases.rs`:
    - `db_status() -> DbStatus { state: "on" | "off" | "missing", held: bool }`. Here `missing` means `mariadb_data_ready` is false, or the MariaDB tool isn't set up.
    - `db_start() -> Result<(), String>`: `hold(MariaDb, Databases)`. This is the only command that may start MariaDB.
    - `db_leave()`: `release(MariaDb, Databases)`.
    - `db_databases() -> Result<Vec<String>, String>`.
    - `db_tables(db: String) -> Result<Vec<TableSummary>, String>`.
    - `db_rows(db: String, table: String, query: RowsQuery) -> Result<RowsPage, String>`.
    - `db_update(db: String, table: String, key: Vec<String>, column: String, value: Option<String>) -> Result<(), String>`.
    - `db_insert(db: String, table: String, values: Vec<(String, Option<String>)>) -> Result<(), String>`.
    - `db_delete(db: String, table: String, key: Vec<String>) -> Result<(), String>`.
  - Every `db_*` data command does the same thing. In `spawn_blocking`, it takes the sites lock only to check that `mariadb` is `Running` in the supervisor, and lets go. Otherwise it gives "MariaDB is off. Start it on this page." Then it runs `Db::connect(3306)` and the call.

- [ ] **Step 1: Failing tests.**
  - In `sites.rs`:
    - `holders_let_go_independently`: NewSite and Databases both hold MariaDB. Releasing NewSite doesn't stop it, and releasing Databases then does.
    - `a_held_service_survives_the_last_site_turning_off`: update it to the new signature.
    - `releasing_what_you_never_held_does_nothing`.
  - In `databases.rs`: `db_commands_refuse_when_locadevs_mariadb_is_not_running`. A helper `fn require_mariadb(status: &[ProcStatus]) -> Result<(), String>` is tested with Stopped, Crashed, and no entry at all, plus Running.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** Move every `hold`/`release` call to the new signature. The New site run uses `Holder::NewSite`.
- [ ] **Step 4:** The tests pass. The full pre-commit list passes. Check under Xvfb with the container's MariaDB on 3306 and locaDev's off: `db_databases` refuses.
- [ ] **Step 5: Commit** "databases: commands, holders for MariaDB".

### Task 6: The Dashboard page (Opus; `frontend-design` skill)

**Files:**
- Create: `frontend/src/lib/dashboard.ts`, `frontend/src/routes/dashboard/+page.svelte`, `frontend/tests/unit/dashboard.test.ts`
- Modify: `frontend/src/lib/api.ts` (the `dashboard` type and call), `frontend/src/lib/nav.ts`, `frontend/tests/unit/nav.test.ts`

**Interfaces:**
- Consumes: Task 2's `DashboardView`, and the existing `set_site_on`.
- Produces:
  - In `dashboard.ts`:
    - `formatCpu(n: number): string`: `"0.4%"` below 10, `"12%"` from 10.
    - `formatMem(bytes: number): string`: `"84 MB"`, and `"1.2 GB"` from 1024 MB.
    - `usedByText(names: string[]): string`: `"Used by shop.bas, blog.bas"`, or `"Not used by a site"` when the list is empty.
  - NAV becomes Dashboard (`/dashboard`, `Gauge` icon), Sites (`/`), Databases (`/databases`, `Database` icon), Mail, Settings.

- [ ] **Step 1: Failing tests:**
  - `dashboard.test.ts` covers the three formatters.
  - `nav.test.ts` expects the order `['Dashboard', 'Sites', 'Databases', 'Mail', 'Settings']`, and `pageTitle('/databases')` is `'Databases'`.
- [ ] **Step 2: Run** `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement the page.**
  - Two `StatTile`s, CPU and RAM (totals). The CPU tile has a meter at `total.cpu / 100`.
  - Two `LineChart`s:
    - CPU: unit `%`, `yMax` 100, `bucketSecs` 5;
    - RAM: unit `''`, label "RAM (MB)", `bucketSecs` 5.
  - A breakdown card, one line per row: label, kind badge, CPU and RAM. Site rows have the on/off switch, built the same way as `SiteRow.svelte`'s; it calls `setSiteOn` and refreshes. Service rows show `usedByText`.
  - The page polls `dashboard()` every 5 s while it is mounted, and stops polling on destroy.
  - States:
    - loading: skeleton tiles;
    - error: an Alert with the message and a Retry button;
    - fewer than 2 samples: "Collecting numbers… the graph fills in over the next minutes" (the tiles still show).
- [ ] **Step 4:** The tests pass. The full pre-commit list passes. Check under Xvfb with screenshots: the tiles, both graphs after 1 minute, a site switch turning a site off (its row goes away on the next poll), and the dark theme.
- [ ] **Step 5: Commit** "Dashboard page: totals, 15-minute graph, breakdown with site switches".

### Task 7: The Databases page (Opus; `frontend-design` skill)

**Files:**
- Create:
  - `frontend/src/lib/databases.ts` and `frontend/tests/unit/databases.test.ts`;
  - `frontend/src/routes/databases/+page.svelte`;
  - `frontend/src/lib/databases/RowsGrid.svelte`, `frontend/src/lib/databases/CellModal.svelte` and `frontend/src/lib/databases/AddRowModal.svelte`.
- Modify: `frontend/src/lib/api.ts`

**Interfaces:**
- Consumes: Task 5's commands and types (`Cell`, `TableSummary`, `RowsPage`, `TableInfo`, `Column`, `DbStatus`).
- Produces, in `databases.ts`:
  - `type Cell = { kind: 'null' } | { kind: 'text'; value: string } | { kind: 'binary'; value: number }`, Task 4's serde shape.
  - `cellText(c: Cell, max = 200): string`:
    - `Null` → `"NULL"`;
    - `Binary(n)` → `"(binary, n bytes)"`;
    - `Text` → cut to `max` characters with `"…"`.
  - `nextSort(current: [string, 'Asc' | 'Desc'] | null, column: string): [string, 'Asc' | 'Desc'] | null`. For the same column it cycles Asc → Desc → null. A new column starts at Asc.
  - `rangeText(page: number, shown: number, total: number): string`: `"Rows 51–100 of 1,234"`, and `"No rows"` when the total is 0.
  - `keyOf(info: TableInfo, row: Cell[]): string[]`: the primary-key cells' text, in key order.
  - `editable(info: TableInfo, readOnly: string | null, column: Column): boolean`.
  - `insertValues(fields: Record<string, { mode: 'default' | 'value' | 'null'; text: string }>): [string, string | null][]`: leaves out the `default` fields.

- [ ] **Step 1: Failing tests** in `databases.test.ts`:
  - each helper's cases above;
  - `keyOf` with a composite key in a different order from the columns;
  - `editable` is false for a binary column, and false on a read-only table.
- [ ] **Step 2: Run** `npm test`. Expected: FAIL.
- [ ] **Step 3: Implement the page**, using URL params `?db=` and `&table=`, the way `/site?name=` works:
  - **Status first.**
    - `off`: a Card "MariaDB is off" with **Start MariaDB**.
    - `missing`: "MariaDB isn't set up yet" with a link to Sites.
    - On leaving the page, call `db_leave`.
  - **Database list:** an EmptyState "No databases yet: they are made when a site that uses MariaDB turns on."
  - **Table list:** name, about N rows, and a "view" badge.
  - **Rows grid:**
    - a sticky header with sort arrows (`aria-sort`);
    - a search Input (applied 300 ms after typing stops);
    - Prev/Next with `rangeText`;
    - when the table is read-only, an Alert with its reason above the grid;
    - NULL in muted italics; binary muted.
  - **CellModal:** column name and type, a textarea, the NULL checkbox when the column is nullable, and Save/Cancel.
  - **AddRowModal:** per field, Default / Value / NULL.
  - **Delete:** a trash button per row, with the confirm Modal.
  - After a write, reload the page of rows. Errors show in an Alert in the modal, or on the page.
  - States: loading skeletons; error Alerts with Retry; empty table ("This table has no rows" with **Add row**); a search with no hits ("No rows contain "x"").
- [ ] **Step 4:** The tests pass. The full pre-commit list passes. Check under Xvfb against the container's MariaDB, run as locaDev's `mariadb` (put the system `mariadbd` where locaDev's tool path expects it, or symlink it). Then go through:
  - browse to a table;
  - sort and search for `100%`;
  - edit a cell, set NULL, add a row with defaults, delete a row;
  - open a table with no key, which reads "read-only";
  - with MariaDB off, the page offers Start; leave the page, and MariaDB stops.

  Take screenshots in light and dark.
- [ ] **Step 5: Commit** "Databases page: tables, rows, edit, add and delete".

### Task 8: Spec, review, rulings, handoff

- [ ] **Step 1: Spec.** Check §6.13 and §12 still match what was built. Correct them where a ruling changed a call.
- [ ] **Step 2: Whole-branch review** (`superpowers:requesting-code-review`, Opus), with the Review Focus. One fix pass, each fix with a test that failed first.
- [ ] **Step 3: Write `docs/superpowers/plans/2026-12-18-m4-rulings.md`** in the M3 format: rulings, review fixes, the checks under Xvfb and against real MariaDB.
- [ ] **Step 4: Update the handoff** to "M4 done, M5 next", with the owner's checks on the PC:
  - The Dashboard, with nothing on: locaDev, Web server and Mailpit show, and the totals are small (locaDev under 1% CPU).
  - Turn on a Laravel site with Vite and MariaDB: rows appear for the site, PHP and MariaDB within 5 s, and the graph rises. Turning the site off with its switch on the Dashboard removes its row.
  - Task Manager's numbers for nginx, php-cgi and mariadbd are roughly what the Dashboard shows.
  - Databases: open the site's database, sort, search, edit a cell, add a row, delete a row. Check the change in PhpStorm's database view.
  - With an installed MySQL service on 3306 and locaDev's MariaDB off, the Databases page shows nothing from MySQL, and Start says the port is taken.
- [ ] **Step 5: Verification** (`superpowers:verification-before-completion`): the full pre-commit list passes, and the ignored MariaDB tests pass. Push the branch.
