<script lang="ts">
	import { onMount } from 'svelte';
	import { appInfo, type AppInfo } from '$lib/api';

	let info = $state<AppInfo | null>(null);
	let error = $state<string | null>(null);

	onMount(async () => {
		try {
			info = await appInfo();
		} catch (e) {
			error = String(e);
		}
	});
</script>

<div class="page">
	<div class="page-head">
		<div><h1>Settings</h1></div>
	</div>
	<div class="card">
		<div class="card-body">
			{#if error}
				<p class="err">Could not read the app's details: {error}</p>
			{:else if !info}
				<p class="muted">Loading…</p>
			{:else}
				<dl class="fi-kv">
					<dt>Version</dt>
					<dd>{info.version} <span class="faint">({info.commit})</span></dd>
					<dt>Data folder</dt>
					<dd><code>{info.data_dir}</code></dd>
				</dl>
			{/if}
		</div>
	</div>
</div>
