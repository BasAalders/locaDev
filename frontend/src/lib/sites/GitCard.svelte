<script lang="ts">
	// Git on the details page (M7 §10): branch, ahead/behind, the changed
	// files, Pull (fast-forward only) and Fetch. Not shown when the folder
	// is not a git repo or git is missing.
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Download from '@lucide/svelte/icons/download';
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { gitFetch, gitPull, gitStatus, type GitRun, type GitStatus } from '$lib/api';
	import { changeWord, syncText } from './git';
	import { errorMessage } from './sites';

	let { name, onrepo }: { name: string; onrepo?: (yes: boolean) => void } = $props();

	/** undefined: the first read has not answered; null: not a repo. */
	let s = $state<GitStatus | null | undefined>(undefined);
	let error = $state<string | null>(null);
	let busy = $state<'pull' | 'fetch' | null>(null);
	let last = $state<{ what: string; run: GitRun } | null>(null);

	async function load() {
		try {
			s = await gitStatus(name);
			error = null;
			onrepo?.(s !== null);
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function run(what: 'pull' | 'fetch') {
		busy = what;
		try {
			const r = await (what === 'pull' ? gitPull(name) : gitFetch(name));
			last = { what: what === 'pull' ? 'git pull --ff-only' : 'git fetch', run: r };
			if (!r.ok) toast('bad', what === 'pull' ? 'Pull did not finish' : 'Fetch did not finish', 'What git said is under the Git card.');
		} catch (e) {
			toast('bad', what === 'pull' ? 'Pull did not run' : 'Fetch did not run', errorMessage(e));
		}
		busy = null;
		await load();
	}

	onMount(() => {
		void load();
		const timer = setInterval(() => void load(), 30_000);
		const onFocus = () => void load();
		window.addEventListener('focus', onFocus);
		return () => {
			clearInterval(timer);
			window.removeEventListener('focus', onFocus);
		};
	});
</script>

{#if error && s === undefined}
	<div class="card">
		<EmptyState icon={CircleX} tone="danger" title="Git's status didn't load">
			{error}
			{#snippet actions()}
				<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
			{/snippet}
		</EmptyState>
	</div>
{:else if s}
	<div class="card">
		<div class="card-head git-head">
			<h3>Git</h3>
			<div class="acts">
				<Button size="sm" variant="ghost" icon={RefreshCw} loading={busy === 'fetch'} disabled={!!busy} onclick={() => run('fetch')}>Fetch</Button>
				<Button size="sm" variant="secondary" icon={Download} loading={busy === 'pull'} disabled={!!busy || !s.upstream} title={s.upstream ? 'git pull --ff-only' : 'This branch has no upstream'} onclick={() => run('pull')}>Pull</Button>
			</div>
		</div>
		<div class="card-body stack-14">
			{#if error}
				<p class="small muted count" role="status">Git's status didn't refresh, so this may be out of date: {error}</p>
			{/if}
			<p class="branch">
				<GitBranch size={14} aria-hidden="true" />
				<span class="mono">{s.branch ?? 'detached HEAD'}</span>
				<span class="muted">{syncText(s)}</span>
			</p>
			{#if s.changed === 0}
				<p class="muted small">Nothing changed.</p>
			{:else}
				<div>
					<p class="small muted count">{s.changed} changed file{s.changed === 1 ? '' : 's'}{s.changed > s.files.length ? `, the first ${s.files.length} shown` : ''}</p>
					<ul class="files">
						{#each s.files as f, i (i)}
							<li><span class="word w-{changeWord(f.code)}">{changeWord(f.code)}</span><span class="mono path" title={f.path}>{f.path}</span></li>
						{/each}
					</ul>
				</div>
			{/if}
			{#if last}
				<div>
					<p class="small muted count">{last.what} {last.run.ok ? 'finished' : 'failed'}</p>
					<pre class="out">{last.run.output.trim() || 'No output.'}</pre>
				</div>
			{/if}
		</div>
	</div>
{/if}

<style>
	.git-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.acts {
		display: flex;
		gap: 6px;
	}
	.branch {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		margin: 0;
		font-size: var(--text-sm);
	}
	.mono {
		font-family: var(--font-mono);
	}
	.small {
		font-size: var(--text-xs);
	}
	.count {
		margin: 0 0 6px;
	}
	.files {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 3px;
		max-height: 240px;
		overflow: auto;
	}
	.files li {
		display: flex;
		align-items: center;
		gap: 10px;
		font-size: var(--text-xs);
		min-width: 0;
	}
	.word {
		flex: none;
		width: 64px;
		color: var(--text-muted);
	}
	.w-new,
	.w-added {
		color: var(--success-text);
	}
	.w-deleted,
	.w-conflict {
		color: var(--danger-text);
	}
	.path {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.out {
		margin: 0;
		max-height: 200px;
		overflow: auto;
		padding: 10px 12px;
		background: var(--bg-subtle);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		white-space: pre-wrap;
		word-break: break-word;
	}
</style>
