// Configures family-ui once for locaDev (M1a ruling: configure, not factories).
import './registry';
import { configureStorage } from 'family-ui/appearance/settings';

configureStorage('locadev-appearance');

export * from 'family-ui/appearance/settings';
