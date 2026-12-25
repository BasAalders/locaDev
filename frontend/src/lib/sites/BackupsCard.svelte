<script lang="ts">
	// Site backups: files and database together, gone after a week unless
	// kept. Restore says first which newer files it removes.
	import { listen } from '@tauri-apps/api/event';
	import { onMount } from 'svelte';
	import Archive from '@lucide/svelte/icons/archive';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import History from '@lucide/svelte/icons/history';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import {
		backupDelete,
		backupKeep,
		backupList,
		backupPreview,
		backupRestore,
		backupTake,
		type Backup,
		type BackupView,
		type BackupPreview
	} from '$lib/api';
	import { backupLabel, expiryText, moreText, restoredText } from './backups';
	import { sizeText } from './snapshots';
	import { errorMessage } from './sites';

	interface Props {
		name: string;
		/** A restore turned the site off and on: read its details again. */
		onchange: () => void;
	}
	let { name, onchange }: Props = $props();

	let v = $state<BackupView | null>(null);
	let error = $state<string | null>(null);
	let label = $state('');
	let working = $state<'take' | 'look' | 'restore' | 'change' | null>(null);
	let restoring = $state<{ backup: Backup; preview: BackupPreview } | null>(null);
	let deleting = $state<Backup | null>(null);
	const busy = $derived(!!working || !!v?.busy);

	const halfway = $derived(v?.backups.find((b) => b.id === v?.halfway));

	// A snapshot, or a job from before this page opened: look until it ends.
	$effect(() => {
		if (!v?.busy || working) return;
		const t = setTimeout(() => void load(), 2000);
		return () => clearTimeout(t);
	});

	const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	const when = (b: Backup) => fmt.format(new Date(b.created * 1000));

	async function load() {
		try {
			v = await backupList(name);
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function take(e: SubmitEvent) {
		e.preventDefault();
		working = 'take';
		try {
			await backupTake(name, label);
			label = '';
			toast('ok', 'Backup made');
		} catch (err) {
			toast('bad', 'The backup was not made', errorMessage(err));
		}
		working = null;
		await load();
	}

	async function look(b: Backup) {
		working = 'look';
		try {
			restoring = { backup: b, preview: await backupPreview(name, b.id) };
		} catch (err) {
			toast('bad', "This backup can't be restored", errorMessage(err));
		}
		working = null;
	}

	async function restore() {
		const b = restoring?.backup;
		if (!b) return;
		restoring = null;
		working = 'restore';
		try {
			toast('ok', `${name}.bas is back to ${when(b)}`, restoredText(await backupRestore(name, b.id)));
		} catch (err) {
			toast('bad', 'The restore did not finish', errorMessage(err));
		}
		working = null;
		onchange();
		await load();
	}

	async function change(what: string, f: () => Promise<void>) {
		working = 'change';
		try {
			await f();
		} catch (err) {
			toast('bad', what, errorMessage(err));
		}
		working = null;
		await load();
	}

	function remove() {
		const b = deleting;
		deleting = null;
		if (b) void change('The backup was not deleted', () => backupDelete(name, b.id));
	}

	onMount(() => {
		void load();
		// A job started before this page was opened ends here too.
		const off = listen<string>('backups-changed', (e) => {
			if (e.payload === name) void load();
		});
		return () => void off.then((f) => f());
	});
</script>

{#if error && !v}
	<div class="card">
		<EmptyState icon={CircleX} tone="danger" title="The backups didn't load">
			{error}
			{#snippet actions()}
				<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
			{/snippet}
		</EmptyState>
	</div>
{:else if !v}
	<div class="card">
		<div class="card-body" aria-label="Loading the backups"><Skeleton height="60px" /></div>
	</div>
{:else}
	<div class="card">
		<div class="card-head">
			<h3>Backups</h3>
		</div>
		<div class="card-body stack-14">
			<p class="muted small">
				The site's files and database together, to go back to after something risky. A backup goes after 7 days unless you
				keep it. Not saved: Git's history, and <code>vendor</code> and <code>node_modules</code> that can be installed again.
			</p>
			<form class="take" onsubmit={take}>
				<input
					class="input"
					placeholder="Label (optional), like before update"
					aria-label="Backup label"
					maxlength="60"
					bind:value={label}
					disabled={busy}
				/>
				<Button type="submit" size="sm" variant="primary" icon={Archive} loading={working === 'take'} disabled={busy}>Back up now</Button>
			</form>
			{#if halfway && !busy}
				<p class="small halfway" role="alert">
					A restore of this site stopped halfway. Restore the backup of {when(halfway)} to get the site back as it was.
				</p>
			{/if}
			{#if working === 'restore'}
				<p class="small muted" role="status">Restoring… the site is off until it is done. This can take a while for a big site.</p>
			{:else if working === 'take'}
				<p class="small muted" role="status">Backing up… this can take a while for a big site.</p>
			{:else if v.busy}
				<p class="small muted" role="status">A backup or snapshot of this site is running.</p>
			{/if}
			{#if v.backups.length === 0}
				<p class="muted small empty">No backups yet.</p>
			{:else}
				<ul class="snaps" aria-label="Backups of {name}">
					{#each v.backups as b (b.id)}
						<li>
							<div class="what">
								<span class="when">{when(b)}</span>
								{#if b.auto}<Badge tone="info">{backupLabel(b)}</Badge>{:else}<span class="label" class:none={!b.label}>{backupLabel(b)}</span>{/if}
								{#if !b.db}<span class="faint small">Files only</span>{/if}
							</div>
							<span class="size faint">{sizeText(b.size)}</span>
							<span class="exp muted">{expiryText(b)}</span>
							<div class="acts">
								<Button size="sm" variant="secondary" icon={History} disabled={busy} onclick={() => look(b)}>Restore</Button>
								{#if !b.keep}<Button size="sm" variant="ghost" title="Don't delete it after 7 days" disabled={busy} onclick={() => change('The backup is not kept', () => backupKeep(name, b.id))}>Keep</Button>{/if}
								<Button size="sm" variant="ghost" icon={Trash2} iconOnly aria-label="Delete the backup of {when(b)}" title="Delete" disabled={busy} onclick={() => (deleting = b)} />
							</div>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</div>
{/if}

<Modal open={!!restoring} title="Restore this backup?" onclose={() => (restoring = null)}>
	{#if restoring}
		{@const p = restoring.preview}
		<div class="stack">
			<p>
				{name}.bas goes back to {when(restoring.backup)}: its files{#if p.db}{' '}and the database <code>{p.db}</code>{/if}. What
				changed since is replaced.
			</p>
			<p>The site turns off meanwhile. locaDev makes a "Before restore" backup first, so you can undo this.</p>
			{#if p.removed_count > 0}
				<div>
					<p>{p.removed_count === 1 ? 'This file was' : `These ${p.removed_count} files were`} added since and will be removed:</p>
					<ul class="removed">
						{#each p.removed as f (f)}<li>{f}</li>{/each}
						{#if moreText(p.removed.length, p.removed_count)}<li>{moreText(p.removed.length, p.removed_count)}</li>{/if}
					</ul>
				</div>
			{/if}
		</div>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (restoring = null)}>Cancel</Button>
		<Button variant="danger" icon={History} onclick={restore}>Restore</Button>
	{/snippet}
</Modal>

<Modal open={!!deleting} title="Delete this backup?" onclose={() => (deleting = null)}>
	{#if deleting}<p>The backup of {when(deleting)} is deleted from this PC. This cannot be undone.</p>{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (deleting = null)}>Cancel</Button>
		<Button variant="danger" icon={Trash2} onclick={remove}>Delete</Button>
	{/snippet}
</Modal>

<style>
	.small {
		font-size: var(--text-xs);
	}
	.take {
		display: flex;
		gap: 8px;
	}
	.take input {
		flex: 1;
		min-width: 0;
		height: 30px;
		font-size: var(--text-sm);
	}
	.empty {
		padding: 8px 0;
	}
	.snaps {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
	}
	.snaps li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 12px;
		padding: 8px 0;
		border-top: 1px solid var(--border);
	}
	.snaps li:first-child {
		border-top: 0;
	}
	.what {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 10px;
		font-size: var(--text-sm);
	}
	.label {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		color: var(--text-muted);
	}
	.label.none {
		font-family: inherit;
		font-style: italic;
	}
	.size {
		font-size: var(--text-xs);
		white-space: nowrap;
	}
	.acts {
		display: flex;
		gap: 4px;
	}
	.halfway {
		margin: 0;
		padding: 10px 12px;
		color: var(--warning-text);
		border: 1px solid var(--warning);
		border-radius: var(--radius-md);
	}
	.exp {
		font-size: var(--text-xs);
		white-space: nowrap;
	}
	.removed {
		margin: 8px 0 0;
		max-height: 200px;
		overflow: auto;
		padding: 8px 10px 8px 26px;
		background: var(--bg-subtle);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		word-break: break-all;
	}
	.stack > :global(* + *) {
		margin-top: 10px;
	}
</style>
