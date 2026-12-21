<script lang="ts">
	// Quick theme switch in the top bar: Match my computer, the six themes,
	// and a way to the Appearance page. Arrow keys move, Escape closes.
	import { tick } from 'svelte';
	import Check from '@lucide/svelte/icons/check';
	import Monitor from '@lucide/svelte/icons/monitor';
	import Moon from '@lucide/svelte/icons/moon';
	import Palette from '@lucide/svelte/icons/palette';
	import Sun from '@lucide/svelte/icons/sun';
	import { menuKeys } from 'family-ui/ui/menuKeys';
	import { THEMES } from '$lib/appearance/registry';
	import { appearance, currentTheme, update } from '$lib/appearance/settings';

	let open = $state(false);
	let wrap: HTMLDivElement | undefined = $state();
	let button: HTMLButtonElement | undefined = $state();
	let list: HTMLDivElement | undefined = $state();

	async function toggle() {
		open = !open;
		if (open) {
			await tick();
			list?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
		}
	}
	function pick(f: () => void) {
		f();
		open = false;
		button?.focus();
	}
	function onDocClick(e: MouseEvent) {
		if (open && wrap && !wrap.contains(e.target as Node)) open = false;
	}
	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && open) {
			open = false;
			button?.focus();
		}
	}
</script>

<svelte:document onclick={onDocClick} onkeydown={onKey} />

<div class="pop-wrap" bind:this={wrap}>
	<button
		bind:this={button}
		type="button"
		class="btn btn-ghost btn-icon"
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label="Theme: {$currentTheme.name}"
		title="Theme: {$currentTheme.name}"
		onclick={toggle}
	>
		{#if $currentTheme.scheme === 'light'}<Sun />{:else}<Moon />{/if}
	</button>
	{#if open}
		<div class="menu" role="menu" aria-label="Theme" bind:this={list} use:menuKeys>
			<div class="menu-label">Theme</div>
			<button
				type="button"
				class="nav-item"
				role="menuitemradio"
				aria-checked={$appearance.auto.on}
				onclick={() => pick(() => update({ auto: { ...$appearance.auto, on: true } }))}
			>
				<Monitor />Match my computer{#if $appearance.auto.on}<Check class="ico-sm menu-check" />{/if}
			</button>
			{#each THEMES as t (t.id)}
				{@const on = !$appearance.auto.on && $appearance.theme === t.id}
				<button
					type="button"
					class="nav-item"
					role="menuitemradio"
					aria-checked={on}
					onclick={() => pick(() => update({ theme: t.id, auto: { ...$appearance.auto, on: false } }))}
				>
					<span class="theme-swatch" style:--sw-a={t.colors.bgElevated} style:--sw-b={t.colors.accent}></span>{t.name}
					{#if on}<Check class="ico-sm menu-check" />{/if}
				</button>
			{/each}
			<hr class="divider" />
			<a class="nav-item" role="menuitem" href="/appearance" onclick={() => (open = false)}><Palette />Appearance…</a>
		</div>
	{/if}
</div>
