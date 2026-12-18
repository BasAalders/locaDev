<script lang="ts">
	// New Laravel site: the owner's choices (design §6.5). Create starts the job
	// and goes to /new, which shows its progress.
	import { goto } from '$app/navigation';
	import Button from 'family-ui/ui/Button.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import {
		createNewSite,
		newSiteCheck,
		newSiteOptions,
		type Kit,
		type NewSiteChoices,
		type Target,
		type Tests
	} from '$lib/api';
	import { errorMessage } from './sites';

	interface Props {
		open: boolean;
		onclose: () => void;
	}
	let { open = $bindable(), onclose }: Props = $props();

	const KITS: { id: Kit; label: string }[] = [
		{ id: 'none', label: 'None' },
		{ id: 'react', label: 'React' },
		{ id: 'vue', label: 'Vue' },
		{ id: 'svelte', label: 'Svelte' },
		{ id: 'livewire', label: 'Livewire' }
	];
	const TESTS: { id: Tests; label: string }[] = [
		{ id: 'pest', label: 'Pest' },
		{ id: 'phpunit', label: 'PHPUnit' }
	];

	let choices = $state<NewSiteChoices | null>(null);
	let loadError = $state<string | null>(null);
	let name = $state('');
	let php = $state('');
	let kit = $state<Kit>('none');
	let tests = $state<Tests>('pest');
	let scout = $state(false);
	let target = $state<Target | null>(null);
	let nameError = $state<string | null>(null);
	let checking = $state(false);
	let creating = $state(false);
	let createError = $state<string | null>(null);

	async function loadChoices() {
		loadError = null;
		try {
			choices = await newSiteOptions();
			if (!choices.php_versions.includes(php)) {
				php = choices.php_versions.includes(choices.default_php)
					? choices.default_php
					: (choices.php_versions[0] ?? '');
			}
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	$effect(() => {
		if (open) void loadChoices();
	});

	// The name is checked 300 ms after typing stops; an older answer is ignored.
	let asked = 0;
	$effect(() => {
		const wanted = name.trim();
		target = null;
		nameError = null;
		if (!wanted) return;
		checking = true;
		const n = ++asked;
		const timer = setTimeout(async () => {
			try {
				const t = await newSiteCheck(wanted);
				if (n === asked) target = t;
			} catch (e) {
				if (n === asked) nameError = errorMessage(e);
			} finally {
				if (n === asked) checking = false;
			}
		}, 300);
		return () => clearTimeout(timer);
	});

	const canCreate = $derived(!!target && !!php && !checking && !creating);

	async function create(e: SubmitEvent) {
		e.preventDefault();
		if (!target || !canCreate) return;
		creating = true;
		createError = null;
		try {
			await createNewSite({ name: target.name, php, kit, tests, scout });
			open = false;
			name = '';
			await goto('/new');
		} catch (err) {
			createError = errorMessage(err);
		} finally {
			creating = false;
		}
	}

	function onKey(e: KeyboardEvent, list: { id: string }[], current: string, set: (id: string) => void) {
		const i = list.findIndex((x) => x.id === current);
		const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
		if (!step) return;
		e.preventDefault();
		const next = list[(i + step + list.length) % list.length]!;
		set(next.id);
		const group = (e.currentTarget as HTMLElement).closest('[role=radiogroup]');
		group?.querySelector<HTMLElement>(`[data-id="${next.id}"]`)?.focus();
	}
</script>

<Modal bind:open title="New Laravel site" {onclose}>
	{#if loadError}
		<p class="hint error">{loadError}</p>
		<Button size="sm" onclick={loadChoices}>Try again</Button>
	{:else if !choices}
		<div class="stack-14" aria-label="Loading the choices">
			<Skeleton height="36px" /><Skeleton height="36px" /><Skeleton height="28px" />
		</div>
	{:else if choices.php_versions.length === 0}
		<p>locaDev has no PHP to make a site with yet. Run Setup from the Sites page first.</p>
	{:else if choices.needs_setup}
		<p>{choices.needs_setup}</p>
	{:else}
		<form id="new-site-form" class="form" onsubmit={create}>
			<Input
				id="new-site-name"
				label="Name"
				mono
				autocomplete="off"
				spellcheck={false}
				bind:value={name}
				error={nameError}
				hint={target
					? `${target.url} in ${target.folder}`
					: checking
						? 'Checking…'
						: `Becomes the folder in ${choices.projects_dir} and https://<name>.bas`}
			/>

			<div class="field">
				<label class="field-label" for="new-site-php">PHP version</label>
				<select id="new-site-php" class="input" bind:value={php}>
					{#each choices.php_versions as v (v)}<option value={v}>{v}</option>{/each}
				</select>
			</div>

			<div class="field">
				<span class="field-label" id="new-site-kit">Starter kit</span>
				<div class="seg" role="radiogroup" aria-labelledby="new-site-kit">
					{#each KITS as k (k.id)}
						<button
							type="button"
							role="radio"
							data-id={k.id}
							aria-checked={kit === k.id}
							tabindex={kit === k.id ? 0 : -1}
							onclick={() => (kit = k.id)}
							onkeydown={(e) => onKey(e, KITS, kit, (id) => (kit = id as Kit))}>{k.label}</button
						>
					{/each}
				</div>
				<p class="hint">
					{kit === 'none' ? 'A plain Laravel app.' : 'Laravel’s official kit, with login and registration.'}
				</p>
			</div>

			<div class="field">
				<span class="field-label" id="new-site-tests">Tests</span>
				<div class="seg" role="radiogroup" aria-labelledby="new-site-tests">
					{#each TESTS as t (t.id)}
						<button
							type="button"
							role="radio"
							data-id={t.id}
							aria-checked={tests === t.id}
							tabindex={tests === t.id ? 0 : -1}
							onclick={() => (tests = t.id)}
							onkeydown={(e) => onKey(e, TESTS, tests, (id) => (tests = id as Tests))}>{t.label}</button
						>
					{/each}
				</div>
			</div>

			<label class="check">
				<input type="checkbox" bind:checked={scout} />
				<span>Search with Meilisearch <span class="muted">(adds Laravel Scout)</span></span>
			</label>

			<p class="hint">
				The site gets a MariaDB database and Mailpit for mail, and is added off. Windows asks once for permission to
				add its name.
			</p>
			{#if createError}<p class="hint error" role="alert">{createError}</p>{/if}
		</form>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
		<Button variant="primary" type="submit" form="new-site-form" loading={creating} disabled={!canCreate}>Create</Button>
	{/snippet}
</Modal>

<style>
	.error {
		color: var(--danger);
	}
</style>
