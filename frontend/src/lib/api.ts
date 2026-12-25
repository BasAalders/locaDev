// Typed wrappers around the Tauri commands (src-tauri/src/commands.rs).
import { invoke } from '@tauri-apps/api/core';

/** A site's type (M6). */
export type SiteKind = 'laravel' | 'php' | 'wordpress' | 'node' | 'proxy';

export interface SiteView {
	name: string;
	url: string;
	path: string;
	php: string;
	kind: SiteKind;
	on: boolean;
	/** Services its .env asks for: "MariaDB", "Meilisearch", "Redis". */
	services: string[];
	share: ShareView | null;
}

/** A site's share to phone. */
export interface ShareView {
	/** stopped: the tunnel is gone (network lost); `error` has cloudflared's last lines. */
	state: 'starting' | 'on' | 'stopped';
	url: string | null;
	/** Only on the details page. */
	qr_svg: string | null;
	/** The site's Vite is proxied, so styles from Vite reach the phone. */
	vite: boolean;
	/** Vite runs now but the share started without it. */
	vite_changed: boolean;
	error: string | null;
}

export interface ServiceView {
	label: string;
	running: boolean;
}

export interface ProcView {
	name: string;
	state: 'running' | 'crashed' | 'stopped';
	last_lines: string[];
}

export type InstallWhich = 'composer' | 'npm';

export interface InstallView {
	which: InstallWhich;
	running: boolean;
	ok: boolean | null;
}

export interface SiteDetails {
	name: string;
	url: string;
	path: string;
	php: string;
	on: boolean;
	env_found: boolean;
	services: ServiceView[];
	procs: ProcView[];
	/** Commands not run and .env settings not acted on, with why. */
	skipped: string[];
	/** Dev processes that could not start at the last turn-on. */
	start_errors: string[];
	missing_vendor: boolean;
	missing_node_modules: boolean;
	install: InstallView | null;
	share: ShareView | null;
	/** The .env switch (design §6.12). */
	env_switch: EnvSwitch;
	kind: SiteKind;
	/** "Send dumps to locaDev". */
	dumps: boolean;
	/** "Start MariaDB with this site". */
	mariadb: boolean;
	/** A Node site's dev server port; null until it first turns on. */
	port: number | null;
	/** A Node site's framework: "Next.js", "Nuxt", "Vite" or "unknown". */
	framework: string | null;
	/** Why Share is not offered for this site. */
	share_blocked: string | null;
	/** WordPress sites only. */
	wordpress: WpView | null;
	/** "Run the scheduler" (Laravel). */
	scheduler: boolean;
	/** The Commands card's last command. */
	command: CommandView | null;
	/** The Logs card's sources for this site's kind. */
	logs: LogSource[];
}

/** One address setting in wp-config.php that is not the site's own. */
export interface AddressFix {
	key: string;
	now: string;
}

/** The last Bring in that failed after Load, or a Fix address that failed
 * after its backup copy: what can be put back. */
export interface RestoreView {
	/** null when only wp-config.php goes back. */
	sql: string | null;
	config: string | null;
	/** An import step's id, or 'fix-address'. */
	failed_step: string;
	/** What happened, in plain sentences. */
	message: string;
}

export interface WpView {
	/** The database wp-config.php names, when it is on this PC. */
	database: string | null;
	/** DB_HOST when the database is on another server. */
	remote_host: string | null;
	admin_url: string;
	address_fixes: AddressFix[];
	has_config: boolean;
	restore: RestoreView | null;
}

export interface ImportPreview {
	/** The address in the file; null when it has none. */
	old: string | null;
	new: string;
	database: string;
	address_fixes: AddressFix[];
}

export type ImportStep = 'backup' | 'fix-config' | 'load' | 'change-address' | 'flush';

/** The `wp-import` event. */
export interface ImportEvent {
	step: ImportStep;
	state: StepState;
}

export const wpImportPreview = (name: string, file: string) => invoke<ImportPreview>('wp_import_preview', { name, file });
export const wpBringIn = (name: string, file: string, old: string, fixConfig: boolean) =>
	invoke<void>('wp_bring_in', { name, file, old, fixConfig });
