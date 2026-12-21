<script lang="ts">
	// New site → Proxy (M7 design, feature 6): a name and a port. Add makes
	// https://<name>.bas pass to 127.0.0.1:<port> and turns it on.
	import Button from 'family-ui/ui/Button.svelte';
	import Input from 'family-ui/ui/Input.svelte';
	import Modal from 'family-ui/ui/Modal.svelte';
	import { toast } from 'family-ui/stores/toast';
	import { addProxySite, proxyCheck, type ProxyTarget } from '$lib/api';
	import { portError } from './proxy';
	import { errorMessage } from './sites';

	interface Props {
		open: boolean;
		onclose: () => void;
	}
	let { open = $bindable(), onclose }: Props = $props();

	let name = $state('');
	let port = $state('');
	let portTouched = $state(false);
	let target = $state<ProxyTarget | null>(null);
	let nameError = $state<string | null>(null);
	let checking = $state(false);
	let adding = $state(false);
	let addError = $state<string | null>(null);

	const portProblem = $derived(portError(port));

	// The name is checked 300 ms after typing stops; an older answer is ignored.
	let asked = 0;
	$effect(() => {
		const wanted = name.trim();
		target = null;
		nameError = null;
		if (!wanted) return;
		checking = true;
		const n = ++asked;
		const timer = setTimeout(async () => {
			try {
				const t = await proxyCheck(wanted);
				if (n === asked) target = t;
			} catch (e) {
				if (n === asked) nameError = errorMessage(e);
			} finally {
				if (n === asked) checking = false;
			}
		}, 300);
		return () => clearTimeout(timer);
	});

	const canAdd = $derived(!!target && !checking && !portProblem && !adding);

	async function add(e: SubmitEvent) {
		e.preventDefault();
		portTouched = true;
		if (!target || !canAdd) return;
		adding = true;
		addError = null;
		try {
			const added = await addProxySite(target.name, Number(port.trim()));
			toast('ok', `${added}.bas added`, `It passes to port ${port.trim()}.`);
			open = false;
			name = '';
			port = '';
			portTouched = false;
		} catch (err) {
			addError = errorMessage(err);
		} finally {
			adding = false;
		}
	}
</script>

<Modal bind:open title="New proxy" {onclose}>
	<form id="new-proxy-form" class="form" onsubmit={add}>
		<Input
			id="new-proxy-name"
			label="Name"
			mono
			autocomplete="off"
			spellcheck={false}
			bind:value={name}
			error={nameError}
			hint={target ? target.url : checking ? 'Checking…' : 'Becomes https://<name>.bas'}
		/>
		<Input
			id="new-proxy-port"
			label="Port"
			mono
			inputmode="numeric"
			autocomplete="off"
			placeholder="8080"
			bind:value={port}
			onblur={() => (portTouched = true)}
			error={portTouched ? portProblem : null}
			hint={port.trim() && !portProblem ? `Passes to http://127.0.0.1:${port.trim()}` : 'Where your app already runs: Docker, Go, anything.'}
		/>
		<p class="hint">
			locaDev starts nothing for this site: it only gives your app an https address. The site is added on. Windows asks once
			for permission to add its name.
		</p>
		{#if addError}<p class="hint error" role="alert">{addError}</p>{/if}
	</form>
	{#snippet footer()}
		<Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
		<Button variant="primary" type="submit" form="new-proxy-form" loading={adding} disabled={!canAdd}>Add</Button>
	{/snippet}
</Modal>

<style>
	.error {
		color: var(--danger);
	}
</style>
