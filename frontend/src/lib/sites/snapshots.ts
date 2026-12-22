// Database snapshots: words and numbers for the Snapshots card.
import type { Snapshot } from '$lib/api';

/** A snapshot's `YYYYMMDD-HHMMSS` stamp (UTC) as a date. */
export function stampDate(stamp: string): Date | null {
	const m = /^(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})$/.exec(stamp);
	if (!m) return null;
	const [y, mo, d, h, mi, s] = m.slice(1).map(Number) as [number, number, number, number, number, number];
	return new Date(Date.UTC(y, mo - 1, d, h, mi, s));
}

export function sizeText(bytes: number): string {
	const units = ['B', 'KB', 'MB', 'GB'];
	let v = bytes;
	let i = 0;
	while (v >= 1024 && i < units.length - 1) {
		v /= 1024;
		i++;
	}
	const n = i === 0 ? String(v) : String(Math.round(v * 10) / 10);
	return `${n} ${units[i]}`;
}

export function snapshotLabel(s: Snapshot): string {
	if (s.auto) return 'Before restore (automatic)';
	return s.label ?? 'No label';
}

/** What Restore does, for its confirmation: `db` is the site's database now. */
export function restoreText(s: Snapshot, db: string, when: string): string {
	const from = s.other_db ? `This snapshot was taken of ${s.db}, but the site now uses ${db}. ` : '';
	return `${from}${db} goes back to ${when}. Everything in ${s.other_db ? db : 'it'} now is replaced.`;
}
