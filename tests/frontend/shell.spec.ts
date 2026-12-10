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
  workReads: string[][];
  patchReads: number;
  preferences: Record<string, string>;
  cloneRequest?: { remote: string; parent: string; name: string };
  finishClone: (outcome: CloneResult) => void;
  finishDownload: () => void;
  marks: Record<string, string>;
  viewedCalls: number;
  blobReads: number;
  releaseWork: () => void;
};

declare global {
  interface Window { mock: MockControls }
}

/** The title of the header's branch button: the folder it speaks for. */
const folder = (path: string) => `The branch of this folder · ${path}`;

/** Opens the search of every checkout from the header's repository menu. */
async function openSearch(page: Page) {
  await page.locator('.repo-trigger').click();
  await page.getByRole('dialog', { name: 'Recent work' }).getByRole('button', { name: /^Search / }).click();
}

interface MockOptions {
  /** The commit's source file starts unread instead of reviewed. */
  unreadCommit?: boolean;
  /** Review states by path, as the store would report them. */
  states?: Record<string, string>;
  /** The reviewed version Git still has, by path. */
  reviewed?: Record<string, string>;
  /** A second uncommitted file, new and untracked. */
  extraFile?: boolean;
  /** Recent work waits for releaseWork(). */
  holdWork?: boolean;
}

