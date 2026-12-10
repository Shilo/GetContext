import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { CheckoutStatus, CloneResult, FileChange, Invalidation, Repository, ScanUpdate } from '../../src/client';

const root = { id: 1, path: 'C:\\Projects' };
const firstRepo: Repository = {
  id: 'projects-web',
  name: 'web-app',
  path: 'C:\\Projects\\web-app',
  rootIds: [1],
  available: true,
  hidden: false,
  checkouts: [
    { id: 'main', path: 'C:\\Projects\\web-app', branch: 'main', head: '42',
      available: true, main: true, locked: false, tool: null },
    { id: 'agent', path: 'C:\\Agents\\web-app\\agent', branch: 't3/nav-polish', head: '42',
      available: true, main: false, locked: false, tool: 't3' },
  ],
};
const duplicateRepo: Repository = {
  ...firstRepo,
  id: 'work-web',
  path: 'C:\\Work\\web-app',
  checkouts: [{ ...firstRepo.checkouts[0], id: 'work-main', path: 'C:\\Work\\web-app' }],
};
const streamedRepo: Repository = {
  ...duplicateRepo,
  id: 'api',
  name: 'api',
  checkouts: [{ ...duplicateRepo.checkouts[0], id: 'api-main' }],
};
const firstFile: FileChange = { path: 'src/layout.ts', index: '', worktree: 'M', kind: 'ordinary' };
const newFile: FileChange = { path: 'src/header.ts', index: '?', worktree: '?', kind: 'untracked' };
const status: CheckoutStatus = {
  branch: 't3/nav-polish', head: '42', hasRemote: false, upstream: null,
  ahead: 0, behind: 0, operation: null, files: [firstFile],
};

type MockControls = {
  finish: () => void;
  publish: (repo: Repository) => void;
  updateStatus: (files: FileChange[]) => void;
  statusReads: string[];
  patchReads: number;
  preferences: Record<string, string>;
  cloneRequest?: { remote: string; parent: string; name: string };
  finishClone: (outcome: CloneResult) => void;
  finishDownload: () => void;
};

declare global {
  interface Window { mock: MockControls }
}

async function mockTransport(page: Page, cached: boolean) {
  await page.addInitScript(({ root, firstRepo, duplicateRepo, status, cached }) => {
    let roots = cached ? [root] : [];
    const repositories = cached ? [firstRepo, duplicateRepo] : [];
    const preferences: Record<string, string> = cached ? { selectedCheckout: 'agent', theme: 'dark' } : {};
    const statusReads: string[] = [];
    let patchReads = 0;
    let files = status.files;
    let emit: (update: ScanUpdate) => void;
    let invalidate: (event: Invalidation) => void;
    let finishScan: () => void;
    let finishClone: (outcome: CloneResult) => void;
    let finishDownload: () => void;
    const scan = new Promise<void>((resolve) => { finishScan = resolve; });
    window.__IGC_TEST_TRANSPORT__ = {
      getRoots: async () => roots,
      chooseFolder: async () => root.path,
      cloneRepository: (remote, parent, name, onFinishing) => {
        window.mock.cloneRequest = { remote, parent, name };
        finishDownload = onFinishing;
        return new Promise((resolve) => { finishClone = resolve; });
      },
      addRoot: async () => { roots = [root]; return root; },
      removeRoot: async () => true,
      getPreferences: async () => preferences,
      setPreference: async (key, value) => { preferences[key] = value; },
      listRepositories: async () => [...repositories],
      setRepositoryHidden: async (id, hidden) => {
        const repository = repositories.find((repo) => repo.id === id);
        if (repository) repository.hidden = hidden;
      },
      scanRoot: async (_id, listener) => {
        emit = listener;
        await scan;
        return { complete: true, count: repositories.length };
      },
      checkoutStatus: async (id) => {
        statusReads.push(id);
        return id === 'agent' ? { ...status, files } : { ...status, branch: 'main', files: [] };
      },
      watch: async (listener) => { invalidate = listener; return () => {}; },
    };
    const oid = '4'.repeat(40);
    window.__IGC_TEST_REVIEW__ = {
      history: async () => ({ tip: oid, commits: [{ oid, parents: [], author_name: 'Fixture', author_email: '', authored_at: 1, subject: 'Build navigation' }], next_offset: null }),
      refs: async () => ({ refs: [], has_more: false }),
      rangeFiles: async () => ({ range: { before: null, after: oid }, files: [] }),
      tree: async () => ({ commit: oid, entries: [{ name: [115, 114, 99], oid, mode: 0o040000, kind: 'directory' }] }),
      file: async () => ({ metadata: { size: 0, too_large: false, binary: false, lfs: null, line_endings: 'none' }, bytes: new Uint8Array() }),
      patch: async () => {
        patchReads += 1;
        return {
          metadata: { change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false },
          bytes: new TextEncoder().encode('diff --git a/src/layout.ts b/src/layout.ts\n--- a/src/layout.ts\n+++ b/src/layout.ts\n@@ -1 +1 @@\n-before\n+after\n'),
        };
      },
      sync: async () => {},
      open: async () => {},
    };
    window.mock = {
      finish: () => finishScan(),
      finishDownload: () => finishDownload(),
      finishClone: (outcome) => {
        if (outcome.kind === 'complete') {
          if (!repositories.some(({ id }) => id === outcome.repository.id)) repositories.push(outcome.repository);
          roots = [...roots, outcome.root];
        }
        finishClone(outcome);
      },
      publish: (repo) => {
        const index = repositories.findIndex(({ id }) => id === repo.id);
        if (index < 0) repositories.push(repo);
        else repositories[index] = repo;
        emit({ kind: 'repository', repository: repo });
      },
      updateStatus: (next) => { files = next; invalidate({ checkoutIds: ['agent'], rootIds: [] }); },
      statusReads,
      get patchReads() { return patchReads; },
      preferences,
    };
  }, { root, firstRepo, duplicateRepo, status, cached });
  await page.goto('/');
}

