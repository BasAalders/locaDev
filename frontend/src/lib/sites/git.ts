// Git on sites: words for what `git status` says.
import type { GitBrief, GitStatus } from '$lib/api';

export function branchName(g: GitBrief): string {
	return g.branch ?? 'detached';
}

/** The branch against its upstream: "1 ahead, 3 behind origin/main". */
export function syncText(s: GitStatus): string {
	if (s.no_commits) return 'No commits yet';
	if (!s.branch) return 'Detached HEAD: not on a branch';
	if (!s.upstream) return 'No upstream branch';
	if (s.upstream_gone) return `${s.upstream} is gone on the remote`;
	const parts: string[] = [];
	if (s.ahead) parts.push(`${s.ahead} ahead`);
	if (s.behind) parts.push(`${s.behind} behind`);
	if (!parts.length) return `Up to date with ${s.upstream}`;
	return `${parts.join(', ')} ${s.behind ? '' : 'of '}${s.upstream}`;
}

/** A word for git's two status letters. */
export function changeWord(code: string): string {
	if (code === '??') return 'new';
	if (code.includes('U') || code === 'AA' || code === 'DD') return 'conflict';
	if (code.includes('R')) return 'renamed';
	if (code.includes('D')) return 'deleted';
	if (code.includes('A')) return 'added';
	return 'changed';
}