export const wpRestore = (name: string) => invoke<void>('wp_restore', { name });
export const wpRestoreDismiss = (name: string) => invoke<void>('wp_restore_dismiss', { name });
export const wpFixAddress = (name: string) => invoke<void>('wp_fix_address', { name });
export const openWpAdmin = (name: string) => invoke<void>('open_wp_admin', { name });

/** A script from package.json or composer.json. */
export interface Script {
	source: 'npm' | 'composer';
	name: string;
}

export type SiteCommand =
	| { kind: 'npm'; script: string }
	| { kind: 'composer'; script: string }
	| { kind: 'artisan'; line: string };

export interface CommandView {
	/** `npm run build`, `php artisan migrate`. */
	label: string;
	running: boolean;
	/** null while running or when stopped. */
	ok: boolean | null;
	stopped: boolean;
}

export const siteScripts = (name: string) => invoke<Script[]>('site_scripts', { name });
/** Output goes to the `command` tab of `site_output`; ends with `site-command-done`. */
export const runSiteCommand = (name: string, command: SiteCommand) =>
	invoke<void>('run_site_command', { name, command });
export const stopSiteCommand = (name: string) => invoke<void>('stop_site_command', { name });
/** A site row's git: branch (null = detached HEAD) and changed files. */
export interface GitBrief {
	branch: string | null;
	changed: number;
}

export interface GitFile {
	/** git's two status letters: " M", "??", "R ". */
	code: string;
	path: string;
}

export interface GitStatus {
	branch: string | null;
	upstream: string | null;
	upstream_gone: boolean;
	ahead: number;
	behind: number;
	no_commits: boolean;
	changed: number;
	/** The first 50. */
	files: GitFile[];
}

export interface GitRun {
	ok: boolean;
	output: string;
}

/** Sites whose folder is a git repo; empty without git. */
export const gitOverview = () => invoke<Record<string, GitBrief>>('git_overview');
/** null: not a repo, or git is missing. */
export const gitStatus = (name: string) => invoke<GitStatus | null>('git_status', { name });
export const gitPull = (name: string) => invoke<GitRun>('git_pull', { name });
export const gitFetch = (name: string) => invoke<GitRun>('git_fetch', { name });
export interface Snapshot {
	/** The file name: what restore and delete take. */
	file: string;
	db: string;
	/** YYYYMMDD-HHMMSS, UTC. */
	stamp: string;
	label: string | null;
	size: number;
	/** Taken by Restore. */
	auto: boolean;
	/** Taken of another database than the site uses now. */
	other_db: boolean;
}

export interface SnapView {
	/** null: the site has no database on this PC. */
	db: string | null;
	snapshots: Snapshot[];
	busy: boolean;
}

export const snapshotList = (name: string) => invoke<SnapView>('snapshot_list', { name });
/** Returns the new file name. */
export const snapshotTake = (name: string, label: string) => invoke<string>('snapshot_take', { name, label });
/** `db`: the database the confirmation named; refused when the site uses another by now.
 * Resolves to a note when the automatic snapshot was skipped (no database yet). */
export const snapshotRestore = (name: string, file: string, db: string) => invoke<string | null>('snapshot_restore', { name, file, db });
export const snapshotDelete = (name: string, file: string) => invoke<void>('snapshot_delete', { name, file });

// Site backups: files and database together.
export interface Backup {
	id: string;
	label: string | null;
	/** Seconds since 1970. */
	created: number;
	keep: boolean;
	/** Taken by a restore. */
	auto: boolean;
	/** null: files only. */
	db: string | null;
	size: number;
	/** null: kept. */
	days_left: number | null;
}
export interface BackupView {
	backups: Backup[];
	busy: boolean;
	/** A restore stopped halfway: the backup that has the site as it was. */
	halfway: string | null;
}
export interface BackupPreview {
	/** Files added since the backup, the first 100. */
	removed: string[];
	removed_count: number;
	db: string | null;
}
export interface BackupRestored {
	written: number;
	removed: number;
	notes: string[];
}
export const backupList = (name: string) => invoke<BackupView>('backup_list', { name });
export const backupTake = (name: string, label: string) => invoke<string>('backup_take', { name, label });
export const backupPreview = (name: string, id: string) => invoke<BackupPreview>('backup_preview', { name, id });
export const backupRestore = (name: string, id: string) => invoke<BackupRestored>('backup_restore', { name, id });
export const backupKeep = (name: string, id: string) => invoke<void>('backup_keep', { name, id });
export const backupDelete = (name: string, id: string) => invoke<void>('backup_delete', { name, id });

