<script lang="ts">
	// One site: its services, its dev processes, what was not run, and live
	// output. The details page shows it whole; the Sites page's Split layout
	// shows it `compact` (no back link, a smaller heading) beside the list.
	import { onMount, tick, untrack } from 'svelte';
	import { listen } from '@tauri-apps/api/event';
	import ArrowLeft from '@lucide/svelte/icons/arrow-left';
	import CircleX from '@lucide/svelte/icons/circle-x';
	import ExternalLink from '@lucide/svelte/icons/external-link';
	import FolderOpen from '@lucide/svelte/icons/folder-open';
	import Code from '@lucide/svelte/icons/code';
	import Package from '@lucide/svelte/icons/package';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import SquareTerminal from '@lucide/svelte/icons/square-terminal';
	import Alert from 'family-ui/ui/Alert.svelte';
	import Badge from 'family-ui/ui/Badge.svelte';
	import Button from 'family-ui/ui/Button.svelte';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
	import Skeleton from 'family-ui/ui/Skeleton.svelte';
	import { toast } from 'family-ui/stores/toast';
	import {
		installDeps,
		phpVersions,
		phpXdebug,
		setSitePhp,
		setSiteKind,
		setSiteMariadb,
		setSiteDumps,
		openFolder,
		openInPhpStorm,
		openTerminal,
		openSite,
		setSiteOn,
		setProxyPort,
		siteDetails,
		siteOutput,
		type InstallWhich,
		type SiteDetails,
		type SiteKind
	} from '$lib/api';
	import { detailRows, dumpsHint, kindOptions } from '$lib/sites/kind';
	import { appendCapped, latest, mergeAll, stateWord, tabId, tabs } from '$lib/sites/details';
	import { errorMessage } from '$lib/sites/sites';
	import EnvSwitchCard from '$lib/sites/EnvSwitchCard.svelte';
	import CommandsCard from '$lib/sites/CommandsCard.svelte';
	import EnvEditor from '$lib/sites/EnvEditor.svelte';
	import GitCard from '$lib/sites/GitCard.svelte';
	import BackupsCard from '$lib/sites/BackupsCard.svelte';
	import SnapshotsCard from '$lib/sites/SnapshotsCard.svelte';
	import SharePanel from '$lib/sites/SharePanel.svelte';
	import WordPressCard from '$lib/sites/WordPressCard.svelte';
	import XdebugSwitch from '$lib/php/XdebugSwitch.svelte';
	import { XDEBUG_HOW, xdebugScope, xdebugStatus } from '$lib/php';
	import LogsCard from '$lib/sites/LogsCard.svelte';
	import { update } from '$lib/update';
	import { optionOf } from 'family-ui/appearance/layout';
	import { isFull } from 'family-ui/appearance/motion';
	import { appearance, layoutFor } from '$lib/appearance/settings';
	import KindBadge from './KindBadge.svelte';
	import { siteSections } from './sections';
	import { portError } from './proxy';

	interface Props {
		name: string;
		/** Inside the Split layout: no back link, the name as a section heading. */
		compact?: boolean;
		/** Share on the Sites list opens the details with `share=1`. */
		autoShare?: boolean;
	}
	let { name, compact = false, autoShare = false }: Props = $props();

	// Site details layout (Appearance → Page layouts): the section menu at the
	// side or on top, and a simple or a big (hero) header. Split has neither.
	const siteLayout = $derived(layoutFor($appearance, 'site'));
	const menuAt = $derived(compact ? null : optionOf(siteLayout, 'site', 'tabs'));
	const hero = $derived(!compact && optionOf(siteLayout, 'site', 'header') === 'hero');
	let here = $state('sec-overview');
	let root = $state<HTMLDivElement | null>(null);

	function jump(id: string) {
		here = id;
		document.getElementById(id)?.scrollIntoView({ behavior: isFull() ? 'smooth' : 'auto', block: 'start' });
	}

	// The menu marks the section in view.
	$effect(() => {
		if (!menuAt || !root || !d || typeof IntersectionObserver === 'undefined') return;
		void sections;
		const seen = new Map<string, boolean>();
		const io = new IntersectionObserver(
			(es) => {
				for (const e of es) seen.set(e.target.id, e.isIntersecting);
				const first = sections.find((x) => seen.get(x.id));
				if (first) here = first.id;
			},
			{ rootMargin: '-15% 0px -55% 0px' }
		);
		for (const x of sections) {
			const el = document.getElementById(x.id);
			if (el) io.observe(el);
		}
		return () => io.disconnect();
	});

	let d = $state<SiteDetails | null>(null);
	let error = $state<string | null>(null);
	let switching = $state(false);
	let phpList = $state<string[]>([]);
	let phpChanging = $state(false);
	let phpError = $state<string | null>(null);

	async function changePhp(el: HTMLSelectElement) {
		const minor = el.value;
		if (!d || minor === d.php) return;
		phpChanging = true;
		phpError = null;
		try {
			await setSitePhp(d.name, minor);
		} catch (e) {
			phpError = errorMessage(e);
			// Svelte does not write a value that did not change: put it back.
			el.value = d.php;
		}
		phpChanging = false;
		await load();
	}
	// Xdebug of the site's PHP version: null while it loads.
	let xdebug = $state<boolean | null>(null);
	let xdebugError = $state(false);
	let xdebugFor = '';
	async function loadXdebug(minor: string) {
		xdebugFor = minor;
		try {
			const on = await phpXdebug(minor);
			if (xdebugFor === minor) {
				xdebug = on;
				xdebugError = false;
			}
		} catch {
			if (xdebugFor === minor) xdebugError = true;
		}
	}
	$effect(() => {
		const minor = d?.php;
		const php = !!d && d.kind !== 'node' && d.kind !== 'proxy' && phpList.includes(d.php);
		untrack(() => {
			if (!php || !minor) {
				xdebugFor = '';
				xdebug = null;
				return;
			}
			if (minor !== xdebugFor) {
				xdebug = null;
				void loadXdebug(minor);
			}
		});
	});
	let installing = $state<InstallWhich | null>(null);
	// Type and the MariaDB switch: one change at a time; errors show under the card.
	let changing = $state<'kind' | 'mariadb' | 'dumps' | null>(null);
	let changeError = $state<string | null>(null);
	const rows = $derived(d ? detailRows(d) : null);
	// The Git card is drawn only for a repo; it says so once git answers.
	let gitRepo = $state(false);
	$effect(() => {
		void d?.name;
		gitRepo = false;
	});
	const hasDb = $derived(!!d?.services.some((s) => s.label === 'MariaDB'));
	const sections = $derived(
		siteSections({
			envSwitch: !!rows?.envSwitch,
			wordpress: !!d?.wordpress,
			commands: d?.kind !== 'proxy',
			backups: !!d && d.kind !== 'proxy',
			git: gitRepo && d?.kind !== 'proxy',
			snapshots: hasDb && d?.kind !== 'proxy',
			logs: !!d?.logs?.length
		})
	);

	/** `undo` puts the control back when the change was refused: Svelte does
	 * not write a value that did not change. */
	async function change(what: 'kind' | 'mariadb' | 'dumps', f: () => Promise<void>, undo: () => void) {
		changing = what;
		changeError = null;
		try {
			await f();
		} catch (e) {
			changeError = errorMessage(e);
			undo();
		}
		changing = null;
		await load();
	}
	function changeKind(el: HTMLSelectElement) {
		const kind = el.value as SiteKind;
		if (!d || kind === d.kind) return;
		const { name: n, kind: was } = d;
		void change('kind', () => setSiteKind(n, kind), () => (el.value = was));
	}
	function changeMariadb(el: HTMLInputElement) {
		if (!d) return;
		const { name: n, mariadb: was } = d;
		const on = el.checked;
		void change('mariadb', () => setSiteMariadb(n, on), () => (el.checked = was));
	}

	function changeDumps(el: HTMLInputElement) {
		if (!d) return;
		const { name: n, dumps: was } = d;
		const on = el.checked;
		void change('dumps', () => setSiteDumps(n, on), () => (el.checked = was));
	}

	// A Proxy site's port editor.
	let portInput = $state('');
	let portSaving = $state(false);
	let portSaveError = $state<string | null>(null);
	const portProblem = $derived(portError(portInput));
	// The box follows the saved port when another site is chosen or it changed;
	// a details reload with the same port leaves what is being typed alone.
	const savedPort = $derived(d?.kind === 'proxy' ? d.port : null);
	$effect(() => {
		const saved = savedPort;
		untrack(() => (portInput = saved === null ? '' : String(saved)));
	});
	async function savePort(e: SubmitEvent) {
		e.preventDefault();
		if (!d || portProblem) return;
		portSaving = true;
		portSaveError = null;
		try {
			await setProxyPort(d.name, Number(portInput.trim()));
		} catch (err) {
			portSaveError = errorMessage(err);
		}
		portSaving = false;
		await load();
	}

	let tab = $state('All');
	let lines = $state<string[]>([]);
	// Where each output file was read up to, per tab id.
	let offsets: Record<string, number> = {};
	let outputEl = $state<HTMLPreElement | null>(null);

	const tabList = $derived(d ? tabs(d) : []);
	/** Output is read while there is something to read. */
	const live = $derived(!!d && (d.on || !!d.install?.running || tab === 'Install'));

	// Split switches sites while requests for the last one may still be out:
	// a reply for an older site is dropped.
	const current = latest();

	async function load() {
		if (!name) {
			error = 'No site was chosen. Go back to Sites and pick one.';
			return;
		}
		const t = current.peek();
		const forName = name;
		try {
			const got = await siteDetails(forName);
			if (!current.isCurrent(t)) return;
			d = got;
			error = null;
			if (!tabList.includes(tab)) selectTab('All');
		} catch (e) {
			if (current.isCurrent(t)) error = errorMessage(e);
		}
	}

	function selectTab(t: string) {
		tab = t;
		lines = [];
		offsets = {};
		void readOutput();
	}

	/** Is the output scrolled to (near) the bottom? Then it follows new lines. */
	function atBottom(): boolean {
		const el = outputEl;
		return !el || el.scrollTop + el.clientHeight >= el.scrollHeight - 24;
	}

	/** The request number of the read in progress, or null. */
	let reading: number | null = null;
	async function readOutput() {
		const t = current.peek();
		// One read at a time per site; a read for an older site doesn't block this one.
		if (!d || reading === t) return;
		reading = t;
		const want = tab;
		const forName = name;
		try {
			const ids = want === 'All' ? d.procs.map((p) => p.name) : [tabId(want)];
			const chunks: { name: string; text: string }[] = [];
			for (const id of ids) {
				const c = await siteOutput(forName, id, offsets[id] ?? 0);
				if (!current.isCurrent(t)) return; // Another site was chosen.
				offsets[id] = c.offset;
				chunks.push({ name: id, text: c.text });
			}
			if (want !== tab) return; // The tab changed while reading.
			const follow = atBottom();
			const added = want === 'All' ? mergeAll(chunks).join('\n') + '\n' : chunks[0]?.text ?? '';
			lines = appendCapped(lines, added.trim() ? added : '');
			if (follow) {
				await tick();
				outputEl?.scrollTo({ top: outputEl.scrollHeight });
			}
		} catch {
			// The next round tries again; the details call shows real problems.
		} finally {
			if (reading === t) reading = null;
		}
	}

	async function toggle(on: boolean) {
		if (!d) return;
		switching = true;
		try {
			await setSiteOn(d.name, on);
		} catch (e) {
			toast('bad', `${d.name} could not be turned ${on ? 'on' : 'off'}`, errorMessage(e));
		}
		switching = false;
		await load();
		selectTab(tab);
	}

	async function install(which: InstallWhich) {
		if (!d) return;
		installing = which;
		try {
			await installDeps(d.name, which);
			await load();
			selectTab('Install');
		} catch (e) {
			toast('bad', 'The install did not start', errorMessage(e));
		}
		installing = null;
	}

	async function act(f: () => Promise<void>, what: string) {
		try {
			await f();
		} catch (e) {
			toast('bad', what, errorMessage(e));
		}
	}

	// A new site chosen (Split): start over with its details and output.
	$effect(() => {
		void name;
		untrack(() => {
			current.start();
			d = null;
			error = null;
			phpError = null;
			changeError = null;
			tab = 'All';
			lines = [];
			offsets = {};
			void load().then(() => readOutput());
		});
	});

	onMount(() => {
		void phpVersions().then((v) => (phpList = v)).catch(() => {});
		// Polling only while this page is open (and only while the site is on
		// or an install runs): nothing costs anything when it is closed.
		const detailsTimer = setInterval(() => {
			if (live) void load();
		}, 2000);
		const outputTimer = setInterval(() => {
			if (live) void readOutput();
		}, 1000);
		const stops: Array<() => void> = [];
		void listen('sites-changed', () => void load()).then((u) => stops.push(u));
		void listen<{ name: string; which: InstallWhich; ok: boolean }>('site-install-done', (e) => {
			if (e.payload.name !== name) return;
			const what = e.payload.which === 'composer' ? 'composer install' : 'npm install';
			if (e.payload.ok) toast('ok', `${what} finished`, 'Turn the site off and on to start what was missing.');
			else toast('bad', `${what} failed`, 'Its output is in the Install tab.');
			void load().then(() => readOutput());
		}).then((u) => stops.push(u));
		return () => {
			clearInterval(detailsTimer);
			clearInterval(outputTimer);
			stops.forEach((s) => s());
		};
	});
