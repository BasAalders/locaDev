import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

const { addFolder, addFolders, addLabel, chooseAdd, errorMessage, suggestName, summary, switchLabel, ticked } = await import('../../src/lib/sites/sites');

const site = (name: string, on = false) => ({ name, url: `https://${name}.bas`, path: `C:\\p\\${name}`, php: '8.4', kind: 'php' as const, on, services: [], share: null });

beforeEach(() => invoke.mockReset());

describe('sites view', () => {
	it('sites view shows off by default', () => {
		const list = [site('shop'), site('blog')];
		expect(summary(list)).toBe('2 sites · 0 on');
		expect(switchLabel(list[0]!)).toBe('Turn shop on');
		expect(summary([site('a', true)])).toBe('1 site · 1 on');
		expect(switchLabel(site('a', true))).toBe('Turn a off');
	});

	it('name clash opens the rename prompt with suggestion "shop-2"', async () => {
		invoke.mockRejectedValueOnce({ kind: 'taken', name: 'shop' });
		const r = await addFolder('C:\\p\\Shop');
		expect(invoke).toHaveBeenCalledWith('add_site', { path: 'C:\\p\\Shop', wanted: null });
		expect(r).toEqual({ kind: 'taken', name: 'shop', suggestion: 'shop-2' });
		expect(suggestName('shop-2')).toBe('shop-3');
		expect(suggestName('a-b')).toBe('a-b-2');
	});

	it('a folder name with no usable letters asks for a name', async () => {
		invoke.mockRejectedValueOnce({ kind: 'empty' });
		expect(await addFolder('D:\\日本語')).toEqual({ kind: 'empty' });
	});

	it('several dropped folders go in one call, problems named per folder', async () => {
		invoke.mockResolvedValueOnce([
			{ kind: 'added', name: 'blog' },
			{ kind: 'taken', name: 'shop' },
			{ kind: 'empty' },
			{ kind: 'error', message: 'no such folder' }
		]);
		const r = await addFolders(['C:\\p\\blog', 'C:\\p\\Shop', 'C:\\p\\---', 'C:\\gone']);
		expect(invoke).toHaveBeenCalledWith('add_sites', { paths: ['C:\\p\\blog', 'C:\\p\\Shop', 'C:\\p\\---', 'C:\\gone'] });
		expect(r.added).toEqual(['blog']);
		expect(r.problems).toEqual([
			'Shop: a site called shop already exists. Add it on its own to choose another name.',
			'---: no usable letters a-z or digits 0-9 for a name. Add it on its own to choose one.',
			'gone: no such folder'
		]);
	});

	it('a typed name is sent with the folder', async () => {
		invoke.mockResolvedValueOnce('shop-2');
		expect(await addFolder('C:\\p\\Shop', 'shop-2')).toEqual({ kind: 'added', name: 'shop-2' });
		expect(invoke).toHaveBeenCalledWith('add_site', { path: 'C:\\p\\Shop', wanted: 'shop-2' });
	});

	it('error toast shows Rust message', async () => {
		const msg = 'shop.bas was not added: Windows asked for permission to change the hosts file and it was not given.';
		invoke.mockRejectedValueOnce({ kind: 'error', message: msg });
		expect(await addFolder('C:\\p\\shop')).toEqual({ kind: 'error', message: msg });
		expect(errorMessage('plain string from Rust')).toBe('plain string from Rust');
		expect(errorMessage(new Error('boom'))).toBe('boom');
	});
});

describe('setup on the Sites page', () => {
	const st = (needed: boolean, first_run: boolean) => ({
		needed,
		first_run,
		busy_ports: [],
		nginx_running: true,
		error: null,
		warnings: []
	});
	it('only a first run sends the owner to setup; new tools are offered', async () => {
		const { setupAction } = await import('../../src/lib/sites/sites');
		expect(setupAction(st(true, true))).toBe('redirect');
		expect(setupAction(st(true, false))).toBe('offer');
		expect(setupAction(st(false, false))).toBe(null);
	});
});

const inner = (name: string, added = false) => ({ path: `C:\\p\\${name}`, name, added });

describe('add the projects inside', () => {
	it('project folder adds directly', async () => {
		invoke.mockResolvedValueOnce({ isProject: true, projects: [] });
		expect(await chooseAdd('C:\\p\\shop')).toEqual({ kind: 'one' });
		expect(invoke).toHaveBeenCalledWith('look_inside', { path: 'C:\\p\\shop' });
	});

	it('plain folder without projects adds directly', async () => {
		invoke.mockResolvedValueOnce({ isProject: false, projects: [] });
		expect(await chooseAdd('C:\\p')).toEqual({ kind: 'one' });
	});

	it('folder of projects asks', async () => {
		const inside = { isProject: false, projects: [inner('blog'), inner('shop')] };
		invoke.mockResolvedValueOnce(inside);
		expect(await chooseAdd('C:\\p')).toEqual({ kind: 'inside', inside });
	});

	it('look failure falls back to add', async () => {
		invoke.mockRejectedValueOnce("C:\\x can't be read");
		expect(await chooseAdd('C:\\x')).toEqual({ kind: 'error', message: "C:\\x can't be read" });
	});

	it('ticked skips added and unticked', () => {
		const list = [inner('blog'), inner('crm', true), inner('shop')];
		expect(ticked(list, new Set(['C:\\p\\shop']))).toEqual(['C:\\p\\blog']);
		expect(ticked([inner('a', true), inner('b', true)], new Set())).toEqual([]);
	});

	it('addLabel counts sites', () => {
		expect(addLabel(1)).toBe('Add 1 site');
		expect(addLabel(7)).toBe('Add 7 sites');
	});
});
