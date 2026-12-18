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
