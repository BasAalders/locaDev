<script lang="ts">
	import { listen } from '@tauri-apps/api/event';
	import Hammer from '@lucide/svelte/icons/hammer';
	import ListStart from '@lucide/svelte/icons/list-start';
	import ShieldAlert from '@lucide/svelte/icons/shield-alert';
	import Undo2 from '@lucide/svelte/icons/undo-2';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { buildShims, pathFixSystem, pathRestore, pathStatus, pathSwitchOn, type PathStatus } from '$lib/api';
	import { toolLabel } from '$lib/php';
	import { errorMessage } from '$lib/sites/sites';

	let st = $state<PathStatus | null>(null);
	let loadError = $state<string | null>(null);
	let working = $state<'build' | 'on' | 'system' | 'restore' | null>(null);
	let actionError = $state<string | null>(null);
	let changed = $state(false);
	let confirmRestore = $state(false);
	let log = $state<string[]>([]);

	export async function load() {
		loadError = null;
		try {
			st = await pathStatus();
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	$effect(() => {
		void load();
		const stop = listen<string>('php-log', (e) => (log = [...log.slice(-400), e.payload]));
		return () => void stop.then((u) => u());
	});

	async function run(what: NonNullable<typeof working>, f: () => Promise<void>, changes: boolean) {
		working = what;
		actionError = null;
		if (what === 'build') log = [];
		try {
			await f();
			if (changes) changed = true;
		} catch (e) {
			actionError = errorMessage(e);
		}
		working = null;
		await load();
	}
</script>

<div class="card">
	<div class="card-head"><h3>Tools on PATH</h3></div>
	<div class="card-body stack-14">
		{#if loadError}
			<Alert tone="danger" title="PATH didn't load">{loadError}</Alert>
		{:else if !st}
			<Skeleton height="20px" /><Skeleton height="36px" />
		{:else}
			{#if st.error}<Alert tone="warning" title="Can't read PATH">{st.error}</Alert>{/if}

			<div>
				<p class="muted small lead">Already on this PC</p>
				{#if st.found.length === 0}
					<p class="small">No other PHP, Composer or Node on your PATH.</p>
				{:else}
					<ul class="found">
						{#each st.found as f (f.found.dir)}<li class="small" title={f.found.entry}>{toolLabel(f)}</li>{/each}
					</ul>
				{/if}
			</div>

			{#if !st.shims_ready}
				<div class="stack-8">
					<p class="small">
						Before locaDev's PHP, Composer and Node can go first on your PATH, it builds two small helpers: they make <code>php</code> pick the PHP of the site your terminal is in.
					</p>
					{#if st.can_build_shims}
						<div><Button size="sm" variant="primary" icon={Hammer} loading={working === 'build'} disabled={working !== null} onclick={() => run('build', buildShims, false)}>Build PATH tools</Button></div>
						{#if working === 'build'}<p class="hint small">Building; this takes a minute or two.</p>{/if}
					{:else}
						<p class="small muted">locaDev's source folder is missing on this PC: run <code>install.ps1</code> once, then come back.</p>
					{/if}
				</div>
			{:else if !st.on}
				<div class="stack-8">
					<p class="small">
						Puts <code>php</code>, <code>composer</code>, <code>node</code> and <code>npm</code> from locaDev first, for every terminal and PhpStorm. Your other folders stay on PATH; Restore puts PATH back exactly.
					</p>
					<div><Button size="sm" variant="primary" icon={ListStart} loading={working === 'on'} disabled={working !== null} onclick={() => run('on', pathSwitchOn, true)}>Put locaDev's tools first</Button></div>
				</div>
			{:else}
				<div class="on-row">
					<p class="small"><b>locaDev's PHP, Composer and Node come first on your PATH.</b></p>
					<Button size="sm" variant="secondary" icon={Undo2} loading={working === 'restore'} disabled={working !== null} onclick={() => (confirmRestore = true)}>Restore</Button>
				</div>
				{#if st.system_conflicts.length && !st.system_changed}
					<Alert tone="warning" icon={ShieldAlert} title="The system PATH still wins">
						<p>These folders are on the PATH for everyone on this PC, which Windows reads before yours:</p>
						<ul class="found">
							{#each st.system_conflicts as c (c.dir)}
								<li><code>{c.dir}</code>{c.others ? ` also holds ${c.others} other program${c.others === 1 ? '' : 's'}` : ''}</li>
							{/each}
						</ul>
						<p>Fixing it takes these folders off the system PATH; Restore puts them back. Windows will ask for permission.</p>
						{#snippet action()}
							<Button size="sm" variant="secondary" loading={working === 'system'} disabled={working !== null} onclick={() => run('system', pathFixSystem, true)}>Also fix the system PATH</Button>
						{/snippet}
					</Alert>
				{:else if st.system_changed}
					<p class="small muted">The system PATH was changed too; Restore puts it back.</p>
				{/if}
			{/if}

			{#if changed && !actionError}
				<p class="small hint">Restart open terminals and PhpStorm to see the change.</p>
			{/if}
			{#if actionError}<Alert tone="danger" title="That didn't work">{actionError}</Alert>{/if}
			{#if log.length}<pre class="log" aria-live="polite">{log.join('\n')}</pre>{/if}
		{/if}
	</div>
</div>

<Modal open={confirmRestore} title="Restore PATH?" onclose={() => (confirmRestore = false)}>
	<p>Your PATH goes back to how it was before locaDev changed it{st?.system_changed ? ', and so does the system PATH (Windows will ask for permission)' : ''}.</p>
	{#if st?.lost_on_restore.length}
		<p>These folders were added since, and will be gone after Restore:</p>
		<ul class="found">
			{#each st.lost_on_restore as l (l)}<li><code>{l}</code></li>{/each}
		</ul>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (confirmRestore = false)}>Cancel</Button>
		<Button
			variant="primary"
			onclick={() => {
				confirmRestore = false;
				void run('restore', pathRestore, true);
			}}>Restore</Button
		>
	{/snippet}
</Modal>

<style>
	.lead {
		margin: 0 0 4px;
	}
	.found {
		margin: 4px 0;
		padding-left: 18px;
	}
	.on-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	.on-row p {
		margin: 0;
	}
	.stack-8 > * + * {
		margin-top: 8px;
	}
	.stack-8 p {
		margin: 0;
	}
	.log {
		margin: 0;
		max-height: 240px;
		overflow: auto;
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		white-space: pre-wrap;
		color: var(--text-muted);
		background: var(--bg-input);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		padding: 10px;
	}
</style>
