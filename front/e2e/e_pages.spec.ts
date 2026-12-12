import type { Page } from '@playwright/test';
import {
  test, expect, open, openHome, dialog, tile, lastApi, listOf, entitiesOf, closeDialog, PHONE, type ApiEntity,
} from './fixtures';
// @ts-expect-error the mock is plain JavaScript
import { humanDuration } from '../mock/world.mjs';

const rowIds = (page: Page) => page.locator('table tbody tr').evaluateAll((trs) => trs.map((t) => t.id.replace(/^row-/, '')).sort());
const pick = async (page: Page, select: string, option: string) => {
  await page.getByRole('combobox', { name: select }).click();
  await page.getByRole('option', { name: option, exact: true }).click();
};
const scaleOf = async (page: Page) => {
  const m = /scale\(([\d.]+)\)/.exec((await page.locator('.react-flow__viewport').getAttribute('style')) ?? '');
  return m ? Number(m[1]) : Number.NaN;
};

interface Cells { cells: string[]; tag: string }
const readRows = (page: Page): Promise<Cells[]> => page.locator('table tbody tr').evaluateAll((trs) => trs.map((tr) => {
  const td = Array.from(tr.querySelectorAll(':scope > td'));
  return { cells: td.map((c) => (c.textContent ?? '').trim()), tag: td[6]?.querySelector('.tag')?.className ?? '' };
}));
const LEVEL_RANK: Record<string, number> = { frozen: 0, alert: 1, warn: 2, stale: 2, unknown: 3, info: 4, quiet: 5, ok: 6 };
const hostKey = (cell: string) => (cell === 'none' || cell.endsWith('→') ? '~' : cell);
const SORT_KEYS: Record<string, (r: Cells) => string | number> = {
  Name: (r) => r.cells[0].toLowerCase(),
  Type: (r) => r.cells[1].toLowerCase(),
  Role: (r) => (r.cells[2] === 'none' ? '~' : r.cells[2]),
  // Each part of an address is compared as a number would be, and an entity with no address goes with the missing values.
  Address: (r) => (r.cells[3] === 'not provided' ? '~' : r.cells[3]).split(/[./:]/).map((x) => x.padStart(3, '0')).join('.'),
  'Runs on': (r) => hostKey(r.cells[4]),
  Coverage: (r) => Number(r.cells[5][0]),
  State: (r) => LEVEL_RANK[/tag-(\w+)/.exec(r.tag)![1]],
};
const sorted = (keys: (string | number)[], dir: 1 | -1) => keys.every((k, i) => i === 0 || (dir === 1 ? keys[i - 1] <= k : keys[i - 1] >= k));

