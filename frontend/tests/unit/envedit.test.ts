import { describe, expect, it } from 'vitest';
import { closeStep, gutter, saveError } from '$lib/sites/envedit';

describe('gutter', () => {
	it('numbers every line, the empty last one too', () => {
		expect(gutter('')).toBe('1');
		expect(gutter('A=1')).toBe('1');
		expect(gutter('A=1\nB=2\n')).toBe('1\n2\n3');
		expect(gutter('A=1\r\nB=2')).toBe('1\n2');
	});
});

describe('saveError', () => {
	it('tells a change on disk from other errors', () => {
		expect(saveError({ kind: 'changed' })).toEqual({ changed: true, message: '.env changed outside locaDev. Reload it to see the new version.' });
		expect(saveError({ kind: 'error', message: 'cannot write .env: denied' })).toEqual({ changed: false, message: 'cannot write .env: denied' });
		expect(saveError('boom')).toEqual({ changed: false, message: 'boom' });
	});
});

describe('closeStep', () => {
	it('closes at once when nothing changed', () => {
		expect(closeStep(false)).toBe('close');
	});
	it('asks "Discard your changes?" first when there are unsaved edits', () => {
		expect(closeStep(true)).toBe('ask');
	});
});
