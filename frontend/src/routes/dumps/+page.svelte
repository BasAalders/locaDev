<script lang="ts">
	// dump() and dd() from every site that sends them, newest first. Read
	// every 2 s while this page is open.
	import { onMount } from 'svelte';
	import Bug from '@lucide/svelte/icons/bug';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { dumpsClear, dumpsList, listSites, type Dump } from '$lib/api';
	import { dumpPlace, dumpTime } from '$lib/dumps';
	import { errorMessage } from '$lib/sites/sites';

	let dumps = $state<Dump[] | null>(null);
	let error = $state<string | null>(null);
	let paths = $state<Record<string, string>>({});
	let clearing = $state(false);

	async function load() {
		try {
			const got = await dumpsList();
			// Unchanged: keep the frames as they are (no reload, no flicker).
			const same = dumps && got.length === dumps.length && got[0]?.time === dumps[0]?.time;
			if (!same) dumps = got;
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function clear() {
		clearing = true;
		try {
			await dumpsClear();
			dumps = [];
		} catch (e) {
			toast('bad', 'The dumps were not cleared', errorMessage(e));
		}
		clearing = false;
	}

	/** Each frame as tall as its dump, up to a limit. Same-origin without
	 * scripts, so this page can measure it and nothing in it can run. */
	function fit(el: HTMLIFrameElement) {
		const h = el.contentDocument?.documentElement.scrollHeight ?? 0;
		el.style.height = `${Math.min(Math.max(h, 40), 480)}px`;
	}

	onMount(() => {
		void load();
		void listSites()
			.then((s) => (paths = Object.fromEntries(s.map((x) => [x.name, x.path]))))
			.catch(() => {});
		const timer = setInterval(() => void load(), 2000);
		return () => clearInterval(timer);
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Dumps</h1>
			<p class="meta"><span>dump() and dd() from your sites, newest first</span></p>
		</div>
		{#if dumps && dumps.length}
			<Button variant="secondary" icon={Trash2} loading={clearing} onclick={clear}>Clear</Button>
		{/if}
	</div>

	{#if error}
		<div class="card">
			<EmptyState icon={CircleX} tone="danger" title="The dumps didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !dumps}
		<div class="card"><div class="card-body stack-14"><Skeleton height="90px" /><Skeleton height="90px" /></div></div>
	{:else if dumps.length === 0}
		<div class="card">
			<EmptyState icon={Bug} title="No dumps yet">
				Turn on <b>Send dumps to locaDev</b> on a site's page, then call <code>dump()</code> or <code>dd()</code> in its code. Each one shows up here.
			</EmptyState>
		</div>
	{:else}
		<ul class="dumps">
			{#each dumps as d (d)}
				<li class="card dump">
					<div class="dump-head">
						{#if d.site}<Badge tone="accent">{d.site}.bas</Badge>{/if}
						<span class="mono small place" title={d.file}>{dumpPlace(d.file, d.line, d.site ? (paths[d.site] ?? null) : null)}</span>
						<span class="faint small time">{dumpTime(d.time)}</span>
					</div>
					<iframe class="frame" title="Dump from {d.site ?? 'a site'}" sandbox="allow-same-origin" srcdoc={d.html} onload={(e) => fit(e.currentTarget as HTMLIFrameElement)}></iframe>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.dumps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 12px;
	}
	.dump {
		overflow: hidden;
	}
	.dump-head {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px 16px;
		border-bottom: 1px solid var(--border);
	}
	.place {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.time {
		font-variant-numeric: tabular-nums;
	}
	.frame {
		display: block;
		width: 100%;
		height: 120px;
		border: 0;
		background: #18171d;
	}
</style>
