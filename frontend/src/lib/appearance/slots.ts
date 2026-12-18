// locaDev's pages for family-ui's layout engine. Pages take options only.
import { configureSlots, optionPage } from 'family-ui/appearance/slots';
import type { SlotDef } from 'family-ui/appearance/slots';

export type SlotName = 'sites';

export const SLOTS: Readonly<Record<SlotName, SlotDef>> = {
	sites: optionPage({ view: ['list', 'cards', 'split'] }, 'builtin.sites-list')
};

/** Pages of later milestones: valid in a look, no layouts yet. */
export const RESERVED_SLOTS = ['settings', 'site', 'dashboard', 'databases'] as const;

configureSlots(SLOTS, RESERVED_SLOTS);
