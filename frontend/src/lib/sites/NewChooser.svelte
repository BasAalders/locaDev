<script lang="ts">
	// New site: pick what to make. Each choice opens its own dialog.
	import Box from '@lucide/svelte/icons/box';
	import FileCode from '@lucide/svelte/icons/file-code';
	import Newspaper from '@lucide/svelte/icons/newspaper';
	import Waypoints from '@lucide/svelte/icons/waypoints';
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';

	export type NewKind = 'laravel' | 'wordpress' | 'node' | 'proxy';

	interface Props {
		open: boolean;
		onclose: () => void;
		onpick: (kind: NewKind) => void;
	}
	let { open = $bindable(), onclose, onpick }: Props = $props();

	function pick(kind: NewKind) {
		open = false;
		onpick(kind);
	}
</script>

<Modal bind:open title="New site" {onclose}>
	<div class="choices">
		<button type="button" class="choice" onclick={() => pick('laravel')}>
			<FileCode size={20} aria-hidden="true" />
			<span><b>Laravel site</b><span class="muted">A new Laravel app, with a starter kit if you like.</span></span>
		</button>
		<button type="button" class="choice" onclick={() => pick('wordpress')}>
			<Newspaper size={20} aria-hidden="true" />
			<span><b>WordPress site</b><span class="muted">A fresh WordPress, installed and ready to log in.</span></span>
		</button>
		<button type="button" class="choice" onclick={() => pick('node')}>
			<Box size={20} aria-hidden="true" />
			<span><b>Node app</b><span class="muted">Next.js, Nuxt or Vite (React, Vue, Svelte).</span></span>
		</button>
		<button type="button" class="choice" onclick={() => pick('proxy')}>
			<Waypoints size={20} aria-hidden="true" />
			<span><b>Proxy</b><span class="muted">An https .bas address for an app that already runs on a port.</span></span>
		</button>
	</div>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
	{/snippet}
</Modal>

<style>
	.choices {
		display: grid;
		gap: 8px;
	}
	.choice {
		display: flex;
		align-items: flex-start;
		gap: 12px;
		width: 100%;
		padding: 12px 14px;
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		background: var(--bg-elevated);
		color: var(--text);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.choice > span {
		display: grid;
		gap: 2px;
	}
	.choice .muted {
		font-size: var(--text-sm);
	}
	.choice:hover:not(:disabled) {
		border-color: var(--accent);
		background: var(--bg-subtle);
	}
	.choice:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.choice:disabled {
		opacity: 0.6;
		cursor: default;
	}
	.choice :global(svg) {
		flex: none;
		margin-top: 2px;
		color: var(--text-muted);
	}
</style>
