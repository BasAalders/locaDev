// Shell state shared by the top bar, the sidebar and the command palette.
import { writable } from 'svelte/store';

const COLLAPSE_KEY = 'locadev-sidebar-collapsed';

export const paletteOpen = writable(false);

function initialCollapsed(): boolean {
	try {
		return localStorage.getItem(COLLAPSE_KEY) === 'true';
	} catch {
		return false;
	}
}

/** The sidebar shows icons only. Kept in the window's storage. */
export const sidebarCollapsed = writable(typeof window === 'undefined' ? false : initialCollapsed());
sidebarCollapsed.subscribe((v) => {
	if (typeof window === 'undefined') return;
	try {
		localStorage.setItem(COLLAPSE_KEY, String(v));
	} catch {
		// Blocked storage: the choice lasts until the window closes.
	}
});
