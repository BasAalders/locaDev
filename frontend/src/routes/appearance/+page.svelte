<script lang="ts">
	// Appearance (design §6.14): looks, theme, navigation, surfaces, density,
	// text size, motion and page layouts. Everything is family-ui's settings
	// store; choices are kept in the window's storage.
	import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Choice from 'family-ui/appearance/Choice.svelte';
	import Miniature from 'family-ui/appearance/Miniature.svelte';
	import LayoutMiniature from 'family-ui/appearance/LayoutMiniature.svelte';
	import { applyLookWithUndo, resetWithUndo } from 'family-ui/appearance/undo';
	import { CARDS, DENSITIES, FONTS, MOTIONS, NAVS, RADII, TABLES, TILES } from 'family-ui/appearance/schema';
	import type { Settings } from 'family-ui/appearance/settings';
	import { LOOKS, THEMES, findLook, findTheme, layoutsFor } from '$lib/appearance/registry';
	import {
		appearance,
		currentTheme,
		isChangedFromLook,
		layoutFor,
		reducedMotion,
		setLayout,
		storageWorks,
		update
	} from '$lib/appearance/settings';
	import {
		CARD_LABELS,
		DENSITY_LABELS,
		FONT_LABELS,
		MOTION_LABELS,
		NAV_LABELS,
		RADIUS_LABELS,
		TABLE_LABELS,
		TILE_LABELS,
		options
	} from '$lib/appearance/page';

	const s = $derived($appearance);
	const look = $derived(findLook(s.look));
	const changed = $derived(isChangedFromLook(s));
	const lightThemes = THEMES.filter((t) => t.scheme === 'light');
	const darkThemes = THEMES.filter((t) => t.scheme === 'dark');
	const themeOptions = THEMES.map((t) => ({ value: t.id, label: t.name }));
	const lookOptions = LOOKS.map((l) => ({ value: l.id, label: l.name }));

	// Pages that have more than one layout; today only Sites.
	const PAGES = [{ slot: 'sites' as const, label: 'Sites' }];
	const layoutPages = $derived(PAGES.map((p) => ({ ...p, layouts: layoutsFor(p.slot) })).filter((p) => p.layouts.length > 0));

	const surfaces = $derived({ card: s.card, tile: s.tile, radius: s.radius });

	function set<K extends keyof Settings>(key: K) {
		return (v: Settings[K]) => update({ [key]: v } as Partial<Settings>);
	}
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Appearance</h1>
			<p class="muted">Changes apply at once. Reset to Classic brings back locaDev's own look.</p>
		</div>
		<Button size="sm" icon={RotateCcw} disabled={s.look === 'builtin.classic' && !changed} onclick={resetWithUndo}>Reset to Classic</Button>
	</div>

	{#if !$storageWorks}
		<Alert tone="warning" title="Choices won't be kept">These choices apply now, but won't be kept after a restart.</Alert>
	{/if}

	<section class="card" aria-labelledby="h-look">
		<div class="card-head">
			<h3 id="h-look">Look</h3>
			{#if changed && look}<span class="hint">Changed from {look.name}</span>{/if}
		</div>
		<div class="card-body">
			<p class="hint lead">A look sets the theme, navigation, surfaces and page layouts together.</p>
			<Choice label="Look" variant="cards" options={lookOptions} value={s.look} onchange={applyLookWithUndo}>
				{#snippet card(o)}
					{@const l = findLook(o.value)}
					{#if l}
						<Miniature theme={findTheme(l.theme)} nav={l.nav} surfaces={l.surfaces} />
						<span class="opt-name">{l.name}</span>
						{#if l.description}<span class="opt-desc">{l.description}</span>{/if}
					{/if}
				{/snippet}
			</Choice>
		</div>
	</section>

	<section class="card" aria-labelledby="h-theme">
		<div class="card-head"><h3 id="h-theme">Theme</h3></div>
		<div class="card-body stack-14">
			<Choice
				label="Theme"
				variant="cards"
				options={themeOptions}
				value={s.auto.on ? null : s.theme}
				onchange={(id) => update({ theme: id, auto: { ...s.auto, on: false } })}
			>
				{#snippet card(o)}
					<Miniature theme={findTheme(o.value)} nav={s.nav} {surfaces} />
					<span class="opt-name">{o.label}</span>
				{/snippet}
			</Choice>
			<label class="check">
				<input type="checkbox" checked={s.auto.on} onchange={(e) => update({ auto: { ...s.auto, on: e.currentTarget.checked } })} />
				<span>Match my computer</span>
				<span class="hint">Light or dark, as Windows is set. Now: {$currentTheme.name}.</span>
			</label>
			{#if s.auto.on}
				<div class="auto">
					<label>
						<span>When light</span>
						<select class="input" value={s.auto.light} onchange={(e) => update({ auto: { ...s.auto, light: e.currentTarget.value } })}>
							{#each lightThemes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
						</select>
					</label>
					<label>
						<span>When dark</span>
						<select class="input" value={s.auto.dark} onchange={(e) => update({ auto: { ...s.auto, dark: e.currentTarget.value } })}>
							{#each darkThemes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
						</select>
					</label>
				</div>
			{/if}
		</div>
	</section>

	<section class="card" aria-labelledby="h-layout">
		<div class="card-head"><h3 id="h-layout">Layout and text</h3></div>
		<div class="card-body">
			<div class="row-set">
				<span class="name">Navigation</span>
				<Choice label="Navigation" options={options(NAVS, NAV_LABELS)} value={s.nav} onchange={set('nav')} />
			</div>
			<div class="row-set">
				<span class="name">Density</span>
				<Choice label="Density" options={options(DENSITIES, DENSITY_LABELS)} value={s.density} onchange={set('density')} />
			</div>
			<div class="row-set">
				<span class="name">Text size</span>
				<Choice label="Text size" options={options(FONTS, FONT_LABELS)} value={s.font} onchange={set('font')} />
			</div>
			<div class="row-set">
				<span class="name">Motion</span>
				<div class="with-note">
					<Choice label="Motion" options={options(MOTIONS, MOTION_LABELS)} value={s.motion} onchange={set('motion')} disabled={$reducedMotion} />
					{#if $reducedMotion}<span class="hint">Your computer asks for less motion, so motion is off.</span>{/if}
				</div>
			</div>
		</div>
	</section>

	<section class="card" aria-labelledby="h-surfaces">
		<div class="card-head"><h3 id="h-surfaces">Surfaces</h3></div>
		<div class="card-body">
			<div class="row-set">
				<span class="name">Cards</span>
				<Choice label="Cards" options={options(CARDS, CARD_LABELS)} value={s.card} onchange={set('card')} />
			</div>
			<div class="row-set">
				<span class="name">Tiles</span>
				<Choice label="Tiles" options={options(TILES, TILE_LABELS)} value={s.tile} onchange={set('tile')} />
			</div>
			<div class="row-set">
				<span class="name">Tables</span>
				<Choice label="Tables" options={options(TABLES, TABLE_LABELS)} value={s.table} onchange={set('table')} />
			</div>
			<div class="row-set">
				<span class="name">Corners</span>
				<Choice label="Corners" options={options(RADII, RADIUS_LABELS)} value={s.radius} onchange={set('radius')} />
			</div>
		</div>
	</section>

	<section class="card" aria-labelledby="h-pages">
		<div class="card-head"><h3 id="h-pages">Page layouts</h3></div>
		<div class="card-body stack-14">
			{#each layoutPages as p (p.slot)}
				<div class="stack-8">
					<span class="name">{p.label}</span>
					<Choice
						label={`${p.label} layout`}
						variant="cards"
						options={p.layouts.map((l) => ({ value: l.id, label: l.name }))}
						value={layoutFor(s, p.slot).id}
						onchange={(id) => setLayout(p.slot, id)}
					>
						{#snippet card(o)}
							{@const l = p.layouts.find((x) => x.id === o.value)}
							{#if l}
								<LayoutMiniature layout={l} theme={$currentTheme} />
								<span class="opt-name">{l.name}</span>
								{#if l.description}<span class="opt-desc">{l.description}</span>{/if}
							{/if}
						{/snippet}
					</Choice>
				</div>
			{:else}
				<p class="muted">No page has more than one layout yet.</p>
			{/each}
		</div>
	</section>
</div>

<style>
	.lead {
		margin: 0 0 12px;
	}
	.opt-name {
		font-weight: 600;
		font-size: var(--text-sm);
	}
	.opt-desc {
		font-size: var(--text-xs);
		color: var(--text-muted);
	}
	.row-set {
		display: grid;
		grid-template-columns: 140px 1fr;
		align-items: center;
		gap: 8px 24px;
		padding: 12px 0;
		border-top: 1px solid var(--border);
	}
	.row-set:first-child {
		border-top: 0;
		padding-top: 0;
	}
	.row-set:last-child {
		padding-bottom: 0;
	}
	.name {
		font-weight: 600;
		font-size: var(--text-sm);
	}
	.with-note {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.check {
		display: flex;
		align-items: baseline;
		gap: 8px;
		flex-wrap: wrap;
		font-size: var(--text-sm);
	}
	.auto {
		display: flex;
		gap: 16px;
		flex-wrap: wrap;
	}
	.auto label {
		display: grid;
		gap: 4px;
		font-size: var(--text-sm);
		min-width: 180px;
	}
	.stack-8 {
		display: grid;
		gap: 8px;
	}
	@media (max-width: 640px) {
		.row-set {
			grid-template-columns: 1fr;
		}
	}
</style>
