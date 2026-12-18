<script lang="ts">
	import FileText from '@lucide/svelte/icons/file-text';
	import RotateCw from '@lucide/svelte/icons/rotate-cw';
	import Save from '@lucide/svelte/icons/save';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { phpExtensionSet, phpIni, phpIniEdit, phpIniSet, phpRestart, type IniView, type PhpVersion } from '$lib/api';
	import { secondsOk, sizeOk } from '$lib/php';
	import { errorMessage } from '$lib/sites/sites';

	interface Props {
		versions: PhpVersion[];
	}
	let { versions }: Props = $props();

	const ordered = $derived([...versions.filter((v) => v.default), ...versions.filter((v) => !v.default)]);
	let minor = $state('');
	let view = $state<IniView | null>(null);
	let loadError = $state<string | null>(null);
	let refused = $state<string | null>(null);
	let memory = $state('');
	let upload = $state('');
	let seconds = $state('');
	let saving = $state(false);
	let restarting = $state(false);
	/** Extension being switched right now. */
	let toggling = $state<string | null>(null);

	$effect(() => {
		if (!ordered.some((v) => v.minor === minor)) minor = ordered[0]?.minor ?? '';
	});

	async function load(m: string) {
		if (!m) return;
		loadError = null;
		try {
			const v = await phpIni(m);
			if (m !== minor) return;
			view = v;
			memory = v.settings.memory_limit;
			upload = v.settings.upload_size;
			seconds = v.settings.max_execution_time;
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	$effect(() => {
		view = null;
		refused = null;
		void load(minor);
	});

	const memoryError = $derived(sizeOk(memory, true) ? null : 'A number with K, M or G, or -1 for no limit');
	const uploadError = $derived(sizeOk(upload, false) ? null : 'A number with K, M or G');
	const secondsError = $derived(secondsOk(seconds) ? null : 'A number of seconds');
	const changed = $derived(
		!!view &&
			(memory !== view.settings.memory_limit || upload !== view.settings.upload_size || seconds !== view.settings.max_execution_time)
	);

	async function save() {
		saving = true;
		refused = null;
		try {
			await phpIniSet(minor, { memory_limit: memory, upload_size: upload, max_execution_time: seconds });
			toast('ok', `Saved PHP ${minor}'s settings`, view?.running ? 'PHP restarted with them.' : undefined);
			await load(minor);
		} catch (e) {
			refused = errorMessage(e);
		}
		saving = false;
	}

	async function toggle(name: string, on: boolean) {
		toggling = name;
		refused = null;
		try {
			await phpExtensionSet(minor, name, on);
		} catch (e) {
			refused = errorMessage(e);
		}
		toggling = null;
		await load(minor);
	}

	async function restart() {
		restarting = true;
		try {
			await phpRestart(minor);
			toast('ok', `PHP ${minor} restarted`);
		} catch (e) {
			toast('bad', `PHP ${minor} did not restart`, errorMessage(e));
		}
		restarting = false;
	}

	async function edit() {
		try {
			await phpIniEdit(minor);
		} catch (e) {
			toast('bad', 'php.ini did not open', errorMessage(e));
		}
	}
</script>

<div class="card">
	<div class="card-head ini-head">
		<h3>Settings</h3>
		<select class="input ini-pick" aria-label="PHP version" bind:value={minor}>
			{#each ordered as v (v.minor)}<option value={v.minor}>PHP {v.minor}{v.default ? ' (default)' : ''}</option>{/each}
		</select>
	</div>
	<div class="card-body stack-14">
		{#if loadError}
			<Alert tone="danger" title="php.ini didn't load">{loadError}</Alert>
		{:else if !view}
			<Skeleton height="64px" /><Skeleton height="120px" />
		{:else}
			{#if refused}
				<Alert tone="danger" title="PHP refused the change">{refused}</Alert>
			{/if}
			<form
				class="limits"
				onsubmit={(e) => {
					e.preventDefault();
					void save();
				}}
			>
				<Input id="ini-memory" label="Memory limit" mono bind:value={memory} error={memoryError} hint="512M, 1G or -1" />
				<Input id="ini-upload" label="Upload size" mono bind:value={upload} error={uploadError} hint="Also sets post_max_size" />
				<Input id="ini-seconds" label="Max execution time" mono bind:value={seconds} error={secondsError} hint="Seconds; 0 for no limit" />
				<div class="limits-save">
					<Button size="sm" variant="primary" icon={Save} type="submit" loading={saving} disabled={!changed || !!memoryError || !!uploadError || !!secondsError}>Save</Button>
				</div>
			</form>

			<div>
				<h4 class="sub">Extensions</h4>
				{#if view.extensions.length === 0}
					<p class="muted small">No extensions found in this PHP's ext folder.</p>
				{:else}
					<ul class="exts">
						{#each view.extensions as x (x.name)}
							<li>
								<label class="ext">
									<input
										type="checkbox"
										class="switch"
										role="switch"
										checked={x.on}
										disabled={toggling !== null}
										onchange={(e) => toggle(x.name, e.currentTarget.checked)}
									/>
									<span class="mono">{x.name}</span>
									{#if toggling === x.name}<span class="faint small">Checking…</span>{/if}
								</label>
							</li>
						{/each}
					</ul>
				{/if}
			</div>

			<div class="row ini-foot">
				<Button size="sm" variant="secondary" icon={FileText} onclick={edit}>Edit php.ini</Button>
				{#if view.running}
					<Button size="sm" variant="ghost" icon={RotateCw} loading={restarting} onclick={restart}>Restart PHP {minor}</Button>
					<span class="faint small">Restart after editing php.ini by hand.</span>
				{/if}
			</div>
			<p class="faint small mono path" title={view.path}>{view.path}</p>
		{/if}
	</div>
</div>

<style>
	.ini-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	.ini-pick {
		width: auto;
		min-width: 180px;
	}
	.limits {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr)) auto;
		gap: 12px;
		align-items: start;
	}
	.limits-save {
		padding-top: 29px;
	}
	.sub {
		margin: 0 0 8px;
		font-size: var(--text-sm);
		font-weight: 600;
	}
	.exts {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
		gap: 6px 16px;
	}
	.ext {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 4px 0;
		cursor: pointer;
	}
	.path {
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	@media (max-width: 760px) {
		.limits {
			grid-template-columns: 1fr;
		}
		.limits-save {
			padding-top: 0;
		}
	}
</style>
