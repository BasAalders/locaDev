<script lang="ts">
	// Ctrl+K: fuzzy search over sites and their actions, pages, New site,
	// Add folder and the appearance actions. Arrow keys move, Enter runs,
	// Esc closes. The entries come from palette.ts.
	import { tick, type Component } from 'svelte';
	import { goto } from '$app/navigation';
	import Code from '@lucide/svelte/icons/code';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import FolderOpen from '@lucide/svelte/icons/folder-open';
	import FolderPlus from '@lucide/svelte/icons/folder-plus';
	import Globe from '@lucide/svelte/icons/globe';
	import LayoutGrid from '@lucide/svelte/icons/layout-grid';
	import Palette from '@lucide/svelte/icons/palette';
	import PanelLeft from '@lucide/svelte/icons/panel-left';
	import Plus from '@lucide/svelte/icons/plus';
	import Power from '@lucide/svelte/icons/power';
	import Search from '@lucide/svelte/icons/search';
	import Sparkles from '@lucide/svelte/icons/sparkles';
	import SquareTerminal from '@lucide/svelte/icons/square-terminal';
	import { toast } from 'family-ui/stores/toast';
	import { applyLookWithUndo } from 'family-ui/appearance/undo';
	import { listSites, openFolder, openInPhpStorm, openSite, openTerminal, setSiteOn, type SiteView } from '$lib/api';
	import { appearance, setLayout, update } from '$lib/appearance/settings';
	import { NAV } from '$lib/nav';
	import { buildEntries, rank, type Entry, type PaletteAction, type SiteDo } from '$lib/palette';
	import { errorMessage } from '$lib/sites/sites';
	import { paletteOpen, sidebarCollapsed } from '$lib/stores/ui';

	let query = $state('');
	let selected = $state(0);
	let input: HTMLInputElement | undefined = $state();
	let list: HTMLDivElement | undefined = $state();
	let returnFocus: HTMLElement | null = null;
	/** Fetched each time the palette opens; quietly empty if that fails. */
	let sites = $state<SiteView[]>([]);

	const pages = NAV.map((n) => ({ label: n.label, href: n.href }));
	const entries = $derived(
		buildEntries({ sites, pages, settings: $appearance, sidebarCollapsed: $sidebarCollapsed, query })
	);
	const shown = $derived(rank(entries, query));

	const SITE_ICON: Record<SiteDo, Component> = {
		details: Globe,
		open: ExternalLink,
		on: Power,
		off: Power,
		terminal: SquareTerminal,
		phpstorm: Code,
		folder: FolderOpen
	};
	function iconOf(e: Entry): Component {
		const a = e.action;
		switch (a.kind) {
			case 'site':
				return SITE_ICON[a.do];
			case 'goto':
				return NAV.find((n) => n.href === a.href)?.icon ?? Globe;
			case 'new-site':
				return Plus;
			case 'add-folder':
				return FolderPlus;
			case 'layout':
				return LayoutGrid;
			case 'sidebar':
				return PanelLeft;
			case 'motion':
				return Sparkles;
			default:
				return Palette;
		}
	}

	$effect(() => {
		// Typing puts the selection back on the first entry.
		void query;
		selected = 0;
	});

	$effect(() => {
		if ($paletteOpen) {
			returnFocus = document.activeElement as HTMLElement | null;
			query = '';
			listSites().then(
				(l) => (sites = l),
				() => (sites = [])
			);
			void tick().then(() => input?.focus({ preventScroll: true }));
		} else if (returnFocus) {
			returnFocus.focus?.({ preventScroll: true });
			returnFocus = null;
		}
	});

	function close() {
		paletteOpen.set(false);
	}

	async function siteAction(name: string, what: SiteDo) {
		const host = `${name}.bas`;
		const run = async (f: () => Promise<void>, fail: string, ok?: string) => {
			try {
				await f();
				if (ok) toast('ok', ok);
			} catch (e) {
				toast('bad', fail, errorMessage(e));
			}
		};
		switch (what) {
			case 'details':
				return goto(`/site?name=${encodeURIComponent(name)}`);
			case 'open':
				return run(() => openSite(name), `${host} didn't open`);
			case 'on':
				return run(() => setSiteOn(name, true), `${host} could not be turned on`, `${host} is on`);
			case 'off':
				return run(() => setSiteOn(name, false), `${host} could not be turned off`, `${host} is off`);
			case 'terminal':
				return run(() => openTerminal(name), "The terminal didn't open");
			case 'phpstorm':
				return run(() => openInPhpStorm(name), "PhpStorm didn't open");
			case 'folder':
				return run(() => openFolder(name), "The folder didn't open");
		}
	}

	function perform(a: PaletteAction) {
		switch (a.kind) {
			case 'goto':
				return void goto(a.href);
			case 'site':
				return void siteAction(a.name, a.do);
			case 'new-site':
				return void goto('/?new=1');
			case 'add-folder':
				return void goto('/?add=1');
			case 'theme':
				return update({ theme: a.id, auto: { ...$appearance.auto, on: false } });
			case 'look':
				return applyLookWithUndo(a.id);
			case 'layout':
				return setLayout(a.slot, a.id);
			case 'motion':
				return update({ motion: a.motion });
			case 'sidebar':
				return sidebarCollapsed.update((c) => !c);
		}
	}

	function move(d: number) {
		if (!shown.length) return;
		selected = (selected + d + shown.length) % shown.length;
		void tick().then(() => list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }));
	}

	function run(i: number) {
		const e = shown[i];
		if (!e) return;
		close();
		perform(e.action);
	}

	function onKeydown(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			move(1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			move(-1);
		} else if (e.key === 'Enter') {
			e.preventDefault();
			run(selected);
		} else if (e.key === 'Escape') {
			e.preventDefault();
			close();
		} else if (e.key === 'Tab') {
			e.preventDefault();
		}
	}

	function parts(label: string, marks: number[]): { text: string; mark: boolean }[] {
		const out: { text: string; mark: boolean }[] = [];
		const set = new Set(marks);
		for (let i = 0; i < label.length; i++) {
			const mark = set.has(i);
			const last = out[out.length - 1];
			if (last && last.mark === mark) last.text += label[i];
			else out.push({ text: label[i]!, mark });
		}
		return out;
	}