test('watcher and catalog updates leave the selected diff mounted until refresh', async ({ page }) => {
  await mockTransport(page, true);
  const viewport = page.getByRole('region', { name: 'Diff for src/layout.ts' }).locator('.viewport');
  await expect(viewport).toBeAttached();
  const original = await viewport.elementHandle();
  const initialReads = await page.evaluate(() => window.mock.patchReads);
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(page.getByRole('button', { name: /1 file updated/ })).toBeVisible();
  expect(await page.evaluate(() => window.mock.patchReads)).toBe(initialReads);
  await page.evaluate((repo) => window.mock.publish(repo), firstRepo);
  expect(await original.evaluate((element) => ({
    connected: element.isConnected,
    requests: window.mock.patchReads,
  }))).toEqual({ connected: true, requests: initialReads });
  await page.getByRole('button', { name: /1 file updated/ }).click();
  await expect(page.getByRole('button', { name: /header.ts/ })).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.patchReads)).toBe(initialReads + 1);
  expect(await original.evaluate((element) => element.isConnected)).toBe(true);
});

test('chooses a root and streams an actionable checkout before discovery completes', async ({ page }) => {
  await mockTransport(page, false);
  const issues: Error[] = [];
  page.on('pageerror', (error) => issues.push(error));
  await expect(page.getByRole('heading', { name: 'Find your repositories' })).toBeVisible();
  await page.getByRole('button', { name: 'Add folder' }).click();
  await expect(page.getByRole('heading', { name: 'Finding repositories' })).toBeVisible();
  await page.evaluate((repo) => window.mock.publish(repo), firstRepo);
  await expect(page.getByRole('button', { name: 'web-app · main' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'No local changes' })).toBeVisible();
  await expect(page.getByText('Finding repositories…')).toBeVisible();
  await page.evaluate(() => window.mock.finish());
  await expect(page.getByText('Finding repositories…')).toBeHidden();
  expect(issues).toEqual([]);
});

const cloneRoot = { id: 2, path: 'C:\\My Projects\\review copy', checkoutOnly: true };
const cloneRepo: Repository = {
  ...firstRepo, id: 'new-clone', name: 'review copy', path: cloneRoot.path, rootIds: [2],
  checkouts: [{ ...firstRepo.checkouts[0], id: 'cloned-main', path: cloneRoot.path }],
};

