import { defineConfig } from '@playwright/test';

// Another checkout's dev server can hold the usual port: IGC_DEV_PORT picks another one.
const port = process.env.IGC_DEV_PORT ?? '1420';
const url = `http://localhost:${port}`;

export default defineConfig({
  testDir: './tests/frontend',
  workers: process.env.CI ? undefined : 4,
  use: { baseURL: url, channel: 'msedge' },
  webServer: {
    command: `npx vite --host localhost --port ${port} --strictPort`,
    url,
    reuseExistingServer: false,
  },
});
