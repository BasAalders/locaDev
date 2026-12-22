// A site's type (M6 design, "Site types") and what the details page shows for it.
import type { SiteDetails, SiteKind } from '$lib/api';

export const KIND_LABEL: Record<SiteKind, string> = {
	laravel: 'Laravel',
	php: 'PHP',
	wordpress: 'WordPress',
	node: 'Node',
	proxy: 'Proxy'
};

/** The Type select's choices, in the spec's order. A Proxy is only made by
 * New site, and keeps its type. */
export function kindOptions(): { value: SiteKind; label: string }[] {
	return (['laravel', 'php', 'wordpress', 'node'] as const).map((value) => ({ value, label: KIND_LABEL[value] }));
}

/** Which kind-specific rows the details page shows. */
export function detailRows(
	d: Pick<SiteDetails, 'kind' | 'env_found' | 'port' | 'framework'> & { env_switch?: Pick<SiteDetails['env_switch'], 'on'> }
): {
	mariadbSwitch: boolean;
	/** The project rows (Type, PHP, Services, Processes): not for a Proxy. */
	project: boolean;
	/** A Proxy site's port editor. */
	proxyPort: boolean;
	envSwitch: boolean;
	portText: string | null;
	frameworkNote: string | null;
} {
	const node = d.kind === 'node';
	return {
		// A .env decides the services when there is one.
		mariadbSwitch: d.kind === 'php' && !d.env_found,
		project: d.kind !== 'proxy',
		proxyPort: d.kind === 'proxy',
		// Laravel's keys; a switch left on elsewhere stays reachable so it can be turned off.
		envSwitch: d.kind === 'laravel' || !!d.env_switch?.on,
		portText: !node ? null : d.port === null ? 'Port: given when it is first turned on' : `Port ${d.port}`,
		frameworkNote:
			node && d.framework === 'unknown'
				? `locaDev passes PORT=${d.port ?? 3100} to npm run dev. If the page keeps saying "starting", set the port in the project's dev script.`
				: null
	};
}

/** The line under "Send dumps to locaDev": Laravel always has VarDumper. */
export function dumpsHint(kind: SiteKind): string | null {
	return kind === 'laravel' ? null : 'Works when the project uses symfony/var-dumper (Laravel does).';
}
