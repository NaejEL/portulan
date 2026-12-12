import fs from 'node:fs';
import type { Page } from '@playwright/test';
import { test, expect, dialog, tile, shot, settle, DESKTOP, PHONE, OUT } from './fixtures';

const PAGES = ['home', 'inventory', 'topology', 'versions', 'sources', 'settings'] as const;
const PALETTES = ['industrial', 'tokyo-night', 'dracula', 'nord', 'rose-pine', 'catppuccin'] as const;
const SCHEMES = ['light', 'dark'] as const;
const DEVICES = { desktop: DESKTOP, phone: PHONE } as const;

/** Every file this suite promises, with the viewport it is taken in. */
const EXPECTED: Record<string, { width: number; height: number }> = {};
const plan = (name: string, vp: { width: number; height: number }) => { EXPECTED[name] = vp; return name; };
for (const dev of ['desktop', 'phone'] as const) for (const s of SCHEMES) for (const p of PAGES) plan(`page-${p}-${dev}-${s}`, DEVICES[dev]);
for (const pal of PALETTES) for (const s of SCHEMES) plan(`home-${pal}-${s}`, DESKTOP);
plan('home-healthy', DESKTOP); plan('home-empty', DESKTOP);
plan('modal-entity-hv-1', DESKTOP); plan('modal-service-with-admin-page', DESKTOP); plan('modal-service-without-admin-page', DESKTOP);
plan('home-edit-tile-settings', DESKTOP); plan('settings-opt-in-confirmation', DESKTOP);
plan('auth-sign-in', DESKTOP); plan('auth-first-run', DESKTOP);

async function frame(page: Page, vp: { width: number; height: number }, scheme: 'light' | 'dark', palette = 'nord') {
  await page.setViewportSize(vp);
  await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
  await page.addInitScript((id) => { localStorage.setItem('portulan-palette', id); }, palette);
}

async function settled(page: Page) {
  await expect(page.locator('main h1, h1.page-title').first()).toBeVisible();
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  await settle(page, 500);
}

test('shots_pages', async ({ page, boot }) => {
  test.setTimeout(300_000);
  const mock = await boot({ scenario: 'problems' });
  for (const dev of ['desktop', 'phone'] as const) {
    for (const s of SCHEMES) {
      await frame(page, DEVICES[dev], s);
      for (const p of PAGES) {
        await page.goto(`${mock.url}/#/${p}`);
        await page.reload();
        await settled(page);
        if (p === 'home') await expect(page.locator('path.recharts-line-curve').first()).toBeVisible();
        await shot(page, `page-${p}-${dev}-${s}`);
      }
    }
  }
});

test('shots_home_palettes', async ({ page, boot }) => {
  test.setTimeout(300_000);
  const mock = await boot({ scenario: 'problems' });
  for (const pal of PALETTES) {
    for (const s of SCHEMES) {
      await frame(page, DESKTOP, s, pal);
      await page.goto(`${mock.url}/#/home`);
      await page.reload();
      await settled(page);
      await expect(page.locator('html')).toHaveAttribute('data-palette', pal);
      await expect(page.locator('path.recharts-line-curve').first()).toBeVisible();
      await shot(page, `home-${pal}-${s}`);
    }
  }
});

test('shots_home_scenarios', async ({ page, boot }) => {
  test.setTimeout(120_000);
  await frame(page, DESKTOP, 'light');
  for (const sc of ['healthy', 'empty'] as const) {
    const mock = await boot({ scenario: sc });
    await page.goto(`${mock.url}/#/home`);
    await page.reload();
    await settled(page);
    await expect(page.locator('[data-attention]')).toBeVisible();
    await shot(page, `home-${sc}`);
  }
});

test('shots_modals', async ({ page, boot }) => {
  test.setTimeout(120_000);
  await frame(page, DESKTOP, 'light');
  const mock = await boot({ scenario: 'problems' });
  await page.goto(`${mock.url}/#/home`);
  await page.reload();
  await settled(page);
  await tile(page, 'hv-1').getByRole('button', { name: 'hv-1: open details' }).click();
  await expect(dialog(page)).toContainText('Runs on this equipment');
  await settle(page, 400);
  await shot(page, 'modal-entity-hv-1');
  await dialog(page).getByRole('button', { name: 'Close details' }).click();
  await tile(page, 'Services').scrollIntoViewIfNeeded();
  await tile(page, 'Services').getByRole('button', { name: /^Media server, service/ }).click();
  await expect(dialog(page)).toContainText('Open admin page');
  await settle(page, 400);
  await shot(page, 'modal-service-with-admin-page');
  await dialog(page).getByRole('button', { name: 'Close details' }).click();
  await tile(page, 'Services').getByRole('button', { name: /^Certificate renewal, service/ }).click();
  await expect(dialog(page)).toContainText('No admin page known.');
  await settle(page, 400);
  await shot(page, 'modal-service-without-admin-page');
});

test('shots_edit_and_opt_in', async ({ page, boot }) => {
  test.setTimeout(120_000);
  await frame(page, DESKTOP, 'light');
  const mock = await boot({ scenario: 'problems' });
  await page.goto(`${mock.url}/#/home`);
  await page.reload();
  await settled(page);
  await page.getByRole('button', { name: 'Edit layout' }).click();
  await tile(page, 'WAN throughput').getByRole('button', { name: /^Settings of/ }).click();
  await expect(dialog(page)).toContainText('Tile settings');
  await settle(page, 400);
  await shot(page, 'home-edit-tile-settings');
  await page.goto(`${mock.url}/#/settings`);
  await page.reload();
  await settled(page);
  await page.locator('[data-module="hypervisor_api"]').getByRole('switch', { name: 'hypervisor_api: accept POST' }).click({ force: true });
  await expect(dialog(page)).toContainText('Accept a request method?');
  await settle(page, 400);
  await shot(page, 'settings-opt-in-confirmation');
});

test('shots_auth', async ({ page, boot }) => {
  test.setTimeout(60_000);
  await frame(page, DESKTOP, 'light');
  const locked = await boot({ auth: 'locked' });
  await page.goto(locked.url);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sign in');
  await settle(page, 300);
  await shot(page, 'auth-sign-in');
  const first = await boot({ auth: 'first_run' });
  await page.goto(first.url);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('First run');
  await settle(page, 300);
  await shot(page, 'auth-first-run');
});

test('shots_are_valid_png', async () => {
  const dir = `${OUT}/shots`;
  const present = fs.readdirSync(dir).sort();
  expect(present).toEqual(Object.keys(EXPECTED).map((n) => `${n}.png`).sort());
  const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  for (const [name, vp] of Object.entries(EXPECTED)) {
    const buf = fs.readFileSync(`${dir}/${name}.png`);
    expect(buf.subarray(0, 8).equals(SIGNATURE), `${name} is a PNG`).toBe(true);
    expect(buf.subarray(12, 16).toString('latin1'), `${name} has an IHDR chunk`).toBe('IHDR');
    expect({ name, width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) }).toEqual({ name, ...vp });
  }
});