test('first-run clone shows the destination, retains inputs on conflict, and opens the checkout', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  await page.emulateMedia({ colorScheme: 'light' });
  await mockTransport(page, false);
  const launch = page.getByRole('button', { name: 'Clone repository' });
  await expect(page.getByRole('button', { name: 'Add folder' })).toBeVisible();
  await launch.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Clone repository' });
  const remote = dialog.getByLabel('Repository URL');
  const parent = dialog.getByLabel('Parent folder');
  const name = dialog.getByLabel('Repository folder name');
  await expect(remote).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(launch).toBeFocused();
  await page.keyboard.press('Enter');
  const url = 'https://example.com/team/review%20copy.git';
  await remote.fill(url);
  await expect(name).toHaveValue('review copy');
  await page.keyboard.press('Tab');
  await expect(parent).toBeFocused();
  await parent.fill('C:\\My Projects');
  await expect(dialog.getByText(cloneRoot.path, { exact: true })).toBeVisible();
  await page.screenshot({ path: info.outputPath('clone-empty-light.png') });
  await name.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Cloning repository…')).toBeVisible();
  await page.evaluate((path) => window.mock.finishClone({
    kind: 'failed', problem: 'destination_exists', path, remaining: null, downloaded: false,
  }), cloneRoot.path);
  await expect(dialog.getByText(/already exists/)).toBeVisible();
  await expect(remote).toHaveValue(url);
  await expect(parent).toHaveValue('C:\\My Projects');
  await expect(name).toBeFocused();
  await name.fill('review copy 2');
  await name.press('Enter');
  await expect.poll(() => page.evaluate(() => window.mock.cloneRequest?.name)).toBe('review copy 2');
  await page.evaluate(() => window.mock.finishDownload());
  await expect(page.getByText('Preparing checkout…')).toBeVisible();
  const path = cloneRoot.path + ' 2';
  await page.evaluate((outcome) => window.mock.finishClone(outcome), {
    kind: 'complete', root: { ...cloneRoot, path },
    repository: { ...cloneRepo, path, checkouts: [{ ...cloneRepo.checkouts[0], path }] },
  });
  await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', path);
  await expect(page.locator('.checkout-trigger')).toBeFocused();
  await expect(page.getByRole('heading', { name: 'No local changes' })).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.cloneParent)).toBe('C:\\My Projects');
});

test('palette clone lets review switch, reports incomplete files, and deduplicates discovery', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  await mockTransport(page, true);
  const trigger = page.locator('.checkout-trigger');
  await expect(trigger).toHaveAttribute('title', firstRepo.checkouts[1].path);
  await expect(page.getByRole('region', { name: 'Diff for src/layout.ts' })).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('clone');
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Clone repository' });
  const remote = dialog.getByLabel('Repository URL');
  const url = 'git@example.com:team/review-copy.git';
  await remote.fill(url);
  await dialog.getByRole('button', { name: 'Browse…' }).click();
  const name = dialog.getByLabel('Repository folder name');
  await expect(name).toBeFocused();
  await name.fill('review copy');
  await page.screenshot({ path: info.outputPath('clone-populated-dark.png') });
  await name.press('Enter');
  await page.evaluate(() => window.mock.finishClone({
    kind: 'failed', problem: 'connection', path: 'C:\\Projects\\review copy',
    remaining: 'C:\\Projects\\.igc-clone-fixture', downloaded: false,
  }));
  await expect(page.getByText(/An incomplete clone may remain at/)).toBeVisible();
  await page.getByRole('button', { name: 'Edit and retry' }).click();
  await expect(remote).toBeFocused();
  await expect(remote).toHaveValue(url);
  await expect(name).toHaveValue('review copy');
  await name.press('Enter');
  await trigger.click();
  const search = page.getByRole('combobox', { name: 'Search all checkouts' });
  await search.fill(duplicateRepo.path);
  await search.press('Enter');
  await expect(trigger).toHaveAttribute('title', duplicateRepo.path);
  await page.evaluate((repo) => window.mock.publish(repo), cloneRepo);
  await page.evaluate((repository) => window.mock.finishClone({
    kind: 'complete', root: { id: 2, path: repository.path, checkoutOnly: true }, repository,
  }), cloneRepo);
  const open = page.getByRole('button', { name: 'Open repository' });
  await expect(open).toBeVisible();
  await expect(trigger).toHaveAttribute('title', duplicateRepo.path);
  await open.click();
  await expect(trigger).toHaveAttribute('title', cloneRepo.path);
  await expect(trigger).toBeFocused();
  await trigger.click();
  await search.fill(cloneRepo.path);
  await expect(page.getByRole('option')).toHaveCount(1);
});

