import { describe, expect, it } from 'vitest';
import { KIND_LABEL, detailRows, kindOptions, dumpsHint } from '$lib/sites/kind';
import { canShare } from '$lib/sites/share';

describe('detailRows', () => {
	it('shows the MariaDB switch for PHP sites without a .env', () => {
		expect(detailRows({ kind: 'php', env_found: false, port: null, framework: null }).mariadbSwitch).toBe(true);
		expect(detailRows({ kind: 'php', env_found: true, port: null, framework: null }).mariadbSwitch).toBe(false);
		expect(detailRows({ kind: 'laravel', env_found: false, port: null, framework: null }).mariadbSwitch).toBe(false);
	});

	it('keeps the .env card on any site whose switch is on, so it can be turned off', () => {
		const on = { env_found: true, on: true, changes: [], config_cached: false };
		expect(detailRows({ kind: 'php', env_found: true, port: null, framework: null, env_switch: on }).envSwitch).toBe(true);
		expect(detailRows({ kind: 'node', env_found: true, port: null, framework: null, env_switch: on }).envSwitch).toBe(true);
	});

	it('shows the .env switch only for Laravel', () => {
		for (const kind of ['php', 'wordpress', 'node'] as const) {
			expect(detailRows({ kind, env_found: true, port: null, framework: null }).envSwitch).toBe(false);
		}
		expect(detailRows({ kind: 'laravel', env_found: true, port: null, framework: null }).envSwitch).toBe(true);
	});

	it('gives a Node site its port, and a note for an unknown framework', () => {
		const vite = detailRows({ kind: 'node', env_found: false, port: 3100, framework: 'Vite' });
		expect(vite.portText).toBe('Port 3100');
		expect(vite.frameworkNote).toBe(null);
		const unknown = detailRows({ kind: 'node', env_found: false, port: 3100, framework: 'unknown' });
		expect(unknown.frameworkNote).toBe(
			'locaDev passes PORT=3100 to npm run dev. If the page keeps saying "starting", set the port in the project\'s dev script.'
		);
		expect(detailRows({ kind: 'php', env_found: false, port: 3100, framework: null }).portText).toBe(null);
	});

	it('a Node site that never ran has no port yet', () => {
		expect(detailRows({ kind: 'node', env_found: false, port: null, framework: 'Next.js' }).portText).toBe(
			'Port: given when it is first turned on'
		);
	});
});

describe('Proxy sites', () => {
	it('show the port editor and none of the project rows', () => {
		const r = detailRows({ kind: 'proxy', env_found: false, port: 8080, framework: null });
		expect(r.proxyPort).toBe(true);
		expect(r.project).toBe(false);
		expect(r.portText).toBe(null);
		expect(r.mariadbSwitch).toBe(false);
		expect(detailRows({ kind: 'node', env_found: false, port: 3100, framework: null }).proxyPort).toBe(false);
		expect(detailRows({ kind: 'php', env_found: false, port: null, framework: null }).project).toBe(true);
		expect(KIND_LABEL.proxy).toBe('Proxy');
	});

	it('cannot be chosen in the Type select: a Proxy is only made by New site', () => {
		expect(kindOptions().map((o) => o.value)).not.toContain('proxy');
	});
});

describe('kindOptions', () => {
	it('lists the types in the spec order', () => {
		expect(kindOptions().map((o) => o.label)).toEqual(['Laravel', 'PHP', 'WordPress', 'Node']);
		expect(KIND_LABEL.wordpress).toBe('WordPress');
	});
});

describe('canShare', () => {
	it('is off for Node and WordPress sites', () => {
		expect(canShare({ share: null, kind: 'node' }, false)).toBe(false);
		expect(canShare({ share: null, kind: 'wordpress' }, false)).toBe(false);
		expect(canShare({ share: null, kind: 'php' }, false)).toBe(true);
		expect(canShare({ share: null, kind: 'proxy' }, false)).toBe(false);
	});
});

describe('dumpsHint', () => {
	it('says when dumps work, except on Laravel', () => {
		expect(dumpsHint('laravel')).toBeNull();
		for (const k of ['php', 'wordpress'] as const) {
			expect(dumpsHint(k)).toBe('Works when the project uses symfony/var-dumper (Laravel does).');
		}
	});
});
