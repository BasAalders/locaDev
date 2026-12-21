<script lang="ts">
	// Bring in a database (M6 design): choose a server's .sql export, check the
	// old address, then Back up · (Fix wp-config.php) · Load · Change address ·
	// Flush, driven by the app's `wp-import` events.
	import { listen } from '@tauri-apps/api/event';
	import { open as pickFile } from '@tauri-apps/plugin-dialog';
	import Check from '@lucide/svelte/icons/check';
	import LoaderCircle from '@lucide/svelte/icons/loader-circle';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
	import X from '@lucide/svelte/icons/x';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import {
		wpBringIn,
		wpImportPreview,
		wpRestore,
		type ImportEvent,
		type ImportPreview,
		type ImportStep,
		type StepState
	} from '$lib/api';
	import { errorMessage } from './sites';
	import { bringInWarnings, importStepLabels, sameAddress } from './wordpress';

	interface Props {
		open: boolean;
		/** The site's name (without .bas). */
		name: string;
		onclose: () => void;
		/** Something changed: the details page reads the site again. */
		onchange: () => void;
	}
	let { open = $bindable(), name, onclose, onchange }: Props = $props();

	let file = $state<string | null>(null);
	let preview = $state<ImportPreview | null>(null);
	let previewing = $state(false);
	let previewError = $state<string | null>(null);
	let old = $state('');
	let fix = $state(true);
	let phase = $state<'choose' | 'running' | 'done' | 'failed'>('choose');
	let runError = $state<string | null>(null);
	let states = $state<Partial<Record<ImportStep, StepState>>>({});
	let restoring = $state(false);
	let restored = $state(false);
	let restoreError = $state<string | null>(null);

	const warnings = $derived(preview ? bringInWarnings(preview) : []);
	const fixShown = $derived(!!preview && preview.address_fixes.length > 0);
	const steps = $derived(
		importStepLabels(fixShown && fix).filter((s) => s.id !== 'change-address' || !preview || !sameAddress(old, preview.new))
	);
	const oldOk = $derived(/^https?:\/\/.+/.test(old.trim()));
	const canBringIn = $derived(!!file && !!preview && oldOk && phase === 'choose');
	// Load ran (or was running): the database was touched, so it can be put back.
	const touched = $derived(states.load !== undefined && states.load !== 'pending');

	function reset() {
		file = null;
		preview = null;
		previewError = null;
		old = '';
		fix = true;
		phase = 'choose';
		runError = null;
		states = {};
		restored = false;
		restoreError = null;
	}

	$effect(() => {
		if (open) reset();
	});

	async function choose() {
		let picked: string | string[] | null;
		try {
			picked = await pickFile({
				multiple: false,
				directory: false,
				title: 'Choose a database export',
				filters: [{ name: 'SQL export', extensions: ['sql'] }]
			});
		} catch (e) {
			previewError = errorMessage(e);
			return;
		}
		if (typeof picked !== 'string') return;
		file = picked;
		preview = null;
		previewError = null;
		previewing = true;
		try {
			const p = await wpImportPreview(name, picked);
			if (file !== picked) return;
			preview = p;
			old = p.old ?? '';
			fix = true;
		} catch (e) {
			if (file === picked) previewError = errorMessage(e);
		} finally {
			if (file === picked) previewing = false;
		}
	}

	async function bringIn() {
		if (!canBringIn || !file) return;
		phase = 'running';
		runError = null;
		states = {};
		const stop = await listen<ImportEvent>('wp-import', (e) => {
			states = { ...states, [e.payload.step]: e.payload.state };
		});
		try {
			await wpBringIn(name, file, old.trim(), fixShown && fix);
			phase = 'done';
		} catch (e) {
			runError = errorMessage(e);
			phase = 'failed';
		} finally {
			stop();
			onchange();
		}
	}

	async function putBack() {
		restoring = true;
		restoreError = null;
		try {
			await wpRestore(name);
			restored = true;
		} catch (e) {
			restoreError = errorMessage(e);
		} finally {
			restoring = false;
			onchange();
		}
	}

	function close() {
		if (phase === 'running' || restoring) return;
		open = false;
		onclose();
	}
</script>

