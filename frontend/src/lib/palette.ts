// The command palette's entries (M7 feature 5): sites and their actions,
// pages, New site / Add folder and the appearance actions. Pure, so the
// list and its ranking are tested; CommandPalette.svelte runs the actions.
import type { Motion } from 'family-ui/appearance/schema';
import type { Settings } from 'family-ui/appearance/settings';
import { LAYOUT_PAGES } from './appearance/pages';
import { LOOKS, THEMES, layoutsFor } from './appearance/registry';
import { isChangedFromLook, layoutFor } from './appearance/settings';

export type SiteDo = 'details' | 'open' | 'on' | 'off' | 'terminal' | 'phpstorm' | 'folder';

export type PaletteAction =
	| { kind: 'goto'; href: string }
	| { kind: 'site'; name: string; do: SiteDo }
	| { kind: 'new-site' }
	| { kind: 'add-folder' }
	| { kind: 'theme'; id: string }
	| { kind: 'look'; id: string }
	| { kind: 'layout'; slot: string; id: string }
	| { kind: 'motion'; motion: Motion }
	| { kind: 'sidebar' };

export type Group = 'Sites' | 'Go to' | 'Actions' | 'Appearance';

export interface Entry {
	id: string;
	group: Group;
	label: string;
	/** Extra words that also find this entry. */
	keywords?: string;
	action: PaletteAction;
}

export interface Shown extends Entry {
	score: number;
	/** Positions in the label that matched, for highlighting. */
	marks: number[];
}

export interface PaletteContext {
	/** `kind` 'proxy': no terminal, PhpStorm or folder (it has no project folder). */
	sites: readonly { name: string; on: boolean; kind?: string }[];
	pages: readonly { label: string; href: string }[];
	settings: Settings;
	sidebarCollapsed: boolean;
	/** The site actions are listed only once something is typed (the list stays short). */
	query: string;
}

export interface FuzzyMatch {
	score: number;
	indices: number[];
}

/** The query's letters must appear in order. Runs and word starts score higher. */
export function fuzzy(query: string, text: string): FuzzyMatch | null {
	const q = query.trim().toLowerCase();
	if (!q) return { score: 0, indices: [] };
	const t = text.toLowerCase();
	const indices: number[] = [];
	let score = 0;
	let from = 0;
	for (const ch of q) {
		if (ch === ' ') continue;
		const i = t.indexOf(ch, from);
		if (i < 0) return null;
		const prev = indices[indices.length - 1];
		if (prev !== undefined && i === prev + 1) score += 5;
		if (i === 0 || /[\s\-/.:]/.test(t[i - 1] ?? '')) score += 3;
		score += 1;
		indices.push(i);
		from = i + 1;
	}
	// Prefer matches that start early and texts that are short.
	score -= (indices[0] ?? 0) * 0.1 + t.length * 0.01;
	return { score, indices };
}

const SITE_ACTIONS: { do: Exclude<SiteDo, 'details' | 'on' | 'off'>; label: string; keywords: string }[] = [
	{ do: 'terminal', label: 'Open terminal', keywords: 'shell console cmd powershell' },
	{ do: 'phpstorm', label: 'Open in PhpStorm', keywords: 'editor ide code' },
	{ do: 'folder', label: 'Open folder', keywords: 'explorer files directory' }
];

const MOTION_LABEL: Record<Motion, string> = { full: 'Full', subtle: 'Subtle', off: 'Off' };

/** Ctrl+K opens the palette only while no dialog is open. */
export function canOpenPalette(doc: { querySelector(q: string): unknown }): boolean {
	return !doc.querySelector('dialog[open]');
}

