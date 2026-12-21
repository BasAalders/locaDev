<script lang="ts">
	import { reveal } from 'family-ui/appearance/actions';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import FolderOpen from '@lucide/svelte/icons/folder-open';
	import Code from '@lucide/svelte/icons/code';
	import Smartphone from '@lucide/svelte/icons/smartphone';
	import SquareTerminal from '@lucide/svelte/icons/square-terminal';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import type { GitBrief, SiteView } from '$lib/api';
	import GitBadge from './GitBadge.svelte';
	import { switchLabel } from './sites';
	import { canShare, shareLabel } from './share';
	import KindBadge from './KindBadge.svelte';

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
</script>

<tr aria-busy={busy} use:reveal>
	<td class="col-on">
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
	</td>
	<td>
		<div class="site-name">
			<a href="/site?name={encodeURIComponent(site.name)}" title="Details, processes and output of {site.name}">{site.name}</a>
			<KindBadge kind={site.kind} />
			{#each site.services as s (s)}<Badge tone="neutral">{s}</Badge>{/each}
			{#if site.share}
				<Badge tone={site.share.state === 'stopped' ? 'bad' : site.share.state === 'on' ? 'accent' : 'info'} dot>{shareLabel(site.share)}</Badge>
			{/if}
		</div>
		<!-- An off site opens its off page, which has a Turn on button. -->
		<button type="button" class="link-btn mono" onclick={onopen}>{site.url}</button>
		{#if git}<div><GitBadge {git} /></div>{/if}
	</td>
	<td class="mono muted path" title={site.path}>{site.path}</td>
	<td>{site.php}</td>
	<td class="col-acts">
		<div class="row-acts">
			{#if busy}<span class="faint small">Working…</span>{/if}
			<Button size="sm" variant="secondary" icon={ExternalLink} onclick={onopen} disabled={busy}>Open</Button>
			<Button
				size="sm"
				variant="ghost"
				icon={Smartphone}
				iconOnly
				aria-label={site.share ? `Sharing of ${site.name}` : `Share ${site.name} to a phone`}
				title={site.share ? 'Sharing: link and QR code' : 'Share to phone'}
				onclick={onshare}
				disabled={busy || (!site.share && !canShare(site, updating))}
			/>
			<Button size="sm" variant="ghost" icon={FolderOpen} iconOnly aria-label="Open the folder of {site.name}" title="Open folder" onclick={onfolder} />
			<Button size="sm" variant="ghost" icon={SquareTerminal} iconOnly aria-label="Open terminal here for {site.name}" title="Open terminal here" onclick={onterminal} />
			<Button size="sm" variant="ghost" icon={Code} iconOnly aria-label="Open {site.name} in PhpStorm" title="Open in PhpStorm" onclick={onphpstorm} />
			<Button size="sm" variant="ghost" icon={Trash2} iconOnly aria-label="Remove {site.name}" title="Remove" onclick={onremove} disabled={busy} />
		</div>
	</td>
</tr>

<style>
	.col-on {
		width: 64px;
	}
	.site-name {
		font-weight: var(--weight-semibold);
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	.site-name a {
		color: inherit;
		text-decoration: none;
	}
	.site-name a:hover,
	.site-name a:focus-visible {
		text-decoration: underline;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
	}
	/* The path takes the space the other columns leave, and shortens with "…". */
	.path {
		width: 100%;
		max-width: 0;
		min-width: 120px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.col-acts {
		text-align: right;
	}
	.row-acts {
		display: flex;
		gap: 4px;
		justify-content: flex-end;
		align-items: center;
	}
	.small {
		font-size: var(--text-xs);
	}
</style>
