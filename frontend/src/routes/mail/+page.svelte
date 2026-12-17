<script lang="ts">
	// Mailpit's inbox inside the window; the browser when the window can't show it.
	import { onMount } from 'svelte';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import MailX from '@lucide/svelte/icons/mail-x';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { MAIL_URL, openMailInbox } from '$lib/api';
	import { errorMessage } from '$lib/sites/sites';

	/** How long the inbox may take to show before the page offers the browser. */
	const LOAD_LIMIT_MS = 3000;

	let view = $state<'loading' | 'shown' | 'failed'>('loading');
	let attempt = $state(0);
	let timer: ReturnType<typeof setTimeout> | undefined;

	function start() {
		view = 'loading';
		attempt += 1;
		clearTimeout(timer);
		timer = setTimeout(() => {
			if (view === 'loading') view = 'failed';
		}, LOAD_LIMIT_MS);
	}

	async function openInBrowser() {
		try {
			await openMailInbox();
		} catch (e) {
			toast('bad', "The inbox didn't open", errorMessage(e));
		}
	}

	onMount(() => {
		start();
		return () => clearTimeout(timer);
	});
</script>

<div class="page mail">
	<div class="page-head">
		<div>
			<h1>Mail</h1>
			<p>Every email your sites send lands here, not in anyone's real inbox.</p>
		</div>
		<div class="row">
			<Button variant="ghost" icon={RefreshCw} onclick={start}>Reload</Button>
			<Button variant="secondary" icon={ExternalLink} onclick={openInBrowser}>Open in browser</Button>
		</div>
	</div>

	<div class="card frame-card">
		{#if view === 'failed'}
			<EmptyState icon={MailX} tone="danger" title="The inbox could not be shown here">
				Mail catching may be off (see the Sites page), or the window can't show the inbox. It may still open in your browser.
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={start}>Try again</Button>
					<Button size="sm" variant="primary" icon={ExternalLink} onclick={openInBrowser}>Open in browser</Button>
				{/snippet}
			</EmptyState>
		{:else}
			{#if view === 'loading'}
				<div class="card-body stack-14 loading" aria-label="Loading the inbox">
					<Skeleton height="28px" /><Skeleton height="28px" /><Skeleton height="28px" />
				</div>
			{/if}
			{#key attempt}
				<iframe
					title="Mail inbox"
					src={MAIL_URL}
					class:hidden={view !== 'shown'}
					onload={() => {
						clearTimeout(timer);
						view = 'shown';
					}}
				></iframe>
			{/key}
		{/if}
	</div>
</div>

<style>
	.mail {
		height: 100%;
		display: flex;
		flex-direction: column;
	}
	.frame-card {
		flex: 1;
		min-height: 480px;
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}
	iframe {
		flex: 1;
		width: 100%;
		border: 0;
	}
	iframe.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
		pointer-events: none;
	}
</style>
