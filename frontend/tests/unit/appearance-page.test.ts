import { describe, expect, it } from 'vitest';
import { CARDS, DENSITIES, FONTS, MOTIONS, NAVS, RADII, TABLES, TILES } from 'family-ui/appearance/schema';
import {
	CARD_LABELS,
	DENSITY_LABELS,
	FONT_LABELS,
	MOTION_LABELS,
	NAV_LABELS,
	RADIUS_LABELS,
	TABLE_LABELS,
	TILE_LABELS,
	options
} from '../../src/lib/appearance/page';

describe('label maps', () => {
	const pairs: [string, readonly string[], Record<string, string>][] = [
		['nav', NAVS, NAV_LABELS],
		['card', CARDS, CARD_LABELS],
		['tile', TILES, TILE_LABELS],
		['table', TABLES, TABLE_LABELS],
		['radius', RADII, RADIUS_LABELS],
		['density', DENSITIES, DENSITY_LABELS],
		['font', FONTS, FONT_LABELS],
		['motion', MOTIONS, MOTION_LABELS]
	];
	it.each(pairs)('%s covers its schema list exactly', (_, values, labels) => {
		expect(Object.keys(labels).sort()).toEqual([...values].sort());
		for (const v of values) expect(labels[v]?.trim()).toBeTruthy();
	});
});

describe('options', () => {
	it('keeps the schema order', () => {
		expect(options(NAVS, NAV_LABELS).map((o) => o.value)).toEqual([...NAVS]);
		expect(options(FONTS, FONT_LABELS)[0]).toEqual({ value: 's', label: FONT_LABELS.s });
	});
});
