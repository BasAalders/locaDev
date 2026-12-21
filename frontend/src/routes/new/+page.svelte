<script lang="ts">
	// A new site (Laravel site or Node app) in progress: the steps in order, the shown step's live
	// output, Cancel; then the site, or the folder with Delete / Add anyway.
	import { onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { listen } from '@tauri-apps/api/event';
	import ArrowLeft from '@lucide/svelte/icons/arrow-left';
	import Check from '@lucide/svelte/icons/check';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import Minus from '@lucide/svelte/icons/minus';
	import Plus from '@lucide/svelte/icons/plus';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Square from '@lucide/svelte/icons/square';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import X from '@lucide/svelte/icons/x';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import CopyField from 'family-ui/ui/CopyField.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import {
		cancelNewSite,
		newSiteAddAnyway,
		newSiteDeleteFolder,
		newSiteDismiss,
		newSiteOutput,
		newSiteStatus,
		openWpAdmin,
		type NewSiteView,
		type Step
	} from '$lib/api';
	import { appendCapped } from '$lib/sites/details';
	import { canCancel, jobTitle, letGoOnLeave, outcome, shownStep, stepWord } from '$lib/sites/newsite';
	import { errorMessage } from '$lib/sites/sites';

	let view = $state<NewSiteView | null | undefined>(undefined);
	let error = $state<string | null>(null);
	let picked = $state<Step | null>(null);
	let lines = $state<string[]>([]);
	let offset = 0;
	let readingStep: Step | null = null;
	let outputEl = $state<HTMLPreElement | null>(null);
	let busy = $state<'cancel' | 'delete' | 'add' | null>(null);
	let confirmDelete = $state(false);

	const shown = $derived(view ? shownStep(view, picked) : null);
	const result = $derived(view ? outcome(view) : null);

	async function load() {
		try {
			view = await newSiteStatus();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	let reading = false;
	async function readOutput() {
		if (!shown || reading) return;
		reading = true;
		const step = shown;
		try {
			if (step !== readingStep) {
				readingStep = step;
				offset = 0;
				lines = [];
			}
			const el = outputEl;
			const follow = !el || el.scrollTop + el.clientHeight >= el.scrollHeight - 24;
			const c = await newSiteOutput(step, offset);
			if (step !== readingStep) return;
			offset = c.offset;
			lines = appendCapped(lines, c.text);
			if (follow) {
				await tick();
				outputEl?.scrollTo({ top: outputEl.scrollHeight });
			}
		} catch {
			// The next round tries again.
		} finally {
			reading = false;
		}
	}

	function pick(step: Step) {
		picked = step;
		void tick().then(readOutput);
	}

	async function act(kind: 'cancel' | 'delete' | 'add', f: () => Promise<void>, failed: string) {
		busy = kind;
		try {
			await f();
		} catch (e) {
			toast('bad', failed, errorMessage(e));
		}
		busy = null;
		await load();
	}

	async function deleteFolder() {
		confirmDelete = false;
		await act('delete', newSiteDeleteFolder, "The folder wasn't deleted");
	}

	async function leave(to: string) {
		if (view && !view.running) await newSiteDismiss().catch(() => {});
		await goto(to);
	}

	onMount(() => {
		void load().then(readOutput);
		// Output once a second while the job runs; nothing once it is done.
		const timer = setInterval(() => {
			if (view?.running) void readOutput();
		}, 1000);
		const stops: Array<() => void> = [];
		void listen('new-site-changed', () => void load().then(readOutput)).then((u) => stops.push(u));
		return () => {
			clearInterval(timer);
			stops.forEach((s) => s());
			// Leaving the page lets go of a finished job, unless its folder still
			// waits for Delete or Add as site anyway (the Sites page shows it).
			if (view && letGoOnLeave(view)) void newSiteDismiss().catch(() => {});
		};
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			<button type="button" class="back link-btn" onclick={() => leave('/')}><ArrowLeft size={14} /> Sites</button>
			<h1>{jobTitle(view ?? null)}</h1>
			{#if view}
				<p class="meta">
					<span class="mono">{view.target.url}</span>
					<span class="mono" title={view.target.folder}>{view.target.folder}</span>
				</p>
			{/if}
		</div>
		{#if view && canCancel(view)}
			<div class="row">
				<Button variant="secondary" icon={Square} loading={busy === 'cancel'} onclick={() => act('cancel', cancelNewSite, "It didn't stop")}>Cancel</Button>
			</div>
		{/if}
	</div>

	{#if error && view === undefined}
		<div class="card">
			<EmptyState icon={CircleX} tone="danger" title="The progress didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if view === undefined}
		<div class="card">
			<div class="card-body stack-14" aria-label="Loading the progress">
				<Skeleton height="20px" /><Skeleton height="20px" /><Skeleton height="200px" />
			</div>
		</div>
	{:else if view === null}
		<div class="card">
			<EmptyState icon={Plus} title="Nothing is being made">
				Start a new site from the Sites page.
				{#snippet actions()}
					<Button size="sm" variant="primary" icon={Plus} onclick={() => goto('/?new=1')}>New site</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else}
		{#if result === 'added'}
			<Alert tone="success" title="{view.target.name}.bas is ready">
				<p>
					It is off. Turn it on to start {view.kind === 'node'
						? 'its dev server'
						: view.kind === 'wordpress'
							? 'it and its database'
							: 'its database, queue and Vite'}.
				</p>
				{#snippet action()}
					<div class="row">
						<Button size="sm" variant="ghost" onclick={() => leave('/')}>Go to Sites</Button>
						<Button size="sm" variant="primary" onclick={() => leave(`/site?name=${encodeURIComponent(view!.target.name)}`)}>Details</Button>
					</div>
				{/snippet}
			</Alert>
			{#if view.admin_password}
				<!-- Shown once: dismissing the job (leaving this page) forgets it. -->
				<div class="card">
					<div class="card-head"><h3>WordPress admin</h3></div>
					<div class="card-body stack-14 admin">
						<dl class="admin-rows">
							<dt>User</dt>
							<dd class="mono">{view.admin_user}</dd>
						</dl>
						<CopyField label="Password" text={view.admin_password} strong testid="wp-password" />
						<p class="muted small">Copy it now: locaDev does not keep it.</p>
						<div class="row">
							<Button
								size="sm"
								icon={ExternalLink}
								onclick={() =>
									openWpAdmin(view!.target.name).catch((e) => toast('bad', "The admin didn't open", errorMessage(e)))}
								>Open admin</Button
							>
						</div>
					</div>
				</div>
			{/if}
		{:else if result === 'deleted'}
			<Alert tone="info" title="The folder was deleted">
				<p>Nothing of {view.target.name} is left.</p>
				{#snippet action()}
					<Button size="sm" onclick={() => leave('/')}>Go to Sites</Button>
				{/snippet}
			</Alert>
		{:else if result === 'failed' || result === 'cancelled'}
			{@const stopped = view.steps.find((s) => s.state === 'failed' || s.state === 'cancelled')}
			<Alert
				tone={result === 'failed' ? 'danger' : 'warning'}
				title={result === 'failed' ? `${stopped?.label ?? 'A step'} failed` : `Cancelled during ${stopped?.label ?? 'a step'}`}
			>
				{#if result === 'failed'}<p class="why">{view.error}</p>{/if}
				<p>
					{result === 'failed' ? 'Its output is below. ' : ''}{view.folder_exists
						? `The folder ${view.target.folder} is kept. Delete it, add it as a site as it is, or keep it as a folder.`
						: 'Nothing was written: the folder was not made.'}
				</p>
				{#snippet action()}
					{#if view?.folder_exists}
						<div class="row">
							<Button size="sm" variant="ghost" onclick={() => leave('/')} disabled={!!busy || view.deleting}>Keep folder</Button>
							<Button size="sm" variant="ghost" icon={Trash2} loading={busy === 'delete' || view.deleting} disabled={!!busy || view.deleting} onclick={() => (confirmDelete = true)}>Delete folder</Button>
							<Button size="sm" icon={Plus} loading={busy === 'add'} disabled={!!busy || view.deleting} onclick={() => act('add', newSiteAddAnyway, "The site wasn't added")}>Add as site anyway</Button>
						</div>
					{:else}
						<Button size="sm" onclick={() => leave('/')}>Go to Sites</Button>
					{/if}
				{/snippet}
			</Alert>
		{/if}

		<div class="card">
			<div class="card-body progress">
				<ol class="track" aria-label="Steps">
					{#each view.steps as s, i (s.id)}
						<li class={['t-' + s.state]}>
							<button type="button" aria-current={shown === s.id ? 'step' : undefined} onclick={() => pick(s.id)}>
								<span class="n" aria-hidden="true">
									{#if s.state === 'done'}<Check size={11} strokeWidth={3} />
									{:else if s.state === 'running'}<LoaderCircle size={12} class="spin" />
									{:else if s.state === 'failed'}<X size={11} strokeWidth={3} />
									{:else if s.state === 'cancelled'}<Minus size={11} strokeWidth={3} />
									{:else}{i + 1}{/if}
								</span>
								<span class="label">{s.label}</span>
								<span class="word">{stepWord(s.state)}</span>
							</button>
						</li>
					{/each}
				</ol>
				<div class="output">
					{#if lines.length === 0}
						<p class="muted off">
							{view.steps.find((s) => s.id === shown)?.state === 'pending' ? 'This step has not run.' : 'No output yet.'}
						</p>
					{:else}
						<pre class="out" bind:this={outputEl} aria-live="off">{lines.join('\n')}</pre>
					{/if}
				</div>
			</div>
		</div>
	{/if}
</div>

<Modal open={confirmDelete} title="Delete the new site's folder?" onclose={() => (confirmDelete = false)}>
	<p class="mono path">{view?.target.folder}</p>
	<p>Everything in this folder goes, including anything you changed in it since it was made. It does not go to the Recycle Bin.</p>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (confirmDelete = false)}>Keep it</Button>
		<Button variant="danger" onclick={deleteFolder}>Delete folder</Button>
	{/snippet}
</Modal>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-size: var(--text-sm);
		color: var(--text-muted);
	}
	.back:hover,
	.back:focus-visible {
		color: var(--text);
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 16px;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
	}
	.admin-rows {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 4px 16px;
		margin: 0;
	}
	.admin-rows dt {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.admin-rows dd {
		margin: 0;
	}
	.why {
		white-space: pre-wrap;
	}
	.path {
		overflow-wrap: anywhere;
	}
	.progress {
		display: grid;
		grid-template-columns: minmax(180px, 220px) minmax(0, 1fr);
		gap: var(--space-5);
		align-items: start;
	}
	@media (max-width: 720px) {
		.progress {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	/* The steps as one vertical track, in family-ui's .steps language. */
	.track {
		list-style: none;
		margin: 0;
		padding: 0;
		position: relative;
	}
	.track li {
		position: relative;
	}
	.track li + li::before {
		content: '';
		position: absolute;
		left: 18px;
		top: -6px;
		height: 12px;
		border-left: 1px solid var(--border-strong);
	}
	.track li.t-done + li::before {
		border-color: var(--success);
	}
	.track button {
		display: grid;
		grid-template-columns: 18px minmax(0, 1fr) auto;
		align-items: center;
		gap: 10px;
		width: 100%;
		padding: 6px 10px;
		border: 0;
		border-radius: var(--radius-md);
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-sm);
		text-align: left;
		cursor: pointer;
	}
	.track button:hover {
		color: var(--text);
	}
	.track button[aria-current='step'] {
		background: var(--bg-subtle);
		color: var(--text);
	}
	.n {
		width: 18px;
		height: 18px;
		border-radius: 50%;
		display: grid;
		place-items: center;
		border: 1px solid var(--border-strong);
		font-size: 11px;
		font-weight: var(--weight-semibold);
		color: var(--text-faint);
		background: var(--bg-elevated);
	}
	.t-done .n {
		background: var(--success);
		border-color: var(--success);
		color: var(--bg);
	}
	.t-running .n {
		border-color: var(--accent);
		color: var(--accent);
	}
	.t-failed .n {
		background: var(--danger);
		border-color: var(--danger);
		color: var(--bg);
	}
	.t-cancelled .n {
		border-color: var(--warning);
		color: var(--warning);
	}
	.t-running .label {
		color: var(--text);
		font-weight: var(--weight-medium);
	}
	.word {
		font-size: var(--text-xs);
		color: var(--text-faint);
	}
	.t-failed .word {
		color: var(--danger);
	}
	.track :global(.spin) {
		animation: spin 1s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.track :global(.spin) {
			animation: none;
		}
	}
	.out {
		margin: 0;
		height: 420px;
		overflow: auto;
		padding: 10px 12px;
		background: var(--bg-subtle);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		line-height: 1.5;
		white-space: pre-wrap;
		word-break: break-word;
	}
	.off {
		padding: 24px 0;
		text-align: center;
	}
</style>
