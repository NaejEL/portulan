import type { Page } from '@playwright/test';
import { test, expect, open, openHome, dialog, tile, lastApi, type Mock } from './fixtures';

const COUNTED = ['unreachable', 'alert', 'warning', 'stale'];
const ariaLabels = (page: Page, section: string) =>
  page.locator(`section[aria-labelledby="sec-${section}"] section.tile`).evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')));
const attentionOf = async (page: Page, mock: Mock) =>
  (await (await page.request.get(`${mock.url}/api/v1/attention`)).json()) as { items: { state: string }[]; facts: Record<string, number> };

test('default_home', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  // The "needs attention" block comes first, then "Observe", then "Know".
  const att = await page.locator('[data-attention]').boundingBox();
  const observe = await page.locator('#sec-observe').boundingBox();
  const know = await page.locator('#sec-know').boundingBox();
  expect(att!.y).toBeLessThan(observe!.y);
  expect(observe!.y).toBeLessThan(know!.y);
  await expect(page.locator('.gsec-toggle h2')).toHaveText(['Observe', 'Know']);
  expect(await ariaLabels(page, 'observe')).toEqual(['WAN throughput', 'Software versions', 'fw-1', 'hv-1', 'hv-2', 'nas-1', 'CPU by host']);
  expect(await ariaLabels(page, 'know')).toEqual(['Topology', 'Sources', 'Services', 'Drift', 'Inventory']);
});

test('attention_fixed', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  await page.getByRole('button', { name: 'Edit layout' }).click();
  await expect(page.getByRole('button', { name: 'Done' })).toBeVisible();
  const block = page.locator('[data-attention]');
  await expect(block).toBeVisible();
  await expect(block.locator('.tile-handle, .grip')).toHaveCount(0);
  await expect(block.getByRole('button', { name: /remove/i })).toHaveCount(0);
  await expect(block.getByRole('button', { name: /settings/i })).toHaveCount(0);
  await expect(block.getByRole('button', { name: /^Move/ })).toHaveCount(0);
  // The tiles do have them.
  await expect(tile(page, 'Sources').getByRole('button', { name: /^Remove/ })).toBeVisible();
});

test('attention_count', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  await openHome(page, mock);
  const { items } = await attentionOf(page, mock);
  const counted = items.filter((i) => COUNTED.includes(i.state)).length;
  const info = items.filter((i) => !COUNTED.includes(i.state)).length;
  expect(counted).toBeGreaterThan(3);
  expect(info).toBeGreaterThan(0);
  await expect(page.getByTestId('attention-count')).toHaveText(String(counted));
  await expect(page.locator('#att-title')).toContainText('need attention');
  await expect(page.locator('.att-info-toggle')).toContainText(`For information, not counted (${info})`);
  // Information items are listed apart, once the heading is opened.
  await page.locator('.att-info-toggle').click();
  await expect(page.locator('.att-info .att-row')).toHaveCount(info);
  await expect(page.locator('.att-body > .att-list > li')).toHaveCount(counted);
});

