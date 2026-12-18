// The .env switch card's words (design §6.12), kept out of the component so they can be tested.
import type { EnvChange, EnvSwitch } from '$lib/api';

/** Can the switch be flipped? Off needs a .env with something to change. */
export function canSwitch(v: EnvSwitch): boolean {
	return v.on || (v.env_found && v.changes.length > 0);
}

/** The line under the card's title. */
export function switchNote(v: EnvSwitch): string {
	if (v.on) return "locaDev changed these lines. Switching off puts the old values back; anything else you edit in .env stays.";
	if (!v.env_found) return 'This project has no .env file.';
	if (v.changes.length === 0) return "This .env already uses locaDev's services.";
	return 'Switching on changes only these lines. locaDev keeps the old values, and switching off puts them back.';
}

/** A value as the card shows it: passwords hidden, missing and empty named. */
export function shown(key: string, value: string | null): string {
	if (value === null) return '(not set)';
	if (value === '') return '(empty)';
	if (/PASSWORD/i.test(key) && value.toLowerCase() !== 'null') return '••••••';
	return value;
}

export function shownChange(c: EnvChange): { from: string; to: string } {
	return { from: shown(c.key, c.from), to: shown(c.key, c.to) };
}

/** What switching off says about keys it left because the owner changed them. */
export function leftMessage(keys: string[]): string | null {
	if (keys.length === 0) return null;
	const list = keys.length === 1 ? keys[0] : `${keys.slice(0, -1).join(', ')} and ${keys[keys.length - 1]}`;
	return keys.length === 1
		? `You changed ${list} after switching on, so it was left as it is.`
		: `You changed ${list} after switching on, so they were left as they are.`;
}