export interface EnvOpen {
	exists: boolean;
	text: string;
	/** Fingerprint of the file as opened; Save sends it back. */
	hash: string;
	/** No .env, but a .env.example to make one from. */
	example: boolean;
}

export const envOpen = (name: string) => invoke<EnvOpen>('env_open', { name });
/** Rejects with `{kind: 'changed'}` when the file changed on disk, or `{kind: 'error', message}`. Returns the new hash. */
export const envSave = (name: string, text: string, hash: string) => invoke<string>('env_save', { name, text, hash });
export const envCreate = (name: string) => invoke<EnvOpen>('env_create', { name });
export const setSiteScheduler = (name: string, on: boolean) => invoke<void>('set_site_scheduler', { name, on });

/** One .env key the switch changes (off) or changed (on). `from` null: the key was missing. */
export interface EnvChange {
	key: string;
	from: string | null;
	to: string;
}

export interface EnvSwitch {
	env_found: boolean;
	on: boolean;
	changes: EnvChange[];
	/** bootstrap/cache/config.php exists: Laravel ignores .env until config:clear. */
	config_cached: boolean;
}

export interface OutputChunk {
	text: string;
	offset: number;
}

export interface SettingsView {
	version: string;
	commit: string;
	data_dir: string;
	default_php: string;
	projects_dir: string;
	logs_dir: string;
	start_with_windows: boolean;
	start_with_windows_error: string | null;
	installed_php: string[];
	ports: PortInfo[];
}

export type PortState = 'ours' | 'free' | 'taken';

export interface PortInfo {
	port: number;
	what: string;
	state: PortState;
}

export interface PortInUse {
	port: number;
	owner: string | null;
}

export interface SetupStatus {
	needed: boolean;
	/** A web-server part is missing: nothing is served until setup runs. Otherwise only tools an update added are missing. */
	first_run: boolean;
	busy_ports: PortInUse[];
	nginx_running: boolean;
	error: string | null;
	/** Problems at start that don't stop the app. */
	warnings: string[];
}

export interface SetupProgress {
	step: string;
	done: number;
	total: number;
	bytes: number;
	size: number;
}

export const getSettings = () => invoke<SettingsView>('get_settings');
export const setProjectsDir = (path: string) => invoke<void>('set_projects_dir', { path });
export const setStartWithWindows = (on: boolean) => invoke<void>('set_start_with_windows', { on });
export const openDataFolder = () => invoke<void>('open_data_folder');
export const openLogsFolder = () => invoke<void>('open_logs_folder');
export const setupStatus = () => invoke<SetupStatus>('setup_status');
export const runSetup = () => invoke<void>('run_setup');
export const startServices = () => invoke<void>('start_services');
export const listSites = () => invoke<SiteView[]>('list_sites');
/** Rejects with `{kind: 'taken', name}` or `{kind: 'error', message}`. */
export const addSite = (path: string, wanted: string | null) => invoke<string>('add_site', { path, wanted });
export type BatchItem =
	| { kind: 'added'; name: string }
	| { kind: 'taken'; name: string }
	| { kind: 'empty' }
	| { kind: 'error'; message: string };
/** Several folders with one hosts change (one Windows prompt); results in order. */
export const addSites = (paths: string[]) => invoke<BatchItem[]>('add_sites', { paths });
export type Inner = { path: string; name: string; added: boolean };
export type Inside = { isProject: boolean; projects: Inner[] };
export const lookInside = (path: string) => invoke<Inside>('look_inside', { path });
export const removeSite = (name: string) => invoke<void>('remove_site', { name });
export const setSiteOn = (name: string, on: boolean) => invoke<void>('set_site_on', { name, on });
export const setSiteKind = (name: string, kind: SiteKind) => invoke<void>('set_site_kind', { name, kind });
export const setSiteMariadb = (name: string, on: boolean) => invoke<void>('set_site_mariadb', { name, on });
export const setSiteDumps = (name: string, on: boolean) => invoke<void>('set_site_dumps', { name, on });

