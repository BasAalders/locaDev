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
	it('Mail sits between Sites and Settings; site details count as Sites', async () => {
		const { NAV } = await import('../../src/lib/nav');
		expect(NAV.map((n) => n.label)).toEqual(['Sites', 'Mail', 'Settings']);
		expect(pageTitle('/site')).toBe('Sites');
		expect(isCurrent('/', '/site')).toBe(true);
		expect(isCurrent('/', '/sites-x')).toBe(false);
		expect(pageTitle('/mail')).toBe('Mail');
	});
	it('the new-site progress page counts as Sites', () => {
		expect(isCurrent('/', '/new')).toBe(true);
		expect(pageTitle('/new')).toBe('Sites');
		expect(isCurrent('/', '/news')).toBe(false);
	});
});