test('inventory_table', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  const ents = await entitiesOf(page, mock);
  await open(page, mock, 'inventory');
  const head = page.locator('table thead th');
  await expect(head).toHaveText(['Name', 'Type', 'Role', 'Address', 'Runs on', 'Coverage', 'State']);
  await expect(page.locator('table tbody tr').first()).toBeVisible();
  const n = await page.locator('table tbody tr').count();
  expect(n).toBe(ents.length);
  await expect(page.locator('.foot-note')).toContainText(`${n} of ${n} shown`);

  // Every column sorts, both ways, and says so to assistive technology. The page starts sorted by state.
  for (const col of ['Name', 'Type', 'Role', 'Address', 'Runs on', 'Coverage', 'State']) {
    const th = page.locator('thead th').filter({ hasText: col });
    // The page starts sorted by state, but earlier columns have been sorted since: every first click sorts ascending.
    const first = 1;
    await th.getByRole('button').click();
    await expect(th).toHaveAttribute('aria-sort', first === 1 ? 'ascending' : 'descending');
    expect(sorted((await readRows(page)).map(SORT_KEYS[col]), first), `${col}, first click`).toBe(true);
    await th.getByRole('button').click();
    await expect(th).toHaveAttribute('aria-sort', first === 1 ? 'descending' : 'ascending');
    const second = (await readRows(page)).map(SORT_KEYS[col]);
    expect(sorted(second, first === 1 ? -1 : 1), `${col}, second click`).toBe(true);
    // The sort is real: the order is not the same as the one before, unless every value is equal.
    expect(new Set(second).size).toBeGreaterThan(1);
  }

  // Type tabs: each shows its count, and the rows are those of the type.
  const kind = (e: ApiEntity) => (e.opaque ? 'unknown' : e.type);
  for (const [label, key] of [['Equipment', 'equipment'], ['Guests', 'guest'], ['Services', 'service'], ['Networks', 'network'], ['Unknown', 'unknown']] as const) {
    const tab = page.getByRole('tab', { name: new RegExp(`^${label}`) });
    const want = ents.filter((e) => kind(e) === key).map((e) => e.id).sort();
    await expect(tab.locator('.tab-n')).toHaveText(String(want.length));
    await tab.click();
    await expect(tab).toHaveAttribute('aria-selected', 'true');
    expect(await rowIds(page)).toEqual(want);
  }
  await page.getByRole('tab', { name: /^All/ }).click();
  await expect(page.getByRole('tab', { name: /^All/ }).locator('.tab-n')).toHaveText(String(ents.length));

  // Search: name, role, address, host and MAC address.
  const search = page.getByRole('textbox', { name: 'Search the inventory' });
  await search.fill('media');
  await expect(page.locator('#row-media-01')).toBeVisible();
  await expect(page.locator('#row-fw-1')).toHaveCount(0);
  await search.fill('hypervisor');
  expect(await rowIds(page)).toEqual(['hv-1', 'hv-2']);
  await search.fill('192.0.2.31');
  await expect(page.locator('#row-media-01')).toBeVisible();
  await expect(page.locator('#row-hv-1')).toHaveCount(0);
  await search.fill('00:00:5E:00:53:57');
  expect(await rowIds(page)).toEqual(['dev-57']);
  await search.fill('no such thing anywhere');
  await expect(page.getByText('Nothing matches these filters.')).toBeVisible();
  await search.fill('');

  // Host filter.
  await pick(page, 'Filter by host', 'Runs on hv-2');
  expect(await rowIds(page)).toEqual(ents.filter((e) => e.id === 'hv-2' || e.host_id === 'hv-2').map((e) => e.id).sort());
  await page.getByRole('tab', { name: /^Services/ }).click();
  expect(await rowIds(page)).toEqual(ents.filter((e) => e.type === 'service' && e.host_id === 'hv-2').map((e) => e.id).sort());
  await page.getByRole('tab', { name: /^All/ }).click();
  await pick(page, 'Filter by host', 'Any host');
  expect((await rowIds(page)).length).toBe(ents.length);

  // State filter.
  const counted = ['unreachable', 'alert', 'warning', 'stale'];
  const states: [string, (e: ApiEntity) => boolean][] = [
    ['Needs attention', (e) => counted.includes(e.state)],
    ['Source unreachable', (e) => e.state === 'unreachable'],
    ['Unknown (opaque)', (e) => e.opaque || e.state === 'unknown'],
    ['All good', (e) => !counted.includes(e.state) && e.state !== 'unknown'],
  ];
  for (const [option, test_] of states) {
    await pick(page, 'Filter by state', option);
    const want = ents.filter(test_).map((e) => e.id).sort();
    expect(want.length, option).toBeGreaterThan(0);
    expect(await rowIds(page), option).toEqual(want);
  }
  await pick(page, 'Filter by state', 'Source unreachable');
  await expect(page.locator('#row-nas-1')).toBeVisible();
  await expect(page.locator('#row-fw-1')).toHaveCount(0);
  // Every row shows its state as a word.
  for (const t of await page.locator('table tbody tr td:last-child').allTextContents()) expect(t.trim().length).toBeGreaterThan(2);
  // A row opens the entity.
  await page.locator('#row-nas-1 .cell-btn').click();
  await expect(dialog(page)).toContainText('nas-1');
  await closeDialog(page);
  await pick(page, 'Filter by state', 'Any state');

  // On a phone, rows render as cards.
  await page.setViewportSize(PHONE);
  await expect(page.locator('table')).toHaveCount(0);
  await expect(page.locator('ul.inv-cards li')).toHaveCount(ents.length);
  const card = page.locator('#row-nas-1');
  await expect(card).toContainText('nas-1');
  await expect(card).toContainText('192.0.2.20');
  await expect(card.locator('.tag')).toBeVisible();
  await search.fill('fw-1');
  await expect(page.locator('#row-fw-1')).toBeVisible();
  await expect(page.locator('#row-nas-1')).toHaveCount(0);
  await page.getByRole('tab', { name: /^Equipment/ }).click();
  await expect(page.locator('ul.inv-cards li')).toHaveCount(1);
  await page.locator('#row-fw-1').click();
  await expect(dialog(page)).toContainText('fw-1');
});

