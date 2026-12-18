<script lang="ts">
	// Edit one cell: its full value in a text area, and NULL for nullable columns.
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import type { Cell, Column } from '$lib/api';

	interface Props {
		/** The cell being edited; null closes the modal. */
		edit: { column: Column; cell: Cell } | null;
		saving: boolean;
		error: string | null;
		onsave: (value: string | null) => void;
		onclose: () => void;
	}
	let { edit, saving, error, onsave, onclose }: Props = $props();

	let text = $state('');
	let isNull = $state(false);

	$effect(() => {
		if (edit) {
			isNull = edit.cell.kind === 'null';
			text = edit.cell.kind === 'text' ? edit.cell.value : '';
		}
	});
</script>

<Modal open={!!edit} title="Edit {edit?.column.name ?? ''}" {onclose}>
	{#if edit}
		<form
			id="cell-form"
			class="form"
			onsubmit={(e) => {
				e.preventDefault();
				onsave(isNull ? null : text);
			}}
		>
			<div class="field">
				<div class="field-label-row">
					<label class="field-label" for="cell-value">Value</label>
					<span class="hint mono">{edit.column.column_type}</span>
				</div>
				<textarea id="cell-value" class="input value" rows="6" bind:value={text} disabled={isNull}></textarea>
			</div>
			{#if edit.column.nullable}
				<label class="check">
					<input type="checkbox" bind:checked={isNull} />
					<span>NULL <span class="muted">(no value)</span></span>
				</label>
			{/if}
			{#if error}
				<Alert tone="danger" title="Not saved">{error}</Alert>
			{/if}
		</form>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={onclose}>Cancel</Button>
		<Button variant="primary" type="submit" form="cell-form" loading={saving}>Save</Button>
	{/snippet}
</Modal>

<style>
	.value {
		height: auto;
		min-height: 120px;
		padding-top: 8px;
		padding-bottom: 8px;
		resize: vertical;
		font-family: var(--font-mono);
		font-size: var(--text-sm);
		line-height: 1.5;
	}
	.mono {
		font-family: var(--font-mono);
	}
	.muted {
		color: var(--text-muted);
	}
</style>
