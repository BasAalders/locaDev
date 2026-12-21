<script lang="ts">
	// Small drawings for the option-only page layouts on the Appearance page:
	// Sites (list, cards, split), Site details (menu side/top, header simple/hero)
	// and Databases (list, cards). Decorative (aria-hidden), in a theme's colours.
	import type { ThemeManifest } from 'family-ui/appearance/schema';

	type Kind = 'list' | 'cards' | 'split' | 'side' | 'top' | 'hero-side' | 'hero-top';
	let { kind, theme }: { kind: Kind; theme: ThemeManifest } = $props();
	const c = $derived(theme.colors);
	const hero = $derived(kind.startsWith('hero'));
	const top = $derived(kind === 'top' || kind === 'hero-top');
</script>

<div
	class="pmini {kind}"
	aria-hidden="true"
	style:--m-bg={c.bg}
	style:--m-card={c.bgElevated}
	style:--m-line={c.border}
	style:--m-accent={c.accent}
>
	{#if kind === 'list'}
		{#each { length: 4 } as _, i (i)}<i class="pm-row" class:first={i === 0}></i>{/each}
	{:else if kind === 'cards'}
		{#each { length: 6 } as _, i (i)}<i class:first={i === 0}></i>{/each}
	{:else if kind === 'split'}
		<span class="col">{#each { length: 5 } as _, i (i)}<i class="pm-row thin" class:first={i === 0}></i>{/each}</span>
		<i class="pane"></i>
	{:else}
		<i class={['pm-head', hero && 'big']}></i>
		<span class={['pm-body', top ? 'stack' : 'beside']}>
			<span class="pm-menu">{#each { length: 3 } as _, i (i)}<b class:on={i === 0}></b>{/each}</span>
			<span class="pm-content"><i></i><i></i></span>
		</span>
	{/if}
</div>

<style>
	.pmini {
		display: grid;
		gap: 3px;
		aspect-ratio: 16 / 10;
		width: 100%;
		padding: 6px;
		background: var(--m-bg);
		border: 1px solid var(--m-line);
		border-radius: var(--radius-md);
		align-content: start;
		overflow: hidden;
	}
	i {
		display: block;
		background: var(--m-card);
		border: 1px solid var(--m-line);
		border-radius: 2px;
		min-width: 0;
		min-height: 0;
	}
	i.first {
		border-top: 2px solid var(--m-accent);
	}
	.pm-row {
		height: 12px;
	}
	.thin {
		height: 7px;
	}
	.cards {
		grid-template-columns: repeat(3, 1fr);
		grid-template-rows: repeat(2, 1fr);
		align-content: stretch;
	}
	.split {
		grid-template-columns: 2fr 3fr;
		align-content: stretch;
	}
	.col {
		display: grid;
		gap: 3px;
		align-content: start;
	}
	.pane {
		height: 100%;
	}
	.side,
	.top,
	.hero-side,
	.hero-top {
		grid-template-rows: auto 1fr;
		align-content: stretch;
	}
	.pm-head {
		height: 8px;
		border-color: transparent;
		background: none;
		border-bottom: 2px solid var(--m-line);
		border-radius: 0;
	}
	.pm-head.big {
		height: 18px;
		background: color-mix(in srgb, var(--m-accent) 28%, var(--m-card));
		border: 1px solid var(--m-line);
		border-radius: 2px;
	}
	.pm-body {
		display: grid;
		gap: 3px;
		min-height: 0;
	}
	.beside {
		grid-template-columns: 1fr 3fr;
	}
	.stack {
		grid-template-rows: auto 1fr;
	}
	.pm-menu {
		display: grid;
		gap: 2px;
		align-content: start;
	}
	.stack .pm-menu {
		display: flex;
	}
	.pm-menu b {
		display: block;
		height: 4px;
		width: 100%;
		max-width: 22px;
		border-radius: 1px;
		background: var(--m-line);
	}
	.pm-menu b.on {
		background: var(--m-accent);
	}
	.pm-content {
		display: grid;
		gap: 3px;
		grid-template-rows: 1fr 1fr;
	}
</style>
