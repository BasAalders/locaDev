// The Doctor page and the Dashboard's warning line (M7 design, feature 11).
import type { DoctorCheck, DoctorFix } from '$lib/api';

const FIX_LABEL: Record<DoctorFix, string> = {
	'restart-web-server': 'Restart web server',
	'write-hosts': 'Write hosts file',
	'renew-certs': 'Renew certificates',
	'set-up': 'Set up'
};

export function fixLabel(fix: DoctorFix): string {
	return FIX_LABEL[fix];
}

function plural(n: number, one: string): string {
	return `${n} ${one}${n === 1 ? '' : 's'}`;
}

function and(items: string[]): string {
	return items.length <= 1 ? (items[0] ?? '') : `${items.slice(0, -1).join(', ')} and ${items[items.length - 1]}`;
}

/** How many checks are in each state, and one line about it. */
export function summary(checks: DoctorCheck[]): { ok: number; warn: number; problem: number; text: string } {
	const n = (s: DoctorCheck['state']) => checks.filter((c) => c.state === s).length;
	const ok = n('ok');
	const warn = n('warn');
	const problem = n('problem');
	const parts = [problem && plural(problem, 'problem'), warn && plural(warn, 'warning')].filter(Boolean) as string[];
	const text = parts.length ? `${parts.join(', ')}.` : `All ${checks.length} checks are fine.`;
	return { ok, warn, problem, text };
}

/** The Dashboard's line when a check is a problem; null when none is. */
export function dashboardLine(checks: DoctorCheck[]): string | null {
	const bad = checks.filter((c) => c.state === 'problem').map((c) => c.title);
	if (bad.length === 0) return null;
	return bad.length === 1 ? `Doctor found a problem: ${bad[0]}.` : `Doctor found ${bad.length} problems: ${and(bad)}.`;
}
