<script lang="ts">
	// Above every page: its name, the search button (Ctrl+K) and the theme switch.
	import Search from '@lucide/svelte/icons/search';
	import { paletteOpen } from '$lib/stores/ui';
	import ThemeMenu from './ThemeMenu.svelte';

	let { title }: { title: string } = $props();
</script>

<header class="topbar">
	<div class="title">{title}</div>
	<button type="button" class="search-btn" aria-label="Search or jump to (Ctrl K)" onclick={() => paletteOpen.set(true)}>
		<Search /><span class="txt">Search or jump to…</span><kbd>Ctrl K</kbd>
	</button>
	<ThemeMenu />
</header>
