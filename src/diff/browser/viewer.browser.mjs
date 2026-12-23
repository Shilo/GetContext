import assert from 'node:assert/strict';
import { readdir, readFile, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { gzipSync } from 'node:zlib';
import { chromium, expect } from '@playwright/test';
import { build, preview } from 'vite';

let output;
let server;
let browser;
let fixtureUrl;

before(async () => {
  output = await mkdtemp(join(tmpdir(), 'getcontext-diff-viewer-'));
  await build({
    logLevel: 'error',
    build: {
      outDir: output,
      manifest: true,
      rolldownOptions: { input: 'src/diff/browser/index.html' },
    },
  });
  const assets = await readdir(join(output, 'assets'));
  const manifest = JSON.parse(await readFile(join(output, '.vite', 'manifest.json'), 'utf8'));
  const initial = new Set();
  function addStaticImports(key) {
    const entry = manifest[key];
    if (initial.has(entry.file)) return;
    initial.add(entry.file);
    for (const css of entry.css ?? []) initial.add(css);
    for (const dependency of entry.imports ?? []) addStaticImports(dependency);
  }
  addStaticImports('src/diff/browser/index.html');
  assert.ok([...initial].every((file) => !/(viewer|worker|shiki)/.test(file)));

  let total = 0;
  let initialBytes = 0;
  let initialAndViewer = 0;
  const viewerEntry = Object.keys(manifest).find((key) => key.endsWith('/viewer.ts'));
  const shellAssets = new Set(initial);
  assert.ok(viewerEntry);
  addStaticImports(viewerEntry);
  for (const name of assets) {
    const file = 'assets/' + name;
    const size = gzipSync(await readFile(join(output, file))).length;
    total += size;
    if (shellAssets.has(file)) initialBytes += size;
    if (initial.has(file)) initialAndViewer += size;
  }
  console.log(`Fixture initial gzip: ${initialBytes} bytes. Initial plus viewer static gzip: ${initialAndViewer} bytes. All emitted assets gzip: ${total} bytes across ${assets.length} files.`);

  server = await preview({ logLevel: 'error', build: { outDir: output }, preview: { host: '127.0.0.1', port: 0 } });
  const address = server.httpServer.address();
  fixtureUrl = `http://127.0.0.1:${address.port}/src/diff/browser/index.html`;
  browser = await chromium.launch(process.env.DIFF_BROWSER_PATH
    ? { executablePath: process.env.DIFF_BROWSER_PATH }
    : { channel: 'msedge' });
});

after(async () => {
  await browser?.close();
  await server?.close();
  if (output) {
    assert.equal(dirname(resolve(output)), resolve(tmpdir()));
    await rm(output, { recursive: true });
  }
});

test('shows selectable patch text before the lazy viewer loads', async () => {
  const page = await browser.newPage();
  let release;
  const held = new Promise((resolve) => { release = resolve; });
  await page.route(/\/assets\/viewer-.*\.js$/, async (route) => {
    await held;
    await route.continue();
  });
  try {
    await page.goto(fixtureUrl + '?fixture=offset');
    await expect(page.getByLabel('Git patch')).toContainText('@@ -5 +5,240 @@');
    release();
    await expect(page.locator('pre[data-diff-type="single"]')).toBeVisible();
    // The hunk header turns into words.
    await expect(page.getByText('4 unchanged lines', { exact: true }).first()).toBeVisible();
    await expect(page.getByLabel('Git patch')).toHaveCount(0);
  } finally {
    release();
    await page.close();
  }
});

test('finds both sides with the keyboard and copies 200+ virtualized and mixed-side lines', async () => {
  const page = await browser.newPage({
    viewport: { width: 540, height: 430 },
    permissions: ['clipboard-read', 'clipboard-write'],
  });
  try {
    await page.goto(fixtureUrl);
    const scroller = page.getByRole('group', { name: /Diff lines/ });
    const unified = page.locator('pre[data-diff-type="single"]');
    await expect(unified).toBeVisible();
    await scroller.focus();
    await page.keyboard.press('Control+f');
    const find = page.getByPlaceholder(/find|search/i);
    await expect(find).toBeFocused();
    await find.fill('addedMarker');
    await find.press('Enter');
    await expect(unified.getByText('const addedMarker = true;')).toBeInViewport();
    await find.fill('removedMarker');
    await find.press('Enter');
    await expect(unified.getByText('const removedMarker = false;')).toBeInViewport();
    await page.keyboard.press('Escape');
    await expect(scroller).toBeFocused();
    const oldLine = unified.locator('[data-column-number="1"][data-line-type="change-deletion"]');
    const addedLine = (number) => unified.locator(`[data-column-number="${number}"][data-line-type="change-addition"]`);

    await addedLine(1).click();
    await expect(addedLine(215)).toHaveCount(0);
    await scroller.evaluate((node) => { node.scrollTop = 4_100; });
    await addedLine(215).click({ modifiers: ['Shift'] });
    await page.keyboard.press('Control+c');
    const copied = async () => (await page.evaluate(() => navigator.clipboard.readText())).replaceAll('\r\n', '\n');
    const expected = Array.from({ length: 215 }, (_, i) => `const line${i + 1} = ${i + 1};`).join('\n');
    await expect.poll(copied).toBe(expected);

    await scroller.evaluate((node) => { node.scrollTop = 0; });
    await oldLine.click();
    await addedLine(2).click({ modifiers: ['Shift'] });
    await page.getByRole('button', { name: 'Copy lines' }).click();
    await expect.poll(copied).toBe('const removedMarker = false;\nconst line1 = 1;\nconst line2 = 2;');
    if (process.env.DIFF_VIEWER_SCREENSHOT) await page.screenshot({ path: process.env.DIFF_VIEWER_SCREENSHOT });
  } finally {
    await page.close();
  }
});

test('a deleted file has the broken bar of removed lines, on every line', async () => {
  const page = await browser.newPage({ viewport: { width: 900, height: 300 } });
  try {
    await page.goto(fixtureUrl + '?fixture=deleted');
    const numbers = page.locator('[data-column-number][data-line-type="change-deletion"]');
    await expect(numbers).toHaveCount(2);
    for (const bar of await numbers.evaluateAll((cells) => cells.map((cell) => {
      const { backgroundImage, width, height } = getComputedStyle(cell, '::before');
      return { backgroundImage, width, height };
    }))) {
      assert.match(bar.backgroundImage, /^repeating-linear-gradient/);
      assert.equal(bar.width, '4px');
      assert.equal(bar.height, '21px');
    }
  } finally {
    await page.close();
  }
});

test('split is explicit, curated highlighting uses a worker, and larger files stay plain', async () => {
  const page = await browser.newPage({ viewport: { width: 1440, height: 520 } });
  try {
    await page.goto(fixtureUrl + '?fixture=highlight&split&light&colorblind');
    await expect(page.locator('pre[data-diff-type="split"]')).toBeVisible();
    await expect(page.locator('[data-line] span[style*="--diffs-token"]').first()).toBeVisible();
    assert.ok(page.workers().length >= 1, 'expected a highlighting worker');
    if (process.env.DIFF_VIEWER_SPLIT_SCREENSHOT) await page.screenshot({ path: process.env.DIFF_VIEWER_SPLIT_SCREENSHOT });

    await page.goto(fixtureUrl + '?fixture=limited');
    await expect(page.locator('pre[data-diff-type="single"]')).toBeVisible();
    await expect(page.locator('[data-line] span[style*="--diffs-token"]')).toHaveCount(0);
    assert.equal(page.workers().length, 0);

    await page.goto(fixtureUrl + '?fixture=invalid');
    await expect(page.getByLabel('Git patch')).toBeVisible();
    await page.goto(fixtureUrl + '?fixture=binary');
    await expect(page.getByRole('status')).toHaveText('This file contains binary data.');
  } finally {
    await page.close();
  }
});
