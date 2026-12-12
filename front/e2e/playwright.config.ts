import { defineConfig } from '@playwright/test';

// Run by `bash tools/supply-chain/npm/e2e.sh`, inside the pinned Playwright image, with no network.
// E2E_DIST is the built front, E2E_OUT receives e2e.xml (JUnit) and the screenshots.
const out = process.env.E2E_OUT ?? '/tmp/e2e-out';

export default defineConfig({
  testDir: '.',
  testMatch: /.*\.spec\.ts$/,
  globalSetup: './global-setup.ts',
  workers: 1,
  fullyParallel: false,
  retries: 0,
  forbidOnly: true,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  outputDir: '/tmp/pw-results',
  reporter: [['junit', { outputFile: `${out}/e2e.xml` }], ['list']],
  use: {
    viewport: { width: 1440, height: 900 },
    colorScheme: 'light',
    reducedMotion: 'reduce',
    actionTimeout: 10_000,
    // The test log only needs to be inspected on a failure; nothing is kept on success.
    trace: 'off',
  },
});
