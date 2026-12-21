<script lang="ts">
	// Databases (design §5.5, §6.13): locaDev's own MariaDB only.
	// /databases → the databases; ?db=shop → its tables; &table=users → the rows.
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Database from '@lucide/svelte/icons/database';
	import Download from '@lucide/svelte/icons/download';
	import Play from '@lucide/svelte/icons/play';
	import Plus from '@lucide/svelte/icons/plus';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import SearchX from '@lucide/svelte/icons/search-x';
	import Table from '@lucide/svelte/icons/table';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import {
		dbDatabases,
		dbDelete,
		dbInsert,
		dbLeave,
		dbRows,
		dbStart,
		dbStatus,
		dbTables,
		dbUpdate,
		type DbStatus,
		type RowsPage,
		type SortDir,
		type TableSummary
	} from '$lib/api';
	import { PAGE_ROWS, latest, nextSort, rangeText, rowRef, type CellEdit, type RowRef } from '$lib/databases';
	import AddRowModal from '$lib/databases/AddRowModal.svelte';
	import RowsGrid from '$lib/databases/RowsGrid.svelte';
	import { errorMessage } from '$lib/sites/sites';
	import LayoutMenu from 'family-ui/appearance/LayoutMenu.svelte';
	import { reveal } from 'family-ui/appearance/actions';
	import { optionOf } from 'family-ui/appearance/layout';
	import { appearance, layoutFor } from '$lib/appearance/settings';

	const db = $derived(page.url.searchParams.get('db'));
	/** The databases as a list or as cards (Appearance → Page layouts). */
	const view = $derived(optionOf(layoutFor($appearance, 'databases'), 'databases', 'view'));
	const table = $derived(page.url.searchParams.get('table'));

	let status = $state<DbStatus | null>(null);
	// A boolean, so a re-read that finds MariaDB still on doesn't reload again.
	const on = $derived(status?.state === 'on');
	let statusError = $state<string | null>(null);
	let starting = $state(false);
	let startError = $state<string | null>(null);

	let dbs = $state<string[] | null>(null);
	let tables = $state<TableSummary[] | null>(null);
	/** The rows on screen and the table they came from: writes go there. */
	let rows = $state<(RowsPage & { db: string; table: string }) | null>(null);
	const requests = latest();
	let loading = $state(false);
	let loadError = $state<string | null>(null);

	let pageNo = $state(0);
	let sort = $state<[string, SortDir] | null>(null);
	let search = $state('');
	/** The search as sent: it follows `search` 300 ms after typing stops. */
	let applied = $state('');
	let searchTimer: ReturnType<typeof setTimeout> | undefined;

	let adding = $state(false);
	/** The row to delete, taken when its button was clicked. */
	let deleting = $state<RowRef | null>(null);
	let saving = $state(false);
	let writeError = $state<string | null>(null);

	const fmt = (n: number) => n.toLocaleString('en-US');

	async function loadStatus() {
		try {
			status = await dbStatus();
			statusError = null;
		} catch (e) {
			statusError = errorMessage(e);
		}
	}

	async function start() {
		starting = true;
		startError = null;
		try {
			await dbStart();
			await loadStatus();
		} catch (e) {
			startError = errorMessage(e);
		} finally {
			starting = false;
		}
	}

	/** Loads what the URL asks for. Only the newest request's answer is used,
	 *  so a slow answer for another table or page can't land on this one.
	 *  A failure re-checks MariaDB: it may have stopped. */
	async function load() {
		const id = requests.next();
		if (!on) return;
		const [d, t, query] = [db, table, { page: pageNo, sort, search: applied }];
		loading = true;
		loadError = null;
		try {
			if (d && t) {
				const page = await dbRows(d, t, query);
				if (requests.isLatest(id)) rows = { ...page, db: d, table: t };
			} else if (d) {
				const list = await dbTables(d);
				if (requests.isLatest(id)) tables = list;
			} else {
				const list = await dbDatabases();
				if (requests.isLatest(id)) dbs = list;
			}
		} catch (e) {
			if (!requests.isLatest(id)) return;
			loadError = errorMessage(e);
			await loadStatus();
		} finally {
			if (requests.isLatest(id)) loading = false;
		}
	}

	// A new place in the URL starts clean.
	let where = '';
	$effect(() => {
		const here = `${db ?? ''}/${table ?? ''}`;
		if (here !== where) {
			where = here;
			pageNo = 0;
			sort = null;
			search = '';
			applied = '';
			rows = null;
			tables = null;
			loadError = null;
		}
	});

	$effect(() => {
		// Reload when the place, page, sort, search or MariaDB's state changes.
		void [db, table, pageNo, sort, applied, on];
		void load();
	});

	function onSearch(value: string) {
		search = value;
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => {
			applied = search;
			pageNo = 0;
		}, 300);
	}

	function onSort(column: string) {
		sort = nextSort(sort, column);
		pageNo = 0;
	}

	async function write(fn: () => Promise<void>, done: () => void) {
		saving = true;
		writeError = null;
		try {
			await fn();
			done();
			await load();
		} catch (e) {
			writeError = errorMessage(e);
		} finally {
			saving = false;
		}
	}

	/** Writes one cell from the grid; returns the error, or null once saved and reloaded. */
	async function saveCell(e: CellEdit, value: string | null): Promise<string | null> {
		try {
			await dbUpdate(e.ref.db, e.ref.table, e.ref.key, e.column, value);
		} catch (err) {
			return errorMessage(err);
		}
		await load();
		return null;
	}

	function closeModals() {
		adding = false;
		deleting = null;
		writeError = null;
	}

	const totalPages = $derived(rows ? Math.max(1, Math.ceil(rows.total / PAGE_ROWS)) : 1);

	onMount(() => {
		void loadStatus();
		// Leaving the page lets go of MariaDB: it stops unless a site or a New site run needs it.
		return () => {
			clearTimeout(searchTimer);
			void dbLeave();
		};
	});
