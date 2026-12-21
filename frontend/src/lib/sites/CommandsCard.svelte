<script lang="ts">
	// The Commands card (M7 §7): the project's scripts as buttons, a box for
	// an Artisan command, the scheduler switch, and the running command's
	// output. One command per site at a time.
	import { onMount, tick } from 'svelte';
	import { listen } from '@tauri-apps/api/event';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Play from '@lucide/svelte/icons/play';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Square from '@lucide/svelte/icons/square';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import {
		runSiteCommand,
		setSiteScheduler,
		siteOutput,
		siteScripts,
		stopSiteCommand,
		type Script,
		type SiteCommand,
		type SiteDetails
	} from '$lib/api';
	import { appendCapped } from './details';
	import { doneToast, scriptGroups, toCommand } from './sitecommands';
	import { errorMessage } from './sites';

	interface Props {
		site: SiteDetails;
		/** Ask the page to read the site's details again. */
		onchange: () => void;
	}
	let { site, onchange }: Props = $props();

	let list = $state<Script[] | null>(null);
	let loadError = $state<string | null>(null);
	let artisan = $state('');
	let starting = $state(false);
	let stopping = $state(false);
	let schedWorking = $state(false);
	let lines = $state<string[]>([]);
	let offset = 0;
	let outEl = $state<HTMLPreElement | null>(null);

	const laravel = $derived(site.kind === 'laravel');
	const running = $derived(!!site.command?.running);
	const groups = $derived(list ? scriptGroups(list) : []);

	async function loadScripts() {
		loadError = null;
		try {
			list = await siteScripts(site.name);
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	async function readOutput(fresh = false) {
		if (fresh) {
			lines = [];
			offset = 0;
		}
		try {
			const c = await siteOutput(site.name, 'command', offset);
			offset = c.offset;
			const follow = !outEl || outEl.scrollTop + outEl.clientHeight >= outEl.scrollHeight - 24;
			lines = appendCapped(lines, c.text);
			if (follow) {
				await tick();
				outEl?.scrollTo({ top: outEl.scrollHeight });
			}
		} catch {
			// No output yet: the next round tries again.
		}
	}

	async function run(cmd: SiteCommand) {
		starting = true;
		try {
			await runSiteCommand(site.name, cmd);
			onchange();
			await readOutput(true);
		} catch (e) {
			toast('bad', "The command didn't start", errorMessage(e));
		}
		starting = false;
	}

	function runArtisan(e: SubmitEvent) {
		e.preventDefault();
		if (!artisan.trim()) return;
		void run({ kind: 'artisan', line: artisan });
	}

	async function stop() {
		stopping = true;
		try {
			await stopSiteCommand(site.name);
		} catch (e) {
			toast('bad', "The command didn't stop", errorMessage(e));
		}
		stopping = false;
	}

	async function flipScheduler(el: HTMLInputElement) {
		const on = el.checked;
		schedWorking = true;
		try {
			await setSiteScheduler(site.name, on);
		} catch (e) {
			el.checked = !on;
			toast('bad', 'The scheduler was not changed', errorMessage(e));
		}
		schedWorking = false;
		onchange();
	}

	onMount(() => {
		void loadScripts();
		if (site.command) void readOutput(true);
		const timer = setInterval(() => {
			if (site.command?.running) void readOutput();
		}, 1000);
		let stopListen: (() => void) | null = null;
		void listen<{ name: string; label: string; ok: boolean; stopped: boolean }>('site-command-done', (e) => {
			if (e.payload.name !== site.name) return;
			const t = doneToast(e.payload);
			toast(t.tone, t.title);
			void readOutput();
			onchange();
		}).then((u) => (stopListen = u));
		return () => {
			clearInterval(timer);
			stopListen?.();
		};
	});
</script>

<div class="card">
	<div class="card-head cmd-head">
		<h3>Commands</h3>
		{#if laravel}
			<label class="switch-label">
				<input
					type="checkbox"
					class="switch"
					role="switch"
					checked={site.scheduler}
					disabled={schedWorking}
					onchange={(e) => flipScheduler(e.currentTarget)}
				/>
				{schedWorking ? (site.on ? 'Restarting…' : 'Saving…') : 'Run the scheduler'}
			</label>
		{/if}
	</div>
	<div class="card-body stack-14">
		{#if laravel}
			<p class="muted small">
				The scheduler runs <code>php artisan schedule:work</code> while the site is on, in its own tab below.
			</p>
			<form class="artisan" onsubmit={runArtisan}>
				<label for="artisan-{site.name}" class="prefix mono">php artisan</label>
				<input
					id="artisan-{site.name}"
					class="input mono"
					placeholder="migrate"
					autocomplete="off"
					spellcheck="false"
					bind:value={artisan}
					disabled={running}
				/>
				<Button type="submit" size="sm" icon={Play} loading={starting} disabled={running || !artisan.trim()}>Run</Button>
			</form>
		{/if}

		{#if loadError}
			<EmptyState icon={CircleX} tone="danger" title="The scripts didn't load">
				{loadError}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={loadScripts}>Try again</Button>
				{/snippet}
			</EmptyState>
		{:else if !list}
			<div class="stack-14" aria-label="Loading the scripts"><Skeleton height="28px" /></div>
		{:else if groups.length === 0}
			<p class="muted small">No scripts in package.json or composer.json.</p>
		{:else}
			{#each groups as g (g.title)}
				<div class="group">
					<span class="group-title">{g.title}</span>
					<div class="scripts">
						{#each g.scripts as s (s.name)}
							<Button size="sm" variant="secondary" disabled={running || starting} onclick={() => run(toCommand(s))}>{s.name}</Button>
						{/each}
					</div>
				</div>
			{/each}
		{/if}

		{#if site.command}
			<div class="run-head">
				<span class="mono small">{site.command.label}</span>
				{#if running}
					<Button size="sm" variant="danger" icon={Square} loading={stopping} onclick={stop}>Stop</Button>
				{:else}
					<span class="faint small">{site.command.stopped ? 'Stopped' : site.command.ok ? 'Finished' : 'Failed'}</span>
				{/if}
			</div>
			{#if lines.length === 0}
				<p class="muted small">No output yet.</p>
			{:else}
				<pre class="out" bind:this={outEl}>{lines.join('\n')}</pre>
			{/if}
		{/if}
	</div>
</div>

<style>
	.cmd-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.switch-label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: var(--text-sm);
	}
	.small {
		font-size: var(--text-xs);
	}
	.mono {
		font-family: var(--font-mono);
	}
	.artisan {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.artisan .prefix {
		font-size: var(--text-sm);
		color: var(--text-muted);
		white-space: nowrap;
	}
	.artisan input {
		flex: 1;
		min-width: 0;
		height: 30px;
		font-size: var(--text-sm);
	}
	.group {
		display: grid;
		gap: 6px;
	}
	.group-title {
		font-size: var(--text-xs);
		font-weight: 600;
		color: var(--text-muted);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.scripts {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.run-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.out {
		margin: 0;
		max-height: 320px;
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
