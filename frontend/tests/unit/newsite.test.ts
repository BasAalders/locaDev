import { describe, expect, it } from 'vitest';
import { canCancel, letGoOnLeave, outcome, shownStep, stepWord } from '$lib/sites/newsite';
import type { NewSiteView, StepState, StepView } from '$lib/api';

function view(states: Partial<Record<StepView['id'], StepState>>, over: Partial<NewSiteView> = {}): NewSiteView {
	const ids: StepView['id'][] = ['create', 'database', 'npm-install', 'build', 'migrate', 'add-site'];
	return {
		target: { name: 'shop', url: 'https://shop.bas', folder: 'C:\\Sites\\shop', database: 'shop' },
		steps: ids.map((id) => ({ id, label: id, state: states[id] ?? 'pending' })),
		running: true,
		error: null,
		added: false,
		deleted: false,
		folder_exists: true,
		deleting: false,
		...over
	};
}

describe('new site progress', () => {
	it('shows the running step, else the failed one', () => {
		expect(shownStep(view({ create: 'done', database: 'running' }), null)).toBe('database');
		expect(shownStep(view({ create: 'done', database: 'failed' }, { running: false }), null)).toBe('database');
		expect(shownStep(view({ create: 'cancelled' }, { running: false }), null)).toBe('create');
	});

	it('shows the last done step when nothing runs or failed', () => {
		expect(shownStep(view({ create: 'done', database: 'done' }), null)).toBe('database');
		expect(shownStep(view({}), null)).toBe('create');
	});

	it('a picked step wins', () => {
		expect(shownStep(view({ create: 'done', database: 'running' }), 'create')).toBe('create');
	});

	it('outcome reads added and deleted before failed', () => {
		expect(outcome(view({}, { running: false, added: true, error: 'x' }))).toBe('added');
		expect(outcome(view({}, { running: false, deleted: true, error: 'x' }))).toBe('deleted');
		expect(outcome(view({ create: 'cancelled' }, { running: false, error: 'Cancelled.' }))).toBe('cancelled');
		expect(outcome(view({ create: 'failed' }, { running: false, error: 'boom' }))).toBe('failed');
		expect(outcome(view({}))).toBe('running');
	});

	it('step words are plain', () => {
		expect(stepWord('pending')).toBe('waiting');
		expect(stepWord('running')).toBe('running');
		expect(stepWord('done')).toBe('done');
		expect(stepWord('failed')).toBe('failed');
		expect(stepWord('cancelled')).toBe('cancelled');
	});

	it('leaving the page keeps a failed job whose folder still has choices', () => {
		const failed = view({ create: 'done', build: 'failed' }, { running: false, error: 'npm failed' });
		expect(letGoOnLeave(failed)).toBe(false);
		expect(letGoOnLeave({ ...failed, deleting: true })).toBe(false);
		expect(letGoOnLeave(view({ create: 'cancelled' }, { running: false }))).toBe(false);
		// Nothing left to choose: let go.
		expect(letGoOnLeave({ ...failed, folder_exists: false })).toBe(true);
		expect(letGoOnLeave(view({}, { running: false, added: true }))).toBe(true);
		expect(letGoOnLeave(view({}, { running: false, deleted: true, folder_exists: false }))).toBe(true);
		expect(letGoOnLeave(view({ create: 'running' }))).toBe(false);
	});

	it('offers Cancel while a step runs, not during Add site', () => {
		expect(canCancel(view({ create: 'running' }))).toBe(true);
		expect(canCancel(view({ create: 'done', 'add-site': 'running' }))).toBe(false);
		expect(canCancel(view({ create: 'failed' }, { running: false }))).toBe(false);
	});
});
