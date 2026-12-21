// Proxy sites (M7 design, feature 6): the port box's own check. The app
// checks again, and also refuses locaDev's own ports.

/** Why the typed port can't be used, or null when it can. */
export function portError(input: string): string | null {
	const t = input.trim();
	if (!t) return 'Type the port your app listens on.';
	if (!/^\d+$/.test(t)) return 'Choose a port from 1 to 65535.';
	const n = Number(t);
	return n >= 1 && n <= 65535 ? null : 'Choose a port from 1 to 65535.';
}
