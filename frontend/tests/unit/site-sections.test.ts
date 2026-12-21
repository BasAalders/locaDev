import { describe, expect, it } from 'vitest';
import { siteSections } from '$lib/sites/sections';

describe('siteSections', () => {
	it('lists Overview, Share and Output', () => {
		expect(siteSections({ envSwitch: false }).map((s) => s.label)).toEqual(['Overview', 'Share', 'Output']);
	});
	it('adds the .env switch when the site has one', () => {
		expect(siteSections({ envSwitch: true }).map((s) => s.label)).toEqual(['Overview', '.env switch', 'Share', 'Output']);
	});
	it('adds Logs after Output when the site has logs', () => {
		expect(siteSections({ envSwitch: false, logs: true }).map((s) => s.label)).toEqual(['Overview', 'Share', 'Output', 'Logs']);
	});
	it('every section has an element id of its own', () => {
		const ids = siteSections({ envSwitch: true }).map((s) => s.id);
		expect(new Set(ids).size).toBe(ids.length);
		for (const id of ids) expect(id).toMatch(/^sec-[a-z-]+$/);
	});
});
