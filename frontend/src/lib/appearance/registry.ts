// locaDev's looks and page layouts; the six themes come with family-ui.
import './slots';
import { configureRegistry } from 'family-ui/appearance/registry';
import classic from './builtin/look-classic.json';
import sitesList from './builtin/sites-list.json';
import sitesCards from './builtin/sites-cards.json';
import sitesSplit from './builtin/sites-split.json';

configureRegistry({ looks: [classic], layouts: [sitesList, sitesCards, sitesSplit] });

export * from 'family-ui/appearance/registry';
