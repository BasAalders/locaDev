// The update status, shared by Settings and the sidebar badge.
import { listen } from '@tauri-apps/api/event';
import { writable } from 'svelte/store';
import { updateStatus, type UpdateStatus } from '$lib/api';

export const update = writable<UpdateStatus | null>(null);

/** Reads the status now and follows the app's hourly checks. */
export function watchUpdate(): () => void {
	void updateStatus()
		.then((s) => update.set(s))
		.catch(() => {});
	const stop = listen<UpdateStatus>('update-status', (e) => update.set(e.payload));
	return () => void stop.then((u) => u());
}

/** "5 minutes ago" style text for the last check. */
export function ago(secs: number | null, now = Date.now() / 1000): string {
	if (!secs) return 'not yet';
	const d = Math.max(0, Math.round(now - secs));
	if (d < 60) return 'just now';
	if (d < 3600) return `${Math.round(d / 60)} min ago`;
	return `${Math.round(d / 3600)} h ago`;
}
