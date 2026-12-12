import { test, expect, open, openHome, PHONE, dialog, tile } from './fixtures';

const PAGES: [string, string][] = [
  ['home', 'Home'], ['inventory', 'Inventory'], ['topology', 'Topology'], ['versions', 'Versions & drift'], ['sources', 'Sources'], ['settings', 'Settings'],
];
const COUNTED = ['unreachable', 'alert', 'warning', 'stale'];

test('nav_order_desktop', async ({ page, boot }) => {
  const mock = await boot({ scenario: 'problems' });
  await openHome(page, mock);
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  await expect(nav.locator('.nav-label')).toHaveText(['Home', 'Inventory', 'Topology', 'Versions & drift', 'Sources', 'Settings']);
  const versions = await nav.getByRole('link', { name: /Versions & drift/ }).boundingBox();
  const sources = await nav.getByRole('link', { name: /Sources/ }).boundingBox();
  const settings = await nav.getByRole('link', { name: /Settings/ }).boundingBox();
  expect(sources!.y).toBeGreaterThanOrEqual(versions!.y + versions!.height);
  expect(settings!.y).toBeGreaterThan(sources!.y);
  // The two groups are apart: the bottom group sits below the end of the first group, with the free space between.
  const bottomGroup = await nav.locator('[data-nav-group="bottom"]').boundingBox();
  const topGroup = await nav.locator('[data-nav-group="main"]').boundingBox();
  expect(bottomGroup!.y).toBeGreaterThanOrEqual(topGroup!.y + topGroup!.height - 1);

  // Badges show the counts of this scenario, computed here from the answers of the API.
  const attention = (await (await page.request.get(`${mock.url}/api/v1/attention`)).json()) as { items: { state: string; kind: string }[] };
  const sources_ = (await (await page.request.get(`${mock.url}/api/v1/sources`)).json()) as { sources: { state: string }[] };
  const homeN = attention.items.filter((i) => COUNTED.includes(i.state)).length;
  const versionsN = attention.items.filter((i) => COUNTED.includes(i.state) && (i.kind === 'freshness' || i.kind === 'drift')).length;
  const sourcesN = sources_.sources.filter((s) => s.state === 'unreachable' || s.state === 'stale').length;
  expect(homeN).toBeGreaterThan(0);
  await expect(page.locator('[data-badge="home"]')).toHaveText(String(homeN));
  await expect(page.locator('[data-badge="versions"]')).toHaveText(String(versionsN));
  await expect(page.locator('[data-badge="sources"]')).toHaveText(String(sourcesN));
});

