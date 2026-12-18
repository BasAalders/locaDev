<script lang="ts">
	// The window: the sidebar (main pages, Tools, Settings at the foot) and the page.
	import '../app.css';
	import { onMount, type Snippet } from 'svelte';
	import { page } from '$app/state';
	import { appearance, startAppearance } from '$lib/appearance/settings';
	import { NAV_FOOT, NAV_GROUPS, isCurrent, pageTitle, type NavItem } from '$lib/nav';
	import { update, watchUpdate } from '$lib/update';
	import Toast from 'family-ui/ui/Toast.svelte';

	let { children }: { children: Snippet } = $props();
	const title = $derived(pageTitle(page.url.pathname));
	// Navigation "Top" puts the same items in one row above the page.
	const top = $derived($appearance.nav === 'top');

	onMount(() => {
		const stopAppearance = startAppearance();
		const stopUpdate = watchUpdate();
		return () => {
			stopAppearance();
			stopUpdate();
		};
	});
</script>

{#snippet navItem(item: NavItem)}
	{@const Icon = item.icon}
	<a
		class="nav-item"
		href={item.href}
		title={$appearance.nav === 'rail' || $appearance.nav === 'top' ? item.label : undefined}
		aria-current={isCurrent(item.href, page.url.pathname) ? 'page' : undefined}
	>
		<Icon /><span class="hide-c">{item.label}</span>
		{#if item.href === '/settings' && $update?.available}
			<span class="nav-dot" role="img" aria-label="A new version is available"></span>
		{/if}
	</a>
{/snippet}

<svelte:head><title>{title} · locaDev</title></svelte:head>

{#snippet logo()}
	<svg class="logo" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
		<path d="M8 6 2 12l6 6M16 6l6 6-6 6" />
	</svg>
{/snippet}

<div class="app">
	{#if top}
		<header class="topnav">
			<a class="tn-brand" href="/" title="locaDev">{@render logo()}<span class="sr-only">locaDev</span></a>
			<nav class="tn-row tn-scroll" aria-label="Main">
				{#each NAV_GROUPS as group, i (group.label)}
					{#if i > 0}<span class="tn-sep" role="separator" aria-label={group.label ?? undefined}></span>{/if}
					{#each group.items as item (item.href)}
						{@render navItem(item)}
					{/each}
				{/each}
			</nav>
			<nav class="tn-foot" aria-label="App">
				{#each NAV_FOOT as item (item.href)}
					{@render navItem(item)}
				{/each}
			</nav>
		</header>
	{/if}
	<div class="app-body">
		{#if !top}
		<aside class="sidebar" aria-label="Sidebar">
			<div class="sb-head">
				{@render logo()}
				<div class="who hide-c"><b>locaDev</b><span>.bas sites on this PC</span></div>
			</div>
			<nav class="nav" aria-label="Main">
				{#each NAV_GROUPS as group (group.label)}
					{#if group.label}<div class="nav-group">{group.label}</div>{/if}
					{#each group.items as item (item.href)}
						{@render navItem(item)}
					{/each}
				{/each}
			</nav>
			<nav class="sb-foot nav-foot" aria-label="App">
				{#each NAV_FOOT as item (item.href)}
					{@render navItem(item)}
				{/each}
			</nav>
		</aside>
		{/if}
		<div class="app-main">
			<div class="app-scroll">
				<main>{@render children()}</main>
			</div>
		</div>
	</div>
</div>
<Toast />

<style>
	/* The foot holds one link: let it fill the width like the items above. */
	.nav-foot {
		display: grid;
		gap: 2px;
	}
	/* Top: the row scrolls sideways when the window is too narrow for it. */
	.tn-scroll {
		overflow-x: auto;
		scrollbar-width: none;
		align-items: center;
	}
	.tn-sep {
		flex: none;
		width: 1px;
		height: 20px;
		margin: 0 6px;
		background: var(--border);
	}
	.tn-foot {
		flex: none;
		display: flex;
		gap: 4px;
	}
	/* Narrow windows: icons only (each has its name as a tooltip), so no item is
	   pushed out of sight. The window is never narrower than 720 px; keep the
	   row visible there too. */
	@container app (max-width: 900px) {
		.topnav :global(.hide-c) {
			display: none;
		}
	}
	@container app (max-width: 720px) {
		.topnav {
			display: flex;
		}
	}
</style>
