import { describe, expect, it } from 'vitest';
import type { ShareView, SiteView } from '$lib/api';
import { canShare, shareLabel, withoutShareParam } from '$lib/sites/share';

const view = (state: ShareView['state']): ShareView => ({
	state,
	url: state === 'starting' ? null : 'https://brave-lion-x7.trycloudflare.com',
	qr_svg: null,
	vite: false,
	vite_changed: false,
	error: null
});

const site = (share: ShareView | null): SiteView => ({
	name: 'shop',
	url: 'https://shop.bas',
	path: 'C:\\Sites\\shop',
	php: '8.4',
	kind: 'laravel',
	on: true,
	services: [],
	share
});

describe('shareLabel', () => {
	it('names each state in plain words', () => {
		expect(shareLabel(view('starting'))).toBe('Sharing…');
		expect(shareLabel(view('on'))).toBe('Shared');
		expect(shareLabel(view('stopped'))).toBe('Sharing stopped');
	});
});

describe('canShare', () => {
	it('is true for a site that is not shared, on or off', () => {
		expect(canShare(site(null), false)).toBe(true);
		expect(canShare(site(null), false)).toBe(true);
	});
	it('is false while starting, while on, and while an update runs', () => {
		expect(canShare(site(view('starting')), false)).toBe(false);
		expect(canShare(site(view('on')), false)).toBe(false);
		expect(canShare(site(null), true)).toBe(false);
	});
	it('is true again once sharing stopped (Share again)', () => {
		expect(canShare(site(view('stopped')), false)).toBe(true);
		expect(canShare(site(view('stopped')), true)).toBe(false);
	});
});

describe('withoutShareParam', () => {
	it('drops share=1 so going back to the page does not share again', () => {
		expect(withoutShareParam(new URL('http://x/site?name=shop&share=1'))).toBe('/site?name=shop');
		expect(withoutShareParam(new URL('http://x/site?share=1&name=my%20shop'))).toBe('/site?name=my+shop');
	});
	it('is null when there is nothing to drop', () => {
		expect(withoutShareParam(new URL('http://x/site?name=shop'))).toBeNull();
	});
});
