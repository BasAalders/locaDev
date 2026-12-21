// locaDev's pages for family-ui's layout engine: which pages have layouts,
// the blocks each page has, their variants and options. A layout can only
// name what is written here.
import { ARRANGE, configureSlots, optionPage } from 'family-ui/appearance/slots';
import type { SlotDef } from 'family-ui/appearance/slots';

export type SlotName = 'dashboard' | 'sites' | 'site' | 'databases';

export const SLOTS: Readonly<Record<SlotName, SlotDef>> = {
	dashboard: {
		blocks: {
			cpu: { small: true },
			mem: { small: true },
			sites: { small: true },
			services: { small: true },
			cpuchart: {},
			memchart: {},
			usage: { variants: ['table', 'compact'], required: true }
		},
		options: { arrange: ARRANGE },
		// Today's dashboard: the two tiles, the two graphs, then the table.
		classic: [
			{ cls: 'tiles', blocks: ['cpu', 'mem'] },
			{ cls: 'charts', blocks: ['cpuchart', 'memchart'] },
			{ cls: null, blocks: ['usage'] }
		],
		defaultLayout: 'builtin.dashboard-classic'
	},
	sites: optionPage({ view: ['list', 'cards', 'split'] }, 'builtin.sites-list'),
	site: optionPage({ tabs: ['side', 'top'], header: ['simple', 'hero'] }, 'builtin.site-side'),
	databases: optionPage({ view: ['list', 'cards'] }, 'builtin.databases-list')
};

/** Pages of later milestones: valid in a look, no layouts yet. */
export const RESERVED_SLOTS = ['settings'] as const;

configureSlots(SLOTS, RESERVED_SLOTS);