test('topology_page', async ({ page, boot }) => {
  const mock = await boot();
  const ents = await entitiesOf(page, mock);
  await open(page, mock, 'topology');
  const nodes = page.locator('.react-flow__node');
  await expect(nodes.first()).toBeVisible();
  await expect(nodes).toHaveCount(ents.length);
  const view = page.getByRole('radiogroup', { name: 'View' });
  await expect(view.getByRole('radio', { name: 'Map' })).toHaveAttribute('aria-checked', 'true');

  // Automatic layout: every node has a place, and no two nodes overlap.
  const boxes = await nodes.evaluateAll((els) => els.map((e) => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; }));
  for (let i = 0; i < boxes.length; i++) {
    for (let j = i + 1; j < boxes.length; j++) {
      const [a, b] = [boxes[i], boxes[j]];
      const overlap = a[0] < b[2] - 1 && b[0] < a[2] - 1 && a[1] < b[3] - 1 && b[1] < a[3] - 1;
      expect(overlap, `node ${i} and node ${j} overlap`).toBe(false);
    }
  }

  // Legend.
  const legend = page.getByLabel('Legend');
  for (const t of ['equipment', 'guest', 'service', 'network', 'unknown (opaque)', 'path through an opaque device', 'coverage degree', 'state']) await expect(legend).toContainText(t);

  // Zoom controls.
  const settled = async () => { let last = await scaleOf(page); await expect.poll(async () => { const s = await scaleOf(page); const ok = Math.abs(s - last) < 0.001; last = s; return ok; }).toBe(true); return scaleOf(page); };
  const base = await settled();
  await page.locator('.react-flow__controls-zoomin').click();
  const zin = await settled();
  expect(zin).toBeGreaterThan(base + 0.01);
  await page.locator('.react-flow__controls-zoomout').click();
  await page.locator('.react-flow__controls-zoomout').click();
  const zout = await settled();
  expect(zout).toBeLessThan(base - 0.01);

  // Show-services switch.
  const services = page.locator('.tn-service');
  const nServices = ents.filter((e) => e.type === 'service').length;
  await expect(services).toHaveCount(nServices);
  await page.getByRole('switch', { name: 'Show services' }).click({ force: true });
  await expect(services).toHaveCount(0);
  await expect(nodes).toHaveCount(ents.length - nServices);
  await page.getByRole('switch', { name: 'Show services' }).click({ force: true });
  await expect(services).toHaveCount(nServices);
  // Opaque devices are drawn, and named as unknown.
  await expect(page.locator('.tn-unknown')).toHaveCount(ents.filter((e) => e.opaque).length);

  // Map and List give the same entities.
  const mapNames = (await page.locator('.react-flow__node .tn-label').allTextContents()).sort();
  await view.getByRole('radio', { name: 'List' }).click();
  await expect(view.getByRole('radio', { name: 'List' })).toHaveAttribute('aria-checked', 'true');
  for (const h of ['Networks', 'Equipment', 'Guests', 'Services', 'Unknown']) await expect(page.locator('.topo-list h3', { hasText: h })).toBeVisible();
  const rows = page.locator('.topo-list .mini-row');
  await expect(rows).toHaveCount(ents.length);
  const listNames = (await page.locator('.topo-list .mini-row b').allTextContents()).sort();
  expect(listNames).toEqual(mapNames);
  expect(listNames).toEqual(ents.map((e) => e.name).sort());

  // In the list, Tab reaches each entity, and Enter opens its modal.
  await rows.first().focus();
  for (let i = 1; i < ents.length; i++) {
    await page.keyboard.press('Tab');
    await expect(rows.nth(i), `Tab reaches entity ${i + 1}`).toBeFocused();
  }
  for (const k of [3, 17]) {
    const name = (await rows.nth(k).locator('b').textContent())!;
    await rows.nth(k).focus();
    await page.keyboard.press('Enter');
    await expect(dialog(page).locator('.mtitle-main')).toContainText(name);
    await closeDialog(page);
  }

  // On a phone the list opens first, and the map is one tap away.
  await page.setViewportSize(PHONE);
  await page.reload();
  await expect(page.getByRole('radiogroup', { name: 'View' }).getByRole('radio', { name: 'List' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.locator('.topo-list')).toBeVisible();
  await expect(page.locator('.react-flow')).toHaveCount(0);
  await page.getByRole('radiogroup', { name: 'View' }).getByRole('radio', { name: 'Map' }).click();
  await expect(page.locator('.react-flow__node').first()).toBeVisible();
  await expect(page.locator('.topo-list')).toHaveCount(0);
});

interface Fresh {
  id: string; name: string; level: string; entity_id: string; channel: string; installed: string; installed_published: string | null;
  latest: string | null; latest_published: string | null; newer_series: string | null; status: string; state: string; lag_days: number | null;
}
const TAG: Record<string, string> = { alert: 'tag-alert', warning: 'tag-warn', information: 'tag-info', unknown: 'tag-unknown', fine: 'tag-ok' };
const LEVELS: [string, string][] = [['firmware_os', 'firmware/OS'], ['package', 'package'], ['application', 'application'], ['container_image', 'container image']];

test('freshness_rules', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  const fr = await listOf<Fresh>(page, mock, '/api/v1/freshness');
  const count = (s: string) => fr.filter((f) => f.status === s).length;
  for (const s of ['series_ended', 'update_available', 'lag_not_computed', 'newer_series']) expect(count(s), s).toBeGreaterThan(0);
  await open(page, mock, 'versions');
  const kpi = (label: string) => page.locator('.kpi', { hasText: label }).locator('b');
  await expect(kpi('Series ended')).toHaveText(String(count('series_ended')));
  await expect(kpi('To update')).toHaveText(String(count('update_available')));
  await expect(page.locator('table thead th')).toHaveText(['Software', 'Level · channel', 'Installed', 'Latest on this channel', 'Lag', 'Status']);
  await expect(page.locator('table tbody tr')).toHaveCount(fr.length);

  const rowOf = (f: Fresh) => page.locator('table tbody tr', { hasText: f.name }).first();
  for (const f of fr) {
    const cells = rowOf(f).locator('td');
    // Installed version and date, latest version and date; a missing date is "not provided".
    await expect(cells.nth(2)).toContainText(f.installed);
    await expect(cells.nth(2)).toContainText(f.installed_published ?? 'not provided');
    if (f.latest) {
      await expect(cells.nth(3)).toContainText(f.latest);
      await expect(cells.nth(3)).toContainText(f.latest_published ?? 'not provided');
    } else {
      await expect(cells.nth(3)).toContainText('not provided');
    }
    // Lag as a duration, or "lag not computed": never "current" for what cannot be computed.
    if (f.lag_days === null) {
      await expect(cells.nth(4)).toHaveText('lag not computed');
      await expect(rowOf(f)).not.toContainText('up to date');
    } else {
      await expect(cells.nth(4)).toHaveText(f.lag_days === 0 ? 'up to date' : `${humanDuration(f.lag_days)} behind`);
    }
    // The status carries its level.
    await expect(cells.nth(5).locator('.tag')).toHaveClass(new RegExp(TAG[f.state]));
  }
  // A lag that is a duration, as the criterion shows it.
  const withLag = fr.filter((f) => f.lag_days !== null && f.lag_days >= 60);
  expect(withLag.length).toBeGreaterThan(0);
  await expect(rowOf(withLag[0]).locator('td').nth(4)).toHaveText(/^\d+ (months|years?|yr \d+ mo) behind$/);
  // A date or the latest version missing: not provided, and the lag is not computed.
  const missing = fr.find((f) => f.latest === null || f.installed_published === null || f.latest_published === null)!;
  await expect(rowOf(missing)).toContainText('not provided');
  await expect(rowOf(missing)).toContainText('lag not computed');
  // A newer series of a maintained series is information, never an alert; an end-of-life series is an alert.
  const newer = fr.filter((f) => f.status === 'newer_series');
  for (const f of newer) {
    expect(f.state).toBe('information');
    await expect(rowOf(f).locator('td').nth(5).locator('.tag')).toHaveClass(/tag-info/);
    await expect(rowOf(f).locator('td').nth(5)).toContainText(`newer series exists · ${f.newer_series}`);
  }
  for (const f of fr.filter((x) => x.status === 'series_ended')) {
    expect(f.state).toBe('alert');
    await expect(rowOf(f).locator('td').nth(5).locator('.tag')).toHaveClass(/tag-alert/);
    await expect(rowOf(f).locator('td').nth(5)).toContainText('series ended');
  }

  // The table filters by each of the four levels.
  const group = page.getByRole('radiogroup', { name: 'Level' });
  await expect(group.getByRole('radio')).toHaveCount(5);
  for (const [i, [key, word]] of LEVELS.entries()) {
    const radio = group.getByRole('radio').nth(i + 1);
    await radio.click();
    await expect(radio).toHaveAttribute('aria-checked', 'true');
    const want = fr.filter((f) => f.level === key);
    expect(want.length, key).toBeGreaterThan(0);
    await expect(radio.locator('.seg-n')).toHaveText(String(want.length));
    await expect(page.locator('table tbody tr')).toHaveCount(want.length);
    for (const c of await page.locator('table tbody tr td:nth-child(2)').allTextContents()) expect(c.startsWith(word), `${key}: ${c}`).toBe(true);
  }
  await group.getByRole('radio').nth(0).click();
  await expect(page.locator('table tbody tr')).toHaveCount(fr.length);
  await page.locator('table tbody tr').first().click();
  await expect(dialog(page)).toContainText('Installed');
});

