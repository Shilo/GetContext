import { defineConfig } from '@playwright/test';

const url = 'http://localhost:1420';

export default defineConfig({
  testDir: './tests/frontend',
  workers: process.env.CI ? undefined : 4,
  use: { baseURL: url },
  // Edge stands in for WebView2 on Windows. WebKit stands in for WKWebView on
  // macOS and WebKitGTK on Linux, so engine differences show before a release.
  projects: [
    // The page picks its shortcuts and words from the user agent. Edge runs as the Windows app on every system,
    // CI's Linux included; Playwright's WebKit reports a Mac everywhere, so it runs as the Linux app.
    { name: 'edge', use: { channel: 'msedge', userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Edg/143.0.0.0' } },
    { name: 'webkit', use: { browserName: 'webkit', userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)' } },
  ],
  webServer: {
    command: 'npm run dev',
    url,
    reuseExistingServer: false,
  },
});
