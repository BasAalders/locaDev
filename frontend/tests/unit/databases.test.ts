import { describe, expect, it } from 'vitest';
import type { Cell, Column, TableInfo } from '../../src/lib/api';
import {
	cellText,
	editable,
	editKey,
	editResult,
	insertValues,
	keyOf,
	keyText,
	latest,
	nextSort,
	rangeText,
	rowRef,
	startEdit
} from '../../src/lib/databases';

function col(name: string, extra: Partial<Column> = {}): Column {
	return {
		name,
		column_type: 'varchar(255)',
		nullable: false,
		binary: false,
		auto_increment: false,
		has_default: false,
		...extra
	};
}

describe('databases', () => {
	it('cellText shows NULL, binary sizes and cut text', () => {
		expect(cellText({ kind: 'null' })).toBe('NULL');
		expect(cellText({ kind: 'binary', value: 16 })).toBe('(binary, 16 bytes)');
		expect(cellText({ kind: 'binary', value: 1 })).toBe('(binary, 1 byte)');
		expect(cellText({ kind: 'text', value: 'één 🎉' })).toBe('één 🎉');
		expect(cellText({ kind: 'text', value: 'abcdef' }, 3)).toBe('abc…');
		expect(cellText({ kind: 'text', value: 'abc' }, 3)).toBe('abc');
		expect(cellText({ kind: 'text', value: 'x'.repeat(250) })).toBe('x'.repeat(200) + '…');
	});

	it('nextSort cycles Asc, Desc, none; a new column starts at Asc', () => {
		expect(nextSort(null, 'name')).toEqual(['name', 'Asc']);
		expect(nextSort(['name', 'Asc'], 'name')).toEqual(['name', 'Desc']);
		expect(nextSort(['name', 'Desc'], 'name')).toBeNull();
		expect(nextSort(['name', 'Desc'], 'email')).toEqual(['email', 'Asc']);
		expect(nextSort(['name', 'Asc'], 'email')).toEqual(['email', 'Asc']);
	});

	it('rangeText counts from 1, with thousands separators', () => {
		expect(rangeText(1, 50, 1234)).toBe('Rows 51–100 of 1,234');
		expect(rangeText(0, 3, 3)).toBe('Rows 1–3 of 3');
		expect(rangeText(24, 34, 1234)).toBe('Rows 1,201–1,234 of 1,234');
		expect(rangeText(0, 0, 0)).toBe('No rows');
	});

	it('keyOf takes the key cells in key order, not column order', () => {
		const info: TableInfo = {
			columns: [col('note'), col('role_id'), col('user_id')],
			primary_key: ['user_id', 'role_id'],
			is_view: false
		};
		const row = [
			{ kind: 'text', value: 'hi' },
			{ kind: 'text', value: '7' },
			{ kind: 'text', value: '3' }
		] as const;
		expect(keyOf(info, [...row])).toEqual(['3', '7']);
	});

	it('keyText names the row by its key', () => {
		const info: TableInfo = {
			columns: [col('note'), col('role_id'), col('user_id')],
			primary_key: ['user_id', 'role_id'],
			is_view: false
		};
		const row = [
			{ kind: 'text' as const, value: 'hi' },
			{ kind: 'text' as const, value: '7' },
			{ kind: 'text' as const, value: '3' }
		];
		expect(keyText(info, row)).toBe('user_id 3, role_id 7');
	});

	it('editable: not binary columns, not read-only tables', () => {
		const info: TableInfo = {
			columns: [col('id'), col('avatar', { binary: true })],
			primary_key: ['id'],
			is_view: false
		};
		expect(editable(info, null, info.columns[0]!)).toBe(true);
		expect(editable(info, null, info.columns[1]!)).toBe(false);
		expect(editable(info, 'This is a view: it can\'t be edited here.', info.columns[0]!)).toBe(false);
	});

	it('insertValues leaves out the Default fields', () => {
		expect(
			insertValues({
				id: { mode: 'default', text: '9' },
				name: { mode: 'value', text: 'Bas' },
				email: { mode: 'null', text: 'ignored' },
				bio: { mode: 'value', text: '' }
			})
		).toEqual([
			['name', 'Bas'],
			['email', null],
			['bio', '']
		]);
		expect(insertValues({})).toEqual([]);
	});
});

describe('editing in place', () => {
	const info: TableInfo = {
		columns: [col('note', { nullable: true }), col('role_id'), col('user_id')],
		primary_key: ['user_id', 'role_id'],
		is_view: false
	};
	const row: Cell[] = [{ kind: 'null' }, { kind: 'text', value: '7' }, { kind: 'text', value: '3' }];

	it('rowRef takes the place and the key, as named pairs, when the row is picked', () => {
		expect(rowRef('shop', 'role_user', info, row)).toEqual({
			db: 'shop',
			table: 'role_user',
			key: [
				['user_id', '3'],
				['role_id', '7']
			],
			text: 'user_id 3, role_id 7'
		});
	});

	it('startEdit remembers the row, the column and the starting value', () => {
		const e = startEdit('shop', 'role_user', info, row, 0);
		expect(e.ref.key).toEqual([
			['user_id', '3'],
			['role_id', '7']
		]);
		expect(e).toMatchObject({ column: 'note', nullable: true, text: '', wasNull: true });
		const t = startEdit('shop', 'role_user', info, [{ kind: 'text', value: 'hi' }, row[1]!, row[2]!], 0);
		expect(t).toMatchObject({ text: 'hi', wasNull: false });
	});

	it('editResult saves only a change', () => {
		const e = startEdit('shop', 'role_user', info, [{ kind: 'text', value: 'hi' }, row[1]!, row[2]!], 0);
		expect(editResult(e, 'hi', false)).toBeNull();
		expect(editResult(e, 'hello', false)).toEqual({ value: 'hello' });
		expect(editResult(e, '', false)).toEqual({ value: '' });
		const n = startEdit('shop', 'role_user', info, row, 0);
		// An empty box on a NULL cell is still NULL, unless the owner typed in it.
		expect(editResult(n, '', false)).toBeNull();
		expect(editResult(n, '', true)).toEqual({ value: '' });
		expect(editResult(n, 'x', true)).toEqual({ value: 'x' });
	});

	it('editKey: Enter saves, Shift+Enter is a new line, Escape cancels', () => {
		expect(editKey({ key: 'Enter', shiftKey: false, isComposing: false })).toBe('save');
		expect(editKey({ key: 'Enter', shiftKey: true, isComposing: false })).toBeNull();
		expect(editKey({ key: 'Enter', shiftKey: false, isComposing: true })).toBeNull();
		expect(editKey({ key: 'Escape', shiftKey: false, isComposing: false })).toBe('cancel');
		expect(editKey({ key: 'a', shiftKey: false, isComposing: false })).toBeNull();
	});
});

describe('latest', () => {
	it('an older answer is ignored once a newer request has started', () => {
		const l = latest();
		const first = l.next();
		const second = l.next();
		expect(l.isLatest(first)).toBe(false);
		expect(l.isLatest(second)).toBe(true);
	});
});
