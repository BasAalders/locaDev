// The Commands card's logic, kept out of the component so it can be tested.
import type { Script, SiteCommand } from '$lib/api';

export interface ScriptGroup {
	title: string;
	scripts: Script[];
}

/** npm scripts, then Composer scripts; a group with none is left out. */
export function scriptGroups(list: Script[]): ScriptGroup[] {
	const groups: ScriptGroup[] = [
		{ title: 'npm', scripts: list.filter((s) => s.source === 'npm') },
		{ title: 'Composer', scripts: list.filter((s) => s.source === 'composer') }
	];
	return groups.filter((g) => g.scripts.length > 0);
}

export function toCommand(s: Script): SiteCommand {
	return { kind: s.source, script: s.name };
}

export function doneToast(d: { label: string; ok: boolean; stopped: boolean }): {
	tone: 'ok' | 'bad' | 'info';
	title: string;
} {
	if (d.stopped) return { tone: 'info', title: `${d.label} was stopped` };
	return d.ok ? { tone: 'ok', title: `${d.label} finished` } : { tone: 'bad', title: `${d.label} failed` };
}
