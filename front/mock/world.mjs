/*
 * The mock world: generic invented data and the state computation (Q6: in the real system the
 * core is the authority; here the mock plays the core). Plain data in, plain data out.
 * Every address is from the RFC 5737 documentation ranges, every MAC from the RFC 7042 range.
 */

const MIN = 60_000;
const HOUR = 3_600_000;
const DAY = 86_400_000;

export const ENTITY_TYPES = ['equipment', 'guest', 'service', 'network'];
export const COVERAGE_DEGREES = ['declared', 'seen_from_outside', 'module_in_read', 'module_with_roles'];
export const SOFTWARE_LEVELS = ['firmware_os', 'package', 'application', 'container_image'];
export const MAINTENANCE = ['maintained', 'end_of_life'];
export const DISPLAY_STATES = ['unreachable', 'alert', 'warning', 'stale', 'unknown', 'information', 'nothing_to_report', 'fine'];
/** Worst first. `warning` and `stale` share a rank (ADR 0020). */
export const RANK = { unreachable: 0, alert: 1, warning: 2, stale: 2, unknown: 3, information: 4, nothing_to_report: 5, fine: 6 };
/** States that count in "needs attention" (ADR 0020). */
export const COUNTED_STATES = ['unreachable', 'alert', 'warning', 'stale'];

export const MEASURES = [
  { name: 'cpu.utilization', label: 'CPU utilization', unit: '%' },
  { name: 'memory.utilization', label: 'Memory utilization', unit: '%' },
  { name: 'disk.utilization', label: 'Disk utilization', unit: '%' },
  { name: 'temperature', label: 'Temperature', unit: 'Cel' },
  { name: 'network.in', label: 'Network throughput in', unit: 'By/s' },
  { name: 'network.out', label: 'Network throughput out', unit: 'By/s' },
];

/** Series the mock carries: [measure, entity, baseline, spread, min, max]. */
const SERIES = [
  ['network.in', 'fw-1', 15e6, 5e6, 0.5e6, 110e6], ['network.out', 'fw-1', 2.25e6, 0.8e6, 0.1e6, 25e6],
  ['network.in', 'hv-1', 10.5e6, 3e6, 0.2e6, 110e6], ['network.out', 'hv-1', 2.6e6, 0.8e6, 0.1e6, 110e6],
  ['network.in', 'hv-2', 4.6e6, 1.5e6, 0.1e6, 110e6], ['network.out', 'hv-2', 1.5e6, 0.5e6, 0.1e6, 110e6],
  ['network.in', 'nas-1', 14e6, 4e6, 0.2e6, 110e6], ['network.out', 'nas-1', 1.1e6, 0.4e6, 0.1e6, 110e6],
  ['cpu.utilization', 'hv-1', 22, 6, 1, 98], ['cpu.utilization', 'hv-2', 9, 4, 1, 98],
  ['cpu.utilization', 'fw-1', 6, 3, 1, 98], ['cpu.utilization', 'nas-1', 4, 2, 1, 98],
  ['memory.utilization', 'hv-1', 64, 1, 20, 95], ['memory.utilization', 'hv-2', 59, 1, 20, 95],
  ['memory.utilization', 'nas-1', 32, 1, 20, 95], ['memory.utilization', 'fw-1', 30, 1, 20, 95],
  ['disk.utilization', 'hv-1', 73, 0.1, 5, 99], ['disk.utilization', 'hv-2', 42, 0.1, 5, 99],
  ['disk.utilization', 'nas-1', 62, 0.1, 5, 99], ['disk.utilization', 'fw-1', 8, 0.1, 5, 99],
  ['temperature', 'hv-1', 54, 2, 30, 85], ['temperature', 'nas-1', 41, 2, 30, 85], ['temperature', 'fw-1', 47, 2, 30, 85],
];
export const SERIES_DEFS = SERIES.map(([measure, entity_id, base, spread, min, max]) => ({ measure, entity_id, base, spread, min, max }));

// ------------------------------------------------------------------ static data

const D = (a) => a.map(([name, value, strength]) => ({ name, value, strength }));
const H = (a) => a.map(([label, value]) => ({ label, value }));

