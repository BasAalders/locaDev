<script lang="ts">
	// A WordPress site on the details page: Open admin, its database, Bring in a
	// database…, the address wp-config.php sets (Fix address…), and Put the old
	// database back after a Bring in that failed.
	import Database from '@lucide/svelte/icons/database';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { openWpAdmin, wpFixAddress, wpRestore, wpRestoreDismiss, type SiteDetails } from '$lib/api';
	import BringInDialog from './BringInDialog.svelte';
	import { errorMessage } from './sites';
	import { importStepLabels } from './wordpress';

	interface Props {
		site: SiteDetails;
		onchange: () => void;
	}
	let { site, onchange }: Props = $props();

	const wp = $derived(site.wordpress!);
	let bringOpen = $state(false);
	let confirmFix = $state(false);
	let busy = $state<'fix' | 'restore' | null>(null);

	// A failed Fix address offers only its wp-config.php copy back.
	const configOnly = $derived(!!wp.restore && !wp.restore.sql);
	const failedLabel = $derived(
		wp.restore ? (importStepLabels(true).find((s) => s.id === wp.restore!.failed_step)?.label ?? wp.restore.failed_step) : ''
	);

	async function act(what: 'fix' | 'restore', f: () => Promise<void>, ok: string, bad: string) {
		busy = what;
		try {
			await f();
			toast('ok', ok);
		} catch (e) {
			toast('bad', bad, errorMessage(e));
		}
		busy = null;
		onchange();
	}

	async function fix() {
		confirmFix = false;
		await act('fix', () => wpFixAddress(site.name), `wp-config.php now uses ${site.url}`, "wp-config.php wasn't changed");
	}
</script>

<div class="card">
	<div class="card-head wp-head">
		<h3>WordPress</h3>
		<Button
			size="sm"
			variant="secondary"
			icon={ExternalLink}
			onclick={() => openWpAdmin(site.name).catch((e) => toast('bad', "The admin didn't open", errorMessage(e)))}>Open admin</Button
		>
	</div>
	<div class="card-body stack-14">
		{#if !wp.has_config}
			<p class="muted">
				This folder has no <code>wp-config.php</code> yet. Turn the site on and open it to run WordPress's own setup, or copy the
				site's <code>wp-config.php</code> in. Bring in a database needs it.
			</p>
		{:else}
			<dl class="rows">
				<dt>Database</dt>
				<dd>
					{#if wp.database}
						<code>{wp.database}</code> <span class="muted small">on this PC's MariaDB</span>
					{:else if wp.remote_host}
						<span>on <code>{wp.remote_host}</code></span> <span class="muted small">(not on this PC)</span>
					{:else}
						<span class="muted">wp-config.php names no database.</span>
					{/if}
				</dd>
			</dl>
		{/if}

		{#if wp.restore}
			<Alert tone="danger" title={wp.restore.failed_step === 'fix-address' ? 'Fix address stopped' : `Bring in stopped at ${failedLabel}`}>
				<p>{wp.restore.message}</p>
				{#snippet action()}
					<div class="row">
						<Button size="sm" variant="ghost" disabled={!!busy} onclick={() => wpRestoreDismiss(site.name).then(onchange)}>Dismiss</Button>
						<Button
							size="sm"
							variant="danger"
							loading={busy === 'restore'}
							disabled={!!busy}
							onclick={() =>
								configOnly
									? act('restore', () => wpRestore(site.name), 'The old wp-config.php is back', "The old wp-config.php wasn't put back")
									: act('restore', () => wpRestore(site.name), 'The old database is back', "The old database wasn't put back")}
							>{configOnly ? 'Put the old wp-config.php back' : 'Put the old database back'}</Button
						>
					</div>
				{/snippet}
			</Alert>
		{/if}

		{#if wp.address_fixes.length}
			<Alert tone="warning" title="wp-config.php points somewhere else">
				<ul class="plain">
					{#each wp.address_fixes as f (f.key)}<li><code>{f.key}</code> is <code>{f.now}</code></li>{/each}
				</ul>
				<p>WordPress sends you there instead of {site.url}.</p>
				{#snippet action()}
					<Button size="sm" loading={busy === 'fix'} disabled={!!busy} onclick={() => (confirmFix = true)}>Fix address…</Button>
				{/snippet}
			</Alert>
		{/if}

		<div class="row">
			<Button
				size="sm"
				icon={Database}
				disabled={!wp.has_config || !wp.database || !!busy}
				title={!wp.has_config ? 'Needs wp-config.php' : !wp.database ? 'Works only with a database on this PC' : undefined}
				onclick={() => (bringOpen = true)}>Bring in a database…</Button
			>
		</div>
	</div>
</div>

<Modal open={confirmFix} title="Fix the address in wp-config.php?" onclose={() => (confirmFix = false)}>
	<p>locaDev copies wp-config.php to its backups folder, then:</p>
	<ul class="plain">
		{#each wp.address_fixes as f (f.key)}
			<li>
				{#if f.key === 'COOKIE_DOMAIN'}removes <code>COOKIE_DOMAIN</code>{:else}sets <code>{f.key}</code> to <code>{site.url}</code>{/if}
			</li>
		{/each}
	</ul>
	<p class="muted">Nothing else in the file is touched.</p>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (confirmFix = false)}>Cancel</Button>
		<Button variant="primary" onclick={fix}>Fix address</Button>
	{/snippet}
</Modal>

<BringInDialog bind:open={bringOpen} name={site.name} onclose={() => (bringOpen = false)} {onchange} />

<style>
	.wp-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.rows {
		display: grid;
		grid-template-columns: 120px 1fr;
		gap: 6px 16px;
		margin: 0;
	}
	.rows dt {
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.rows dd {
		margin: 0;
	}
	.small {
		font-size: var(--text-xs);
	}
	.plain {
		margin: 0;
		padding-left: 18px;
	}
</style>
