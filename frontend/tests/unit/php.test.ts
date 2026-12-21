import { describe, expect, it } from 'vitest';
import { removeBlock, sizeOk, toolLabel, updateBlock, xdebugStatus, xdebugScope } from '../../src/lib/php';
import type { FoundView, PhpVersion } from '../../src/lib/api';

const v = (over: Partial<PhpVersion> = {}): PhpVersion => ({
	minor: '8.3',
	version: '8.3.28',
	xdebug: false,
	default: false,
	sites: [],
	on_sites: [],
	update: null,
	...over
});

describe('sizeOk', () => {
	it('takes numbers with K, M or G, and -1 only where allowed', () => {
		expect(sizeOk('512', false)).toBe(true);
		expect(sizeOk('2G', false)).toBe(true);
		expect(sizeOk('128M', true)).toBe(true);
		expect(sizeOk('-1', true)).toBe(true);
		expect(sizeOk('-1', false)).toBe(false);
		expect(sizeOk('lots', true)).toBe(false);
		expect(sizeOk('1T', true)).toBe(false);
		expect(sizeOk('-5', true)).toBe(false);
		expect(sizeOk('', true)).toBe(false);
		expect(sizeOk('2m', false)).toBe(false);
	});
});

describe('removeBlock and updateBlock', () => {
	it('say why, in the same words as the app', () => {
		expect(removeBlock(v({ default: true }))).toBe('PHP 8.3 is the default; make another version the default first');
		expect(removeBlock(v({ sites: ['blog', 'shop'] }))).toBe('blog and shop use PHP 8.3; give them another version first');
		expect(removeBlock(v({ sites: ['shop'] }))).toBe('shop uses PHP 8.3; give it another version first');
		expect(removeBlock(v({ sites: ['a', 'b', 'c'] }))).toBe('a, b and c use PHP 8.3; give them another version first');
		expect(removeBlock(v())).toBeNull();
		expect(updateBlock(v({ on_sites: ['shop'] }))).toBe('Turn off shop first: it is running on PHP 8.3');
		expect(updateBlock(v({ on_sites: ['a', 'b'] }))).toBe('Turn off a and b first: they are running on PHP 8.3');
		expect(updateBlock(v({ sites: ['shop'] }))).toBeNull();
	});
});

describe('toolLabel', () => {
	const f = (over: Partial<FoundView['found']>, version: string | null): FoundView => ({
		found: { entry: 'C:\\php', dir: 'C:\\php', tools: ['Php'], system: true, others: 0, ...over },
		version
	});
	it('names the tool, version, folder and which PATH', () => {
		expect(toolLabel(f({}, 'PHP 8.2.12 (cli) (built: Oct 24 2023)'))).toBe('PHP 8.2.12 in C:\\php · system PATH');
		expect(toolLabel(f({ tools: ['Node'], dir: 'C:\\node', system: false }, 'v22.1.0'))).toBe('Node 22.1.0 in C:\\node · your PATH');
		expect(toolLabel(f({ tools: ['Php', 'Composer'], system: false }, null))).toBe('PHP and Composer in C:\\php · your PATH');
		expect(toolLabel(f({ tools: ['Composer'] }, null))).toBe('Composer in C:\\php · system PATH');
	});
});

describe('Xdebug texts', () => {
	it('say the state and that it covers the whole version', () => {
		expect(xdebugStatus('8.4', true)).toBe('Xdebug: on for PHP 8.4');
		expect(xdebugStatus('8.3', false)).toBe('Xdebug: off for PHP 8.3');
		expect(xdebugScope('8.4')).toBe('Applies to every site on PHP 8.4.');
	});
});
