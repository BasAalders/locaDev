<script lang="ts">
	// Dashboard (design §5.4, §6.13): what locaDev and the sites that are on use.
	// The numbers come from the app's own 5 s sampler; this page only reads them.
	import { onMount } from 'svelte';
	import Cpu from '@lucide/svelte/icons/cpu';
	import MemoryStick from '@lucide/svelte/icons/memory-stick';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import LineChart from 'family-ui/ui/LineChart.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import StatTile from 'family-ui/ui/StatTile.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { dashboard, setSiteOn, type DashboardView, type UsageRow } from '$lib/api';
	import { formatCpu, formatMem, usedByText } from '$lib/dashboard';
	import { errorMessage } from '$lib/sites/sites';

	const POLL_MS = 5000;
	const KIND: Record<UsageRow['kind'], string> = {
		app: 'App',
		server: 'Server',
		service: 'Service',
		site: 'Site'
	};

	let view = $state<DashboardView | null>(null);
	let loadError = $state<string | null>(null);
	/** Site switches being turned off. */
	let busy = $state<Record<string, boolean>>({});

	async function load() {
		try {
			view = await dashboard();
			loadError = null;
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	function siteName(row: UsageRow): string {
		return row.key.slice('site:'.length);
	}

	async function turnOff(row: UsageRow) {
		const name = siteName(row);
		busy[name] = true;
		try {
			await setSiteOn(name, false);
		} catch (e) {
			toast('bad', `${row.label} didn't turn off`, errorMessage(e));
		} finally {
			busy[name] = false;
		}
		await load();
	}

	/** The row's share of all RAM, for its bar. */
	function memShare(row: UsageRow, total: number): number {
		return total > 0 ? Math.min(1, row.mem / total) : 0;
	}

	onMount(() => {
		load();
		const timer = setInterval(load, POLL_MS);
		return () => clearInterval(timer);
	});
</script>

<div class="page dashboard">
	<div class="page-head">
		<div>
			<h1>Dashboard</h1>
			<p>What locaDev and the sites that are on use on this PC. The numbers update every 5 seconds.</p>
		</div>
	</div>

	{#if loadError}
		<Alert tone="danger" title="The numbers didn't load">
			{loadError}
			{#snippet action()}
				<Button size="sm" icon={RefreshCw} onclick={load}>Retry</Button>
			{/snippet}
		</Alert>
	{/if}

	{#if !view}
		{#if !loadError}
			<div class="tiles" aria-label="Loading the numbers">
				<Skeleton height="112px" />
				<Skeleton height="112px" />
			</div>
		{/if}
	{:else}
		<div class="tiles">
			<StatTile
				label="CPU"
				icon={Cpu}
				tone={1}
				meter={{ value: Math.min(1, view.total.cpu / 100), label: `${formatCpu(view.total.cpu)} of the PC's CPU` }}
			>
				{#snippet value()}{formatCpu(view!.total.cpu)}{/snippet}
				{#snippet sub()}of the whole PC{/snippet}
			</StatTile>
			<StatTile label="RAM" icon={MemoryStick} tone={2}>
				{#snippet value()}{formatMem(view!.total.mem)}{/snippet}
				{#snippet sub()}in use by locaDev and everything it started{/snippet}
			</StatTile>
		</div>

		{#if view.ts.length < 2}
			<p class="collecting">Collecting numbers… the graph fills in over the next minutes.</p>
		{:else}
			<div class="charts">
				<div class="card">
					<div class="card-body">
						<h3 class="chart-title">CPU, last 15 minutes</h3>
						<LineChart
							ts={view.ts}
							series={[{ label: 'CPU', values: view.cpu }]}
							unit="%"
							yMax={100}
							bucketSecs={5}
							label="CPU over the last 15 minutes"
						/>
					</div>
				</div>
				<div class="card">
					<div class="card-body">
						<h3 class="chart-title">RAM, last 15 minutes</h3>
						<LineChart
							ts={view.ts}
							series={[{ label: 'RAM (MB)', values: view.mem_mb }]}
							unit=""
							bucketSecs={5}
							label="RAM (MB) over the last 15 minutes"
						/>
					</div>
				</div>
			</div>
		{/if}

		<div class="card">
			<div class="card-head">
				<h3>What uses it</h3>
			</div>
			<div class="table-wrap">
				<table class="table breakdown">
					<thead>
						<tr>
							<th><span class="sr-only">On</span></th>
							<th>Name</th>
							<th class="r">CPU</th>
							<th class="r">RAM</th>
						</tr>
					</thead>
					<tbody>
						{#each view.rows as row (row.key)}
							<tr aria-busy={row.kind === 'site' && !!busy[siteName(row)]}>
								<td class="col-on">
									{#if row.kind === 'site'}
										<input
											type="checkbox"
											class="switch"
											role="switch"
											aria-label="Turn off {row.label}"
											title="Turn off {row.label}"
											checked={true}
											disabled={!!busy[siteName(row)]}
											onchange={() => turnOff(row)}
										/>
									{/if}
								</td>
								<td>
									<div class="name">
										<span class="label">{row.label}</span>
										<Badge tone={row.kind === 'site' ? 'accent' : 'neutral'}>{KIND[row.kind]}</Badge>
									</div>
									{#if row.kind === 'service'}
										<div class="used-by">{usedByText(row.used_by)}</div>
									{/if}
								</td>
								<td class="r num">{formatCpu(row.cpu)}</td>
								<td class="r num">
									{formatMem(row.mem)}
									<div class="share" aria-hidden="true">
										<span style:width="{memShare(row, view.total.mem) * 100}%"></span>
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	{/if}
</div>

<style>
	.dashboard {
		display: grid;
		gap: var(--space-5);
	}
	.tiles,
	.charts {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: var(--space-4);
	}
	@media (max-width: 720px) {
		.tiles,
		.charts {
			grid-template-columns: 1fr;
		}
	}
	.chart-title {
		font-size: var(--text-sm);
		font-weight: var(--weight-medium);
		color: var(--text-muted);
		margin-bottom: var(--space-3);
	}
	.collecting {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.col-on {
		width: 52px;
	}
	.name {
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.label {
		font-weight: var(--weight-medium);
	}
	.used-by {
		color: var(--text-faint);
		font-size: var(--text-xs);
		margin-top: 2px;
	}
	.num {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
		width: 110px;
	}
	/* The row's share of all RAM: the one quick read of what weighs most. */
	.share {
		height: 3px;
		margin-top: 5px;
		margin-left: auto;
		width: 72px;
		border-radius: var(--radius-full);
		background: var(--bg-subtle);
		overflow: hidden;
	}
	.share span {
		display: block;
		height: 100%;
		margin-left: auto;
		background: var(--accent);
		border-radius: var(--radius-full);
	}
</style>
