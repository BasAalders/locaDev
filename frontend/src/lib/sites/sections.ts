// The site details page's sections, for its menu (side or top, Appearance →
// Page layouts). A card that wants a menu entry adds itself here.

export interface Section {
	/** The element id of the section on the page. */
	id: string;
	label: string;
}

export function siteSections(has: {
	envSwitch: boolean;
	wordpress?: boolean;
	/** False for a Proxy site: it has no project to run commands in. */
	commands?: boolean;
	backups?: boolean;
	git?: boolean;
	snapshots?: boolean;
	logs?: boolean;
}): Section[] {
	const out: Section[] = [{ id: 'sec-overview', label: 'Overview' }];
	if (has.envSwitch) out.push({ id: 'sec-env', label: '.env switch' });
	if (has.wordpress) out.push({ id: 'sec-wordpress', label: 'WordPress' });
	if (has.commands !== false) out.push({ id: 'sec-commands', label: 'Commands' });
	if (has.backups) out.push({ id: 'sec-backups', label: 'Backups' });
	if (has.git) out.push({ id: 'sec-git', label: 'Git' });
	if (has.snapshots) out.push({ id: 'sec-snapshots', label: 'Snapshots' });
	out.push({ id: 'sec-share', label: 'Share' }, { id: 'sec-output', label: 'Output' });
	if (has.logs) out.push({ id: 'sec-logs', label: 'Logs' });
	return out;
}
