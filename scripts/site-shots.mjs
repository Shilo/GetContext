// Captures the website's product images from the live demo, in both themes at 2x.
//
//   npm run site:build   (the captures come from the built demo in _site/demo)
//   npm run site:shots   (writes site/shots/*.webp)
//
// Needs Microsoft Edge. Each capture is a real screen of the app driven through its own controls,
// so rerun this after a visible change to the interface or to the sample data in demo/.

import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const outDir = join(root, 'site', 'shots');
const PORT = 4188;
const DEMO = `http://localhost:${PORT}/GetContext/demo/`;
const THEMES = ['dark', 'light'];
const QUALITY = 0.9;

/** Waits until the first diff has painted and the pointer rests where it lights up nothing. */
async function settle(page) {
  await page.waitForFunction(() => document.querySelector('.viewport:not(.waiting)') !== null, null, { timeout: 30_000 });
  await page.mouse.move(1, 1);
  await page.waitForTimeout(1200);
}

async function open(page, theme, width, height) {
  await page.setViewportSize({ width, height });
  await page.goto(`${DEMO}?theme=${theme}`);
  // Recent work arrives after the first diff. The wide layout lists it, the narrow one counts it on the rail.
  const counted = width >= 940 ? /^To review \d+$/ : /^Show recent work, \d+ to review/;
  await page.getByRole('button', { name: counted }).waitFor();
  await settle(page);
}

const fileHeading = (page, path) => page.locator('.page-scroll').getByText(path, { exact: true }).first();
const addedLine = (page, path, line) => page.locator(`[data-wrap$="${path}"] [data-line="${line}"][data-line-type="change-addition"]`);

const NOTES = [
  ['src/lib/checkout/coupons.ts', 14, 'Cap the percent at 100 so a typo like SAVE150 cannot make the total negative.'],
  ['src/lib/checkout/coupons.ts', 10, 'Strip inner spaces too. People paste codes like "SPRING 15".'],
];

async function writeNotes(page) {
  for (const [path, line, text] of NOTES) {
    // The diff repaints as it scrolls into view, so a line can be replaced under the pointer once.
    for (let attempt = 0; ; attempt += 1) {
      try {
        await fileHeading(page, path).scrollIntoViewIfNeeded();
        await addedLine(page, path, line).scrollIntoViewIfNeeded();
        await addedLine(page, path, line).click();
        break;
      } catch (error) {
        if (attempt === 2) throw error;
        await settle(page);
      }
    }
    const box = page.getByRole('textbox', { name: /note/i }).last();
    await box.fill(text);
    await box.press('Enter');
    await box.waitFor({ state: 'detached' });
  }
}

