<script lang="ts">
	// New Node app (M6 design): a name and a framework. Create starts the job
	// and goes to /new, which shows its progress.
	import { goto } from '$app/navigation';
	import Button from 'family-ui/ui/Button.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import { createNewNodeApp, newNodeCheck, type NodeTemplate, type Target } from '$lib/api';
	import { NODE_TEMPLATES } from './newsite';
	import { errorMessage } from './sites';

	interface Props {
		open: boolean;
		onclose: () => void;
	}
	let { open = $bindable(), onclose }: Props = $props();

	let name = $state('');
	let template = $state<NodeTemplate>('next');
	let target = $state<Target | null>(null);
	let nameError = $state<string | null>(null);
	let checking = $state(false);
	let creating = $state(false);
	let createError = $state<string | null>(null);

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
				const t = await newNodeCheck(wanted);
				if (n === asked) target = t;
			} catch (e) {
				if (n === asked) nameError = errorMessage(e);
			} finally {
				if (n === asked) checking = false;
			}
		}, 300);
		return () => clearTimeout(timer);
	});

	const canCreate = $derived(!!target && !checking && !creating);

	async function create(e: SubmitEvent) {
		e.preventDefault();
		if (!target || !canCreate) return;
		creating = true;
		createError = null;
		try {
			await createNewNodeApp({ name: target.name, template });
			open = false;
			name = '';
			await goto('/new');
		} catch (err) {
			createError = errorMessage(err);
		} finally {
			creating = false;
		}
	}

	function onKey(e: KeyboardEvent) {
		const i = NODE_TEMPLATES.findIndex((x) => x.value === template);
		const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
		if (!step) return;
		e.preventDefault();
		const next = NODE_TEMPLATES[(i + step + NODE_TEMPLATES.length) % NODE_TEMPLATES.length]!;
		template = next.value;
		const group = (e.currentTarget as HTMLElement).closest('[role=radiogroup]');
		group?.querySelector<HTMLElement>(`[data-id="${next.value}"]`)?.focus();
	}
</script>

<Modal bind:open title="New Node app" {onclose}>
	<form id="new-node-form" class="form" onsubmit={create}>
		<Input
			id="new-node-name"
			label="Name"
			mono
			autocomplete="off"
			spellcheck={false}
			bind:value={name}
			error={nameError}
			hint={target ? `${target.url} in ${target.folder}` : checking ? 'Checking…' : 'Becomes the folder and https://<name>.bas'}
		/>

		<div class="field">
			<span class="field-label" id="new-node-fw">Framework</span>
			<div class="seg wrap" role="radiogroup" aria-labelledby="new-node-fw">
				{#each NODE_TEMPLATES as t (t.value)}
					<button
						type="button"
						role="radio"
						data-id={t.value}
						aria-checked={template === t.value}
						tabindex={template === t.value ? 0 : -1}
						onclick={() => (template = t.value)}
						onkeydown={onKey}>{t.label}</button
					>
				{/each}
			</div>
			<p class="hint">Made with the framework's own create command, in TypeScript, with its defaults.</p>
		</div>

		<p class="hint">
			locaDev runs <code>npm run dev</code> when the site is on and serves it at its .bas address. The site is added off.
			Windows asks once for permission to add its name.
		</p>
		{#if createError}<p class="hint error" role="alert">{createError}</p>{/if}
	</form>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
		<Button variant="primary" type="submit" form="new-node-form" loading={creating} disabled={!canCreate}>Create</Button>
	{/snippet}
</Modal>

<style>
	.error {
		color: var(--danger);
	}
	.wrap {
		flex-wrap: wrap;
	}
</style>
