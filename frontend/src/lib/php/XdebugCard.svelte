<script lang="ts">
	// The PHP page's Xdebug card: one switch per installed version.
	import type { PhpVersion } from '$lib/api';
	import { XDEBUG_HOW } from '$lib/php';
	import XdebugSwitch from './XdebugSwitch.svelte';

	interface Props {
		versions: PhpVersion[];
		/** A PHP install or update runs: the switches wait. */
		busy: boolean;
		onchange: () => void;
	}
	let { versions, busy, onchange }: Props = $props();
</script>

<div class="card">
	<div class="card-head"><h3>Xdebug</h3></div>
	<div class="card-body stack-14">
		<ul class="xd">
			{#each versions as v (v.minor)}
				<li>
					<XdebugSwitch minor={v.minor} on={v.xdebug} disabled={busy} label="PHP {v.minor}" {onchange} />
					<span class="muted small">{v.sites.length ? `Used by ${v.sites.join(', ')}` : 'No site uses it'}</span>
				</li>
			{/each}
		</ul>
		<p class="muted small how">{XDEBUG_HOW}</p>
	</div>
</div>

<style>
	.xd {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 10px;
	}
	.xd li {
		display: flex;
		align-items: center;
		gap: 16px;
		flex-wrap: wrap;
	}
	.how {
		margin: 0;
	}
</style>
