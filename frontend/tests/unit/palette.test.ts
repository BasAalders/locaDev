import { describe, expect, it } from 'vitest';
import { DEFAULT_SETTINGS } from '../../src/lib/appearance/settings';
import { LOOKS, THEMES, layoutsFor } from '../../src/lib/appearance/registry';
import { buildEntries, canOpenPalette, fuzzy, rank, type Entry, type PaletteContext } from '../../src/lib/palette';

const PAGES = [
	{ label: 'Dashboard', href: '/dashboard' },
	{ label: 'Sites', href: '/' },
	{ label: 'Settings', href: '/settings' }
];

/** Theme chosen by hand (the default follows the computer). */
const BASE = { ...DEFAULT_SETTINGS, auto: { ...DEFAULT_SETTINGS.auto, on: false } };

function ctx(over: Partial<PaletteContext> = {}): PaletteContext {
	return {
		sites: [
			{ name: 'shop', on: true },
			{ name: 'blog', on: false }
		],
		pages: PAGES,
		settings: BASE,
		sidebarCollapsed: false,
		query: '',
		...over
	};
}

const labels = (es: Entry[]) => es.map((e) => e.label);

describe('fuzzy', () => {
	it('needs the letters in order', () => {
		expect(fuzzy('sp', 'shop')).not.toBeNull();
		expect(fuzzy('ps', 'shop')).toBeNull();
	});
	it('marks the matched letters', () => {
		expect(fuzzy('shp', 'shop')?.indices).toEqual([0, 1, 3]);
	});
	it('scores a run and a word start above scattered letters', () => {
		expect(fuzzy('term', 'Open terminal')!.score).toBeGreaterThan(fuzzy('term', 'the rim')?.score ?? -Infinity);
	});
	it('an empty query matches everything', () => {
		expect(fuzzy('  ', 'anything')).toEqual({ score: 0, indices: [] });
	});
});

describe('per-site entries', () => {
	it('lists each site once with nothing typed, going to its details', () => {
		const es = buildEntries(ctx()).filter((e) => e.group === 'Sites');
		expect(labels(es)).toEqual(['shop.bas', 'blog.bas']);
		expect(es[0]!.action).toEqual({ kind: 'site', name: 'shop', do: 'details' });
	});
	it('adds the site actions once something is typed', () => {
		const es = buildEntries(ctx({ query: 'shop' })).filter((e) => e.group === 'Sites' && e.label.startsWith('shop.bas'));
		expect(es.map((e) => e.action)).toEqual([
			{ kind: 'site', name: 'shop', do: 'details' },
			{ kind: 'site', name: 'shop', do: 'open' },
			{ kind: 'site', name: 'shop', do: 'off' },
			{ kind: 'site', name: 'shop', do: 'terminal' },
			{ kind: 'site', name: 'shop', do: 'phpstorm' },
			{ kind: 'site', name: 'shop', do: 'folder' }
		]);
		expect(labels(es)).toContain('shop.bas: Turn off');
	});
	it('gives a Proxy site no terminal, PhpStorm or folder', () => {
		const es = buildEntries(ctx({ sites: [{ name: 'app', on: true, kind: 'proxy' }], query: 'app' }));
		expect(es.map((e) => e.action)).toEqual(
			expect.not.arrayContaining([
				{ kind: 'site', name: 'app', do: 'terminal' },
				{ kind: 'site', name: 'app', do: 'phpstorm' },
				{ kind: 'site', name: 'app', do: 'folder' }
			])
		);
		expect(labels(es)).toContain('app.bas: Open in browser');
		expect(es.filter((e) => e.group === 'Sites').length).toBe(3);
	});
	it('offers Turn on for a site that is off', () => {
		const es = buildEntries(ctx({ query: 'b' }));
		expect(labels(es)).toContain('blog.bas: Turn on');
		expect(labels(es)).not.toContain('blog.bas: Turn off');
	});
	it('ids are unique', () => {
		const es = buildEntries(ctx({ query: 'x' }));
		expect(new Set(es.map((e) => e.id)).size).toBe(es.length);
	});
});

describe('pages and actions', () => {
	it('every page is a Go to entry', () => {
		const es = buildEntries(ctx()).filter((e) => e.group === 'Go to');
		expect(es.map((e) => e.action)).toEqual(PAGES.map((p) => ({ kind: 'goto', href: p.href })));
	});
	it('has New site and Add folder', () => {
		const kinds = buildEntries(ctx()).map((e) => e.action.kind);
		expect(kinds).toContain('new-site');
		expect(kinds).toContain('add-folder');
	});
});

