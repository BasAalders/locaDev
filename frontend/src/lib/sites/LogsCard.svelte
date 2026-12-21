<script lang="ts">
	// The details page's Logs card (M7 design, feature 8): one source at a
	// time, read live from where the last read stopped; a search box filters
	// the lines; Clear empties the file; Open file shows it in Notepad.
	import { onMount, tick, untrack } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Eraser from '@lucide/svelte/icons/eraser';
	import FileText from '@lucide/svelte/icons/file-text';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Search from '@lucide/svelte/icons/search';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { clearSiteLog, openSiteLog, siteLog, type SiteDetails } from '$lib/api';
	import { appendCapped, latest } from './details';
	import { filterLines } from './logs';
	import { errorMessage } from './sites';

	interface Props {
		site: Pick<SiteDetails, 'name' | 'php' | 'logs'>;
	}
	let { site }: Props = $props();

	let source = $state(untrack(() => site.logs[0]?.id ?? ''));
	let lines = $state<string[]>([]);
	let offset = 0;
	let loaded = $state(false);
	let error = $state<string | null>(null);
	let query = $state('');
	let confirmClear = $state(false);
	let clearing = $state(false);
	let outEl = $state<HTMLPreElement | null>(null);

	const label = $derived(site.logs.find((s) => s.id === source)?.label ?? source);
	const shown = $derived(filterLines(lines, query));

	// Another site or source: start over. A reply for the old one is dropped.
	const current = latest();
	$effect(() => {
		void site.name;
		const ids = site.logs.map((s) => s.id);
		untrack(() => {
			if (!ids.includes(source)) source = ids[0] ?? '';
			restart();
		});
	});

	function restart() {
		current.start();
		lines = [];
		offset = 0;
		loaded = false;
		error = null;
		void read();
	}

	function pick(id: string) {
		if (id === source) return;
		source = id;
		restart();
	}

	function atBottom(): boolean {
		const el = outEl;
		return !el || el.scrollTop + el.clientHeight >= el.scrollHeight - 24;
	}

	let reading = false;
	async function read() {
		if (!source || reading) return;
		reading = true;
		const t = current.peek();
		try {
			const c = await siteLog(site.name, source, offset);
			if (!current.isCurrent(t)) return;
			// The file was cleared or replaced: read from its start again.
			if (c.offset < offset) lines = [];
			offset = c.offset;
			const follow = atBottom();
			lines = appendCapped(lines, c.text);
			loaded = true;
			error = null;
			if (follow) {
				await tick();
				outEl?.scrollTo({ top: outEl.scrollHeight });
			}
		} catch (e) {
			if (current.isCurrent(t)) error = errorMessage(e);
		} finally {
			reading = false;
		}
	}

	async function clear() {
		clearing = true;
		try {
			await clearSiteLog(site.name, source);
			confirmClear = false;
			restart();
		} catch (e) {
			toast('bad', `${label} was not cleared`, errorMessage(e));
		}
		clearing = false;
	}

	async function open() {
		try {
			await openSiteLog(site.name, source);
		} catch (e) {
			toast('bad', "The log didn't open", errorMessage(e));
		}
	}

	onMount(() => {
		const timer = setInterval(() => {
			if (!error) void read();
		}, 1500);
		return () => clearInterval(timer);
	});
</script>

<div class="card">
	<div class="card-head logs-head">
		<h3>Logs</h3>
		<div class="seg wrap" role="group" aria-label="Log">
			{#each site.logs as s (s.id)}
				<button type="button" aria-pressed={source === s.id} onclick={() => pick(s.id)}>{s.label}</button>
			{/each}
		</div>
	</div>
	<div class="card-body stack-14">
		<div class="tools">
			<label class="search">
				<Search size={14} aria-hidden="true" />
				<input class="input" type="search" placeholder="Filter lines" aria-label="Filter the lines of {label}" bind:value={query} />
			</label>
			<Button size="sm" variant="ghost" icon={FileText} onclick={open}>Open file</Button>
			<Button size="sm" variant="ghost" icon={Eraser} disabled={!loaded || lines.length === 0} onclick={() => (confirmClear = true)}>Clear</Button>
		</div>
		{#if source === 'php'}
			<p class="muted small note">Every site on PHP {site.php} writes here.</p>
		{/if}

		{#if error}
			<EmptyState icon={CircleX} tone="danger" title="The log didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={restart}>Try again</Button>
				{/snippet}
			</EmptyState>
		{:else if !loaded}
			<div aria-label="Loading the log"><Skeleton height="120px" /></div>
		{:else if lines.length === 0}
			<p class="muted empty">Nothing in {label} yet. New lines show here as they are written.</p>
		{:else if shown.length === 0}
			<p class="muted empty">No line has “{query.trim()}”.</p>
		{:else}
			<pre class="out" bind:this={outEl} aria-live="off">{shown.join('\n')}</pre>
			{#if query.trim()}<p class="faint small note">{shown.length} of {lines.length} lines</p>{/if}
		{/if}
	</div>
</div>

<Modal bind:open={confirmClear} title="Clear {label}?" onclose={() => (confirmClear = false)}>
	<p>This empties the file. Its lines can't be brought back.</p>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (confirmClear = false)}>Cancel</Button>
		<Button variant="danger" loading={clearing} onclick={clear}>Clear</Button>
	{/snippet}
</Modal>

<style>
	.logs-head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
	}
	.wrap {
		flex-wrap: wrap;
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.search {
		position: relative;
		flex: 1 1 220px;
		display: flex;
		align-items: center;
	}
	.search :global(svg) {
		position: absolute;
		left: 10px;
		color: var(--text-muted);
		pointer-events: none;
	}
	.search .input {
		padding-left: 30px;
		height: 30px;
		font-size: var(--text-sm);
	}
	.note {
		margin: 0;
	}
	.empty {
		padding: 24px 0;
		text-align: center;
	}
	.out {
		margin: 0;
		max-height: 420px;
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
</style>