/** One dump() from a site (crates/core/src/dumps.rs). */
export interface Dump {
	/** The site's name without `.bas`, when known. */
	site: string | null;
	file: string;
	line: number;
	/** Unix seconds. */
	time: number;
	/** VarDumper's HTML. */
	html: string;
}
export const dumpsList = () => invoke<Dump[]>('dumps_list');
export const dumpsClear = () => invoke<void>('dumps_clear');
/** Returns the keys Restore left because the owner changed them. */
export const setEnvSwitch = (name: string, on: boolean) => invoke<string[]>('set_env_switch', { name, on });
export const openSite = (name: string) => invoke<void>('open_site', { name });
export const openFolder = (name: string) => invoke<void>('open_folder', { name });
export const openTerminal = (name: string) => invoke<void>('open_terminal', { name });
export const openInPhpStorm = (name: string) => invoke<void>('open_in_phpstorm', { name });
export const shareSite = (name: string) => invoke<void>('share_site', { name });
export const stopShare = (name: string) => invoke<void>('stop_share', { name });
export const shareNoticeNeeded = () => invoke<boolean>('share_notice_needed');
export const shareNoticeSeen = () => invoke<void>('share_notice_seen');
export const siteDetails = (name: string) => invoke<SiteDetails>('site_details', { name });
/** `tab`: a process name, `logs` or `install`. */
export const siteOutput = (name: string, tab: string, offset: number) =>
	invoke<OutputChunk>('site_output', { name, tab, offset });
export const installDeps = (name: string, which: InstallWhich) => invoke<void>('install_deps', { name, which });
export const openMailInbox = () => invoke<void>('open_mail_inbox');
/** Mailpit's inbox, on this PC only. */
export const MAIL_URL = 'http://127.0.0.1:8025';

export type Kit = 'none' | 'react' | 'vue' | 'svelte' | 'livewire';
export type Tests = 'pest' | 'phpunit';
export type Step =
	| 'create'
	| 'tests'
	| 'scout'
	| 'database'
	| 'npm-install'
	| 'build'
	| 'migrate'
	| 'add-site'
	| 'download'
	| 'config'
	| 'install';
export type StepState = 'pending' | 'running' | 'done' | 'failed' | 'cancelled';

export interface NewSiteOptions {
	name: string;
	php: string;
	kit: Kit;
	tests: Tests;
	scout: boolean;
}

/** Where and as what a new site is made. */
export interface Target {
	name: string;
	url: string;
	folder: string;
	database: string;
}

export interface StepView {
	id: Step;
	label: string;
	state: StepState;
}

export interface NewSiteView {
	target: Target;
	/** What is being made. */
	kind: SiteKind;
	steps: StepView[];
	running: boolean;
	/** Why it stopped: the failed step's message, or "Cancelled.". */
	error: string | null;
	added: boolean;
	deleted: boolean;
	/** A failed Create may not have made the folder. */
	folder_exists: boolean;
	/** Delete folder is running. */
	deleting: boolean;
	/** A new WordPress site's admin password: only once it is added. */
	admin_password: string | null;
	/** A new WordPress site's wp-admin address. */
	admin_url: string | null;
	admin_user: string | null;
}

export interface NewSiteChoices {
	php_versions: string[];
	default_php: string;
	projects_dir: string;
	/** The tools a new site needs that Setup has not installed yet. */
	needs_setup: string | null;
	/** The same for a new WordPress site (MariaDB, WP-CLI). */
	needs_setup_wp: string | null;
}

export const newSiteOptions = () => invoke<NewSiteChoices>('new_site_options');
/** Rejects with a sentence when the name or folder can't be used. */
export type NodeTemplate = 'next' | 'nuxt' | 'vite-react' | 'vite-vue' | 'vite-svelte';
export interface NewNodeOptions {
	name: string;
	template: NodeTemplate;
}
export const newNodeCheck = (name: string) => invoke<Target>('new_node_check', { name });
export const createNewNodeApp = (options: NewNodeOptions) => invoke<void>('create_new_node_app', { options });
export interface NewWpOptions {
	name: string;
	php: string;
	title: string;
	admin_user: string;
	admin_email: string;
}
export const newWpCheck = (name: string) => invoke<Target>('new_wp_check', { name });
export const createNewWordPress = (options: NewWpOptions) => invoke<void>('create_new_wordpress', { options });
export const newSiteCheck = (name: string) => invoke<Target>('new_site_check', { name });
export const createNewSite = (options: NewSiteOptions) => invoke<void>('create_new_site', { options });
export const newSiteStatus = () => invoke<NewSiteView | null>('new_site_status');
export const newSiteOutput = (step: Step, offset: number) => invoke<OutputChunk>('new_site_output', { step, offset });
export const cancelNewSite = () => invoke<void>('cancel_new_site');
export const newSiteDeleteFolder = () => invoke<void>('new_site_delete_folder');
export const newSiteAddAnyway = () => invoke<void>('new_site_add_anyway');
export const newSiteDismiss = () => invoke<void>('new_site_dismiss');

