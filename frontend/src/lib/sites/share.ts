// Share to phone: what the Sites list and the details page show of a share.
import type { ShareView, SiteView } from '$lib/api';

export function shareLabel(v: ShareView): string {
	if (v.state === 'starting') return 'Sharing…';
	if (v.state === 'on') return 'Shared';
	return 'Sharing stopped';
}

/** Share (or Share again) is offered: not while a share starts or runs, nor during an update. */
export function canShare(site: Pick<SiteView, 'share' | 'kind'>, updating: boolean): boolean {
	if (updating) return false;
	// Not in M6 (M6 design, Non-goals); the core refuses it too.
	if (site.kind === 'node' || site.kind === 'wordpress' || site.kind === 'proxy') return false;
	return !site.share || site.share.state === 'stopped';
}

/** The page's address without `share=1`, so Back to it does not share again; null if it has none. */
export function withoutShareParam(url: URL): string | null {
	if (!url.searchParams.has('share')) return null;
	const params = new URLSearchParams(url.searchParams);
	params.delete('share');
	const q = params.toString();
	return url.pathname + (q ? `?${q}` : '');
}
