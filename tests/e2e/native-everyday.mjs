// Everyday Git in the real app: branches, discard, set aside, merging, a
// conflict, undo and revert on disposable repositories. No network, agent or
// signed-in account.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { expect } from '@playwright/test';
import { git, put, temp } from '../fixtures/common.mjs';

const lines = (changes = {}) => Array.from({ length: 12 }, (_, at) => changes[at + 1] ?? `export const line${at + 1} = ${at + 1};`).join('\n') + '\n';

export function everydayFixture() {
  const world = fs.mkdtempSync(path.join(temp(), 'getcontext-everyday-'));
  const root = path.join(world, 'projects');
  const fakeHome = path.join(world, 'home');
  const repo = path.join(root, 'storefront');
  const remote = path.join(world, 'storefront.git');
  const run = (cwd, ...args) => git(world, cwd, args).stdout.trim();
  const commit = (message) => { run(repo, 'add', '-A'); git(world, repo, ['commit', '-m', message], { date: '2001-01-01T12:00:00Z' }); };
  fs.mkdirSync(path.join(world, 'git-control', 'empty'), { recursive: true });
  fs.mkdirSync(path.join(repo, 'src'), { recursive: true });
  fs.mkdirSync(fakeHome, { recursive: true });
  run(repo, 'init', '-b', 'main');
  run(repo, 'config', 'user.name', 'Test fixture');
  run(repo, 'config', 'user.email', 'everyday@example.invalid');
  // The machine's own hooks and settings stay out of the fixture.
  run(repo, 'config', 'core.hooksPath', path.join(world, 'no-hooks'));
  run(repo, 'config', 'core.autocrlf', 'false');
  put(world, path.join(repo, 'src', 'cart.ts'), lines());
  put(world, path.join(repo, 'src', 'menu.ts'), lines());
  commit('Base');
  run(world, 'init', '--bare', '-b', 'main', remote);
  run(repo, 'remote', 'add', 'origin', remote);
  run(repo, 'push', '-u', 'origin', 'main');
  put(world, path.join(repo, 'src', 'cart.ts'), lines({ 2: 'export const line2 = 22;' }));
  put(world, path.join(repo, 'notes.log'), 'scratch\n');
  return { world, root, fakeHome, repo, remote, run, dispose() {
    assert.equal(fs.realpathSync(world), world);
    assert.equal(path.dirname(world), temp());
    assert(path.basename(world).startsWith('getcontext-everyday-'));
    fs.rmSync(world, { recursive: true, maxRetries: 4 });
  } };
}

