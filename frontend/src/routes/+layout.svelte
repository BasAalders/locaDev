<script lang="ts">
	// The window: left sidebar (Sites, Settings) and the page.
	import '../app.css';
	import { onMount, type Snippet } from 'svelte';
	import { page } from '$app/state';
	import { startAppearance } from '$lib/appearance/settings';
	import { NAV, isCurrent, pageTitle } from '$lib/nav';
	import { update, watchUpdate } from '$lib/update';
	import Toast from 'family-ui/ui/Toast.svelte';

	let { children }: { children: Snippet } = $props();
	const title = $derived(pageTitle(page.url.pathname));

	onMount(() => {
		const stopAppearance = startAppearance();
		const stopUpdate = watchUpdate();
		return () => {
			stopAppearance();
			stopUpdate();
		};
	});
</script>

<svelte:head><title>{title} · locaDev</title></svelte:head>

<div class="app">
	<div class="app-body">
		<aside class="sidebar" aria-label="Sidebar">
			<div class="sb-head">
				<svg class="logo" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
					<path d="M8 6 2 12l6 6M16 6l6 6-6 6" />
				</svg>
				<div class="who"><b>locaDev</b><span>.bas sites on this PC</span></div>
			</div>
			<nav class="nav" aria-label="Main">
				{#each NAV as item (item.href)}
					{@const Icon = item.icon}
					<a
						class="nav-item"
						href={item.href}
						aria-current={isCurrent(item.href, page.url.pathname) ? 'page' : undefined}
					>
						<Icon /><span>{item.label}</span>
						{#if item.href === '/settings' && $update?.available}
							<span class="nav-dot" role="img" aria-label="A new version is available"></span>
						{/if}
					</a>
				{/each}
			</nav>
		</aside>
		<div class="app-main">
			<div class="app-scroll">
				<main>{@render children()}</main>
			</div>
		</div>
	</div>
</div>
<Toast />
