import { describe, expect, it } from 'vitest';
import { isCurrent, pageTitle } from '../../src/lib/nav';

describe('nav', () => {
	it('Sites matches only the root', () => {
		expect(isCurrent('/', '/')).toBe(true);
		expect(isCurrent('/', '/settings')).toBe(false);
	});
	it('Settings matches its sub-pages', () => {
		expect(isCurrent('/settings', '/settings/')).toBe(true);
		expect(isCurrent('/settings', '/settingsx')).toBe(false);
		expect(pageTitle('/settings')).toBe('Settings');
	});
	it('the nav follows the spec order; site details count as Sites', async () => {
		const { NAV } = await import('../../src/lib/nav');
		expect(NAV.map((n) => n.label)).toEqual(['Dashboard', 'Sites', 'Databases', 'Mail', 'PHP', 'Dumps', 'Appearance', 'Doctor', 'Settings']);
		expect(pageTitle('/databases')).toBe('Databases');
		expect(pageTitle('/dashboard')).toBe('Dashboard');
		expect(isCurrent('/', '/dashboard')).toBe(false);
		expect(pageTitle('/site')).toBe('Sites');
		expect(isCurrent('/', '/site')).toBe(true);
		expect(isCurrent('/', '/sites-x')).toBe(false);
		expect(pageTitle('/mail')).toBe('Mail');
		expect(pageTitle('/php')).toBe('PHP');
		expect(pageTitle('/dumps')).toBe('Dumps');
		expect(pageTitle('/appearance')).toBe('Appearance');
	});
	it('the new-site progress page counts as Sites', () => {
		expect(isCurrent('/', '/new')).toBe(true);
		expect(pageTitle('/new')).toBe('Sites');
		expect(isCurrent('/', '/news')).toBe(false);
	});
});

describe('sidebar groups', () => {
	it('Dashboard and Sites on top, Databases and Mail under Tools, Appearance and Settings at the foot', async () => {
		const { NAV_GROUPS, NAV_FOOT, NAV } = await import('../../src/lib/nav');
		expect(NAV_GROUPS.map((g) => [g.label, g.items.map((i) => i.label)])).toEqual([
			[null, ['Dashboard', 'Sites']],
			['Tools', ['Databases', 'Mail', 'PHP', 'Dumps']]
		]);
		expect(NAV_FOOT.map((i) => i.label)).toEqual(['Appearance', 'Doctor', 'Settings']);
		// Every item is still in NAV, in sidebar order, so titles keep working.
		expect(NAV.map((n) => n.label)).toEqual(['Dashboard', 'Sites', 'Databases', 'Mail', 'PHP', 'Dumps', 'Appearance', 'Doctor', 'Settings']);
		expect(pageTitle('/doctor')).toBe('Doctor');
	});
});