async function mockTransport(page: Page, cached: boolean, saved: Record<string, string> = {}, options: MockOptions = {}) {
  await page.addInitScript(({ root, firstRepo, duplicateRepo, status, cached, saved, options }) => {
    let roots = cached ? [root] : [];
    const repositories = cached ? [firstRepo, duplicateRepo] : [];
    const preferences: Record<string, string> = cached ? { selectedCheckout: 'agent', theme: 'dark', ...saved } : {};
    const statusReads: string[] = [];
    const workReads: string[][] = [];
    let patchReads = 0;
    let files = options.extraFile ? [...status.files, { path: 'src/header.ts', index: '?', worktree: '?', kind: 'untracked' as const }] : status.files;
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
    const base = '5'.repeat(40);
    const encode = (text: string) => Array.from(new TextEncoder().encode(text));
    const decode = (bytes: number[]) => new TextDecoder().decode(Uint8Array.from(bytes));
    // Review states by path, as the store reports them; marking changes them.
    const marks: Record<string, string> = {
      'src/nav.ts': options.unreadCommit ? 'unseen' : 'seen', ...options.states,
    };
    let viewedCalls = 0;
    let blobReads = 0;
    let releaseWork = () => {};
    const held = options.holdWork ? new Promise<void>((resolve) => { releaseWork = resolve; }) : undefined;
    const identityOf = (path: string) => ({
      path: encode(path), old_path: null, kind: 'modified' as const,
      before: { oid: base, mode: 0o100644 }, after: { oid: path.length.toString(16).padStart(40, 'a'), mode: 0o100644 },
    });
    const pageFile = (path: string, source: 'base' | 'untracked' | 'committed', generated = false) => ({
      path: encode(path), oldPath: null, status: source === 'untracked' ? 'added' as const : 'modified' as const, source,
      identity: source === 'committed' ? identityOf(path) : null,
      state: (marks[path] ?? 'unseen') as 'unseen' | 'seen' | 'changedSinceSeen',
      generated, beforeBaseline: false, reviewedBlob: options.reviewed?.[path] ?? null,
    });
    // Everything the agent's branch changed against main: its uncommitted
    // files, then one commit with a source file and a lockfile.
    const pageOf = (id: string) => {
      if (id !== 'agent') return { head: oid, base: null, before: oid, sections: [], toReview: 0, truncated: false };
      const sections = [
        ...files.length ? [{ kind: 'uncommitted' as const, files: files.map((file) => pageFile(file.path, file.kind === 'untracked' ? 'untracked' : 'base')) }] : [],
        { kind: 'commit' as const, commit: { oid, parents: [base], author_name: 'Fixture', author_email: '', authored_at: Math.floor(Date.now() / 1000) - 3600, subject: 'Build navigation' },
          files: [pageFile('src/nav.ts', 'committed'), pageFile('package-lock.json', 'committed', true)] },
      ];
      const toReview = sections.reduce((total, section) => total + section.files.filter((file) => !file.generated && file.state !== 'seen').length, 0);
      return { head: oid, base: 'main', before: base, sections, toReview, truncated: false };
    };
    window.__IGC_TEST_REVIEW__ = {
      history: async () => ({ tip: oid, commits: [{ oid, parents: [], author_name: 'Fixture', author_email: '', authored_at: 1, subject: 'Build navigation' }], next_offset: null }),
      refs: async () => ({ refs: [], has_more: false }),
      rangeFiles: async () => ({ range: { before: null, after: oid }, files: [] }),
      tree: async () => ({ commit: oid, entries: [{ name: [115, 114, 99], oid, mode: 0o040000, kind: 'directory' }] }),
      file: async () => ({ metadata: { size: 0, too_large: false, binary: false, lfs: null, line_endings: 'none' }, bytes: new TextEncoder().encode('one\ntwo\nthree, new\n') }),
      blob: async () => {
        blobReads += 1;
        return { metadata: { size: 0, too_large: false, binary: false, lfs: null, line_endings: 'none' }, bytes: new TextEncoder().encode('one\ntwo\nthree\n') };
      },
      patch: async (_checkout, _scope, path) => {
        patchReads += 1;
        const name = decode(path);
        return {
          metadata: { change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false, review_identity: identityOf(name) },
          bytes: new TextEncoder().encode(`diff --git a/${name} b/${name}\n--- a/${name}\n+++ b/${name}\n@@ -1 +1 @@\n-before\n+after\n`),
        };
      },
      setViewed: async (_checkout, identity, viewed) => {
        viewedCalls += 1;
        const state = viewed ? 'seen' : 'unseen';
        marks[decode(identity.path)] = state;
        return state;
      },
      page: async (id) => pageOf(id),
      sync: async () => {},
      open: async () => {},
      // The agent checkout holds the only work, changed 12 minutes ago. It
      // counts what its page counts.
      recentWork: async (ids, update) => {
        workReads.push(ids);
        await held;
        for (const id of ids) {
          const count = id === 'agent' ? files.length : 0;
          update({
            checkoutId: id, branch: id === 'agent' ? status.branch : 'main', head: '42', toReview: pageOf(id).toReview, uncommitted: count,
            firstUncommitted: count ? files[0].path : null, subject: 'Build navigation',
            lastChanged: Math.floor(Date.now() / 1000) - 12 * 60,
          });
        }
        return true;
      },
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
      workReads,
      get patchReads() { return patchReads; },
      get viewedCalls() { return viewedCalls; },
      get blobReads() { return blobReads; },
      releaseWork: () => releaseWork(),
      marks,
      preferences,
    };
  }, { root, firstRepo, duplicateRepo, status, cached, saved, options });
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
  await expect(page.getByRole('region', { name: 'Diff for src/header.ts' }).locator('.viewport:not(.waiting)')).toBeVisible();
  // A refresh rereads the file on screen in place and reads the new one: two reads, no remount.
  await expect.poll(() => page.evaluate(() => window.mock.patchReads)).toBe(initialReads + 2);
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
  await expect(page.locator('.repo-trigger')).toHaveText('web-app');
  await expect(page.locator('.branch-trigger .branch')).toHaveText('main');
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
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
  await expect(page.locator('.branch-trigger')).toHaveAttribute('title', folder(path));
  await expect(page.locator('.repo-trigger')).toBeFocused();
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.cloneParent)).toBe('C:\\My Projects');
});

