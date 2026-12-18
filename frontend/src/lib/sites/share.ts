// Share to phone: what the Sites list and the details page show of a share.
import type { ShareView, SiteView } from '$lib/api';

export function shareLabel(v: ShareView): string {
	if (v.state === 'starting') return 'Sharing…';
	if (v.state === 'on') return 'Shared';
	return 'Sharing stopped';
}

/** Share (or Share again) is offered: not while a share starts or runs, nor during an update. */
export function canShare(site: Pick<SiteView, 'share'>, updating: boolean): boolean {
	if (updating) return false;
	return !site.share || site.share.state === 'stopped';
}
