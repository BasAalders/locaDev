import { describe, expect, it } from 'vitest';
import type { Backup } from '$lib/api';
import { backupLabel, expiryText, moreText, restoredText } from '$lib/sites/backups';

const b = (over: Partial<Backup>): Backup => ({
	id: '20261225-100000',
	label: null,
	created: 1_798_192_800,
	keep: false,
	auto: false,
	db: 'shop',
	size: 1024,
	days_left: 6,
	...over
});

describe('expiryText', () => {
	it('says when a backup goes', () => {
		expect(expiryText(b({}))).toBe('6 days left');
		expect(expiryText(b({ days_left: 1 }))).toBe('1 day left');
		expect(expiryText(b({ days_left: 0 }))).toBe('Goes within the hour');
		expect(expiryText(b({ keep: true, days_left: null }))).toBe('Kept');
	});
});

describe('backupLabel', () => {
	it('names automatic and unlabelled backups', () => {
		expect(backupLabel(b({ label: 'before update' }))).toBe('before update');
		expect(backupLabel(b({}))).toBe('No label');
		expect(backupLabel(b({ auto: true }))).toBe('Before restore (automatic)');
	});
});

describe('moreText', () => {
	it('counts the files that are not named', () => {
		expect(moreText(3, 3)).toBe('');
		expect(moreText(100, 250)).toBe('and 150 more');
	});
});

describe('restoredText', () => {
	it('sums up and passes the notes on', () => {
		expect(restoredText({ written: 1, removed: 0, notes: [] })).toBe('1 file put back, 0 removed.');
		expect(restoredText({ written: 4, removed: 2, notes: ['Do this.'] })).toBe('4 files put back, 2 removed. Do this.');
	});
});
