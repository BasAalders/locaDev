<script lang="ts">
	// One page of a table's rows. Headers sort; an editable cell opens its editor.
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import type { RowsPage, SortDir } from '$lib/api';
	import { cellText, editable } from '$lib/databases';

	interface Props {
		page: RowsPage;
		sort: [string, SortDir] | null;
		onsort: (column: string) => void;
		onedit: (row: number, column: number) => void;
		ondelete: (row: number) => void;
	}
	let { page, sort, onsort, onedit, ondelete }: Props = $props();

	const writable = $derived(page.read_only === null);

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
						<td class:null={cell.kind === 'null'} class:binary={cell.kind === 'binary'}>
							{#if editable(page.info, page.read_only, col)}
								<button type="button" class="cell" title="Edit {col.name}" onclick={() => onedit(r, ci)}>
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
</style>
