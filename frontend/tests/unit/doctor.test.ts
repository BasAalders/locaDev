import { describe, expect, it } from 'vitest';
import { dashboardLine, fixLabel, summary } from '$lib/doctor';
import type { DoctorCheck } from '$lib/api';

const c = (id: string, state: DoctorCheck['state'], title = id): DoctorCheck => ({ id, title, state, detail: '', fix: null });

describe('doctor', () => {
	it('summary counts each state and says the worst', () => {
		expect(summary([c('a', 'ok'), c('b', 'ok')])).toEqual({ ok: 2, warn: 0, problem: 0, text: 'All 2 checks are fine.' });
		expect(summary([c('a', 'ok'), c('b', 'warn')]).text).toBe('1 warning.');
		expect(summary([c('a', 'problem'), c('b', 'warn'), c('c', 'problem')]).text).toBe('2 problems, 1 warning.');
	});

	it('the dashboard line names the problems only', () => {
		expect(dashboardLine([c('a', 'ok'), c('b', 'warn')])).toBe(null);
		expect(dashboardLine([c('web', 'problem', 'Web server')])).toBe('Doctor found a problem: Web server.');
		expect(dashboardLine([c('web', 'problem', 'Web server'), c('hosts', 'problem', 'Hosts file')])).toBe(
			'Doctor found 2 problems: Web server and Hosts file.'
		);
	});

	it('each fix has a button label', () => {
		expect(fixLabel('restart-web-server')).toBe('Restart web server');
		expect(fixLabel('write-hosts')).toBe('Write hosts file');
		expect(fixLabel('renew-certs')).toBe('Renew certificates');
		expect(fixLabel('set-up')).toBe('Set up');
	});
});
