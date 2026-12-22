import { describe, expect, it } from 'vitest';
import type { ImportPreview, NewSiteView } from '$lib/api';
import { bringInFailedNote, bringInWarnings, importStepLabels, wpDefaults } from '$lib/sites/wordpress';
import { jobTitle } from '$lib/sites/newsite';

describe('wpDefaults', () => {
	it('builds the title and admin from the name', () => {
		expect(wpDefaults('my-blog')).toEqual({ title: 'My blog', admin_user: 'admin', admin_email: 'admin@my-blog.bas' });
		expect(wpDefaults('blog')).toEqual({ title: 'Blog', admin_user: 'admin', admin_email: 'admin@blog.bas' });
		expect(wpDefaults('').title).toBe('');
	});
});

describe('bringInWarnings', () => {
	const p: ImportPreview = {
		old: 'https://www.myblog.nl',
		new: 'https://blog.bas',
		database: 'blog',
		address_fixes: [{ key: 'WP_HOME', now: 'https://www.myblog.nl' }]
	};
	it('names the database and the address wp-config.php sets', () => {
		expect(bringInWarnings(p)).toEqual([
			'This replaces everything in the database "blog".',
			'wp-config.php sets the address to https://www.myblog.nl'
		]);
	});
	it('says each address once, and the cookie domain', () => {
		const more: ImportPreview = {
			...p,
			address_fixes: [
				{ key: 'WP_HOME', now: 'https://www.myblog.nl' },
				{ key: 'WP_SITEURL', now: 'https://www.myblog.nl' },
				{ key: 'COOKIE_DOMAIN', now: 'www.myblog.nl' }
			]
		};
		expect(bringInWarnings(more)).toEqual([
			'This replaces everything in the database "blog".',
			'wp-config.php sets the address to https://www.myblog.nl',
			'wp-config.php sets the cookie domain to www.myblog.nl'
		]);
		expect(bringInWarnings({ ...p, address_fixes: [] })).toEqual(['This replaces everything in the database "blog".']);
	});
});

describe('importStepLabels', () => {
	it('puts Fix wp-config.php second when chosen', () => {
		expect(importStepLabels(false).map((s) => s.id)).toEqual(['backup', 'load', 'change-address', 'flush']);
		expect(importStepLabels(true).map((s) => s.id)).toEqual(['backup', 'fix-config', 'load', 'change-address', 'flush']);
		expect(importStepLabels(true)[1]!.label).toBe('Fix wp-config.php');
	});
});

describe('jobTitle', () => {
	it('names a WordPress job', () => {
		const v = { kind: 'wordpress', target: { name: 'blog' } } as unknown as NewSiteView;
		expect(jobTitle(v)).toBe('New WordPress site blog');
	});
});

describe('bringInFailedNote', () => {
	it('says the data is in when only Flush failed', () => {
		expect(bringInFailedNote({ backup: 'done', load: 'done', 'change-address': 'done', flush: 'failed' })).toBe(
			'The data is already in: only clearing the caches failed. You can keep it, or put the old database back.'
		);
	});
	it('offers the old database (and wp-config.php) after Load', () => {
		expect(bringInFailedNote({ backup: 'done', load: 'failed' })).toBe('The database was changed. You can put the old one back.');
		expect(bringInFailedNote({ backup: 'done', 'fix-config': 'done', load: 'done', 'change-address': 'failed' })).toBe(
			'The database was changed. You can put the old one back, with the old wp-config.php.'
		);
	});
	it('says nothing changed before Load', () => {
		expect(bringInFailedNote({ backup: 'failed' })).toBe('Nothing was changed.');
	});
});