test('palette clone lets review switch, reports incomplete files, and deduplicates discovery', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  await mockTransport(page, true);
  const trigger = page.locator('.repo-trigger');
  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.branch-trigger');
  await expect(folderOf).toHaveAttribute('title', folder(firstRepo.checkouts[1].path));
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
  await openSearch(page);
  const search = page.getByRole('combobox', { name: 'Search all checkouts' });
  await search.fill(duplicateRepo.path);
  await search.press('Enter');
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.path));
  await page.evaluate((repo) => window.mock.publish(repo), cloneRepo);
  await page.evaluate((repository) => window.mock.finishClone({
    kind: 'complete', root: { id: 2, path: repository.path, checkoutOnly: true }, repository,
  }), cloneRepo);
  const open = page.getByRole('button', { name: 'Open repository' });
  await expect(open).toBeVisible();
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.path));
  await open.click();
  await expect(folderOf).toHaveAttribute('title', folder(cloneRepo.path));
  await expect(trigger).toBeFocused();
  await openSearch(page);
  await search.fill(cloneRepo.path);
  await expect(page.getByRole('option')).toHaveCount(1);
});

test('restores cached identity, searches and browses exact checkouts, and applies updates in place', async ({ page }) => {
  await mockTransport(page, true);
  const trigger = page.locator('.repo-trigger');
  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.branch-trigger');
  await expect(branch).toHaveText('t3/nav-polish');
  await expect(trigger).toHaveText('web-app (in Projects)');
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeVisible();
  const file = page.locator('[data-wrap$="src/layout.ts"] .fold');
  await expect(file).toBeVisible();
  const originalPosition = await file.boundingBox();
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(page.getByRole('button', { name: /1 file updated/ })).toBeVisible();
  expect(await file.boundingBox()).toEqual(originalPosition);
  await expect(page.locator('[data-wrap$="src/header.ts"] .fold')).toBeHidden();
  await page.keyboard.press('r');
  await expect(page.locator('[data-wrap$="src/header.ts"] .fold')).toBeVisible();

  await openSearch(page);
  const search = page.getByRole('combobox', { name: 'Search all checkouts' });
  await expect(search).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await openSearch(page);
  await page.getByRole('button', { name: 'Browse repositories' }).click();
  const picker = page.getByRole('dialog', { name: 'Switch checkout' });
  await page.evaluate((repo) => window.mock.publish(repo), streamedRepo);
  await expect(picker.getByRole('button', { name: /^api / })).toBeHidden();
  await page.getByRole('button', { name: /C:\\Work\\web-app/ }).click();
  await expect(branch).toHaveText('t3/nav-polish');
  await page.getByRole('option', { name: /C:\\Work\\web-app/ }).click();
  await expect(branch).toHaveText('main');
  await expect(trigger).toHaveText('web-app (in Work)');
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.at(-1))).toBe('work-main');

  await openSearch(page);
  await page.getByRole('button', { name: 'Browse repositories' }).click();
  await expect(picker.getByRole('button', { name: /^api / })).toBeVisible();
  await page.getByRole('button', { name: 'Back to checkouts' }).click();
  await search.fill('t3/nav-polish');
  await search.press('Enter');
  await expect(branch).toHaveText('t3/nav-polish');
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
  // A narrow window keeps the rail, and its Work button opens the list as a menu.
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeHidden();
  await page.getByRole('button', { name: 'Show recent work, 1 to review' }).click();
  await page.getByRole('dialog', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ }).click();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.sidebar)).toBeUndefined();
  await page.getByRole('tab', { name: /Review/ }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'History' })).toBeFocused();
  await expect(page.getByRole('tabpanel').getByRole('heading', { name: 'Build navigation' })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tabpanel').getByRole('button', { name: /src/ })).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('hide current repository');
  await page.keyboard.press('Enter');
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.checkouts[0].path));
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const hidden = page.getByRole('region', { name: 'Hidden repositories' });
  await expect(hidden).toContainText('web-app');
  await hidden.getByRole('button', { name: 'Show repository' }).click();
  await expect(hidden).toBeHidden();
  await page.evaluate(() => window.mock.finish());
});

