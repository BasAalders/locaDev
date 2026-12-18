<script lang="ts">
	// Add a row: per column, its default, a value, or NULL. Binary columns get their default.
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import type { Column } from '$lib/api';
	import { insertValues, type FieldMode } from '$lib/databases';

	interface Props {
		open: boolean;
		table: string;
		columns: Column[];
		saving: boolean;
		error: string | null;
		onsave: (values: [string, string | null][]) => void;
		onclose: () => void;
	}
	let { open, table, columns, saving, error, onsave, onclose }: Props = $props();

	let fields = $state<Record<string, { mode: FieldMode; text: string }>>({});
	const settable = $derived(columns.filter((c) => !c.binary));

	$effect(() => {
		if (open) {
			// Columns that fill themselves start at Default; the rest need a value.
			fields = Object.fromEntries(
				settable.map((c) => [c.name, { mode: c.auto_increment || c.has_default ? 'default' : 'value', text: '' }])
			);
		}
	});

	function modes(c: Column): { id: FieldMode; label: string }[] {
		const m: { id: FieldMode; label: string }[] = [
			{ id: 'default', label: c.auto_increment ? 'Automatic' : 'Default' },
			{ id: 'value', label: 'Value' }
		];
		if (c.nullable) m.push({ id: 'null', label: 'NULL' });
		return m;
	}
</script>

<Modal open={open} title="Add a row to {table}" {onclose}>
	{#if open}
		<form
			id="add-row-form"
			class="form"
			onsubmit={(e) => {
				e.preventDefault();
				onsave(insertValues(fields));
			}}
		>
			{#if error}
				<!-- Above the fields: a long form scrolls, and the error must be seen. -->
				<Alert tone="danger" title="Not added">{error}</Alert>
			{/if}
			<div class="form fields">
				{#each settable as c, i (c.name)}
					{@const f = fields[c.name]}
					{#if f}
						<div class="field">
							<div class="field-label-row">
								<span class="field-label" id="add-label-{i}">{c.name}</span>
								<span class="hint mono">{c.column_type}{c.has_default || c.auto_increment ? '' : ', no default'}</span>
							</div>
							<div class="line">
								<div class="seg" role="radiogroup" aria-labelledby="add-label-{i}">
									{#each modes(c) as m (m.id)}
										<button type="button" role="radio" aria-checked={f.mode === m.id} onclick={() => (f.mode = m.id)}>
											{m.label}
										</button>
									{/each}
								</div>
								{#if f.mode === 'value'}
									<input class="input" aria-labelledby="add-label-{i}" bind:value={f.text} />
								{/if}
							</div>
						</div>
					{/if}
				{/each}
				{#if columns.some((c) => c.binary)}
					<p class="hint">Binary columns get their default: they can't be set here.</p>
				{/if}
			</div>
		</form>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={onclose}>Cancel</Button>
		<Button variant="primary" type="submit" form="add-row-form" loading={saving}>Add row</Button>
	{/snippet}
</Modal>

<style>
	.fields {
		gap: var(--space-4);
		max-height: 60vh;
		overflow-y: auto;
		padding-right: 4px;
	}
	.line {
		display: flex;
		gap: var(--space-2);
		align-items: center;
	}
	.line .input {
		flex: 1;
		min-width: 0;
	}
	.mono {
		font-family: var(--font-mono);
	}
</style>