export interface Missing {
	name: string;
	winget: string;
}

export interface UpdateStatus {
	current: string;
	commit: string;
	available: { version: string; notes: string } | null;
	missing: Missing[];
	last_check: number | null;
	error: string | null;
	running: boolean;
}

export const updateStatus = () => invoke<UpdateStatus>('update_status');
export const checkUpdate = () => invoke<UpdateStatus>('check_update');
export const installUpdate = () => invoke<void>('install_update');

// Dashboard (src-tauri/src/usage.rs).
export interface Usage {
	/** Percent of the whole PC. */
	cpu: number;
	/** Bytes (working set). */
	mem: number;
}

export interface UsageRow {
	key: string;
	label: string;
	kind: 'app' | 'server' | 'service' | 'site';
	cpu: number;
	mem: number;
	/** Services only: the on sites that use it (names without .bas). */
	used_by: string[];
}

export interface DashboardView {
	/** Unix seconds, one per sample (every 5 s, the last 15 minutes). */
	ts: number[];
	cpu: number[];
	mem_mb: number[];
	total: Usage;
	rows: UsageRow[];
}

export const dashboard = () => invoke<DashboardView>('dashboard');

// Databases (src-tauri/src/databases.rs, crates/core/src/dbclient.rs).
export interface DbStatus {
	/** missing: MariaDB was never set up. */
	state: 'on' | 'off' | 'missing';
	/** This page started MariaDB and keeps it running. */
	held: boolean;
}

export type Cell = { kind: 'null' } | { kind: 'text'; value: string } | { kind: 'binary'; value: number };

export interface Column {
	name: string;
	column_type: string;
	nullable: boolean;
	binary: boolean;
	auto_increment: boolean;
	has_default: boolean;
}

export interface TableInfo {
	columns: Column[];
	primary_key: string[];
	is_view: boolean;
}

export interface TableSummary {
	name: string;
	/** MariaDB's estimate; null for views. */
	rows: number | null;
	is_view: boolean;
}

export type SortDir = 'Asc' | 'Desc';

export interface RowsQuery {
	/** Starts at 0. */
	page: number;
	sort: [string, SortDir] | null;
	search: string;
}

export interface RowsPage {
	info: TableInfo;
	/** Why rows can't be changed here, or null. */
	read_only: string | null;
	rows: Cell[][];
	total: number;
	page: number;
}

export const dbStatus = () => invoke<DbStatus>('db_status');
export const dbStart = () => invoke<void>('db_start');
export const dbLeave = () => invoke<void>('db_leave');
export const dbDatabases = () => invoke<string[]>('db_databases');
export const dbTables = (db: string) => invoke<TableSummary[]>('db_tables', { db });
export const dbRows = (db: string, table: string, query: RowsQuery) => invoke<RowsPage>('db_rows', { db, table, query });
/** A row's key as [column, value] pairs, in key order. */
export type RowKey = [string, string][];

export const dbUpdate = (db: string, table: string, key: RowKey, column: string, value: string | null) =>
	invoke<void>('db_update', { db, table, key, column, value });
export const dbInsert = (db: string, table: string, values: [string, string | null][]) =>
	invoke<void>('db_insert', { db, table, values });
export const dbDelete = (db: string, table: string, key: RowKey) => invoke<void>('db_delete', { db, table, key });

// PHP page (src-tauri/src/php.rs, pathcmd.rs).
export interface PhpVersion {
	minor: string;
	/** `8.4.15`, from php.exe; null when it could not be read. */
	version: string | null;
	/** php.ini loads Xdebug. */
	xdebug: boolean;
	default: boolean;
	sites: string[];
	on_sites: string[];
	/** A newer patch release PHP's list offers. */
	update: string | null;
}

