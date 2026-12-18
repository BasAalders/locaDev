import { describe, expect, it } from 'vitest';
import { groupPorts, portStateText } from '../../src/lib/settings';
import type { PortInfo } from '../../src/lib/api';

const p = (port: number, what: string, state: PortInfo['state'] = 'free'): PortInfo => ({ port, what, state });

describe('portStateText', () => {
	it('names each state in plain words', () => {
		expect(portStateText(p(80, 'Web server', 'ours'))).toBe('locaDev');
		expect(portStateText(p(3306, 'MariaDB', 'free'))).toBe('free');
		expect(portStateText(p(3306, 'MariaDB', 'taken'))).toBe('used by another program');
	});
});

describe('groupPorts', () => {
	it('puts one PHP version on one line as a range', () => {
		const rows = groupPorts([
			p(80, 'Web server', 'ours'),
			p(443, 'Web server', 'ours'),
			p(9840, 'PHP 8.4 workers'),
			p(9841, 'PHP 8.4 workers'),
			p(9842, 'PHP 8.4 workers'),
			p(9843, 'PHP 8.4 workers')
		]);
		expect(rows).toEqual([
			{ what: 'Web server', ports: [80, 443], text: '80, 443', state: 'ours' },
			{ what: 'PHP 8.4 workers', ports: [9840, 9841, 9842, 9843], text: '9840–9843', state: 'free' }
		]);
	});

	it('keeps ports of one label apart when their states differ', () => {
		const rows = groupPorts([p(1025, 'Mailpit (mail in)', 'ours'), p(9840, 'PHP 8.4 workers', 'ours'), p(9841, 'PHP 8.4 workers', 'taken')]);
		expect(rows.map((r) => [r.what, r.text, r.state])).toEqual([
			['Mailpit (mail in)', '1025', 'ours'],
			['PHP 8.4 workers', '9840', 'ours'],
			['PHP 8.4 workers', '9841', 'taken']
		]);
	});

	it('is empty for no ports', () => {
		expect(groupPorts([])).toEqual([]);
	});
});