test('restores cached identity, searches and browses exact checkouts, and applies updates in place', async ({ page }) => {
  await mockTransport(page, true);
  const trigger = page.locator('.checkout-trigger');
  await expect(trigger).toContainText('t3/nav-polish');
  await expect(trigger).toContainText('Projects');
  await expect(page.getByRole('button', { name: 'Expand sidebar' })).toBeVisible();
  const file = page.getByRole('button', { name: /layout.ts/ });
  await expect(file).toBeVisible();
  const originalPosition = await file.boundingBox();
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(page.getByRole('button', { name: /1 file updated/ })).toBeVisible();
  expect(await file.boundingBox()).toEqual(originalPosition);
  await expect(page.getByRole('button', { name: /header.ts/ })).toBeHidden();
  await page.keyboard.press('r');
  await expect(page.getByRole('button', { name: /header.ts/ })).toBeVisible();

  await trigger.click();
  const search = page.getByRole('combobox', { name: 'Search all checkouts' });
  await expect(search).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await trigger.click();
  await page.getByRole('button', { name: 'Browse repositories' }).click();
  const picker = page.getByRole('dialog', { name: 'Switch checkout' });
  await page.evaluate((repo) => window.mock.publish(repo), streamedRepo);
  await expect(picker.getByRole('button', { name: /^api / })).toBeHidden();
  await page.getByRole('button', { name: /C:\\Work\\web-app/ }).click();
  await expect(trigger).toContainText('t3/nav-polish');
  await page.getByRole('option', { name: /C:\\Work\\web-app/ }).click();
  await expect(trigger).toContainText('main');
  await expect(trigger).toContainText('Work');
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.at(-1))).toBe('work-main');

  await trigger.click();
  await page.getByRole('button', { name: 'Browse repositories' }).click();
  await expect(picker.getByRole('button', { name: /^api / })).toBeVisible();
  await page.getByRole('button', { name: 'Back to checkouts' }).click();
  await search.fill('t3/nav-polish');
  await search.press('Enter');
  await expect(trigger).toContainText('t3/nav-polish');
  await expect.poll(() => page.evaluate(() => window.mock.preferences.selectedCheckout)).toBe('agent');

  await page.getByRole('button', { name: 'Open in' }).click();
  await expect(page.getByRole('textbox', { name: 'Checkout path' })).toHaveValue(firstRepo.checkouts[1].path);
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('settings');
  await page.keyboard.press('Enter');
  await page.getByLabel('Theme').selectOption('light');
  await page.getByLabel('Colorblind diff colors').check();
  await expect(page.locator('.shell')).toHaveAttribute('data-theme', 'light');
  await expect(page.locator('.shell')).toHaveAttribute('data-colorblind', 'true');
  await page.setViewportSize({ width: 720, height: 480 });
  await expect.poll(() => page.evaluate(() => window.mock.preferences.colorblindDiff)).toBe('true');
  await page.getByRole('button', { name: 'What’s new' }).click();
  await expect(page.getByRole('heading', { name: 'What’s new' })).toBeVisible();
  await page.getByRole('region', { name: 'Current changes' }).getByRole('button', { name: /web-app · t3\/nav-polish/ }).click();
  await page.getByRole('tab', { name: /Changes/ }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'History' })).toBeFocused();
  await expect(page.getByRole('tabpanel').getByRole('heading', { name: 'Build navigation' })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tabpanel').getByRole('button', { name: /src/ })).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('hide current repository');
  await page.keyboard.press('Enter');
  await expect(trigger).toHaveAttribute('title', duplicateRepo.checkouts[0].path);
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const hidden = page.getByRole('region', { name: 'Hidden repositories' });
  await expect(hidden).toContainText('web-app');
  await hidden.getByRole('button', { name: 'Show repository' }).click();
  await expect(hidden).toBeHidden();
  await page.evaluate(() => window.mock.finish());
});
