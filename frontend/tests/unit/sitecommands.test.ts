import { describe, expect, it } from 'vitest';
import type { Script } from '$lib/api';
import { doneToast, scriptGroups, toCommand } from '$lib/sites/sitecommands';

const s = (source: 'npm' | 'composer', name: string): Script => ({ source, name });

describe('scriptGroups', () => {
	it('groups by source, npm first, leaving out empty groups', () => {
		expect(scriptGroups([s('composer', 'test'), s('npm', 'build'), s('npm', 'dev')])).toEqual([
			{ title: 'npm', scripts: [s('npm', 'build'), s('npm', 'dev')] },
			{ title: 'Composer', scripts: [s('composer', 'test')] }
		]);
		expect(scriptGroups([s('composer', 'lint')]).map((g) => g.title)).toEqual(['Composer']);
		expect(scriptGroups([])).toEqual([]);
	});
});

describe('toCommand', () => {
	it('turns a script into what run_site_command takes', () => {
		expect(toCommand(s('npm', 'build'))).toEqual({ kind: 'npm', script: 'build' });
		expect(toCommand(s('composer', 'test'))).toEqual({ kind: 'composer', script: 'test' });
	});
});

describe('doneToast', () => {
	it('says how the command ended', () => {
		expect(doneToast({ label: 'npm run build', ok: true, stopped: false })).toEqual({ tone: 'ok', title: 'npm run build finished' });
		expect(doneToast({ label: 'npm run build', ok: false, stopped: false })).toEqual({ tone: 'bad', title: 'npm run build failed' });
		expect(doneToast({ label: 'npm run build', ok: false, stopped: true })).toEqual({ tone: 'info', title: 'npm run build was stopped' });
	});
});
