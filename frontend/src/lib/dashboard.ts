// Formatting for the Dashboard page (design §5.4, §6.13).

/** A percent of the whole PC: one decimal below 10%, none from 10%. */
export function formatCpu(n: number): string {
	return n < 9.95 ? `${n.toFixed(1)}%` : `${Math.round(n)}%`;
}

/** Bytes as MB, or GB from 1024 MB. */
export function formatMem(bytes: number): string {
	const mb = bytes / (1024 * 1024);
	return mb < 1024 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(1)} GB`;
}

/** Which sites keep a service running (site names without `.bas`). */
export function usedByText(names: string[]): string {
	return names.length === 0 ? 'Not used by a site' : `Used by ${names.map((n) => `${n}.bas`).join(', ')}`;
}

/** How many rows of a kind: sites on, services running. */
export function countOf(view: { rows: readonly { kind: string }[] }, kind: string): number {
	return view.rows.filter((r) => r.kind === kind).length;
}

/** A counted number as it is shown while it counts up. */
export function whole(n: number): string {
	return String(Math.round(n));
}
