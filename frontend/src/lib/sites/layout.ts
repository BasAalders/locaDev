// Sites page layouts (design §6.14).

/** Split's chosen site: the wanted one if it is still there, else the first, else none. */
export function pickSelected(names: string[], wanted: string | null): string | null {
	if (wanted !== null && names.includes(wanted)) return wanted;
	return names[0] ?? null;
}
