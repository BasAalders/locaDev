import { describe, expect, it } from 'vitest';
import type { GitStatus } from '$lib/api';
import { branchName, changeWord, syncText } from '$lib/sites/git';

const st = (over: Partial<GitStatus>): GitStatus => ({
	branch: 'main',
	upstream: 'origin/main',
	upstream_gone: false,
	ahead: 0,
	behind: 0,
	no_commits: false,
	changed: 0,
	files: [],
	...over
});

describe('branchName', () => {
	it('says detached for no branch', () => {
		expect(branchName({ branch: 'main', changed: 0 })).toBe('main');
		expect(branchName({ branch: null, changed: 2 })).toBe('detached');
	});
});

describe('syncText', () => {
	it('says how the branch stands against its upstream', () => {
		expect(syncText(st({}))).toBe('Up to date with origin/main');
		expect(syncText(st({ ahead: 2 }))).toBe('2 ahead of origin/main');
		expect(syncText(st({ ahead: 1, behind: 3 }))).toBe('1 ahead, 3 behind origin/main');
		expect(syncText(st({ behind: 3 }))).toBe('3 behind origin/main');
		expect(syncText(st({ upstream: null }))).toBe('No upstream branch');
		expect(syncText(st({ upstream_gone: true }))).toBe('origin/main is gone on the remote');
		expect(syncText(st({ no_commits: true, upstream: null }))).toBe('No commits yet');
		expect(syncText(st({ branch: null, upstream: null }))).toBe('Detached HEAD: not on a branch');
	});
});

describe('changeWord', () => {
	it('turns status letters into a word', () => {
		expect(changeWord('??')).toBe('new');
		expect(changeWord(' M')).toBe('changed');
		expect(changeWord('M ')).toBe('changed');
		expect(changeWord('A ')).toBe('added');
		expect(changeWord(' D')).toBe('deleted');
		expect(changeWord('R ')).toBe('renamed');
		expect(changeWord('UU')).toBe('conflict');
		expect(changeWord('AA')).toBe('conflict');
	});
});
