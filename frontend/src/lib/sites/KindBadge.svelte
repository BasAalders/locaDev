<script lang="ts">
	// A site's type next to its name (Sites page: List, Cards, Split).
	import Badge from 'family-ui/ui/Badge.svelte';
	import type { SiteKind } from '$lib/api';
	import { KIND_LABEL } from './kind';

	let { kind }: { kind: SiteKind } = $props();
</script>

<Badge tone="info" title="Site type: {KIND_LABEL[kind]}">{KIND_LABEL[kind]}</Badge>
