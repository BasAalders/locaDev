import { describe, expect, it } from 'vitest';
import { appendCapped, latest, mergeAll, stateWord, tabs } from '$lib/sites/details';
import type { SiteDetails } from '$lib/api';

function details(over: Partial<SiteDetails> = {}): SiteDetails {
	return {
		name: 'shop',
		url: 'https://shop.bas',
		path: 'C:\\Sites\\shop',
		php: '8.4',
		on: true,
		env_found: true,
		services: [],
		procs: [
			{ name: 'queue', state: 'running', last_lines: [] },
			{ name: 'vite', state: 'crashed', last_lines: ['boom'] }
		],
		skipped: [],
		start_errors: [],
		missing_vendor: false,
		missing_node_modules: false,
		install: null,
		share: null,
		env_switch: { env_found: true, on: false, changes: [], config_cached: false },
		kind: 'laravel',
		mariadb: false,
		dumps: false,
		port: null,
		framework: null,
		share_blocked: null,
		wordpress: null,
		scheduler: false,
		command: null,
		...over
	};
}

describe('site details', () => {
	it('tabs are All, each process, Logs', () => {
		expect(tabs(details())).toEqual(['All', 'queue', 'vite', 'Logs']);
		// Logs is laravel.log: only Laravel sites have one.
		expect(tabs(details({ kind: 'node', procs: [{ name: 'dev', state: 'running', last_lines: [] }] }))).toEqual(['All', 'dev']);
		expect(tabs(details({ kind: 'php', procs: [] }))).toEqual(['All']);
	});

	it('an install adds its tab, while and after it runs', () => {
		expect(tabs(details({ install: { which: 'npm', running: true, ok: null } }))).toEqual([
			'All',
			'queue',
			'vite',
			'Logs',
			'Install'
		]);
	});

	it('appendCapped keeps the last 5000 lines', () => {
		const start = Array.from({ length: 4990 }, (_, i) => `old ${i}`);
		const text = Array.from({ length: 20 }, (_, i) => `new ${i}`).join('\n') + '\n';
		const out = appendCapped(start, text);
		expect(out.length).toBe(5000);
		expect(out[0]).toBe('old 10');
		expect(out[4999]).toBe('new 19');
		expect(appendCapped(['a'], '')).toEqual(['a']);
		expect(appendCapped([], 'x\r\ny\n', 1)).toEqual(['y']);
	});

	it('mergeAll prefixes each line with its process', () => {
		expect(
			mergeAll([
				{ name: 'queue', text: 'a\nb\n' },
				{ name: 'vite', text: 'c\n' }
			])
		).toEqual(['[queue] a', '[queue] b', '[vite] c']);
	});

	it('stateWord', () => {
		expect(stateWord({ name: 'q', state: 'running', last_lines: [] })).toBe('Running');
		expect(stateWord({ name: 'q', state: 'crashed', last_lines: [] })).toBe('Crashed');
		expect(stateWord({ name: 'q', state: 'stopped', last_lines: [] })).toBe('Stopped');
	});
});

describe('latest', () => {
	it('marks work started before a newer start as stale', () => {
		const l = latest();
		const first = l.start();
		expect(l.isCurrent(first)).toBe(true);
		const second = l.start();
		expect(l.isCurrent(first)).toBe(false);
		expect(l.isCurrent(second)).toBe(true);
	});
	it('peek gives the current one without starting a new one', () => {
		const l = latest();
		const t = l.start();
		expect(l.peek()).toBe(t);
		expect(l.isCurrent(l.peek())).toBe(true);
	});
});
