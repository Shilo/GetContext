import { defineConfig } from '@playwright/test';

const url = 'http://localhost:1420';

export default defineConfig({
  testDir: './tests/frontend',
  use: { baseURL: url, channel: 'msedge' },
  webServer: {
    command: 'npm run dev',
    url,
    reuseExistingServer: false,
  },
});