</script>

<div class={['details', menuAt && d && `menu-${menuAt}`]} bind:this={root}>
	<div class={compact ? 'detail-head' : ['page-head', hero && 'hero']}>
		<div>
			{#if compact}
				<h2>{d?.name ?? name}</h2>
			{:else}
				<a class="back" href="/"><ArrowLeft size={14} /> Sites</a>
				<h1>{d?.name ?? name}</h1>
				{#if hero && d}
					<div class="hero-tags">
						<KindBadge kind={d.kind} />
					</div>
				{/if}
			{/if}
			{#if d}
				<p class="meta">
					<span class="mono">{d.url}</span>
					{#if d.kind === 'proxy'}
						<span class="mono">→ 127.0.0.1:{d.port ?? '?'}</span>
					{:else}
						<span class="mono" title={d.path}>{d.path}</span>
						<span>PHP {d.php}</span>
					{/if}
				</p>
			{/if}
		</div>
		{#if d}
			<div class="row">
				<label class="switch-label">
					<input
						type="checkbox"
						class="switch"
						role="switch"
						checked={d.on}
						disabled={switching}
						onchange={(e) => toggle(e.currentTarget.checked)}
					/>
					{switching ? 'Working…' : d.on ? 'On' : 'Off'}
				</label>
				<Button variant="secondary" icon={ExternalLink} onclick={() => act(() => openSite(name), "The site didn't open")}>Open</Button>
				{#if d.kind === 'proxy'}
					<!-- A Proxy has no project folder: no Folder, Terminal or PhpStorm. -->
				{:else if compact}
					<Button variant="ghost" icon={FolderOpen} iconOnly aria-label="Open the folder of {name}" title="Open folder" onclick={() => act(() => openFolder(name), "The folder didn't open")} />
					<Button variant="ghost" icon={SquareTerminal} iconOnly aria-label="Open terminal here for {name}" title="Open terminal here" onclick={() => act(() => openTerminal(name), "The terminal didn't open")} />
					<Button variant="ghost" icon={Code} iconOnly aria-label="Open {name} in PhpStorm" title="Open in PhpStorm" onclick={() => act(() => openInPhpStorm(name), "PhpStorm didn't open")} />
					{#key d.name}<EnvEditor site={d} compact onchange={() => void load()} />{/key}
				{:else}
					<Button variant="ghost" icon={FolderOpen} onclick={() => act(() => openFolder(name), "The folder didn't open")}>Folder</Button>
					<Button variant="ghost" icon={SquareTerminal} onclick={() => act(() => openTerminal(name), "The terminal didn't open")}>Terminal</Button>
					<Button variant="ghost" icon={Code} onclick={() => act(() => openInPhpStorm(name), "PhpStorm didn't open")}>PhpStorm</Button>
					{#key d.name}<EnvEditor site={d} onchange={() => void load()} />{/key}
				{/if}
			</div>
		{/if}
	</div>

	{#if menuAt && d}
		<nav class="sec-menu" aria-label="Sections of {d.name}">
			{#each sections as x (x.id)}
				<button type="button" aria-current={here === x.id ? 'true' : undefined} onclick={() => jump(x.id)}>{x.label}</button>
			{/each}
		</nav>
	{/if}

	{#if error && !d}
		<div class="card">
			<EmptyState icon={CircleX} tone="danger" title="The site's details didn't load">
				{error}
				{#snippet actions()}
					<Button size="sm" icon={RefreshCw} onclick={load}>Try again</Button>
				{/snippet}
			</EmptyState>
		</div>
	{:else if !d}
		<div class="card">
			<div class="card-body stack-14" aria-label="Loading the site">
				<Skeleton height="20px" /><Skeleton height="20px" /><Skeleton height="160px" />
			</div>
		</div>
	{:else}
		{#if d.missing_vendor || d.missing_node_modules}
			<Alert tone="warning" title="This project is missing its packages">
				{#if d.missing_vendor}
					<div class="missing">
						<span><code>vendor</code> is missing, so PHP can't run the queue or the site.</span>
						<Button size="sm" icon={Package} loading={installing === 'composer'} disabled={!!d.install?.running} onclick={() => install('composer')}>Install with Composer</Button>
					</div>
				{/if}
				{#if d.missing_node_modules}
					<div class="missing">
						<span><code>node_modules</code> is missing, so {d.kind === 'node' ? 'the dev server' : 'Vite'} can't start.</span>
						<Button size="sm" icon={Package} loading={installing === 'npm'} disabled={!!d.install?.running} onclick={() => install('npm')}>Install with npm</Button>
					</div>
				{/if}
			</Alert>
		{/if}

		{#if d.start_errors.length}
			<Alert tone="danger" title="Some processes did not start">
				{#each d.start_errors as e, i (i)}<p>{e}</p>{/each}
			</Alert>
		{/if}

		<div class="card" id="sec-overview">
			<div class="card-body">
				{#if rows?.proxyPort}
				<dl class="fi-kv">
					<dt>Type</dt>
					<dd>Proxy: locaDev starts nothing for this site.</dd>
					<dt><label for="proxy-port">Port</label></dt>
					<dd>
						<form class="php-pick" onsubmit={savePort}>
							<input
								id="proxy-port"
								class={['input', 'mono', 'port-box']}
								inputmode="numeric"
								autocomplete="off"
								bind:value={portInput}
								aria-invalid={portProblem ? 'true' : undefined}
								disabled={portSaving}
							/>
							<Button size="sm" type="submit" loading={portSaving} disabled={!!portProblem || portInput.trim() === String(d.port)}>Save</Button>
							{#if portSaving}<span class="faint small">{d.on ? 'Restarting…' : 'Saving…'}</span>{/if}
						</form>
						<p class="muted small note">
							{portProblem ?? `https://${d.name}.bas passes every request to http://127.0.0.1:${d.port}, WebSockets too.`}
						</p>
						{#if portSaveError}<p class="small note error" role="alert">{portSaveError}</p>{/if}
					</dd>
				</dl>
				{:else}
				<dl class="fi-kv">
					<dt><label for="site-kind">Type</label></dt>
					<dd class="php-pick">
						<select
							id="site-kind"
							class="input"
							value={d.kind}
							disabled={!!changing}
							onchange={(e) => changeKind(e.currentTarget)}
						>
							{#each kindOptions() as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
						</select>
						{#if changing === 'kind'}<span class="faint small">{d.on ? 'Restarting…' : 'Saving…'}</span>{/if}
					</dd>
					{#if rows?.portText}
						<dt>Dev server</dt>
						<dd>
							<span>{rows.portText}{d.framework && d.framework !== 'unknown' ? ` · ${d.framework}` : ''}</span>
							{#if rows.frameworkNote}<p class="muted small note">{rows.frameworkNote}</p>{/if}
						</dd>
					{/if}
					<dt><label for="site-php">PHP</label></dt>
					<dd class="php-pick">
						<select
							id="site-php"
							class="input"
							value={d.php}
							disabled={phpChanging || phpList.length === 0}
							onchange={(e) => changePhp(e.currentTarget)}
						>
							{#if !phpList.includes(d.php)}<option value={d.php}>{d.php} (not installed)</option>{/if}
							{#each phpList as v (v)}<option value={v}>{v}</option>{/each}
						</select>
						{#if phpChanging}<span class="faint small">{d.on ? 'Restarting…' : 'Saving…'}</span>{/if}
						<a class="small" href="/php">Manage versions</a>
					</dd>
					{#if d.kind !== 'node'}
						<dt>Debugging</dt>
						<dd class="debug">
							{#if !phpList.includes(d.php)}
								<!-- No Xdebug for a PHP that is not installed. -->
							{:else if xdebugError}
								<span class="muted">Xdebug's state could not be read.</span>
							{:else if xdebug === null}
								<Skeleton height="20px" width="220px" />
							{:else}
								<div>
									<XdebugSwitch minor={d.php} on={xdebug} label={xdebugStatus(d.php, xdebug)} onchange={() => void loadXdebug(d!.php)} />
									<p class="muted small note">{xdebugScope(d.php)} {XDEBUG_HOW}</p>
								</div>
							{/if}
							<div>
								<label class="switch-label">
									<input
										type="checkbox"
										class="switch"
										role="switch"
										checked={d.dumps}
										disabled={!!changing}
										onchange={(e) => changeDumps(e.currentTarget)}
									/>
									Send dumps to locaDev
									{#if changing === 'dumps'}<span class="faint small">{d.dumps ? 'Saving…' : 'Getting dumps ready…'}</span>{/if}
								</label>
								<p class="muted small note">dump() and dd() show on the <a href="/dumps">Dumps</a> page instead of in the page.</p>
								{#if dumpsHint(d.kind)}<p class="muted small note">{dumpsHint(d.kind)}</p>{/if}
							</div>
						</dd>
					{/if}
					<dt>Services</dt>
					<dd class="chips">
						{#if rows?.mariadbSwitch}
							<label class="switch-label">
								<input
									type="checkbox"
									class="switch"
									role="switch"
									checked={d.mariadb}
									disabled={!!changing}
									onchange={(e) => changeMariadb(e.currentTarget)}
								/>
								Start MariaDB with this site
							</label>
							{#each d.services as s (s.label)}
								<Badge tone={s.running ? 'ok' : 'neutral'} dot>{s.label} {s.running ? 'running' : 'stopped'}</Badge>
							{/each}
						{:else if d.kind === 'wordpress'}
							{#each d.services as s (s.label)}
								<Badge tone={s.running ? 'ok' : 'neutral'} dot>{s.label} {s.running ? 'running' : 'stopped'}</Badge>
							{/each}
						{:else if !d.env_found}
							<span class="muted">.env is missing: no services are started.</span>
						{:else if d.services.length === 0}
							<span class="muted">None needed</span>
						{:else}
							{#each d.services as s (s.label)}
								<Badge tone={s.running ? 'ok' : 'neutral'} dot>{s.label} {s.running ? 'running' : 'stopped'}</Badge>
							{/each}
						{/if}
					</dd>
					<dt>Processes</dt>
					<dd class="chips">
						{#if d.procs.length === 0}
							<span class="muted">Nothing to run besides the web server.</span>
						{:else}
							{#each d.procs as p (p.name)}
								<Badge tone={p.state === 'running' ? 'ok' : p.state === 'crashed' ? 'bad' : 'neutral'} dot>{p.name} {stateWord(p).toLowerCase()}</Badge>
							{/each}
						{/if}
					</dd>
					{#if d.skipped.length}
						<dt>Not run</dt>
						<dd>
							<ul class="plain">
								{#each d.skipped as s, i (i)}<li>{s}</li>{/each}
							</ul>
						</dd>
					{/if}
				</dl>
				{/if}
				{#each d.procs.filter((p) => p.state === 'crashed' && p.last_lines.length) as p (p.name)}
					<div class="crash">
						<p><b>{p.name}</b> stopped. Its last lines:</p>
						<pre class="out small">{p.last_lines.join('\n')}</pre>
					</div>
				{/each}
			</div>
		</div>

		{#if phpError}
			<Alert tone="danger" title="PHP was not changed">{phpError}</Alert>
		{/if}
		{#if changeError}
			<Alert tone="danger" title="The change was not made">{changeError}</Alert>
		{/if}

		{#if rows?.envSwitch}
			<div id="sec-env"><EnvSwitchCard site={d} onchange={() => void load()} /></div>
		{/if}

		{#if d.wordpress}
			<div id="sec-wordpress"><WordPressCard site={d} onchange={() => void load()} /></div>
		{/if}

		{#if d.kind !== 'proxy'}
			<!-- A Proxy has no project: no Commands, Backups, Git or Snapshots. -->
			<div id="sec-commands">{#key d.name}<CommandsCard site={d} onchange={() => void load()} />{/key}</div>
			<div id="sec-backups">{#key d.name}<BackupsCard name={d.name} onchange={() => void load()} />{/key}</div>
			<div id="sec-git">{#key d.name}<GitCard name={d.name} onrepo={(yes) => (gitRepo = yes)} />{/key}</div>
			{#if hasDb}
				<div id="sec-snapshots">{#key d.name}<SnapshotsCard name={d.name} />{/key}</div>
			{/if}
		{/if}

		<div id="sec-share"><SharePanel site={d} updating={!!$update?.running} autostart={autoShare} onchange={() => void load()} /></div>

		<div class="card" id="sec-output">
			<div class="card-head output-head">
				<div class="seg" role="group" aria-label="Output">
					{#each tabList as t (t)}
						<button type="button" aria-pressed={tab === t} onclick={() => selectTab(t)}>{t}</button>
					{/each}
				</div>
			</div>
			<div class="card-body">
				{#if !d.on && tab !== 'Install' && !d.install?.running}
					<p class="muted off">{d.name} is off. Turn it on to see its output.</p>
				{:else if lines.length === 0}
					<p class="muted off">No output yet.</p>
				{:else}
					<pre class="out" bind:this={outputEl} aria-live="off">{lines.join('\n')}</pre>
				{/if}
			</div>
		</div>

		{#if d.logs?.length}
			<div id="sec-logs"><LogsCard site={d} /></div>
		{/if}
	{/if}
</div>

<style>
	/* The page's own spacing between its parts, also inside Split. */
	.details {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--space-6);
		min-width: 0;
	}
	/* Section menu at the side: the head spans both columns, the menu sticks
	   in the left one, everything else goes right. Row gaps become margins so
	   the menu's long row span adds no empty space. */
	.menu-side {
		grid-template-columns: 168px minmax(0, 1fr);
		column-gap: var(--space-8);
		row-gap: 0;
	}
	.menu-side > :global(*) {
		grid-column: 2;
		margin-bottom: var(--space-6);
	}
	.menu-side > .page-head {
		grid-column: 1 / -1;
	}
	.menu-side > .sec-menu {
		grid-column: 1;
		grid-row: 2 / span 40;
		align-self: start;
		position: sticky;
		top: var(--space-6);
		display: grid;
		gap: 2px;
		margin: 0;
	}
	/* Menu on top: one row that stays in view while the page scrolls. */
	.menu-top > .sec-menu {
		position: sticky;
		top: 0;
		z-index: 5;
		display: flex;
		gap: 4px;
		padding: 8px 0;
		margin: calc(-1 * var(--space-3)) 0;
		background: var(--bg);
		border-bottom: 1px solid var(--border);
		overflow-x: auto;
	}
	/* A card that draws nothing (Git for a folder that is no repo) takes no room. */
	.details > [id^='sec-']:empty {
		display: none;
	}
	.menu-top :global([id^='sec-']) {
		scroll-margin-top: 64px;
	}
	.menu-side :global([id^='sec-']) {
		scroll-margin-top: var(--space-6);
	}
	.sec-menu button {
		font: inherit;
		font-size: var(--text-sm);
		text-align: left;
		white-space: nowrap;
		padding: 6px 10px;
		border: 0;
		border-radius: var(--radius-md);
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.sec-menu button:hover {
		background: var(--bg-subtle);
		color: var(--text);
	}
	.sec-menu button[aria-current='true'] {
		color: var(--text);
		background: var(--bg-subtle);
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.menu-top .sec-menu button[aria-current='true'] {
		box-shadow: inset 0 -2px 0 var(--accent);
		border-radius: var(--radius-md) var(--radius-md) 0 0;
	}
	@container app (max-width: 900px) {
		.menu-side {
			grid-template-columns: minmax(0, 1fr);
		}
		.menu-side > .sec-menu {
			display: none;
		}
		.menu-side > :global(*) {
			grid-column: 1;
		}
	}
	/* Hero: the site's name big, on a band tinted with the theme's accent. */
	.hero {
		align-items: flex-end;
		padding: var(--space-6) var(--space-6) var(--space-5);
		border: 1px solid var(--border);
		border-radius: var(--radius-xl);
		background:
			radial-gradient(120% 140% at 0% 0%, color-mix(in oklab, var(--accent) 18%, transparent), transparent 60%),
			var(--bg-elevated);
	}
	.hero h1 {
		font-size: var(--text-3xl);
		margin-top: 6px;
	}
	.hero .meta {
		margin-top: 10px;
	}
	.hero .meta .mono:first-child {
		font-size: var(--text-sm);
		color: var(--accent);
	}
	.hero-tags {
		display: flex;
		gap: 6px;
		margin-top: 10px;
	}
	/* Split's pane is narrow: the actions go under the name. */
	.detail-head {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
	}
	.detail-head h2 {
		margin: 0;
		font-size: var(--text-xl);
	}
	.detail-head .meta {
		margin: 4px 0 0;
		color: var(--text-muted);
		font-size: var(--text-sm);
	}
	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-size: var(--text-sm);
		color: var(--text-muted);
		text-decoration: none;
	}
	.back:hover,
	.back:focus-visible {
		color: var(--text);
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 16px;
	}
	.mono {
		font-family: var(--font-mono);
		font-size: var(--text-xs);
	}
	.switch-label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: var(--text-sm);
	}
	.debug {
		display: grid;
		gap: 10px;
	}
	.debug > div {
		display: grid;
		justify-items: start;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.missing {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
		margin-top: 6px;
	}
	.plain {
		margin: 0;
		padding-left: 18px;
	}
	.crash {
		margin-top: 14px;
	}
	.output-head {
		padding-bottom: 0;
	}
	.out {
		margin: 0;
		max-height: 420px;
		overflow: auto;
		padding: 10px 12px;
		background: var(--bg-subtle);
		border: 1px solid var(--border);
		border-radius: var(--radius-md);
		font-family: var(--font-mono);
		font-size: var(--text-xs);
		line-height: 1.5;
		white-space: pre-wrap;
		word-break: break-word;
	}
	.out.small {
		max-height: 160px;
	}
	.off {
		padding: 24px 0;
		text-align: center;
	}
	.php-pick {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	.note {
		margin: 4px 0 0;
	}
	.port-box {
		width: 110px;
		height: 28px;
		padding-top: 0;
		padding-bottom: 0;
		font-size: var(--text-sm);
	}
	.error {
		color: var(--danger);
	}
	.php-pick select {
		width: auto;
		min-width: 110px;
		height: 28px;
		padding-top: 0;
		padding-bottom: 0;
		font-size: var(--text-sm);
	}
</style>
