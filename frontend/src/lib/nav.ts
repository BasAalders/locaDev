import Bug from '@lucide/svelte/icons/bug';
import CodeXml from '@lucide/svelte/icons/code-xml';
import Database from '@lucide/svelte/icons/database';
import Gauge from '@lucide/svelte/icons/gauge';
import Stethoscope from '@lucide/svelte/icons/stethoscope';
import Globe from '@lucide/svelte/icons/globe';
import Mail from '@lucide/svelte/icons/mail';
import Palette from '@lucide/svelte/icons/palette';
import Settings from '@lucide/svelte/icons/settings';
import type { Component } from 'svelte';

export interface NavItem {
	label: string;
	href: string;
	icon: Component;
}

export interface NavGroup {
	/** A small heading above the group; null for the top group. */
	label: string | null;
	items: readonly NavItem[];
}

/** The sidebar's groups, top to bottom. */
export const NAV_GROUPS: readonly NavGroup[] = [
	{
		label: null,
		items: [
			{ label: 'Dashboard', href: '/dashboard', icon: Gauge },
			{ label: 'Sites', href: '/', icon: Globe }
		]
	},
	{
		label: 'Tools',
		items: [
			{ label: 'Databases', href: '/databases', icon: Database },
			{ label: 'Mail', href: '/mail', icon: Mail },
			{ label: 'PHP', href: '/php', icon: CodeXml },
			{ label: 'Dumps', href: '/dumps', icon: Bug }
		]
	}
];

/** Pinned to the bottom of the sidebar. */
export const NAV_FOOT: readonly NavItem[] = [
	{ label: 'Appearance', href: '/appearance', icon: Palette },
	{ label: 'Doctor', href: '/doctor', icon: Stethoscope },
	{ label: 'Settings', href: '/settings', icon: Settings }
];

/** Every item, in sidebar order. */
export const NAV: readonly NavItem[] = [...NAV_GROUPS.flatMap((g) => g.items), ...NAV_FOOT];

/** `/` matches itself, a site's details (`/site`) and New site's progress (`/new`); other items match their sub-pages too. */
export function isCurrent(href: string, path: string): boolean {
	const p = path.replace(/\/$/, '') || '/';
	if (href === '/') return p === '/' || p === '/site' || p === '/new';
	return p === href || p.startsWith(href + '/');
}

export function pageTitle(path: string): string {
	return NAV.find((n) => isCurrent(n.href, path))?.label ?? 'locaDev';
}