<Modal bind:open title="Bring in a database — {name}.bas" onclose={close} dismissible={phase !== 'running' && !restoring}>
	{#if phase === 'choose'}
		<div class="form">
			<div class="field">
				<span class="field-label" id="bring-file">File</span>
				<div class="file-row">
					<p class="file mono" class:empty={!file} title={file ?? undefined} aria-labelledby="bring-file">{file ?? 'No file chosen'}</p>
					<Button size="sm" variant="secondary" onclick={choose} loading={previewing}>Choose…</Button>
				</div>
				{#if !file}
					<p class="hint">A <code>.sql</code> export of a WordPress database, for example from phpMyAdmin or <code>wp db export</code>. A <code>.gz</code> file must be unpacked first.</p>
				{/if}
			</div>

			{#if previewing}
				<div class="stack-14" aria-label="Reading the file">
					<Skeleton height="36px" /><Skeleton height="20px" /><Skeleton height="44px" />
				</div>
			{:else if previewError}
				<Alert tone="danger" title="This file can't be brought in">{previewError}</Alert>
			{:else if preview}
				<Input
					id="bring-old"
					label="Old address"
					mono
					spellcheck={false}
					autocomplete="off"
					bind:value={old}
					error={old.trim() && !oldOk ? 'Starts with http:// or https://' : null}
					hint={preview.old ? 'Read from the file. Change it if the site used another address.' : 'Not found in the file: type the address the site had.'}
				/>
				<div class="field">
					<span class="field-label">New address</span>
					<p class="mono new">{preview.new}</p>
				</div>
				<ul class="warnings">
					{#each warnings as w (w)}
						<li><TriangleAlert size={14} aria-hidden="true" /><span>{w}</span></li>
					{/each}
				</ul>
				{#if fixShown}
					<label class="check">
						<input type="checkbox" bind:checked={fix} />
						<span>Change it to {preview.new} <span class="muted">(a backup copy is kept)</span></span>
					</label>
				{/if}
				<p class="hint">The site's database is backed up first, into locaDev's backups folder.</p>
			{/if}
		</div>
	{:else}
		<div class="stack-14">
			<ol class="track" aria-label="Steps">
				{#each steps as s, i (s.id)}
					{@const st = states[s.id] ?? 'pending'}
					<li class={['t-' + st]}>
						<span class="n" aria-hidden="true">
							{#if st === 'done'}<Check size={11} strokeWidth={3} />
							{:else if st === 'running'}<LoaderCircle size={12} class="spin" />
							{:else if st === 'failed'}<X size={11} strokeWidth={3} />
							{:else}{i + 1}{/if}
						</span>
						<span class="label">{s.label}</span>
						<span class="word">{st === 'pending' ? '' : st}</span>
					</li>
				{/each}
			</ol>
			{#if phase === 'done'}
				<Alert tone="success" title="The database is in">
					{name}.bas now has the site from {old.trim()}. Turn the site on and open it.
				</Alert>
			{:else if phase === 'failed'}
				{#if restored}
					<Alert tone="info" title="The old database is back">
						{name}.bas has its database{states['fix-config'] === 'done' ? ' and wp-config.php' : ''} as they were before.
					</Alert>
				{:else}
					<Alert tone="danger" title="Bring in stopped">
						<p class="why">{runError}</p>
						{#if touched}
							<p>The database was changed. You can put the old one back{states['fix-config'] === 'done' ? ', with the old wp-config.php' : ''}.</p>
						{:else}
							<p>Nothing was changed.</p>
						{/if}
						{#if restoreError}<p class="why">Putting it back failed: {restoreError}</p>{/if}
					</Alert>
				{/if}
			{/if}
		</div>
	{/if}
	{#snippet footer()}
		{#if phase === 'choose'}
			<Button variant="ghost" onclick={close}>Cancel</Button>
			<Button variant="primary" disabled={!canBringIn} onclick={bringIn}>Bring in</Button>
		{:else if phase === 'running'}
			<Button variant="primary" loading disabled>Bringing in…</Button>
		{:else if phase === 'failed' && touched && !restored}
			<Button variant="ghost" onclick={close} disabled={restoring}>Close</Button>
			<Button variant="danger" loading={restoring} onclick={putBack}>Put the old database back</Button>
		{:else}
			<Button variant="primary" onclick={close}>Done</Button>
		{/if}
	{/snippet}
</Modal>

<style>
	.field {
		min-width: 0;
	}
	.file-row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 8px;
	}
	.file {
		min-width: 0;
		margin: 0;
		padding: 7px 10px;
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--bg-subtle);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.file.empty {
		color: var(--text-faint);
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-sm);
	}
	.new {
		margin: 0;
	}
	.warnings {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 6px;
	}
	.warnings li {
		display: flex;
		gap: 8px;
		align-items: flex-start;
		font-size: var(--text-sm);
	}
	.warnings :global(svg) {
		flex: none;
		margin-top: 3px;
		color: var(--warning);
	}
	.why {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.track {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.track li {
		display: grid;
		grid-template-columns: 18px minmax(0, 1fr) auto;
		align-items: center;
		gap: 10px;
		padding: 4px 2px;
		font-size: var(--text-sm);
		color: var(--text-muted);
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
	.t-running {
		color: var(--text);
		font-weight: var(--weight-medium);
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
</style>
