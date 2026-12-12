import type { Page } from '@playwright/test';
import {
  test, expect, open, openHome, goHash, dialog, tile, lastApi, entitiesOf, closeDialog, centreOffset, PHONE,
} from './fixtures';

const node = (page: Page, name: string) => page.getByRole('button', { name: new RegExp(`^${name}, `) });
const openRow = (page: Page, id: string) => page.locator(`#row-${id} .cell-btn`).click();
const title = (page: Page) => dialog(page).locator('.mtitle-main');
const scaleOf = async (page: Page) => {
  const style = (await page.locator('.react-flow__viewport').getAttribute('style')) ?? '';
  const m = /scale\(([\d.]+)\)/.exec(style);
  return m ? Number(m[1]) : Number.NaN;
};
const WORD: Record<string, string> = {
  unreachable: 'unreachable', alert: 'alert', warning: 'warning', stale: 'data stale', unknown: 'unknown',
  information: 'information', nothing_to_report: 'nothing to report', fine: 'all good',
};
const kv = (page: Page, scope: ReturnType<typeof dialog>, label: string) =>
  scope.locator('.kv > div').filter({ has: page.locator('dt', { hasText: new RegExp(`^${label}$`) }) });

test('topology_node_modal', async ({ page, boot }) => {
  const mock = await boot();
  await open(page, mock, 'topology');
  await expect(page.locator('.react-flow__node').first()).toBeVisible();
  await expect.poll(() => scaleOf(page)).toBeGreaterThan(0);
  const nodes = await page.locator('.react-flow__node').count();
  expect(nodes).toBeGreaterThan(20);
  // Not only the default zoom: zoom out once with the control, so that "the same zoom" is a zoom the user chose.
  await page.locator('.react-flow__controls-zoomout').click();
  await expect.poll(async () => { const a = await scaleOf(page); await page.waitForTimeout(250); return Math.abs(a - (await scaleOf(page))) < 0.001; }).toBe(true);
  const zoom = await scaleOf(page);

  // A node opens a modal centred in the window, over the same page.
  await node(page, 'hv-1').first().click();
  await expect(dialog(page)).toBeVisible();
  await expect(title(page)).toContainText('hv-1');
  await expect.poll(() => centreOffset(page)).toBeLessThanOrEqual(10);
  await expect(page).toHaveURL(/#\/topology$/);
  await expect(page.locator('.react-flow__node')).toHaveCount(nodes);

  // A relation link switches the same modal to the other entity.
  await dialog(page).locator('.rel .chip-link', { hasText: 'sw-1' }).click();
  await expect(dialog(page)).toHaveCount(1);
  await expect(title(page)).toContainText('sw-1');
  await expect.poll(() => centreOffset(page)).toBeLessThanOrEqual(10);
  await expect(page).toHaveURL(/#\/topology$/);
  await expect(page.locator('.react-flow__node')).toHaveCount(nodes);

  // Closing returns to the map, at the same zoom, still at the same address.
  await closeDialog(page);
  await expect(page).toHaveURL(/#\/topology$/);
  await expect(page.locator('.react-flow__node')).toHaveCount(nodes);
  expect(Math.abs((await scaleOf(page)) - zoom)).toBeLessThan(0.001);

  // From an inventory row (the name, and the rest of the row).
  await open(page, mock, 'inventory');
  await openRow(page, 'hv-1');
  await expect(title(page)).toContainText('hv-1');
  await expect.poll(() => centreOffset(page)).toBeLessThanOrEqual(10);
  await expect(page).toHaveURL(/#\/inventory$/);
  await closeDialog(page);
  await page.locator('#row-fw-1 td:nth-child(3)').click();
  await expect(title(page)).toContainText('fw-1');
  await closeDialog(page);

  // From Home: an item of the needs-attention list, and an item of a tile.
  await openHome(page, mock);
  await page.locator('.att-row').first().click();
  await expect(dialog(page)).toBeVisible();
  await expect.poll(() => centreOffset(page)).toBeLessThanOrEqual(10);
  await expect(page).toHaveURL(/#\/home$/);
  await closeDialog(page);
  await tile(page, 'Topology').scrollIntoViewIfNeeded();
  await tile(page, 'Topology').getByRole('button', { name: /^fw-1, / }).first().click();
  await expect(title(page)).toContainText('fw-1');
  await expect.poll(() => centreOffset(page)).toBeLessThanOrEqual(10);
  await closeDialog(page);

  // On a phone the modal is the whole screen.
  await page.setViewportSize(PHONE);
  await open(page, mock, 'inventory');
  await page.locator('#row-hv-1').click();
  await expect(title(page)).toContainText('hv-1');
  await expect.poll(async () => {
    const b = await dialog(page).boundingBox();
    return b ? [Math.round(b.x), Math.round(b.y), Math.round(b.width), Math.round(b.height)] : null;
  }).toEqual([0, 0, PHONE.width, PHONE.height]);
});

interface Case {
  id: string; kicker: string; name: string; degree: number; label: string; answers: string;
  strong: string[]; weak: string[]; versions: number; drift: number; sources: number; links: string[];
}
const CASES: Case[] = [
  { id: 'hv-1', kicker: 'Equipment · hypervisor', name: 'hv-1', degree: 4, label: 'module with roles', answers: '2 of 2 answer',
    strong: ['Machine identifier'], weak: ['Host name'], versions: 1, drift: 1, sources: 2, links: ['sw-1'] },
  { id: 'media-01', kicker: 'Guest · container', name: 'media-01', degree: 4, label: 'module with roles', answers: '1 of 1 answer',
    strong: ['Machine identifier'], weak: [], versions: 2, drift: 0, sources: 1, links: ['hv-1'] },
  { id: 's-media', kicker: 'Service · media', name: 'Media server', degree: 2, label: 'seen from outside', answers: 'no module sees it',
    strong: [], weak: ['Port'], versions: 0, drift: 0, sources: 0, links: ['media-01', 'hv-1'] },
  { id: 'vlan10', kicker: 'Network', name: 'VLAN 10 servers', degree: 3, label: 'module in read', answers: '1 of 1 answer',
    strong: ['VLAN ID'], weak: [], versions: 0, drift: 0, sources: 1, links: ['fw-1', 'sw-1'] },
  { id: 'dev-57', kicker: 'Unknown', name: '192.0.2.57', degree: 2, label: 'seen from outside', answers: '1 of 1 answer',
    strong: [], weak: ['MAC address'], versions: 0, drift: 0, sources: 1, links: ['VLAN 20 clients'] },
];

test('entity_modal_content', async ({ page, boot }) => {
  const mock = await boot();
  await open(page, mock, 'inventory');
  const ents = await entitiesOf(page, mock);
  for (const c of CASES) {
    await openRow(page, c.id);
    const d = dialog(page);
    const e = ents.find((x) => x.id === c.id)!;
    // Header: type, role, name.
    await expect(d.locator('.kicker')).toHaveText(c.kicker);
    await expect(title(page)).toContainText(c.name);
    // Strip: state, coverage on a four-step scale, sources answering, last read.
    const strip = d.locator('.mstrip > div');
    await expect(strip).toHaveCount(4);
    await expect(strip.nth(0).locator('.lbl')).toHaveText('State');
    await expect(strip.nth(0).locator('.tag')).toHaveText(e.state_word ?? WORD[e.state]);
    await expect(strip.nth(1).locator('.lbl')).toHaveText('Coverage degree');
    await expect(strip.nth(1).locator('.cov-pips i')).toHaveCount(4);
    await expect(strip.nth(1).locator('.cov-pips i.on')).toHaveCount(c.degree);
    await expect(strip.nth(1).locator('.cov-label')).toHaveText(`${c.degree}/4 · ${c.label}`);
    await expect(strip.nth(2).locator('.lbl')).toHaveText('Sources');
    await expect(strip.nth(2)).toContainText(c.answers);
    await expect(strip.nth(3).locator('.lbl')).toHaveText('Last read');
    if (c.sources) await expect(strip.nth(3)).toContainText(/ago$/);
    else await expect(strip.nth(3)).toContainText('not provided');
    // Identifiers are labelled strong or weak.
    // (A label can also be a hardware fact, such as a MAC address: one row with that label carries the strength.)
    for (const n of c.strong) await expect(kv(page, d, n).filter({ hasText: '· strong' })).toHaveCount(1);
    for (const n of c.weak) await expect(kv(page, d, n).filter({ hasText: '· weak' })).toHaveCount(1);
    // Relations are links, and each opens that entity.
    const links = d.locator('.rel .chip-link, .kv .chip-link');
    for (const l of c.links) await expect(links.filter({ hasText: l }).first()).toBeVisible();
    if (e.type !== 'service') await expect(d.locator('h3.msec-title', { hasText: /^Relations$/ })).toBeVisible();
    // Versions, drift, sources.
    await expect(d.locator('h3.msec-title', { hasText: new RegExp(`^Versions \\(${c.versions}\\)$`) })).toBeVisible();
    await expect(d.locator('h3.msec-title', { hasText: new RegExp(`^Drift \\(${c.drift}\\)$`) })).toBeVisible();
    await expect(d.locator('h3.msec-title', { hasText: new RegExp(`^Sources \\(${c.sources}\\)$`) })).toBeVisible();
    await expect(d.locator('.mrow-block')).toHaveCount(c.sources);
    // Only an unreachable source freezes; only an opaque device is "unknown".
    await expect(d.locator('.banner-frozen')).toHaveCount(0);
    await expect(d.locator('.banner-unknown')).toHaveCount(e.opaque ? 1 : 0);
    if (e.opaque) {
      await expect(d.locator('.banner-unknown')).toContainText('Unknown is a valid answer.');
      expect(e.found_by).toBeTruthy();
      await expect(d.locator('.banner-unknown')).toContainText(`Found through: ${e.found_by}`);
    }
    await closeDialog(page);
  }

  // The other opaque device says how it was found too.
  await openRow(page, 'isp');
  await expect(dialog(page).locator('.banner-unknown')).toContainText('Unknown is a valid answer.');
  await expect(dialog(page).locator('.banner-unknown')).toContainText(`Found through: ${ents.find((x) => x.id === 'isp')!.found_by}`);
  await closeDialog(page);

  // An unreachable source: the banner says "unreachable · frozen", with the age of the last read.
  await openRow(page, 'nas-1');
  const d = dialog(page);
  await expect(d.locator('.banner-frozen')).toContainText('unreachable · frozen');
  await expect(d.locator('.banner-frozen')).toContainText(/has not answered for 1[45] min/);
  await expect(d.locator('.mstrip > div').nth(3)).toContainText(/1[45] min ago/);
  await expect(d.locator('.mstrip > div').nth(0).locator('.tag')).toHaveText('unreachable');
  await expect(d.locator('.mrow-block').first()).toContainText('unreachable');

  // The footer leads to the inventory, on that row.
  await d.getByRole('button', { name: 'Open in inventory' }).click();
  await expect(page).toHaveURL(/#\/inventory/);
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.locator('#row-nas-1')).toBeVisible();
});

test('runs_on_equipment', async ({ page, boot }) => {
  const mock = await boot();
  await open(page, mock, 'inventory');
  const plan: Record<string, string[]> = {
    'media-01': ['Media server', 'Music manager', 'Download client'], 'dns-01': ['DNS resolver'], 'apps-01': ['Wiki', 'Git server'],
  };
  const services = Object.values(plan).flat();
  await openRow(page, 'hv-1');
  let d = dialog(page);
  await expect(d.locator('h3.msec-title', { hasText: /^Runs on this equipment \(9\)$/ })).toBeVisible();
  for (const [g, svcs] of Object.entries(plan)) {
    const group = d.locator('.runs-group').filter({ has: page.locator('.runs-guest', { hasText: g }) });
    await expect(group).toHaveCount(1);
    for (const s of svcs) await expect(group.locator('.mrow', { hasText: s })).toHaveCount(1);
  }
  await expect(d.locator('.runs-svcs .mrow', { hasText: 'Media server' })).toContainText('running');
  await expect(d.locator('.runs-svcs .mrow', { hasText: 'Download client' })).toContainText('stopped');
  await expect(d.locator('.runs-svcs .mrow', { hasText: 'Git server' })).toContainText('stopped');
  await closeDialog(page);

  // Every line opens its own modal.
  for (const g of Object.keys(plan)) {
    await openRow(page, 'hv-1');
    await dialog(page).locator('.runs-guest', { hasText: g }).click();
    await expect(title(page)).toContainText(g);
    await expect(dialog(page).locator('.kicker')).toContainText('Guest');
    await closeDialog(page);
  }
  for (const s of services) {
    await openRow(page, 'hv-1');
    await dialog(page).locator('.runs-svcs .mrow', { hasText: s }).click();
    await expect(title(page)).toContainText(s);
    await expect(dialog(page).locator('.kicker')).toContainText('Service');
    await closeDialog(page);
  }

  // Services that run directly on an equipment, with no guest in between.
  await openRow(page, 'fw-1');
  d = dialog(page);
  await expect(d.locator('h3.msec-title', { hasText: /^Runs on this equipment \(2\)$/ })).toBeVisible();
  await expect(d.locator('.runs-direct')).toContainText('Directly on fw-1');
  await expect(d.locator('.runs-guest')).toHaveCount(0);
  for (const s of ['DHCP server', 'VPN endpoint']) await expect(d.locator('.runs-svcs .mrow', { hasText: s })).toHaveCount(1);
  await d.locator('.runs-svcs .mrow', { hasText: 'VPN endpoint' }).click();
  await expect(title(page)).toContainText('VPN endpoint');
  await closeDialog(page);

  // A guest modal has "Runs in this guest", and its lines open their own modal.
  await openRow(page, 'media-01');
  d = dialog(page);
  await expect(d.locator('h3.msec-title', { hasText: /^Runs in this guest \(3\)$/ })).toBeVisible();
  for (const s of plan['media-01']) await expect(d.locator('.runs-svcs .mrow', { hasText: s })).toHaveCount(1);
  await expect(d.locator('.runs-svcs .mrow', { hasText: 'Download client' })).toContainText('stopped');
  await expect(d.locator('.runs-svcs .mrow', { hasText: 'Music manager' })).toContainText('running');
  for (const s of plan['media-01']) {
    await d.locator('.runs-svcs .mrow', { hasText: s }).click();
    await expect(title(page)).toContainText(s);
    await expect(dialog(page).locator('.kicker')).toContainText('Service');
    await closeDialog(page);
    await openRow(page, 'media-01');
    d = dialog(page);
  }
  await closeDialog(page);

  // The inventory row of an equipment counts what runs on it, and selecting the text applies the host filter.
  await expect(page.locator('#row-fw-1 td:nth-child(5)')).toHaveText('2 services →');
  await expect(page.locator('#row-sw-1 td:nth-child(5)')).toHaveText('none');
  const counter = page.locator('#row-hv-1 td:nth-child(5) button');
  await expect(counter).toHaveText('3 guests · 6 services →');
  await counter.click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByRole('combobox', { name: 'Filter by host' })).toHaveValue('Runs on hv-1');
  const ents = await entitiesOf(page, mock);
  const expected = ents.filter((e) => e.id === 'hv-1' || e.host_id === 'hv-1').map((e) => e.id).sort();
  expect(expected.length).toBe(10);
  const shown = await page.locator('table tbody tr').evaluateAll((trs) => trs.map((t) => t.id.replace(/^row-/, '')).sort());
  expect(shown).toEqual(expected);
});

async function openService(page: Page, name: string) {
  await tile(page, 'Services').scrollIntoViewIfNeeded();
  await tile(page, 'Services').getByRole('button', { name: new RegExp(`^${name}, service`) }).first().click();
  await expect(dialog(page).locator('.mtitle-main')).toContainText(name);
}
const adminLink = (page: Page, name: string) => dialog(page).getByRole('link', { name: new RegExp(`Open the admin page of ${name}`) });

test('service_admin_page', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  await openService(page, 'Media server');
  let d = dialog(page);
  // The admin box: full address, origin, "Open admin page".
  await expect(d.locator('.admin-box .lbl')).toHaveText('Admin page · discovered by a module');
  await expect(d.locator('.admin-url')).toHaveText('https://192.0.2.31:8920/');
  await expect(adminLink(page, 'Media server')).toContainText('Open admin page');
  await expect(adminLink(page, 'Media server')).toHaveAttribute('href', 'https://192.0.2.31:8920/');
  await expect(adminLink(page, 'Media server')).toHaveAttribute('target', '_blank');
  await expect(adminLink(page, 'Media server')).toHaveAttribute('rel', /noopener/);
  await expect(page.locator('iframe')).toHaveCount(0);
  // The service section: run state, guest and equipment as links, address and port, role, coverage, declared or discovered, must run.
  await expect(d.locator('h3.msec-title', { hasText: /^Service$/ })).toBeVisible();
  await expect(kv(page, d, 'Run state')).toContainText('running');
  await expect(kv(page, d, 'In guest').locator('.chip-link')).toContainText('media-01');
  await expect(kv(page, d, 'On equipment').locator('.chip-link')).toContainText('hv-1');
  await expect(kv(page, d, 'Address and port')).toContainText('192.0.2.31:8920');
  await expect(kv(page, d, 'Role')).toContainText('media');
  await expect(kv(page, d, 'Coverage')).toContainText('2/4 · seen from outside');
  await expect(kv(page, d, 'Declared or discovered')).toContainText('discovered');
  await expect(kv(page, d, 'Must run').getByRole('switch', { name: 'Media server must run' })).toHaveCount(1);
  // The guest and equipment links open their own modal.
  await kv(page, d, 'In guest').locator('.chip-link').click();
  await expect(title(page)).toContainText('media-01');
  await closeDialog(page);

  // A bad address is refused with a message, and nothing is sent.
  await openService(page, 'Media server');
  d = dialog(page);
  await d.getByRole('button', { name: 'Declare address' }).click();
  const input = d.getByRole('textbox', { name: 'Admin page address' });
  for (const bad of ['javascript:alert(1)', 'ftp://files.example/x']) {
    await input.fill(bad);
    await expect(d.getByText('Only an http:// or https:// address is accepted.')).toBeVisible();
    await expect(d.getByRole('button', { name: 'Save' })).toBeDisabled();
  }
  expect(lastApi(mock, 'PUT', /declarations\/admin-address$/).length).toBe(0);
  // A good one is declared through the API, and wins; the discovered one stays visible.
  await input.fill('https://media.example.test/');
  await d.getByRole('button', { name: 'Save' }).click();
  await expect(adminLink(page, 'Media server')).toHaveAttribute('href', 'https://media.example.test/');
  await expect(d.locator('.admin-box .lbl')).toHaveText('Admin page · declared by you');
  await expect(d.locator('.admin-url')).toHaveText('https://media.example.test/');
  await expect(d.locator('.admin-box')).toContainText('Your address replaces the discovered one, https://192.0.2.31:8920/.');
  const puts = lastApi(mock, 'PUT', /entities\/s-media\/declarations\/admin-address$/);
  expect(puts.length).toBe(1);
  expect(puts[0].body).toEqual({ url: 'https://media.example.test/' });
  // Edit accepts http and https only, too.
  await d.getByRole('button', { name: 'Edit address' }).click();
  await expect(input).toHaveValue('https://media.example.test/');
  await input.fill('http://media.example.test:8080/x');
  await d.getByRole('button', { name: 'Save' }).click();
  await expect(d.locator('.admin-url')).toHaveText('http://media.example.test:8080/x');
  expect(lastApi(mock, 'PUT', /declarations\/admin-address$/).length).toBe(2);
  await closeDialog(page);

  // The declaration survives a reload.
  await page.reload();
  await expect(page.locator('[data-attention]')).toBeVisible();
  await openService(page, 'Media server');
  d = dialog(page);
  await expect(d.locator('.admin-url')).toHaveText('http://media.example.test:8080/x');
  await expect(d.locator('.admin-box .lbl')).toHaveText('Admin page · declared by you');
  await expect(d.locator('.admin-box')).toContainText('https://192.0.2.31:8920/');
  // "Back to discovered" removes it, and that survives a reload as well.
  await d.getByRole('button', { name: 'Edit address' }).click();
  await d.getByRole('button', { name: 'Back to discovered' }).click();
  await expect(d.locator('.admin-url')).toHaveText('https://192.0.2.31:8920/');
  await expect(d.locator('.admin-box .lbl')).toHaveText('Admin page · discovered by a module');
  await expect(d.locator('.admin-box')).not.toContainText('replaces the discovered one');
  expect(lastApi(mock, 'DELETE', /entities\/s-media\/declarations\/admin-address$/).length).toBe(1);
  await closeDialog(page);
  await page.reload();
  await expect(page.locator('[data-attention]')).toBeVisible();
  await openService(page, 'Media server');
  await expect(dialog(page).locator('.admin-url')).toHaveText('https://192.0.2.31:8920/');
  await closeDialog(page);

  // With no address, the box says so, offers no link, and a declared address can be removed again.
  await openService(page, 'Certificate renewal');
  d = dialog(page);
  await expect(d.locator('.admin-box')).toContainText('No admin page known.');
  await expect(d.getByRole('link', { name: /Open the admin page/ })).toHaveCount(0);
  await expect(d.getByRole('button', { name: 'Open admin page' })).toHaveCount(0);
  await d.getByRole('button', { name: 'Declare address' }).click();
  await input.fill('https://ops.example.test/');
  await d.getByRole('button', { name: 'Save' }).click();
  await expect(adminLink(page, 'Certificate renewal')).toHaveAttribute('href', 'https://ops.example.test/');
  await expect(d.locator('.admin-box .lbl')).toHaveText('Admin page · declared by you');
  await d.getByRole('button', { name: 'Edit address' }).click();
  await d.getByRole('button', { name: 'Remove' }).click();
  await expect(d.locator('.admin-box')).toContainText('No admin page known.');
  expect(lastApi(mock, 'DELETE', /entities\/s-acme\/declarations\/admin-address$/).length).toBe(1);
});

test('must_run_everywhere', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  const before = (await entitiesOf(page, mock)).filter((e) => e.service);
  const total = before.length;
  const on = before.filter((e) => e.service!.must_run).length;
  await openHome(page, mock);
  const count = page.getByTestId('attention-count');
  const n = Number(await count.textContent());
  const sv = tile(page, 'Services');
  await sv.scrollIntoViewIfNeeded();
  await expect(sv).toContainText('1 that must run stopped');
  const puts = () => lastApi(mock, 'PUT', /declarations\/must-run$/);
  const settingsRow = (id: string) => page.locator(`tr[data-service="${id}"]`);
  const switchOf = (name: string) => page.getByRole('switch', { name: `${name} must run` });

  // In the modal: one write, then the change shows everywhere, with no reload.
  await openService(page, 'Download client');
  const d = dialog(page);
  await expect(switchOf('Download client')).not.toBeChecked();
  await expect(kv(page, d, 'Run state').locator('.tag')).toHaveClass(/tag-info/);
  await switchOf('Download client').click({ force: true });
  await expect(switchOf('Download client')).toBeChecked();
  expect(puts().length).toBe(1);
  expect(puts()[0].path).toBe('/api/v1/entities/s-dl/declarations/must-run');
  expect(puts()[0].body).toEqual({ value: true });
  await expect(d).toContainText('if it stops: alert');
  await expect(kv(page, d, 'Run state').locator('.tag')).toHaveClass(/tag-alert/);
  await expect(count).toHaveText(String(n + 1));
  await expect(sv).toContainText('2 that must run stopped');
  await closeDialog(page);
  await goHash(page, 'inventory');
  await expect(page.locator('#row-s-dl td:last-child .tag')).toHaveClass(/tag-alert/);
  await goHash(page, 'settings');
  await expect(switchOf('Download client')).toBeChecked();
  await expect(settingsRow('s-dl').locator('.tag')).toHaveClass(/tag-alert/);
  await expect(page.locator('.card', { hasText: 'Services that must run' }).first()).toContainText(`${on + 1} of ${total} switched on`);
  expect(puts().length).toBe(1);

  // In Settings: one write, and the same effect, with no reload.
  await switchOf('Download client').click({ force: true });
  await expect(switchOf('Download client')).not.toBeChecked();
  expect(puts().length).toBe(2);
  expect(puts()[1].body).toEqual({ value: false });
  await expect(settingsRow('s-dl').locator('.tag')).toHaveClass(/tag-info/);
  await goHash(page, 'inventory');
  await expect(page.locator('#row-s-dl td:last-child .tag')).toHaveClass(/tag-info/);
  await goHash(page, 'home');
  await expect(count).toHaveText(String(n));
  await expect(sv).toContainText('1 that must run stopped');
  await openService(page, 'Download client');
  await expect(switchOf('Download client')).not.toBeChecked();
  await expect(dialog(page)).toContainText('if it stops: information');
  await closeDialog(page);

  // Switching a stopped service that must run off, in Settings, takes it out of the alerts.
  await goHash(page, 'settings');
  await expect(switchOf('Git server')).toBeChecked();
  await switchOf('Git server').click({ force: true });
  await expect(switchOf('Git server')).not.toBeChecked();
  expect(puts().length).toBe(3);
  await expect(settingsRow('s-git').locator('.tag')).toHaveClass(/tag-info/);
  await expect(page.locator('.card', { hasText: 'Services that must run' }).first()).toContainText(`${on - 1} of ${total} switched on`);
  await goHash(page, 'inventory');
  await expect(page.locator('#row-s-git td:last-child .tag')).toHaveClass(/tag-info/);
  await goHash(page, 'home');
  await expect(count).toHaveText(String(n - 1));
  await expect(sv).not.toContainText('that must run stopped');
  await expect(sv).toContainText('2 stopped, not required');
});

test('unreachable_host_service_frozen', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  await openHome(page, mock);
  await openService(page, 'NFS exports');
  const d = dialog(page);
  // The last known run state, the unreachable marker and the age.
  await expect(d.locator('.banner-frozen')).toContainText('unreachable · frozen');
  await expect(d.locator('.banner-frozen')).toContainText(/has not answered for 1[45] min/);
  await expect(d.locator('.banner-frozen')).toContainText('not "nothing to report"');
  await expect(kv(page, d, 'Run state').locator('.tag')).toHaveClass(/tag-frozen/);
  await expect(kv(page, d, 'Run state')).toContainText(/running, last known 1[45] min ago/);
  await expect(d.locator('.mstrip > div').nth(0).locator('.tag')).toHaveText('unreachable');
  await expect(d.locator('.mstrip > div').nth(3)).toContainText(/1[45] min ago/);
  await expect(d.locator('.mstrip')).toContainText('answer');
  // Not shown as a plain "running".
  await expect(d.getByText(/^running$/)).toHaveCount(0);
  await closeDialog(page);
  // The Services tile of Home says the same for that host.
  await expect(tile(page, 'Services').getByRole('button', { name: /^NFS exports, service, running, last known/ })).toContainText(/last known|1[45] min ago/);
});

test('stale_counts_as_answering', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  const srcs = (await (await page.request.get(`${mock.url}/api/v1/sources`)).json()) as { items?: { state: string }[]; sources?: { state: string }[] };
  const list = srcs.items ?? srcs.sources ?? (srcs as unknown as { state: string }[]);
  const stale = list.filter((s) => s.state === 'stale').length;
  const down = list.filter((s) => s.state === 'unreachable').length;
  expect(stale).toBeGreaterThan(0);
  expect(down).toBeGreaterThan(0);
  await openHome(page, mock);
  const answering = list.length - down;
  await expect(page.locator('.livechip')).toContainText(`${answering} of ${list.length} sources answer`);
  await open(page, mock, 'sources');
  await expect(page.locator('[data-source-state="stale"]').first()).toBeVisible();
  await expect(page.locator('[data-source-group="stale"]')).toContainText(/still counts as answering|answer/i);
});

