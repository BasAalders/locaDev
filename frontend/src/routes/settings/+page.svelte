<script lang="ts">
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { getSettings, type SettingsView } from '$lib/api';
	import { errorMessage } from '$lib/sites/sites';

	let info = $state<SettingsView | null>(null);
	let error = $state<string | null>(null);

	async function load() {
		error = null;
		try {
			info = await getSettings();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	onMount(load);
</script>

<div class="page">
	<div class="page-head">
		<div><h1>Settings</h1></div>
	</div>
	<div class="card">
		{#if error}
			<EmptyState icon={CircleX} tone="danger" title="Settings didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		{:else if !info}
			<div class="card-body stack-14"><Skeleton height="20px" /><Skeleton height="20px" /></div>
		{:else}
			<div class="card-body">
				<dl class="fi-kv">
					<dt>Version</dt>
					<dd>{info.version} <span class="faint">({info.commit})</span></dd>
					<dt>Default PHP</dt>
					<dd>{info.default_php} <span class="faint">(more versions come later)</span></dd>
					<dt>Data folder</dt>
					<dd><code>{info.data_dir}</code></dd>
				</dl>
			</div>
		{/if}
	</div>
</div>