describe('appearance entries', () => {
	const app = (c: PaletteContext) => buildEntries(c).filter((e) => e.group === 'Appearance');

	it('offers every theme but the current one', () => {
		const themes = app(ctx()).filter((e) => e.action.kind === 'theme');
		expect(themes.length).toBe(THEMES.length - 1);
		expect(themes.map((e) => e.action)).not.toContainEqual({ kind: 'theme', id: DEFAULT_SETTINGS.theme });
	});
	it('offers every theme while Match my computer is on', () => {
		const s = { ...BASE, auto: { ...BASE.auto, on: true } };
		expect(app(ctx({ settings: s })).filter((e) => e.action.kind === 'theme').length).toBe(THEMES.length);
	});
	it('offers every look but the one in use; all of them once changed', () => {
		const looks = app(ctx()).filter((e) => e.action.kind === 'look');
		expect(looks.length).toBe(LOOKS.length - 1);
		const changed = { ...BASE, card: 'glass' as const };
		expect(app(ctx({ settings: changed })).filter((e) => e.action.kind === 'look').length).toBe(LOOKS.length);
	});
	it('offers the other layouts of each page', () => {
		const lays = app(ctx()).filter((e) => e.action.kind === 'layout');
		const want = ['dashboard', 'sites', 'site', 'databases'].reduce((n, s) => n + layoutsFor(s).length - 1, 0);
		expect(lays.length).toBe(want);
		expect(labels(lays)).toContain('Sites layout: Cards');
	});
	it('offers the other motion levels', () => {
		const m = app(ctx()).filter((e) => e.action.kind === 'motion');
		expect(labels(m)).toEqual(['Motion: Subtle', 'Motion: Off']);
	});
	it('collapse or expand the sidebar only with a side menu', () => {
		expect(labels(app(ctx()))).toContain('Collapse sidebar');
		expect(labels(app(ctx({ sidebarCollapsed: true })))).toContain('Expand sidebar');
		const top = { ...BASE, nav: 'top' as const };
		expect(app(ctx({ settings: top })).some((e) => e.action.kind === 'sidebar')).toBe(false);
	});
});

describe('rank', () => {
	it('keeps the built order with nothing typed', () => {
		const es = buildEntries(ctx());
		expect(labels(rank(es, ''))).toEqual(labels(es));
	});
	it('drops what does not match', () => {
		const r = rank(buildEntries(ctx({ query: 'zzzq' })), 'zzzq');
		expect(r).toEqual([]);
	});
	it('puts the best match first', () => {
		const q = 'shop';
		const r = rank(buildEntries(ctx({ query: q })), q);
		expect(r[0]!.label).toBe('shop.bas');
	});
	it('finds by keywords, below a label match', () => {
		const q = 'dark';
		const r = rank(buildEntries(ctx({ query: q })), q);
		expect(r.length).toBeGreaterThan(0);
		expect(r.every((e) => e.group === 'Appearance')).toBe(true);
	});
	it('a keyword needs the typed text as a whole, not scattered letters', () => {
		const r = rank(buildEntries(ctx({ query: 'shop' })), 'shop');
		const sites = r.filter((e) => e.group === 'Sites');
		expect(sites.every((e) => e.label.startsWith('shop.bas'))).toBe(true);
	});
	it("keeps a site's actions in their own order", () => {
		const r = rank(buildEntries(ctx({ query: 'shop' })), 'shop').filter((e) => e.group === 'Sites');
		expect(labels(r)).toEqual([
			'shop.bas',
			'shop.bas: Open in browser',
			'shop.bas: Turn off',
			'shop.bas: Open terminal',
			'shop.bas: Open in PhpStorm',
			'shop.bas: Open folder'
		]);
	});
	it('keeps a group together, best group first', () => {
		const q = 'set';
		const r = rank(buildEntries(ctx({ query: q })), q);
		const groups = r.map((e) => e.group);
		const firstSeen = groups.filter((g, i) => groups.indexOf(g) === i);
		for (const g of firstSeen) {
			const idx = groups.map((x, i) => (x === g ? i : -1)).filter((i) => i >= 0);
			expect(idx[idx.length - 1]! - idx[0]! + 1).toBe(idx.length);
		}
		expect(r[0]!.label).toBe('Settings');
	});
});

describe('canOpenPalette', () => {
	it('is refused while a dialog is open', () => {
		const doc = (open: boolean) => ({ querySelector: (q: string) => (q === 'dialog[open]' && open ? {} : null) });
		expect(canOpenPalette(doc(false))).toBe(true);
		expect(canOpenPalette(doc(true))).toBe(false);
	});
});
