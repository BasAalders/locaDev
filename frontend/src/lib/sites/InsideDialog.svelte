<script lang="ts">
	import Button from 'family-ui/ui/Button.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import type { Inside } from '$lib/api';
	import { addLabel, ticked } from '$lib/sites/sites';

	interface Props {
		/** The folder that was chosen; null closes the dialog. */
		folder: string | null;
		inside: Inside | null;
		busy: boolean;
		onAdd: (paths: string[]) => void;
		onAddFolder: () => void;
		onCancel: () => void;
	}

	let { folder, inside, busy, onAdd, onAddFolder, onCancel }: Props = $props();

	/** Paths the owner unticked; everything else not yet a site is ticked. */
	let unticked = $state(new Set<string>());
	$effect(() => {
		if (folder) unticked = new Set();
	});

	const count = $derived(inside?.projects.length ?? 0);
	const chosen = $derived(inside ? ticked(inside.projects, unticked) : []);
	const folderName = $derived(folder?.split(/[\\/]/).filter(Boolean).pop() ?? '');

	function toggle(path: string, on: boolean) {
		const next = new Set(unticked);
		if (on) next.delete(path);
		else next.add(path);
		unticked = next;
	}
</script>

<Modal open={!!folder && !!inside} title="This folder holds {count} {count === 1 ? 'project' : 'projects'}" onclose={onCancel}>
	{#if inside}
		<p class="hint">
			Add the projects in <b>{folderName}</b> as their own sites. Windows asks once for permission to add their names.
		</p>
		<ul class="mt-3 flex max-h-72 flex-col gap-2 overflow-y-auto">
			{#each inside.projects as p (p.path)}
				<li>
					<label class="check">
						<input
							type="checkbox"
							checked={!p.added && !unticked.has(p.path)}
							disabled={p.added || busy}
							onchange={(e) => toggle(p.path, e.currentTarget.checked)}
						/>
						<span class:text-muted={p.added}>
							<span class="font-code">{p.name}</span>
							{#if p.added}<span class="muted">(already a site)</span>{/if}
						</span>
					</label>
				</li>
			{/each}
		</ul>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={onCancel} disabled={busy}>Cancel</Button>
		<Button variant="secondary" onclick={onAddFolder} disabled={busy}>Add the folder itself as one site</Button>
		<Button variant="primary" onclick={() => onAdd(chosen)} disabled={chosen.length === 0} loading={busy}>
			{addLabel(chosen.length)}
		</Button>
	{/snippet}
</Modal>