test('Recent work lists what there is to review and opens the row or the repository', async ({ page }) => {
  await mockTransport(page, true);
  const side = page.getByRole('complementary', { name: 'Recent work' });
  await expect(side.getByRole('heading', { name: 'Recent work' })).toBeVisible();
  await expect(side.getByText('1 to review', { exact: true })).toBeVisible();
  // One call reads each repository's checkouts together, the main folder first.
  await expect.poll(() => page.evaluate(() => window.mock.workReads[0])).toEqual(['main', 'agent', 'work-main']);

  const heading = side.getByRole('button', { name: /^web-app in Projects/ });
  await expect(heading).toHaveAttribute('title', `Open the main folder · ${firstRepo.path}`);
  await expect(heading).toContainText('main');
  const row = side.getByRole('button', { name: /^nav-polish/ });
  await expect(row).toHaveText(/nav-polish\s*12 min\s*1 to review · 1 uncommitted/);
  await expect(row).toHaveAttribute('aria-current', 'true');
  await expect(row.locator('.tool')).toHaveText('T');
  await expect(side.getByRole('button', { name: 'Older uncommitted work' })).toBeHidden();

  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.branch-trigger');
  await heading.click();
  await expect(folderOf).toHaveAttribute('title', folder(firstRepo.path));
  await expect(branch).toHaveText('main');
  await expect(heading).toHaveAttribute('aria-current', 'true');
  await expect.poll(() => page.evaluate(() => window.mock.preferences.selectedCheckout)).toBe('main');
  await row.click();
  await expect(branch).toHaveText('t3/nav-polish');

  // A repository with nothing to review waits behind a folded line.
  const other = side.getByRole('button', { name: 'Other repositories 1' });
  await expect(other).toHaveAttribute('aria-expanded', 'false');
  await other.click();
  await side.getByRole('button', { name: /^web-app \(in Work\)/ }).click();
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.path));

  // A second file changes what the row says without a new catalog read.
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(row).toContainText('2 to review · 2 uncommitted');
  await expect(side.getByText('1 to review', { exact: true })).toBeVisible();
});

test('the sidebar opens as it was left, and the header menus work beside the rail', async ({ page }) => {
  await mockTransport(page, true, { sidebar: 'collapsed' });
  const side = page.getByRole('complementary', { name: 'Recent work' });
  const rail = page.getByRole('navigation', { name: 'Workspace' });
  await expect(rail).toBeVisible();
  await expect(side).toBeHidden();
  const work = rail.getByRole('button', { name: 'Show recent work, 1 to review' });
  await expect(work).toHaveText(/1\s*Work/);
  await expect(rail.getByRole('button', { name: 'Settings' })).toHaveText('Settings');
  expect((await rail.boundingBox())?.width).toBe(64);

  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.branch-trigger');
  await page.locator('.repo-trigger').click();
  const menu = page.getByRole('dialog', { name: 'Recent work' });
  await expect(menu.getByRole('button', { name: /^nav-polish/ })).toHaveAttribute('aria-current', 'true');
  await menu.getByRole('button', { name: /^web-app in Projects/ }).click();
  await expect(menu).toBeHidden();
  await expect(branch).toHaveText('main');
  await page.locator('.repo-trigger').click();
  await expect(menu.getByRole('button', { name: 'Search 1 other repository…' })).toBeVisible();
  await menu.getByRole('button', { name: /^nav-polish/ }).click();
  await expect(branch).toHaveText('t3/nav-polish');

  await folderOf.click();
  const folderMenu = page.getByRole('dialog', { name: 'Branch of this folder' });
  await expect(folderMenu).toContainText(firstRepo.checkouts[1].path);
  await expect(folderMenu).toContainText('On t3/nav-polish');
  await expect(folderMenu).toContainText('Only this folder would change.');
  await expect(folderMenu).toContainText('1 other branch of web-app is open in its own folder.');
  await folderMenu.getByRole('button', { name: 'Show the folders of web-app' }).click();
  const picker = page.getByRole('dialog', { name: 'Switch checkout' });
  await expect(picker.getByRole('option')).toHaveCount(2);
  await page.keyboard.press('Escape');

  await work.click();
  await expect(side).toBeVisible();
  await expect(rail).toBeHidden();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.sidebar)).toBe('open');
  await side.getByRole('button', { name: 'Hide sidebar' }).click();
  await expect(rail).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.sidebar)).toBe('collapsed');
  await page.keyboard.press('Control+\\');
  await expect(side).toBeVisible();
  await page.evaluate(() => window.mock.finish());
});

