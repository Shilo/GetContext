import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const { chromium } = process.env.PLAYWRIGHT_CORE
  ? await import(pathToFileURL(resolve(process.env.PLAYWRIGHT_CORE, 'index.mjs')))
  : await import('playwright-core');
const file = new URL('../mockup.html', import.meta.url);
const out = new URL('../screenshots/simplicity-review/', import.meta.url);
await mkdir(out, { recursive: true });
const browser = await chromium.launch({ channel: 'msedge' });
const errors = [];
const shots = [];
const verify = (ok, message) => assert.ok(ok, message);

try {
  const page = await browser.newPage({ colorScheme: 'dark', viewport: { width: 1440, height: 860 } });
  page.setDefaultTimeout(7000);
  page.on('pageerror', error => errors.push(error.message));
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  const action = (name, extra = '') => page.locator(`[data-act="${name}"]${extra}`);
  const command = async (query, label) => {
    await page.keyboard.press('Control+k');
    await page.locator('#pq').fill(query);
    await page.locator('.pr').filter({ hasText: label }).first().click();
  };
  const focus = () => page.evaluate(() => document.activeElement.dataset.act || document.activeElement.id);
  const checkout = () => page.evaluate(() => S.scope.wt);
  const shot = async name => {
    await page.screenshot({ path: fileURLToPath(new URL(name + '.png', out)), animations: 'disabled' });
    shots.push(name);
  };
  await page.goto(file.href);
  await page.evaluate(() => document.fonts.ready);
  await page.mouse.move(0, 0);

  for (const [width, height, theme, colorblind] of [[1440, 860, 'dark', false], [900, 720, 'light', false], [720, 720, 'dark', true]]) {
    await page.setViewportSize({ width, height });
    if (theme !== await page.evaluate(() => S.theme)) await command(theme + ' theme', 'Switch to');
    if (colorblind) await command('colorblind-safe', 'Colorblind-safe');
    const layout = await page.evaluate(() => ({
      width: document.documentElement.scrollWidth,
      controls: [...document.querySelectorAll('.checkout-head button, .sidebar button, .tabs button, .commit-foot button')]
        .map(el => el.getAttribute('aria-label') || el.textContent.replace(/\s+/g, ' ').trim()),
      badges: document.querySelectorAll('.sidebar .dot, .checkout-head .tool, .tabs .c, .checkout-head .changing').length,
      unified: !S.split && !!document.querySelector('.dl.a') && !document.querySelector('.sl'),
      revealedFileActions: [...document.querySelectorAll('.diff-scroll .viewed')].filter(el => getComputedStyle(el).opacity !== '0').length,
      detailWidth: Math.round(document.querySelector('.detail').getBoundingClientRect().width),
      selectedFile: document.querySelector('.frow[aria-current=true]').title,
    }));
    assert.equal(layout.width, width, 'shell fits the viewport');
    assert.equal(layout.controls.length + layout.badges, 12);
    assert.equal(layout.revealedFileActions, 0);
    assert.equal(layout.selectedFile, 'src/routes/+layout.svelte');
    assert.ok(layout.unified && layout.detailWidth > 400);
    console.log(`${width}×${height} ${theme}${colorblind ? ' with colorblind diff' : ''}: ${layout.controls.length} controls, ${layout.badges} standalone badges; ${layout.detailWidth}px diff`);
    if (width === 1440) console.log(layout.controls.join(' | '));
    await shot(`changes-${width}-${colorblind ? 'colorblind' : theme}`);
  }

  await page.setViewportSize({ width: 1440, height: 860 });
  await action('picker').focus();
  await page.keyboard.press('Enter');
  assert.equal(await focus(), 'checkout-search');
  await page.keyboard.press('Shift+Tab');
  assert.equal(await focus(), 'browseRepos');
  await page.keyboard.press('Shift+Tab');
  assert.equal(await focus(), 'pickCheckout', 'focus wraps at the first control');
  await page.keyboard.press('Escape');
  assert.equal(await focus(), 'picker');
  assert.equal(await checkout(), 'web-t3');

  await action('picker').click();
  await action('browseRepos').click();
  await shot('browse-repositories-1440');
  await action('pickRepo', '[data-id="web-app-mirror"]').click();
  assert.equal(await checkout(), 'web-t3', 'browsing must preserve the active checkout');
  await action('pickCheckout', '[data-id="web-t3-mirror"]').click();
  assert.equal(await checkout(), 'web-t3-mirror');
  await action('railProject').click();
  assert.equal(await checkout(), 'web-t3', 'project shortcut restores the reviewed T3 checkout');

  await action('picker').click();
  await action('pickCheckout', '[data-id="web-missing"]').click();
  verify(await page.getByRole('alert').isVisible(), 'missing checkout is explained');
  assert.equal(await checkout(), 'web-t3');
  const query = page.getByRole('textbox', { name: 'Search all checkouts' });
  await query.fill('web-app nav-polish');
  assert.equal(await action('pickCheckout').count(), 2, 'duplicate labels have separate results');
  await shot('duplicate-checkouts-1440');
  await query.fill('D:\\Work\\agent-worktrees\\web-app\\nav-polish');
  assert.equal(await action('pickCheckout').count(), 1, 'absolute path lookup');
  await query.fill('d43fd2b');
  assert.equal(await action('pickCheckout').count(), 1, 'detached SHA lookup');
  await page.keyboard.press('ArrowDown');
  assert.equal(await focus(), 'pickCheckout');
  await page.keyboard.press('Enter');
  assert.equal(await checkout(), 'web-detached');
  assert.equal(await action('push').count(), 0);
  assert.equal(await action('aiCommit').count(), 0);
  await page.evaluate(() => { WT[S.lastReviewed['web-app']].missing = true; });
  await action('railProject').click();
  verify(await page.getByRole('alert').isVisible(), 'missing saved checkout discloses recovery');
  assert.equal(await checkout(), 'web-detached');
  await page.keyboard.press('Escape');
  assert.equal(await focus(), 'railProject');
  await page.evaluate(() => { WT['web-t3'].missing = false; });
  await action('picker').click();
  await action('pickCheckout', '[data-id="web-t3"]').click();

  await action('menu', '[data-menu="open"]').click();
  await shot('open-in-1440');
  await page.getByRole('button', { name: 'T3 Code Copy checkout path' }).click();
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), await page.evaluate(() => curWt().path));
  await page.locator('.toast').waitFor({ state: 'hidden' });

  await action('aiCommit').click();
  assert.equal(await focus(), 'cancelCommit');
  await shot('commit-progress-1440');
  await page.keyboard.press('Enter');
  assert.equal(await focus(), 'aiCommit');
  assert.equal(await action('undo').count(), 0, 'cancelling leaves changes intact');
  await action('aiCommit').click();
  await action('editCommit').waitFor();
  assert.equal(await page.evaluate(() => S.tab), 'history');
  await shot('commit-result-1440');
  await action('editCommit').click();
  await page.locator('#ctitle').fill('Refine navigation layout');
  await page.getByRole('button', { name: 'Save message' }).click();
  assert.match(await page.locator('.detail h1').textContent(), /Refine navigation layout/);
  await action('undo').click();
  assert.equal(await action('selFile').count(), 3);
  await command('choose files', 'Choose files to commit');
  await page.getByRole('checkbox', { name: 'Include src/routes/+layout.svelte' }).click();
  assert.match(await action('aiCommit').textContent(), /Commit 2 files/);
  await command('write commit', 'Write commit message');
  assert.equal(await focus(), 'ctitle');
  await page.locator('#ctitle').fill('Commit selected files manually');
  await page.keyboard.press('Control+Enter');
  assert.equal(await action('selFile').count(), 1);
  await action('undo').click();
  await command('compare branch', 'Compare branch with main');
  assert.equal(await action('aiCommit').count(), 0, 'branch comparison stays read-only');
  await action('dscope').click();
  await action('tab', '[data-tab="files"]').click();
  verify(await page.locator('.viewer .code').first().isVisible(), 'Files opens a file viewer');
  await action('new').click();
  verify(await page.locator('.lgroup').filter({ hasText: 'Current changes' }).isVisible(), 'What’s new stays available');

  await command('free up space', 'Free up space');
  await page.getByRole('button', { name: 'Review rebuildable files' }).waitFor({ timeout: 15000 });
  await page.getByText('Scan complete', { exact: true }).waitFor({ timeout: 15000 });
  for (const label of ['Finished worktrees', 'Leftover folders', 'Review worktrees', 'Kept']) {
    verify(await page.getByRole('button', { name: new RegExp('^' + label) }).isEnabled(), label + ' disclosure available');
  }
  await shot('cleanup-overview-1440');
  await page.getByRole('button', { name: 'Review rebuildable files' }).click();
  await page.getByRole('button', { name: 'Review removal…' }).click();
  assert.equal(await focus(), 'clCancel');
  await page.locator('.cl-exact summary').click();
  verify(await page.locator('.cl-exact li').count() > 1, 'confirmation lists exact scope');
  await shot('cleanup-confirm-1440');
  await action('clConfirm').click();
  await page.getByText(/activity detected just before removal/).waitFor({ timeout: 20000 });
  await shot('cleanup-partial-1440');
  assert.deepEqual(errors, []);
  console.log(`Passed mouse and keyboard checkout, T3 clipboard, commit, review, and cleanup checks. Captured ${shots.length} screenshots.`);
} finally {
  await browser.close();
}
