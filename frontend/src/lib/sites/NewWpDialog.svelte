<script lang="ts">
	// New WordPress site (M6 design): a name, a PHP version, the site's title
	// and its admin. Create starts the job and goes to /new, which shows its
	// progress and, at the end, the admin password once.
	import { goto } from '$app/navigation';
	import Button from 'family-ui/ui/Button.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { createNewWordPress, newSiteOptions, newWpCheck, type NewSiteChoices, type Target } from '$lib/api';
	import { errorMessage } from './sites';
	import { wpDefaults } from './wordpress';

	interface Props {
		open: boolean;
		onclose: () => void;
	}
	let { open = $bindable(), onclose }: Props = $props();

	let choices = $state<NewSiteChoices | null>(null);
	let loadError = $state<string | null>(null);
	let name = $state('');
	let php = $state('');
	let title = $state('');
	let adminUser = $state('admin');
	let adminEmail = $state('');
	// Until the owner types in them, title and email follow the name.
	let titleTouched = $state(false);
	let emailTouched = $state(false);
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
				php = choices.php_versions.includes(choices.default_php) ? choices.default_php : (choices.php_versions[0] ?? '');
			}
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	$effect(() => {
		if (open) void loadChoices();
	});

	$effect(() => {
		const d = wpDefaults(target?.name ?? name);
		if (!titleTouched) title = d.title;
		if (!emailTouched) adminEmail = name.trim() ? d.admin_email : '';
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
				const t = await newWpCheck(wanted);
				if (n === asked) target = t;
			} catch (e) {
				if (n === asked) nameError = errorMessage(e);
			} finally {
				if (n === asked) checking = false;
			}
		}, 300);
		return () => clearTimeout(timer);
	});

	const canCreate = $derived(
		!!target && !!php && !!title.trim() && !!adminUser.trim() && !!adminEmail.trim() && !checking && !creating
	);

	async function create(e: SubmitEvent) {
		e.preventDefault();
		if (!target || !canCreate) return;
		creating = true;
		createError = null;
		try {
			await createNewWordPress({
				name: target.name,
				php,
				title: title.trim(),
				admin_user: adminUser.trim(),
				admin_email: adminEmail.trim()
			});
			open = false;
			name = '';
			titleTouched = emailTouched = false;
			await goto('/new');
		} catch (err) {
			createError = errorMessage(err);
		} finally {
			creating = false;
		}
	}
</script>

<Modal bind:open title="New WordPress site" {onclose}>
	{#if loadError}
		<p class="hint error" role="alert">{loadError}</p>
		<Button size="sm" onclick={loadChoices}>Try again</Button>
	{:else if !choices}
		<div class="stack-14" aria-label="Loading the choices">
			<Skeleton height="36px" /><Skeleton height="36px" /><Skeleton height="36px" /><Skeleton height="36px" />
		</div>
	{:else if choices.php_versions.length === 0}
		<p>locaDev has no PHP to make a site with yet. Run Setup from the Sites page first.</p>
	{:else if choices.needs_setup_wp}
		<p>{choices.needs_setup_wp}</p>
	{:else}
		<form id="new-wp-form" class="form" onsubmit={create}>
			<div class="pair">
				<Input
					id="new-wp-name"
					label="Name"
					mono
					autocomplete="off"
					spellcheck={false}
					bind:value={name}
					error={nameError}
					hint={target ? `${target.url} in ${target.folder}` : checking ? 'Checking…' : 'Becomes the folder and https://<name>.bas'}
				/>
				<div class="field">
					<label class="field-label" for="new-wp-php">PHP version</label>
					<select id="new-wp-php" class="input" bind:value={php}>
						{#each choices.php_versions as v (v)}<option value={v}>{v}</option>{/each}
					</select>
				</div>
			</div>

			<Input id="new-wp-title" label="Site title" autocomplete="off" bind:value={title} oninput={() => (titleTouched = true)} />

			<div class="pair">
				<Input id="new-wp-user" label="Admin user" mono autocomplete="off" spellcheck={false} bind:value={adminUser} />
				<Input
					id="new-wp-email"
					label="Admin email"
					type="email"
					autocomplete="off"
					spellcheck={false}
					bind:value={adminEmail}
					oninput={() => (emailTouched = true)}
				/>
			</div>

			<p class="hint">
				locaDev downloads WordPress, makes the database <code>{target?.database ?? 'name'}</code> and installs it. The admin
				password is made for you and shown once at the end. Mail from WordPress goes to the Mail page. The site is added off.
			</p>
			{#if createError}<p class="hint error" role="alert">{createError}</p>{/if}
		</form>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
		{#if choices && !loadError && choices.php_versions.length && !choices.needs_setup_wp}
			<Button variant="primary" type="submit" form="new-wp-form" loading={creating} disabled={!canCreate}>Create</Button>
		{/if}
	{/snippet}
</Modal>

<style>
	.error {
		color: var(--danger);
	}
	.pair {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 12px;
		align-items: start;
	}
	@media (max-width: 560px) {
		.pair {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
