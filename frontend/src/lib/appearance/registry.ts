// locaDev's looks and page layouts; the six themes come with family-ui.
import './slots';
import { configureRegistry } from 'family-ui/appearance/registry';
import classic from './builtin/look-classic.json';
import sitesList from './builtin/sites-list.json';

configureRegistry({ looks: [classic], layouts: [sitesList] });

export * from 'family-ui/appearance/registry';