/** Opens Free up space, selects two worktrees and three merged branches, and scrolls to them. */
async function selectCleanup(page, offset) {
  await page.getByRole('button', { name: 'Cleanup', exact: true }).click();
  const pane = page.getByRole('region', { name: 'Free up space' });
  await pane.getByRole('checkbox', { name: /^Select all.*Remove worktrees/ }).check({ timeout: 20_000 });
  for (const branch of ['claude/cart-badge', 'codex/lazy-images', 't3/footer-links']) {
    await pane.getByRole('checkbox', { name: new RegExp(`^Select storefront ${branch} `) }).check();
  }
  await pane.getByText('Remove worktrees', { exact: true }).evaluate((heading, offset) => {
    let scroller = heading;
    while (scroller && !/auto|scroll/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement;
    scroller.scrollTop += heading.getBoundingClientRect().top - scroller.getBoundingClientRect().top - offset;
  }, offset);
  await page.mouse.move(1, 1);
  await page.waitForTimeout(600);
}

async function commitAll(page) {
  await page.locator('.go-main').click();
  await page.getByRole('region', { name: 'Last commit' }).getByText('Drafted by Claude Code').waitFor({ timeout: 15_000 });
  await settle(page);
}

async function openSwitcher(page) {
  await page.keyboard.press('Control+p');
  await page.getByRole('combobox', { name: 'Search all checkouts' }).waitFor();
  await page.waitForTimeout(400);
}

async function openPrompt(page) {
  await writeNotes(page);
  await page.getByRole('button', { name: 'Preview prompt' }).click();
  await page.getByRole('dialog', { name: /^Prompt to copy/ }).waitFor();
  await page.waitForTimeout(400);
}

/**
 * One entry per image, each the whole window at the size given, saved at twice that size plus a
 * copy at `small` pixels wide for 1x screens. The feature images use the app's narrow layout at
 * the width the page shows them, so their text stays readable without zooming. Names ending in
 * -phone are the same moments at a phone's width.
 */
const SHOTS = [
  // The hero: the default review at the app's own window size.
  { name: 'review', small: 1200, run: (page, theme) => open(page, theme, 1200, 750) },
  { name: 'review-phone', run: (page, theme) => open(page, theme, 420, 440) },
  // The checkout switcher: every checkout with its folder, what is left to review, and the tool that made it.
  ...[['find', 490, 420], ['find-phone', 420, 440]].map(([name, width, height]) => ({
    name,
    small: width === 420 ? undefined : width,
    async run(page, theme) {
      await open(page, theme, width, height);
      await openSwitcher(page);
    },
  })),
  // Two line notes gathered into the one prompt to paste back.
  ...[['prompt', 686, 420], ['prompt-phone', 420, 440]].map(([name, width, height]) => ({
    name,
    small: width === 420 ? undefined : width,
    async run(page, theme) {
      await open(page, theme, width, height);
      await openPrompt(page);
    },
  })),
  // One click: the configured writer drafted the message and the app committed.
  ...[['commit', 686, 420], ['commit-phone', 420, 440]].map(([name, width, height]) => ({
    name,
    small: width === 420 ? undefined : width,
    async run(page, theme) {
      await open(page, theme, width, height);
      await commitAll(page);
    },
  })),
  // Free up space with merged worktrees selected. The offset clears the selection bar, which wraps on a phone.
  ...[['cleanup', 490, 420, 84], ['cleanup-phone', 420, 440, 132]].map(([name, width, height, offset]) => ({
    name,
    small: width === 420 ? undefined : width,
    async run(page, theme) {
      await open(page, theme, width, height);
      await selectCleanup(page, offset);
    },
  })),
];

async function encode(encoder, png, width) {
  // Edge encodes WebP itself, so the script needs no image library.
  return encoder.evaluate(async ({ data, width, quality }) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const scale = width ? width / image.naturalWidth : 1;
    const canvas = new OffscreenCanvas(Math.round(image.naturalWidth * scale), Math.round(image.naturalHeight * scale));
    const context = canvas.getContext('2d');
    context.imageSmoothingQuality = 'high';
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const blob = await canvas.convertToBlob({ type: 'image/webp', quality });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    let binary = '';
    for (let index = 0; index < bytes.length; index += 0x8000) binary += String.fromCharCode(...bytes.subarray(index, index + 0x8000));
    return { base64: btoa(binary), width: canvas.width, height: canvas.height };
  }, { data: png.toString('base64'), width, quality: QUALITY });
}

async function main() {
  const only = process.argv.slice(2);
  const server = spawn(process.execPath, [join(root, 'scripts', 'site.mjs'), 'serve', '--built'], {
    cwd: root,
    env: { ...process.env, PORT: String(PORT) },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  await new Promise((ready, failed) => {
    server.stdout.once('data', ready);
    server.once('exit', (code) => failed(new Error(`The preview server stopped with code ${code}.`)));
  });

  let browser;
  try {
    browser = await chromium.launch({ channel: 'msedge' });
    mkdirSync(outDir, { recursive: true });
    const encoder = await browser.newPage();
    for (const shot of SHOTS) {
      if (only.length && !only.includes(shot.name)) continue;
      for (const theme of THEMES) {
        const context = await browser.newContext({ deviceScaleFactor: 2, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await context.newPage();
        const problems = [];
        page.on('pageerror', (error) => problems.push(String(error)));
        page.on('console', (message) => { if (message.type() === 'error') problems.push(message.text()); });
        await shot.run(page, theme);
        if (await page.getByText('Checking your folders').count()) problems.push('Recent work was still loading.');
        const png = await page.screenshot({ animations: 'disabled' });
        await context.close();
        if (problems.length) throw new Error(`${shot.name} (${theme}) logged errors:\n${problems.join('\n')}`);
        for (const width of shot.small ? [null, shot.small] : [null]) {
          const image = await encode(encoder, png, width);
          const file = `${shot.name}-${theme}${width ? `-${width}` : ''}.webp`;
          writeFileSync(join(outDir, file), Buffer.from(image.base64, 'base64'));
          console.log(`${file}  ${image.width}x${image.height}  ${Math.round(image.base64.length * 0.75 / 1024)} kB`);
        }
      }
    }
  } finally {
    await browser?.close();
    server.kill();
  }
}

await main();
