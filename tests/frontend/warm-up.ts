import { chromium, type FullConfig } from '@playwright/test';

/** Vite compiles on the first request. Doing that here keeps it out of the first tests' time limit. */
export default async function warmUp(config: FullConfig) {
  const { baseURL, channel } = config.projects[0].use;
  const browser = await chromium.launch({ channel });
  try {
    await Promise.all(['/', '/demo/index.html'].map(async (path) => {
      const page = await browser.newPage({ baseURL });
      await page.goto(path, { timeout: 180_000 });
      await page.close();
    }));
  } finally {
    await browser.close();
  }
}