/** [id, type, name, role, coverage, parent, extra] */
const ENTITIES = [
  ['wan', 'network', 'Internet', null, 'seen_from_outside', null, { declared: true }],
  ['isp', 'equipment', 'ISP box', null, 'seen_from_outside', null, { opaque: true, address: '192.0.2.254', note: 'Opaque device on the path: no module, nothing observed inside.',
    ids: [['IP address', '192.0.2.254', 'weak']], found: 'Gateway of fw-1 on its WAN interface.' }],
  ['fw-1', 'equipment', 'fw-1', 'firewall', 'module_with_roles', null, { address: '192.0.2.1', mac: '00:00:5E:00:53:01', os: 'Firewall OS 3.8.2', declared: true, src: ['s4'],
    ids: [['Serial number', 'FW-0001-DOC', 'strong'], ['MAC address', '00:00:5E:00:53:01', 'weak']],
    hw: [['Model', 'Fanless appliance, 4 ports'], ['CPU', '4 cores'], ['Memory', '8 GiB'], ['Storage', 'mSATA 128 GB']],
    smart: [['disk0', 'mSATA 128 GB', 'not_provided', 0, 0]], disk: 'root', tempSource: 'firmware' }],
  ['vlan10', 'network', 'VLAN 10 servers', null, 'module_in_read', null, { address: '192.0.2.0/26', declared: true, src: ['s4'], ids: [['VLAN ID', '10', 'strong']] }],
  ['vlan20', 'network', 'VLAN 20 clients', null, 'module_in_read', null, { address: '192.0.2.64/26', declared: true, src: ['s4'], ids: [['VLAN ID', '20', 'strong']] }],
  ['sw-1', 'equipment', 'sw-1', 'switch', 'declared', null, { address: '192.0.2.2', mac: '00:00:5E:00:53:02', declared: true, src: ['s8'], note: 'Declared by the user only.',
    ids: [['Host name', 'sw-1', 'weak']], hw: [['Model', 'Managed switch, 8 ports'], ['Ports up', '3 of 8']] }],
  ['hv-1', 'equipment', 'hv-1', 'hypervisor', 'module_with_roles', null, { address: '192.0.2.10', mac: '00:00:5E:00:53:10', os: 'Hypervisor OS 5.2.6', declared: true, src: ['s1', 's7'],
    ids: [['Machine identifier', 'a1b2…9f10', 'strong'], ['Host name', 'hv-1', 'weak']],
    hw: [['Model', 'Small-form-factor server'], ['CPU', '8 cores / 16 threads'], ['Memory', '64 GiB'], ['Disks', 'NVMe 1 TB, SATA SSD 2 TB']],
    smart: [['nvme0', 'NVMe 1 TB', 'passed', 0, 14210], ['sda', 'SATA SSD 2 TB', 'warning', 12, 31880]], disk: 'pool ssd-pool', tempSource: 'sensor driver' }],
  ['hv-2', 'equipment', 'hv-2', 'hypervisor', 'module_in_read', null, { address: '192.0.2.11', mac: '00:00:5E:00:53:11', os: 'Hypervisor OS 5.2.6', declared: true, src: ['s2', 's7'],
    ids: [['Machine identifier', 'c3d4…7e21', 'strong']],
    hw: [['Model', 'Mini PC'], ['CPU', '6 cores'], ['Memory', '32 GiB'], ['Disks', 'NVMe 1 TB']],
    smart: [['nvme0', 'NVMe 1 TB', 'passed', 0, 8402]], disk: 'local-pool', tempSource: null }],
  ['nas-1', 'equipment', 'nas-1', 'storage', 'module_in_read', null, { address: '192.0.2.20', mac: '00:00:5E:00:53:20', os: 'NAS firmware 4.0.3', declared: true, src: ['s3'],
    note: 'Source unreachable for 14 min.', ids: [['Serial number', 'NAS-0420-DOC', 'strong']],
    hw: [['Model', '4-bay NAS'], ['Memory', '16 GiB'], ['Disks', '2 × HDD 8 TB']],
    smart: [['disk1', 'HDD 8 TB', 'passed', 0, 22004], ['disk2', 'HDD 8 TB', 'passed', 0, 22011]], disk: 'volume1', tempSource: 'module' }],
  ['media-01', 'guest', 'media-01', 'container', 'module_with_roles', 'hv-1', { address: '192.0.2.31', src: ['s1'], ids: [['Machine identifier', '1001', 'strong']],
    hw: [['vCPU', '4'], ['Memory', '8 GiB'], ['Disk', '64 GiB on ssd-pool']] }],
  ['dns-01', 'guest', 'dns-01', 'container', 'module_with_roles', 'hv-1', { address: '192.0.2.32', src: ['s1', 's6'], ids: [['Machine identifier', '1002', 'strong']],
    hw: [['vCPU', '1'], ['Memory', '1 GiB'], ['Disk', '8 GiB on ssd-pool']] }],
  ['apps-01', 'guest', 'apps-01', 'virtual machine', 'module_with_roles', 'hv-1', { address: '192.0.2.35', declared: true, src: ['s1'], ids: [['Machine identifier', '1003', 'strong']],
    hw: [['vCPU', '2'], ['Memory', '4 GiB'], ['Disk', '32 GiB on ssd-pool']] }],
  ['proxy-01', 'guest', 'proxy-01', 'virtual machine', 'module_in_read', 'hv-2', { address: '192.0.2.33', src: ['s2'], ids: [['Machine identifier', '2001', 'strong']],
    hw: [['vCPU', '2'], ['Memory', '2 GiB'], ['Disk', '16 GiB, root 74 % used']] }],
  ['bkp-1', 'guest', 'bkp-1', 'virtual machine', 'module_in_read', 'hv-2', { address: '192.0.2.34', src: ['s2', 's5'], ids: [['Machine identifier', '2002', 'strong']],
    hw: [['vCPU', '2'], ['Memory', '4 GiB'], ['Datastore', '"main", 87 % used']] }],
  ['s-media', 'service', 'Media server', 'media', 'seen_from_outside', 'media-01', { svc: ['discovered', 'https://192.0.2.31:8920/', '192.0.2.31:8920', false],
    ids: [['Port', '192.0.2.31:8920', 'weak']], found: 'Its port answers on the network; no module reads the service itself.' }],
  ['s-music', 'service', 'Music manager', 'music library', 'seen_from_outside', 'media-01', { svc: ['discovered', 'http://192.0.2.31:8686/', '192.0.2.31:8686', false],
    ids: [['Port', '192.0.2.31:8686', 'weak']], found: 'Its port answers on the network; no module reads the service itself.' }],
  ['s-dl', 'service', 'Download client', 'download', 'seen_from_outside', 'media-01', { svc: ['discovered', 'http://192.0.2.31:9091/', '192.0.2.31:9091', false], run: 'stopped',
    ids: [['Port', '192.0.2.31:9091', 'weak']], found: 'Its port answers on the network; no module reads the service itself.' }],
  ['s-dns', 'service', 'DNS resolver', 'DNS', 'module_in_read', 'dns-01', { svc: ['discovered', 'http://192.0.2.32:8080/admin/', '192.0.2.32:53', true], src: ['s6'], ids: [] }],
  ['s-wiki', 'service', 'Wiki', 'web application', 'seen_from_outside', 'apps-01', { svc: ['declared', 'https://192.0.2.35/', '192.0.2.35:443', false], declared: true,
    ids: [['Port', '192.0.2.35:443', 'weak']], found: 'Its port answers on the network; no module reads the service itself.' }],
  ['s-git', 'service', 'Git server', 'web application', 'seen_from_outside', 'apps-01', { svc: ['discovered', 'https://192.0.2.35:3000/', '192.0.2.35:3000', true], run: 'stopped', declared: true,
    ids: [['Port', '192.0.2.35:3000', 'weak']], found: 'Its port answers on the network; no module reads the service itself.' }],
  ['s-proxy', 'service', 'Reverse proxy', 'reverse proxy', 'seen_from_outside', 'proxy-01', { svc: ['discovered', 'https://192.0.2.33:81/', '192.0.2.33:443', true],
    ids: [['Port', '192.0.2.33:443', 'weak']], found: 'Its port answers on the network; no module reads the service itself.' }],
  ['s-acme', 'service', 'Certificate renewal', 'certificates', 'declared', 'proxy-01', { svc: [null, null, null, false], declared: true, ids: [] }],
  ['s-backup', 'service', 'Backup server', 'backup', 'module_in_read', 'bkp-1', { svc: ['discovered', 'https://192.0.2.34:8007/', '192.0.2.34:8007', true], src: ['s5'], declared: true,
    ids: [['Port', '192.0.2.34:8007', 'weak']] }],
  ['s-dhcp', 'service', 'DHCP server', 'DHCP', 'module_with_roles', 'fw-1', { svc: ['discovered', 'https://192.0.2.1/', '192.0.2.1:67', true], src: ['s4'], declared: true, ids: [] }],
  ['s-vpn', 'service', 'VPN endpoint', 'tunnel', 'module_with_roles', 'fw-1', { svc: [null, null, '192.0.2.1:51820', true], src: ['s4'], declared: true,
    ids: [['Port', '192.0.2.1:51820', 'weak']] }],
  ['s-nfs', 'service', 'NFS exports', 'file share', 'module_in_read', 'nas-1', { svc: [null, null, '192.0.2.20:2049', true], src: ['s3'], declared: true, ids: [] }],
  ['s-smb', 'service', 'SMB shares', 'file share', 'module_in_read', 'nas-1', { svc: [null, null, '192.0.2.20:445', false], src: ['s3'], ids: [] }],
  ['dev-57', 'equipment', '192.0.2.57', null, 'seen_from_outside', null, { opaque: true, address: '192.0.2.57', mac: '00:00:5E:00:53:57', src: ['s4'], note: 'Seen in DHCP leases only.',
    ids: [['MAC address', '00:00:5E:00:53:57', 'weak']], found: 'A DHCP lease on VLAN 20, read from fw-1.' }],
];

