// Captures the states in states.json to screenshots/, in one browser that is closed at the end.
//   node capture.mjs [name-prefix ...]
// Needs playwright-core from a scratch folder: set PLAYWRIGHT_CORE to its module directory. Uses installed Edge.
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { readFileSync, mkdirSync } from 'node:fs';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const only = process.argv.slice(2);
const states = JSON.parse(readFileSync(new URL('./states.json', import.meta.url), 'utf8')).filter((state) => !only.length || only.some((prefix) => state.name.startsWith(prefix)));
const out = new URL('./screenshots/', import.meta.url);
mkdirSync(out, { recursive: true });
const browser = await chromium.launch({ channel: 'msedge' });
try {
  for (const state of states) {
    const [width, height] = state.size ?? [1440, 900];
    const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 });
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(`${new URL('./index.html', import.meta.url).href}?${state.query}&fast=1&side=open`);
    for (const [kind, value, more] of state.steps ?? []) {
      if (kind === 'click') await page.locator(value).first().click({ timeout: 3000 });
      else if (kind === 'type') await page.keyboard.type(value);
      else if (kind === 'key') await page.keyboard.press(value);
      else if (kind === 'scroll') await page.locator(value).first().evaluate((el, y) => { el.scrollTop = y; }, more);
    }
    await page.mouse.move(0, 0);
    await page.waitForTimeout(350);
    await page.screenshot({ path: fileURLToPath(new URL(`${state.name}.png`, out)) });
    console.log(`${state.name}${errors.length ? `  PAGE ERRORS: ${errors.join(' | ')}` : ''}`);
    await page.close();
  }
} finally {
  await browser.close();
}
