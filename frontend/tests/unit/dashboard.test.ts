import { describe, expect, it } from 'vitest';
import { countOf, formatCpu, formatMem, usedByText, whole } from '../../src/lib/dashboard';

const MB = 1024 * 1024;

describe('dashboard', () => {
	it('CPU has one decimal below 10%, none from 10%', () => {
		expect(formatCpu(0)).toBe('0.0%');
		expect(formatCpu(0.44)).toBe('0.4%');
		expect(formatCpu(9.94)).toBe('9.9%');
		expect(formatCpu(10)).toBe('10%');
		expect(formatCpu(12.4)).toBe('12%');
		expect(formatCpu(99.6)).toBe('100%');
	});
	it('RAM is in MB, and in GB from 1024 MB', () => {
		expect(formatMem(0)).toBe('0 MB');
		expect(formatMem(84 * MB + 100)).toBe('84 MB');
		expect(formatMem(1023 * MB)).toBe('1023 MB');
		expect(formatMem(1024 * MB)).toBe('1.0 GB');
		expect(formatMem(1.24 * 1024 * MB)).toBe('1.2 GB');
	});
	it('a service names the sites that use it', () => {
		expect(usedByText(['shop', 'blog'])).toBe('Used by shop.bas, blog.bas');
		expect(usedByText(['shop'])).toBe('Used by shop.bas');
		expect(usedByText([])).toBe('Not used by a site');
	});
});

describe('tiles', () => {
	const row = (kind: 'site' | 'service' | 'app') => ({ key: kind, label: kind, kind, cpu: 0, mem: 0, used_by: [] });
	it('counts the rows of a kind', () => {
		expect(countOf({ rows: [row('site'), row('site'), row('service'), row('app')] }, 'site')).toBe(2);
		expect(countOf({ rows: [] }, 'service')).toBe(0);
	});
	it('shows a counted number whole', () => {
		expect(whole(2.6)).toBe('3');
		expect(whole(0)).toBe('0');
	});
});
