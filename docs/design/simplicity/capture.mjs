import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const browser = await chromium.launch({ channel: 'msedge' });
const file = new URL('./index.html', import.meta.url);
const screenshots = new URL('./screenshots/', import.meta.url);
const [wide, medium, narrow, minimum] = [1440, 960, 640, 360];
const errors = [];
const layoutNames = ['switcher', 'rail', 'reader'];
const counts = {};
const contrast = {};

try {
  for (const layout of layoutNames) {
    counts[layout] = {};
    const page = await browser.newPage({ viewport: { width: wide, height: 860 }, deviceScaleFactor: 1 });
    page.on('pageerror', error => errors.push(error.message));
    const act = (name, root = page) => root.locator(`[data-act="${name}"]:visible`);
    const go = async (width, theme, height = 860) => {
      await page.setViewportSize({ width, height });
      file.search = `layout=${layout}&theme=${theme}`;
      await page.goto(file.href);
    };
    const shot = async name => {
      await page.mouse.move(0, 0);
      await page.screenshot({ path: fileURLToPath(new URL(`${layout}-${name}.png`, screenshots)) });
    };
    const dialog = page.locator('dialog');
    for (const width of [wide, medium, narrow, minimum]) {
      counts[layout][width] = {};
      for (const theme of ['dark', 'light']) {
        await go(width, theme, width <= narrow ? 700 : 860);
        const base = await page.locator('[data-chrome]:visible').count();
        assert.ok(base <= 12, `${layout} ${width} ${theme}: ${base} controls`);
        const bodyOverflow = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
        assert.equal(bodyOverflow, false, `${layout} ${width} ${theme} overflow`);
        const outside = await page.locator('[data-chrome]:visible').evaluateAll(controls => controls.some(control => {
          const { left, right } = control.getBoundingClientRect();
          return left < 0 || right > innerWidth;
        }));
        assert.equal(outside, false, `${layout} ${width} ${theme} control outside viewport`);
        counts[layout][width][theme] = base;
        if (!contrast[theme]) {
          contrast[theme] = await page.evaluate(() => {
            const style = getComputedStyle(document.documentElement);
            const luminance = token => {
              const hex = style.getPropertyValue(`--${token}`).trim().slice(1);
              const weights = [0.2126, 0.7152, 0.0722];
              return hex.match(/../g).reduce((total, pair, index) => {
                const channel = parseInt(pair, 16) / 255;
                const linear = channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
                return total + weights[index] * linear;
              }, 0);
            };
            const pairs = [['text', 'paper'], ['muted', 'panel'], ['action-text', 'action'], ['add', 'add-bg'], ['remove', 'remove-bg'], ['muted', 'add-bg'], ['muted', 'remove-bg'], ['muted', 'rail']];
            return Object.fromEntries(pairs.map(([a, b]) => {
              const values = [luminance(a), luminance(b)].sort((first, second) => second - first);
              return [`${a}/${b}`, Number(((values[0] + 0.05) / (values[1] + 0.05)).toFixed(2))];
            }));
          });
          assert.ok(Object.values(contrast[theme]).every(ratio => ratio >= 4.5), JSON.stringify(contrast));
        }
        if (width === wide || (width === narrow && theme === 'dark')) await shot(`${width}-${theme}`);
        if (layout !== 'reader' && width <= narrow) await act('item:0').click();
        const diff = page.getByLabel('Unified diff for src/auth/session.ts');
        assert.equal(await diff.isVisible(), true);
        assert.match(await diff.textContent(), /Missing bearer token/);
        if (width === narrow && theme === 'dark' && layout !== 'reader') await shot(`${width}-dark-diff`);
        if (width === minimum) {
          assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
          assert.equal(await diff.evaluate(node => node.scrollWidth > node.clientWidth), true);
        }
      }
    }

    await go(wide, 'dark');
    await act('activity').click();
    await act('expand', dialog).click();
    assert.equal(await page.locator('.repo-sidebar').isVisible(), true);
    await act('collapse').click();
    assert.equal(await page.locator('.repo-sidebar').count(), 0);
    await page.keyboard.press('Control+o');
    await dialog.getByRole('searchbox').fill('nav-polish');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    assert.match(await page.locator('.toolbar').textContent(), /nav-polish/);
    if (layout === 'reader') {
      await page.keyboard.press('Control+k');
      await dialog.getByRole('searchbox').fill('open in');
      await page.keyboard.press('Enter');
    } else await act('open').click();
    assert.equal(await dialog.locator('.option').first().textContent(), 'T3 Code');
    await shot('open-in');
    await act('handoff:T3 Code', dialog).click();
    assert.match(await page.locator('#notice').textContent(), /T3 Code would open web-app/);
    await page.keyboard.press('Alt+ArrowLeft');
    assert.match(await page.locator('.toolbar').textContent(), /fix-auth/);

    await act('commit').click();
    await page.getByRole('button', { name: 'Edit', exact: true }).waitFor();
    assert.match(await page.locator('#notice').textContent(), /Validate bearer tokens/);
    await shot('commit');
    await page.getByRole('button', { name: 'Edit', exact: true }).click();
    await dialog.locator('#subject').fill('Validate Authorization headers');
    await dialog.getByRole('button', { name: 'Save message' }).click();
    assert.match(await page.locator('#notice').textContent(), /Validate Authorization headers/);
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    assert.equal(await act('commit').isVisible(), true);

    if (layout === 'reader') {
      await act('files').click();
      await dialog.getByRole('searchbox').fill('auth.test');
      await page.keyboard.press('Enter');
      assert.equal(await page.getByLabel('Unified diff for tests/auth.test.ts').isVisible(), true);
    } else {
      await page.keyboard.press('j');
      assert.equal(await page.getByLabel('Unified diff for src/auth/refresh.ts').isVisible(), true);
      await page.keyboard.press('v');
      assert.equal(await act('item:1').getByLabel('Unread').count(), 0);
    }

    await act('settings').click();
    await act('theme', dialog).click();
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
    await act('theme', dialog).click();
    await act('cleanup', dialog).click();
    assert.equal(await page.locator('#notice').isVisible(), false);
    counts[layout].cleanup = await page.locator('[data-chrome]:visible').count();
    assert.ok(counts[layout].cleanup <= 12);
    await shot('cleanup');
    await act('confirm:0').click();
    assert.match(await dialog.textContent(), /permanently remove/);
    await page.keyboard.press('Escape');
    assert.equal(await page.evaluate(() => document.activeElement.dataset.act), 'confirm:0');
    await act('confirm:0').click();
    await act('remove:0', dialog).click();
    assert.match(await page.locator('.summary').textContent(), /1.4 GB/);
    await page.getByText('Finished worktrees', { exact: true }).click();
    await act('confirm:1').click();
    assert.match(await dialog.textContent(), /no local changes/);
    await act('remove:1', dialog).click();
    assert.match(await page.locator('.summary').textContent(), /No safe cleanup items remaining/);
    await page.close();
  }
  assert.deepEqual(errors, []);
  console.log(JSON.stringify({ counts, contrast }, null, 2));
} finally {
  await browser.close();
}
