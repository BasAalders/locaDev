// Settings page helpers (design §6.14). Pure, so they are tested on their own.
import type { PortInfo, PortState } from './api';

const STATE_TEXT: Record<PortState, string> = {
	ours: 'locaDev',
	free: 'free',
	taken: 'used by another program'
};

export function portStateText(p: Pick<PortInfo, 'state'>): string {
	return STATE_TEXT[p.state];
}

export interface PortRow {
	what: string;
	ports: number[];
	/** "80, 443" or "9840–9843" for a run of ports. */
	text: string;
	state: PortState;
}

function portsText(ports: number[]): string {
	const run = ports.length > 1 && ports.every((p, i) => i === 0 || p === (ports[i - 1] ?? NaN) + 1);
	return run ? `${ports[0]}–${ports.at(-1)}` : ports.join(', ');
}

/** Neighbouring ports with the same purpose and state share one line. */
export function groupPorts(ports: PortInfo[]): PortRow[] {
	const rows: { what: string; ports: number[]; state: PortState }[] = [];
	for (const p of ports) {
		const last = rows[rows.length - 1];
		if (last && last.what === p.what && last.state === p.state) last.ports.push(p.port);
		else rows.push({ what: p.what, ports: [p.port], state: p.state });
	}
	return rows.map((r) => ({ what: r.what, ports: r.ports, text: portsText(r.ports), state: r.state }));
}
