// Typed wrappers around the Tauri commands (src-tauri/src/commands.rs).
import { invoke } from '@tauri-apps/api/core';

export interface SiteView {
	name: string;
	url: string;
	path: string;
	php: string;
	on: boolean;
	/** Services its .env asks for: "MariaDB", "Meilisearch". */
	services: string[];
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
export const removeSite = (name: string) => invoke<void>('remove_site', { name });
export const setSiteOn = (name: string, on: boolean) => invoke<void>('set_site_on', { name, on });
export const openSite = (name: string) => invoke<void>('open_site', { name });
export const openFolder = (name: string) => invoke<void>('open_folder', { name });
export const siteDetails = (name: string) => invoke<SiteDetails>('site_details', { name });
/** `tab`: a process name, `logs` or `install`. */
export const siteOutput = (name: string, tab: string, offset: number) =>
	invoke<OutputChunk>('site_output', { name, tab, offset });
export const installDeps = (name: string, which: InstallWhich) => invoke<void>('install_deps', { name, which });
export const openMailInbox = () => invoke<void>('open_mail_inbox');
/** Mailpit's inbox, on this PC only. */
export const MAIL_URL = 'http://127.0.0.1:8025';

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
