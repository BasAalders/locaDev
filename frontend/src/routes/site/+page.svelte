<script lang="ts">
	// A site's details page; the body is SiteDetails, shared with Split.
	import { onMount } from 'svelte';
	import { replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import SiteDetails from '$lib/sites/SiteDetails.svelte';
	import { withoutShareParam } from '$lib/sites/share';

	const name = $derived(page.url.searchParams.get('name') ?? '');
	/** Share on the Sites list opens this page with `share=1`. */
	const autoShare = page.url.searchParams.get('share') === '1';

	onMount(() => {
		// Used once: Back to this page must not share again.
		const clean = withoutShareParam(page.url);
		if (clean) replaceState(clean, {});
	});
</script>

<div class="page">
	<SiteDetails {name} {autoShare} />
</div>
