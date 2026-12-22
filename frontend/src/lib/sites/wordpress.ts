// WordPress screens' logic (New WordPress site, Bring in a database), kept
// out of the components so it can be tested.
import type { ImportPreview, ImportStep, StepState } from '$lib/api';

/** The New WordPress site dialog's defaults for a name. */
export function wpDefaults(name: string): { title: string; admin_user: string; admin_email: string } {
	const words = name.trim().replace(/-/g, ' ');
	return {
		title: words.charAt(0).toUpperCase() + words.slice(1),
		admin_user: 'admin',
		admin_email: `admin@${name.trim()}.bas`
	};
}

/** What Bring in warns about before it runs. */
export function bringInWarnings(p: ImportPreview): string[] {
	const out = [`This replaces everything in the database "${p.database}".`];
	const addresses = new Set<string>();
	for (const f of p.address_fixes) {
		if (f.key === 'COOKIE_DOMAIN') continue;
		if (addresses.has(f.now)) continue;
		addresses.add(f.now);
		out.push(`wp-config.php sets the address to ${f.now}`);
	}
	for (const f of p.address_fixes) {
		if (f.key === 'COOKIE_DOMAIN') out.push(`wp-config.php sets the cookie domain to ${f.now}`);
	}
	return out;
}

const LABELS: Record<ImportStep, string> = {
	backup: 'Back up',
	'fix-config': 'Fix wp-config.php',
	load: 'Load',
	'change-address': 'Change address',
	flush: 'Flush'
};

/** Bring in's steps, as the app runs them (Change address may be skipped
 * when the address is already the site's: it then stays pending). */
export function importStepLabels(fix: boolean): { id: ImportStep; label: string }[] {
	const ids: ImportStep[] = fix ? ['backup', 'fix-config', 'load', 'change-address', 'flush'] : ['backup', 'load', 'change-address', 'flush'];
	return ids.map((id) => ({ id, label: LABELS[id] }));
}

/** Whether two addresses are the same, ignoring a trailing slash. */
export function sameAddress(a: string, b: string): boolean {
	return a.trim().replace(/\/+$/, '') === b.trim().replace(/\/+$/, '');
}

/** What a stopped Bring in says about the state it left, from its steps. */
export function bringInFailedNote(states: Partial<Record<ImportStep, StepState>>): string {
	const touched = states.load !== undefined && states.load !== 'pending';
	if (!touched) return 'Nothing was changed.';
	if (states.flush === 'failed') {
		return 'The data is already in: only clearing the caches failed. You can keep it, or put the old database back.';
	}
	const withConfig = states['fix-config'] === 'done' ? ', with the old wp-config.php' : '';
	return `The database was changed. You can put the old one back${withConfig}.`;
}
