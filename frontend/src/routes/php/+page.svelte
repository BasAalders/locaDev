<script lang="ts">
	import { onMount } from 'svelte';
	import { listen } from '@tauri-apps/api/event';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import CodeXml from '@lucide/svelte/icons/code-xml';
	import Download from '@lucide/svelte/icons/download';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import ProgressBar from 'family-ui/ui/ProgressBar.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import {
		phpInstall,
		phpOverview,
		phpRemove,
		phpSetDefault,
		phpUpdate,
		type PhpOverview,
		type SetupProgress
	} from '$lib/api';
	import IniCard from '$lib/php/IniCard.svelte';
	import PathCard from '$lib/php/PathCard.svelte';
	import XdebugCard from '$lib/php/XdebugCard.svelte';
	import VersionRow from '$lib/php/VersionRow.svelte';
	import { errorMessage } from '$lib/sites/sites';

	let data = $state<PhpOverview | null>(null);
	let error = $state<string | null>(null);
	let pick = $state('');
	/** The row or install that is running: `install`, or `<minor>:<what>`. */
	let job = $state<string | null>(null);
	let progress = $state<SetupProgress | null>(null);
	let removing = $state<string | null>(null);

	async function load() {
		try {
			data = await phpOverview();
			error = null;
			if (!data.available.includes(pick)) pick = data.available[0] ?? '';
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function run(key: string, f: () => Promise<void>, done: string, failed: string) {
		job = key;
		progress = null;
		try {
			await f();
			toast('ok', done);
		} catch (e) {
			toast('bad', failed, errorMessage(e));
		}
		job = null;
		progress = null;
		await load();
	}

	const pct = $derived(progress && progress.size ? Math.round((progress.bytes / progress.size) * 100) : 0);

	onMount(() => {
		void load();
		const stops = [
			listen<SetupProgress>('php-progress', (e) => (progress = e.payload)),
			listen('sites-changed', () => void load())
		];
		return () => stops.forEach((s) => void s.then((u) => u()));
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>PHP</h1>
			<p class="meta"><span>Versions, php.ini and the tools on your PATH</span></p>
		</div>
	</div>

	<div class="card">
		<div class="card-head"><h3>Versions</h3></div>
		{#if error}
			<EmptyState icon={CircleX} tone="danger" title="PHP versions didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		{:else if !data}
			<div class="card-body stack-14"><Skeleton height="40px" /><Skeleton height="40px" /></div>
		{:else}
			{#if data.installed.length === 0}
				<EmptyState icon={CodeXml} title="No PHP installed yet">
					Run Set up on the <a href="/">Sites</a> page first, or install a version below.
				</EmptyState>
			{:else}
				<ul class="vers">
					{#each data.installed as v (v.minor)}
						<VersionRow
							{v}
							busy={job !== null}
							working={job?.startsWith(v.minor + ':') ? (job.split(':')[1] as 'update' | 'remove' | 'default') : null}
							ondefault={() => run(`${v.minor}:default`, () => phpSetDefault(v.minor), `PHP ${v.minor} is now the default`, 'The default did not change')}
							onupdate={() => run(`${v.minor}:update`, () => phpUpdate(v.minor), `PHP ${v.minor} updated to ${v.update}`, `PHP ${v.minor} was not updated`)}
							onremove={() => (removing = v.minor)}
						/>
					{/each}
				</ul>
			{/if}
			<div class="card-body install">
				{#if data.available.length}
					<select class="input pick" aria-label="PHP version to install" bind:value={pick} disabled={job !== null}>
						{#each data.available as m (m)}<option value={m}>PHP {m}</option>{/each}
					</select>
					<Button size="sm" variant="primary" icon={Download} loading={job === 'install'} disabled={job !== null || !pick} onclick={() => run('install', () => phpInstall(pick), `PHP ${pick} installed`, `PHP ${pick} was not installed`)}>
						Install
					</Button>
				{:else if !data.list_error}
					<p class="muted small">Every version PHP offers for Windows is installed.</p>
				{/if}
				{#if progress && progress.done < progress.total}
					<div class="bar"><ProgressBar kind="progress" value={pct} label="Downloading {progress.step}" /></div>
				{/if}
			</div>
			{#if data.list_error}
				<div class="card-body warn-line">
					<Alert tone="warning">Can't reach PHP's list of versions, so Install and Update wait: {data.list_error}</Alert>
				</div>
			{/if}
		{/if}
	</div>

	{#if data && data.installed.length}
		<IniCard versions={data.installed} />
		<XdebugCard versions={data.installed} busy={job !== null} onchange={() => void load()} />
	{/if}

	<PathCard />
</div>

<Modal open={removing !== null} title="Remove PHP {removing}?" onclose={() => (removing = null)}>
	<p>Its folder, php.ini included, is deleted. You can install it again later.</p>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (removing = null)}>Cancel</Button>
		<Button
			variant="danger"
			onclick={() => {
				const m = removing!;
				removing = null;
				void run(`${m}:remove`, () => phpRemove(m), `PHP ${m} removed`, `PHP ${m} was not removed`);
			}}>Remove</Button
		>
	{/snippet}
</Modal>

<style>
	.vers {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.install {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		border-top: 1px solid var(--border);
	}
	.pick {
		width: auto;
		min-width: 160px;
	}
	.bar {
		flex: 1 1 240px;
	}
	.warn-line {
		padding-top: 0;
	}
</style>
