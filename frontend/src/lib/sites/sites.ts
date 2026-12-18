// Sites page logic, kept out of the components so it can be tested.
import { addSite, addSites, lookInside, type Inner, type Inside, type SetupStatus, type SiteView } from '$lib/api';

export type AddOutcome =
	| { kind: 'added'; name: string }
	| { kind: 'taken'; name: string; suggestion: string }
	| { kind: 'empty' }
	| { kind: 'error'; message: string };

export function summary(sites: SiteView[]): string {
	const on = sites.filter((s) => s.on).length;
	return `${sites.length} ${sites.length === 1 ? 'site' : 'sites'} · ${on} on`;
}

/** A first run must go to setup; tools added by an update are offered, and
 * the sites keep being served meanwhile. */
export function setupAction(s: SetupStatus): 'redirect' | 'offer' | null {
	if (!s.needed) return null;
	return s.first_run ? 'redirect' : 'offer';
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

const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** Adds dropped folders together; names what was added and what was not, per folder. */
export async function addFolders(paths: string[]): Promise<{ added: string[]; problems: string[] }> {
	const items = await addSites(paths);
	const added: string[] = [];
	const problems: string[] = [];
	items.forEach((item, i) => {
		const folder = folderName(paths[i] ?? '');
		if (item.kind === 'added') added.push(item.name);
		else if (item.kind === 'taken')
			problems.push(`${folder}: a site called ${item.name} already exists. Add it on its own to choose another name.`);
		else if (item.kind === 'empty')
			problems.push(`${folder}: no usable letters a-z or digits 0-9 for a name. Add it on its own to choose one.`);
		else problems.push(`${folder}: ${item.message}`);
	});
	return { added, problems };
}

/** What Add folder does with a folder: add it, or ask about the projects inside. */
export type Choice = { kind: 'one' } | { kind: 'inside'; inside: Inside } | { kind: 'error'; message: string };

/** Asks only when the folder is not a project but holds projects. */
export async function chooseAdd(path: string): Promise<Choice> {
	try {
		const inside = await lookInside(path);
		if (!inside.isProject && inside.projects.length > 0) return { kind: 'inside', inside };
		return { kind: 'one' };
	} catch (e) {
		return { kind: 'error', message: errorMessage(e) };
	}
}

/** Paths to add: projects not already a site and not unticked. */
export function ticked(projects: Inner[], unticked: Set<string>): string[] {
	return projects.filter((p) => !p.added && !unticked.has(p.path)).map((p) => p.path);
}

export const addLabel = (n: number) => `Add ${n} ${n === 1 ? 'site' : 'sites'}`;
