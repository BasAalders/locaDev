<script lang="ts">
	// Share to phone on the details page: Share, the link and its QR code,
	// Stop sharing. The first Share says once who can open the site.
	import { onMount } from 'svelte';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Smartphone from '@lucide/svelte/icons/smartphone';
	import SquareStop from '@lucide/svelte/icons/square-stop';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import CopyField from 'family-ui/ui/CopyField.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { shareNoticeNeeded, shareNoticeSeen, shareSite, stopShare, type SiteDetails } from '$lib/api';
	import { canShare, shareLabel } from './share';
	import { errorMessage } from './sites';

	interface Props {
		site: SiteDetails;
		/** An update is installing: no new shares. */
		updating: boolean;
		/** Start sharing as soon as the panel shows (Share on the Sites list). */
		autostart: boolean;
		/** Ask the page to read the site's details again. */
		onchange: () => void;
	}
	let { site, updating, autostart, onchange }: Props = $props();

	let sharing = $state(false);
	let stopping = $state(false);
	let error = $state<string | null>(null);
	let notice = $state(false);

	const share = $derived(site.share);
	const starting = $derived(sharing || share?.state === 'starting');
	/** The QR as Rust made it, without its XML header (the link was checked there). */
	const qr = $derived(share?.qr_svg?.replace(/^<\?xml[^>]*>\s*/, '') ?? null);

	async function begin() {
		error = null;
		try {
			if (await shareNoticeNeeded()) {
				notice = true;
				return;
			}
		} catch {
			// Not knowing is no reason to skip the notice.
			notice = true;
			return;
		}
		await run();
	}

	async function confirmNotice() {
		notice = false;
		try {
			await shareNoticeSeen();
		} catch {
			// The notice shows again next time; sharing still goes ahead.
		}
		await run();
	}

	async function run() {
		sharing = true;
		error = null;
		onchange();
		try {
			await shareSite(site.name);
		} catch (e) {
			error = errorMessage(e);
		}
		sharing = false;
		onchange();
	}

	async function stop() {
		stopping = true;
		try {
			await stopShare(site.name);
		} catch (e) {
			toast('bad', 'Sharing did not stop cleanly', errorMessage(e));
		}
		stopping = false;
		onchange();
	}

	onMount(() => {
		if (autostart && canShare(site, updating)) void begin();
	});
</script>

<div class="card">
	<div class="card-head share-head">
		<h3>Share to phone</h3>
		{#if starting}
			<Badge tone="info" dot pulse>Sharing…</Badge>
		{:else if share}
			<Badge tone={share.state === 'on' ? 'accent' : 'bad'} dot>{shareLabel(share)}</Badge>
		{/if}
	</div>
	<div class="card-body">
		{#if starting}
			<div class="share" aria-busy="true">
				<div class="qr-tile"><Skeleton height="100%" /></div>
				<div class="stack-14">
					<p>Asking Cloudflare for a link for {site.name}.bas. This takes a few seconds.</p>
					<p class="muted small">No answer within 30 seconds means the internet can't be reached.</p>
				</div>
			</div>
		{:else if share?.state === 'on' && share.url}
			<div class="share">
				<div class="qr-tile" role="img" aria-label="QR code for {share.url}">
					<!-- Rust's SVG of a link checked against https://<label>.trycloudflare.com -->
					<!-- eslint-disable-next-line svelte/no-at-html-tags -->
					{@html qr}
				</div>
				<div class="stack-14">
					<p>Scan the code with your phone's camera, or send it the link. It works on any network.</p>
					<CopyField text={share.url} label="Copy the link" strong />
					<p class="muted small">
						Anyone with the link can open {site.name}.bas while it is shared. Opening on a phone may take a few seconds the first time.
					</p>
					{#if share.vite_changed}
						<Alert tone="warning" title="Styles from Vite are not shared">
							Vite started after sharing began. Stop sharing and Share again to get them.
						</Alert>
					{/if}
					<div>
						<Button variant="secondary" icon={SquareStop} loading={stopping} onclick={stop}>Stop sharing</Button>
					</div>
				</div>
			</div>
		{:else if share?.state === 'stopped'}
			<Alert tone="danger" title="Sharing stopped">
				The link no longer works: cloudflared ended, often because the internet connection dropped. Its last lines:
				<pre class="out">{share.error || 'cloudflared wrote nothing.'}</pre>
				{#snippet action()}
					<Button size="sm" icon={RefreshCw} disabled={updating} onclick={begin}>Share again</Button>
				{/snippet}
			</Alert>
		{:else if site.share_blocked}
			<div class="idle">
				<p class="muted">{site.share_blocked}</p>
				<Button variant="primary" icon={Smartphone} disabled title={site.share_blocked}>Share</Button>
			</div>
		{:else}
			<div class="stack-14">
			{#if error}
				<Alert tone="danger" title="{site.name}.bas was not shared">
					<pre class="out">{error}</pre>
				</Alert>
			{/if}
			<div class="idle">
				<p>
					Get a public link and a QR code to open {site.name}.bas on your phone, on Wi-Fi or mobile data.
					{site.on ? '' : 'Sharing turns the site on first.'}
				</p>
				<Button
					variant="primary"
					icon={error ? RefreshCw : Smartphone}
					disabled={updating}
					title={updating ? 'locaDev is installing an update' : undefined}
					onclick={begin}>{error ? 'Try again' : 'Share'}</Button
				>
			</div>
			{#if updating}<p class="muted small">Sharing is available again once the update has installed.</p>{/if}
			</div>
		{/if}
	</div>
</div>

<Modal open={notice} title="Share {site.name}.bas?" onclose={() => (notice = false)}>
	<p>Anyone with the link can open {site.name}.bas while it is shared, from anywhere. Stop sharing ends the link.</p>
	<p class="muted small">locaDev says this once.</p>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (notice = false)}>Cancel</Button>
		<Button variant="primary" icon={Smartphone} onclick={confirmNotice}>Share</Button>
	{/snippet}
</Modal>

<style>
	.share-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}
	.share {
		display: grid;
		grid-template-columns: 184px minmax(0, 1fr);
		gap: 20px;
		align-items: start;
	}
	@media (max-width: 560px) {
		.share {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	/* White in every theme, so a phone can scan it in dark mode too. */
	.qr-tile {
		width: 184px;
		height: 184px;
		padding: 8px;
		background: #fff;
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		overflow: hidden;
	}
	.qr-tile :global(svg) {
		display: block;
		width: 100%;
		height: 100%;
	}
	.idle {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	.idle p {
		margin: 0;
		max-width: 60ch;
	}
	.small {
		font-size: var(--text-xs);
	}
	.out {
		margin: 8px 0 0;
		max-height: 160px;
		overflow: auto;
		padding: 8px 10px;
		background: var(--bg-subtle);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		white-space: pre-wrap;
		word-break: break-word;
	}
</style>