// A hostile text from "equipment" (CLAUDE.md section 6): shown literally, never interpreted. Problems scenario only.
export const HOSTILE_NAME = '<img src=x onerror="window.__pwned=1">‮abc';
const HOSTILE = ['hostile-01', 'guest', HOSTILE_NAME, 'virtual machine', 'module_in_read', 'hv-2', { address: '192.0.2.36', src: ['s2'], ids: [['Machine identifier', '2003', 'strong']],
  hw: [['vCPU', '1'], ['Memory', '1 GiB']] }];

const EDGES = [
  ['e1', 'wan', 'isp', 'path'], ['e2', 'isp', 'fw-1', 'path', 'unknown'], ['e3', 'fw-1', 'vlan10', 'member_of'], ['e4', 'fw-1', 'vlan20', 'member_of'],
  ['e5', 'vlan10', 'sw-1', 'link'], ['e6', 'sw-1', 'hv-1', 'link'], ['e7', 'sw-1', 'hv-2', 'link'], ['e8', 'sw-1', 'nas-1', 'link'],
  ['e9', 'hv-1', 'media-01', 'hosted_on'], ['e10', 'hv-1', 'dns-01', 'hosted_on'], ['e11', 'hv-2', 'proxy-01', 'hosted_on'], ['e12', 'hv-2', 'bkp-1', 'hosted_on'],
  ['e13', 'media-01', 's-media', 'hosted_on'], ['e14', 'dns-01', 's-dns', 'hosted_on'], ['e15', 'proxy-01', 's-proxy', 'hosted_on'], ['e17', 'hv-1', 'apps-01', 'hosted_on'],
  ['e18', 'media-01', 's-dl', 'hosted_on'], ['e27', 'media-01', 's-music', 'hosted_on'], ['e19', 'apps-01', 's-wiki', 'hosted_on'], ['e20', 'apps-01', 's-git', 'hosted_on'],
  ['e21', 'proxy-01', 's-acme', 'hosted_on'], ['e22', 'bkp-1', 's-backup', 'hosted_on'], ['e23', 'fw-1', 's-dhcp', 'hosted_on'], ['e24', 'fw-1', 's-vpn', 'hosted_on'],
  ['e25', 'nas-1', 's-nfs', 'hosted_on'], ['e26', 'nas-1', 's-smb', 'hosted_on'], ['e16', 'vlan20', 'dev-57', 'link'],
].map(([id, source, target, kind, label]) => ({ id, source, target, kind, label: label ?? null }));

