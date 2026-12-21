<script lang="ts">
	// First run: download the tools, write their settings, trust the local CA, start nginx.
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { listen } from '@tauri-apps/api/event';
	import Download from '@lucide/svelte/icons/download';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import ProgressBar from 'family-ui/ui/ProgressBar.svelte';
	import { runSetup, setupStatus, type SetupProgress, type SetupStatus } from '$lib/api';
	import { errorMessage } from '$lib/sites/sites';

	let status = $state<SetupStatus | null>(null);
	let progress = $state<SetupProgress | null>(null);
	let running = $state(false);
	let error = $state<string | null>(null);

	const mb = (b: number) => (b / 1048576).toFixed(1);

	async function check() {
		error = null;
		try {
			status = await setupStatus();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function start() {
		running = true;
		error = null;
		try {
			await runSetup();
			await goto('/', { replaceState: true });
		} catch (e) {
			error = errorMessage(e);
			await check();
		}
		running = false;
	}

	onMount(() => {
		void check();
		const stop = listen<SetupProgress>('setup-progress', (e) => (progress = e.payload));
		return () => void stop.then((u) => u());
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			{#if status && !status.first_run}
				<h1>locaDev needs a few more tools</h1>
				<p>This version uses tools your PC doesn't have yet. locaDev downloads the missing ones of Composer, Node, MariaDB, Meilisearch, Mailpit, cloudflared (Share to phone), WP-CLI (WordPress, 7 MB) and Redis into its data folder. Your sites and settings stay as they are.</p>
			{:else}
				<h1>Set up locaDev</h1>
				<p>locaDev downloads its own nginx, PHP, mkcert, Composer, Node, MariaDB, Meilisearch, Mailpit, cloudflared, WP-CLI and Redis into its data folder, about 620 MB. Windows asks once to trust locaDev's local certificate authority, so your .bas sites get a padlock.</p>
			{/if}
		</div>
	</div>

	{#if status?.busy_ports.length}
		<Alert tone="warning" title="Ports in use">
			{#each status.busy_ports as p (p.port)}
				<div>Port {p.port} is used by {p.owner ?? 'another program'}.</div>
			{/each}
			Stop that program (IIS, Skype, another dev tool), then try again.
			{#snippet action()}
				<Button size="sm" icon={RefreshCw} onclick={check}>Try again</Button>
			{/snippet}
		</Alert>
	{/if}

	{#if error}
		<Alert tone="danger" title="Setup stopped">{error}</Alert>
	{/if}

	<div class="card">
		<div class="card-body stack-14">
			{#if !status && !error}
				<p class="muted">Checking…</p>
			{:else if running && progress}
				<p>
					Step {Math.min(progress.done + 1, progress.total)} of {progress.total}: <b>{progress.step}</b>
					{#if progress.size}<span class="faint">({mb(progress.bytes)} of {mb(progress.size)} MB)</span>{/if}
				</p>
				<ProgressBar kind="progress" value={progress.total ? progress.done / progress.total : 0} label="Setup" />
				{#if progress.size}
					<ProgressBar kind="progress" value={progress.bytes / progress.size} label="Download" />
				{/if}
			{:else}
				<div class="row">
					<Button variant="primary" icon={Download} loading={running} onclick={start}>{error ? 'Try again' : 'Set up'}</Button>
				</div>
			{/if}
		</div>
	</div>
</div>