test('drift_tab', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  await open(page, mock, 'versions');
  await page.getByRole('tab', { name: /^Drift/ }).click();
  await expect(page).toHaveURL(/tab=drift/);
  await expect(page.locator('.drift-card').first()).toBeVisible();
  await expect(page.locator('.drift-card .dvo .lbl', { hasText: 'Declared' }).first()).toBeVisible();
  await expect(page.locator('.drift-card .dvo .lbl', { hasText: 'Observed' }).first()).toBeVisible();
  await expect(page.locator('.checks')).toContainText('Checks that always run');
  await expect(page.locator('.checks')).toContainText('found: ');
  await expect(page.locator('.checks')).toContainText('did not answer');
  await page.locator('.drift-hit').first().click();
  await expect(dialog(page)).toContainText('Declared');
  await expect(dialog(page)).toContainText('Observed');
  await dialog(page).getByRole('button', { name: 'Close details' }).click();
  // A direct link opens the tab.
  await page.goto(`${mock.url}/#/versions?tab=drift`);
  await expect(page.locator('.checks')).toBeVisible();
  // With nothing drifting, the page says so and still lists what was checked.
  const healthy = await boot({ scenario: 'healthy' });
  await page.goto(`${healthy.url}/#/versions?tab=drift`);
  await expect(page.getByText('No drift.')).toBeVisible();
  await expect(page.locator('.checks')).toContainText('checked, nothing found');
});

