import { describe, expect, it } from 'vitest';
import { filterLines } from '$lib/sites/logs';

describe('filterLines', () => {
	const lines = ['GET /a 200', 'POST /login 302', '[error] upstream timed out', 'GET /b 404'];

	it('keeps every line for an empty search', () => {
		expect(filterLines(lines, '')).toEqual(lines);
		expect(filterLines(lines, '   ')).toEqual(lines);
	});

	it('keeps the lines with the text, ignoring case', () => {
		expect(filterLines(lines, 'get')).toEqual(['GET /a 200', 'GET /b 404']);
		expect(filterLines(lines, 'ERROR')).toEqual(['[error] upstream timed out']);
	});

	it('takes the text as typed, not as a pattern', () => {
		expect(filterLines(lines, '[error]')).toEqual(['[error] upstream timed out']);
		expect(filterLines(lines, '.*')).toEqual([]);
	});
});
