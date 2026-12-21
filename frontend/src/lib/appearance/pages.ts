// The pages that have layouts, in the order the Appearance page, the palette
// and the Layout menus list them.
import type { SlotName } from './slots';

export interface LayoutPage {
	slot: SlotName;
	label: string;
}

export const LAYOUT_PAGES: readonly LayoutPage[] = [
	{ slot: 'dashboard', label: 'Dashboard' },
	{ slot: 'sites', label: 'Sites' },
	{ slot: 'site', label: 'Site details' },
	{ slot: 'databases', label: 'Databases' }
];