interface Src {
  id: string; module: string; target: string; state: string; last_contact: string; executor: string;
  access_kind: string; in_clear: boolean; internet: string[];
}

test('sources_page', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  const src = await listOf<Src>(page, mock, '/api/v1/sources');
  await open(page, mock, 'sources');
  // Grouped, with counts, in the order unreachable, stale, reporting, nothing to report.
  const order = ['unreachable', 'stale', 'reporting', 'nothing_to_report'];
  const titles: Record<string, string> = { unreachable: 'Unreachable', stale: 'Stale', reporting: 'Reporting', nothing_to_report: 'Nothing to report' };
  for (const s of order) {
    const n = src.filter((x) => x.state === s).length;
    expect(n, s).toBeGreaterThan(0);
    await expect(page.locator(`.kpi[data-source-state="${s}"] b`)).toHaveText(String(n));
    await expect(page.locator(`[data-source-group="${s}"] .src-row`)).toHaveCount(n);
    await expect(page.locator(`[data-source-group="${s}"] .card-title`)).toContainText(`${titles[s]} · ${n}`);
  }
  expect(await page.locator('[data-source-group]').evaluateAll((els) => els.map((e) => e.getAttribute('data-source-group')))).toEqual(order);

  // Each source: executor, access kind, internet access, exchange in clear.
  for (const s of src) {
    const li = page.locator(`[data-source-group="${s.state}"] li`).filter({ has: page.locator('.src-target', { hasText: new RegExp(`^${s.target}$`) }) }).filter({ hasText: s.module });
    await expect(li, `${s.module} ${s.target}`).toHaveCount(1);
    await expect(li.locator('[data-fact="executor"]')).toContainText(`Executor: ${s.executor}`);
    const access = li.locator('[data-fact="access"]');
    if (s.access_kind === 'api_credential') {
      await expect(access).toContainText('Access: API credential, weaker than an SSH key');
    } else if (s.access_kind === 'ssh_key') {
      await expect(access).toContainText('Access: SSH key');
      await expect(access).not.toContainText('weaker');
    } else {
      await expect(access).toContainText('Access: no credential');
    }
    if (s.internet.length) await expect(li.locator('[data-fact="internet"]')).toContainText(`Reaches the internet: ${s.internet.join(', ')}`);
    else await expect(li.locator('[data-fact="internet"]')).toHaveCount(0);
    if (s.in_clear) await expect(li.locator('[data-fact="clear"]')).toContainText('This exchange travels in clear on the network');
    else await expect(li.locator('[data-fact="clear"]')).toHaveCount(0);
  }
  expect(src.some((s) => s.access_kind === 'ssh_key')).toBe(true);
  expect(src.some((s) => s.access_kind === 'api_credential')).toBe(true);
  expect(src.some((s) => s.internet.length)).toBe(true);
  expect(src.some((s) => s.in_clear)).toBe(true);

  // Unreachable is not "nothing to report": another icon, another word, and the age of the last read.
  const down = page.locator('[data-source-group="unreachable"]');
  const quiet = page.locator('[data-source-group="nothing_to_report"]');
  await expect(down.locator('.src-row .tag').first()).toHaveText('unreachable');
  await expect(quiet.locator('.src-row .tag').first()).toHaveText('nothing to report');
  const icon = async (scope: ReturnType<Page['locator']>) => (await scope.locator('.src-row .tag svg').first().getAttribute('class')) ?? '';
  const [iconDown, iconQuiet] = [await icon(down), await icon(quiet)];
  expect(iconDown).toMatch(/tabler-icon-/);
  expect(iconQuiet).toMatch(/tabler-icon-/);
  expect(iconDown).not.toBe(iconQuiet);
  expect(await down.locator('.card-title svg').first().getAttribute('class')).not.toBe(await quiet.locator('.card-title svg').first().getAttribute('class'));
  await expect(down.locator('.src-row').first()).toContainText(/last read 1[45] min ago/);
  await expect(down).not.toContainText('Nothing to report');
  await expect(page.locator('[data-source-group="stale"]')).toContainText('Still counted as answering');
  await down.locator('.src-row').first().click();
  await expect(dialog(page)).toContainText('frozen');
});

