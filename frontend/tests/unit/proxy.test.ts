import { describe, expect, it } from 'vitest';
import { portError } from '$lib/sites/proxy';

describe('portError', () => {
	it('accepts a whole number from 1 to 65535', () => {
		expect(portError('8080')).toBe(null);
		expect(portError(' 1 ')).toBe(null);
		expect(portError('65535')).toBe(null);
	});

	it('refuses an empty box, 0, too big and not a number', () => {
		expect(portError('')).toBe('Type the port your app listens on.');
		for (const bad of ['0', '65536', '80.5', 'abc', '-1', '1e3']) {
			expect(portError(bad)).toBe('Choose a port from 1 to 65535.');
		}
	});
});
