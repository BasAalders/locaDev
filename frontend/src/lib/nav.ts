import Globe from '@lucide/svelte/icons/globe';
import Settings from '@lucide/svelte/icons/settings';
import type { Component } from 'svelte';

export interface NavItem {
	label: string;
	href: string;
	icon: Component;
}

export const NAV: readonly NavItem[] = [
	{ label: 'Sites', href: '/', icon: Globe },
	{ label: 'Settings', href: '/settings', icon: Settings }
];

/** `/` only matches itself; other items match their sub-pages too. */
export function isCurrent(href: string, path: string): boolean {
	const p = path.replace(/\/$/, '') || '/';
	return href === '/' ? p === '/' : p === href || p.startsWith(href + '/');
}

export function pageTitle(path: string): string {
	return NAV.find((n) => isCurrent(n.href, path))?.label ?? 'locaDev';
}
