<script lang="ts">
	import Globe from '@lucide/svelte/icons/globe';
	import EmptyState from 'family-ui/ui/EmptyState.svelte';
</script>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Sites</h1>
			<p>Each folder you add becomes <code>https://&lt;name&gt;.bas</code>.</p>
		</div>
	</div>
	<div class="card">
		<EmptyState icon={Globe} title="No sites yet">Adding folders comes with the next step of this milestone.</EmptyState>
	</div>
</div>
