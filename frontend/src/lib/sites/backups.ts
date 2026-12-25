// Site backups: words for the Backups card.
import type { Backup, BackupRestored } from '$lib/api';

export function backupLabel(b: Backup): string {
	if (b.auto) return 'Before restore (automatic)';
	return b.label ?? 'No label';
}

export function expiryText(b: Backup): string {
	if (b.days_left === null) return 'Kept';
	if (b.days_left === 0) return 'Goes within the hour';
	return `${b.days_left} day${b.days_left === 1 ? '' : 's'} left`;
}

/** After the named files a restore removes: how many more there are. */
export function moreText(named: number, all: number): string {
	return all > named ? `and ${all - named} more` : '';
}

export function restoredText(r: BackupRestored): string {
	return [`${r.written} file${r.written === 1 ? '' : 's'} put back, ${r.removed} removed.`, ...r.notes].join(' ');
}