test('the sidebar is open on first run', async ({ page }) => {
  await mockTransport(page, true);
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Workspace' })).toBeHidden();
  expect(await page.evaluate(() => window.mock.preferences.sidebar)).toBeUndefined();
});

/** The section headings of the Review page, top to bottom. */
const sectionTitles = (page: Page) => page.locator('.sec .title').allTextContents();

test('Review is one page beside the sidebar: Uncommitted, then each commit, generated files folded', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true });
  // Two columns: the sidebar and the page. No file list.
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeVisible();
  await expect(page.locator('.file-list')).toHaveCount(0);
  await expect(page.getByRole('tab', { name: /^Review/ })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tab')).toHaveText(['Review2', 'History', 'Files']);
  await expect.poll(() => sectionTitles(page)).toEqual(['Uncommitted', 'Build navigation']);
  const column = await page.locator('.review-column').boundingBox();
  const side = await page.getByRole('complementary', { name: 'Recent work' }).boundingBox();
  expect(column && side && Math.round(column.x) >= Math.round(side.x + side.width) - 1).toBe(true);
  expect(column && Math.round(column.x + column.width)).toBe(1280);

  // Every file is on the page under its own header; the lockfile folds under one line.
  await expect(page.getByRole('region', { name: 'Diff for src/layout.ts' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Diff for src/nav.ts' })).toBeVisible();
  const generated = page.getByRole('button', { name: /1 generated file/ });
  await expect(generated).toHaveAttribute('aria-expanded', 'false');
  await expect(generated).toContainText('package-lock.json');
  await expect(page.getByRole('region', { name: 'Diff for package-lock.json' })).toHaveCount(0);
  await expect(page.locator('.file-chip')).toHaveText('File 1 of 2 · layout.ts');
  // The row in Recent work counts the same files as the tab.
  await expect(page.getByRole('button', { name: /^nav-polish/ })).toContainText('2 to review · 1 uncommitted');
  await page.screenshot({ path: info.outputPath('review-dark.png') });
  await generated.click();
  await expect(page.getByRole('region', { name: 'Diff for package-lock.json' })).toBeVisible();
  await expect(page.locator('.file-chip')).toHaveText('File 1 of 2 · layout.ts');


  await page.getByRole('region', { name: 'Diff for package-lock.json' }).locator('.viewport:not(.waiting)').waitFor();
  await page.screenshot({ path: info.outputPath('review-generated-dark.png') });
});

test('the Review page in the light theme', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, { theme: 'light' }, { unreadCommit: true });
  await expect(page.getByRole('region', { name: 'Diff for src/nav.ts' }).locator('.viewport:not(.waiting)')).toBeVisible();
  await page.screenshot({ path: info.outputPath('review-light.png') });
});