</script>

<div class="page databases">
	<div class="page-head">
		<div>
			<h1>Databases</h1>
			<p>Browse and edit the databases on locaDev's own MariaDB.</p>
		</div>
		{#if !db}<LayoutMenu slot="databases" />{/if}
		{#if status?.state === 'on' && db && table && rows && rows.read_only === null}
			<Button
				variant="primary"
				icon={Plus}
				onclick={() => {
					writeError = null;
					adding = true;
				}}>Add row</Button
			>
		{/if}
	</div>

	{#if status?.state === 'on' && db}
		<nav class="crumbs" aria-label="Where you are">
			<a href="/databases">Databases</a>
			<ChevronRight size={14} aria-hidden="true" />
			{#if table}
				<a href="/databases?db={encodeURIComponent(db)}">{db}</a>
				<ChevronRight size={14} aria-hidden="true" />
				<span aria-current="page">{table}</span>
			{:else}
				<span aria-current="page">{db}</span>
			{/if}
		</nav>
	{/if}

	{#if statusError}
		<div class="card">
			<EmptyState icon={CircleX} tone="danger" title="MariaDB's state couldn't be read">
				{statusError}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={loadStatus}>Retry</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !status}
		<div class="card"><div class="card-body stack-14" aria-label="Loading"><Skeleton height="36px" /><Skeleton height="36px" /></div></div>
	{:else if status.state === 'missing'}
		<div class="card">
			<EmptyState icon={Download} title="MariaDB isn't set up yet">
				Set it up on the Sites page. After that, its databases show here.
				{#snippet actions()}
					<Button size="sm" variant="primary" onclick={() => goto('/')}>Go to Sites</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if status.state === 'off'}
		<div class="card">
			<EmptyState icon={Database} title="MariaDB is off">
				It runs while a site that uses it is on. Start it here to look at the databases; it stops again when you leave this page.
				{#snippet actions()}
					<Button size="sm" variant="primary" icon={Play} loading={starting} onclick={start}>Start MariaDB</Button>
				{/snippet}
			</EmptyState>
			{#if startError}
				<div class="card-body"><Alert tone="danger">{startError}</Alert></div>
			{/if}
		</div>
	{:else}
		{#if loadError}
			<Alert tone="danger" title="This couldn't be loaded">
				{loadError}
				{#snippet action()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Retry</Button>
				{/snippet}
			</Alert>
		{/if}

		{#if !db}
			<div class="card" class:bare={view === 'cards' && !!dbs?.length}>
				{#if !dbs}
					{#if !loadError}<div class="card-body stack-14" aria-label="Loading databases"><Skeleton height="36px" /><Skeleton height="36px" /></div>{/if}
				{:else if dbs.length === 0}
					<EmptyState icon={Database} title="No databases yet">
						They are made when a site that uses MariaDB turns on.
					</EmptyState>
				{:else}
					<ul class="list" class:db-cards={view === 'cards'}>
						{#each dbs as d (d)}
							<li use:reveal>
								<a href="/databases?db={encodeURIComponent(d)}"><Database size={16} aria-hidden="true" />{d}</a>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		{:else if !table}
			<div class="card">
				{#if !tables}
					{#if !loadError}<div class="card-body stack-14" aria-label="Loading tables"><Skeleton height="36px" /><Skeleton height="36px" /><Skeleton height="36px" /></div>{/if}
				{:else if tables.length === 0}
					<EmptyState icon={Table} title="No tables in {db}">
						Run your migrations (php artisan migrate) and they show here.
					</EmptyState>
				{:else}
					<div class="table-wrap">
						<table class="table">
							<thead><tr><th>Table</th><th class="r">Rows</th></tr></thead>
							<tbody>
								{#each tables as t (t.name)}
									<tr>
										<td>
											<a class="tname" href="/databases?db={encodeURIComponent(db)}&table={encodeURIComponent(t.name)}">{t.name}</a>
											{#if t.is_view}<Badge tone="neutral">view</Badge>{/if}
										</td>
										<td class="r muted num">{t.rows === null ? '' : `about ${fmt(t.rows)}`}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</div>
		{:else}
			<div class="toolbar">
				<input
					class="input search"
					type="search"
					placeholder="Search every text column"
					aria-label="Search the rows"
					value={search}
					oninput={(e) => onSearch(e.currentTarget.value)}
				/>
				{#if rows && rows.total > 0}
					<div class="pager">
						<span class="muted">{rangeText(rows.page, rows.rows.length, rows.total)}</span>
						<Button size="sm" variant="ghost" icon={ChevronLeft} iconOnly aria-label="Previous page" disabled={pageNo === 0 || loading} onclick={() => (pageNo -= 1)} />
						<Button size="sm" variant="ghost" icon={ChevronRight} iconOnly aria-label="Next page" disabled={pageNo + 1 >= totalPages || loading} onclick={() => (pageNo += 1)} />
					</div>
				{/if}
			</div>

			{#if rows?.read_only}
				<Alert tone="info" title="Read-only">{rows.read_only}</Alert>
			{/if}

			<div class="card" aria-busy={loading}>
				{#if !rows}
					{#if !loadError}<div class="card-body stack-14" aria-label="Loading rows">{#each [0, 1, 2, 3] as i (i)}<Skeleton height="28px" />{/each}</div>{/if}
				{:else if rows.rows.length === 0 && applied}
					<EmptyState icon={SearchX} title="No rows contain “{applied}”">
						The search looks in every column that holds text.
					</EmptyState>
				{:else if rows.rows.length === 0 && rows.read_only !== null}
					<EmptyState icon={Table} title="This table has no rows" />
				{:else if rows.rows.length === 0}
					<EmptyState icon={Table} title="This table has no rows">
						Add the first one here, or let your app or a seeder fill it.
						{#snippet actions()}
							<Button size="sm" variant="primary" icon={Plus} onclick={() => (adding = true)}>Add row</Button>
						{/snippet}
					</EmptyState>
				{:else}
					<RowsGrid
						db={rows.db}
						table={rows.table}
						page={rows}
						{sort}
						onsort={onSort}
						onsave={saveCell}
						ondelete={(r) => {
							writeError = null;
							deleting = rowRef(rows!.db, rows!.table, rows!.info, rows!.rows[r]!);
						}}
					/>
				{/if}
			</div>
		{/if}
	{/if}
</div>

{#if rows}
	{@const at = rows}
	<AddRowModal
		open={adding}
		table={at.table}
		columns={at.info.columns}
		{saving}
		error={writeError}
		onclose={closeModals}
		onsave={(values) => void write(() => dbInsert(at.db, at.table, values), closeModals)}
	/>
{/if}
<Modal open={deleting !== null} title="Delete this row from {deleting?.table ?? ''}?" onclose={closeModals}>
	<p>{deleting ? `The row with ${deleting.text} goes away. ` : ''}This can't be undone.</p>
	{#if writeError}<Alert tone="danger" title="Not deleted">{writeError}</Alert>{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={closeModals}>Cancel</Button>
		<Button
			variant="danger"
			loading={saving}
			onclick={() => {
				const d = deleting!;
				void write(() => dbDelete(d.db, d.table, d.key), closeModals);
			}}>Delete</Button
		>
	{/snippet}
</Modal>

<style>
	.databases {
		display: grid;
		gap: var(--space-4);
	}
	.crumbs {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: var(--text-sm);
		color: var(--text-faint);
		margin-top: calc(-1 * var(--space-2));
	}
	.crumbs a {
		color: var(--text-muted);
		text-decoration: none;
	}
	.crumbs a:hover,
	.crumbs a:focus-visible {
		color: var(--text);
		text-decoration: underline;
	}
	.crumbs [aria-current] {
		color: var(--text);
		font-weight: var(--weight-medium);
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 6px;
	}
	.list a {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px 12px;
		border-radius: var(--radius-md);
		color: var(--text);
		text-decoration: none;
		font-weight: var(--weight-medium);
	}
	.list a :global(svg) {
		color: var(--text-faint);
	}
	.list a:hover,
	.list a:focus-visible {
		background: var(--bg-subtle);
	}
	/* Cards: one tile per database, no outer card around them. */
	.bare {
		background: none;
		border: 0;
		box-shadow: none;
		backdrop-filter: none;
	}
	.db-cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
		gap: var(--space-4);
		padding: 0;
	}
	.db-cards a {
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		padding: var(--space-5);
		background: var(--bg-elevated);
		border: 1px solid var(--border);
		border-radius: var(--radius-lg);
		transition: border-color var(--dur-fast) var(--ease-out);
	}
	.db-cards a:hover,
	.db-cards a:focus-visible {
		background: var(--bg-elevated);
		border-color: var(--border-strong);
	}
	.db-cards a :global(svg) {
		width: 22px;
		height: 22px;
		color: var(--accent);
	}
	.tname {
		color: var(--text);
		font-weight: var(--weight-medium);
		text-decoration: none;
		margin-right: 6px;
	}
	.tname:hover {
		text-decoration: underline;
	}
	.muted {
		color: var(--text-muted);
	}
	.num {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
	}
	.search {
		width: min(360px, 100%);
	}
	.pager {
		display: flex;
		align-items: center;
		gap: 4px;
		font-size: var(--text-sm);
		font-variant-numeric: tabular-nums;
	}
	.pager .muted {
		margin-right: 6px;
	}
</style>