test('never_empty', async ({ page, boot }) => {
  const healthy = await boot({ scenario: 'healthy' });
  await openHome(page, healthy);
  const { facts } = await attentionOf(page, healthy);
  await expect(page.locator('#att-title')).toHaveText('Nothing needs attention');
  const dl = page.locator('.att-facts');
  await expect(dl).toContainText('Sources answering');
  await expect(dl).toContainText(`${facts.sources_answering} of ${facts.sources_total}`);
  await expect(dl).toContainText('Entities watched');
  await expect(dl).toContainText(String(facts.entities_watched));
  await expect(dl).toContainText('Versions tracked');
  await expect(dl).toContainText(String(facts.versions_tracked));
  await expect(dl).toContainText('Drift checks');

  const empty = await boot({ scenario: 'empty' });
  await openHome(page, empty);
  await expect(page.locator('#att-title')).toHaveText('Nothing is watched yet');
  await expect(page.locator('main')).not.toBeEmpty();
  await page.getByRole('button', { name: /Go to Sources/ }).click();
  await expect(page).toHaveURL(/#\/sources/);
});

test('edit_layout', async ({ page, boot, browser }) => {
  test.setTimeout(180_000);
  const mock = await boot();
  await openHome(page, mock);
  await page.getByRole('button', { name: 'Edit layout' }).click();

  // Add a tile from the catalogue, into a chosen section.
  await page.getByRole('button', { name: 'Add tile' }).click();
  await expect(dialog(page)).toContainText('Add a tile');
  await dialog(page).getByRole('combobox', { name: 'Into section' }).click();
  await page.getByRole('option', { name: 'Know' }).click();
  await dialog(page).getByRole('button', { name: /^Time series/ }).click();
  await expect(dialog(page)).toHaveCount(0);
  expect(await ariaLabels(page, 'know')).toEqual(['Topology', 'Sources', 'Services', 'Drift', 'Inventory', 'Time series']);

  // Remove a tile.
  await tile(page, 'Time series').getByRole('button', { name: 'Remove Time series' }).click();
  expect(await ariaLabels(page, 'know')).toEqual(['Topology', 'Sources', 'Services', 'Drift', 'Inventory']);

  // Move a tile by dragging its grip.
  const services = tile(page, 'Services');
  await services.scrollIntoViewIfNeeded();
  // Wait until the grid has finished re-packing after the removal: same box on consecutive reads.
  let before = (await services.boundingBox())!;
  await expect.poll(async () => {
    const b = (await services.boundingBox())!;
    const same = b.x === before.x && b.y === before.y && b.width === before.width && b.height === before.height;
    before = b;
    return same;
  }, { intervals: [100, 100, 150, 200, 300] }).toBe(true);
  const grip = services.getByRole('button', { name: /^Move Services/ });
  const g = (await grip.boundingBox())!;
  await page.mouse.move(g.x + g.width / 2, g.y + g.height / 2);
  await page.mouse.down();
  await page.mouse.move(g.x + g.width / 2 + 120, g.y + g.height / 2 + 30, { steps: 6 });
  await page.mouse.move(g.x + g.width / 2 + 420, g.y + g.height / 2 + 30, { steps: 12 });
  await page.mouse.up();
  await expect.poll(async () => Math.abs((await services.boundingBox())!.x - before.x)).toBeGreaterThan(40);

  // Resize a tile from its corner.
  const drift = tile(page, 'Drift');
  await drift.scrollIntoViewIfNeeded();
  const dBefore = (await drift.boundingBox())!;
  const handle = drift.locator('xpath=..').locator('.react-resizable-handle-se');
  const h = (await handle.boundingBox())!;
  await page.mouse.move(h.x + h.width / 2, h.y + h.height / 2);
  await page.mouse.down();
  await page.mouse.move(h.x + h.width / 2 + 60, h.y + h.height / 2 + 20, { steps: 6 });
  await page.mouse.move(h.x + h.width / 2 + 160, h.y + h.height / 2 + 40, { steps: 8 });
  await page.mouse.up();
  await expect.poll(async () => { const b = (await drift.boundingBox())!; return Math.abs(b.width - dBefore.width) + Math.abs(b.height - dBefore.height); }).toBeGreaterThan(30);

  // Keyboard: arrows move, Shift and arrows resize, on the grip.
  const sBefore = (await tile(page, 'Sources').boundingBox())!;
  await tile(page, 'Sources').getByRole('button', { name: /^Move Sources/ }).focus();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(async () => Math.abs((await tile(page, 'Sources').boundingBox())!.x - sBefore.x)).toBeGreaterThan(20);
  const tBefore = (await tile(page, 'Topology').boundingBox())!;
  const tGrip = tile(page, 'Topology').getByRole('button', { name: /^Move Topology/ });
  await tGrip.focus();
  await page.keyboard.press('Shift+ArrowLeft');
  await expect.poll(async () => (await tile(page, 'Topology').boundingBox())!.width).toBeLessThan(tBefore.width - 20);

  // Add and remove a section.
  await page.getByRole('textbox', { name: 'New section name' }).fill('Extras');
  await page.getByRole('button', { name: 'Add section' }).click();
  await expect(page.locator('.gsec-toggle h2', { hasText: 'Extras' })).toBeVisible();
  await page.getByRole('button', { name: /^Remove section Extras/ }).click();
  await expect(page.locator('.gsec-toggle h2', { hasText: 'Extras' })).toHaveCount(0);

  // Reset puts the defaults back, after a confirmation.
  await page.getByRole('button', { name: 'Remove Drift' }).click();
  expect(await ariaLabels(page, 'know')).not.toContain('Drift');
  await page.getByRole('button', { name: 'Reset', exact: true }).click();
  await expect(page.getByText('Put back the default tiles and sections?')).toBeVisible();
  expect(await ariaLabels(page, 'know')).not.toContain('Drift'); // nothing changed before the confirmation
  await page.getByRole('button', { name: 'Reset layout' }).click();
  expect(await ariaLabels(page, 'know')).toEqual(['Topology', 'Sources', 'Services', 'Drift', 'Inventory']);

  // The layout is kept: after a reload, and in a second browser context of the same user.
  await page.getByRole('button', { name: 'Remove Inventory' }).click();
  await page.getByRole('textbox', { name: 'New section name' }).fill('Extras');
  await page.getByRole('button', { name: 'Add section' }).click();
  await expect.poll(() => lastApi(mock, 'PUT', /preferences\/home$/).some((r) => JSON.stringify(r.body).includes('Extras'))).toBe(true);
  await page.reload();
  await expect(page.locator('.gsec-toggle h2', { hasText: 'Extras' })).toBeVisible();
  expect(await ariaLabels(page, 'know')).toEqual(['Topology', 'Sources', 'Services', 'Drift']);
  const other = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page2 = await other.newPage();
  await page2.goto(`${mock.url}/#/home`);
  await expect(page2.locator('.gsec-toggle h2', { hasText: 'Extras' })).toBeVisible();
  expect(await ariaLabels(page2, 'know')).toEqual(['Topology', 'Sources', 'Services', 'Drift']);
  await other.close();
});

interface Case { title: string; act: (d: ReturnType<typeof dialog>) => Promise<void>; changed: RegExp }
const CASES: Case[] = [
  { title: 'hv-1', changed: /^6 of 8 measures\.$/, act: async (d) => { await d.getByRole('checkbox', { name: 'Memory', exact: true }).uncheck(); } },
  { title: 'WAN throughput', changed: /last 5 min/, act: async (d) => { await d.getByRole('radio', { name: '5 min', exact: true }).click(); } },
  { title: 'Software versions', changed: /^package, application, container image\.$/, act: async (d) => { await d.getByRole('checkbox', { name: 'firmware/OS' }).uncheck(); } },
  { title: 'Drift', changed: /^alerts, warnings\.$/, act: async (d) => { await d.getByRole('checkbox', { name: 'Information' }).uncheck(); } },
  { title: 'Sources', changed: /^unreachable, stale, nothing to report\.$/, act: async (d) => { await d.getByRole('checkbox', { name: 'Reporting' }).uncheck(); } },
  { title: 'Inventory', changed: /^Counts by type\.$/, act: async (d) => { await d.getByRole('switch', { name: 'Coverage degrees' }).uncheck(); } },
  { title: 'Topology', changed: /^Equipment, networks, unknown devices\./, act: async (d) => { await d.getByRole('checkbox', { name: 'Guests' }).uncheck(); } },
  { title: 'Services', changed: /only those not running/, act: async (d) => { await d.getByRole('switch', { name: 'Only services that are not running' }).check(); } },
];

test('every_tile_type_has_settings', async ({ page, boot }) => {
  test.setTimeout(180_000);
  const mock = await boot();
  await openHome(page, mock);
  await page.getByRole('button', { name: 'Edit layout' }).click();
  const gear = (title: string) => tile(page, title).getByRole('button', { name: /^Settings of/ });
  const sub = (title: string) => tile(page, title).locator('.card-sub');
  const original: Record<string, string> = {};
  for (const c of CASES) {
    await tile(page, c.title).scrollIntoViewIfNeeded();
    original[c.title] = (await sub(c.title).textContent()) ?? '';
    await gear(c.title).click();
    const d = dialog(page);
    await expect(d).toContainText('Tile settings');
    // Checkboxes, switches and selects only: no free text and no JSON field.
    await expect(d.locator('textarea')).toHaveCount(0);
    await expect(d.locator('input[type="text"]:not([role="combobox"]), input:not([type]):not([role="combobox"])')).toHaveCount(0);
    expect(await d.locator('input[type="checkbox"], [role="switch"], [role="combobox"], [role="radio"]').count()).toBeGreaterThan(0);
    await c.act(d);
    await expect(sub(c.title)).toHaveText(c.changed); // a change applies at once
    await d.getByRole('button', { name: 'Done' }).click();
    await expect(dialog(page)).toHaveCount(0);
  }
  await expect.poll(() => lastApi(mock, 'PUT', /preferences\/home$/).length).toBeGreaterThan(0);
  // The changes survive a reload.
  await page.reload();
  await page.getByRole('button', { name: 'Edit layout' }).click();
  for (const c of CASES) await expect(sub(c.title)).toHaveText(c.changed);
  // "Back to defaults" restores each tile.
  for (const c of CASES) {
    await tile(page, c.title).scrollIntoViewIfNeeded();
    await gear(c.title).click();
    await dialog(page).getByRole('button', { name: 'Back to defaults' }).click();
    await expect(sub(c.title)).toHaveText(original[c.title]);
    await dialog(page).getByRole('button', { name: 'Done' }).click();
  }
});

test('loading_skeletons', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'loading' });
  // The data requests are held: every page shows its skeleton, then the same app moves to the next page.
  for (const id of ['home', 'inventory', 'topology', 'versions', 'sources', 'settings']) {
    await page.goto(`${mock.url}/#/${id}`);
    await expect(page.locator('main h1')).toBeVisible();
    // Skeleton placeholders are on screen, with a size, on every page.
    await expect(page.locator('main [aria-busy="true"]:visible').first(), id).toBeVisible();
    const skeleton = page.locator('main .mantine-Skeleton-root:visible').first();
    await expect(skeleton, id).toBeVisible();
    expect((await skeleton.boundingBox())!.height, id).toBeGreaterThan(4);
    // No area is blank: every card, tile and section of the page has a skeleton or a text.
    const blank = () => page.locator('main section').evaluateAll((els) => els
      .filter((e) => !(e.textContent ?? '').trim() && !e.querySelector('[aria-busy="true"]'))
      .map((e) => `${e.className} ${e.getAttribute('aria-label') ?? ''}`));
    await expect.poll(blank, { message: `blank areas on ${id}` }).toEqual([]);
    // Nothing shows a value that has not arrived: no table row, no count, no chart yet.
    await expect(page.locator('main table tbody tr')).toHaveCount(0);
    await expect(page.locator('main path.recharts-line-curve')).toHaveCount(0);
  }
});

test('tile_failure_contained', async ({ page, boot }) => {
  const mock: Mock = await boot({ fault: 'malformed-series' });
  await openHome(page, mock);
  const cpu = tile(page, 'CPU by host');
  await expect(cpu.getByRole('alert')).toContainText('this tile could not be drawn');
  await expect(cpu.getByRole('button', { name: 'Retry' })).toBeVisible();
  // Every other tile renders.
  await expect(tile(page, 'WAN throughput').locator('path.recharts-line-curve').first()).toBeVisible();
  await expect(tile(page, 'Sources').locator('.mini-row').first()).toBeVisible();
  await expect(tile(page, 'Drift').locator('.mini-row').first()).toBeVisible();
  await expect(tile(page, 'Software versions').locator('.fr-counts')).toBeVisible();
  await expect(page.locator('[data-attention]')).toBeVisible();
  // Retry draws it once the payload is right again.
  mock.setFault(null);
  await cpu.getByRole('button', { name: 'Retry' }).click();
  await expect(cpu.locator('path.recharts-line-curve').first()).toBeVisible();
  await expect(cpu.getByRole('alert')).toHaveCount(0);
  await open(page, mock, 'home');
});
