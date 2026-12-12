// The real WebView2 and native commands, with no agent, network, or user state.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { expect } from '@playwright/test';
import { git, ownPath, prefix, put, temp } from '../fixtures/common.mjs';

export function cleanupFixture() {
  const world = fs.mkdtempSync(path.join(temp(), prefix));
  const root = path.join(world, 'projects');
  const fakeHome = path.join(world, 'fake-home');
  const repo = path.join(root, 'storefront');
  const split = path.join(root, 'split');
  const linked = path.join(fakeHome, '.codex', 'worktrees', 'ab12', 'storefront');
  const ordinary = path.join(world, 'old-checkout');
  const run = (...args) => git(world, repo, args, { date: '2004-01-01T00:00:00+0000' }).stdout.trim();
  const sentinel = path.join(linked, '.env');
  const extra = path.join(fakeHome, '.t3', 'worktrees', 'storefront', 'leftover', 'local.txt');
  const thread = '01234567-89ab-cdef-0123-456789abcdef';
  const topic = 'feature/checkout';
  fs.mkdirSync(path.join(world, 'git-control', 'empty'), { recursive: true });
  fs.mkdirSync(repo, { recursive: true });
  run('init', '-b', 'main');
  run('config', 'user.name', 'Fixture');
  run('config', 'user.email', 'fixture@example.invalid');
  put(world, path.join(repo, '.gitignore'), '.env\n');
  run('add', '.gitignore');
  run('commit', '-m', 'Base');
  const head = run('rev-parse', 'HEAD');
  run('branch', topic);
  run('branch', 't3/checkout-tests');
  run('worktree', 'add', '--detach', linked, 'HEAD');
  run('worktree', 'add', '-b', 'finished/ui', ordinary, 'HEAD');
  const metadata = ownPath(world, git(world, ordinary, ['rev-parse', '--absolute-git-dir']).stdout.trim());
  // Give just the fixture a quiet day. Production uses the real clock.
  const old = new Date(Date.now() - 2 * 86400000);
  for (const folder of [ordinary, metadata]) {
    for (const child of fs.readdirSync(folder, { recursive: true }).reverse()) {
      fs.utimesSync(ownPath(world, path.join(folder, child)), old, old);
    }
    fs.utimesSync(ownPath(world, folder), old, old);
  }
  put(world, sentinel, 'unique fixture content');
  put(world, extra, 'unregistered fixture');
  const admin = git(world, linked, ['rev-parse', '--absolute-git-dir']).stdout.trim();
  const marker = ownPath(world, path.join(admin, 'codex-thread.json'));
  put(world, marker, JSON.stringify({ version: 1, ownerThreadId: thread }));
  return { world, root, repo, fakeHome, run, linked, ordinary, metadata, sentinel, extra, topic, head, thread,
    addSplitIndex() {
      // Discover a new project while Free up space owns the catalog refresh.
      fs.mkdirSync(ownPath(world, split));
      const command = (...args) => git(world, split, args);
      command('init', '-b', 'main');
      put(world, path.join(split, 'file'), 'unchanged fixture\n');
      command('add', 'file');
      command('commit', '-m', 'Split fixture');
      command('update-index', '--split-index');
      const admin = path.join(split, '.git');
      const shared = ownPath(world, path.join(admin, fs.readdirSync(admin).find(name => name.startsWith('sharedindex.'))));
      fs.utimesSync(shared, old, old);
      const stamp = fs.statSync(shared).mtimeMs;
      return () => assert.equal(fs.statSync(shared).mtimeMs, stamp, 'Cleanup refreshed a shared Git index');
    },
    dispose() {
      assert.equal(fs.realpathSync(world), world);
      assert.equal(path.dirname(world), temp());
      assert(path.basename(world).startsWith(prefix));
      for (const entry of fs.readdirSync(world, { recursive: true, withFileTypes: true })) {
        assert(!entry.isSymbolicLink(), 'Unexpected link in the disposable cleanup world');
      }
      assert.equal(fs.existsSync(ordinary), fs.existsSync(metadata));
      for (const cwd of [repo, linked, ordinary, split].filter(folder => fs.existsSync(folder))) {
        const check = (...args) => git(world, cwd, args).stdout.trim();
        assert.equal(check('status', '--porcelain', '--ignored', '-uall'), cwd === linked ? '!! .env' : '');
        assert.equal(check('stash', 'list'), '');
        assert.equal(check('rev-list', 'HEAD', '--not', '--branches', '--remotes'), '');
        assert.equal(check('fsck', '--no-reflogs', '--unreachable'), '');
      }
      assert.equal(fs.readFileSync(sentinel, 'utf8'), 'unique fixture content');
      assert.equal(fs.readFileSync(extra, 'utf8'), 'unregistered fixture');
      assert.equal(JSON.parse(fs.readFileSync(marker, 'utf8')).ownerThreadId, thread);
      fs.unlinkSync(sentinel);
      fs.unlinkSync(marker);
      run('worktree', 'remove', linked);
      if (fs.existsSync(ordinary)) run('worktree', 'remove', ordinary);
      fs.rmSync(world, { recursive: true, maxRetries: 4 });
    },
  };
}

