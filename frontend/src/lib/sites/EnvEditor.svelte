<script lang="ts">
	// The .env editor (M7 §9): a button on the details page that opens the
	// project's .env in a modal, or makes one from .env.example. Save is
	// refused when the file changed on disk since it was opened.
	import FileCog from '@lucide/svelte/icons/file-cog';
	import FilePlus from '@lucide/svelte/icons/file-plus';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import RotateCw from '@lucide/svelte/icons/rotate-cw';
	import Save from '@lucide/svelte/icons/save';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { envCreate, envOpen, envSave, setSiteOn, type EnvOpen, type SiteDetails } from '$lib/api';
	import { closeStep, gutter, saveError } from './envedit';
	import { errorMessage } from './sites';

	interface Props {
		site: SiteDetails;
		/** Ask the page to read the site's details again. */
		onchange: () => void;
		compact?: boolean;
	}
	let { site, onchange, compact = false }: Props = $props();

	let open = $state(false);
	let file = $state<EnvOpen | null>(null);
	let loadError = $state<string | null>(null);
	let text = $state('');
	let saving = $state(false);
	let error = $state<{ changed: boolean; message: string } | null>(null);
	let saved = $state(false);
	let restarting = $state(false);
	let creating = $state(false);
	let gutterEl = $state<HTMLPreElement | null>(null);
	let asking = $state(false);

	const dirty = $derived(!!file && text !== file.text.replace(/\r\n/g, '\n'));
	const editable = $derived(site.kind !== 'wordpress');

	async function load() {
		loadError = null;
		error = null;
		try {
			file = await envOpen(site.name);
			text = file.text.replace(/\r\n/g, '\n');
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	function requestClose() {
		if (closeStep(dirty) === 'ask') asking = true;
		else open = false;
	}

	function discard() {
		asking = false;
		open = false;
	}

	async function show() {
		asking = false;
		open = true;
		saved = false;
		file = null;
		await load();
	}

	async function save() {
		if (!file) return;
		saving = true;
		error = null;
		try {
			const hash = await envSave(site.name, text, file.hash);
			file = { ...file, text, hash };
			saved = true;
			if (!site.on) toast('ok', '.env saved');
			onchange();
		} catch (e) {
			error = saveError(e);
		}
		saving = false;
	}

	async function restart() {
		restarting = true;
		try {
			await setSiteOn(site.name, false);
			await setSiteOn(site.name, true);
			toast('ok', `${site.name} restarted`, 'It now uses the saved .env.');
			open = false;
		} catch (e) {
			toast('bad', `${site.name} did not restart`, errorMessage(e));
		}
		restarting = false;
		onchange();
	}

	async function create() {
		creating = true;
		try {
			await envCreate(site.name);
			toast('ok', '.env made from .env.example');
			onchange();
			await show();
		} catch (e) {
			toast('bad', '.env was not made', errorMessage(e));
		}
		creating = false;
	}

	// Without a .env: is there a .env.example to offer?
	let example = $state(false);
	$effect(() => {
		if (!editable || site.env_found) return;
		void envOpen(site.name)
			.then((f) => (example = f.example))
			.catch(() => (example = false));
	});

	function syncScroll(e: Event) {
		if (gutterEl) gutterEl.scrollTop = (e.currentTarget as HTMLTextAreaElement).scrollTop;
	}
</script>

{#if editable && site.env_found}
	<Button variant="ghost" icon={FileCog} iconOnly={compact} aria-label="Edit .env of {site.name}" title="Edit .env" onclick={show}>{compact ? '' : '.env'}</Button>
{:else if editable && example}
	<Button variant="ghost" icon={FilePlus} loading={creating} iconOnly={compact} aria-label="Create .env from .env.example" title="Create .env from .env.example" onclick={create}>{compact ? '' : 'Create .env'}</Button>
{/if}

<!-- Unsaved edits: no X, Esc or outside click; Cancel asks first. -->
<Modal bind:open title=".env of {site.name}" class="env-modal" dismissible={!dirty} onclose={() => (open = false)}>
	{#if loadError}
		<Alert tone="danger" title=".env didn't open">{loadError}</Alert>
	{:else if !file}
		<div aria-label="Loading .env"><Skeleton height="320px" /></div>
	{:else}
		{#if error}
			<Alert tone={error.changed ? 'warning' : 'danger'} title={error.changed ? 'Changed outside locaDev' : 'Not saved'}>
				{error.message}
			</Alert>
		{/if}
		{#if saved && site.on}
			<Alert tone="success" title="Saved">{site.name} is on. Restart it so it reads the new .env.</Alert>
		{/if}
		<div class="editor">
			<pre class="gutter" aria-hidden="true" bind:this={gutterEl}>{gutter(text)}</pre>
			<textarea
				class="text"
				aria-label=".env"
				spellcheck="false"
				autocomplete="off"
				wrap="off"
				bind:value={text}
				oninput={() => (saved = false)}
				onscroll={syncScroll}
			></textarea>
		</div>
		<p class="faint small">The old file is kept in locaDev's env-backups folder before each save.</p>
	{/if}
	{#snippet footer()}
		{#if error?.changed}
			<Button variant="secondary" icon={RefreshCw} onclick={load}>Reload</Button>
		{/if}
		{#if saved && site.on}
			<Button variant="secondary" icon={RotateCw} loading={restarting} onclick={restart}>Restart site</Button>
		{/if}
		{#if asking}
			<span class="ask" role="alert">Discard your changes?</span>
			<Button variant="ghost" onclick={() => (asking = false)}>Keep editing</Button>
			<Button variant="danger" onclick={discard}>Discard</Button>
		{:else}
			<Button variant="ghost" onclick={requestClose}>{saved && !dirty ? 'Close' : 'Cancel'}</Button>
			<Button variant="primary" icon={Save} loading={saving} disabled={!file || !dirty || !!error?.changed} onclick={save}>Save</Button>
		{/if}
	{/snippet}
</Modal>

<style>
	:global(.modal.env-modal) {
		width: min(860px, calc(100% - 32px));
	}
	.editor {
		display: flex;
		height: min(60vh, 520px);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--bg-subtle);
		overflow: hidden;
	}
	.gutter,
	.text {
		margin: 0;
		padding: 10px 8px;
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		line-height: 1.6;
	}
	.gutter {
		flex: none;
		min-width: 40px;
		overflow: hidden;
		text-align: right;
		color: var(--text-faint, var(--text-muted));
		border-right: 1px solid var(--border);
		user-select: none;
	}
	.text {
		flex: 1;
		min-width: 0;
		border: 0;
		outline: none;
		resize: none;
		background: transparent;
		color: var(--text);
		white-space: pre;
		overflow: auto;
	}
	.small {
		font-size: var(--text-xs);
		margin: 0;
	}
	.ask {
		margin-right: auto;
		font-size: var(--text-sm);
		font-weight: 600;
	}
</style>