/** [id, module, target, state, last contact age in ms, detail, executor, access_kind, in_clear, internet] */
const SOURCES = [
  ['s1', 'hypervisor API', 'hv-1', 'reporting', 3_000, 'Read 31 metrics.', 'http executor', 'api_credential', false, []],
  ['s2', 'hypervisor API', 'hv-2', 'reporting', 4_000, 'Read 24 metrics.', 'ssh executor', 'ssh_key', false, []],
  ['s3', 'storage API', 'nas-1', 'unreachable', 14 * MIN, 'Connection timed out (HTTPS 443). Values shown are the last ones read, 14 min ago.', 'http executor', 'api_credential', false, []],
  ['s4', 'firewall API', 'fw-1', 'reporting', 2_000, 'Read 18 metrics.', 'http executor', 'api_credential', false, []],
  ['s5', 'backup server API', 'bkp-1', 'reporting', 6_000, 'Read 9 metrics.', 'http executor', 'api_credential', false, []],
  ['s6', 'DNS resolver API', 'dns-01', 'nothing_to_report', 5_000, 'Reachable. No alert, no lag.', 'http executor', 'api_credential', false, []],
  ['s7', 'version source (upstream releases)', 'all', 'stale', 26 * HOUR, 'Last successful fetch 26 h ago (rate limited). "Latest version" values may be out of date.', 'http executor', 'none', false, ['releases.example']],
  ['s8', 'switch (SNMP)', 'sw-1', 'nothing_to_report', 8_000, 'Reachable. 3 ports up, no errors.', 'base executor', 'api_credential', true, []],
];