export function buildEntries(c: PaletteContext): Entry[] {
	const out: Entry[] = [];
	const s = c.settings;
	const typed = c.query.trim() !== '';

	for (const site of c.sites) {
		const host = `${site.name}.bas`;
		const id = (d: SiteDo) => `site:${site.name}:${d}`;
		const act = (d: SiteDo): PaletteAction => ({ kind: 'site', name: site.name, do: d });
		out.push({ id: id('details'), group: 'Sites', label: host, keywords: 'site details', action: act('details') });
		if (!typed) continue;
		out.push({ id: id('open'), group: 'Sites', label: `${host}: Open in browser`, keywords: 'visit https', action: act('open') });
		const sw = site.on ? 'off' : 'on';
		out.push({ id: id(sw), group: 'Sites', label: `${host}: Turn ${sw}`, keywords: site.on ? 'stop disable' : 'start enable serve', action: act(sw) });
		if (site.kind === 'proxy') continue;
		for (const a of SITE_ACTIONS)
			out.push({ id: id(a.do), group: 'Sites', label: `${host}: ${a.label}`, keywords: a.keywords, action: act(a.do) });
	}

	for (const p of c.pages) out.push({ id: `goto:${p.href}`, group: 'Go to', label: p.label, action: { kind: 'goto', href: p.href } });

	out.push(
		{ id: 'new-site', group: 'Actions', label: 'New site', keywords: 'create laravel node project', action: { kind: 'new-site' } },
		{ id: 'add-folder', group: 'Actions', label: 'Add folder', keywords: 'add existing site project', action: { kind: 'add-folder' } }
	);

	for (const t of THEMES) {
		if (t.id === s.theme && !s.auto.on) continue;
		out.push({
			id: `theme:${t.id}`,
			group: 'Appearance',
			label: `Theme: ${t.name}`,
			keywords: `switch theme colours ${t.scheme} ${t.description ?? ''}`.toLowerCase(),
			action: { kind: 'theme', id: t.id }
		});
	}
	const changed = isChangedFromLook(s);
	for (const l of LOOKS) {
		if (l.id === s.look && !changed) continue;
		out.push({
			id: `look:${l.id}`,
			group: 'Appearance',
			label: `Look: ${l.name}`,
			keywords: `preset look style ${l.description ?? ''}`.toLowerCase(),
			action: { kind: 'look', id: l.id }
		});
	}
	for (const pg of LAYOUT_PAGES) {
		const now = layoutFor(s, pg.slot).id;
		for (const l of layoutsFor(pg.slot)) {
			if (l.id === now) continue;
			out.push({
				id: `layout:${l.id}`,
				group: 'Appearance',
				label: `${pg.label} layout: ${l.name}`,
				keywords: `arrange page layout ${l.description ?? ''}`.toLowerCase(),
				action: { kind: 'layout', slot: pg.slot, id: l.id }
			});
		}
	}
	for (const m of ['full', 'subtle', 'off'] as const) {
		if (s.motion === m) continue;
		out.push({
			id: `motion:${m}`,
			group: 'Appearance',
			label: `Motion: ${MOTION_LABEL[m]}`,
			keywords: 'animation animations movement reduce',
			action: { kind: 'motion', motion: m }
		});
	}
	if (s.nav === 'left' || s.nav === 'right')
		out.push({
			id: 'sidebar',
			group: 'Appearance',
			label: c.sidebarCollapsed ? 'Expand sidebar' : 'Collapse sidebar',
			keywords: 'menu narrow icons wide',
			action: { kind: 'sidebar' }
		});
	return out;
}

/**
 * The entries that match, best group first and best entry first within a
 * group; near-equal scores keep the built order (a site's actions stay in
 * their order). Nothing typed: all, in order.
 */
export function rank(entries: readonly Entry[], query: string): Shown[] {
	const q = query.trim();
	const matched: Shown[] = [];
	for (const e of entries) {
		const m = fuzzy(q, e.label);
		if (m) {
			matched.push({ ...e, score: m.score, marks: m.indices });
			continue;
		}
		// Keywords match only as typed (a word or part of one), never as scattered letters.
		if (q && e.keywords?.includes(q.toLowerCase())) matched.push({ ...e, score: 1, marks: [] });
	}
	if (!q) return matched;
	const best = new Map<string, number>();
	for (const m of matched) best.set(m.group, Math.max(best.get(m.group) ?? -Infinity, m.score));
	const order = new Map(matched.map((m, i) => [m, i]));
	return matched.sort(
		(a, b) =>
			best.get(b.group)! - best.get(a.group)! ||
			(a.group === b.group ? Math.round(b.score) - Math.round(a.score) : a.group < b.group ? -1 : 1) ||
			order.get(a)! - order.get(b)!
	);
}
