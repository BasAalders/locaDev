<script lang="ts">
	import { reveal } from 'family-ui/appearance/actions';
	// One site as a card (Sites layout "Cards", mockup B). Same actions as
	// SiteRow: switch, link, folder, PHP, services, Open, Share, terminal,
	// PhpStorm, details, remove.
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import FolderOpen from '@lucide/svelte/icons/folder-open';
	import Code from '@lucide/svelte/icons/code';
	import Smartphone from '@lucide/svelte/icons/smartphone';
	import SquareTerminal from '@lucide/svelte/icons/square-terminal';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Badge from 'family-ui/ui/Badge.svelte';
	import KindBadge from './KindBadge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import type { GitBrief, SiteView } from '$lib/api';
	import GitBadge from './GitBadge.svelte';
	import { switchLabel } from './sites';
	import { canShare, shareLabel } from './share';

	interface Props {
		site: SiteView;
		/** Branch and changed files; undefined when not a git repo. */
		git?: GitBrief;
		/** A switch or remove is running for this site. */
		busy: boolean;
		/** An update is installing: no new shares. */
		updating: boolean;
		ontoggle: (on: boolean) => void;
		onopen: () => void;
		onshare: () => void;
		onfolder: () => void;
		onterminal: () => void;
		onphpstorm: () => void;
		onremove: () => void;
	}
	let { site, git, busy, updating, ontoggle, onopen, onshare, onfolder, onterminal, onphpstorm, onremove }: Props = $props();
	const details = $derived(`/site?name=${encodeURIComponent(site.name)}`);
</script>

<article use:reveal class="site-card" class:on={site.on} class:shared={!!site.share} aria-busy={busy} aria-labelledby="card-{site.name}">
	<header class="sc-head">
		<div class="sc-id">
			<a id="card-{site.name}" class="sc-name" href={details} title="Details, processes and output of {site.name}">{site.name}</a>
			<!-- An off site opens its off page, which has a Turn on button. -->
			<button type="button" class="link-btn mono" onclick={onopen}>{site.url}</button>
		</div>
		<input
			type="checkbox"
			class="switch"
			role="switch"
			aria-label={switchLabel(site)}
			title={switchLabel(site)}
			checked={site.on}
			disabled={busy}
			onchange={(e) => ontoggle(e.currentTarget.checked)}
		/>
	</header>

	<div class="sc-state">
		<span class="dot" aria-hidden="true"></span>
		<span>{busy ? 'Working…' : site.on ? 'On' : 'Off'}</span>
		<span class="sc-php">PHP {site.php}</span>
	</div>

	<div class="sc-tags">
		<KindBadge kind={site.kind} />
		{#each site.services as s (s)}<Badge tone="neutral">{s}</Badge>{/each}
		{#if site.share}
			<Badge tone={site.share.state === 'stopped' ? 'bad' : site.share.state === 'on' ? 'accent' : 'info'} dot>{shareLabel(site.share)}</Badge>
		{/if}
	</div>

	<p class="sc-path mono" title={site.path}>{site.path}</p>
	{#if git}<div class="sc-git"><GitBadge {git} /></div>{/if}

	<footer class="sc-acts">
		<Button size="sm" variant="secondary" icon={ExternalLink} onclick={onopen} disabled={busy}>Open</Button>
		<Button
			size="sm"
			variant="secondary"
			icon={Smartphone}
			aria-label={site.share ? `Sharing of ${site.name}` : `Share ${site.name} to a phone`}
			onclick={onshare}
			disabled={busy || (!site.share && !canShare(site, updating))}>{site.share ? 'Sharing' : 'Share'}</Button
		>
		<span class="sc-spacer"></span>
		<Button size="sm" variant="ghost" icon={FolderOpen} iconOnly aria-label="Open the folder of {site.name}" title="Open folder" onclick={onfolder} />
		<Button size="sm" variant="ghost" icon={SquareTerminal} iconOnly aria-label="Open terminal here for {site.name}" title="Open terminal here" onclick={onterminal} />
		<Button size="sm" variant="ghost" icon={Code} iconOnly aria-label="Open {site.name} in PhpStorm" title="Open in PhpStorm" onclick={onphpstorm} />
		<Button size="sm" variant="ghost" icon={Trash2} iconOnly aria-label="Remove {site.name}" title="Remove" onclick={onremove} disabled={busy} />
	</footer>
</article>

<style>
	.sc-git {
		margin-top: -6px;
	}
	.site-card {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 18px;
		min-width: 0;
		background: var(--bg-elevated);
		border: 1px solid var(--border);
		border-radius: var(--radius-lg);
	}
	/* A shared site stands out: anyone with its link can open it. */
	.site-card.shared {
		border-color: var(--accent);
		box-shadow: 0 0 0 1px var(--accent);
	}
	.sc-head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 12px;
	}
	.sc-id {
		display: grid;
		gap: 2px;
		min-width: 0;
	}
	.sc-name {
		font-size: var(--text-lg);
		font-weight: var(--weight-semibold);
		color: inherit;
		text-decoration: none;
		overflow-wrap: anywhere;
	}
	.sc-name:hover,
	.sc-name:focus-visible {
		text-decoration: underline;
	}
	.sc-id .link-btn {
		justify-self: start;
		text-align: left;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
	}
	.sc-state {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 7px 10px;
		border-radius: var(--radius-md);
		background: var(--bg-subtle);
		color: var(--text-muted);
		font-size: var(--text-xs);
	}
	.dot {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		border: 1.5px solid var(--text-faint);
		box-sizing: border-box;
	}
	.on .sc-state {
		background: color-mix(in oklab, var(--success) 14%, transparent);
		color: var(--success-text);
	}
	.on .dot {
		border: 0;
		background: var(--success);
	}
	.sc-php {
		margin-left: auto;
		color: var(--text-muted);
	}
	.sc-tags {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.sc-path {
		margin: 0;
		color: var(--text-faint);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sc-acts {
		margin-top: auto;
		display: flex;
		align-items: center;
		gap: 4px;
		flex-wrap: wrap;
	}
	.sc-spacer {
		flex: 1;
	}
</style>
