// Focused WebView2 acceptance. No remote, external credentials, agent or clipboard.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { expect } from '@playwright/test';
import { parallelEdits, checkParallel } from './worktree-scale.mjs';
import { initialFrontend } from './frontend-assets.mjs';
import { git, put, temp } from '../fixtures/common.mjs';

export function reviewFixture() {
  const world = fs.mkdtempSync(path.join(temp(), 'getcontext-review-'));
  const root = path.join(world, 'projects');
  const fakeHome = path.join(world, 'home');
  const repo = path.join(root, 'storefront');
  const other = path.join(root, 'billing');
  const linked = path.join(fakeHome, '.codex', 'worktrees', 'ab12', 'storefront');
  const run = (cwd, ...args) => git(world, cwd, args).stdout.trim();
  fs.mkdirSync(path.join(world, 'git-control', 'empty'), { recursive: true });
  for (const cwd of [repo, other]) {
    fs.mkdirSync(cwd, { recursive: true });
    run(cwd, 'init', '-b', 'main');
    run(cwd, 'config', 'user.name', 'Test fixture');
    run(cwd, 'config', 'user.email', 'review@example.invalid');
    put(world, path.join(cwd, 'layout.ts'), 'export const size = 10;\n');
    run(cwd, 'add', 'layout.ts');
    // Keep initial project history outside the first-run review window.
    git(world, cwd, ['commit', '-m', 'Base'], { date: '2001-01-01T12:00:00Z' });
  }
  run(repo, 'worktree', 'add', '--detach', linked, 'HEAD');
  const retry = path.join(linked, 'retry.ts');
  put(world, retry, 'export const retries = 3;\n');
  put(world, path.join(repo, 'layout.ts'), 'export const size = "intermediate";\n');
  run(repo, 'add', 'layout.ts');
  put(world, path.join(repo, 'layout.ts'), 'export const size = 24;\n');
  put(world, path.join(repo, 'other.txt'), 'Keep this local\n');
  put(world, path.join(other, 'package-lock.json'), '{}\n');
  const head = run(repo, 'rev-parse', 'HEAD');
  const fleet = process.env.GETCONTEXT_REVIEW_FLEET === '1' ? parallelEdits(world, root, fakeHome) : undefined;
  return { world, root, fakeHome, repo, linked, head, run, fleet, dispose() {
    assert.equal(fs.realpathSync(world), world);
    assert.equal(path.dirname(world), temp());
    assert(path.basename(world).startsWith('getcontext-review-'));
    for (const entry of fs.readdirSync(world, { recursive: true, withFileTypes: true })) {
      assert(!entry.isSymbolicLink(), 'Unexpected link in test data');
    }
    // Only the exact synthetic content created above may be discarded.
    for (const cwd of [repo, linked, other]) {
      assert.equal(run(cwd, 'stash', 'list'), '');
      assert.equal(run(cwd, 'rev-list', 'HEAD', '--not', '--branches', '--remotes'), '');
      const status = run(cwd, 'status', '--porcelain', '--ignored', '-uall');
      if (cwd === linked) assert.equal(status, '?? retry.ts');
      if (cwd === other) assert.equal(status, '?? package-lock.json');
      if (cwd === repo) assert.match(status, /^(MM layout\.ts\n)?\?\? other\.txt$/);
    }
    assert.equal(fs.readFileSync(retry, 'utf8'), 'export const retries = 3;\n');
    assert.equal(fs.readFileSync(path.join(repo, 'other.txt'), 'utf8'), 'Keep this local\n');
    assert.equal(fs.readFileSync(path.join(repo, 'layout.ts'), 'utf8'), 'export const size = 24;\n');
    assert.equal(fs.readFileSync(path.join(other, 'package-lock.json'), 'utf8'), '{}\n');
    fleet?.dispose();
    fs.unlinkSync(retry);
    run(repo, 'worktree', 'remove', linked);
    fs.rmSync(world, { recursive: true, maxRetries: 4 });
  } };
}

