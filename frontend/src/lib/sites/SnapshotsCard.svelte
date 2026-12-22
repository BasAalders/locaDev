<script lang="ts">
	// Database snapshots (M7 §2): take one with a label, restore one (an
	// automatic snapshot is taken first), delete one. Only for sites with a
	// database on this PC.
	import { onMount } from 'svelte';
	import Camera from '@lucide/svelte/icons/camera';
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
		snapshotDelete,
		snapshotList,
		snapshotRestore,
		snapshotTake,
		type Snapshot,
		type SnapView
	} from '$lib/api';
	import { restoreText, sizeText, snapshotLabel, stampDate } from './snapshots';
	import { errorMessage } from './sites';

	let { name }: { name: string } = $props();

	let v = $state<SnapView | null>(null);
	let error = $state<string | null>(null);
	let label = $state('');
	let working = $state<'take' | 'restore' | 'delete' | null>(null);
	let restoring = $state<Snapshot | null>(null);
	let deleting = $state<Snapshot | null>(null);

	const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	const when = (s: Snapshot) => {
		const d = stampDate(s.stamp);
		return d ? fmt.format(d) : s.stamp;
	};

	async function load() {
		try {
			v = await snapshotList(name);
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function take(e: SubmitEvent) {
		e.preventDefault();
		working = 'take';
		try {
			await snapshotTake(name, label);
			label = '';
			toast('ok', 'Snapshot taken');
		} catch (err) {
			toast('bad', 'The snapshot was not taken', errorMessage(err));
		}
		working = null;
		await load();
	}

	async function restore() {
		const s = restoring;
		const db = v?.db;
		if (!s || !db) return;
		restoring = null;
		working = 'restore';
		try {
			const note = await snapshotRestore(name, s.file, db);
			toast('ok', `${db} is back to ${when(s)}`, note ?? 'The data before it is in the "Before restore" snapshot.');
		} catch (err) {
			toast('bad', 'The restore did not finish', errorMessage(err));
		}
		working = null;
		await load();
	}

	async function remove() {
		const s = deleting;
		if (!s) return;
		deleting = null;
		working = 'delete';
		try {
			await snapshotDelete(name, s.file);
		} catch (err) {
			toast('bad', 'The snapshot was not deleted', errorMessage(err));
		}
		working = null;
		await load();
	}

	onMount(() => {
		void load();
	});
</script>

{#if error && !v}
	<div class="card">
		<EmptyState icon={CircleX} tone="danger" title="The snapshots didn't load">
			{error}
			{#snippet actions()}
				<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
			{/snippet}
		</EmptyState>
	</div>
{:else if !v}
	<div class="card">
		<div class="card-body" aria-label="Loading the snapshots"><Skeleton height="60px" /></div>
	</div>
{:else if v.db}
	<div class="card">
		<div class="card-head">
			<h3>Snapshots</h3>
		</div>
		<div class="card-body stack-14">
			<p class="muted small">
				A copy of the <code>{v.db}</code> database you can go back to. MariaDB starts for it if it is off.
			</p>
			<form class="take" onsubmit={take}>
				<input
					class="input"
					placeholder="Label (optional), like before-migration"
					aria-label="Snapshot label"
					maxlength="40"
					bind:value={label}
					disabled={!!working || v.busy}
				/>
				<Button type="submit" size="sm" variant="primary" icon={Camera} loading={working === 'take'} disabled={!!working || v.busy}>Take snapshot</Button>
			</form>
			{#if working === 'restore'}
				<p class="small muted">Restoring… this can take a while for a big database.</p>
			{/if}
			{#if v.snapshots.length === 0}
				<p class="muted small empty">No snapshots yet.</p>
			{:else}
				<ul class="snaps" aria-label="Snapshots of {v.db}">
					{#each v.snapshots as s (s.file)}
						<li>
							<div class="what">
								<span class="when">{when(s)}</span>
								{#if s.auto}<Badge tone="info">{snapshotLabel(s)}</Badge>{:else}<span class="label" class:none={!s.label}>{snapshotLabel(s)}</span>{/if}
								{#if s.other_db}<Badge tone="warn">{s.db}</Badge>{/if}
							</div>
							<span class="size faint">{sizeText(s.size)}</span>
							<div class="acts">
								<Button size="sm" variant="secondary" icon={History} disabled={!!working || v.busy} onclick={() => (restoring = s)}>Restore</Button>
								<Button size="sm" variant="ghost" icon={Trash2} iconOnly aria-label="Delete the snapshot of {when(s)}" title="Delete" disabled={!!working || v.busy} onclick={() => (deleting = s)} />
							</div>
						</li>
					{/each}
				</ul>
			{/if}
		</div>
	</div>
{/if}

<Modal open={!!restoring} title="Restore this snapshot?" onclose={() => (restoring = null)}>
	{#if restoring && v?.db}
		<p>
			{restoreText(restoring, v.db, when(restoring))} locaDev takes a "Before restore" snapshot first, so you can
			undo this. It keeps the newest five of those.
		</p>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (restoring = null)}>Cancel</Button>
		<Button variant="danger" icon={History} onclick={restore}>Restore</Button>
	{/snippet}
</Modal>

<Modal open={!!deleting} title="Delete this snapshot?" onclose={() => (deleting = null)}>
	{#if deleting}<p>The snapshot of {when(deleting)} is deleted from this PC. This cannot be undone.</p>{/if}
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
</style>
