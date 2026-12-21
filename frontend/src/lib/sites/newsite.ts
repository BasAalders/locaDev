// New site (Laravel site, Node app) page logic, kept out of the components so it can be tested.
import type { NewSiteView, NodeTemplate, Step, StepState } from '$lib/api';

/** New Node app's frameworks, in the dialog's order. */
export const NODE_TEMPLATES: { value: NodeTemplate; label: string }[] = [
	{ value: 'next', label: 'Next.js' },
	{ value: 'nuxt', label: 'Nuxt' },
	{ value: 'vite-react', label: 'Vite + React' },
	{ value: 'vite-vue', label: 'Vite + Vue' },
	{ value: 'vite-svelte', label: 'Vite + Svelte' }
];

/** The progress page's title. */
export function jobTitle(v: NewSiteView | null): string {
	if (!v) return 'New site';
	const what = v.kind === 'node' ? 'New Node app' : v.kind === 'wordpress' ? 'New WordPress site' : 'New Laravel site';
	return `${what} ${v.target.name}`;
}

const WORDS: Record<StepState, string> = {
	pending: 'waiting',
	running: 'running',
	done: 'done',
	failed: 'failed',
	cancelled: 'cancelled'
};

export function stepWord(state: StepState): string {
	return WORDS[state];
}

/** The step whose output shows: the picked one, else the one running, else
 * the one that failed or was cancelled, else the last one done. */
export function shownStep(view: NewSiteView, picked: Step | null): Step {
	if (picked && view.steps.some((s) => s.id === picked)) return picked;
	const find = (...states: StepState[]) => view.steps.find((s) => states.includes(s.state))?.id;
	const done = view.steps.filter((s) => s.state === 'done');
	return (
		find('running') ??
		find('failed', 'cancelled') ??
		done[done.length - 1]?.id ??
		view.steps[0]?.id ??
		'create'
	);
}

export type Outcome = 'running' | 'done' | 'failed' | 'cancelled' | 'added' | 'deleted';

export function outcome(view: NewSiteView): Outcome {
	if (view.running) return 'running';
	if (view.added) return 'added';
	if (view.deleted) return 'deleted';
	if (view.steps.some((s) => s.state === 'cancelled')) return 'cancelled';
	if (view.error) return 'failed';
	return 'done';
}

/** Whether leaving the progress page may let go of the job: only once nothing
 * is left to choose. A failed or cancelled job with its folder keeps Delete
 * folder and Add as site anyway until the owner picks one or Keep folder. */
export function letGoOnLeave(view: NewSiteView): boolean {
	if (view.running || view.deleting) return false;
	if (view.added || view.deleted) return true;
	return !view.folder_exists;
}

/** Cancel is offered while the job runs, except during Add site: Windows'
 * permission prompt can't be taken back, so the site would be added anyway. */
export function canCancel(view: NewSiteView): boolean {
	return view.running && !view.steps.some((s) => s.id === 'add-site' && s.state === 'running');
}