export async function checkReview(page, ipc, fixture, summary) {
  const wait = { timeout: 30000 };
  const { repo, run, head } = fixture;
  await expect(page.getByRole('button', { name: 'Add folder', exact: true })).toBeVisible(wait);
  const welcome = await initialFrontend(page);
  summary.welcomeGzipBytes = welcome.gzipBytes;
  summary.welcomeAssets = welcome.assets.map(asset => asset.asset);
  assert(!welcome.assets.some(({ asset }) => asset.includes('/viewer-')));
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('set_preference', { preference: 'aiDrafts', value: 'off' }));
  const started = performance.now();
  const root = await ipc('addRoot', fixture.root);
  const scan = await ipc('scan', root.id);
  assert(scan.result.complete);
  summary.repositories = scan.paths.length;
  assert.equal(summary.repositories, 2 + (fixture.fleet?.projects ?? 0));
  const repositories = await ipc('listRepositories');
  summary.linkedWorktrees = repositories.flatMap(r => r.checkouts.filter(item => !item.main)).length;
  assert.equal(summary.linkedWorktrees, 1 + (fixture.fleet?.trees.length ?? 0));
  await page.reload(wait);
  const side = page.locator('.side');
  await side.getByRole('button', { name: /^Uncommitted/ }).click(wait);
  if (fixture.fleet) await checkParallel(page, fixture.fleet, summary, started);
  else await expect(side.locator('.work')).toHaveCount(3, wait);
  await side.locator('.work').filter({ hasText: 'no branch' }).click(wait);
  await expect(page.getByRole('region', { name: 'retry.ts', exact: true })).toBeVisible(wait);
  await expect(page.locator('.commit-button')).toHaveCount(0, wait);
  await side.locator('.work').filter({ hasText: '2 uncommitted' }).click(wait);
  await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', new RegExp('storefront$'), wait);
  await expect(page.locator('.viewport:not(.waiting)').first()).toBeVisible(wait);
  const review = await initialFrontend(page);
  summary.reviewGzipBytes = review.gzipBytes;
  assert(review.assets.some(({ asset }) => asset.includes('/viewer-')));
  await expect(page.getByRole('button', { name: 'Check versions…' })).toBeVisible(wait);
  await page.getByRole('button', { name: 'Commit options', exact: true }).click(wait);
  await expect(page.getByRole('button', { name: /Choose which files/ })).toBeFocused(wait);
  await page.keyboard.press('Enter');
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  await expect(form).toContainText('storefront', wait);
  await expect(form.getByRole('checkbox', { checked: true })).toHaveCount(0, wait);
  await form.getByRole('checkbox', { name: 'layout.ts' }).check(wait);
  const patch = form.locator('.commit-review');
  await expect(patch).toContainText('intermediate', wait);
  await form.getByLabel('Version of layout.ts').selectOption('working', wait);
  await expect(patch).toContainText('size = 24', wait);
  await expect(patch).not.toContainText('intermediate', wait);
  await expect(patch).not.toContainText('Keep this local', wait);
  assert.equal(run(repo, 'rev-parse', 'HEAD'), head);
  await form.getByLabel('Summary').fill('Adjust layout size', wait);
  await form.getByRole('button', { name: 'Commit 1 file', exact: true }).click(wait);
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Adjust layout size', wait);
  assert.equal(run(repo, 'show', 'HEAD:layout.ts'), 'export const size = 24;');
  assert.equal(run(repo, 'status', '--porcelain'), '?? other.txt');
  await page.getByRole('tab', { name: 'History' }).click(wait);
  await expect(page.locator('.commit-row').first()).toContainText('Adjust layout size', wait);
  await page.getByRole('tab', { name: 'Browse repo', exact: true }).click(wait);
  await expect(page.getByRole('button', { name: 'layout.ts', exact: true })).toBeVisible(wait);
  summary.selectedCommit = true;

  // A generated-only checkout has no files to review. Its note must survive a fresh UI.
  const billing = repositories.find(r => r.name === 'billing').checkouts.find(c => c.main);
  await page.evaluate(checkoutId => window.__TAURI_INTERNALS__.invoke('add_review_note', {
    checkoutId, path: 'package-lock.json', side: 'additions', line: 1, text: 'Check this lockfile.', from: null,
  }), billing.id);
  await page.reload(wait);
  const pending = side.locator('.pending-list').getByRole('button', { name: /billing/ });
  await pending.click(wait);
  await expect(page.locator('.margin')).toContainText('Check this lockfile.', wait);
  await page.getByRole('button', { name: /Remove the note/ }).click(wait);
  await expect(pending).toHaveCount(0, wait);
  summary.pendingNoteRecovered = true;
  await checkReviewAll(page, fixture, summary);
}

/** Marks one folder, then all of them. Git sees nothing of it, a later edit comes back, and Undo returns the rest. */
async function checkReviewAll(page, { world, repo, linked, run, fleet }, summary) {
  // A busy PC takes minutes to read every folder of the fleet again.
  const wait = { timeout: 180000 };
  const side = page.locator('.side');
  const left = (count) => expect(side.getByRole('button', { name: `To review ${count}`, exact: true })).toBeVisible(wait);
  const states = () => [repo, linked].map((cwd) => run(cwd, 'status', '--porcelain', '--untracked-files=all') + run(cwd, 'rev-parse', 'HEAD'));
  await side.getByRole('button', { name: /^To review/ }).click(wait);
  // The commit made here, the detached worktree and the fleet. A lockfile alone is nothing to review.
  const folders = 2 + (fleet?.trees.length ?? 0);
  await left(folders);
  const before = states();
  const detached = side.locator('.work-item').filter({ hasText: 'no branch' });
  await detached.locator('.work').hover(wait);
  await detached.getByRole('button', { name: /^Mark .* reviewed/ }).click(wait);
  await left(folders - 1);
  const started = performance.now();
  await side.getByRole('button', { name: 'Reviewed all' }).click(wait);
  await left(0);
  summary.reviewAll = { folders: folders - 1, ms: Math.round(performance.now() - started) };
  const undo = page.locator('.notice').getByRole('button', { name: 'Undo' });
  await expect(undo).toBeVisible(wait);
  assert.deepEqual(states(), before);
  // Another edit brings its folder back.
  put(world, path.join(repo, 'other.txt'), 'Written after the review\n');
  await left(1);
  put(world, path.join(repo, 'other.txt'), 'Keep this local\n');
  const undone = performance.now();
  await undo.click(wait);
  await left(folders - 1);
  summary.reviewAll.undoMs = Math.round(performance.now() - undone);
  await page.reload(wait);
  await left(folders - 1);
}
