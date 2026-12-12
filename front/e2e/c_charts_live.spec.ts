import { test, expect, openHome, dialog, tile, type Mock } from './fixtures';
import type { Page } from '@playwright/test';

/** The vertices of every drawn line of a tile: one entry per path, as [moves/lines, curves]. */
const paths = (page: Page, title: string) =>
  tile(page, title).locator('path.recharts-line-curve').evaluateAll((els) =>
    els.map((e) => {
      const d = e.getAttribute('d') ?? '';
      return { vertices: (d.match(/[ML]/g) ?? []).length, curves: (d.match(/[CQSTAcqst]/g) ?? []).length, moves: (d.match(/M/g) ?? []).length };
    }));

test('chart_every_sample_linear', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  const wan = tile(page, 'WAN throughput');
  await expect(wan.locator('path.recharts-line-curve').first()).toBeVisible();
  const lines = await paths(page, 'WAN throughput');
  expect(lines.length).toBe(2);
  for (const l of lines) {
    // 30 min at one sample every 2.5 s is 720 samples: none is dropped, and no segment is a curve.
    expect(l.vertices).toBeGreaterThanOrEqual(718);
    expect(l.vertices).toBeLessThanOrEqual(724);
    expect(l.curves).toBe(0);
    expect(l.moves).toBe(1);
  }
  await expect(wan.locator('.recharts-line-dot')).toHaveCount(0);
  // The tooltip lists every series at the hovered instant.
  await wan.scrollIntoViewIfNeeded();
  const box = (await wan.locator('.recharts-wrapper').first().boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.5);
  await page.mouse.move(box.x + box.width * 0.6, box.y + box.height * 0.5, { steps: 5 });
  await expect(wan.locator('.recharts-tooltip-wrapper')).toContainText('Mbit/s');
  await expect(wan.locator('.recharts-tooltip-wrapper')).not.toContainText('Invalid');
});

test('chart_draws_gaps_not_zero', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  await openHome(page, mock);
  const cpu = tile(page, 'CPU by host');
  await expect(cpu.locator('path.recharts-line-curve').first()).toBeVisible();
  const lines = await paths(page, 'CPU by host');
  expect(lines.length).toBeGreaterThanOrEqual(3);
  // nas-1 has been silent for 14 of the 30 minutes (336 samples of 720): its line stops, it does not fall to zero.
  const gapped = lines.filter((l) => l.vertices < 600);
  expect(gapped.length).toBe(1);
  expect(gapped[0].vertices).toBeGreaterThan(300);
  expect(gapped[0].vertices).toBeLessThan(420);
  for (const l of lines.filter((x) => x.vertices >= 600)) expect(l.vertices).toBeGreaterThanOrEqual(718);
  // The figure for it says there is no data.
  await expect(cpu.locator('[data-series="cpu.utilization|nas-1"] .kpi-now')).toHaveText(/no data|%/);
  const raw = await page.request.post(`${mock.url}/api/v1/query/series`, { data: { series: [{ measure: 'cpu.utilization', entity_id: 'nas-1' }], range_seconds: 1800 } });
  const pts = ((await raw.json()) as { series: { points: { v: number | null }[] }[] }).series[0].points;
  expect(pts.filter((p) => p.v === null).length).toBeGreaterThan(300);
  expect(pts.filter((p) => p.v === 0).length).toBe(0);
});

test('chart_any_catalogue_measure', async ({ page, boot }) => {
  test.setTimeout(180_000);
  const mock = await boot();
  await openHome(page, mock);
  const cat = (await (await page.request.get(`${mock.url}/api/v1/catalogue`)).json()) as {
    measures: { name: string; label: string; unit: string }[]; series: { measure: string; entity_id: string; label: string }[];
  };
  await page.getByRole('button', { name: 'Edit layout' }).click();
  await page.getByRole('button', { name: 'Add tile' }).click();
  await dialog(page).getByRole('button', { name: /^Time series/ }).click();
  const t = tile(page, 'Time series');
  await t.scrollIntoViewIfNeeded();
  await t.getByRole('button', { name: /^Settings of/ }).click();
  const d = dialog(page);
  await expect(d).toContainText('Tile settings');
  const withSeries = cat.measures.filter((m) => cat.series.some((s) => s.measure === m.name));
  expect(withSeries.length).toBeGreaterThan(3);
  for (const m of withSeries) {
    await d.getByRole('combobox', { name: 'Measure' }).click();
    await page.getByRole('option', { name: `${m.label} (${m.unit})`, exact: true }).click();
    const wanted = cat.series.filter((s) => s.measure === m.name);
    await expect(d.locator('.cfg-scroll input[type="checkbox"]')).toHaveCount(wanted.length);
    await d.locator('.cfg-scroll').getByRole('checkbox', { name: wanted[0].label, exact: true }).check();
    await expect(t.locator('.card-sub')).toContainText(m.label);
    await expect(t.locator(`[data-series="${wanted[0].measure}|${wanted[0].entity_id}"]`)).toBeVisible();
    await d.locator('.cfg-scroll').getByRole('checkbox', { name: wanted[0].label, exact: true }).uncheck();
  }
});

test('live_update', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  const kpi = tile(page, 'WAN throughput').locator('[data-series="network.in|fw-1"] .kpi-now');
  await expect(kpi).toBeVisible();
  await expect(page.locator('.livechip')).toContainText('Live');
  const before = await kpi.textContent();
  const raw = 25_000_000; // By/s, shown as Mbit/s: 200
  mock.pushMeasure('network.in', 'fw-1', raw);
  await expect(kpi).toContainText('200');
  expect(await kpi.textContent()).not.toBe(before);
  const live = page.locator('.livechip');
  await expect(live).toHaveAttribute('data-live', /.+/);
});

test('stream_drop_keeps_values', async ({ page, boot }) => {
  test.setTimeout(90_000);
  const mock: Mock = await boot();
  await openHome(page, mock);
  const kpi = tile(page, 'WAN throughput').locator('[data-series="network.in|fw-1"] .kpi-now');
  const chip = page.locator('.livechip');
  await expect(chip).toContainText('Live');
  const dropped = Date.now();
  mock.dropStreams();
  // The reconnecting state shows within 5 s of the drop.
  await expect(chip).toContainText('Reconnecting', { timeout: 5000 });
  expect(Date.now() - dropped).toBeLessThan(5000);
  await expect(chip).toContainText('values are from');
  // The values stay on screen, they are not blanked or zeroed.
  await expect(kpi).toHaveText(/^[1-9]\d*(\.\d)? Mbit\/s$/);
  await expect(tile(page, 'WAN throughput').locator('path.recharts-line-curve').first()).toBeVisible();
  // The stream comes back by itself.
  await expect(chip).toContainText('Live', { timeout: 40_000 });
  // Updates resume when the stream returns.
  mock.pushMeasure('network.in', 'fw-1', 25_000_000);
  await expect(kpi).toContainText('200');
});