const FRESHNESS = [
  { id: 'f1', name: 'Hypervisor OS', level: 'firmware_os', entity_id: 'hv-1', channel: 'stable', installed: '5.2.6', installed_published: '2026-11-20', installed_on: '2026-11-24',
    latest: '5.2.6', latest_published: '2026-11-20', newer_series: '6.0', maintenance: 'maintained', note: 'Series 5.2 still maintained: 6.0 is information, not an error.' },
  { id: 'f2', name: 'Firewall OS', level: 'firmware_os', entity_id: 'fw-1', channel: 'community', installed: '3.8.2', installed_published: '2025-02-26', installed_on: '2025-03-04',
    latest: '3.8.9', latest_published: '2025-12-18', newer_series: '4.1', maintenance: 'end_of_life', note: 'Series 3.8 reached end of maintenance: moving to 4.1 is now needed.' },
  { id: 'f3', name: 'Media server', level: 'application', entity_id: 'media-01', channel: 'stable', installed: '1.41.2', installed_published: '2026-04-02', installed_on: '2026-04-05',
    latest: '1.43.0', latest_published: '2026-12-01', newer_series: null, maintenance: 'maintained', note: null },
  { id: 'f4', name: 'DNS resolver', level: 'application', entity_id: 'dns-01', channel: 'stable', installed: '2.4.0', installed_published: '2026-10-28', installed_on: '2026-11-02',
    latest: '2.4.0', latest_published: '2026-10-28', newer_series: null, maintenance: 'maintained', note: null },
  { id: 'f5', name: 'Reverse proxy', level: 'container_image', entity_id: 'proxy-01', channel: 'stable', installed: '1.6.4', installed_published: '2024-06-03', installed_on: null,
    latest: '1.9.1', latest_published: '2026-08-14', newer_series: null, maintenance: 'maintained', note: null },
  { id: 'f6', name: 'NAS firmware', level: 'firmware_os', entity_id: 'nas-1', channel: 'stable', installed: '4.0.3', installed_published: null, installed_on: null,
    latest: null, latest_published: null, newer_series: null, maintenance: null, note: 'No read-only source for the latest version: lag not computed.' },
  { id: 'f7', name: 'OS base packages', level: 'package', entity_id: 'apps-01', channel: 'security', installed: '3.20.4', installed_published: '2026-11-08', installed_on: '2026-11-10',
    latest: '3.20.4', latest_published: '2026-11-08', newer_series: '3.21', maintenance: 'maintained', note: null },
  { id: 'f8', name: 'Backup server', level: 'application', entity_id: 'bkp-1', channel: 'stable', installed: '2.1.8', installed_published: '2026-11-25', installed_on: '2026-11-28',
    latest: '2.1.8', latest_published: '2026-11-25', newer_series: '3.0', maintenance: 'maintained', note: null },
  { id: 'f9', name: 'Music manager', level: 'application', entity_id: 'media-01', channel: 'stable', installed: '2.6.3', installed_published: '2026-11-30', installed_on: '2026-12-02',
    latest: '2.6.3', latest_published: '2026-11-30', newer_series: null, maintenance: 'maintained', note: null },
];

const DRIFTS = [
  { id: 'd1', severity: 'alert', entity_id: 'bkp-1', subject: 'datastore "main"', title: 'Backup datastore filling, no garbage collection configured',
    declared: 'Retention 7 daily + 4 weekly; expired chunks reclaimed', observed: 'Prune runs; garbage collection job: none. Usage 87 %, +1.4 %/day', since: '2026-10-02', projection: 'Full in about 9 days' },
  { id: 'd2', severity: 'warning', entity_id: 'hv-1', subject: 'pool "ssd-pool"', title: 'Storage pool not covered by any backup job',
    declared: 'All guest storage backed up nightly', observed: '3 guest disks on "ssd-pool" are in no backup job', since: '2026-11-14', projection: null },
  { id: 'd3', severity: 'warning', entity_id: 'nas-1', subject: 'export "/export/media"', title: 'Network share still open to a retired machine',
    declared: 'Clients: media-01', observed: 'Clients: media-01, 192.0.2.31 (old-01, removed 2026-09-30)', since: '2026-09-30', projection: null },
  { id: 'd4', severity: 'warning', entity_id: 'proxy-01', subject: 'root filesystem', title: 'Root filesystem of a remote server filling up',
    declared: 'Alert threshold 80 %', observed: '74 %, +0.3 %/day (container logs)', since: '2026-12-01', projection: '80 % in about 20 days' },
];

const CHECKS = [
  ['d1', 'Backup servers whose storage fills without garbage collection'],
  ['d3', 'Network shares still open to machines that no longer need them'],
  ['d2', 'Storage pools that no backup covers'],
  ['d4', 'Root filesystems of remote servers filling up'],
];

// ------------------------------------------------------------------ helpers

export function humanDuration(days) {
  if (days < 14) return `${days} day${days === 1 ? '' : 's'}`;
  if (days < 60) return `${Math.round(days / 7)} weeks`;
  if (days < 365) return `${Math.round(days / 30.4)} months`;
  const y = Math.floor(days / 365);
  const m = Math.round((days - y * 365) / 30.4);
  return m ? `${y} yr ${m} mo` : `${y} year${y > 1 ? 's' : ''}`;
}

const iso = (ms) => new Date(ms).toISOString().replace(/\.\d{3}Z$/, 'Z');
/** ADR 0020, computed here because the mock stands in for the core (Q6): a service that is not running is an alert when it must run, information otherwise. */
export const runDisplayState = (runState, mustRun) => (runState === 'running' ? 'fine' : mustRun ? 'alert' : 'information');
export const worst = (states) => states.reduce((a, b) => (RANK[b] < RANK[a] ? b : a), 'fine');

