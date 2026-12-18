<script lang="ts">
	import ArrowUpCircle from '@lucide/svelte/icons/circle-arrow-up';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import type { PhpVersion } from '$lib/api';
	import { removeBlock, updateBlock } from '$lib/php';

	interface Props {
		v: PhpVersion;
		/** Another PHP job runs: every button waits. */
		busy: boolean;
		/** What this row is doing now, if anything. */
		working: 'update' | 'remove' | 'default' | null;
		ondefault: () => void;
		onupdate: () => void;
		onremove: () => void;
	}
	let { v, busy, working, ondefault, onupdate, onremove }: Props = $props();

	const removeWhy = $derived(removeBlock(v));
	const updateWhy = $derived(updateBlock(v));
</script>

<li class="ver">
	<div class="ver-main">
		<span class="ver-num">PHP {v.version ?? v.minor}</span>
		{#if v.default}<Badge tone="accent">Default</Badge>{/if}
		{#if v.on_sites.length}<Badge tone="ok" dot>Running</Badge>{/if}
	</div>
	<div class="ver-use muted small">
		{v.sites.length ? `Used by ${v.sites.join(', ')}` : 'No site uses it'}
	</div>
	<div class="ver-acts">
		{#if !v.default}
			<Button size="sm" variant="ghost" loading={working === 'default'} disabled={busy} onclick={ondefault}>Make default</Button>
		{/if}
		{#if v.update}
			<span title={updateWhy ?? ''}>
				<Button size="sm" variant="secondary" icon={ArrowUpCircle} loading={working === 'update'} disabled={busy || !!updateWhy} onclick={onupdate}>
					Update to {v.update}
				</Button>
			</span>
		{/if}
		<span title={removeWhy ?? `Remove PHP ${v.minor}`}>
			<Button size="sm" variant="ghost" icon={Trash2} loading={working === 'remove'} disabled={busy || !!removeWhy} onclick={onremove}>Remove</Button>
		</span>
	</div>
</li>

<style>
	.ver {
		display: grid;
		grid-template-columns: minmax(250px, auto) 1fr auto;
		align-items: center;
		gap: 16px;
		padding: 12px 24px;
		border-top: 1px solid var(--border);
	}
	.ver:first-child {
		border-top: none;
	}
	.ver-main {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.ver-num {
		white-space: nowrap;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
	}
	.ver-acts {
		display: flex;
		gap: 6px;
		justify-content: flex-end;
	}
	@media (max-width: 760px) {
		.ver {
			grid-template-columns: 1fr;
		}
		.ver-acts {
			justify-content: flex-start;
		}
	}
</style>
