// locaDev's looks and page layouts; the six themes come with family-ui.
// Per page, the page's default layout comes first.
import './slots';
import { configureRegistry } from 'family-ui/appearance/registry';
import classic from './builtin/looks/classic.json';
import aurora from './builtin/looks/aurora.json';
import harbor from './builtin/looks/harbor.json';
import office from './builtin/looks/office.json';
import operator from './builtin/looks/operator.json';
import dashboardClassic from './builtin/layouts/dashboard-classic.json';
import dashboardTiles from './builtin/layouts/dashboard-tiles.json';
import dashboardSplit from './builtin/layouts/dashboard-split.json';
import dashboardCommand from './builtin/layouts/dashboard-command.json';
import sitesList from './builtin/layouts/sites-list.json';
import sitesCards from './builtin/layouts/sites-cards.json';
import sitesSplit from './builtin/layouts/sites-split.json';
import siteSide from './builtin/layouts/site-side.json';
import siteTop from './builtin/layouts/site-top.json';
import siteHero from './builtin/layouts/site-hero.json';
import siteHeroTop from './builtin/layouts/site-hero-top.json';
import databasesList from './builtin/layouts/databases-list.json';
import databasesCards from './builtin/layouts/databases-cards.json';

configureRegistry({
	looks: [classic, aurora, harbor, office, operator],
	layouts: [
		dashboardClassic,
		dashboardTiles,
		dashboardSplit,
		dashboardCommand,
		sitesList,
		sitesCards,
		sitesSplit,
		siteSide,
		siteTop,
		siteHero,
		siteHeroTop,
		databasesList,
		databasesCards
	]
});

export * from 'family-ui/appearance/registry';