function freshnessOf(raw) {
  const computable = raw.latest && raw.installed_published && raw.latest_published;
  const lag_days = computable ? Math.max(0, Math.round((Date.parse(raw.latest_published) - Date.parse(raw.installed_published)) / DAY)) : null;
  let status;
  if (!computable) status = 'lag_not_computed';
  else if (raw.maintenance === 'end_of_life') status = 'series_ended';
  else if (raw.installed !== raw.latest) status = 'update_available';
  else if (raw.newer_series) status = 'newer_series';
  else status = 'current';
  const state = { series_ended: 'alert', update_available: 'warning', newer_series: 'information', lag_not_computed: 'unknown', current: 'fine' }[status];
  return { ...raw, lag_days, status, state };
}

/**
 * Build the whole world for a scenario: problems | healthy | loading | empty.
 * `opts.now` is the clock, `opts.mustRun` and `opts.admin` hold the user's declarations (overrides).
 */
export function buildWorld(scenario = 'problems', opts = {}) {
  const now = opts.now ?? Date.now();
  const mustRunOv = opts.mustRun ?? {};
  const adminOv = opts.admin ?? {};
  const empty = scenario === 'empty';
  const healthy = scenario === 'healthy';

  // sources
  const sources = empty ? [] : SOURCES.map(([id, module, target, state, age, detail, executor, access_kind, in_clear, internet]) => {
    let st = state, ag = age, det = detail;
    if (healthy && (st === 'unreachable' || st === 'stale')) { st = 'reporting'; ag = 3_000; det = 'Reachable.'; }
    return { id, module, target, state: st, last_contact: iso(now - ag), detail: det, executor, in_clear, access_kind, internet };
  });
  const srcById = new Map(sources.map((s) => [s.id, s]));

  // freshness
  const freshness = empty ? [] : FRESHNESS.map((f) => {
    let r = { ...f };
    if (healthy && freshnessOf(f).status === 'update_available') r = { ...r, installed: r.latest, installed_published: r.latest_published };
    if (healthy && f.maintenance === 'end_of_life') {
      const v = `${f.newer_series}.2`;
      r = { ...r, installed: v, latest: v, installed_published: '2026-11-12', latest_published: '2026-11-12', installed_on: '2026-11-20', newer_series: null,
        maintenance: 'maintained', note: `Moved from the ended ${f.installed.split('.').slice(0, 2).join('.')} series.` };
    }
    return freshnessOf(r);
  });

  const drifts = empty || healthy ? [] : DRIFTS.map((d) => ({ ...d }));
  const checks = empty ? [] : CHECKS.map(([fid, label]) => {
    const found = drifts.find((d) => d.id === fid);
    return { id: `check-${fid}`, label, result: found ? 'found' : 'nothing_found', finding_id: found ? found.id : null };
  });

  // entities (first pass: facts without state)
  const rows = empty ? [] : [...ENTITIES, ...(scenario === 'problems' ? [HOSTILE] : [])];
  const byId = new Map(rows.map((r) => [r[0], r]));
  const hostOf = (id) => {
    let r = byId.get(id);
    while (r && r[1] !== 'equipment' && r[5]) r = byId.get(r[5]);
    return r && r[1] === 'equipment' ? r[0] : null;
  };
  const links = new Map(rows.map((r) => [r[0], []]));
  const edges = empty ? [] : [...EDGES, ...(scenario === 'problems' ? [{ id: 'e28', source: 'hv-2', target: 'hostile-01', kind: 'hosted_on', label: null }] : [])];
  for (const e of edges) {
    if (e.kind === 'hosted_on') continue;
    links.get(e.source)?.push(e.target);
    links.get(e.target)?.push(e.source);
  }

  const entities = rows.map(([id, type, name, role, coverage, parent, x]) => {
    const srcIds = x.src ?? [];
    const lastReads = srcIds.map((s) => Date.parse(srcById.get(s).last_contact));
    let service = null;
    if (type === 'service') {
      const [origin, url, endpoint, must] = x.svc;
      const declared = adminOv[id] ?? (origin === 'declared' ? url : null);
      const discovered = origin === 'discovered' ? url : null;
      const effective = declared ?? discovered;
      const runState = healthy ? 'running' : (x.run ?? 'running');
      const mustRun = mustRunOv[id] ?? must;
      service = {
        run_state: runState,
        must_run: mustRun,
        run_display_state: runDisplayState(runState, mustRun),
        endpoint,
        admin: { discovered, declared, effective, origin: declared ? 'declared' : discovered ? 'discovered' : null },
      };
    }
    const smartRaw = x.smart ?? [];
    const smart = smartRaw.map(([device, model, status, reallocated, power_on_hours]) =>
      (healthy && (status === 'warning' || status === 'failed') ? { device, model, status: 'passed', reallocated: 0, power_on_hours } : { device, model, status, reallocated, power_on_hours }));
    return {
      id, type, name, role, opaque: !!x.opaque, coverage, state: 'fine', state_word: null,
      parent_id: parent, host_id: type === 'network' ? null : hostOf(id), link_ids: links.get(id) ?? [],
      address: x.address ?? null, mac: x.mac ?? null, os: x.os ?? null,
      note: healthy && id === 'nas-1' ? null : (x.note ?? null), found_by: x.found ?? null, declared: !!x.declared,
      identifiers: D(x.ids ?? []), hardware: H(x.hw ?? []), smart, disk_label: x.disk ?? null, temperature_source: x.tempSource ?? null,
      source_ids: srcIds, last_read: lastReads.length ? iso(Math.max(...lastReads)) : null, service,
    };
  });
  const entById = new Map(entities.map((e) => [e.id, e]));

  // state of each entity: the worst of its own findings (the core is the authority, Q6)
  const frozenOwn = (e) => e.source_ids.some((s) => srcById.get(s).state === 'unreachable');
  const frozen = (e) => { for (let c = e; c; c = entById.get(c.parent_id)) if (frozenOwn(c)) return true; return false; };
  for (const e of entities) {
    const st = [];
    const reasons = [];
    if (frozen(e)) st.push('unreachable');
    if (e.source_ids.some((s) => srcById.get(s).state === 'stale')) st.push('stale');
    for (const d of drifts.filter((x) => x.entity_id === e.id)) st.push(d.severity === 'information' ? 'information' : d.severity);
    for (const f of freshness.filter((x) => x.entity_id === e.id)) if (f.state !== 'fine') st.push(f.state);
    for (const k of e.smart) { if (k.status === 'failed') st.push('alert'); if (k.status === 'warning') st.push('warning'); }
    if (e.opaque) st.push('unknown');
    let word = null;
    if (e.service && e.service.run_state !== 'running') {
      const s = e.service.run_display_state;
      st.push(s); reasons.push(s); word = e.service.run_state;
    }
    if (!st.length && e.source_ids.length && e.source_ids.every((s) => srcById.get(s).state === 'nothing_to_report')) st.push('nothing_to_report');
    e.state = worst(st);
    e.state_word = word && reasons.includes(e.state) ? word : null;
  }

  // attention: one item per issue. Counted states: unreachable, alert, warning, stale.
  const items = [];
  for (const s of sources) {
    if (s.state === 'unreachable') items.push({ id: `src-${s.id}`, state: 'unreachable', kind: 'source', ref: s.id, title: `${s.target} cannot be reached`, detail: `${s.module} · last read ${Math.round((now - Date.parse(s.last_contact)) / MIN)} min ago` });
    if (s.state === 'stale') items.push({ id: `src-${s.id}`, state: 'warning', kind: 'source', ref: s.id, title: `${s.module}: data is stale`, detail: `last success ${Math.round((now - Date.parse(s.last_contact)) / HOUR)} h ago` });
  }
  for (const f of freshness) {
    const host = f.entity_id;
    if (f.status === 'series_ended') items.push({ id: `fr-${f.id}`, state: 'alert', kind: 'freshness', ref: f.id, title: `${f.name} ${f.installed}: series no longer maintained`, detail: `${host} · ${f.newer_series} available` });
    if (f.status === 'update_available') items.push({ id: `fr-${f.id}`, state: 'warning', kind: 'freshness', ref: f.id, title: `${f.name} ${humanDuration(f.lag_days)} behind`, detail: `${host} · ${f.installed} → ${f.latest}` });
    if (f.status === 'newer_series') items.push({ id: `fr-${f.id}`, state: 'information', kind: 'freshness', ref: f.id, title: `${f.name}: series ${f.newer_series} exists`, detail: `${host} · current series still maintained` });
    if (f.status === 'lag_not_computed') items.push({ id: `fr-${f.id}`, state: 'information', kind: 'freshness', ref: f.id, title: `${f.name}: lag not computed`, detail: `${host} · latest version not provided` });
  }
  for (const d of drifts) items.push({ id: `dr-${d.id}`, state: d.severity, kind: 'drift', ref: d.id, title: d.title, detail: `${d.entity_id} / ${d.subject}${d.projection ? ` · ${d.projection}` : ''}` });
  for (const e of entities) {
    if (e.service && e.service.run_state !== 'running') {
      const must = e.service.must_run;
      items.push({ id: `svc-${e.id}`, state: e.service.run_display_state, kind: 'service', ref: e.id, title: `${e.name} is ${e.service.run_state}`,
        detail: `on ${e.parent_id} · ${must ? 'you declared it must run' : 'not declared as must run'}` });
    }
    for (const k of e.smart) {
      if (k.status === 'failed' || k.status === 'warning') items.push({ id: `hw-${e.id}-${k.device}`, state: k.status === 'failed' ? 'alert' : 'warning', kind: 'entity', ref: e.id,
        title: `${e.name} ${k.device}: SMART ${k.status}`, detail: `${k.model} · ${k.reallocated} reallocated sectors` });
    }
  }
  items.sort((a, b) => RANK[a.state] - RANK[b.state]);

  const facts = {
    sources_total: sources.length,
    sources_answering: sources.filter((s) => s.state !== 'unreachable').length,
    entities_watched: entities.length,
    versions_tracked: freshness.length,
    drift_checks: checks.length,
    drift_open: drifts.length,
  };

  const series = empty ? [] : SERIES_DEFS.map((s) => {
    const m = MEASURES.find((x) => x.name === s.measure);
    return { measure: s.measure, entity_id: s.entity_id, label: `${m.label} · ${s.entity_id}`, unit: m.unit };
  });
  const catalogue = {
    entity_types: ENTITY_TYPES, coverage_degrees: COVERAGE_DEGREES, software_levels: SOFTWARE_LEVELS, maintenance: MAINTENANCE,
    display_states: DISPLAY_STATES, measures: MEASURES, series,
  };

  return { scenario, now, entities, edges, sources, freshness, drifts, checks, attention: items, facts, catalogue,
    /** The source of nas-1 is unreachable: its series stop being fed. */
    frozenEntityIds: entities.filter(frozenOwn).map((e) => e.id) };
}

