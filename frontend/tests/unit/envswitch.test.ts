import { describe, expect, it } from 'vitest';
import type { EnvSwitch } from '$lib/api';
import { canSwitch, leftMessage, shown, shownChange, switchNote } from '$lib/sites/envswitch';

const v = (over: Partial<EnvSwitch>): EnvSwitch => ({
	env_found: true,
	on: false,
	changes: [{ key: 'DB_HOST', from: 'mysql', to: '127.0.0.1' }],
	config_cached: false,
	...over
});

describe('canSwitch', () => {
	it('needs a .env with something to change, unless it is on', () => {
		expect(canSwitch(v({}))).toBe(true);
		expect(canSwitch(v({ changes: [] }))).toBe(false);
		expect(canSwitch(v({ env_found: false, changes: [] }))).toBe(false);
		expect(canSwitch(v({ on: true, changes: [] }))).toBe(true);
		expect(canSwitch(v({ on: true, env_found: false }))).toBe(true);
	});
});

describe('switchNote', () => {
	it('says what the switch does in each state', () => {
		expect(switchNote(v({}))).toMatch(/^Switching on changes only these lines/);
		expect(switchNote(v({ changes: [] }))).toBe("This .env already uses locaDev's services.");
		expect(switchNote(v({ env_found: false, changes: [] }))).toBe('This project has no .env file.');
		expect(switchNote(v({ on: true }))).toMatch(/^locaDev changed these lines/);
	});
});

describe('shown', () => {
	it('hides passwords and names missing and empty values', () => {
		expect(shown('DB_HOST', 'mysql')).toBe('mysql');
		expect(shown('MAIL_PASSWORD', 'secret')).toBe('••••••');
		expect(shown('MAIL_PASSWORD', 'null')).toBe('null');
		expect(shown('APP_URL', null)).toBe('(not set)');
		expect(shown('DB_SOCKET', '')).toBe('(empty)');
		expect(shownChange({ key: 'DB_PORT', from: null, to: '3306' })).toEqual({ from: '(not set)', to: '3306' });
	});
});

describe('leftMessage', () => {
	it('names the keys Restore left', () => {
		expect(leftMessage([])).toBeNull();
		expect(leftMessage(['DB_HOST'])).toBe('You changed DB_HOST after switching on, so it was left as it is.');
		expect(leftMessage(['DB_HOST', 'MAIL_HOST', 'APP_URL'])).toBe(
			'You changed DB_HOST, MAIL_HOST and APP_URL after switching on, so they were left as they are.'
		);
	});
});
