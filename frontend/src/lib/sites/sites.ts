// Sites page logic, kept out of the components so it can be tested.
import { addSite, type SiteView } from '$lib/api';

export type AddOutcome =
	| { kind: 'added'; name: string }
	| { kind: 'taken'; name: string; suggestion: string }
	| { kind: 'empty' }
	| { kind: 'error'; message: string };

export function summary(sites: SiteView[]): string {
	const on = sites.filter((s) => s.on).length;
	return `${sites.length} ${sites.length === 1 ? 'site' : 'sites'} · ${on} on`;
}

export function switchLabel(s: SiteView): string {
	return `Turn ${s.name} ${s.on ? 'off' : 'on'}`;
}

/** `shop` → `shop-2`, `shop-2` → `shop-3`. */
export function suggestName(taken: string): string {
	const m = /^(.*)-(\d+)$/.exec(taken);
	return m ? `${m[1]}-${Number(m[2]) + 1}` : `${taken}-2`;
}

/** What Rust sent back (a string, or `{kind, message}`), as a sentence. */
export function errorMessage(e: unknown): string {
	if (typeof e === 'string') return e;
	if (e instanceof Error) return e.message;
	if (e && typeof e === 'object' && 'message' in e && typeof e.message === 'string') return e.message;
	return 'Something went wrong.';
}

export async function addFolder(path: string, wanted?: string): Promise<AddOutcome> {
	try {
		const name = await addSite(path, wanted ?? null);
		return { kind: 'added', name };
	} catch (e) {
		if (e && typeof e === 'object' && 'kind' in e && e.kind === 'taken' && 'name' in e && typeof e.name === 'string') {
			return { kind: 'taken', name: e.name, suggestion: suggestName(e.name) };
		}
		if (e && typeof e === 'object' && 'kind' in e && e.kind === 'empty') return { kind: 'empty' };
		return { kind: 'error', message: errorMessage(e) };
	}
}
