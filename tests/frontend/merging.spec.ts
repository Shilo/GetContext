import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { CheckoutStatus } from '../../src/client';
import type { ConflictFile, MergeIntoPreview, MergePreview, MergeResult, OperationState } from '../../src/integrate-client';
import { branch, callsTo, edited, openFlow } from './flow-mock';
import type { FlowOptions } from './flow-mock';

interface Fake {
  preview: MergePreview;
  into: MergeIntoPreview;
  result: Partial<MergeResult>;
  /** What the checkout's status becomes with a merge that did not refuse. */
  status: Partial<CheckoutStatus>;
  state: OperationState | null;
}
declare global { interface Window { fake: Fake } }

const HEAD = 'a'.repeat(40);
const seen = { head: HEAD, branch: 't3/nav' };
const preview = (over: Partial<MergePreview> = {}): MergePreview => ({
  sourceName: 'main', sourceOid: 'c'.repeat(40), more: false, commitCount: 1, conflicts: [], fastForward: false, upToDate: false, dirty: [], blocked: null, mergeBlocked: null,
  commits: [{ oid: 'c'.repeat(40), subject: 'Tidy the footer', authorName: 'Sam', authoredAt: 1_760_000_000 }], ...over,
});
const into = (over: Partial<MergeIntoPreview> = {}): MergeIntoPreview => ({
  ...preview({ sourceName: 't3/nav' }), targetOid: 'd'.repeat(40), targetCheckoutId: 'main', targetPath: 'C:\\Projects\\web', uncommitted: 0, ...over,
});
const file = (path: string, over: Partial<ConflictFile> = {}): ConflictFile => ({
  path, kind: 'both_modified', markers: true, resolved: false, binary: false, identity: 'v1', detail: null, ...over,
});
const state = (over: Partial<OperationState> = {}): OperationState => ({
  operation: 'merge', sourceName: 'main', targetName: 't3/nav', thisSide: 't3/nav', otherSide: 'main', step: null, steps: null,
  files: [file('src/menu.ts')], canContinue: false, canSkip: false, canAbort: true, message: null, note: null, ...over,
});
const conflicted = (...paths: string[]): CheckoutStatus['files'] => paths.map((path) => ({ path, index: 'U', worktree: 'U', kind: 'conflict' }));

/** Merges in memory, on top of the fakes of the flow. */
async function open(page: Page, options: FlowOptions = {}, fake: Partial<Fake> = {}) {
  await page.addInitScript((start) => {
    window.fake = start;
    const act = async (name: string, ...args: unknown[]) => {
      const { flow } = window;
      flow.calls.push([name, ...args]);
      const failure = flow.fail[name];
      delete flow.fail[name];
      if (failure !== undefined) throw failure;
    };
    const progress = (id: string, how: 'done' | 'stopped' | 'conflicts', message: string | null = null) => {
      if (how === 'done') {
        window.fake.state = null;
        window.flow.change(id, { operation: null, files: [] });
      }
      return { state: how, head: null, message, operation: window.fake.state };
    };
    window.__IGC_TEST_INTEGRATE__ = {
      mergePreview: async (id, seen, source) => { await act('mergePreview', id, seen, source); return window.fake.preview; },
      merge: async (id, seen, oid, name, mode) => {
        await act('merge', id, seen, oid, name, mode);
        window.flow.change(id, window.fake.status);
        return { state: 'done', head: 'f'.repeat(40), message: null, undo: 'token', targetCheckoutId: null, targetPath: null, ...window.fake.result };
      },
      mergeIntoPreview: async (id, seen, target) => { await act('mergeIntoPreview', id, seen, target); return window.fake.into; },
      mergeInto: async (id, seen, target, oid, mode) => {
        await act('mergeInto', id, seen, target, oid, mode);
        window.flow.change('main', window.fake.status);
        return { state: 'done', head: 'f'.repeat(40), message: null, undo: 'token', targetCheckoutId: 'main', targetPath: 'C:\\Projects\\web', ...window.fake.result };
      },
      undoMerge: async (id, token) => { await act('undoMerge', id, token); return { head: 'a'.repeat(40) }; },
      operationState: async (id) => { await act('operationState', id); return window.fake.state; },
      resolveConflict: async (id, path, side, identity, seen) => {
        await act('resolveConflict', id, path, side, identity, seen);
        const now = window.fake.state!;
        const files = now.files.map((item) => item.path === path ? { ...item, resolved: true, markers: false } : item);
        window.fake.state = { ...now, files, canContinue: files.every((item) => item.resolved) };
        window.flow.change(id, { files: window.flow.checkouts[id].status.files.map((item) => item.path === path ? { ...item, index: 'M', worktree: '', kind: 'ordinary' } : item) });
        return window.fake.state;
      },
      continueOperation: async (id, seen) => { await act('continueOperation', id, seen); return progress(id, 'done'); },
      skipOperation: async (id, seen) => { await act('skipOperation', id, seen); return progress(id, 'done'); },
      abortOperation: async (id, seen) => { await act('abortOperation', id, seen); return progress(id, 'done'); },
    };
  }, { preview: preview(), into: into(), result: {}, status: {}, state: null, ...fake });
  await openFlow(page, options);
}