test('Mark reviewed folds the file, moves on, and a finished commit folds to one line', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true, extraFile: true });
  const layout = page.locator('[data-wrap$="src/layout.ts"]');
  const chip = page.locator('.file-chip');
  const tab = page.getByRole('tab', { name: /^Review/ });
  await expect(tab).toHaveText('Review3');
  await layout.getByRole('button', { name: 'Mark layout.ts reviewed' }).click();
  // The file folds where it stands and the page moves on to the next unread file.
  await expect(layout.getByRole('button', { name: 'layout.ts is reviewed. Mark as not reviewed' })).toBeVisible();
  await expect(layout.getByRole('region')).toHaveCount(0);
  await expect(chip).toHaveText('File 1 of 2 · header.ts');
  await expect(tab).toHaveText('Review2');
  expect(await page.evaluate(() => window.mock.marks['src/layout.ts'])).toBe('seen');
  const uncommitted = page.locator('.sec', { hasText: 'Uncommitted' }).getByRole('button');
  await expect(uncommitted).toHaveAttribute('aria-expanded', 'true');
  // An uncommitted file is marked on the version its diff showed.
  await page.locator('[data-wrap$="src/header.ts"]').getByRole('button', { name: 'Mark header.ts reviewed' }).click();
  // Every file in it is reviewed, so the section folds to one line.
  await expect(uncommitted).toHaveAttribute('aria-expanded', 'false');
  await expect(uncommitted).toContainText('2 files reviewed');
  await expect(chip).toHaveText('File 1 of 1 · nav.ts');

  const nav = page.locator('[data-wrap$="src/nav.ts"]');
  await nav.getByRole('button', { name: 'Mark nav.ts reviewed' }).click();
  const commit = page.locator('.sec', { hasText: 'Build navigation' }).getByRole('button');
  await expect(commit).toHaveAttribute('aria-expanded', 'false');
  await expect(commit).toContainText('1 file reviewed');
  await expect(chip).toHaveText('All 3 files reviewed');
  await expect(tab).toHaveText('Review');
  // With everything read, the page says what is left to do here.
  await expect(page.getByRole('status').filter({ hasText: 'All 3 files are reviewed' }))
    .toContainText('2 files are not committed yet. Commit at the top right commits them.');
  // Marking asks Recent work to count again: with nothing left to review, the row leaves the list.
  await expect(page.getByRole('complementary', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ })).toHaveCount(0, { timeout: 10_000 });

  // Unfolding the commit and unmarking brings the file back.
  await commit.click();
  await nav.getByRole('button', { name: 'nav.ts is reviewed. Mark as not reviewed' }).click();
  await expect(chip).toHaveText('File 1 of 1 · nav.ts');
  await expect(nav.getByRole('region', { name: 'Diff for src/nav.ts' })).toBeVisible();
  await expect(page.getByRole('complementary', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ }))
    .toContainText('1 to review · 2 uncommitted', { timeout: 10_000 });
});

test('opening and scrolling mark nothing: marking is explicit', async ({ page }) => {
  await mockTransport(page, true, {}, { unreadCommit: true });
  await expect(page.getByRole('region', { name: 'Diff for src/nav.ts' }).locator('.viewport:not(.waiting)')).toBeVisible();
  await page.waitForTimeout(1500);
  expect(await page.evaluate(() => window.mock.viewedCalls)).toBe(0);
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('settings');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Mark diffs viewed after opening them')).toHaveCount(0);
});

test('J and K step between files, and the file menu jumps to one', async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 420 });
  await mockTransport(page, true, {}, { unreadCommit: true });
  const chip = page.locator('.file-chip');
  await expect(chip).toHaveText('File 1 of 2 · layout.ts');
  const scroller = page.locator('.page-scroll');
  await page.locator('body').click({ position: { x: 5, y: 300 } });
  await page.keyboard.press('j');
  await expect(chip).toHaveText('File 1 of 2 · layout.ts');
  await page.keyboard.press('j');
  await expect(chip).toHaveText('File 2 of 2 · nav.ts');
  // The file reaches the top of the page, unless the page ends first.
  const reached = () => page.locator('[data-wrap$="src/nav.ts"]').evaluate((element) => {
    const box = element.closest('.page-scroll')!;
    const top = element.getBoundingClientRect().top - box.getBoundingClientRect().top;
    return box.scrollTop > 0 && (top <= 1 || box.scrollTop + box.clientHeight >= box.scrollHeight - 1);
  });
  await expect.poll(reached).toBe(true);
  await page.keyboard.press('k');
  await expect(chip).toHaveText('File 1 of 2 · layout.ts');
  expect(await scroller.evaluate((element) => element.scrollTop)).toBeLessThan(200);

  await chip.click();
  const menu = page.getByRole('dialog', { name: 'Files in this review' });
  await expect(menu.getByRole('heading')).toHaveText(['Uncommitted', 'Build navigation']);
  await expect(menu.getByText('package-lock.json')).toHaveCount(0);
  await menu.getByRole('button', { name: /^nav\.ts/ }).click();
  await expect(menu).toBeHidden();
  await expect(chip).toHaveText('File 2 of 2 · nav.ts');
  await expect.poll(reached).toBe(true);
  // J and K stay out of the way while typing.
  await page.keyboard.press('Control+k');
  await page.keyboard.type('jk');
  await expect(page.getByRole('searchbox', { name: 'Search commands' })).toHaveValue('jk');
});