export async function checkCleanup(page, ipc, fixture, summary) {
  const wait = { timeout: 30000 };
  const { run, head, topic, sentinel, extra, thread } = fixture;
  const root = await ipc('addRoot', fixture.root);
  const scan = await ipc('scan', root.id);
  assert(scan.result.complete);
  summary.repositories = scan.result.count;
  const catalog = await ipc('listRepositories');
  summary.linkedWorktrees = catalog.flatMap((repo) => repo.checkouts).filter((tree) => !tree.main).length;
  assert.equal(summary.linkedWorktrees, 2);
  summary.scanWarnings = scan.warnings.length;
  await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('set_preference', { preference: 'aiDrafts', value: 'off' }));
  await page.reload(wait);
  const pane = page.getByRole('region', { name: 'Free up space' });
  const complete = () => expect(pane.getByText(/Scan complete · 2 repositories/)).toBeVisible(wait);
  const dialog = page.getByRole('dialog');
  const shortcut = page.getByRole('button', { name: 'Cleanup', exact: true });
  await shortcut.click(wait);
  await expect(shortcut).toHaveAttribute('aria-current', 'page', wait);
  await expect(pane.getByText(/Scan complete · 1 repository/)).toBeVisible(wait);
  const unchangedIndex = fixture.addSplitIndex();
  await pane.getByRole('button', { name: 'Scan again' }).click(wait);
  await complete();
  await expect(pane.locator('input:checked')).toHaveCount(0);
  await expect(pane.getByText('Unmatched folders', { exact: false })).toBeVisible(wait);
  await expect(pane.getByText(thread, { exact: true })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Review 1 worktree' }).click(wait);
  await expect(dialog).toContainText(fixture.ordinary);
  const late = path.join(fixture.ordinary, '.env');
  const timestamp = fs.statSync(fixture.ordinary).mtime;
  put(fixture.world, late, 'arrived during confirmation');
  try {
    await dialog.getByRole('button', { name: 'Remove 1 worktree' }).click(wait);
    await expect(dialog).toContainText('Cleanup stopped', wait);
    assert.equal(fs.readFileSync(late, 'utf8'), 'arrived during confirmation');
    assert.equal(fs.readFileSync(path.join(fixture.ordinary, '.gitignore'), 'utf8').trim(), '.env');
    assert(fs.existsSync(fixture.metadata));
  } finally {
    assert.equal(fs.readFileSync(ownPath(fixture.world, late), 'utf8'), 'arrived during confirmation');
    fs.unlinkSync(late);
    fs.utimesSync(fixture.ordinary, timestamp, timestamp);
  }
  await dialog.getByRole('button', { name: 'Done and rescan' }).click(wait);
  await complete();
  unchangedIndex();
  const id = catalog.flatMap(repo => repo.checkouts).find(tree => tree.branch === 'finished/ui').id;
  await pane.getByRole('button', { name: 'Review 1 worktree' }).click(wait);
  const note = await page.evaluate(checkoutId => window.__TAURI_INTERNALS__.invoke('add_review_note', {
    checkoutId, path: '.gitignore', side: 'additions', line: 1, text: 'Keep this feedback.', from: null,
  }), id);
  await dialog.getByRole('button', { name: 'Remove 1 worktree' }).click(wait);
  await expect(dialog).toContainText(/pending feedback/i, wait);
  assert(fs.existsSync(fixture.ordinary));
  await dialog.getByRole('button', { name: 'Done and rescan' }).click(wait);
  await complete();
  await expect(pane.getByRole('button', { name: 'Review 1 worktree' })).toHaveCount(0);
  await pane.getByRole('searchbox').fill('finished/ui');
  await expect(pane.getByText(/pending feedback/i)).toBeVisible(wait);
  await page.evaluate(([checkoutId, id]) => window.__TAURI_INTERNALS__.invoke('remove_review_note', { checkoutId, id }), [id, note.id]);
  await pane.getByRole('button', { name: 'Scan again' }).click(wait);
  await complete();
  await pane.getByRole('button', { name: 'Scan locations' }).click(wait);
  await pane.getByRole('checkbox', { name: /Look for Codex/ }).check(wait);
  await complete();
  await pane.getByRole('searchbox').fill(thread);
  await expect(pane.getByText('Codex thread', { exact: true })).toBeVisible(wait);
  await pane.getByText('Codex thread', { exact: true }).click(wait);
  await expect(pane.getByText(/Ignored files may exist only here/)).toBeVisible(wait);
  await expect(pane.getByText(/Use Codex to manage this worktree/)).toBeVisible(wait);
  await expect(pane.getByText(thread, { exact: true })).toBeVisible(wait);
  await pane.getByRole('searchbox').fill('');
  const group = pane.getByRole('region', { name: 'Delete local branches' });
  await expect(group.getByRole('checkbox')).toHaveCount(3, wait);
  await group.getByRole('checkbox', { name: /feature\/checkout/ }).check(wait);
  await pane.getByRole('button', { name: 'Review 1 selected' }).click(wait);
  await expect(dialog).toContainText(topic, wait);
  await dialog.getByRole('button', { name: 'Cancel' }).click(wait);
  assert.equal(run('rev-parse', topic), head);
  await group.getByRole('checkbox', { name: /Select all/ }).check(wait);
  await pane.getByRole('checkbox', { name: /finished\/ui/ }).check(wait);
  await pane.getByRole('button', { name: 'Review 3 selected' }).click(wait);
  assert.equal(run('rev-parse', topic), head);
  await expect(dialog).toContainText(fixture.ordinary);
  assert(fs.existsSync(fixture.ordinary));
  await dialog.getByRole('button', { name: 'Delete branches and remove worktrees' }).click(wait);
  await expect(dialog).toContainText('3 of 3 completed', wait);
  assert.equal(run('branch', '--format=%(refname:short)').replaceAll('\r', ''), 'finished/ui\nmain');
  assert.equal(run('rev-parse', 'finished/ui'), head);
  assert(!fs.existsSync(fixture.ordinary) && !fs.existsSync(fixture.metadata));
  assert.equal(run('worktree', 'list', '--porcelain').split('worktree ').length - 1, 2);
  await dialog.getByRole('button', { name: 'Done and rescan' }).click(wait);
  await complete();
  unchangedIndex();
  await page.reload(wait);
  // The original route also reaches the same saved history after restart.
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click(wait);
  await page.getByRole('button', { name: 'Free up space' }).click(wait);
  await complete();
  await expect(pane.getByText(thread, { exact: true })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Cleanup history' }).click(wait);
  await dialog.locator('.record').filter({ hasText: topic }).getByRole('button', { name: 'Restore branch' }).click(wait);
  await dialog.getByRole('button', { name: 'Recreate branch' }).click(wait);
  await expect(dialog).toContainText('Branch restored', wait);
  assert.equal(run('rev-parse', topic), head);
  assert.equal(run('rev-parse', 'main'), head);
  assert.equal(fs.readFileSync(sentinel, 'utf8'), 'unique fixture content');
  assert.equal(fs.readFileSync(extra, 'utf8'), 'unregistered fixture');
  summary.cleanup = { deletedBranches: 2, restoredBranches: 1, removedWorktrees: 1, threadMatch: true, protectedFiles: 3, pendingNoteKept: true, splitIndexUnchanged: true };
}
