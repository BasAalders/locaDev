import { describe, expect, it } from 'vitest';
import type { Column, TableInfo } from '../../src/lib/api';
import { cellText, editable, insertValues, keyOf, keyText, nextSort, rangeText } from '../../src/lib/databases';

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