// ------------------------------------------------------------------ time series

export function mulberry32(a) {
  return () => {
    a |= 0; a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const INTERVAL_MS = 2500;
export const HISTORY = 720;

/** Series store: 720 samples per series at 2500 ms, deterministic. Frozen entities get gaps (null), never zeros. */
export function createSeriesStore(scenario, now = Date.now()) {
  const rnd = mulberry32(7);
  const empty = scenario === 'empty';
  const frozenIds = scenario === 'healthy' || empty ? [] : ['nas-1'];
  const lostAt = now - 14 * MIN;
  const store = new Map();
  const key = (m, e) => `${m}|${e}`;
  for (const d of empty ? [] : SERIES_DEFS) {
    const unit = MEASURES.find((x) => x.name === d.measure).unit;
    const s = { ...d, unit, v: d.base, points: [], frozen: frozenIds.includes(d.entity_id) };
    const step = () => {
      s.v += (rnd() - 0.5) * d.spread * 0.6 + (d.base - s.v) * 0.05;
      s.v = Math.max(d.min, Math.min(d.max, s.v));
      return unit === 'By/s' ? Math.round(s.v) : Math.round(s.v * 10) / 10;
    };
    s.step = step;
    for (let i = HISTORY; i > 0; i--) {
      const t = now - i * INTERVAL_MS;
      const v = step();
      s.points.push({ t, v: s.frozen && t >= lostAt ? null : v });
    }
    store.set(key(d.measure, d.entity_id), s);
  }
  return {
    key,
    get: (m, e) => store.get(key(m, e)) ?? null,
    all: () => [...store.values()],
    /** Advance one sample for every series. Returns the live measures to announce (frozen ones are not announced). */
    tick(t = Date.now()) {
      const out = [];
      for (const s of store.values()) {
        const v = s.step();
        const p = { t, v: s.frozen ? null : v };
        s.points.push(p);
        if (s.points.length > HISTORY) s.points.shift();
        if (!s.frozen) out.push({ measure: s.measure, entity_id: s.entity_id, t: iso(t), v });
      }
      return out;
    },
    push(m, e, v, t = Date.now()) {
      let s = store.get(key(m, e));
      if (!s) {
        const unit = MEASURES.find((x) => x.name === m)?.unit ?? '1';
        s = { measure: m, entity_id: e, unit, points: [], frozen: false, step: () => v };
        store.set(key(m, e), s);
      }
      s.points.push({ t, v });
      if (s.points.length > HISTORY) s.points.shift();
      return { measure: m, entity_id: e, t: iso(t), v };
    },
    query(m, e, rangeSeconds, t = Date.now()) {
      const s = store.get(key(m, e));
      const unit = s?.unit ?? MEASURES.find((x) => x.name === m)?.unit ?? '1';
      // the last range/interval samples: a 30 min range holds exactly 720 samples, none dropped
      void t;
      const pts = (s?.points ?? []).slice(-Math.ceil((rangeSeconds * 1000) / INTERVAL_MS));
      return { measure: m, entity_id: e, unit, points: pts.map((p) => ({ t: iso(p.t), v: p.v })) };
    },
  };
}

// ------------------------------------------------------------------ modules (ADR 0037)

/** Generic modules. `declared_methods` come from each manifest; `opt_in_methods` are those beyond GET, sorted. */
export const MODULES = [
  { name: 'hypervisor_api', kind: 'http', status: 'loaded', declared_methods: ['GET', 'HEAD', 'POST'] },
  { name: 'storage_api', kind: 'http', status: 'loaded', declared_methods: ['GET', 'PUT'] },
  { name: 'firewall_api', kind: 'http', status: 'loaded', declared_methods: ['GET'] },
  { name: 'switch_snmp', kind: 'base', status: 'loaded', declared_methods: ['GET'] },
  { name: 'legacy_probe', kind: 'http', status: 'refused', declared_methods: [] },
].map((m) => ({ ...m, opt_in_methods: m.declared_methods.filter((x) => x !== 'GET').sort() }));
