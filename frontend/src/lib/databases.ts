// Helpers for the Databases page (design §5.5, §6.13).
import type { Cell, Column, SortDir, TableInfo } from './api';

/** Rows on one page; the same as the app's PAGE_ROWS. */
export const PAGE_ROWS = 50;

/** How a cell reads in the grid. */
export function cellText(c: Cell, max = 200): string {
	if (c.kind === 'null') return 'NULL';
	if (c.kind === 'binary') return `(binary, ${c.value} ${c.value === 1 ? 'byte' : 'bytes'})`;
	const chars = [...c.value];
	return chars.length > max ? chars.slice(0, max).join('') + '…' : c.value;
}

/** A header click: Asc, then Desc, then no sort. Another column starts at Asc. */
export function nextSort(current: [string, SortDir] | null, column: string): [string, SortDir] | null {
	if (!current || current[0] !== column) return [column, 'Asc'];
	return current[1] === 'Asc' ? [column, 'Desc'] : null;
}

const n = (x: number) => x.toLocaleString('en-US');

/** "Rows 51–100 of 1,234" for page 1 (pages start at 0). */
export function rangeText(page: number, shown: number, total: number): string {
	if (total === 0 || shown === 0) return 'No rows';
	const first = page * PAGE_ROWS + 1;
	return `Rows ${n(first)}–${n(first + shown - 1)} of ${n(total)}`;
}

/** The row's primary key, as text, in key order. */
export function keyOf(info: TableInfo, row: Cell[]): string[] {
	return info.primary_key.map((k) => {
		const c = row[info.columns.findIndex((col) => col.name === k)];
		return c && c.kind === 'text' ? c.value : '';
	});
}

/** The row's key as words, for a confirm: "id 101", or "user_id 3, role_id 7". */
export function keyText(info: TableInfo, row: Cell[]): string {
	const key = keyOf(info, row);
	return info.primary_key.map((k, i) => `${k} ${key[i]}`).join(', ');
}

/** Whether a cell of this column can be changed here. */
export function editable(_info: TableInfo, readOnly: string | null, column: Column): boolean {
	return readOnly === null && !column.binary;
}

export type FieldMode = 'default' | 'value' | 'null';

/** The Add row fields to send: Default fields are left out, so the column gets its default. */
export function insertValues(fields: Record<string, { mode: FieldMode; text: string }>): [string, string | null][] {
	return Object.entries(fields)
		.filter(([, f]) => f.mode !== 'default')
		.map(([name, f]) => [name, f.mode === 'null' ? null : f.text]);
}
