// The .env editor's logic, kept out of the component so it can be tested.
import { errorMessage } from './sites';

/** Line numbers for the editor's gutter, one per line. */
export function gutter(text: string): string {
	const n = text.split(/\r?\n/).length;
	return Array.from({ length: n }, (_, i) => String(i + 1)).join('\n');
}

/** What a failed save says; `changed`: the file changed on disk. */
export function saveError(e: unknown): { changed: boolean; message: string } {
	if (e && typeof e === 'object' && 'kind' in e) {
		const err = e as { kind: string; message?: string };
		if (err.kind === 'changed') return { changed: true, message: '.env changed outside locaDev. Reload it to see the new version.' };
		if (err.kind === 'error') return { changed: false, message: err.message ?? 'Something went wrong.' };
	}
	return { changed: false, message: errorMessage(e) };
}

/** What Cancel does: close, or first ask "Discard your changes?" when
 * there are unsaved edits (Esc and a click outside do nothing then). */
export function closeStep(dirty: boolean): 'close' | 'ask' {
	return dirty ? 'ask' : 'close';
}