test('untrusted_text_is_inert', async ({ page, boot }) => {
  const hostile = '<img src=x onerror="window.__pwned=1">‮abc';
  const asked: string[] = [];
  page.on('request', (r) => { const u = new URL(r.url()); asked.push(u.pathname); });
  const mock = await boot({ scenario: 'problems' });
  await open(page, mock, 'inventory');
  await page.getByRole('textbox', { name: 'Search the inventory' }).fill('onerror');
  const row = page.locator('#row-hostile-01');
  await expect(row).toBeVisible();
  // The whole name is there as text, the direction override and the letters after it included.
  expect(await row.locator('.cell-btn').textContent()).toBe(hostile);
  await row.getByRole('button').first().click();
  await expect(title(page)).toBeVisible();
  expect(await title(page).textContent()).toBe(hostile);
  await expect(page.locator('img[src="x"]')).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { __pwned?: number }).__pwned)).toBeUndefined();
  await closeDialog(page);
  await open(page, mock, 'topology');
  await expect(page.locator('.react-flow__node').first()).toBeVisible();
  await expect(page.locator('img[src="x"]')).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { __pwned?: number }).__pwned)).toBeUndefined();
  // No request was made for the address in the markup, by the page or by the mock.
  expect(asked.length).toBeGreaterThan(5);
  expect(asked.filter((p) => p === '/x' || p.endsWith('/x'))).toEqual([]);
  expect(mock.requests.filter((r) => r.path === '/x' || r.path.endsWith('/x'))).toEqual([]);
});