</script>

{#if $paletteOpen}
	<div class="palette" role="dialog" aria-label="Command palette" aria-modal="true">
		<div class="pal-in">
			<Search />
			<input
				bind:this={input}
				bind:value={query}
				placeholder="Search sites, pages and actions…"
				autocomplete="off"
				spellcheck="false"
				role="combobox"
				aria-label="Search commands"
				aria-expanded="true"
				aria-controls="pal-list"
				aria-activedescendant={shown.length ? `pal-${selected}` : undefined}
				onkeydown={onKeydown}
			/>
			<kbd>Esc</kbd>
		</div>
		<div class="pal-list" id="pal-list" role="listbox" aria-label="Commands" bind:this={list}>
			{#if !shown.length}
				<div class="pal-empty">
					Nothing matches “{query}”.<br /><span class="faint">Try a site's name, “terminal”, “theme” or “layout”.</span>
				</div>
			{/if}
			{#each shown as e, i (e.id)}
				{@const Icon = iconOf(e)}
				{#if i === 0 || shown[i - 1]?.group !== e.group}
					<div class="pal-group" role="presentation">{e.group}</div>
				{/if}
				<!-- Keyboard use goes through the search box (aria-activedescendant). -->
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<div
					class="pal-item"
					id="pal-{i}"
					role="option"
					tabindex="-1"
					aria-selected={i === selected}
					onclick={() => run(i)}
					onmousemove={() => (selected = i)}
				>
					<Icon />
					<span>
						{#each parts(e.label, e.marks) as p, j (j)}{#if p.mark}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}
					</span>
					<span class="meta"><kbd class="enter">↵</kbd></span>
				</div>
			{/each}
		</div>
		<div class="pal-foot">
			<span><kbd>↑</kbd><kbd>↓</kbd>Move</span><span><kbd>↵</kbd>Run</span><span><kbd>Esc</kbd>Close</span>
			<span class="hint-sites">Type a site's name for its actions</span>
		</div>
	</div>
{/if}

<style>
	.hint-sites {
		margin-left: auto;
	}
</style>
