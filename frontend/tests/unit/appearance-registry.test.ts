import { describe, expect, it } from 'vitest';
import { validateLayout, validateLook } from 'family-ui/appearance/validate';
import { placeBlocks } from 'family-ui/appearance/layout';
import { LAYOUTS, LOOKS, THEMES, findLayout, layoutByOptions, layoutsFor } from '../../src/lib/appearance/registry';
import { SLOTS } from '../../src/lib/appearance/slots';
import { LAYOUT_PAGES } from '../../src/lib/appearance/pages';

const slotNames = Object.keys(SLOTS);

describe('looks', () => {
	it('are Classic, Aurora, Harbor, Office and Operator, Classic first', () => {
		expect(LOOKS.map((l) => l.name)).toEqual(['Classic', 'Aurora', 'Harbor', 'Office', 'Operator']);
	});
	it.each(LOOKS.map((l) => [l.id, l] as const))('%s is valid', (_, l) => {
		const r = validateLook(l, { allowBuiltin: true });
		expect(r.ok ? [] : r.errors).toEqual([]);
	});
	it.each(LOOKS.map((l) => [l.id, l] as const))('%s uses a theme that exists', (_, l) => {
		expect(THEMES.map((t) => t.id)).toContain(l.theme);
	});
	it.each(LOOKS.map((l) => [l.id, l] as const))('%s names only layouts of its pages', (_, l) => {
		for (const [slot, id] of Object.entries(l.layouts)) {
			expect(slotNames).toContain(slot);
			expect(layoutsFor(slot).map((x) => x.id)).toContain(id);
		}
	});
});

describe('slots', () => {
	it('dashboard, sites, site and databases have layouts', () => {
		expect(slotNames.sort()).toEqual(['dashboard', 'databases', 'site', 'sites']);
	});
	it.each(slotNames)('%s has its default layout, listed first', (slot) => {
		const def = SLOTS[slot as keyof typeof SLOTS].defaultLayout;
		expect(layoutsFor(slot)[0]?.id).toBe(def);
		expect(findLayout(slot, undefined).id).toBe(def);
	});
	it('every page with layouts is on the Appearance page', () => {
		expect(LAYOUT_PAGES.map((p) => p.slot).sort()).toEqual([...slotNames].sort());
	});
});

describe('layouts', () => {
	it.each(LAYOUTS.map((l) => [l.id, l] as const))('%s is valid and for a known page', (_, l) => {
		const r = validateLayout(l, { allowBuiltin: true });
		expect(r.ok ? [] : r.errors).toEqual([]);
		expect(slotNames).toContain(l.page);
	});
	it('ids are unique', () => {
		expect(new Set(LAYOUTS.map((l) => l.id)).size).toBe(LAYOUTS.length);
	});
	it('every dashboard layout shows the usage table and only known blocks', () => {
		const blocks = Object.keys(SLOTS.dashboard.blocks);
		for (const l of layoutsFor('dashboard')) {
			const p = placeBlocks(l, new Set(blocks));
			const ids = p.mode === 'grid' ? p.cells.map((c) => c.id) : p.bands.flatMap((b) => b.blocks.map((x) => x.id));
			expect(ids).toContain('usage');
			for (const id of ids) expect(blocks).toContain(id);
		}
	});
	it('the site page has every menu and header pair', () => {
		for (const tabs of ['side', 'top'])
			for (const header of ['simple', 'hero']) expect(layoutByOptions('site', { tabs, header })).not.toBeNull();
	});
	it('databases has List and Cards', () => {
		expect(layoutsFor('databases').map((l) => l.options.view)).toEqual(['list', 'cards']);
	});
});
