<script lang="ts">
	// Sites: Add folder, then the sites in the chosen layout (design §6.14):
	// List (mockup A, a row each), Cards (B) or Split (C: the list on the
	// left, the chosen site's details on the right).
	import { onMount, untrack } from 'svelte';
	import { goto, replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import { listen } from '@tauri-apps/api/event';
	import { getCurrentWebview } from '@tauri-apps/api/webview';
	import { open as pickFolder } from '@tauri-apps/plugin-dialog';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import Download from '@lucide/svelte/icons/download';
	import FolderPlus from '@lucide/svelte/icons/folder-plus';
	import Globe from '@lucide/svelte/icons/globe';
	import Plus from '@lucide/svelte/icons/plus';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import LayoutMenu from 'family-ui/appearance/LayoutMenu.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { appearance, layoutFor } from '$lib/appearance/settings';
	import {
		gitOverview,
		listSites,
		type GitBrief,
		newSiteStatus,
		type Inside,
		type NewSiteView,
		openFolder,
		openInPhpStorm,
		openTerminal,
		openSite,
		removeSite,
		setSiteOn,
		setupStatus,
		startServices,
		type SetupStatus,
		type SiteView
	} from '$lib/api';
	import NewSiteDialog from '$lib/sites/NewSiteDialog.svelte';
	import NewNodeDialog from '$lib/sites/NewNodeDialog.svelte';
	import NewChooser from '$lib/sites/NewChooser.svelte';
	import NewWpDialog from '$lib/sites/NewWpDialog.svelte';
	import NewProxyDialog from '$lib/sites/NewProxyDialog.svelte';
	import SiteRow from '$lib/sites/SiteRow.svelte';
	import SiteCard from '$lib/sites/SiteCard.svelte';
	import GitBadge from '$lib/sites/GitBadge.svelte';
	import KindBadge from '$lib/sites/KindBadge.svelte';
	import SiteDetails from '$lib/sites/SiteDetails.svelte';
	import { pickSelected } from '$lib/sites/layout';
	import InsideDialog from '$lib/sites/InsideDialog.svelte';
	import { update } from '$lib/update';
	import { addFolder, addFolders, chooseAdd, errorMessage, setupAction, summary } from '$lib/sites/sites';

	let sites = $state<SiteView[] | null>(null);
	let loadError = $state<string | null>(null);
	let status = $state<SetupStatus | null>(null);
	let busy = $state<Record<string, boolean>>({});
	let adding = $state(false);
	let starting = $state(false);
	/** The New site chooser, then the dialog it picked. */
	let newOpen = $state(false);
	let laravelOpen = $state(false);
	let nodeOpen = $state(false);
	let wpOpen = $state(false);
	let proxyOpen = $state(false);
	/** A New site job, while it runs or waits to be looked at. */
	let making = $state<NewSiteView | null>(null);

	// Name clash: ask for another name.
	let inside = $state<{ path: string; inside: Inside } | null>(null);
	let rename = $state<{ path: string; taken: string | null; value: string; error: string | null } | null>(null);
	// Remove: confirm first.
	let removing = $state<SiteView | null>(null);

	const chosenView = $derived(layoutFor($appearance, 'sites').options.view ?? 'list');
	// Split needs room for two columns; narrower windows show the List.
	let width = $state(1200);
	const view = $derived(chosenView === 'split' && width < 900 ? 'list' : chosenView);

	// Split: the chosen site is kept in the URL (/?site=shop).
	let wanted = $state<string | null>(page.url.searchParams.get('site'));
	const selected = $derived(sites ? pickSelected(sites.map((s) => s.name), wanted) : null);

	function select(name: string) {
		wanted = name;
		replaceState(`/?site=${encodeURIComponent(name)}`, {});
	}

	/** The same actions for a row and a card. */
	function actions(site: SiteView) {
		return {
			site,
			git: gitMap[site.name],
			busy: !!busy[site.name],
			updating: !!$update?.running,
			ontoggle: (on: boolean) => toggle(site, on),
			onopen: () => act(() => openSite(site.name), "The site didn't open"),
			onshare: () => goto(`/site?name=${encodeURIComponent(site.name)}${site.share ? '' : '&share=1'}`),
			onfolder: () => act(() => openFolder(site.name), "The folder didn't open"),
			onterminal: () => act(() => openTerminal(site.name), "The terminal didn't open"),
			onphpstorm: () => act(() => openInPhpStorm(site.name), "PhpStorm didn't open"),
			onremove: () => (removing = site)
		};
	}

	// Git per site: read every 30 s while this page is open, and on focus.
	let gitMap = $state<Record<string, GitBrief>>({});
	async function loadGit() {
		try {
			gitMap = await gitOverview();
		} catch {
			// Without git nothing is shown; the next round tries again.
		}
	}

	async function load() {
		loadError = null;
		try {
			sites = await listSites();
			status = await setupStatus();
			making = await newSiteStatus();
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	async function add(path: string, wanted?: string) {
		adding = true;
		const r = await addFolder(path, wanted);
		adding = false;
		if (r.kind === 'added') {
			rename = null;
			toast('ok', `${r.name}.bas added`, 'It is off. Turn it on to serve it.');
		} else if (r.kind === 'taken') {
			if (rename) rename.error = `${r.name} is taken too. Try another name.`;
			else rename = { path, taken: r.name, value: r.suggestion, error: null };
		} else if (r.kind === 'empty') {
			if (rename) rename.error = 'Use letters a-z, digits 0-9 or -.';
			else rename = { path, taken: null, value: '', error: null };
		} else {
			rename = null;
			toast('bad', "The folder wasn't added", r.message);
		}
		await load();
	}

	async function addMany(paths: string[]) {
		adding = true;
		try {
			const r = await addFolders(paths);
			if (r.added.length > 0)
				toast('ok', `${r.added.map((n) => `${n}.bas`).join(', ')} added`, 'They are off. Turn them on to serve them.');
			if (r.problems.length > 0) toast('bad', 'Some folders were not added', r.problems.join(' '));
		} catch (e) {
			toast('bad', "The folders weren't added", errorMessage(e));
		} finally {
			adding = false;
		}
		await load();
	}

	/** Add folder: a folder that holds projects asks first (design 2026-12-18). */
	async function startAdd(path: string) {
		adding = true;
		const c = await chooseAdd(path);
		adding = false;
		// Can't look inside: add the folder as before; adding reports its own problem.
		if (c.kind === 'inside') inside = { path, inside: c.inside };
		else await add(path);
	}

	async function chooseFolder() {
		const picked = await pickFolder({ directory: true, multiple: false, title: 'Add a folder as a site' });
		if (typeof picked === 'string') await startAdd(picked);
	}

	async function toggle(site: SiteView, on: boolean) {
		busy[site.name] = true;
		try {
			await setSiteOn(site.name, on);
		} catch (e) {
			toast('bad', `${site.name} could not be turned ${on ? 'on' : 'off'}`, errorMessage(e));
		}
		busy[site.name] = false;
		await load();
	}

	async function confirmRemove() {
		const site = removing;
		if (!site) return;
		removing = null;
		busy[site.name] = true;
		try {
			await removeSite(site.name);
			toast('ok', `${site.name}.bas removed`, 'The folder itself was not touched.');
		} catch (e) {
			toast('bad', `${site.name} was not removed`, errorMessage(e));
		}
		busy[site.name] = false;
		await load();
	}

	async function act(f: () => Promise<void>, what: string) {
		try {
			await f();
		} catch (e) {
			toast('bad', what, errorMessage(e));
		}
	}

	async function retryStart() {
		starting = true;
		await act(startServices, "The web server didn't start");
		starting = false;
		await load();
	}

	// "New site" on the empty /new page and in the command palette come here
	// with ?new=1; "Add folder" in the palette with ?add=1. Also while this
	// page is already open, so it follows the URL, not only the first visit.
	$effect(() => {
		const q = page.url.searchParams;
		const want = q.get('new') === '1' ? 'new' : q.get('add') === '1' ? 'add' : null;
		if (!want) return;
		untrack(() => {
			void goto('/', { replaceState: true, noScroll: true });
			if (want === 'new') newOpen = true;
			else void chooseFolder();
		});
	});

	onMount(() => {
		const stops: Array<() => void> = [];
		void (async () => {
			try {
				const s = await setupStatus();
				if (setupAction(s) === 'redirect') {
					await goto('/setup', { replaceState: true });
					return;
				}
			} catch {
				// load() shows the error.
			}
			await load();
			void loadGit();
		})();
		const gitTimer = setInterval(() => void loadGit(), 30_000);
		const onFocus = () => void loadGit();
		window.addEventListener('focus', onFocus);
		stops.push(() => {
			clearInterval(gitTimer);
			window.removeEventListener('focus', onFocus);
		});
		void listen('sites-changed', () => void load()).then((u) => stops.push(u));
		void listen('new-site-changed', () => void load()).then((u) => stops.push(u));
		void listen<string>('site-error', (e) => toast('bad', 'A site could not be turned on', e.payload)).then((u) =>
			stops.push(u)
		);
		// One dropped folder: like Add folder. Several: added together, one Windows prompt.
		void getCurrentWebview()
			.onDragDropEvent(async (e) => {
				if (e.payload.type !== 'drop') return;
				const paths = e.payload.paths;
				if (paths.length === 1) return startAdd(paths[0]!);
				if (paths.length > 1) await addMany(paths);
			})
			.then((u) => stops.push(u));
		return () => stops.forEach((s) => s());
	});
</script>

<svelte:window bind:innerWidth={width} />

<div class="page">
	<div class="page-head">
		<div>
			<h1>Sites</h1>
			<p>{sites ? summary(sites) : 'Each folder you add becomes https://<name>.bas.'}</p>
		</div>
		<div class="row">
			<LayoutMenu slot="sites" />
			<Button variant="secondary" icon={Plus} disabled={!!making?.running} title={making?.running ? 'A new site is being made' : undefined} onclick={() => (newOpen = true)}>New site</Button>
			<Button variant="primary" icon={FolderPlus} loading={adding} onclick={chooseFolder}>Add folder</Button>
		</div>
	</div>

	{#if making}
		<Alert tone={making.running ? 'info' : making.added ? 'success' : making.deleted ? 'info' : 'warning'} title={making.running ? `Making ${making.target.name}…` : `New site ${making.target.name}`}>
			<p>
				{#if making.running}Its steps and their output are on the progress page.
				{:else if making.added}{making.target.name}.bas is ready.
				{:else if making.deleted}The folder was deleted.
				{:else}It was not finished: {making.error}{/if}
			</p>
			{#snippet action()}
				<Button size="sm" onclick={() => goto('/new')}>{making?.running ? 'Show progress' : 'Show'}</Button>
			{/snippet}
		</Alert>
	{/if}

	{#if status && setupAction(status) === 'offer'}
		<Alert tone="info" title="locaDev needs a few more tools">
			<p>Your sites are served as before. Services (MariaDB, Meilisearch, Redis), Mail and dev processes need Composer, Node, MariaDB, Meilisearch, Redis and Mailpit, Share needs cloudflared, and WordPress sites need WP-CLI. Setup downloads the missing ones.</p>
			{#snippet action()}
				<Button size="sm" variant="primary" icon={Download} onclick={() => goto('/setup')}>Set up</Button>
			{/snippet}
		</Alert>
	{/if}

	{#if status?.warnings.length}
		<Alert tone="warning" title="locaDev started with a problem">
			{#each status.warnings as w, i (i)}
				<p>{w}</p>
			{/each}
		</Alert>
	{/if}

	{#if status && setupAction(status) !== 'redirect' && !status.nginx_running}
		<Alert tone="warning" title="The web server is not running">
			<p>{status.error ?? 'Sites cannot be reached until it runs.'}</p>
			{#if status.busy_ports.length}
				<p>Ports in use by another program: {status.busy_ports.map((p) => p.port).join(', ')}.</p>
			{/if}
			{#snippet action()}
				<Button size="sm" icon={RefreshCw} loading={starting} onclick={retryStart}>Try again</Button>
			{/snippet}
		</Alert>
	{/if}

	{#if loadError || !sites || sites.length === 0}
		<div class="card">
			{#if loadError}
				<EmptyState icon={CircleX} tone="danger" title="The sites didn't load">
					{loadError}
					{#snippet actions()}
						<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
					{/snippet}
				</EmptyState>
			{:else if !sites}
				<div class="card-body stack-14" aria-label="Loading sites">
					{#each [0, 1, 2] as i (i)}<Skeleton height="36px" />{/each}
				</div>
			{:else}
				<EmptyState icon={Globe} title="No sites yet">
					Add a project folder, or drop one on this window. It becomes https://&lt;name&gt;.bas and starts off.
					{#snippet actions()}
						<Button size="sm" variant="secondary" icon={Plus} disabled={!!making?.running} onclick={() => (newOpen = true)}>New site</Button>
						<Button size="sm" variant="primary" icon={FolderPlus} loading={adding} onclick={chooseFolder}>Add folder</Button>
					{/snippet}
				</EmptyState>
			{/if}
		</div>
	{:else if view === 'cards'}
		<div class="cards" aria-label="Sites">
			{#each sites as site (site.name)}
				<SiteCard {...actions(site)} />
			{/each}
		</div>
	{:else if view === 'split' && selected}
		<div class="split">
			<nav class="card split-list" aria-label="Sites">
				{#each sites as site (site.name)}
					<button type="button" class="split-item" aria-current={site.name === selected ? 'true' : undefined} onclick={() => select(site.name)}>
						<span class="dot" class:on={site.on} role="img" aria-label={site.on ? 'On' : 'Off'}></span>
						<span class="split-name">{site.name}</span>
						<KindBadge kind={site.kind} />
						<GitBadge git={gitMap[site.name]} compact />
						{#if site.share}<span class="split-badge">{site.share.state === 'on' ? 'shared' : site.share.state === 'starting' ? 'sharing…' : 'share stopped'}</span>{/if}
					</button>
				{/each}
			</nav>
			<section class="split-details" aria-label="Details of {selected}">
				<SiteDetails name={selected} compact />
			</section>
		</div>
	{:else}
		<div class="card">
			<div class="table-wrap">
				<table class="table">
					<thead>
						<tr><th>On</th><th>Site</th><th>Folder</th><th>PHP</th><th><span class="sr-only">Actions</span></th></tr>
					</thead>
					<tbody>
						{#each sites as site (site.name)}
							<SiteRow {...actions(site)} />
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	{/if}
</div>

<Modal open={!!rename} title={rename?.taken ? "Choose another name" : "Choose a name"} onclose={() => (rename = null)}>
	{#if rename}
		<form
			id="rename-form"
			class="form"
			onsubmit={(e) => {
				e.preventDefault();
				if (rename) void add(rename.path, rename.value);
			}}
		>
			{#if rename.taken}
				<p class="hint">A site called <b>{rename.taken}</b> already exists. This folder needs its own name.</p>
			{:else}
				<p class="hint">This folder's name has no letters a-z or digits 0-9 to make a site name from. Choose one.</p>
			{/if}
			<Input id="site-name" label="Site name" mono bind:value={rename.value} error={rename.error} hint="Becomes https://{rename.value || '…'}.bas" />
		</form>
	{/if}
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (rename = null)}>Cancel</Button>
		<Button variant="primary" type="submit" form="rename-form" loading={adding}>Add site</Button>
	{/snippet}
</Modal>

<Modal open={!!removing} title="Remove {removing?.name ?? ''}.bas?" onclose={() => (removing = null)}>
	<p>The site stops and its name leaves the hosts file (Windows asks for permission). The folder and its files stay as they are.</p>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (removing = null)}>Cancel</Button>
		<Button variant="danger" onclick={confirmRemove}>Remove</Button>
	{/snippet}
</Modal>

<InsideDialog
	folder={inside?.path ?? null}
	inside={inside?.inside ?? null}
	busy={adding}
	onAdd={async (paths) => {
		inside = null;
		await addMany(paths);
	}}
	onAddFolder={async () => {
		const path = inside?.path;
		inside = null;
		if (path) await add(path);
	}}
	onCancel={() => (inside = null)}
/>

<NewChooser
	bind:open={newOpen}
	onclose={() => (newOpen = false)}
	onpick={(k) =>
		k === 'node' ? (nodeOpen = true) : k === 'wordpress' ? (wpOpen = true) : k === 'proxy' ? (proxyOpen = true) : (laravelOpen = true)}
/>
<NewSiteDialog bind:open={laravelOpen} onclose={() => (laravelOpen = false)} />
<NewNodeDialog bind:open={nodeOpen} onclose={() => (nodeOpen = false)} />
<NewWpDialog bind:open={wpOpen} onclose={() => (wpOpen = false)} />
<NewProxyDialog bind:open={proxyOpen} onclose={() => (proxyOpen = false)} />

<style>
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
		gap: 16px;
	}
	.split {
		display: grid;
		grid-template-columns: 280px minmax(0, 1fr);
		gap: var(--space-6);
		align-items: start;
	}
	.split-list {
		position: sticky;
		top: 0;
		display: grid;
		gap: 2px;
		padding: 8px;
		max-height: calc(100dvh - 160px);
		overflow: auto;
	}
	.split-item {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 100%;
		padding: 9px 10px;
		border: 0;
		border-radius: var(--radius-md);
		background: transparent;
		color: var(--text);
		font: inherit;
		font-size: var(--text-sm);
		text-align: left;
		cursor: pointer;
	}
	.split-item:hover {
		background: var(--bg-subtle);
	}
	.split-item[aria-current='true'] {
		background: var(--bg-subtle);
		font-weight: var(--weight-semibold);
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.split-item:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.split-name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.dot {
		flex: none;
		width: 8px;
		height: 8px;
		border-radius: 50%;
		border: 1.5px solid var(--text-faint);
		box-sizing: border-box;
	}
	.dot.on {
		border: 0;
		background: var(--success);
	}
	.split-badge {
		margin-left: auto;
		flex: none;
		font-size: var(--text-xs);
		font-weight: var(--weight-medium);
		padding: 1px 6px;
		border-radius: var(--radius-sm);
		background: var(--accent);
		color: var(--accent-fg);
	}
	.split-details {
		min-width: 0;
	}
</style>
