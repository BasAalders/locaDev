<script lang="ts">
	// One page of a table's rows. Headers sort; clicking an editable cell turns
	// it into a text box: Enter saves, Shift+Enter is a new line, Escape or
	// clicking away cancels.
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import type { RowsPage, SortDir } from '$lib/api';
	import { cellText, editable, editKey, editResult, startEdit, type CellEdit } from '$lib/databases';

	interface Props {
		/** Where `page` came from; writes go there. */
		db: string;
		table: string;
		page: RowsPage;
		sort: [string, SortDir] | null;
		onsort: (column: string) => void;
		/** Writes one cell; resolves to an error message, or null when saved. */
		onsave: (edit: CellEdit, value: string | null) => Promise<string | null>;
		ondelete: (row: number) => void;
	}
	let { db, table, page, sort, onsort, onsave, ondelete }: Props = $props();

	const writable = $derived(page.read_only === null);

	/** The open cell: where it is on screen, and the row it belongs to, taken when clicked. */
	let open = $state<{ r: number; c: number; edit: CellEdit } | null>(null);
	let text = $state('');
	let typed = $state(false);
	let saving = $state(false);
	let error = $state<string | null>(null);

	// New rows on screen (a page, a sort, a reload): the open cell no longer sits there.
	$effect(() => {
		void page;
		open = null;
	});

	function begin(r: number, c: number) {
		const edit = startEdit(db, table, page.info, page.rows[r]!, c);
		open = { r, c, edit };
		text = edit.text;
		typed = false;
		error = null;
	}

	function cancel() {
		if (!saving) open = null;
	}

	async function save(value: string | null) {
		if (!open || saving) return;
		const edit = open.edit;
		if (value !== null) {
			const change = editResult(edit, value, typed);
			if (!change) return cancel();
			value = change.value;
		} else if (edit.wasNull) {
			return cancel();
		}
		saving = true;
		error = null;
		const failed = await onsave(edit, value);
		saving = false;
		if (failed) error = failed;
		else open = null;
	}

	function onkey(e: KeyboardEvent) {
		const action = editKey(e);
		if (!action) return;
		e.preventDefault();
		if (action === 'save') void save(text);
		else cancel();
	}

	function focusEnd(el: HTMLTextAreaElement) {
		el.focus();
		el.setSelectionRange(el.value.length, el.value.length);
	}

	const lines = (t: string) => Math.min(6, Math.max(1, t.split('\n').length));

	function ariaSort(name: string): 'ascending' | 'descending' | 'none' {
		if (sort?.[0] !== name) return 'none';
		return sort[1] === 'Asc' ? 'ascending' : 'descending';
	}
</script>

<div class="table-wrap grid-wrap">
	<table class="table grid">
		<thead>
			<tr>
				<!-- First, so it stays in view on a wide table. -->
				{#if writable}<th class="actions"><span class="sr-only">Delete</span></th>{/if}
				{#each page.info.columns as c (c.name)}
					<th aria-sort={ariaSort(c.name)} title={c.column_type}>
						<button type="button" class="sort" onclick={() => onsort(c.name)}>
							<span>{c.name}</span>
							{#if sort?.[0] === c.name}
								{#if sort[1] === 'Asc'}<ArrowUp size={12} />{:else}<ArrowDown size={12} />{/if}
							{/if}
						</button>
					</th>
				{/each}
			</tr>
		</thead>
		<tbody>
			{#each page.rows as row, r (r)}
				<tr>
					{#if writable}
						<td class="actions">
							<button type="button" class="del" aria-label="Delete this row" title="Delete this row" onclick={() => ondelete(r)}>
								<Trash2 size={14} />
							</button>
						</td>
					{/if}
					{#each row as cell, ci (ci)}
						{@const col = page.info.columns[ci]!}
						<td class:null={cell.kind === 'null'} class:binary={cell.kind === 'binary'} class:editing={open?.r === r && open?.c === ci}>
							{#if open && open.r === r && open.c === ci}
								<div class="editbox">
									<textarea
										class="box"
										aria-label="Edit {col.name}. Enter saves, Escape cancels."
										rows={lines(text)}
										placeholder={open.edit.wasNull ? 'NULL' : ''}
										readonly={saving}
										bind:value={text}
										oninput={() => (typed = true)}
										onkeydown={onkey}
										onblur={cancel}
										use:focusEnd
									></textarea>
									{#if open.edit.nullable}
										<button
											type="button"
											class="null-btn"
											title="Set to NULL (no value)"
											disabled={saving}
											onmousedown={(e) => e.preventDefault()}
											onclick={() => void save(null)}>NULL</button
										>
									{/if}
								</div>
								{#if error}<p class="err" role="alert">{error}</p>{/if}
							{:else if editable(page.info, page.read_only, col)}
								<button type="button" class="cell" title="Edit {col.name}" onclick={() => begin(r, ci)}>
									{cellText(cell, 80)}
								</button>
							{:else}
								<span class="cell">{cellText(cell, 80)}</span>
							{/if}
						</td>
					{/each}
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.grid-wrap {
		max-height: calc(100vh - 300px);
		min-height: 160px;
		overflow: auto;
	}
	.grid th {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--bg-elevated);
		padding: 0;
	}
	.sort {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		width: 100%;
		padding: 10px 16px;
		border: 0;
		background: none;
		font: inherit;
		color: inherit;
		cursor: pointer;
		text-align: left;
	}
	.sort:hover,
	th[aria-sort='ascending'] .sort,
	th[aria-sort='descending'] .sort {
		color: var(--text);
	}
	.grid td {
		padding: 0;
		max-width: 320px;
	}
	.cell {
		display: block;
		width: 100%;
		padding: var(--cell-pad-y) 16px;
		border: 0;
		background: none;
		font: inherit;
		color: inherit;
		text-align: left;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	button.cell {
		cursor: text;
	}
	button.cell:hover {
		background: var(--accent-soft);
	}
	button.cell:focus-visible,
	.sort:focus-visible,
	.del:focus-visible {
		outline: 2px solid var(--ring);
		outline-offset: -2px;
	}
	.null .cell {
		color: var(--text-faint);
		font-style: italic;
	}
	.binary .cell {
		color: var(--text-faint);
	}
	.grid .actions {
		width: 40px;
		padding-left: 6px;
	}
	.del {
		display: inline-grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text-faint);
		cursor: pointer;
	}
	.del:hover {
		color: var(--danger);
		background: var(--bg-subtle);
	}
	.grid td.editing {
		max-width: none;
		padding: 4px 6px;
		vertical-align: top;
	}
	.editbox {
		display: flex;
		align-items: flex-start;
		gap: 4px;
	}
	.box {
		flex: 1;
		min-width: 220px;
		padding: 5px 9px;
		border: 1px solid var(--accent);
		border-radius: var(--radius-sm);
		background: var(--bg-input);
		color: var(--text);
		font: inherit;
		line-height: 1.45;
		resize: vertical;
		outline: none;
		box-shadow: 0 0 0 3px var(--accent-soft);
	}
	.box[readonly] {
		opacity: 0.6;
	}
	.null-btn {
		flex: none;
		height: 30px;
		padding: 0 8px;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg-elevated);
		color: var(--text-muted);
		font: inherit;
		font-size: var(--text-xs);
		font-style: italic;
		cursor: pointer;
	}
	.null-btn:hover {
		color: var(--text);
		border-color: var(--border-strong);
	}
	.err {
		margin: 4px 2px 0;
		font-size: var(--text-xs);
		color: var(--danger-text);
		white-space: normal;
		max-width: 360px;
	}
</style>
