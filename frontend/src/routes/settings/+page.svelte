<script lang="ts">
	import { onMount } from 'svelte';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { listen } from '@tauri-apps/api/event';
	import Download from '@lucide/svelte/icons/download';
	import Alert from 'family-ui/ui/Alert.svelte';
	import CopyField from 'family-ui/ui/CopyField.svelte';
	import FolderOpen from '@lucide/svelte/icons/folder-open';
	import ScrollText from '@lucide/svelte/icons/scroll-text';
	import { open as pickFolder } from '@tauri-apps/plugin-dialog';
	import {
		checkUpdate,
		getSettings,
		installUpdate,
		openDataFolder,
		openLogsFolder,
		phpSetDefault,
		setProjectsDir,
		setStartWithWindows,
		type SettingsView
	} from '$lib/api';
	import { errorMessage } from '$lib/sites/sites';
	import { groupPorts, portStateText } from '$lib/settings';
	import { ago, update } from '$lib/update';

	let checking = $state(false);
	let installing = $state(false);
	let updateError = $state<string | null>(null);
	let step = $state<string | null>(null);
	let log = $state<string[]>([]);

	async function checkNow() {
		checking = true;
		try {
			update.set(await checkUpdate());
		} catch (e) {
			updateError = errorMessage(e);
		}
		checking = false;
	}

	async function install() {
		installing = true;
		updateError = null;
		log = [];
		try {
			// On success the app restarts on the new version.
			await installUpdate();
		} catch (e) {
			updateError = errorMessage(e);
		}
		installing = false;
	}

	$effect(() => {
		const stops = [
			listen<string>('update-log', (e) => (log = [...log.slice(-400), e.payload])),
			listen<string>('update-state', (e) => (step = e.payload))
		];
		return () => stops.forEach((s) => void s.then((u) => u()));
	});

	let info = $state<SettingsView | null>(null);
	let error = $state<string | null>(null);

	async function load() {
		error = null;
		try {
			info = await getSettings();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	onMount(load);

	const portRows = $derived(info ? groupPorts(info.ports) : []);

	// One error line per card part, cleared by the next try.
	let phpError = $state<string | null>(null);
	let folderError = $state<string | null>(null);
	let startError = $state<string | null>(null);
	let openError = $state<string | null>(null);
	let savingPhp = $state(false);
	let savingFolder = $state(false);
	let savingStart = $state(false);

	async function changePhp(minor: string) {
		if (!info || minor === info.default_php) return;
		savingPhp = true;
		phpError = null;
		try {
			await phpSetDefault(minor);
		} catch (e) {
			phpError = errorMessage(e);
		}
		savingPhp = false;
		await load();
	}

	async function changeFolder() {
		if (!info) return;
		folderError = null;
		const picked = await pickFolder({
			directory: true,
			multiple: false,
			defaultPath: info.projects_dir || undefined,
			title: 'Folder for new projects'
		});
		if (typeof picked !== 'string') return;
		savingFolder = true;
		try {
			await setProjectsDir(picked);
		} catch (e) {
			folderError = errorMessage(e);
		}
		savingFolder = false;
		await load();
	}

	async function changeStart(on: boolean) {
		savingStart = true;
		startError = null;
		try {
			await setStartWithWindows(on);
		} catch (e) {
			startError = errorMessage(e);
		}
		savingStart = false;
		await load();
	}

	async function openFolder(which: 'data' | 'logs') {
		openError = null;
		try {
			await (which === 'data' ? openDataFolder() : openLogsFolder());
		} catch (e) {
			openError = errorMessage(e);
		}
	}
</script>

<div class="page">
	<div class="page-head">
		<div><h1>Settings</h1></div>
	</div>
	{#if error}
		<div class="card">
			<EmptyState icon={CircleX} tone="danger" title="Settings didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !info}
		<div class="card">
			<div class="card-head"><h3>General</h3></div>
			<div class="card-body stack-14"><Skeleton height="20px" /><Skeleton height="20px" /><Skeleton height="20px" /></div>
		</div>
	{:else}
		<div class="card">
			<div class="card-head"><h3>General</h3></div>
			<div class="card-body">
				<div class="setting">
					<div class="label">
						<label for="default-php">Default PHP</label>
						<p class="hint">New sites get this version. Existing sites keep their own.</p>
					</div>
					<div class="control">
						{#if info.installed_php.length}
							<select
								id="default-php"
								class="input"
								value={info.default_php}
								disabled={savingPhp}
								onchange={(e) => changePhp(e.currentTarget.value)}
							>
								{#each info.installed_php as v (v)}
									<option value={v}>PHP {v}</option>
								{/each}
							</select>
						{:else}
							<span class="muted">No PHP installed yet</span>
						{/if}
						<a class="small" href="/php">Install more on the PHP page</a>
					</div>
					{#if phpError}<p class="err">{phpError}</p>{/if}
				</div>

				<div class="setting">
					<div class="label">
						<span>Projects folder</span>
						<p class="hint">Where New site makes projects. It is created if it isn't there.</p>
					</div>
					<div class="control">
						<code class="path" title={info.projects_dir}>{info.projects_dir || '(not set)'}</code>
						<Button size="sm" icon={FolderOpen} loading={savingFolder} onclick={changeFolder}>Change…</Button>
					</div>
					{#if folderError}<p class="err">{folderError}</p>{/if}
				</div>

				<div class="setting">
					<div class="label">
						<label for="start-with-windows">Start with Windows</label>
						<p class="hint">Starts in the tray, without opening the window.</p>
					</div>
					<div class="control">
						<label class="switch-label">
							<input
								id="start-with-windows"
								type="checkbox"
								class="switch"
								role="switch"
								checked={info.start_with_windows}
								disabled={savingStart || info.start_with_windows_error !== null}
								onchange={(e) => changeStart(e.currentTarget.checked)}
							/>
							{savingStart ? 'Saving…' : info.start_with_windows ? 'On' : 'Off'}
						</label>
					</div>
					{#if info.start_with_windows_error}<p class="err">{info.start_with_windows_error}</p>{/if}
					{#if startError}<p class="err">{startError}</p>{/if}
				</div>
			</div>
		</div>
	{/if}

	<div class="card">
		<div class="card-head"><h3>Updates</h3></div>
		<div class="card-body stack-14">
			{#if !$update}
				<p class="muted">Checking for a new version…</p>
			{:else}
				<dl class="fi-kv">
					<dt>This version</dt>
					<dd>{$update.current} <span class="faint">({$update.commit})</span></dd>
					<dt>Last check</dt>
					<dd>{ago($update.last_check)}</dd>
				</dl>
				{#if $update.error}
					<p class="err">{$update.error}</p>
				{/if}
				{#if $update.missing.length}
					<Alert tone="warning" title="Build tools missing">
						<p>locaDev builds its updates on this PC. Install these in PowerShell, then restart locaDev:</p>
						{#each $update.missing as m (m.name)}
							<CopyField label={m.name} text={m.winget} />
						{/each}
					</Alert>
				{/if}
				{#if $update.available}
					<div>
						<p><b>New version available: {$update.available.version}</b></p>
						<pre class="notes">{$update.available.notes}</pre>
					</div>
				{:else if !$update.error}
					<p class="muted">You have the newest version.</p>
				{/if}
				<div class="row">
					<Button size="sm" icon={RefreshCw} loading={checking} onclick={checkNow}>Check now</Button>
					{#if $update.available}
						<Button size="sm" variant="primary" icon={Download} loading={installing} disabled={$update.missing.length > 0} onclick={install}>Update</Button>
					{/if}
				</div>
				{#if updateError}
					<Alert tone="danger" title="The update did not finish">{updateError}</Alert>
				{/if}
				{#if installing || log.length}
					<p class="hint">
						{step === 'swapping' ? 'Putting the new version in place…' : step === 'restarting' ? 'Restarting…' : 'Building. Your sites keep running; this takes a few minutes.'}
					</p>
					<pre class="log" aria-live="polite">{log.join('\n')}</pre>
				{/if}
			{/if}
		</div>
	</div>
{#if info}
		<div class="card">
			<div class="card-head"><h3>Ports</h3></div>
			{#if portRows.length}
				<div class="table-wrap">
					<table class="table">
						<thead><tr><th>Port</th><th>For</th><th>Now</th></tr></thead>
						<tbody>
							{#each portRows as r (r.what + r.text)}
								<tr>
									<td class="mono">{r.text}</td>
									<td>{r.what}</td>
									<td>
										<span class="state state-{r.state}">{portStateText(r)}</span>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{:else}
				<div class="card-body"><p class="muted">No ports to show.</p></div>
			{/if}
			<div class="card-body">
				<p class="hint">Share uses 47900–47999, the first free one. Ports can't be changed.</p>
			</div>
		</div>

		<div class="card">
			<div class="card-head"><h3>Folders</h3></div>
			<div class="card-body stack-14">
				<dl class="fi-kv">
					<dt>Data folder</dt>
					<dd><code class="path">{info.data_dir}</code></dd>
					<dt>Logs</dt>
					<dd><code class="path">{info.logs_dir}</code></dd>
				</dl>
				<div class="row">
					<Button size="sm" icon={FolderOpen} onclick={() => openFolder('data')}>Open data folder</Button>
					<Button size="sm" icon={ScrollText} onclick={() => openFolder('logs')}>Open logs folder</Button>
				</div>
				{#if openError}<p class="err">{openError}</p>{/if}
			</div>
		</div>

		<div class="card">
			<div class="card-head"><h3>About</h3></div>
			<div class="card-body">
				<dl class="fi-kv">
					<dt>Version</dt>
					<dd>{info.version} <span class="faint">({info.commit})</span></dd>
				</dl>
			</div>
		</div>
	{/if}
</div>

<style>
	.setting {
		display: grid;
		grid-template-columns: minmax(180px, 260px) 1fr;
		gap: 6px 24px;
		align-items: center;
		padding: 14px 0;
		border-top: 1px solid var(--border);
	}
	.setting:first-child {
		border-top: 0;
		padding-top: 0;
	}
	.setting:last-child {
		padding-bottom: 0;
	}
	.setting .label > :first-child {
		font-weight: 600;
	}
	.setting .hint {
		margin: 2px 0 0;
	}
	.setting .err {
		grid-column: 2;
		margin: 0;
	}
	.control {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
		min-width: 0;
	}
	.control select {
		width: auto;
		min-width: 140px;
	}
	.path {
		font-family: var(--font-mono);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}
	.switch-label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: var(--text-sm);
	}
	.mono {
		font-family: var(--font-mono);
		white-space: nowrap;
	}
	.state-ours {
		color: var(--success-text);
	}
	.state-taken {
		color: var(--danger-text);
		font-weight: 600;
	}
	.state-free {
		color: var(--text-muted);
	}
	@media (max-width: 760px) {
		.setting {
			grid-template-columns: 1fr;
		}
		.setting .err {
			grid-column: 1;
		}
	}
	.notes,
	.log {
		margin: 6px 0 0;
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		white-space: pre-wrap;
		color: var(--text-muted);
	}
	.log {
		max-height: 280px;
		overflow: auto;
		background: var(--bg-input);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		padding: 10px;
	}
</style>
