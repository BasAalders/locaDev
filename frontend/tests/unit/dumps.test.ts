import { describe, expect, it } from 'vitest';
import { dumpPlace, dumpTime } from '../../src/lib/dumps';

describe('dumpPlace', () => {
	it('shows the file inside its site folder, with the line', () => {
		expect(dumpPlace('C:\\Users\\bas\\Sites\\shop\\app\\Http\\Controllers\\Home.php', 12, 'C:\\Users\\bas\\Sites\\shop')).toBe(
			'app\\Http\\Controllers\\Home.php:12'
		);
		expect(dumpPlace('c:/users/bas/sites/SHOP/routes/web.php', 3, 'C:\\Users\\bas\\Sites\\shop\\')).toBe('routes/web.php:3');
	});
	it('keeps the whole path outside a site, and drops a line of 0', () => {
		expect(dumpPlace('D:\\x\\y.php', 4, null)).toBe('D:\\x\\y.php:4');
		expect(dumpPlace('D:\\x\\y.php', 0, 'C:\\Sites\\shop')).toBe('D:\\x\\y.php');
		expect(dumpPlace('', 0, null)).toBe('Unknown file');
	});
});

describe('dumpTime', () => {
	it('is the clock time, with seconds', () => {
		const t = new Date(2026, 11, 21, 9, 5, 7).getTime() / 1000;
		expect(dumpTime(t)).toBe('09:05:07');
	});
});
