import { test as base, expect, type Page, type Locator } from '@playwright/test';
// @ts-expect-error the mock is plain JavaScript
import { startMock } from '../mock/server.mjs';
import { observe } from './log';

export { expect };

export interface MockOpts {
  scenario?: 'problems' | 'healthy' | 'loading' | 'empty';
  fault?: 'malformed-series' | 'drop-sse' | 'expire-session' | null;
  auth?: 'open' | 'first_run' | 'locked';
  transport?: 'secure' | 'insecure';
}
export interface Mock {
  url: string;
  requests: { method: string; path: string; query: string; body: unknown }[];
  clearRequests: () => void;
  setFault: (name: string | null) => void;
  dropStreams: () => void;
  expireSession: () => void;
  pushMeasure: (measure: string, entity_id: string, v: number | null) => void;
  setScenario: (name: string) => void;
  close: () => Promise<void>;
}

export const DESKTOP = { width: 1440, height: 900 };
export const PHONE = { width: 390, height: 844 };
export const OUT = process.env.E2E_OUT ?? '/tmp/e2e-out';

/**
 * `boot` starts one mock per call (so tests never share state) and watches the page for the run-wide
 * checks: every request's origin, every policy violation, every frame, and every request the mock saw.
 */
export const test = base.extend<{ boot: (opts?: MockOpts) => Promise<Mock> }>({
  boot: async ({ page }, use) => {
    const mocks: Mock[] = [];
    await page.exposeFunction('__e2eSeen', (kind: 'csp' | 'frame' | 'page', detail: string) => observe({ kind, detail }));
    await page.addInitScript(() => {
      const w = window as unknown as { __e2eSeen: (k: string, d: string) => void };
      document.addEventListener('securitypolicyviolation', (e) => w.__e2eSeen('csp', `${e.violatedDirective} ${e.blockedURI}`));
      // Every change of the document is looked at for a frame, and every page (address) and modal the run shows is recorded,
      // so that the run-wide check knows what "everywhere" covered.
      const seen = new Set<string>();
      const look = () => {
        if (document.querySelector('iframe, frame')) w.__e2eSeen('frame', `${location.href}${document.querySelector('[role="dialog"]') ? ' (with a modal)' : ''}`);
        const hash = location.hash.split('?')[0];
        if (hash && !seen.has(hash)) { seen.add(hash); w.__e2eSeen('page', hash); }
        if (document.querySelector('[role="dialog"]') && !seen.has('dialog')) { seen.add('dialog'); w.__e2eSeen('page', 'dialog'); }
      };
      new MutationObserver(look).observe(document, { childList: true, subtree: true });
      window.addEventListener('hashchange', look);
    });
    page.on('request', (r) => {
      const u = r.url();
      if (/^(data|blob|about):/.test(u)) return;
      observe({ kind: 'request', detail: u });
    });
    await use(async (opts = {}) => {
      const mock = (await startMock({ dist: process.env.E2E_DIST, ...opts })) as Mock;
      mocks.push(mock);
      observe({ kind: 'origin', detail: new URL(mock.url).origin });
      return mock;
    });
    for (const m of mocks) {
      for (const r of m.requests) observe({ kind: 'api', detail: `${r.method} ${r.path}` });
      await m.close();
    }
  },
});

/** Open an address of the front and wait until the page has its first content. */
export async function open(page: Page, mock: Mock, hash = 'home') {
  await page.goto(`${mock.url}/#/${hash}`);
  await expect(page.locator('main h1, h1.page-title').first()).toBeVisible();
}

/** The sections of Home settle once the layout is read and the grid is measured. */
export async function openHome(page: Page, mock: Mock) {
  await open(page, mock, 'home');
  await expect(page.locator('[data-attention]')).toBeVisible();
  await expect(page.locator('.tile').first()).toBeVisible();
}

export const dialog = (page: Page): Locator => page.getByRole('dialog');

/** Put one named tile in view and return it. */
export const tile = (page: Page, title: string): Locator => page.locator(`section.tile[aria-label="${title}"]`);

export function lastApi(mock: Mock, method: string, pathRe: RegExp) {
  return mock.requests.filter((r) => r.method === method && pathRe.test(r.path));
}

export async function shot(page: Page, name: string) {
  await page.screenshot({ path: `${OUT}/shots/${name}.png`, fullPage: false });
}

/** Signed-in apps keep an open event stream, so "network idle" is never reached: wait for what is shown. */
export async function settle(page: Page, ms = 400) {
  await page.waitForTimeout(ms);
}

/** Move to another page of the front without reloading it: the hash changes, the document stays. */
export async function goHash(page: Page, hash: string) {
  await page.evaluate((h) => { location.hash = `#/${h}`; }, hash);
  await expect(page).toHaveURL(new RegExp(`#/${hash}`));
}

/** The first list a GET route of the mock answers with (`items`, `sources`, `findings`...). */
export async function listOf<T = Record<string, unknown>>(page: Page, mock: Mock, path: string): Promise<T[]> {
  const json = (await (await page.request.get(`${mock.url}${path}`)).json()) as Record<string, unknown>;
  return (Array.isArray(json) ? json : Object.values(json).find(Array.isArray)) as T[];
}

export interface ApiEntity {
  id: string; type: string; name: string; role: string | null; opaque: boolean; state: string; state_word: string | null;
  parent_id: string | null; host_id: string | null; link_ids: string[]; address: string | null; found_by: string | null;
  coverage: string; source_ids: string[]; last_read: string | null;
  service: { run_state: string; must_run: boolean; run_display_state: string } | null;
}
export async function entitiesOf(page: Page, mock: Mock): Promise<ApiEntity[]> {
  const res = await page.request.post(`${mock.url}/api/v1/query/entities`, { data: {} });
  return ((await res.json()) as { entities: ApiEntity[] }).entities;
}

export async function closeDialog(page: Page) {
  await dialog(page).getByRole('button', { name: 'Close details' }).click();
  await expect(dialog(page)).toHaveCount(0);
}

/** Distance in pixels between the middle of the dialog and the middle of the viewport (the larger of the two axes). */
export async function centreOffset(page: Page): Promise<number> {
  const b = await dialog(page).boundingBox();
  const vp = page.viewportSize()!;
  return b ? Math.max(Math.abs(b.x + b.width / 2 - vp.width / 2), Math.abs(b.y + b.height / 2 - vp.height / 2)) : Number.POSITIVE_INFINITY;
}
