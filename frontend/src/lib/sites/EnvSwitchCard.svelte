<script lang="ts">
	// The .env switch on the details page (design §6.12): points the
	// project's .env at locaDev's services, and puts back only what it changed.
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import Alert from 'family-ui/ui/Alert.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { setEnvSwitch, type SiteDetails } from '$lib/api';
	import { canSwitch, leftMessage, shownChange, switchNote } from './envswitch';
	import { errorMessage } from './sites';

	interface Props {
		site: SiteDetails;
		/** Ask the page to read the site's details again. */
		onchange: () => void;
	}
	let { site, onchange }: Props = $props();

	let working = $state(false);
	const v = $derived(site.env_switch);

	async function flip(on: boolean) {
		working = true;
		try {
			const left = await setEnvSwitch(site.name, on);
			const note = leftMessage(left);
			if (note) toast('info', '.env put back, except what you changed', note);
			else toast('ok', on ? ".env now uses locaDev's services" : '.env put back as it was');
		} catch (e) {
			toast('bad', on ? "Switching on didn't finish" : "Switching off didn't finish", errorMessage(e));
		}
		working = false;
		onchange();
	}
</script>

<div class="card">
	<div class="card-head env-head">
		<h3>Use locaDev's services</h3>
		<label class="switch-label">
			<input
				type="checkbox"
				class="switch"
				role="switch"
				aria-label="Use locaDev's services in .env"
				checked={v.on}
				disabled={working || !canSwitch(v)}
				onchange={(e) => flip(e.currentTarget.checked)}
			/>
			{working ? 'Working…' : v.on ? 'On' : 'Off'}
		</label>
	</div>
	<div class="card-body stack-14">
		<p class="muted">{switchNote(v)}</p>
		{#if v.changes.length}
			<ul class="changes" aria-label=".env lines">
				{#each v.changes as c (c.key)}
					{@const s = shownChange(c)}
					<li>
						<code class="key">{c.key}</code>
						<code class="from" class:gone={v.on}>{s.from}</code>
						<ArrowRight size={12} aria-hidden="true" />
						<code class="to">{s.to}</code>
					</li>
				{/each}
			</ul>
		{/if}
		{#if site.on && canSwitch(v)}
			<p class="muted small">{site.name} restarts so it uses the new values.</p>
		{/if}
		{#if v.config_cached}
			<Alert tone="warning" title="Laravel's config is cached">
				Changes to .env don't apply until you run <code>php artisan config:clear</code> in the site's terminal.
			</Alert>
		{/if}
	</div>
</div>

<style>
	.env-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.switch-label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: var(--text-sm);
	}
	.changes {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 6px;
	}
	.changes li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		font-size: var(--text-xs);
	}
	.key {
		min-width: 150px;
		font-weight: 600;
	}
	.from {
		color: var(--text-muted);
	}
	.from.gone {
		text-decoration: line-through;
	}
	.small {
		font-size: var(--text-xs);
	}
</style>