test('settings_page', async ({ page, boot }) => {
  const mock = await boot();
  const ents = await entitiesOf(page, mock);
  const mods = await listOf<{ name: string }>(page, mock, '/api/v1/modules');
  await open(page, mock, 'settings');

  // Palette cards: each shows its light and its dark variant.
  const pal = page.getByRole('radiogroup', { name: 'Palette' }).getByRole('radio');
  await expect(pal).toHaveCount(6);
  const lum = (css: string) => { const [r, g, b] = css.match(/\d+/g)!.map(Number); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  for (let i = 0; i < 6; i++) {
    const card = pal.nth(i);
    await expect(card.locator('.pal-name')).not.toHaveText('');
    const halves = card.locator('.pal-half');
    await expect(halves).toHaveCount(2);
    const bg = await halves.evaluateAll((els) => els.map((e) => getComputedStyle(e).backgroundColor));
    expect(bg[0], `palette ${i}: light and dark differ`).not.toBe(bg[1]);
    expect(lum(bg[0]), `palette ${i}: the first half is the light one`).toBeGreaterThan(lum(bg[1]));
    for (const h of await halves.all()) expect((await h.boundingBox())!.width).toBeGreaterThan(10);
  }
  const names = await page.locator('.pal .pal-name').allTextContents();
  expect(new Set(names).size).toBe(6);
  const before = await page.evaluate(() => localStorage.getItem('portulan-palette'));
  await pal.nth(2).click();
  await expect(pal.nth(2)).toHaveAttribute('aria-checked', 'true');
  expect(await page.evaluate(() => localStorage.getItem('portulan-palette'))).not.toBe(before);
  await expect(page.locator('html')).toHaveAttribute('data-palette', /.+/);

  // Colour scheme.
  const scheme = page.locator('main').getByRole('radiogroup', { name: 'Colour scheme' });
  await scheme.getByRole('radio', { name: 'Dark' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-mantine-color-scheme', 'dark');
  await scheme.getByRole('radio', { name: 'Light' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-mantine-color-scheme', 'light');
  await scheme.getByRole('radio', { name: 'Follow the system' }).click();
  await expect(page.locator('main')).toContainText('Now: following the system');

  // The "must run" list: every service has its switch.
  const services = ents.filter((e) => e.service);
  await expect(page.locator('tr[data-service]')).toHaveCount(services.length);
  await expect(page.locator('.mr-table thead th')).toHaveText(['Must run', 'Service', 'Runs on', 'State']);
  for (const s of services.slice(0, 5)) await expect(page.getByRole('switch', { name: `${s.name} must run` })).toHaveCount(1);

  // Reset the Home layout, after a confirmation: cancelling sends nothing.
  await page.getByRole('button', { name: 'Reset the Home layout' }).click();
  await expect(page.getByText('Your tiles, sizes and sections on Home will be replaced by the defaults.')).toBeVisible();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByText('Your tiles, sizes and sections on Home will be replaced by the defaults.')).toHaveCount(0);
  expect(lastApi(mock, 'PUT', /preferences\/home$/).length).toBe(0);
  await page.getByRole('button', { name: 'Reset the Home layout' }).click();
  expect(lastApi(mock, 'PUT', /preferences\/home$/).length).toBe(0);
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  await expect(page.getByText('layout reset')).toBeVisible();
  await expect.poll(() => lastApi(mock, 'PUT', /preferences\/home$/).length).toBe(1);
  expect(lastApi(mock, 'PUT', /preferences\/home$/)[0].body).toHaveProperty('layout');

  // The Modules section lists the modules the core reports.
  await expect(page.locator('.card-title', { hasText: /^Modules$/ })).toBeVisible();
  await expect(page.locator('[data-module]')).toHaveCount(mods.length);

  // The product has no scenario switch.
  await expect(page.getByText(/scenario/i)).toHaveCount(0);
  await expect(page.locator('[name*="scenario" i], [id*="scenario" i], [aria-label*="scenario" i]')).toHaveCount(0);
});

test('method_opt_in', async ({ page, boot }) => {
  const mock = await boot();
  await open(page, mock, 'settings');
  const mod = page.locator('[data-module="hypervisor_api"]');
  await expect(mod).toBeVisible();
  const get = mod.getByRole('switch', { name: 'hypervisor_api: GET, always accepted' });
  await expect(get).toBeDisabled();
  await expect(get).toBeChecked();
  const post = mod.getByRole('switch', { name: 'hypervisor_api: accept POST' });
  await expect(post).not.toBeChecked();
  await expect(mod.getByRole('switch', { name: 'hypervisor_api: accept HEAD' })).not.toBeChecked();
  // The first step asks; cancelling changes nothing.
  await post.click({ force: true });
  await expect(dialog(page)).toContainText('Accept a request method?');
  await dialog(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(post).not.toBeChecked();
  expect(lastApi(mock, 'PUT', /modules\/.*\/methods$/).length).toBe(0);
  // Accepting writes it.
  await post.click({ force: true });
  await dialog(page).getByRole('button', { name: 'Accept POST for hypervisor_api' }).click();
  await expect(post).toBeChecked();
  const puts = lastApi(mock, 'PUT', /modules\/hypervisor_api\/methods$/);
  expect(puts.length).toBe(1);
  expect(puts[0].body).toEqual(['POST']);
  // Turning it off needs no confirmation.
  await expect(dialog(page)).toHaveCount(0);
  await expect(post).toBeEnabled();
  await post.click({ force: true });
  await expect(post).not.toBeChecked();
  expect(lastApi(mock, 'PUT', /modules\/hypervisor_api\/methods$/).length).toBe(2);
  // A module with no method beyond GET offers none; a refused module is said to be refused.
  await expect(page.locator('[data-module="firewall_api"]')).toContainText('This module uses GET only.');
  await expect(page.locator('[data-module="legacy_probe"]')).toContainText('refused');
});

test('no_iframe_anywhere', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  const none = () => expect(page.locator('iframe, frame, object, embed')).toHaveCount(0);
  for (const id of ['home', 'inventory', 'topology', 'versions', 'sources', 'settings']) {
    await open(page, mock, id);
    await page.waitForTimeout(200);
    await none();
  }
  await open(page, mock, 'versions?tab=drift');
  await expect(page.locator('.checks')).toBeVisible();
  await none();
  // Every kind of modal: an entity, a service (with its admin page), a version, a drift finding and a source.
  await openHome(page, mock);
  await tile(page, 'Services').scrollIntoViewIfNeeded();
  await tile(page, 'Services').getByRole('button', { name: /^Media server, service/ }).click();
  await expect(dialog(page)).toContainText('Open admin page');
  await none();
  await closeDialog(page);
  await open(page, mock, 'inventory');
  await page.locator('#row-hv-1 .cell-btn').click();
  await expect(dialog(page)).toBeVisible();
  await none();
  await closeDialog(page);
  await open(page, mock, 'versions');
  await page.locator('table tbody tr').first().click();
  await expect(dialog(page)).toBeVisible();
  await none();
  await closeDialog(page);
  await open(page, mock, 'versions?tab=drift');
  await page.locator('.drift-hit').first().click();
  await expect(dialog(page)).toBeVisible();
  await none();
  await closeDialog(page);
  await open(page, mock, 'sources');
  await page.locator('.src-row').first().click();
  await expect(dialog(page)).toBeVisible();
  await none();
});
