// Site details page logic, kept out of the component so it can be tested.
import type { ProcView, SiteDetails } from '$lib/api';

/** Lines kept per output view. */
export const MAX_LINES = 5000;

/** All, one per process, Logs, and Install while or after an install. */
export function tabs(d: SiteDetails): string[] {
	const t = ['All', ...d.procs.map((p) => p.name)];
	// laravel.log: only Laravel sites have one.
	if (d.kind === 'laravel') t.push('Logs');
	if (d.install) t.push('Install');
	return t;
}

/** The `site_output` tab for a tab label. */
export function tabId(label: string): string {
	return label === 'Logs' ? 'logs' : label === 'Install' ? 'install' : label;
}

function lines(text: string): string[] {
	if (!text) return [];
	const out = text.replace(/\r\n/g, '\n').split('\n');
	if (out[out.length - 1] === '') out.pop();
	return out;
}

/** `text` (whole lines) added to `lines`, keeping only the last `cap`. */
export function appendCapped(existing: string[], text: string, cap = MAX_LINES): string[] {
	const added = lines(text);
	if (added.length === 0) return existing;
	const all = existing.concat(added);
	return all.length > cap ? all.slice(all.length - cap) : all;
}

/** New output of several processes, each line marked with its process. */
export function mergeAll(chunks: { name: string; text: string }[]): string[] {
	return chunks.flatMap((c) => lines(c.text).map((l) => `[${c.name}] ${l}`));
}

export function stateWord(p: ProcView): string {
	return p.state === 'running' ? 'Running' : p.state === 'crashed' ? 'Crashed' : 'Stopped';
}

/**
 * Which of several overlapping requests is the newest. `start()` when the
 * subject changes (Split picked another site); a reply whose number is no
 * longer current is dropped, so it can't land on the wrong site.
 */
export function latest() {
	let n = 0;
	return {
		start: () => ++n,
		peek: () => n,
		isCurrent: (t: number) => t === n
	};
}