const step = (page: Page) => page.locator('.next-step');
const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const menu = (page: Page) => page.getByRole('dialog', { name: 'Other ways to do this' });
const panel = (page: Page) => page.getByRole('region', { name: /^(Merging|Rebasing|Files in conflict|Searching)/ });
const shown = (page: Page) => page.getByRole('dialog').filter({ visible: true });
const from = async (page: Page, entry: string) => {
  await page.locator('.branch-trigger').click();
  await page.getByRole('dialog', { name: 'Branch', exact: true }).getByRole('button', { name: entry }).click();
};
async function command(page: Page, name: string) {
  await page.keyboard.press('Control+k');
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
}
const unfinished = (...paths: string[]): FlowOptions => ({ agent: { operation: 'merge', files: [...edited('src/nav.ts'), ...conflicted(...paths)] } });

test.describe('updating from the base branch', () => {
  test('one click previews, merges and offers Undo', async ({ page }) => {
    await open(page, {}, { status: { head: 'f'.repeat(40) } });
    await expect(step(page).getByRole('button', { name: 'Open pull request' })).toBeVisible();
    // Nothing is read about merging before a click.
    expect(await callsTo(page, 'mergePreview', 'mergeIntoPreview', 'operationState')).toEqual([]);
    await from(page, 'Update from main');
    await expect(notices(page)).toContainText('Updated from main: 1 commit.');
    expect(await callsTo(page, 'mergePreview', 'merge')).toEqual([
      ['mergePreview', 'agent', seen, { kind: 'base' }], ['merge', 'agent', seen, 'c'.repeat(40), 'main', 'merge']]);
    await notices(page).getByRole('button', { name: 'Undo' }).click();
    await expect(notices(page)).toHaveText(/The merge was undone\./);
    expect(await callsTo(page, 'undoMerge')).toEqual([['undoMerge', 'agent', 'token']]);
  });

  test('sets aside what is in the way, then goes on by itself', async ({ page }) => {
    await open(page, { agent: { files: edited('src/menu.ts') } }, { preview: preview({ dirty: ['src/menu.ts'] }) });
    await from(page, 'Update from main');
    await expect(shown(page).getByRole('heading')).toHaveText('Update t3/nav from main');
    await expect(shown(page).getByRole('heading')).toBeFocused();
    await expect(shown(page)).toContainText('1 file in this folder is in the way:');
    expect(await callsTo(page, 'merge')).toEqual([]);
    await page.evaluate(() => { window.fake.preview.dirty = []; });
    await shown(page).getByRole('button', { name: 'Set aside and try again' }).click();
    await expect(notices(page)).toContainText('Updated from main: 1 commit.');
    expect((await callsTo(page, 'stash', 'merge')).map(([name]) => name)).toEqual(['stash', 'merge']);
    await expect(page.locator('.set-aside')).toBeVisible();
  });

  test('says which files conflict before anything starts, and then opens the way through', async ({ page }) => {
    await open(page, {}, { preview: preview({ conflicts: ['src/menu.ts'] }), result: { state: 'conflicts', undo: null }, status: { operation: 'merge', files: conflicted('src/menu.ts') }, state: state() });
    await command(page, 'Update from main');
    await expect(shown(page)).toContainText('src/menu.ts');
    await expect(shown(page).getByRole('radio')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(shown(page)).toHaveCount(0);
    expect(await callsTo(page, 'merge')).toEqual([]);
    await command(page, 'Update from main');
    await shown(page).getByRole('button', { name: 'Start anyway' }).click();
    await expect(panel(page)).toContainText('Merging main into t3/nav');
    await expect(step(page)).toHaveText('1 file to resolve');
  });

  test('a diverged branch merges its remote', async ({ page }) => {
    await open(page, { agent: { ahead: 1, behind: 2 } }, { preview: preview({ sourceName: 'origin/t3/nav', commitCount: 2 }) });
    await step(page).getByRole('button', { name: 'Choose how to sync' }).click();
    await shown(page).getByRole('button', { name: 'Merge remote changes' }).click();
    await expect(notices(page)).toContainText('Updated from origin/t3/nav: 2 commits.');
    expect(await callsTo(page, 'mergePreview')).toEqual([['mergePreview', 'agent', seen, { kind: 'upstream' }]]);
  });
});

test.describe('merging into the base branch', () => {
  test('shows what arrives, where, and what stays, then offers Undo and cleanup', async ({ page }) => {
    await open(page, { agent: { files: edited('src/menu.ts') } }, { into: into({ uncommitted: 1 }) });
    await from(page, 'Merge into main…');
    const dialog = shown(page);
    await expect(dialog.getByRole('heading')).toHaveText('Merge t3/nav into main');
    for (const text of ['Changes the folder C:\\Projects\\web', 'Nothing is pushed.', '1 commit will arrive:', 'Tidy the footer', '1 uncommitted file stays here and is not included.']) await expect(dialog).toContainText(text);
    await dialog.getByRole('button', { name: 'Merge', exact: true }).click();
    await expect(notices(page)).toContainText('Merged t3/nav into main: 1 commit.');
    expect(await callsTo(page, 'mergeInto', 'push')).toEqual([['mergeInto', 'agent', seen, 'main', 'd'.repeat(40), 'merge']]);
    await expect(notices(page).getByRole('button')).toHaveText(['Undo', 'Clean up…', '']);
  });

  test('one commit opens the other folder with its message, and only what was staged', async ({ page }) => {
    await open(page, {}, { result: { state: 'staged', message: 'Calmer navigation\n\nLess noise.' },
      status: { files: [{ path: 'src/nav.ts', index: 'M', worktree: '', kind: 'ordinary' }, ...edited('src/mine.ts')] } });
    await command(page, 'Merge into main');
    await shown(page).getByRole('radio', { name: /Make one commit/ }).check();
    await shown(page).getByRole('button', { name: 'Stage as one commit' }).click();
    const form = page.getByRole('dialog', { name: 'Commit changes' });
    await expect(form.getByRole('textbox', { name: 'Summary' })).toHaveValue('Calmer navigation');
    await expect(page.locator('.branch-trigger')).toContainText('main');
    // The work that was already there stays out of the squash.
    await form.getByRole('button', { name: 'Commit 1 file' }).click();
    await expect.poll(() => callsTo(page, 'commit')).toEqual([['commit', 'main', 'Calmer navigation\n\nLess noise.']]);
  });

  test('a predicted conflict leads to updating this branch first', async ({ page }) => {
    await open(page, {}, { into: into({ blocked: '1 file changed on both.', conflicts: ['src/menu.ts'] }), preview: preview({ conflicts: ['src/menu.ts'] }) });
    await command(page, 'Merge into main');
    await expect(shown(page).getByRole('button', { name: 'Merge', exact: true })).toHaveCount(0);
    await shown(page).getByRole('button', { name: 'Update this branch from main first' }).click();
    await expect(shown(page).getByRole('heading')).toHaveText('Update t3/nav from main');
    expect(await callsTo(page, 'mergePreview')).toEqual([['mergePreview', 'agent', seen, { kind: 'branch', name: 'main' }]]);
  });

  test('a refusal stays in the dialog', async ({ page }) => {
    await open(page);
    await command(page, 'Merge into main');
    await page.evaluate(() => { window.flow.fail.mergeInto = 'main has new commits.'; });
    await shown(page).getByRole('button', { name: 'Merge', exact: true }).click();
    await expect(shown(page).getByRole('alert')).toHaveText('main has new commits.');
    await expect(notices(page)).toHaveCount(0);
  });

  test('the base branch itself offers neither', async ({ page }) => {
    await open(page, { base: null, agent: { branch: 'trunk', upstream: 'origin/trunk', ahead: 1 } });
    await expect(step(page).getByRole('button', { name: 'Push 1 commit' })).toBeVisible();
    await expect(step(page).locator('.caret')).toHaveCount(0);
    await page.locator('.branch-trigger').click();
    await expect(shown(page).getByRole('button', { name: 'Compare branches…' })).toBeVisible();
    await expect(shown(page).getByRole('button', { name: 'Update from' })).toHaveCount(0);
  });
});

test.describe('merging another branch into this one', () => {
  test('from its row in the branch menu', async ({ page }) => {
    await open(page, { branches: [branch('fix/menu')] }, { preview: preview({ sourceName: 'fix/menu' }) });
    await page.locator('.branch-trigger').click();
    await page.locator('[data-branch="fix/menu"]').click({ button: 'right' });
    await page.getByRole('button', { name: 'Merge into t3/nav…' }).click();
    await expect(shown(page).getByRole('heading')).toHaveText('Merge fix/menu into t3/nav');
    await expect(shown(page)).toContainText('1 commit will arrive:');
    await shown(page).getByRole('button', { name: 'Merge', exact: true }).click();
    await expect(notices(page)).toContainText('Merged fix/menu into t3/nav: 1 commit.');
    await page.locator('.branch-trigger').click();
    await page.locator('[data-branch="t3/nav"]').click({ button: 'right' });
    await expect(page.getByRole('button', { name: 'Merge into t3/nav…' })).toHaveCount(0);
  });

  test('from the palette, by keyboard, remote branches included', async ({ page }) => {
    await open(page, { remotes: [{ name: 'sam/cart', remote: 'origin', oid: 'e'.repeat(40), subject: 'Cart', committedAt: 0 }] });
    await command(page, 'Merge a branch into');
    await expect(shown(page).getByRole('searchbox')).toBeFocused();
    await page.keyboard.type('cart');
    await page.keyboard.press('ArrowDown');
    await expect(shown(page).getByRole('button', { name: 'origin/sam/cart' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(shown(page).getByRole('radio')).toHaveCount(2);
    expect(await callsTo(page, 'mergePreview')).toEqual([['mergePreview', 'agent', seen, { kind: 'branch', name: 'origin/sam/cart' }]]);
  });
});

test.describe('an unfinished operation', () => {
  test('settles each file, then finishes', async ({ page }) => {
    await open(page, unfinished('src/menu.ts', 'src/old.ts', 'src/done.ts'), { state: state({ files: [
      file('src/menu.ts'), file('src/old.ts', { kind: 'deleted_there', markers: false }), file('src/done.ts', { markers: false }),
    ] }) });
    await expect(step(page)).toHaveText('3 files to resolve');
    // The read follows the status, not a timer.
    expect(await callsTo(page, 'operationState')).toHaveLength(1);
    const row = (path: string) => panel(page).getByRole('listitem').filter({ hasText: path });
    await row('src/menu.ts').getByRole('button', { name: 'Open in editor' }).click();
    expect(await callsTo(page, 'editor')).toEqual([['editor', 'agent', 'src/menu.ts', null, null]]);
    await row('src/menu.ts').getByRole('button', { name: 'Choices for src/menu.ts' }).click();
    await page.getByRole('button', { name: 'Use the version from main' }).click();
    await expect(row('src/menu.ts')).toContainText('Resolved');
    await expect(row('src/old.ts')).toContainText('Changed in t3/nav, deleted in main');
    await row('src/old.ts').getByRole('button', { name: 'Choices for src/old.ts' }).click();
    await page.getByRole('button', { name: 'Delete the file, as in main' }).click();
    await expect(step(page)).toHaveText('1 file to resolve');
    await row('src/done.ts').getByRole('button', { name: 'Mark resolved' }).click();
    await step(page).getByRole('button', { name: 'Finish merge' }).click();
    await expect(notices(page)).toContainText('Merge finished.');
    await expect(panel(page)).toHaveCount(0);
    expect(await callsTo(page, 'resolveConflict', 'continueOperation')).toEqual([
      ['resolveConflict', 'agent', 'src/menu.ts', 'other', 'v1', seen], ['resolveConflict', 'agent', 'src/old.ts', 'other', 'v1', seen],
      ['resolveConflict', 'agent', 'src/done.ts', 'file', 'v1', seen], ['continueOperation', 'agent', seen]]);
  });

  test('lists conflicts first in the review and hands them to the agent', async ({ page }) => {
    await open(page, unfinished('src/zoo.ts'), { state: state({ files: [file('src/zoo.ts')] }) });
    await expect(page.locator('[data-wrap]').first()).toHaveAttribute('data-wrap', /src\/zoo\.ts$/);
    // The file itself is readable, markers included, though Git has no diff for it.
    const block = page.getByRole('region', { name: 'src/zoo.ts', exact: true });
    await expect(block).toContainText('This file has a merge conflict.');
    await expect(block).toContainText('<<<<<<< t3/nav');
    await panel(page).getByRole('button', { name: /^Copy prompt/ }).click();
    const text = await page.evaluate(() => window.flow.clipboard);
    expect(text).toContain('- src/zoo.ts (both changed)');
    expect(text).not.toContain('src/nav.ts');
  });

  test('asks before it aborts, and keeps a refusal in the question', async ({ page }) => {
    await open(page, unfinished('src/menu.ts'), { state: state() });
    await panel(page).getByRole('button', { name: 'Abort merge…' }).click();
    await expect(shown(page)).toContainText('t3/nav goes back to where it was before this started.');
    await page.evaluate(() => { window.flow.fail.abortOperation = 'Another Git process is running.'; });
    await shown(page).getByRole('button', { name: 'Abort', exact: true }).click();
    await expect(shown(page).getByRole('alert')).toHaveText('Another Git process is running.');
    await shown(page).getByRole('button', { name: 'Abort', exact: true }).click();
    await expect(notices(page)).toContainText('Aborted. The branch is back where it was.');
    await expect(panel(page)).toHaveCount(0);
  });

  test('shows what a hook said where it stopped', async ({ page }) => {
    await open(page, { agent: { operation: 'merge', files: edited('src/menu.ts') } }, { state: state({ files: [], canContinue: true }) });
    await page.evaluate(() => { window.flow.fail.continueOperation = 'A hook stopped the commit.\n\nlint: 2 errors'; });
    await step(page).getByRole('button', { name: 'Finish merge' }).click();
    await expect(panel(page).getByRole('alert').locator('pre')).toHaveText('lint: 2 errors');
    await expect(step(page).getByRole('button', { name: 'Finish merge' })).toBeEnabled();
  });

  test('a rebase started elsewhere can go on, and an operation the app cannot abort says why', async ({ page }) => {
    await open(page, { agent: { operation: 'rebase', files: [] } }, { state: state({ operation: 'rebase', sourceName: 't3/nav', targetName: 'main', step: 2, steps: 3, files: [], canSkip: true, canAbort: false, note: 'This rebase was started with autostash.' }) });
    await expect(panel(page)).toContainText('Rebasing t3/nav onto main, step 2 of 3');
    await expect(panel(page)).toContainText('This rebase was started with autostash.');
    await expect(panel(page).getByRole('button', { name: /Abort/ })).toHaveCount(0);
    await step(page).getByRole('button', { name: 'Skip this commit' }).click();
    await expect(notices(page)).toContainText('Rebase finished.');
    expect(await callsTo(page, 'skipOperation')).toHaveLength(1);
  });
});
