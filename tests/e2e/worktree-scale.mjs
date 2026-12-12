// Ordinary local Git worktrees. Only the fixture process simulates editor saves.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { expect } from '@playwright/test';
import { git, put } from '../fixtures/common.mjs';

const projects = ['gateway', 'dashboard', 'mobile', 'notifications'];
const tasks = ['retry-timeout', 'access-check', 'cache-keys', 'handle-empty', 'sync-state',
  'session-cookie', 'offline-queue', 'date-format', 'billing-cycle'];

export function parallelEdits(world, root, home) {
  const trees = [];
  const run = (cwd, ...args) => git(world, cwd, args).stdout.trim();
  for (const name of projects) {
    const repo = path.join(root, name);
    fs.mkdirSync(repo);
    run(repo, 'init', '-b', 'main');
    put(world, path.join(repo, 'README.md'), name + '\n');
    run(repo, 'add', 'README.md');
    git(world, repo, ['commit', '-m', 'Initial project'], { date: '2001-01-01T12:00:00Z' });
    for (const [index, task] of tasks.entries()) {
      const tool = ['t3', 'claude', 'codex'][index % 3];
      const branch = tool + '/' + task;
      const folder = path.join(home, '.worktrees', name, task);
      run(repo, 'worktree', 'add', '-b', branch, folder, 'main');
      const file = task + '.ts';
      const body = 'export const project = ' + JSON.stringify(name) + ';\nexport const retries = 3;\n';
      put(world, path.join(folder, file), body);
      trees.push({ repo, folder, branch, file, body });
    }
  }
  function dispose() {
    for (const name of projects) {
      const repo = path.join(root, name);
      assert.equal(run(repo, 'stash', 'list'), '');
      assert.equal(run(repo, 'status', '--porcelain', '--ignored', '-uall'), '');
      assert.equal(run(repo, 'rev-list', '--all', '--not', 'main'), '');
    }
    for (const { repo, folder, branch, file, body } of trees) {
      assert.equal(run(folder, 'symbolic-ref', '--short', 'HEAD'), branch);
      assert.equal(run(folder, 'status', '--porcelain', '--ignored', '-uall'), '?? ' + file);
      const output = path.join(folder, file);
      assert.equal(fs.readFileSync(output, 'utf8'), body);
      fs.unlinkSync(output);
      run(repo, 'worktree', 'remove', folder);
    }
  }
  function edit(tree) {
    tree.body += 'export const updated = true;\n';
    put(world, path.join(tree.folder, tree.file), tree.body);
  }
  return { trees, edit, dispose, projects: projects.length };
}

export async function checkParallel(page, fleet, summary, start) {
  const wait = { timeout: 60000 };
  const side = page.locator('.side');
  const expected = fleet.trees.length + 3;
  await expect(side.getByRole('button', { name: 'Uncommitted ' + expected })).toBeVisible(wait);
  summary.queueMs = Math.round(performance.now() - start);
  summary.viewport = await page.evaluate(() => [innerWidth, innerHeight]);
  summary.visibleRows = await side.locator('.work').evaluateAll(rows => rows.filter(row => {
    const space = row.closest('.side-scroll').getBoundingClientRect();
    const rect = row.getBoundingClientRect();
    return rect.top >= space.top && rect.bottom <= space.bottom;
  }).length);
  const samples = [];
  for (const i of [8, 10, 20, 32, 3, 16, 24, 28]) {
    const tree = fleet.trees[i];
    await page.keyboard.press('Control+p');
    const input = page.getByRole('combobox', { name: 'Search all checkouts' });
    await input.fill(tree.folder, wait);
    await expect(page.getByRole('option')).toHaveCount(1, wait);
    // Measure in the document. Playwright locator retries quantize the result.
    await input.evaluate((field, path) => {
      field.addEventListener('keydown', () => {
        const start = performance.now();
        window.renderMs = new Promise((resolve, reject) => {
          const observer = new MutationObserver(() => {
            const block = document.querySelector('.filewrap');
            if (!block?.dataset.wrap.endsWith(path) || !block.querySelector('.viewport:not(.waiting)')) return;
            observer.disconnect();
            clearTimeout(timer);
            requestAnimationFrame(() => requestAnimationFrame(() => resolve(Math.round(performance.now() - start))));
          });
          const timer = setTimeout(() => { observer.disconnect(); reject(new Error('No rendered patch for ' + path)); }, 30000);
          observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] });
        });
      }, { capture: true, once: true });
    }, tree.file);
    await input.press('Enter', wait);
    samples.push(await page.evaluate(() => window.renderMs));
    assert((await page.locator('.checkout-trigger').getAttribute('title')).endsWith(tree.folder));
  }
  summary.switchMs = samples;
  summary.readingWidth = await page.locator('.viewport').first().evaluate(el => el.clientWidth);
  const old = await page.locator('.viewport').first().elementHandle();
  for (const i of [8, 10, 20, 32, 3, 16, 24, 28]) fleet.edit(fleet.trees[i]);
  const refresh = page.locator('.refresh-button');
  await refresh.waitFor(wait);
  assert(await old.evaluate(el => el.isConnected), 'live edits moved the reader');
  await refresh.click(wait);
  await expect(page.locator('.filewrap')).toContainText('export const updated', wait);
  summary.incomingEdits = 8;
}
