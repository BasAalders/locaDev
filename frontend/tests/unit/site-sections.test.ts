import { describe, expect, it } from 'vitest';
import { siteSections } from '$lib/sites/sections';

describe('siteSections', () => {
	it('lists Overview, Commands, Share and Output', () => {
		expect(siteSections({ envSwitch: false }).map((s) => s.label)).toEqual(['Overview', 'Commands', 'Share', 'Output']);
	});
	it('adds the .env switch when the site has one', () => {
		expect(siteSections({ envSwitch: true }).map((s) => s.label)).toEqual([
			'Overview',
			'.env switch',
			'Commands',
			'Share',
			'Output'
		]);
	});
	it('adds WordPress, Git and Snapshots in page order', () => {
		expect(siteSections({ envSwitch: false, wordpress: true, git: true, snapshots: true }).map((s) => s.label)).toEqual([
			'Overview',
			'WordPress',
			'Commands',
			'Git',
			'Snapshots',
			'Share',
			'Output'
		]);
	});
	it('adds Backups before Git', () => {
		expect(siteSections({ envSwitch: false, backups: true, git: true }).map((s) => s.label)).toEqual([
			'Overview',
			'Commands',
			'Backups',
			'Git',
			'Share',
			'Output'
		]);
	});
	it('adds Logs after Output when the site has logs', () => {
		expect(siteSections({ envSwitch: false, logs: true }).map((s) => s.label)).toEqual(['Overview', 'Commands', 'Share', 'Output', 'Logs']);
	});
	it('a Proxy site has no Commands, Git or Snapshots', () => {
		expect(siteSections({ envSwitch: false, commands: false, logs: true }).map((s) => s.label)).toEqual(['Overview', 'Share', 'Output', 'Logs']);
	});
	it('every section has an element id of its own', () => {
		const ids = siteSections({ envSwitch: true, wordpress: true, git: true, snapshots: true }).map((s) => s.id);
		expect(new Set(ids).size).toBe(ids.length);
		for (const id of ids) expect(id).toMatch(/^sec-[a-z-]+$/);
	});
});
