<script lang="ts">
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { listen } from '@tauri-apps/api/event';
	import Download from '@lucide/svelte/icons/download';
	import Alert from 'family-ui/ui/Alert.svelte';
	import CopyField from 'family-ui/ui/CopyField.svelte';
	import { checkUpdate, getSettings, installUpdate, type SettingsView } from '$lib/api';
	import { errorMessage } from '$lib/sites/sites';
	import { ago, update } from '$lib/update';

	let checking = $state(false);
	let installing = $state(false);
	let updateError = $state<string | null>(null);
	let step = $state<string | null>(null);
	let log = $state<string[]>([]);

	async function checkNow() {
		checking = true;
		try {
			update.set(await checkUpdate());
		} catch (e) {
			updateError = errorMessage(e);
		}
		checking = false;
	}

	async function install() {
		installing = true;
		updateError = null;
		log = [];
		try {
			// On success the app restarts on the new version.
			await installUpdate();
		} catch (e) {
			updateError = errorMessage(e);
		}
		installing = false;
	}

	$effect(() => {
		const stops = [
			listen<string>('update-log', (e) => (log = [...log.slice(-400), e.payload])),
			listen<string>('update-state', (e) => (step = e.payload))
		];
		return () => stops.forEach((s) => void s.then((u) => u()));
	});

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
					<dd>{info.default_php} <a class="small" href="/php">Change on the PHP page</a></dd>
					<dt>Data folder</dt>
					<dd><code>{info.data_dir}</code></dd>
				</dl>
			</div>
		{/if}
	</div>

	<div class="card">
		<div class="card-head"><h3>Updates</h3></div>
		<div class="card-body stack-14">
			{#if !$update}
				<p class="muted">Checking for a new version…</p>
			{:else}
				<dl class="fi-kv">
					<dt>This version</dt>
					<dd>{$update.current} <span class="faint">({$update.commit})</span></dd>
					<dt>Last check</dt>
					<dd>{ago($update.last_check)}</dd>
				</dl>
				{#if $update.error}
					<p class="err">{$update.error}</p>
				{/if}
				{#if $update.missing.length}
					<Alert tone="warning" title="Build tools missing">
						<p>locaDev builds its updates on this PC. Install these in PowerShell, then restart locaDev:</p>
						{#each $update.missing as m (m.name)}
							<CopyField label={m.name} text={m.winget} />
						{/each}
					</Alert>
				{/if}
				{#if $update.available}
					<div>
						<p><b>New version available: {$update.available.version}</b></p>
						<pre class="notes">{$update.available.notes}</pre>
					</div>
				{:else if !$update.error}
					<p class="muted">You have the newest version.</p>
				{/if}
				<div class="row">
					<Button size="sm" icon={RefreshCw} loading={checking} onclick={checkNow}>Check now</Button>
					{#if $update.available}
						<Button size="sm" variant="primary" icon={Download} loading={installing} disabled={$update.missing.length > 0} onclick={install}>Update</Button>
					{/if}
				</div>
				{#if updateError}
					<Alert tone="danger" title="The update did not finish">{updateError}</Alert>
				{/if}
				{#if installing || log.length}
					<p class="hint">
						{step === 'swapping' ? 'Putting the new version in place…' : step === 'restarting' ? 'Restarting…' : 'Building. Your sites keep running; this takes a few minutes.'}
					</p>
					<pre class="log" aria-live="polite">{log.join('\n')}</pre>
				{/if}
			{/if}
		</div>
	</div>
</div>

<style>
	.notes,
	.log {
		margin: 6px 0 0;
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		white-space: pre-wrap;
		color: var(--text-muted);
	}
	.log {
		max-height: 280px;
		overflow: auto;
		background: var(--bg-input);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		padding: 10px;
	}
</style>
