<script lang="ts">
	// Appearance (design §6.14, M7 feature 12): looks, colours, navigation,
	// page layouts, surfaces and motion. Everything is family-ui's settings
	// store; choices are kept in the window's storage and apply at once.
	import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import ProgressBar from 'family-ui/ui/ProgressBar.svelte';
	import Choice from 'family-ui/appearance/Choice.svelte';
	import Miniature from 'family-ui/appearance/Miniature.svelte';
	import LayoutMiniature from 'family-ui/appearance/LayoutMiniature.svelte';
	import { countUp } from 'family-ui/appearance/actions';
	import { optionOf } from 'family-ui/appearance/layout';
	import { applyLookWithUndo, resetWithUndo } from 'family-ui/appearance/undo';
	import { CARDS, DENSITIES, FONTS, MOTIONS, NAVS, RADII, TABLES, TILES } from 'family-ui/appearance/schema';
	import type { Settings } from 'family-ui/appearance/settings';
	import { LOOKS, THEMES, findLook, findTheme, layoutsFor } from '$lib/appearance/registry';
	import {
		appearance,
		currentTheme,
		isChangedFromLook,
		layoutFor,
		motionLevel,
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
		MOTION_TEXT,
		NAV_LABELS,
		NEW_THEMES,
		RADIUS_LABELS,
		TABLE_LABELS,
		TILE_LABELS,
		options
	} from '$lib/appearance/page';
	import PageMiniature from '$lib/appearance/ui/PageMiniature.svelte';

	const s = $derived($appearance);
	const lookValue = $derived(findLook(s.look) ? s.look : null);
	const changed = $derived(isChangedFromLook(s));
	const lightThemes = THEMES.filter((t) => t.scheme === 'light');
	const darkThemes = THEMES.filter((t) => t.scheme === 'dark');
	const THEME_OPTIONS = THEMES.map((t) => ({ value: t.id, label: t.name }));
	const LOOK_OPTIONS = LOOKS.map((l) => ({ value: l.id, label: l.name }));
	const pickTheme = (id: string) => update({ theme: id, auto: { ...s.auto, on: false } });

	const dashLayouts = layoutsFor('dashboard');
	const asOptions = (slot: string) => layoutsFor(slot).map((l) => ({ value: l.id, label: l.name }));
	/** The drawing for an option-only layout. */
	function miniKind(slot: 'sites' | 'site' | 'databases', id: string) {
		const l = layoutsFor(slot).find((x) => x.id === id)!;
		if (slot !== 'site') return optionOf(l, slot, 'view') as 'list' | 'cards' | 'split';
		const tabs = optionOf(l, 'site', 'tabs') as 'side' | 'top';
		return optionOf(l, 'site', 'header') === 'hero' ? (`hero-${tabs}` as const) : tabs;
	}
	const layoutDesc = (slot: string, id: string) => layoutsFor(slot).find((l) => l.id === id)?.description;

	let replay = $state(0);

	function set<K extends keyof Settings>(key: K) {
		return (v: Settings[K]) => update({ [key]: v } as Partial<Settings>);
	}

	const SECTIONS = [
		['look', 'Look'],
		['colours', 'Colours'],
		['navigation', 'Navigation'],
		['layouts', 'Page layouts'],
		['surfaces', 'Surfaces'],
		['motion', 'Motion']
	] as const;
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Appearance</h1>
			<p>Changes apply at once and are kept on this PC. Reset to Classic brings back locaDev's own look.</p>
		</div>
		<Button icon={RotateCcw} disabled={s.look === 'builtin.classic' && !changed} onclick={resetWithUndo}>Reset to Classic</Button>
	</div>

	{#if !$storageWorks}
		<Alert tone="warning" title="Choices won't be kept">These choices apply now, but won't be kept after a restart.</Alert>
	{/if}

	<div class="ap">
		<nav class="toc" aria-label="Sections">
			{#each SECTIONS as [id, label] (id)}<a href="#{id}">{label}</a>{/each}
		</nav>

		<div class="secs">
			<section id="look" aria-labelledby="h-look">
				<h2 id="h-look">Look{#if changed && lookValue}{" "}<span class="chg muted">· changed below</span>{/if}</h2>
				<p class="muted">A look sets colours, menu, page layouts and surfaces in one click. It turns off “Match my computer” so you see its colours; motion stays as you set it.</p>
				<Choice class="looks" label="Look" variant="cards" options={LOOK_OPTIONS} value={lookValue} onchange={applyLookWithUndo}>
					{#snippet card(o)}
						{@const l = findLook(o.value)}
						{#if l}
							{@const t = findTheme(l.theme)}
							<Miniature theme={t} nav={l.nav} surfaces={l.surfaces} />
							<span class="ltext">
								<span class="cname">{l.name}</span>
								{#if l.description}<span class="cdesc muted">{l.description}</span>{/if}
								<span class="ltheme faint">Theme: {t.name}</span>
							</span>
						{/if}
					{/snippet}
				</Choice>
				<p class="muted small">Click a look, the selected one too, to bring back all of its own choices.</p>
			</section>

			<section id="colours" aria-labelledby="h-colours">
				<h2 id="h-colours">Colours</h2>
				<p class="muted">Colours only. Every theme keeps text easy to read.</p>
				<Choice class="themes" label="Theme" variant="cards" options={THEME_OPTIONS} value={s.auto.on ? null : s.theme} onchange={pickTheme}>
					{#snippet card(o)}
						{@const t = findTheme(o.value)}
						<span class="chips" aria-hidden="true">
							<i style:background={t.colors.bgSidebar}></i><i style:background={t.colors.bg}></i><i style:background={t.colors.bgElevated}></i><i style:background={t.colors.accent}></i>
						</span>
						<span class="cname">{t.name}{#if NEW_THEMES.has(t.id)}{' '}<Badge tone="accent">New</Badge>{/if}</span>
						{#if t.description}<span class="cdesc muted">{t.description}</span>{/if}
					{/snippet}
				</Choice>
				<label class="auto">
					<input
						type="checkbox"
						class="switch"
						role="switch"
						checked={s.auto.on}
						onchange={(e) => update({ auto: { ...s.auto, on: e.currentTarget.checked } })}
					/>
					<span>Match my computer</span>
					<span class="faint small">Light or dark, as Windows is set.</span>
				</label>
				{#if s.auto.on}
					<div class="auto-pick">
						<label>
							<span>When Windows is light</span>
							<select class="input" value={s.auto.light} onchange={(e) => update({ auto: { ...s.auto, light: e.currentTarget.value } })}>
								{#each lightThemes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
							</select>
						</label>
						<label>
							<span>When Windows is dark</span>
							<select class="input" value={s.auto.dark} onchange={(e) => update({ auto: { ...s.auto, dark: e.currentTarget.value } })}>
								{#each darkThemes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
							</select>
						</label>
					</div>
					<p class="muted small">Using {$currentTheme.name} right now.</p>
				{/if}
			</section>

			<section id="navigation" aria-labelledby="h-navigation">
				<h2 id="h-navigation">Navigation</h2>
				<p class="muted">Where the menu sits. A sidebar can also be collapsed to icons with the button at its foot.</p>
				<Choice class="navs" label="Navigation" variant="cards" options={options(NAVS, NAV_LABELS)} value={s.nav} onchange={set('nav')}>
					{#snippet card(o)}
						<Miniature theme={$currentTheme} nav={o.value} />
						<span class="cname">{o.label}</span>
					{/snippet}
				</Choice>
			</section>

			<section id="layouts" aria-labelledby="h-layouts">
				<h2 id="h-layouts">Page layouts</h2>
				<p class="muted">How each page is arranged. Each page also has a Layout button at the top.</p>
				<div class="srow">
					<span class="slabel">Dashboard</span>
					<Choice
						class="navs"
						label="Dashboard layout"
						variant="cards"
						options={asOptions('dashboard')}
						value={layoutFor(s, 'dashboard').id}
						onchange={(v) => setLayout('dashboard', v)}
					>
						{#snippet card(o)}
							{@const l = dashLayouts.find((x) => x.id === o.value)}
							{#if l}<LayoutMiniature layout={l} theme={$currentTheme} />{/if}
							<span class="cname">{o.label}</span>
							{#if l?.description}<span class="cdesc muted">{l.description}</span>{/if}
						{/snippet}
					</Choice>
				</div>
				{#each [['sites', 'Sites'], ['site', 'Site details'], ['databases', 'Databases']] as const as [slot, label] (slot)}
					<div class="srow">
						<span class="slabel">{label}</span>
						<Choice
							class="navs"
							label="{label} layout"
							variant="cards"
							options={asOptions(slot)}
							value={layoutFor(s, slot).id}
							onchange={(v) => setLayout(slot, v)}
						>
							{#snippet card(o)}
								<PageMiniature kind={miniKind(slot, o.value)} theme={$currentTheme} />
								<span class="cname">{o.label}</span>
								{#if layoutDesc(slot, o.value)}<span class="cdesc muted">{layoutDesc(slot, o.value)}</span>{/if}
							{/snippet}
						</Choice>
					</div>
				{/each}
			</section>

			<section id="surfaces" aria-labelledby="h-surfaces">
				<h2 id="h-surfaces">Surfaces</h2>
				<p class="muted">How cards, tiles, tables and text look everywhere.</p>
				<div class="rows">
					<div class="srow"><span class="slabel">Cards</span><Choice label="Cards" options={options(CARDS, CARD_LABELS)} value={s.card} onchange={set('card')} /></div>
					<div class="srow"><span class="slabel">Stat tiles</span><Choice label="Stat tiles" options={options(TILES, TILE_LABELS)} value={s.tile} onchange={set('tile')} /></div>
					<div class="srow"><span class="slabel">Tables</span><Choice label="Tables" options={options(TABLES, TABLE_LABELS)} value={s.table} onchange={set('table')} /></div>
					<div class="srow"><span class="slabel">Corners</span><Choice label="Corners" options={options(RADII, RADIUS_LABELS)} value={s.radius} onchange={set('radius')} /></div>
					<div class="srow"><span class="slabel">Density</span><Choice label="Density" options={options(DENSITIES, DENSITY_LABELS)} value={s.density} onchange={set('density')} /></div>
					<div class="srow"><span class="slabel">Text size</span><Choice label="Text size" options={options(FONTS, FONT_LABELS)} value={s.font} onchange={set('font')} /></div>
				</div>
			</section>

			<section id="motion" aria-labelledby="h-motion">
				<h2 id="h-motion">Motion</h2>
				<p class="muted">How much locaDev moves. This is your own comfort, so looks never change it.</p>
				<Choice label="Motion" options={options(MOTIONS, MOTION_LABELS)} value={$motionLevel} onchange={set('motion')} disabled={$reducedMotion} />
				<p class="muted small">
					{#if $reducedMotion}
						Windows asks for less motion, so motion is off. Turn off “Animation effects” in Windows' accessibility settings to choose here.
					{:else}
						{MOTION_TEXT[$motionLevel]}
					{/if}
				</p>
				{#key `${$motionLevel}-${replay}`}
					<div class="mo-demo card">
						<div class="mo-cpu">
							<span class="muted">CPU</span>
							<b use:countUp={{ value: 64, format: (n) => `${Math.round(n)}%` }}>64%</b>
						</div>
						<ProgressBar value={0.64} label="Demo meter" />
						<div class="mo-row" aria-hidden="true">
							<Badge tone="ok" dot live>shop.bas on</Badge>
							<Badge tone="warn" dot blink>Queue restarting</Badge>
							<span class="mo-hover">Hover me</span>
						</div>
						<Button size="sm" variant="ghost" onclick={() => replay++}>Play again</Button>
					</div>
				{/key}
			</section>
		</div>
	</div>
</div>

<style>
	.small {
		font-size: var(--text-sm);
	}
	.ap {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--space-6);
		align-items: start;
	}
	.toc {
		display: none;
	}
	.secs {
		display: grid;
		gap: var(--space-8);
		min-width: 0;
	}
	section {
		display: grid;
		gap: var(--space-3);
		align-content: start;
		min-width: 0;
		scroll-margin-top: var(--space-6);
	}
	section + section {
		padding-top: var(--space-8);
		border-top: 1px solid var(--border);
	}
	h2 {
		font-size: var(--text-md);
	}
	.chg {
		font-weight: var(--weight-regular);
		font-size: var(--text-sm);
	}
	section > p {
		margin: 0;
		font-size: var(--text-sm);
	}
	.ltext {
		display: grid;
		gap: 2px;
		padding: 2px 2px 0;
	}
	.ltheme {
		font-size: var(--text-xs);
		margin-top: 2px;
	}
	/* Five across on a usual window. */
	.secs :global(.looks) {
		grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
	}
	.chips {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		height: 30px;
		border-radius: var(--radius-md);
		overflow: hidden;
		border: 1px solid var(--border);
	}
	.chips i {
		display: block;
		height: 30px;
	}
	.cname {
		font-weight: var(--weight-medium);
		font-size: var(--text-sm);
	}
	.cdesc {
		font-size: var(--text-xs);
	}
	.auto {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--space-3);
		font-size: var(--text-sm);
		cursor: pointer;
		width: fit-content;
	}
	.auto-pick {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-4);
	}
	.auto-pick label {
		display: grid;
		gap: 4px;
		font-size: var(--text-sm);
		min-width: min(200px, 100%);
	}
	.rows {
		display: grid;
		gap: var(--space-4);
	}
	.srow {
		display: grid;
		gap: var(--space-2);
		align-items: center;
	}
	.slabel {
		font-size: var(--text-sm);
		color: var(--text-muted);
	}
	/* Card rows: the label sits at the top, beside the first row of cards. */
	#layouts .srow {
		align-items: start;
	}
	#layouts .slabel {
		padding-top: 8px;
	}
	.secs :global(:is(.themes, .navs)) {
		grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
	}
	.mo-demo {
		display: grid;
		gap: var(--space-3);
		padding: var(--card-pad);
		max-width: 440px;
		margin-top: var(--space-2);
	}
	.mo-cpu {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}
	.mo-cpu b {
		font-size: var(--text-xl);
		font-variant-numeric: tabular-nums;
	}
	.mo-row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-3);
	}
	.mo-hover {
		padding: 4px 10px;
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		font-size: var(--text-sm);
		transition: transform var(--dur-fast) var(--ease-out);
	}
	:global(:root:is([data-motion='subtle'], [data-motion='full'])) .mo-hover:hover {
		transform: translateY(-2px);
	}
	.mo-demo :global(.btn) {
		justify-self: start;
	}
	@media (min-width: 640px) {
		.srow {
			grid-template-columns: 120px minmax(0, 1fr);
		}
	}
	@container app (min-width: 960px) {
		.ap {
			grid-template-columns: 160px minmax(0, 1fr);
			gap: var(--space-10);
		}
		.toc {
			position: sticky;
			top: var(--space-6);
			display: grid;
			gap: 2px;
		}
		.toc a {
			padding: 6px 10px;
			border-radius: var(--radius-md);
			font-size: var(--text-sm);
			color: var(--text-muted);
			text-decoration: none;
		}
		.toc a:hover {
			background: var(--bg-subtle);
			color: var(--text);
		}
	}
</style>
