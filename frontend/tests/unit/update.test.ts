import { describe, expect, it, vi } from 'vitest';
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
const { ago } = await import('../../src/lib/update');

describe('update', () => {
	it('last check reads in plain words', () => {
		expect(ago(null)).toBe('not yet');
		expect(ago(1000, 1030)).toBe('just now');
		expect(ago(1000, 1000 + 300)).toBe('5 min ago');
		expect(ago(1000, 1000 + 7200)).toBe('2 h ago');
	});
});
