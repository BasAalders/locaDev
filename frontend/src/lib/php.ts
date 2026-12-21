// Pure helpers for the PHP page; the texts match crates/core (phpini, phpmgr).
import type { FoundView, PathTool, PhpVersion } from './api';

/** A php.ini size: digits with K, M or G after them, or -1 where allowed. */
export function sizeOk(v: string, allowMinusOne: boolean): boolean {
	if (allowMinusOne && v === '-1') return true;
	return /^\d+[KMG]?$/.test(v);
}

/** A whole number of seconds. */
export function secondsOk(v: string): boolean {
	return /^\d+$/.test(v);
}

function andList(names: string[]): string {
	if (names.length <= 1) return names.join('');
	return `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
}

/** Why Remove is not allowed, or null. */
export function removeBlock(v: PhpVersion): string | null {
	if (v.default) return `PHP ${v.minor} is the default; make another version the default first`;
	if (v.sites.length) {
		const one = v.sites.length === 1;
		return `${andList(v.sites)} ${one ? 'uses' : 'use'} PHP ${v.minor}; give ${one ? 'it' : 'them'} another version first`;
	}
	return null;
}

/** Why Update is not allowed, or null. */
export function updateBlock(v: PhpVersion): string | null {
	if (!v.on_sites.length) return null;
	const one = v.on_sites.length === 1;
	return `Turn off ${andList(v.on_sites)} first: ${one ? 'it is' : 'they are'} running on PHP ${v.minor}`;
}

const TOOL_NAMES: Record<PathTool, string> = { Php: 'PHP', Composer: 'Composer', Node: 'Node' };

/** `8.2.12` from `PHP 8.2.12 (cli) …` or `v22.1.0`. */
function versionNumber(line: string | null): string | null {
	return line?.match(/\d+\.\d+(\.\d+)?/)?.[0] ?? null;
}

/** "PHP 8.2.12 in C:\php · system PATH". */
export function toolLabel(f: FoundView): string {
	const names = f.found.tools.map((t) => TOOL_NAMES[t]);
	const num = versionNumber(f.version);
	if (num && names.length === 1) names[0] = `${names[0]} ${num}`;
	const where = f.found.system ? 'system PATH' : 'your PATH';
	return `${andList(names)} in ${f.found.dir} · ${where}`;
}

/** The site details page's Xdebug line. */
export function xdebugStatus(minor: string, on: boolean): string {
	return `Xdebug: ${on ? 'on' : 'off'} for PHP ${minor}`;
}

/** Xdebug is a switch per PHP version, not per site. */
export function xdebugScope(minor: string): string {
	return `Applies to every site on PHP ${minor}.`;
}

/** How to start a debug session, under every Xdebug switch. */
export const XDEBUG_HOW = 'Start debugging with the Xdebug helper extension or ?XDEBUG_TRIGGER=1. PhpStorm listens on port 9003.';