export interface PhpOverview {
	installed: PhpVersion[];
	available: string[];
	list_error: string | null;
}

export interface IniSettings {
	memory_limit: string;
	upload_size: string;
	max_execution_time: string;
}

export interface PhpExtension {
	name: string;
	on: boolean;
}

export interface IniView {
	path: string;
	settings: IniSettings;
	extensions: PhpExtension[];
	running: boolean;
}

export type PathTool = 'Php' | 'Composer' | 'Node';

export interface Found {
	entry: string;
	dir: string;
	tools: PathTool[];
	system: boolean;
	others: number;
}

export interface FoundView {
	found: Found;
	version: string | null;
}

export interface PathStatus {
	on: boolean;
	system_changed: boolean;
	shims_ready: boolean;
	can_build_shims: boolean;
	found: FoundView[];
	shadowed: string[];
	system_conflicts: Found[];
	lost_on_restore: string[];
	error: string | null;
}

export const phpOverview = () => invoke<PhpOverview>('php_overview');
export const phpInstall = (minor: string) => invoke<void>('php_install', { minor });
export const phpUpdate = (minor: string) => invoke<void>('php_update', { minor });
export const phpRemove = (minor: string) => invoke<void>('php_remove', { minor });
export const phpSetDefault = (minor: string) => invoke<void>('php_set_default', { minor });
export const setSitePhp = (name: string, minor: string) => invoke<void>('set_site_php', { name, minor });
export const phpIni = (minor: string) => invoke<IniView>('php_ini', { minor });
export const phpIniSet = (minor: string, settings: IniSettings) => invoke<void>('php_ini_set', { minor, settings });
export const phpExtensionSet = (minor: string, name: string, on: boolean) =>
	invoke<void>('php_extension_set', { minor, name, on });
export const phpIniEdit = (minor: string) => invoke<void>('php_ini_edit', { minor });
export const phpRestart = (minor: string) => invoke<void>('php_restart', { minor });
export const phpXdebug = (minor: string) => invoke<boolean>('php_xdebug', { minor });
export const phpSetXdebug = (minor: string, on: boolean) => invoke<void>('php_set_xdebug', { minor, on });
export const buildShims = () => invoke<void>('build_shims');
export const pathStatus = () => invoke<PathStatus>('path_status');
export const pathSwitchOn = () => invoke<void>('path_switch_on');
export const pathFixSystem = () => invoke<void>('path_fix_system');
export const pathRestore = () => invoke<void>('path_restore');
export const phpVersions = () => invoke<string[]>('php_versions');

// Proxy sites (M7 feature 6).
export interface ProxyTarget {
	name: string;
	url: string;
}
export const proxyCheck = (name: string) => invoke<ProxyTarget>('proxy_check', { name });
/** Adds the site and turns it on; returns its name. */
export const addProxySite = (name: string, port: number) => invoke<string>('add_proxy_site', { name, port });
export const setProxyPort = (name: string, port: number) => invoke<void>('set_proxy_port', { name, port });

// A site's logs (M7 feature 8).
export interface LogSource {
	/** "laravel", "nginx-error", "nginx-access" or "php". */
	id: string;
	label: string;
}
export interface LogChunk extends OutputChunk {
	/** Sent back with the next read, so a replaced file is noticed. */
	mark: string;
	/** The file was cleared or replaced: `text` is from its start. */
	restarted: boolean;
}
export const siteLog = (name: string, source: string, offset: number, mark: string) =>
	invoke<LogChunk>('site_log', { name, source, offset, mark });
export const clearSiteLog = (name: string, source: string) => invoke<void>('clear_site_log', { name, source });
export const openSiteLog = (name: string, source: string) => invoke<void>('open_site_log', { name, source });

// Doctor (M7 feature 11).
export type DoctorFix = 'restart-web-server' | 'write-hosts' | 'renew-certs' | 'set-up';
export interface DoctorCheck {
	id: string;
	title: string;
	state: 'ok' | 'warn' | 'problem';
	detail: string;
	fix: DoctorFix | null;
}
export const doctorChecks = () => invoke<DoctorCheck[]>('doctor_checks');
export const doctorFix = (fix: DoctorFix) => invoke<void>('doctor_fix', { fix });
