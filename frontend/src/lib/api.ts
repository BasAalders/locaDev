// Typed wrappers around the Tauri commands (src-tauri/src/commands.rs).
import { invoke } from '@tauri-apps/api/core';

export interface AppInfo {
	version: string;
	commit: string;
	data_dir: string;
}

export const appInfo = () => invoke<AppInfo>('app_info');