test('nav_rail_collapsed', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  await page.getByRole('button', { name: 'Collapse the sidebar' }).click();
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  await expect.poll(async () => (await nav.boundingBox())!.width).toBeLessThanOrEqual(72);
  for (const [, label] of PAGES) await expect(nav.getByRole('link', { name: label })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Expand the sidebar' })).toBeVisible();
  await expect.poll(async () => (await nav.boundingBox())!.width).toBeLessThanOrEqual(72);
  await nav.getByRole('link', { name: 'Inventory' }).click();
  await expect(page).toHaveURL(/#\/inventory/);
});

test('nav_drawer_phone', async ({ page, boot }) => {
  await page.setViewportSize(PHONE);
  const mock = await boot();
  await open(page, mock, 'home');
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  const hidden = async () => { const b = await nav.boundingBox(); return !b || b.x + b.width <= 1; };
  await expect.poll(hidden).toBe(true);
  await page.getByRole('button', { name: 'Open navigation' }).click();
  await expect.poll(async () => !(await hidden())).toBe(true);
  await expect(nav.getByRole('link')).toHaveCount(6);
  await nav.getByRole('link', { name: 'Topology' }).click();
  await expect(page).toHaveURL(/#\/topology/);
  await expect.poll(hidden).toBe(true);
});

test('deep_links', async ({ page, boot }) => {
  const mock = await boot();
  for (const [id, title] of PAGES) {
    await page.goto(`${mock.url}/#/${id}`);
    await page.reload();
    await expect(page.locator('main h1')).toHaveText(title);
    // Every page starts with a title and one explanatory line.
    await expect(page.locator('.page-head .page-sub')).not.toBeEmpty();
  }
  await page.goto(`${mock.url}/#/inventory?host=hv-1`);
  await page.reload();
  await expect(page.getByRole('combobox', { name: 'Filter by host' })).toHaveValue('Runs on hv-1');
  await expect(page.locator('#row-hv-1')).toBeVisible();
  await expect(page.locator('#row-media-01')).toBeVisible();
  await expect(page.locator('#row-s-wiki')).toBeVisible();
  await expect(page.locator('#row-fw-1')).toHaveCount(0);
  await expect(page.locator('#row-hv-2')).toHaveCount(0);
});

test('first_launch_nord_follows_system', async ({ page, boot }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  const mock = await boot();
  await openHome(page, mock);
  await expect(page.getByRole('button', { name: /^Palette: Nord/ })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-palette', 'nord');
  const scheme = () => page.evaluate(() => getComputedStyle(document.documentElement).colorScheme);
  await expect.poll(scheme).toBe('dark');
  await page.emulateMedia({ colorScheme: 'light' });
  await expect.poll(scheme).toBe('light');
});

test('scheme_choice_persists', async ({ page, boot }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  const mock = await boot();
  await openHome(page, mock);
  const scheme = () => page.evaluate(() => getComputedStyle(document.documentElement).colorScheme);
  await expect.poll(scheme).toBe('dark');
  await page.getByRole('radio', { name: 'Light' }).click();
  await expect.poll(scheme).toBe('light');
  await page.reload();
  await expect(page.getByRole('radio', { name: 'Light' })).toHaveAttribute('aria-checked', 'true');
  await expect.poll(scheme).toBe('light');
});

test('six_palettes', async ({ page, boot }) => {
  const mock = await boot();
  await openHome(page, mock);
  const names = ['Industrial', 'Tokyo Night', 'Dracula', 'Nord', 'Rosé Pine', 'Catppuccin'];
  const ids = ['industrial', 'tokyo-night', 'dracula', 'nord', 'rose-pine', 'catppuccin'];
  await page.getByRole('button', { name: /^Palette:/ }).click();
  await expect(page.getByRole('menuitem')).toHaveText(names.map((n) => new RegExp(`^${n}`)));
  await page.keyboard.press('Escape');
  for (let i = 0; i < names.length; i++) {
    await page.getByRole('button', { name: /^Palette:/ }).click();
    await page.getByRole('menuitem', { name: new RegExp(`^${names[i]}`) }).click();
    await expect(page.locator('html')).toHaveAttribute('data-palette', ids[i]);
    await expect(page.getByRole('button', { name: new RegExp(`^Palette: ${names[i]}`) })).toBeVisible();
  }
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-palette', 'catppuccin');
  // Settings shows the same six, each with a light and a dark variant.
  await open(page, mock, 'settings');
  await expect(page.getByRole('radio', { name: /Rosé Pine/ })).toBeVisible();
  await expect(page.locator('.pal')).toHaveCount(6);
});

test('radius_at_most_4px', async ({ page, boot }) => {
  const mock = await boot();
  const check = async (label: string) => {
    const bad = await page.evaluate(() => {
      const sel = '[role="button"], button, a[role="button"], [role="dialog"], [role="textbox"], [role="combobox"], input:not([type="checkbox"]):not([type="radio"]), textarea, .tile';
      const out: string[] = [];
      for (const el of document.querySelectorAll(sel)) {
        const cs = getComputedStyle(el);
        for (const v of [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomLeftRadius, cs.borderBottomRightRadius]) {
          for (const part of v.split(' ')) {
            const n = parseFloat(part);
            if (part.endsWith('%') ? n > 0 : n > 4) out.push(`${el.tagName.toLowerCase()}.${(el as HTMLElement).className.toString().slice(0, 40)}: ${v}`);
          }
        }
      }
      return out;
    });
    expect(bad, label).toEqual([]);
  };
  for (const [id, title] of PAGES) {
    await open(page, mock, id);
    await expect(page.locator('main h1')).toHaveText(title);
    if (id === 'home') await expect(page.locator('.tile').first()).toBeVisible();
    await page.waitForTimeout(300);
    await check(id);
  }
  await open(page, mock, 'inventory');
  await page.locator('#row-hv-1').click();
  await expect(dialog(page)).toBeVisible();
  await check('entity modal');
  await page.keyboard.press('Escape');
  await openHome(page, mock);
  await page.getByRole('button', { name: 'Edit layout' }).click();
  await tile(page, 'WAN throughput').getByRole('button', { name: /^Settings of/ }).click();
  await expect(dialog(page)).toBeVisible();
  await check('tile settings');
});
