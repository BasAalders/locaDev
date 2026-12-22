import { describe, expect, it } from 'vitest';
import type { Snapshot } from '$lib/api';
import { restoreText, sizeText, snapshotLabel, stampDate } from '$lib/sites/snapshots';

const snap = (over: Partial<Snapshot>): Snapshot => ({
	file: 'shop-20261221-130509.sql',
	db: 'shop',
	stamp: '20261221-130509',
	label: null,
	size: 1024,
	auto: false,
	other_db: false,
	...over
});

describe('stampDate', () => {
	it('reads the UTC stamp', () => {
		expect(stampDate('20261221-130509')?.toISOString()).toBe('2026-12-21T13:05:09.000Z');
		expect(stampDate('nonsense')).toBeNull();
	});
});

describe('sizeText', () => {
	it('uses B, KB, MB and GB', () => {
		expect(sizeText(512)).toBe('512 B');
		expect(sizeText(2048)).toBe('2 KB');
		expect(sizeText(5.5 * 1024 * 1024)).toBe('5.5 MB');
		expect(sizeText(3 * 1024 ** 3)).toBe('3 GB');
	});
});

describe('snapshotLabel', () => {
	it('names automatic and unlabelled snapshots', () => {
		expect(snapshotLabel(snap({}))).toBe('No label');
		expect(snapshotLabel(snap({ label: 'before-seed' }))).toBe('before-seed');
		expect(snapshotLabel(snap({ label: 'before-restore', auto: true }))).toBe('Before restore (automatic)');
	});
});

describe('restoreText', () => {
	it('names the database that is replaced', () => {
		expect(restoreText(snap({}), 'shop', 'Dec 21')).toBe('shop goes back to Dec 21. Everything in it now is replaced.');
	});
	it('says so when the snapshot is of another database', () => {
		const t = restoreText(snap({ db: 'shop', other_db: true }), 'shop_new', 'Dec 21');
		expect(t).toContain('was taken of shop');
		expect(t).toContain('Everything in shop_new now is replaced');
	});
});
