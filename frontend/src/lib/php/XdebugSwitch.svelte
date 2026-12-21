<script lang="ts">
	// The Xdebug switch for one PHP version: the first turn-on downloads
	// Xdebug, then php.ini changes and that version's PHP restarts.
	import { toast } from 'family-ui/stores/toast';
	import { phpSetXdebug } from '$lib/api';
	import { errorMessage } from '$lib/sites/sites';

	interface Props {
		minor: string;
		on: boolean;
		/** Another change runs: wait. */
		disabled?: boolean;
		label?: string;
		/** After a change, or a refused one: read the state again. */
		onchange: () => void;
	}
	let { minor, on, disabled = false, label = 'Xdebug', onchange }: Props = $props();

	let busy = $state(false);

	async function set(el: HTMLInputElement) {
		const want = el.checked;
		busy = true;
		try {
			await phpSetXdebug(minor, want);
			toast('ok', `Xdebug is ${want ? 'on' : 'off'} for PHP ${minor}`);
		} catch (e) {
			// Svelte does not write a value that did not change: put it back.
			el.checked = on;
			toast('bad', `Xdebug was not turned ${want ? 'on' : 'off'}`, errorMessage(e));
		}
		busy = false;
		onchange();
	}
</script>

<label class="switch-label">
	<input
		type="checkbox"
		class="switch"
		role="switch"
		aria-label="Xdebug for PHP {minor}"
		checked={on}
		disabled={disabled || busy}
		onchange={(e) => set(e.currentTarget)}
	/>
	<span>{label}</span>
	{#if busy}<span class="faint small">{on ? 'Turning off…' : 'Getting Xdebug ready…'}</span>{/if}
</label>

<style>
	.switch-label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: var(--text-sm);
		cursor: pointer;
	}
</style>
