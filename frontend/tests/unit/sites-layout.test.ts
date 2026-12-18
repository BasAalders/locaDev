import { describe, expect, it } from 'vitest';
import { pickSelected } from '../../src/lib/sites/layout';
import { layoutsFor } from '../../src/lib/appearance/registry';
import { DEFAULT_SETTINGS, layoutFor } from '../../src/lib/appearance/settings';

describe('pickSelected', () => {
	it('keeps the wanted site when it is there', () => {
		expect(pickSelected(['shop', 'blog'], 'blog')).toBe('blog');
	});
	it('falls back to the first site when the wanted one is gone', () => {
		expect(pickSelected(['shop', 'blog'], 'removed')).toBe('shop');
		expect(pickSelected(['shop', 'blog'], null)).toBe('shop');
	});
	it('is null with no sites', () => {
		expect(pickSelected([], 'shop')).toBeNull();
	});
});

describe('Sites layouts', () => {
	it('lists List, Cards and Split, List first and the default', () => {
		const ls = layoutsFor('sites');
		expect(ls.map((l) => [l.id, l.name, l.options.view])).toEqual([
			['builtin.sites-list', 'List', 'list'],
			['builtin.sites-cards', 'Cards', 'cards'],
			['builtin.sites-split', 'Split', 'split']
		]);
		expect(layoutFor(DEFAULT_SETTINGS, 'sites').options.view).toBe('list');
		expect(layoutFor({ ...DEFAULT_SETTINGS, layouts: { sites: 'builtin.sites-split' } }, 'sites').options.view).toBe('split');
	});
});