export async function checkEveryday(page, ipc, fixture, summary) {
  const wait = { timeout: 30_000 };
  const { world, repo, remote, run } = fixture;
  const cart = path.join(repo, 'src', 'cart.ts');
  const at = (name) => run(repo, 'rev-parse', name);
  const current = () => run(repo, 'branch', '--show-current');
  const edited = lines({ 2: 'export const line2 = 22;' });
  const shown = page.getByRole('dialog').filter({ visible: true });
  const notices = page.locator('.notice:not(.clone-notice)');
  const trigger = page.locator('.branch-trigger');
  const review = page.getByRole('tab', { name: /^Review/ });
  const command = async (name) => {
    await page.keyboard.press('Control+k');
    await expect(shown).toBeVisible(wait);
    await page.keyboard.type(name);
    // It shows once the last write is read back.
    await expect(shown).toContainText(new RegExp(name + "(…|$)"), wait);
    await page.keyboard.press('Enter');
  };
  const fileMenu = async (name, entry) => {
    await page.getByRole('region', { name, exact: true }).first().locator('.file').click({ button: 'right', position: { x: 200, y: 10 }, ...wait });
    await page.getByRole('button', { name: entry, exact: true }).click(wait);
  };
  const commitAll = async (message) => {
    await page.getByRole('button', { name: /^Commit (all )?\d+ files?$/ }).click(wait);
    const form = page.getByRole('dialog', { name: 'Commit changes' });
    await form.getByLabel('Summary').fill(message, wait);
    await form.getByRole('button', { name: /^Commit \d+ files?$/ }).click(wait);
    await expect.poll(() => run(repo, 'log', '-1', '--format=%s'), wait).toBe(message);
    await expect(form).toBeHidden(wait);
  };

  await expect(page.getByRole('button', { name: 'Add folder', exact: true })).toBeVisible(wait);
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('set_preference', { preference: 'aiDrafts', value: 'off' }));
  const root = await ipc('addRoot', fixture.root);
  assert((await ipc('scan', root.id)).result.complete);
  await page.reload(wait);
  await page.locator('.side').getByRole('button', { name: /^Uncommitted/ }).click(wait);
  await page.locator('.side .work').first().click(wait);
  await expect(trigger).toContainText('main', wait);

  // Create a branch from what was typed. The changes come along.
  await trigger.click(wait);
  await page.keyboard.type('fix the cart');
  await page.keyboard.press('Enter');
  await expect(trigger).toContainText('fix-the-cart', wait);
  await expect.poll(current, wait).toBe('fix-the-cart');
  assert.match(run(repo, 'status', '--porcelain'), /M src\/cart\.ts\n\?\? notes\.log/);
  summary.branchCreated = true;

  // Ignore a new file, then discard an edit and take it back.
  await fileMenu('notes.log', 'Ignore this file');
  await expect.poll(() => run(repo, 'status', '--porcelain'), wait).toMatch(/\?\? \.gitignore/);
  assert.equal(fs.readFileSync(path.join(repo, '.gitignore'), 'utf8').trim(), '/notes.log');
  await fileMenu('src/cart.ts', 'Discard changes');
  await expect(notices.last()).toContainText('Recycle Bin', wait);
  assert.equal(fs.readFileSync(cart, 'utf8'), lines());
  await notices.last().getByRole('button', { name: 'Undo' }).click(wait);
  await expect.poll(() => fs.readFileSync(cart, 'utf8'), wait).toBe(edited);
  summary.discardUndone = true;

  // Set everything aside and bring it back.
  await command('Set changes aside');
  await expect(shown).toContainText('Git calls this a stash', wait);
  await page.keyboard.press('Enter');
  await expect(page.locator('.set-aside')).toBeVisible(wait);
  // The new .gitignore was set aside too, so its file shows again.
  assert.equal(run(repo, 'status', '--porcelain'), '?? notes.log');
  assert.equal(run(repo, 'stash', 'list').split('\n').length, 1);
  await page.locator('.set-aside').getByRole('button', { name: 'Restore' }).click(wait);
  await expect(page.locator('.set-aside')).toHaveCount(0, wait);
  await expect.poll(() => fs.readFileSync(cart, 'utf8'), wait).toBe(edited);
  assert.equal(run(repo, 'stash', 'list'), '');
  summary.setAsideRestored = true;

  // Undo the last commit from History. Its message returns to the form.
  await commitAll('Correct the cart');
  const base = at('main');
  await page.getByRole('tab', { name: 'History' }).click(wait);
  await page.locator('.commit-row').first().click({ button: 'right', ...wait });
  await page.getByRole('button', { name: /^Undo last commit/ }).click(wait);
  await expect.poll(() => at('HEAD'), wait).toBe(base);
  assert.equal(fs.readFileSync(cart, 'utf8'), edited);
  await review.click(wait);
  await page.getByRole('button', { name: /^Commit (all )?\d+ files?$/ }).click(wait);
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  await expect(form.getByLabel('Summary')).toHaveValue('Correct the cart', wait);
  await form.getByRole('button', { name: /^Commit \d+ files?$/ }).click(wait);
  await expect.poll(() => at('HEAD'), wait).not.toBe(base);
  await expect(form).toBeHidden(wait);
  summary.lastCommitUndone = true;

  // Merge into main, which no folder has open now. Nothing is pushed.
  await command('Merge into main');
  await expect(shown.getByRole('heading')).toHaveText('Merge fix-the-cart into main', wait);
  await shown.getByRole('button', { name: 'Merge', exact: true }).click(wait);
  await expect(notices.last()).toContainText('Merged fix-the-cart into main', wait);
  assert.equal(run(repo, 'show', 'main:src/cart.ts') + '\n', edited);
  assert.equal(run(remote, 'rev-parse', 'main'), base);
  assert.equal(current(), 'fix-the-cart');
  summary.mergedIntoBase = true;

  // A conflict between two branches is predicted, started, settled and finished.
  run(repo, 'branch', 'other', base);
  const tree = path.join(world, 'other');
  run(repo, 'worktree', 'add', tree, 'other');
  put(world, path.join(tree, 'src', 'cart.ts'), lines({ 2: 'export const line2 = 222;' }));
  run(tree, 'commit', '-am', 'Another cart');
  run(repo, 'worktree', 'remove', tree);
  const before = at('HEAD');
  const start = async () => {
    await trigger.click(wait);
    await page.locator('[data-branch="other"]').click({ button: 'right', ...wait });
    await page.getByRole('button', { name: 'Merge into fix-the-cart…' }).click(wait);
    await expect(shown).toContainText('src/cart.ts', wait);
    assert.equal(at('HEAD'), before);
    await shown.getByRole('button', { name: 'Start anyway' }).click(wait);
    await expect(page.getByRole('region', { name: /^Merging/ })).toContainText('src/cart.ts', wait);
  };
  await start();
  const panel = page.getByRole('region', { name: /^Merging/ });
  await panel.getByRole('button', { name: 'Abort merge…' }).click(wait);
  await shown.getByRole('button', { name: 'Abort', exact: true }).click(wait);
  await expect(panel).toHaveCount(0, wait);
  assert.equal(at('HEAD'), before);
  assert.equal(run(repo, 'status', '--porcelain'), '');
  await start();
  await panel.getByRole('button', { name: 'Choices for src/cart.ts' }).click(wait);
  await page.getByRole('button', { name: 'Use the version from other' }).click(wait);
  await page.getByRole('button', { name: 'Finish merge' }).click(wait);
  await expect(panel).toHaveCount(0, wait);
  assert.equal(run(repo, 'rev-list', '--parents', '-1', 'HEAD').split(' ').length, 3);
  assert.match(run(repo, 'show', 'HEAD:src/cart.ts'), /line2 = 222/);
  summary.conflictFinished = true;

  // Revert a commit, switch back and delete the merged branch.
  await page.getByRole('tab', { name: 'History' }).click(wait);
  await page.getByRole('searchbox', { name: 'Search commits' }).fill('Correct the cart', wait);
  const found = page.locator('.commit-row');
  await expect(found).toHaveCount(1, wait);
  await page.getByRole('searchbox', { name: 'Search commits' }).fill('', wait);
  await expect(found.nth(1)).toBeVisible(wait);
  await trigger.click(wait);
  await page.locator('[data-branch="main"]').getByRole('button').first().click(wait);
  await expect.poll(current, wait).toBe('main');
  const merged = at('HEAD');
  await expect(found.first()).toContainText('Correct the cart', wait);
  await found.first().click({ button: 'right', ...wait });
  await page.getByRole('button', { name: /^Revert this commit/ }).click(wait);
  await expect.poll(() => run(repo, 'rev-parse', 'HEAD^'), wait).toBe(merged);
  assert.equal(run(repo, 'show', 'HEAD:src/cart.ts') + '\n', lines());
  summary.reverted = true;

  await trigger.click(wait);
  await page.locator('[data-branch="other"]').click({ button: 'right', ...wait });
  await page.getByRole('button', { name: 'Delete…' }).click(wait);
  const lost = page.getByRole('dialog', { name: 'Delete other?' });
  const tip = at('other');
  await expect(lost.or(notices.filter({ hasText: 'Deleted other' })).first()).toBeVisible(wait);
  if (await lost.isVisible()) await lost.getByRole('button', { name: 'Delete branch' }).click(wait);
  await expect.poll(() => run(repo, 'branch', '--list', 'other'), wait).toBe('');
  await notices.filter({ hasText: 'Deleted other' }).getByRole('button', { name: 'Undo' }).click(wait);
  await expect.poll(() => run(repo, 'branch', '--list', 'other', '--format=%(objectname)'), wait).toBe(tip);
  summary.branchRestored = true;

  // Push publishes the two local commits to the disposable remote.
  await review.click(wait);
  await page.getByRole('button', { name: /^Push \d+/ }).first().click(wait);
  await expect.poll(() => run(remote, 'rev-parse', 'main'), wait).toBe(at('HEAD'));
  assert.deepEqual(fs.readdirSync(path.join(repo, '.git')).filter((name) => name.endsWith('.lock')), []);
  assert.equal(run(repo, 'fsck', '--strict', '--no-dangling'), '');
  summary.pushed = true;
}