test('a file changed since it was reviewed comes back, and shows only what is new when Git has the old version', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, {
    states: { 'src/layout.ts': 'changedSinceSeen', 'src/nav.ts': 'changedSinceSeen' },
    reviewed: { 'src/nav.ts': 'b'.repeat(40) },
  });
  const layout = page.locator('[data-wrap$="src/layout.ts"]');
  const nav = page.locator('[data-wrap$="src/nav.ts"]');
  await expect(layout.locator('.changed')).toContainText('Changed since you read it');
  await expect(nav.locator('.changed')).toContainText('Changed since you read it');
  // Reviewed while uncommitted: Git never had that version, so the whole change shows.
  await expect(layout.getByRole('button', { name: /Show only what is new|Only new/ })).toHaveCount(0);
  const onlyNew = nav.getByRole('button', { name: 'Show only what is new' });
  await onlyNew.click();
  await expect(nav.getByText('Only what changed since you reviewed this file.')).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.blobReads)).toBe(2);
  await expect(nav.getByRole('button', { name: 'Show the whole change' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('.file-chip')).toHaveText('File 1 of 2 · layout.ts');
  await page.locator('.file-chip').click();
  await expect(page.getByRole('dialog', { name: 'Files in this review' }).getByText('Changed since you read it')).toHaveCount(2);
});

test('the Recent work menu fills in when it was opened before the first read finished', async ({ page }) => {
  await mockTransport(page, true, { sidebar: 'collapsed' }, { holdWork: true });
  await page.locator('.repo-trigger').click();
  const menu = page.getByRole('dialog', { name: 'Recent work' });
  await expect(menu.getByText('Checking your folders…')).toBeVisible();
  await page.evaluate(() => window.mock.releaseWork());
  await expect(menu.getByRole('button', { name: /^nav-polish/ })).toBeVisible();
  await expect(menu.getByText('Checking your folders…')).toHaveCount(0);
});

test('the last commit and its Undo stay after a trip to History', async ({ page }) => {
  await page.addInitScript(() => {
    const receipt = { oid: 'abcdef1234567890', subject: 'Polish the navigation', message: 'Polish the navigation', hookWarnings: [] };
    const bytes = (text: string) => [...new TextEncoder().encode(text)];
    window.__IGC_TEST_COMMIT__ = {
      prepare: async (_id, files) => ({
        id: 1,
        files: files.map((item) => ({ path: bytes(item.file.path), staged: false, patches: [{ source: 'untracked' as const, text: '+x\n' }] })),
      }),
      confirm: async () => ({ state: 'complete', receipt }),
      rewrite: async () => null,
    };
  });
  await mockTransport(page, true, {}, {});
  await page.locator('.page-bar .commit-button').click();
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await commit.getByLabel('Summary').fill('Polish the navigation');
  await commit.getByRole('button', { name: 'Commit', exact: true }).click();
  const last = page.getByRole('region', { name: 'Last commit' });
  await expect(last).toContainText('Polish the navigation');
  await expect(last.getByRole('button', { name: 'Undo', exact: true })).toBeVisible();
  await page.getByRole('tab', { name: 'History' }).click();
  await page.getByRole('tab', { name: /Review/ }).click();
  await expect(last.getByRole('button', { name: 'Undo', exact: true })).toBeVisible();
});
