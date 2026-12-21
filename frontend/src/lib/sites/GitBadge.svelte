<script lang="ts">
	// A site's branch and changed-file count, on rows, cards and Split.
	import GitBranch from '@lucide/svelte/icons/git-branch';
	import type { GitBrief } from '$lib/api';
	import { branchName } from './git';

	/** compact: only the changed count (Split's narrow list). */
	let { git, compact = false }: { git: GitBrief | undefined; compact?: boolean } = $props();
</script>

{#if git && (!compact || git.changed)}
	<span
		class="git"
		title={git.changed ? `On ${branchName(git)}, ${git.changed} changed file${git.changed === 1 ? '' : 's'}` : `On ${branchName(git)}, nothing changed`}
	>
		<GitBranch size={12} aria-hidden="true" />
		{#if !compact}<span class="name">{branchName(git)}</span>{/if}
		{#if git.changed}<span class="count"><span class="dot" aria-hidden="true"></span>{git.changed}</span>{/if}
	</span>
{/if}

<style>
	.git {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		max-width: 180px;
		font-weight: 400;
		vertical-align: middle;
		flex: none;
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		color: var(--text-muted);
		white-space: nowrap;
	}
	.name {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.count {
		display: inline-flex;
		align-items: center;
		gap: 3px;
		color: var(--warning-text);
	}
	.dot {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--warning);
	}
</style>
