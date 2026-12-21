<script lang="ts">
	// Doctor (M7 design, feature 11): what could stop a site from working,
	// each with ok / warning / problem, and a fix when locaDev has one.
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import CircleAlert from '@lucide/svelte/icons/circle-alert';
	import CircleCheck from '@lucide/svelte/icons/circle-check';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { doctorChecks, doctorFix, type DoctorCheck, type DoctorFix } from '$lib/api';
	import { fixLabel, summary } from '$lib/doctor';
	import { errorMessage } from '$lib/sites/sites';

	let checks = $state<DoctorCheck[] | null>(null);
	let error = $state<string | null>(null);
	let checking = $state(false);
	let fixing = $state<DoctorFix | null>(null);

	const sum = $derived(checks ? summary(checks) : null);

	async function load() {
		checking = true;
		try {
			checks = await doctorChecks();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
		checking = false;
	}

	async function fix(c: DoctorCheck) {
		if (!c.fix) return;
		if (c.fix === 'set-up') {
			await goto('/setup');
			return;
		}
		fixing = c.fix;
		try {
			await doctorFix(c.fix);
			toast('ok', `${fixLabel(c.fix)}: done`, 'Checking again.');
		} catch (e) {
			toast('bad', `${fixLabel(c.fix)} did not work`, errorMessage(e));
		}
		fixing = null;
		await load();
	}

	onMount(() => {
		void load();
	});
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Doctor</h1>
			<p>Checks what could stop your sites from working.</p>
		</div>
		<Button icon={RefreshCw} loading={checking && !!checks} disabled={checking || !!fixing} onclick={load}>Check again</Button>
	</div>

	{#if error && !checks}
		<div class="card">
			<EmptyState icon={CircleX} tone="danger" title="The checks didn't run">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !checks}
		<div class="card">
			<div class="card-body stack-14" aria-label="Checking">
				{#each { length: 8 } as _, i (i)}<Skeleton height="40px" />{/each}
			</div>
		</div>
	{:else if checks.length === 0}
		<div class="card">
			<EmptyState icon={CircleCheck} title="Nothing to check">There are no checks yet.</EmptyState>
		</div>
	{:else}
		<p class={['summary', sum && sum.problem ? 'bad' : sum && sum.warn ? 'warn' : 'ok']} role="status">{sum?.text}</p>
		<div class="card">
			<ul class="checks">
				{#each checks as c (c.id)}
					<li class={['check', c.state]}>
						<span class="icon" aria-hidden="true">
							{#if c.state === 'ok'}<CircleCheck size={18} />{:else if c.state === 'warn'}<TriangleAlert size={18} />{:else}<CircleAlert size={18} />{/if}
						</span>
						<div class="text">
							<p class="title">
								{c.title}
								<span class="sr-only">: {c.state === 'ok' ? 'ok' : c.state === 'warn' ? 'warning' : 'problem'}</span>
							</p>
							<p class="detail">{c.detail}</p>
						</div>
						{#if c.fix && c.state !== 'ok'}
							<Button size="sm" variant={c.state === 'problem' ? 'primary' : 'secondary'} loading={fixing === c.fix} disabled={!!fixing || checking} onclick={() => fix(c)}
								>{fixLabel(c.fix)}</Button
							>
						{/if}
					</li>
				{/each}
			</ul>
		</div>
	{/if}
</div>

<style>
	.summary {
		margin: 0;
		font-weight: 600;
	}
	.summary.ok {
		color: var(--success-text);
	}
	.summary.warn {
		color: var(--warning-text);
	}
	.summary.bad {
		color: var(--danger-text);
	}
	.checks {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.check {
		display: flex;
		align-items: flex-start;
		gap: 12px;
		padding: 14px 20px;
	}
	.check + .check {
		border-top: 1px solid var(--border);
	}
	.icon {
		flex: none;
		margin-top: 1px;
		display: inline-flex;
	}
	.ok .icon {
		color: var(--success);
	}
	.warn .icon {
		color: var(--warning);
	}
	.problem .icon {
		color: var(--danger);
	}
	.text {
		flex: 1;
		min-width: 0;
	}
	.title {
		margin: 0;
		font-weight: 600;
	}
	.detail {
		margin: 2px 0 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
		white-space: pre-wrap;
		word-break: break-word;
	}
	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
		white-space: nowrap;
	}
</style>
