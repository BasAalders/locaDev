// The details page's Logs card (M7 design, feature 8).

/** The lines that hold `query` (as typed, any case); all for an empty one. */
export function filterLines(lines: string[], query: string): string[] {
	const q = query.trim().toLowerCase();
	if (!q) return lines;
	return lines.filter((l) => l.toLowerCase().includes(q));
}
