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
});
