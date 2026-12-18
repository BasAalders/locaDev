import { describe, expect, it } from 'vitest';
import { appendCapped, mergeAll, stateWord, tabs } from '$lib/sites/details';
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
		...over
	};
}

describe('site details', () => {
	it('tabs are All, each process, Logs', () => {
		expect(tabs(details())).toEqual(['All', 'queue', 'vite', 'Logs']);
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
