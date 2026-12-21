// Pure helpers for the Dumps page.

/** `C:\Sites\shop\` → `c:/sites/shop`: Windows paths compare without case. */
function norm(p: string): string {
	return p.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
}

/** Where a dump was made: the file inside its site's folder, then `:line`. */
export function dumpPlace(file: string, line: number, sitePath: string | null): string {
	if (!file) return 'Unknown file';
	let shown = file;
	if (sitePath) {
		const root = norm(sitePath);
		if (norm(file).startsWith(root + '/')) shown = file.slice(root.length + 1);
	}
	return line > 0 ? `${shown}:${line}` : shown;
}

/** `09:05:07`, the local clock time of a Unix time in seconds. */
export function dumpTime(seconds: number): string {
	const d = new Date(seconds * 1000);
	return [d.getHours(), d.getMinutes(), d.getSeconds()].map((n) => String(n).padStart(2, '0')).join(':');
}
