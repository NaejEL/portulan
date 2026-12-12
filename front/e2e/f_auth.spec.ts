import { test, expect } from './fixtures';

const GOOD = { user: 'alice', password: 'example-password-1', token: 'setup-token-example' };

test('first_run_page', async ({ page, boot }) => {
  const mock = await boot({ auth: 'first_run' });
  await page.goto(mock.url);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('First run');
  for (const l of ['Setup token', 'Password']) await expect(page.getByLabel(l)).toHaveAttribute('type', 'password');
  await expect(page.locator('nav[aria-label="Main navigation"]')).toHaveCount(0);
  await page.getByLabel('Setup token').fill('wrong-token');
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Create the account' }).click();
  await expect(page.getByRole('alert')).toContainText('The setup token is wrong.');
  await expect(page.getByLabel('Password')).toHaveValue('');
  await page.getByLabel('Setup token').fill(GOOD.token);
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Create the account' }).click();
  await expect(page.locator('[data-attention]')).toBeVisible();
  await expect(page.locator('nav[aria-label="Main navigation"]')).toBeVisible();
});

test('setup_and_session_codes', async ({ page, boot }) => {
  // The codes of SPEC-login-and-local-accounts (Q14), and no other, on the setup and session routes.
  const mock = await boot({ auth: 'first_run' });
  const post = async (path: string, data: unknown) => {
    const res = await page.request.post(`${mock.url}${path}`, { data });
    return { status: res.status(), type: res.headers()['content-type'], body: (await res.json()) as Record<string, unknown> };
  };
  const ok = { setup_token: GOOD.token, username: GOOD.user };
  const expectProblem = (r: Awaited<ReturnType<typeof post>>, status: number, code: string) => {
    expect(r.status).toBe(status);
    expect(r.type).toContain('application/problem+json');
    expect(r.body).toMatchObject({ type: 'about:blank', status, code });
  };
  expectProblem(await post('/api/v1/setup', { username: GOOD.user }), 400, 'request.malformed');
  expectProblem(await post('/api/v1/session', { username: GOOD.user }), 400, 'request.malformed');
  expectProblem(await post('/api/v1/setup', { ...ok, password: GOOD.password, extra: 1 }), 400, 'request.malformed');
  expectProblem(await post('/api/v1/session', { username: GOOD.user, password: GOOD.password, extra: 1 }), 400, 'request.malformed');
  expectProblem(await post('/api/v1/setup', { ...ok, setup_token: 'wrong', password: GOOD.password }), 403, 'setup.invalid_token');
  expectProblem(await post('/api/v1/setup', { ...ok, username: '-alice', password: GOOD.password }), 400, 'username.invalid');
  // Lengths count Unicode scalar values, not UTF-16 units: 14 emoji are too short, 15 are enough, 257 are too long.
  expectProblem(await post('/api/v1/setup', { ...ok, password: '\u{1F600}'.repeat(14) }), 400, 'password.too_short');
  expectProblem(await post('/api/v1/setup', { ...ok, password: 'a'.repeat(257) }), 400, 'password.too_long');
  expect((await (await page.request.get(`${mock.url}/api/v1/setup`)).json()).setup_required).toBe(true);
  const created = await post('/api/v1/setup', { ...ok, password: '\u{1F600}'.repeat(15) });
  expect(created.status).toBe(201);
  expectProblem(await post('/api/v1/setup', { ...ok, password: GOOD.password }), 409, 'setup.already_done');
  expectProblem(await post('/api/v1/session', { username: GOOD.user, password: 'wrong' }), 401, 'auth.invalid_credentials');
});

test('first_run_password_message', async ({ page, boot }) => {
  const mock = await boot({ auth: 'first_run' });
  await page.goto(mock.url);
  await page.getByLabel('Setup token').fill(GOOD.token);
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill('too-short');
  await page.getByRole('button', { name: 'Create the account' }).click();
  await expect(page.getByRole('alert')).toContainText('The password is too short: use at least 15 characters.');
  await page.getByLabel('Username').fill('-alice');
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Create the account' }).click();
  await expect(page.getByRole('alert')).toContainText('The username is not valid');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('First run');
});

test('sign_in_page', async ({ page, boot }) => {
  const mock = await boot({ auth: 'locked' });
  await page.goto(`${mock.url}/#/inventory`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sign in');
  await expect(page.getByLabel('Password')).toHaveAttribute('type', 'password');
  await expect(page.locator('[data-attention], table')).toHaveCount(0);
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill('not-the-password');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toContainText('The username or the password is wrong.');
  await expect(page.getByLabel('Password')).toHaveValue('');
  // Too many attempts: the wait is shown.
  await page.getByLabel('Username').fill('throttled');
  await page.getByLabel('Password').fill('x');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toContainText('Too many attempts. Try again in 42 seconds.');
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  // The address asked for is kept.
  await expect(page.getByRole('heading', { level: 1, name: 'Inventory' })).toBeVisible();
  // The password is kept nowhere in the browser, and never in an address.
  const stored = await page.evaluate(() => JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }) + location.href);
  expect(stored).not.toContain(GOOD.password);
  for (const r of mock.requests) expect(`${r.path}?${r.query}`).not.toContain(GOOD.password);
});

test('sign_out', async ({ page, boot }) => {
  const mock = await boot({ auth: 'locked' });
  await page.goto(mock.url);
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.locator('[data-attention]')).toBeVisible();
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sign in');
  expect(mock.requests.filter((r) => r.method === 'DELETE' && r.path === '/api/v1/session').length).toBe(1);
  await expect(page.locator('nav[aria-label="Main navigation"]')).toHaveCount(0);
  // Reloading does not bring the data back.
  await page.reload();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sign in');
});

test('signed_out_on_401', async ({ page, boot }) => {
  const mock = await boot({ auth: 'locked' });
  await page.goto(mock.url);
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.locator('[data-attention]')).toBeVisible();
  mock.expireSession();
  // The next call the app makes answers 401 auth.required: it goes to the sign-in page.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sign in', { timeout: 30_000 });
  await expect(page.locator('[data-attention], table')).toHaveCount(0);
  // Signing in again works.
  await page.getByLabel('Username').fill(GOOD.user);
  await page.getByLabel('Password').fill(GOOD.password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.locator('nav[aria-label="Main navigation"]')).toBeVisible();
});

test('insecure_transport_is_shown', async ({ page, boot }) => {
  const insecure = await boot({ auth: 'locked', transport: 'insecure' });
  await page.goto(insecure.url);
  await expect(page.getByRole('note')).toContainText('This connection is not encrypted: your password travels in clear on the network.');
  const secure = await boot({ auth: 'locked', transport: 'secure' });
  await page.goto(secure.url);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Sign in');
  await expect(page.getByText('not encrypted')).toHaveCount(0);
  const first = await boot({ auth: 'first_run', transport: 'insecure' });
  await page.goto(first.url);
  await expect(page.getByRole('note')).toContainText('not encrypted');
});
