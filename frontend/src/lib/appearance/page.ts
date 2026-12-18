// Words for the Appearance page's choices (design §6.14). Each map covers its
// schema list exactly (tested), so a new value in family-ui fails the build.
import type { Card, Density, Font, Motion, Nav, Radius, Table, Tile } from 'family-ui/appearance/schema';

export const NAV_LABELS: Record<Nav, string> = { left: 'Left', right: 'Right', top: 'Top', rail: 'Rail' };
export const CARD_LABELS: Record<Card, string> = { flat: 'Flat', outlined: 'Outlined', raised: 'Raised', glass: 'Glass' };
export const TILE_LABELS: Record<Tile, string> = { plain: 'Plain', tinted: 'Tinted', gradient: 'Gradient', ring: 'Ring' };
export const TABLE_LABELS: Record<Table, string> = { lines: 'Lines', striped: 'Striped' };
export const RADIUS_LABELS: Record<Radius, string> = { sharp: 'Sharp', soft: 'Soft', round: 'Round' };
export const DENSITY_LABELS: Record<Density, string> = { comfortable: 'Comfortable', compact: 'Compact' };
export const FONT_LABELS: Record<Font, string> = { s: 'Small', m: 'Medium', l: 'Large' };
export const MOTION_LABELS: Record<Motion, string> = { full: 'Full', subtle: 'Subtle', off: 'Off' };

/** Options for family-ui's `Choice`, in the schema's order. */
export function options<T extends string>(values: readonly T[], labels: Record<T, string>): { value: T; label: string }[] {
	return values.map((value) => ({ value, label: labels[value] }));
}
