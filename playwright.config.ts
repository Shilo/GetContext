import { defineConfig } from '@playwright/test';

// The app's port, unless another dev server has it: GETCONTEXT_TEST_PORT=1430 npm run test:e2e
const port = process.env.GETCONTEXT_TEST_PORT ?? '1420';
const url = `http://localhost:${port}`;

export default defineConfig({
  testDir: './tests/frontend',
  // Every test opens its own page, so a long file need not run on one worker.
  fullyParallel: true,
  globalSetup: './tests/frontend/warm-up.ts',
  workers: process.env.CI ? undefined : 4,
  use: { baseURL: url, channel: 'msedge' },
  webServer: {
    command: `npx vite --host localhost --port ${port} --strictPort`,
    url,
    reuseExistingServer: false,
  },
});
