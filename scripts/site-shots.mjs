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
// The demo dates its sample history from the clock. Holding the clock still gives every capture,
// in both themes, the same dates and the same commit ID.
const CAPTURE_TIME = new Date('2026-12-14T18:30:00Z');

/** Waits until every diff in view has its syntax colors, which arrive after its text. On a busy PC that takes seconds. */
async function colored(page) {
  await page.waitForFunction(() => [...document.querySelectorAll('diffs-container')].filter((diff) => {
    const { top, bottom } = diff.getBoundingClientRect();
    return bottom > 100 && top < innerHeight;
  }).every((diff) => diff.shadowRoot.querySelector('[data-line] span[style*="--diffs-token"]')), null, { timeout: 30_000 });
}

/** Waits until the first diff has painted and the pointer rests where it lights up nothing. */
async function settle(page) {
  await page.waitForFunction(() => document.querySelector('.viewport:not(.waiting)') !== null, null, { timeout: 30_000 });
  await page.mouse.move(1, 1);
  await page.waitForTimeout(1200);
  await colored(page);
}

/** Lets a change finish drawing, with the pointer where it lights up nothing. */
async function rest(page) {
  await page.mouse.move(1, 1);
  await page.waitForTimeout(700);
  await colored(page);
}

async function open(page, theme, width, height) {
  await page.setViewportSize({ width, height });
  await page.clock.setFixedTime(CAPTURE_TIME);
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
  await pane.getByText('Remove worktrees', { exact: true }).evaluate((heading, offset) => {
    let scroller = heading;
    while (scroller && !/auto|scroll/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement;
    scroller.scrollTop += heading.getBoundingClientRect().top - scroller.getBoundingClientRect().top - offset;
  }, offset);
  await page.mouse.move(1, 1);
  await page.waitForTimeout(600);
}

/** The element's box as a clip rectangle, in whole CSS pixels. */
async function boxOf(locator) {
  const box = await locator.boundingBox();
  return { x: Math.round(box.x), y: Math.round(box.y), width: Math.round(box.width), height: Math.round(box.height) };
}

/** Recent work on one of its two tabs, cropped to the list. Both tabs get the longer list's height. */
async function workList(page, tab) {
  // Beside a review the open folder lists its files, which the hero shows. This one is about the folders.
  await page.getByRole('tab', { name: 'History' }).click();
  const side = page.getByRole('complementary', { name: 'Recent work' });
  const tabs = side.locator('.work-filters button');
  let bottom = 0;
  for (const index of [1 - tab, tab]) {
    await tabs.nth(index).click();
    await rest(page);
    const last = await boxOf(side.locator('.work-list .work').last());
    bottom = Math.max(bottom, last.y + last.height);
  }
  const box = await boxOf(side);
  return { x: box.x, y: box.y, width: box.width, height: bottom + 14 - box.y };
}

/** The same list as a narrow window shows it: opened from the rail, over the review. */
async function workListNarrow(page) {
  await page.getByRole('button', { name: /^Show recent work/ }).click();
  const list = page.getByRole('dialog', { name: 'Recent work' }).or(page.locator('.work-pop[aria-label="Recent work"]')).first();
  await list.getByText('design-tokens').waitFor();
  await page.mouse.move(1, 1);
  await page.waitForTimeout(400);
  // The list ends above its search row, a keyboard shortcut the page has no use for.
  const box = await boxOf(list);
  const search = await boxOf(list.getByRole('button', { name: /^Search all repositories/ }));
  return { ...box, height: search.y - box.y };
}

/** A reviewed file the agent edited again, showing only what is new since that review. */
async function changedFile(page) {
  const file = page.locator('.page-scroll section.filewrap', { has: page.locator('em.changed') }).first();
  await file.evaluate((element) => element.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(600);
  await file.getByRole('button', { name: /only what is new|only new/i }).click();
  await file.getByText('Only what changed since you reviewed this file.').waitFor();
  // The shorter diff is drawn a moment later. Scroll only once the file has stopped changing height.
  let height = -1;
  for (let same = 0; same < 3; ) {
    await page.waitForTimeout(300);
    const now = (await boxOf(file)).height;
    same = now === height ? same + 1 : 0;
    height = now;
  }
  // The file's heading sticks under the page's bars. Bring the file's own top to just below that
  // spot, so the heading rests in its place with the note and the diff under it.
  await file.evaluate((element) => {
    const scroller = document.querySelector('.page-scroll');
    element.scrollIntoView({ block: 'start' });
    scroller.scrollTop += 40; // Far enough for the heading to be stuck.
    const stuck = element.querySelector('em.changed').parentElement.getBoundingClientRect().top;
    scroller.scrollTop -= stuck - element.getBoundingClientRect().top + 6;
  });
  await rest(page);
  return boxOf(file);
}

/** Two line notes gathered into the one prompt to paste back. */
async function prompt(page) {
  await writeNotes(page);
  await page.getByRole('button', { name: 'Preview prompt' }).click();
  const dialog = page.getByRole('dialog', { name: /^Prompt to copy/ });
  await dialog.waitFor();
  await page.waitForTimeout(400);
  return boxOf(dialog);
}

/** Review, then one click: the configured writer drafted the message and the app committed. */
async function committed(page, shown) {
  const marks = page.getByRole('button', { name: /^Mark .+ reviewed$/ });
  for (let remaining = await marks.count(); remaining > 0; remaining = await marks.count()) {
    await marks.first().click();
    await page.waitForTimeout(200);
  }
  await page.locator('.go-main').click();
  const notice = page.getByRole('region', { name: 'Last commit' });
  await notice.getByText('Drafted by Claude Code').waitFor({ timeout: 15_000 });
  await rest(page);
  // The notice floats at the bottom of the window, over the list of commits. Shorten the window so
  // it sits right under the first `shown` commits. The older commits end up behind the notice with
  // only their ends showing on either side of it, so they are hidden for the picture.
  const size = page.viewportSize();
  const left = (await boxOf(page.locator('.page-scroll'))).x; // Past the rail of page buttons.
  const noticeBox = await boxOf(notice);
  const below = Math.max(size.height - (noticeBox.y + noticeBox.height), 8);
  const rows = await page.locator('.page-scroll button[aria-expanded]').evaluateAll((list, shown) => list.map((toggle, index) => {
    let row = toggle;
    while (row.parentElement && row.getBoundingClientRect().height < 36) row = row.parentElement;
    if (index >= shown) row.style.visibility = 'hidden';
    return Math.round(row.getBoundingClientRect().bottom);
  }), shown);
  if (rows.length < shown) throw new Error('The commit capture found too few commits.');
  const end = rows[shown - 1] + 8 + noticeBox.height + 8;
  await page.setViewportSize({ width: size.width, height: end - 8 + below });
  await rest(page);
  return { x: left, y: 0, width: size.width - left, height: end };
}

/** Free up space with merged worktrees selected, from the selection bar to the end of that group. */
async function cleanup(page, offset) {
  await selectCleanup(page, offset);
  const pane = await boxOf(page.getByRole('region', { name: 'Free up space' }));
  const group = await boxOf(page.locator('section.action', { has: page.getByRole('heading', { name: 'Remove worktrees' }) }));
  return { x: pane.x, y: pane.y, width: pane.width, height: group.y + group.height + 16 - pane.y };
}

/**
 * One entry per image, saved at twice its size on the page plus a copy at `small` pixels wide for
 * 1x screens. `run` drives the demo and returns the part of the window to keep, or nothing for the
 * whole window. The feature images use the app's narrow layout, so their text reads without
 * zooming. Names ending in -phone are the same moments at a phone's width.
 */
const SHOTS = [
  // The hero: the default review at three window sizes.
  { name: 'review', small: 1200, run: (page, theme) => open(page, theme, 1200, 680) },
  { name: 'review-tablet', run: (page, theme) => open(page, theme, 760, 480) },
  { name: 'review-phone', run: (page, theme) => open(page, theme, 420, 440) },
  ...[
    ['work-review', 1200, (page) => workList(page, 0), 680],
    ['work-uncommitted', 1200, (page) => workList(page, 1), 680],
    ['marks', 686, changedFile],
    ['prompt', 686, prompt],
    ['commit', 686, (page) => committed(page, 2)],
    ['cleanup', 560, (page) => cleanup(page, 84)],
    ['work-phone', 420, workListNarrow],
    ['marks-phone', 420, changedFile, 680], // Wrapped lines make the file taller than the window.
    ['prompt-phone', 420, prompt, 720], // Tall enough for the dialog to show the whole prompt.
    ['commit-phone', 420, (page) => committed(page, 1)],
    ['cleanup-phone', 420, (page) => cleanup(page, 132)], // The selection bar takes two rows here.
  ].map(([name, width, moment, height = 560]) => ({
    name,
    half: width !== 420,
    async run(page, theme) {
      await open(page, theme, width, height);
      return moment(page);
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
      // Take both themes before writing either, so a failed check leaves the old pair in place.
      const taken = [];
      for (const theme of THEMES) {
        const context = await browser.newContext({ deviceScaleFactor: 2, colorScheme: theme, reducedMotion: 'reduce' });
        const page = await context.newPage();
        const problems = [];
        page.on('pageerror', (error) => problems.push(String(error)));
        page.on('console', (message) => { if (message.type() === 'error') problems.push(message.text()); });
        const clip = await shot.run(page, theme);
        const view = page.viewportSize();
        if (clip && (clip.x + clip.width > view.width || clip.y + clip.height > view.height)) problems.push('The crop runs past the window.');
        if (clip && taken.length && (clip.width !== taken[0].clip.width || clip.height !== taken[0].clip.height)) problems.push('The crop is a different size in each theme.');
        if (await page.getByText('Checking your folders').count()) problems.push('Recent work was still loading.');
        const png = await page.screenshot({ clip: clip ?? undefined, animations: 'disabled' });
        await context.close();
        if (problems.length) throw new Error(`${shot.name} (${theme}) has problems:\n${problems.join('\n')}`);
        taken.push({ theme, clip, png });
      }
      for (const { theme, clip, png } of taken) {
        const small = shot.small ?? (shot.half ? clip.width : null);
        for (const width of small ? [null, small] : [null]) {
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
