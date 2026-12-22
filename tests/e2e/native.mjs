import assert from 'node:assert/strict';
import { execFile, spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:net';
import path from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { promisify } from 'node:util';
import { chromium, expect } from '@playwright/test';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { build } from 'vite';
import { git, loadManifest, put, temp } from '../fixtures/common.mjs';
import { checkReview, reviewFixture } from './native-review.mjs';
import { checkCleanup, cleanupFixture } from './native-cleanup.mjs';
import { checkEveryday, everydayFixture } from './native-everyday.mjs';

const project = fileURLToPath(new URL('../../', import.meta.url));
const here = path.join(project, 'tests', 'e2e');
const fixtureScripts = path.join(project, 'tests', 'fixtures');
const exec = promisify(execFile);
const timeout = { build: 900_000, fixture: 120_000, launch: 30_000, ipc: 30_000, watch: 8_000, cleanup: 10_000 };
const watchFile = 'native-e2e-watch.txt';
const usage = 'Usage: node tests/e2e/native.mjs [--exe <debug.exe>] [--visible] [--cleanup | --review | --everyday | --ui [--screenshots <folder>] | --read-only-root <path> | --live-repo <owner/getcontext-native-verification-ID> | --live-handoff[=t3|=codex]]';

function options(args) {
  let executable;
  let ui = false;
  let review = false;
  let cleanupOnly = false;
  let everyday = false;
  let visible = false;
  let readOnlyRoot;
  let screenshots;
  let liveRepo;
  let liveHandoff = false;
  while (args.length > 0) {
    const option = args.shift();
    if (option === '--exe' && !executable && args[0] && !args[0].startsWith('--')) {
      executable = path.resolve(args.shift());
    } else if (option === '--cleanup' && !cleanupOnly) {
      cleanupOnly = true;
    } else if (option === '--visible' && !visible) {
      visible = true;
    } else if (option === '--everyday' && !everyday) {
      everyday = true;
    } else if (option === '--review' && !review) {
      review = true;
    } else if (option === '--ui' && !ui) {
      ui = true;
    } else if (option === '--read-only-root' && !readOnlyRoot && args[0] && !args[0].startsWith('--')) {
      readOnlyRoot = path.resolve(args.shift());
    } else if (option === '--screenshots' && !screenshots && args[0] && !args[0].startsWith('--')) {
      screenshots = path.resolve(args.shift());
    } else if (option === '--live-repo' && !liveRepo && /^[\w-]+\/getcontext-native-verification-[\w-]+$/.test(args[0] ?? '')) {
      liveRepo = args.shift();
    } else if (/^--live-handoff(?:=(t3|codex))?$/.test(option) && !liveHandoff) {
      liveHandoff = option.split('=')[1] ?? 'both';
    } else {
      throw new Error(usage);
    }
  }
  if ([ui, review, everyday, cleanupOnly, readOnlyRoot, liveRepo, liveHandoff].filter(Boolean).length > 1 || (screenshots && !ui)) throw new Error(usage);
  // Moving, minimizing and restoring the window needs the real desktop.
  if (ui || liveHandoff) visible = true;
  return { executable, visible, ui, review, everyday, cleanupOnly, readOnlyRoot, screenshots, liveRepo, liveHandoff };
}

function deadline(promise, milliseconds, label) {
  const timer = new AbortController();
  return Promise.race([
    promise,
    pause(milliseconds, undefined, { signal: timer.signal }).then(() => {
      throw new Error(`${label} exceeded ${milliseconds} ms`);
    }),
  ]).finally(() => timer.abort());
}

async function until(check, milliseconds, label) {
  const end = performance.now() + milliseconds;
  while (performance.now() < end) {
    const value = await deadline(check(), Math.max(1, end - performance.now()), label);
    if (value) return value;
    await pause(100);
  }
  throw new Error(`${label} exceeded ${milliseconds} ms`);
}

function stopTree(child) {
  if (!child?.pid || child.exitCode !== null || child.signalCode !== null) return;
  const taskkill = path.join(process.env.SystemRoot, 'System32', 'taskkill.exe');
  const result = spawnSync(taskkill, ['/PID', String(child.pid), '/T', '/F'], {
    timeout: timeout.cleanup, windowsHide: true, stdio: 'ignore',
  });
  // The process can exit between checking the handle and taskkill opening it.
  if (result.status !== 0) child.kill();
}

function exitOf(child) {
  return new Promise((resolve, reject) => {
    child.once('exit', resolve);
    child.once('error', reject);
  });
}

async function runNode(args, { label, limit, env = process.env, capture = false, quiet = false }) {
  const child = spawn(process.execPath, args, {
    cwd: project, env, windowsHide: true,
    stdio: ['ignore', capture ? 'pipe' : quiet ? 'ignore' : 'inherit', quiet ? 'ignore' : 'inherit'],
  });
  let stdout = '';
  child.stdout?.setEncoding('utf8').on('data', (chunk) => { stdout += chunk; });
  // Close waits for the generator's manifest line to flush through the pipe.
  const done = new Promise((resolve, reject) => {
    child.once('close', resolve);
    child.once('error', reject);
  });
  try {
    const code = await deadline(done, limit, label);
    assert.equal(code, 0, `${label} failed (${code ?? 'terminated'})`);
    return stdout.trim();
  } finally {
    stopTree(child);
  }
}

async function debugBuild() {
  const target = path.join(project, 'src-tauri', 'target');
  const cli = path.join(project, 'node_modules', '@tauri-apps', 'cli', 'tauri.js');
  await runNode([cli, 'build', '--debug', '--no-bundle'], {
    label: 'Debug Tauri build', limit: timeout.build, env: { ...process.env, CARGO_TARGET_DIR: target },
  });
  return path.join(target, 'debug', 'getcontext.exe');
}

async function localPort() {
  const server = createServer();
  try {
    await new Promise((resolve, reject) => {
      server.once('error', reject);
      server.listen(0, '127.0.0.1', resolve);
    });
    return server.address().port;
  } finally {
    if (server.listening) await new Promise((resolve) => server.close(resolve));
  }
}

/**
 * A fake GitHub CLI for the pull request walk: it answers the few commands the app runs and records them.
 * It never reaches GitHub. The app finds it first on its PATH as gh.cmd.
 */
const fakeGhScript = String.raw`
import { readFileSync, writeFileSync } from 'node:fs';
const file = new URL('./state.json', import.meta.url);
const state = JSON.parse(readFileSync(file, 'utf8'));
const args = process.argv.slice(2);
state.calls.push(args);
const save = () => writeFileSync(file, JSON.stringify(state));
const option = (name) => args[args.indexOf(name) + 1];
const input = () => readFileSync(0, 'utf8');
const json = () => ({ ...state.pullRequest, state: 'OPEN', isDraft: false, statusCheckRollup: [], isCrossRepository: false });
save();
// gh exits with 4 when it needs a sign-in.
if (!state.signedIn) { process.stderr.write('To get started with GitHub CLI, please run:  gh auth login\n'); process.exit(4); }
if (args[0] === 'repo' && args[1] === 'view') {
  process.stdout.write(JSON.stringify({ name: 'shop', owner: { login: 'fixture' }, url: 'https://github.invalid/fixture/shop',
    isFork: false, parent: null, isInOrganization: false }));
} else if (args[0] === 'pr' && args[1] === 'list') {
  process.stdout.write(JSON.stringify(state.pullRequest?.head === option('--head') ? [json()] : []));
} else if (args[0] === 'pr' && args[1] === 'view' && args.includes('--web')) {
  // Records the call; nothing opens.
} else if (args[0] === 'pr' && args[1] === 'view') {
  if (!state.pullRequest) { process.stderr.write('no pull requests found for branch "' + args[2] + '"\n'); process.exit(1); }
  process.stdout.write(JSON.stringify(json()));
} else if (args[0] === 'pr' && args[1] === 'create') {
  const number = 7;
  state.pullRequest = { number, title: option('--title'), body: input(), url: 'https://github.invalid/fixture/pull/' + number,
    head: option('--head'), base: option('--base') };
  save();
  process.stdout.write(state.pullRequest.url + '\n');
} else if (args[0] === 'pr' && args[1] === 'edit') {
  state.pullRequest = { ...state.pullRequest, title: option('--title'), body: input() };
  save();
} else {
  process.stderr.write('fake gh: unsupported command\n');
  process.exit(2);
}
`;

async function fakeGh(appData) {
  const dir = path.join(appData, 'fake-gh');
  await mkdir(dir, { recursive: true });
  await writeFile(path.join(dir, 'gh.mjs'), fakeGhScript);
  await writeFile(path.join(dir, 'gh.cmd'), `@"${process.execPath}" "%~dp0gh.mjs" %*\r\n`);
  const file = path.join(dir, 'state.json');
  const write = (state) => writeFile(file, JSON.stringify(state));
  await write({ signedIn: false, pullRequest: null, calls: [] });
  return {
    dir,
    read: async () => JSON.parse(await readFile(file, 'utf8')),
    signIn: async () => write({ ...JSON.parse(await readFile(file, 'utf8')), signedIn: true }),
  };
}

function appEnvironment(fixture, appData, profile, port, ghDir) {
  const env = Object.fromEntries(Object.entries(process.env)
    .filter(([key]) => !/^(?:GIT_|WEBVIEW2_|GETCONTEXT_TEST_|CODEX_HOME$|PATH$)/i.test(key)));
  const gitControl = path.join(fixture.world, 'git-control');
  const searchPath = Object.entries(process.env).find(([key]) => key.toUpperCase() === 'PATH')?.[1] ?? '';
  return {
    ...env,
    // Unless the caller opted into the live fixture, only the fake gh is used.
    PATH: ghDir ? `${ghDir}${path.delimiter}${searchPath}` : searchPath,
    GETCONTEXT_TEST_APP_DATA: appData,
    GETCONTEXT_TEST_CLEANUP_HOME: fixture.fakeHome,
    WEBVIEW2_USER_DATA_FOLDER: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-address=127.0.0.1 --remote-debugging-port=${port}`,
    CODEX_HOME: path.join(fixture.fakeHome, '.codex'),
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: path.join(gitControl, 'global'),
    GIT_CONFIG_SYSTEM: path.join(gitControl, 'system'),
    GIT_TEMPLATE_DIR: path.join(gitControl, 'empty'),
    GIT_ALLOW_PROTOCOL: 'file',
  };
}

function nativePath(value) {
  return path.win32.normalize(value.replace(/^\\\\\?\\(?=[A-Za-z]:)/, '')).toLowerCase();
}

const pathSet = (values) => values.map(nativePath).sort();

async function probeBundle() {
  const bundle = await build({
    configFile: false, plugins: [svelte({ configFile: false })],
    logLevel: 'silent',
    build: {
      target: 'chrome130', write: false, minify: false,
      lib: { entry: path.join(here, 'native-ipc.mjs'), name: 'getcontextNativeProbe', formats: ['iife'] },
    },
  });
  const [output] = Array.isArray(bundle) ? bundle : [bundle];
  const [chunk] = output.output;
  assert(chunk?.type === 'chunk', 'Expected a bundled IPC probe');
  return chunk.code;
}

async function discover(ipc, fixture, summary) {
  assert.equal((await ipc('getRoots')).length, 0, 'The app database must start with no roots');
  assert.equal((await ipc('listRepositories')).length, 0, 'The catalog must start empty');
  const rootIds = new Set();
  const streamed = [];
  const reportedWarnings = [];
  for (const rootPath of fixture.roots) {
    const root = await ipc('addRoot', rootPath);
    assert.equal(nativePath(root.path), nativePath(rootPath), 'Stored the wrong root');
    rootIds.add(root.id);
    const { result, paths, warnings, candidates } = await ipc('scan', root.id);
    assert(candidates > 0, 'Expected discovery candidates on the Tauri channel');
    assert.equal(paths.length, result.count, 'Streamed repository count differs from the scan result');
    streamed.push(...paths);
    reportedWarnings.push(...warnings);
  }
  summary.scanWarnings = reportedWarnings.length;
  assert.deepEqual(pathSet(reportedWarnings), pathSet([fixture.discovery.brokenGitfile]),
    'Only the fixture with a broken gitfile should trigger a discovery warning');
  assert.equal(rootIds.size, fixture.roots.length, 'Root IDs must be distinct');
  const repos = await ipc('listRepositories');
  const expected = [...fixture.discovery.expectedTopLevel, fixture.discovery.submodule];
  assert.deepEqual(pathSet(streamed), pathSet(expected), 'The discovery stream contained a different set of repositories');
  assert.deepEqual(pathSet(repos.map(({ path }) => path)), pathSet(expected), 'The saved catalog contained a different set of repositories');
  assert(repos.every((repo) => repo.available && repo.rootIds.length === 1 && rootIds.has(repo.rootIds[0])),
    'Each repository must be available and associated with exactly one fixture root');
  summary.repositories = repos.length;
  return (repoPath) => {
    const repo = repos.find(({ path }) => nativePath(path) === nativePath(repoPath));
    assert(repo, 'Expected fixture repository in the catalog');
    return repo;
  };
}

function checkWorktrees(studio, fixture, summary) {
  const registered = Object.entries(fixture.worktrees).filter(([name]) => name !== 'orphan');
  assert.deepEqual(pathSet(studio.checkouts.map(({ path }) => path)),
    pathSet([fixture.repos.studio, ...registered.map(([, tree]) => tree.path)]),
    'Studio checkout paths differ from the exact fixture worktree registrations');
  const byScenario = {};
  for (const [name, tree] of registered) {
    const checkout = studio.checkouts.find(({ path }) => nativePath(path) === nativePath(tree.path));
    assert.equal(checkout.tool, tree.tool, `${name} has the wrong agent label`);
    assert.equal(checkout.branch, tree.branch, `${name} has the wrong branch`);
    assert.equal(checkout.available, name !== 'stale', `${name} has the wrong availability`);
    assert.equal(checkout.locked, name === 'locked', `${name} has the wrong lock state`);
    assert(!checkout.main, `${name} should be a linked checkout`);
    byScenario[name] = checkout;
  }
  assert.equal(studio.checkouts.filter(({ main }) => main).length, 1, 'Expected one main checkout');
  summary.linkedWorktrees = registered.length;
  return byScenario;
}

async function readReviews(ipc, fixture, repo, linked) {
  for (const [name, ahead, behind] of [['ahead', 1, 0], ['behind', 0, 1], ['diverged', 1, 1]]) {
    const status = await ipc('status', repo(fixture.sync[name]).checkouts[0].id);
    assert.equal(status.branch, 'main', `${name} should be on main`);
    assert.equal(status.upstream, 'origin/main', `${name} has the wrong upstream`);
    assert.deepEqual([status.ahead, status.behind], [ahead, behind], `${name} has wrong ahead/behind counts`);
  }
  const status = await ipc('status', linked.dirty.id);
  assert.equal(status.branch, 't3/dirty');
  assert.deepEqual(status.files, [{ path: 'README.md', index: 'M', worktree: 'M', kind: 'ordinary' }]);
  for (const [source, line] of [['staged', '+# Staged content'], ['unstaged', '+# Unstaged content on top']]) {
    const patch = await ipc('patch', linked.dirty.id, 'README.md', source);
    assert.equal(patch.metadata.binary, false);
    assert.equal(patch.metadata.too_large, false);
    assert(patch.text.split(/\r?\n/).includes(line), `Missing expected addition in ${source} patch`);
  }

  const detached = await ipc('status', linked.detached.id);
  assert.equal(detached.branch, null);
  assert.equal(detached.head, linked.detached.head);
  const history = await ipc('history', linked.detached.id);
  assert.equal(history.tip, detached.head);
  assert.equal(history.commits[0]?.subject, 'Add detached work');
  const range = await ipc('range', linked.detached.id, history.tip);
  assert.equal(range.range.after, history.tip);
  assert.deepEqual(range.files, ['detached.txt']);

  const contentId = repo(fixture.content.path).checkouts[0].id;
  const tree = await ipc('tree', contentId, 'src');
  assert.equal(tree.commit, fixture.content.base);
  assert(tree.entries.some(({ name, kind }) => name === 'café 日本語.txt' && kind === 'file'),
    'Committed file tree must decode Unicode names');
  const binary = await ipc('file', contentId, fixture.content.paths.binary, fixture.content.base);
  assert.equal(binary.metadata.binary, true);
  assert.deepEqual(binary.bytes, [0, 1, 2, 128, 255], 'Committed binary bytes were changed in transit');
}

async function watchCheckout(ipc, fixture, checkout) {
  await ipc('subscribe');
  try {
    const start = performance.now();
    put(fixture.world, path.join(fixture.worktrees.dirty.path, watchFile), 'Native watcher probe\n');
    await until(async () => (await ipc('drainInvalidations')).some(({ checkoutIds, rootIds }) =>
      checkoutIds.length === 1 && checkoutIds[0] === checkout.id && rootIds.length === 0),
    timeout.watch, 'Targeted external checkout invalidation');
    const elapsed = Math.round(performance.now() - start);
    const status = await ipc('status', checkout.id);
    assert(status.files.some(({ path, kind }) => path === watchFile && kind === 'untracked'),
      'Refreshed status did not include the watcher probe');
    return elapsed;
  } finally {
    await ipc('unsubscribe');
  }
}

/** The switcher title identifies the active folder. */
const folderTitle = (folder) => `Switch folder · ${folder}`;

/** Open checkout search from the header. */
async function openSearch(page, wait) {
  await page.locator('.checkout-trigger').click(wait);
}

/** What a Recent work row says: files to review and uncommitted files. */
async function rowCounts(row) {
  const [, review = '0'] = /(\d+) to review/.exec(await row.innerText()) ?? [];
  const [, uncommitted = '0'] = /(\d+) uncommitted/.exec(await row.innerText()) ?? [];
  return { review: Number(review), uncommitted: Number(uncommitted) };
}

async function checkShell(page, fixture, screenshotDir) {
  if (screenshotDir) await mkdir(screenshotDir, { recursive: true });
  const capture = async (name) => {
    if (screenshotDir) await page.screenshot({ path: path.join(screenshotDir, `${name}.png`), animations: 'disabled' });
  };
  // Reload to exercise startup from the catalog persisted by the IPC smoke.
  await page.reload({ timeout: timeout.launch });
  const views = page.getByRole('tablist', { name: 'Review views' }).first();
  const wait = { timeout: timeout.launch };
  await expect(views.getByRole('tab', { name: /Review/ })).toHaveAttribute('aria-selected', 'true', wait);
  // Recent work is open on first run and lists the fixture's dirty T3 worktree.
  const side = page.getByRole('complementary', { name: 'Recent work' });
  const dirty = fixture.worktrees.dirty.path;
  const row = side.locator('.work-list .work').filter({ has: page.locator('.tool.t') })
    .and(side.locator(`[title$="${dirty.replaceAll('\\', '\\\\')}"]`));
  await expect(row, 'Recent work should list the dirty T3 worktree').toBeVisible(wait);
  await expect(row.locator('.name')).toHaveText('dirty', wait);
  await expect(side.locator('.work-filters .count')).toHaveText(/^To review\s*[1-9]\d*$/, wait);
  await row.click(wait);
  const folderOf = page.locator('.checkout-trigger');
  await expect(folderOf).toHaveAttribute('title', folderTitle(dirty), wait);
  await expect(page.locator('.branch-trigger .branch')).toHaveText('t3/dirty', wait);
  await expect(page.locator('.toolbar .where').first()).toHaveText('T3 Code', wait);
  await expect(row).toHaveAttribute('aria-current', 'true', wait);
  // Review is one page: the sidebar and the page, with no file-list column.
  const panel = page.getByRole('tabpanel');
  const probe = panel.getByRole('region', { name: watchFile, exact: true });
  await expect(probe, 'The Review page should show the file unique to the external T3 worktree').toBeVisible(wait);
  const commitButton = page.locator('.page-bar .commit-button');
  const heading = panel.locator('h2.sec', { hasText: 'Uncommitted' });
  const uncommitted = async () => Number(/(\d+) files?/.exec(await heading.innerText())?.[1] ?? 0);
  await expect.poll(uncommitted, wait).toBeGreaterThan(0);
  const dirtyFiles = await uncommitted();
  await expect.poll(async () => (await rowCounts(row)).uncommitted,
    { ...wait, message: 'The row should count the uncommitted files the Review page lists' }).toBe(dirtyFiles);
  await expect.poll(async () => Number.parseInt(await page.locator('.file-chip .n').innerText(), 10) || 0,
    { ...wait, message: 'Review progress and the row should count the same files' }).toBe((await rowCounts(row)).review);

  // The branch button or main row opens the main folder, and the row brings the worktree back.
  const mainFolder = fixture.repos.studio;
  const mainTarget = side.locator('button').and(side.locator(`[title$="${mainFolder.replaceAll('\\', '\\\\')}"]`));
  await mainTarget.click(wait);
  await expect(folderOf).toHaveAttribute('title', folderTitle(mainFolder), wait);
  await expect(page.locator('.where')).toHaveText('Main folder', wait);
  await openSearch(page, wait);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await search.fill('t3/dirty', wait);
  await search.press('Enter', wait);
  await expect(folderOf).toHaveAttribute('title', folderTitle(dirty), wait);
  await views.getByRole('tab', { name: 'Browse repo' }).click(wait);
  await expect(panel.getByRole('button', { name: /README\.md/ })).toBeVisible(wait);
  await capture('files');
  await page.getByRole('button', { name: 'Settings', exact: true }).click(wait);
  await page.getByLabel('Theme').selectOption('dark', wait);
  // Claude Code may be installed here, which turns AI drafting on. This run checks the manual commit
  // form and must never call a real model, so it turns drafting off the way a user would.
  await page.getByLabel(/^AI writes commit messages/).uncheck(wait);
  await expect.poll(() => page.evaluate(() => window.__TAURI_INTERNALS__.invoke('get_preferences'))
    .then(({ aiDrafts }) => aiDrafts), wait).toBe('off');
  await capture('settings-dark');
  await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
  await page.getByRole('tab', { name: /Review/ }).click(wait);
  const markProbe = page.getByRole('button', { name: `Mark ${watchFile} reviewed`, exact: true });
  await expect(markProbe).toBeVisible(wait);
  // Opening and scrolling mark nothing. Let earlier reads land, so the count before the click is settled.
  await pause(3_000);
  const before = (await rowCounts(row)).review;
  await expect(markProbe, 'Nothing is marked without a click').toBeVisible(wait);
  await markProbe.click(wait);
  const reviewedProbe = page.getByRole('button', { name: `${watchFile} is reviewed. Mark as not reviewed`, exact: true });
  await expect(reviewedProbe).toBeVisible(wait);
  await expect(probe.locator('.fold')).toHaveAttribute('aria-expanded', 'false', wait);
  await expect.poll(async () => (await rowCounts(row)).review,
    { ...wait, message: 'Marking a file reviewed should take it off the row’s count' }).toBe(before - 1);
  if (screenshotDir) {
    await page.mouse.move(1, 1);
    await page.locator('.checkout-trigger').focus();
  }
  await capture('review-dark');

  // README.md is staged and was edited again, so the button asks which version to commit and the form lists the files.
  await expect(commitButton).toHaveText('Check versions…', wait);
  await commitButton.click(wait);
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await expect(commit.getByLabel('Version of README.md')).toBeVisible(wait);
  await commit.getByLabel('README.md', { exact: true }).uncheck(wait);
  await commit.getByLabel('Summary').fill('Commit native acceptance marker', wait);
  await expect(commit.getByRole('region', { name: `Patch for ${watchFile}` })).toContainText('+Native watcher probe', wait);
  await capture('commit-dark');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click(wait);
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Commit native acceptance marker', wait);
  await expect.poll(async () => (await rowCounts(row)).uncommitted, wait).toBe(dirtyFiles - 1);
  // A file read before it was committed stays reviewed under its commit, folded to one line.
  const pill = page.locator('.refresh-button');
  const committed = panel.locator('h2.sec', { hasText: 'Commit native acceptance marker' });
  await expect.poll(async () => {
    if (await pill.isVisible()) await pill.click();
    return committed.innerText().catch(() => '');
  }, { ...wait, message: 'The commit should list the reviewed file as reviewed' }).toContain('1 file reviewed');
  await capture('review-committed-dark');

  await views.getByRole('tab', { name: 'History' }).click(wait);
  await expect(panel.getByRole('heading', { name: 'Commit native acceptance marker' })).toBeVisible(wait);
  await capture('history-dark');
  await page.getByRole('tab', { name: /Review/ }).click(wait);
  await page.getByRole('region', { name: 'Last commit' }).getByRole('button', { name: 'Undo', exact: true }).click(wait);
  await expect.poll(async () => {
    if (await pill.isVisible()) await pill.click();
    return probe.isVisible();
  }, { ...wait, message: 'Undo should bring the file back to Uncommitted' }).toBe(true);
  await expect(reviewedProbe, 'The undone file keeps its review mark').toBeVisible(wait);

  await page.getByRole('button', { name: 'Settings', exact: true }).click(wait);
  await page.getByRole('button', { name: 'Free up space' }).click(wait);
  await expect(page.getByRole('heading', { name: 'Free up space' })).toBeVisible(wait);
  await expect(page.getByText('Kept out of cleanup', { exact: true })).toBeVisible(wait);
  await expect(page.getByText('Build folders kept', { exact: false })).toBeVisible(wait);
  await capture('cleanup-dark');

  if (screenshotDir) {
    await page.getByRole('button', { name: 'Settings', exact: true }).click(wait);
    await page.getByLabel('Theme').selectOption('light', wait);
    await page.getByLabel('Colorblind diff colors').check(wait);
    await capture('settings-light-colorblind');
    await page.getByRole('button', { name: 'Free up space' }).click(wait);
    await expect(page.getByText('Build folders kept', { exact: false })).toBeVisible(wait);
    await capture('cleanup-light');
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
    await page.getByLabel('Colorblind diff colors').uncheck(wait);
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
    await expect(probe.locator('.fold'), 'A reviewed file stays folded').toHaveAttribute('aria-expanded', 'false', wait);
    await page.mouse.move(1, 1);
    await page.locator('.checkout-trigger').focus();
    await capture('review-light');
    await page.getByRole('button', { name: 'Settings', exact: true }).click(wait);
    await page.getByLabel('Theme').selectOption('dark', wait);
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
  } else {
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
  }

  // The sidebar comes back as it was left, and the header menus work beside the rail.
  await side.getByRole('button', { name: 'Hide sidebar' }).click(wait);
  const rail = page.getByRole('navigation', { name: 'Workspace' });
  await expect(rail.getByRole('button', { name: /^Show recent work, \d+ to review$/ })).toContainText('Work', wait);
  await expect(rail.getByRole('button', { name: 'Settings', exact: true })).toBeVisible(wait);
  assert.equal(Math.round((await rail.boundingBox()).width), 64);
  await expect.poll(() => page.evaluate(() => window.__TAURI_INTERNALS__.invoke('get_preferences')).then(({ sidebar }) => sidebar), wait)
    .toBe('collapsed');
  await page.reload({ timeout: timeout.launch });
  await expect(rail).toBeVisible(wait);
  await expect(side).toBeHidden(wait);
  await expect(folderOf).toHaveAttribute('title', folderTitle(dirty), wait);
  await folderOf.click(wait);
  const folderMenu = page.getByRole('dialog', { name: 'Switch folder' });
  await expect(folderMenu).toContainText(dirty, wait);
  await expect(folderMenu).toHaveAccessibleDescription(/Its Git branch stays unchanged/, wait);
  await capture('branch-menu-dark');
  await page.keyboard.press('Escape');
  await capture('rail-dark');
  await rail.getByRole('button', { name: /^Show recent work/ }).click(wait);
  await expect(side).toBeVisible(wait);
  await capture('recent-work-dark');

  // An agent writing in the folder holds the next step, the row says so, and Skip wait reveals the commit controls.
  put(fixture.world, path.join(dirty, 'settle-probe.txt'), 'Written by an agent\n');
  const pageBar = page.locator('.page-bar .next-step');
  await expect(pageBar).toContainText('Files changed just now', { timeout: timeout.watch * 2 });
  await expect(commitButton).toBeHidden(wait);
  // While it writes, the row's title says so too, so find the row by its folder.
  const writingRow = side.locator(`.work-list .work[title$="${dirty.replaceAll('\\', '\\\\')}"]`);
  await expect(writingRow).toHaveAttribute('title', /files changed recently/, wait);
  await expect(writingRow.locator('.when.now')).toHaveText('just changed', wait);
  await folderOf.click(wait);
  await expect(page.getByRole('dialog', { name: 'Switch folder' })).toContainText('Files changed just now', wait);
  await page.keyboard.press('Escape');
  await page.mouse.move(1, 1);
  await capture('settle-gate-dark');
  await pageBar.getByRole('button', { name: 'Skip wait' }).click(wait);
  await expect(commitButton).toHaveText('Check versions…', wait);
  if (screenshotDir) {
    await page.getByRole('button', { name: 'Settings', exact: true }).click(wait);
    await page.getByLabel('Theme').selectOption('light', wait);
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
    await page.mouse.move(1, 1);
    await capture('recent-work-light');
    await page.getByRole('button', { name: 'Settings', exact: true }).click(wait);
    await page.getByLabel('Theme').selectOption('dark', wait);
    await page.getByRole('button', { name: 'Back', exact: true }).click(wait);
  }
}

/** Fetch in the command list. The page has a button with the same name when there is nothing to review. */
const fetchCommand = (page) => page.getByRole('dialog', { name: 'Commands' }).getByRole('button', { name: 'Fetch', exact: true });

async function checkSync(page, fixture) {
  const wait = { timeout: timeout.ipc };
  const trigger = page.locator('.checkout-trigger');
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  const toolbar = page.locator('.toolbar');
  for (const [path, label, result] of [
    [fixture.sync.ahead, /^Push 1 commit$/, 'Commits pushed.'],
    [fixture.sync.behind, /^Pull \d+$/, 'Pulled the newest commits.'],
  ]) {
    await openSearch(page, wait);
    await search.fill(path, wait);
    await search.press('Enter', wait);
    await expect(trigger).toHaveAttribute('title', folderTitle(path), wait);
    const step = page.locator('.page-bar .next-step');
    await (path === fixture.sync.ahead ? step : toolbar).getByRole('button', { name: label }).click(wait);
    await expect(page.getByText(result, { exact: true })).toBeVisible(wait);
    await page.keyboard.press('Control+k');
    await expect(fetchCommand(page)).toBeEnabled(wait);
    await page.keyboard.press('Escape');
  }
}

/** The next step on an agent's branch: commit, Publish branch while gh is signed out, then a pull request once it is signed in. */
async function checkNextStep(page, fixture, gh, screenshotDir) {
  const wait = { timeout: timeout.ipc };
  const capture = async (name) => {
    if (screenshotDir) await page.screenshot({ path: path.join(screenshotDir, `${name}.png`), animations: 'disabled' });
  };
  const folder = fixture.sync.feature;
  // The fixture pushes to a local folder. A second remote makes it a GitHub repository, and nothing fetches from it.
  const added = spawnSync('git', ['-C', folder, 'remote', 'add', 'github', 'https://github.invalid/fixture/shop.git'], { encoding: 'utf8' });
  assert.equal(added.status, 0, added.stderr);
  await openSearch(page, wait);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await search.fill(folder, wait);
  await search.press('Enter', wait);
  await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', folderTitle(folder), wait);
  const step = page.locator('.page-bar .next-step');
  // This fixture turned AI drafting off in Settings, so the button opens the manual form.
  await step.getByRole('button', { name: 'Commit 1 file', exact: true }).click(wait);
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await commit.getByLabel('Summary').fill('Add the feature', wait);
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click(wait);
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('“Add the feature”', wait);
  // Signed out of gh, the step after a commit is Publish branch, and its menu says how to enable pull requests.
  await expect(step.getByRole('button', { name: 'Publish branch' })).toBeVisible(wait);
  await step.getByRole('button', { name: 'About pull requests' }).click(wait);
  await expect(page.getByRole('dialog', { name: 'Other ways to do this' })).toContainText('gh auth login', wait);
  await page.keyboard.press('Escape');
  await step.getByRole('button', { name: 'Publish branch' }).click(wait);
  const upstream = page.getByRole('dialog', { name: 'Publish claude/feature?' });
  await expect(upstream).toContainText('Git settings', wait);
  await upstream.getByRole('button', { name: 'Cancel', exact: true }).click(wait);
  const localConfig = () => spawnSync('git', ['-C', folder, 'config', '--local', '--get', 'branch.claude/feature.remote'], { encoding: 'utf8' });
  assert.equal(localConfig().status, 1, 'Cancel must leave the branch without an upstream');
  await step.getByRole('button', { name: 'Publish branch' }).click(wait);
  await upstream.getByRole('button', { name: 'Publish branch' }).click(wait);
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Pushed.', wait);
  assert.equal(localConfig().stdout.trim(), 'origin');
  const remoteHead = spawnSync('git', ['--git-dir', fixture.sync.remote, 'rev-parse', 'refs/heads/claude/feature'], { encoding: 'utf8' });
  assert.equal(remoteHead.status, 0, 'The push should publish the branch to the fixture remote');
  // Signed in, a fetch reads gh again and the step becomes Open pull request.
  await gh.signIn();
  await page.keyboard.press('Control+k');
  await fetchCommand(page).click(wait);
  await step.getByRole('button', { name: 'Open pull request' }).click(wait);
  const form = page.getByRole('dialog', { name: 'Open a pull request on main' });
  await expect(form.getByLabel('Title')).toHaveValue('Add the feature', wait);
  await form.getByLabel('Description').fill('Adds the feature file.', wait);
  await form.getByRole('button', { name: 'Open pull request' }).click(wait);
  await expect(page.getByRole('region', { name: 'Pull request' })).toContainText('Opened PR #7', wait);
  await expect(step.locator('.pr-status')).toHaveText(/PR #7 · No checks/, wait);
  await page.mouse.move(1, 1);
  await capture('pull-request-dark');
  await step.getByRole('button', { name: 'Open on GitHub' }).click(wait);
  await expect.poll(async () => (await gh.read()).calls.some((args) => args.includes('--web')), wait).toBe(true);
  const { pullRequest, calls } = await gh.read();
  assert.deepEqual([pullRequest.head, pullRequest.base, pullRequest.title, pullRequest.body.trim()],
    ['claude/feature', 'main', 'Add the feature', 'Adds the feature file.']);
  assert(!calls.some((args) => args.includes('merge')), 'The app never merges');
}

/** The Windows clipboard's text, or undefined when it holds none. */
function clipboardText() {
  const read = spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', '[Console]::OutputEncoding = [Text.Encoding]::UTF8; Get-Clipboard -Raw'], { encoding: 'utf8' });
  return read.status === 0 ? read.stdout.replace(/\r?\n$/, '') : undefined;
}

function setClipboardText(text) {
  spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', 'Set-Clipboard -Value ([Console]::In.ReadToEnd())'], { input: text, encoding: 'utf8' });
}

const liveBranch = 'fixture/native-review';
const ghJSON = async (args, cwd) => JSON.parse((await exec('gh.exe', args, {
  cwd, windowsHide: true, timeout: timeout.ipc,
})).stdout);

async function prepareLiveRepo(fixture, name) {
  const repo = await ghJSON(['repo', 'view', name, '--json', 'nameWithOwner,isPrivate,defaultBranchRef'], fixture.world);
  const user = await ghJSON(['api', 'user'], fixture.world);
  assert(repo.isPrivate && repo.nameWithOwner.toLowerCase() === name.toLowerCase() &&
    user.login.toLowerCase() === name.split('/')[0].toLowerCase(), 'Expected a private fixture in the signed-in account');
  const prior = await ghJSON(['pr', 'list', '-R', name, '--state', 'all', '--head', liveBranch, '--json', 'url'], fixture.world);
  assert.equal(prior.length, 0, 'The fixture branch already has a GitHub pull request');
  const folder = path.join(fixture.roots[0], name.split('/')[1]);
  const gitControl = path.join(fixture.world, 'git-control');
  const cleanEnv = Object.fromEntries(Object.entries(process.env).filter(([key]) => !/^GIT_/i.test(key)));
  await exec('git.exe', ['-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential',
    'clone', '--', `https://github.com/${name}.git`, folder], {
    cwd: fixture.world, timeout: timeout.ipc, windowsHide: true,
    env: { ...cleanEnv, GIT_TERMINAL_PROMPT: '0', GIT_CONFIG_NOSYSTEM: '1',
      GIT_CONFIG_GLOBAL: path.join(gitControl, 'global'), GIT_TEMPLATE_DIR: path.join(gitControl, 'empty') },
  });
  git(fixture.world, folder, ['config', '--local', 'credential.https://github.com.helper', '!gh auth git-credential']);
  git(fixture.world, folder, ['config', '--local', 'user.email', `${user.id}+${user.login}@users.noreply.github.com`]);
  git(fixture.world, folder, ['config', '--local', 'user.name', 'Native verification fixture']);
  git(fixture.world, folder, ['switch', '-c', liveBranch]);
  put(fixture.world, path.join(folder, 'cart.ts'),
    'export function isEmpty(items: string[]): boolean {\n  return (items.length = 0) === 0;\n}\n');
  return { folder, name, base: repo.defaultBranchRef.name };
}

async function selectFixtureCheckout(page, folder) {
  const wait = { timeout: timeout.ipc };
  await openSearch(page, wait);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await search.fill(folder, wait);
  await search.press('Enter', wait);
  await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', folderTitle(folder), wait);
}

async function checkLiveRepo(page, fixture, repo, summary) {
  const wait = { timeout: timeout.ipc };
  await selectFixtureCheckout(page, repo.folder);
  const head = () => git(fixture.world, repo.folder, ['rev-parse', 'HEAD']).stdout.trim();
  const before = head();
  const review = page.getByRole('button', { name: /^Review changes/ });
  const startedReview = performance.now();
  await page.getByRole('button', { name: 'Ask Claude', exact: true }).click(wait);
  await review.click(wait);
  await page.getByRole('dialog', { name: 'Claude Code reads this' }).getByRole('button', { name: 'Continue' }).click(wait);
  const finding = page.getByRole('group', { name: /^Claude flagged cart\.ts:/ }).first();
  await expect(finding).toContainText(/empty|truncat|length|mutat/i, { timeout: 185_000 });
  assert.equal(head(), before, 'Claude review must not commit');
  summary.liveReviewMs = Math.round(performance.now() - startedReview);
  console.log(`Native Claude review found the fixture defect in ${summary.liveReviewMs} ms.`);

  const startedCommit = performance.now();
  await page.getByRole('button', { name: 'Commit 1 file', exact: true }).click(wait);
  await page.getByRole('dialog', { name: 'Claude Code writes it' }).getByRole('button', { name: 'Continue' }).click(wait);
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Drafted by Claude Code.', { timeout: 60_000 });
  const committed = head();
  assert.notEqual(committed, before);
  assert.equal(git(fixture.world, repo.folder, ['diff-tree', '--no-commit-id', '--name-only', '-r', committed]).stdout.trim(), 'cart.ts');
  summary.liveCommitMs = Math.round(performance.now() - startedCommit);
  console.log(`Native Claude commit wrote ${committed.slice(0, 8)} in ${summary.liveCommitMs} ms.`);

  const startedPullRequest = performance.now();
  await page.getByRole('button', { name: 'Open pull request', exact: true }).click(wait);
  const publish = page.getByRole('dialog', { name: /^Publish .*\?$/ });
  const form = page.getByRole('dialog', { name: /^Open a pull request on/ });
  await expect(publish.or(form)).toBeVisible({ timeout: 60_000 });
  const drafted = await form.isHidden();
  if (!drafted) {
    console.log('Native Claude pull request drafting fell back to the manual form.');
    await form.getByLabel('Title').fill('Add the synthetic cart review fixture', wait);
    await form.getByLabel('Description').fill('Exercise native pull request creation against a private disposable repository.', wait);
    await form.getByRole('button', { name: 'Open pull request', exact: true }).click(wait);
  }
  await publish.getByRole('button', { name: 'Publish branch', exact: true }).click(wait);
  const requests = await until(async () => {
    const list = await ghJSON(['pr', 'list', '-R', repo.name, '--head', liveBranch,
      '--json', 'number,url,state,baseRefName,headRefOid,title,body'], fixture.world);
    return list.length && list;
  }, 90_000, 'Read the published GitHub pull request');
  const [pr] = requests;
  console.log(`Fixture pull request: ${pr.url}`);
  summary.pullRequest = pr.url;
  assert.equal(pr.state, 'OPEN');
  assert.equal(pr.baseRefName, repo.base);
  assert.equal(pr.headRefOid, committed);
  assert(pr.title.trim());
  const receipt = page.getByRole('region', { name: 'Pull request' });
  await expect(receipt).toContainText(`Opened PR #${pr.number}`, wait);
  if (drafted) await expect(receipt).toContainText('Drafted by Claude Code.', wait);
  await expect(page.locator('.next-step .pr-status')).toContainText(`PR #${pr.number}`, wait);
  summary.livePullRequestMs = Math.round(performance.now() - startedPullRequest);
  summary.livePullRequestDraftedByClaude = drafted;
}

async function checkLiveHandoff(page, fixture, summary, selected) {
  const wait = { timeout: timeout.ipc };
  for (const [key, tool, folder] of [
    ['t3', 'T3 Code', fixture.worktrees.dirty.path],
    ['codex', 'Codex', fixture.worktrees.detached.path],
  ]) {
    if (selected !== 'both' && selected !== key) continue;
    await selectFixtureCheckout(page, folder);
    const marker = `Fixture note for ${tool}`;
    await page.getByRole('region', { name: 'native-handoff.txt', exact: true })
      .locator('[data-line-type="change-addition"]').first().click(wait);
    const margin = page.getByRole('complementary', { name: /^Notes for / });
    await margin.getByRole('textbox').fill(marker, wait);
    await margin.getByRole('textbox').press('Enter', wait);
    const before = clipboardText();
    try {
      await margin.getByRole('button', { name: `Copy 1 note, open ${tool}` }).click(wait);
      await expect(page.locator('.notice:not(.clone-notice)')).toContainText(`1 note copied. Paste into ${tool}’s chat.`, wait);
      await expect.poll(() => clipboardText(), wait).toContain(`in ${folder}:`);
      await expect.poll(() => clipboardText(), wait).toContain(marker);
      summary[tool] = 'notes copied and native launch reported success';
      console.log(`Fixture handoff: ${tool} ${folder}`);
    } finally {
      setClipboardText(before ?? '');
    }
  }
  // Keep the checkout available briefly while the receiving apps open it.
  await pause(5_000);
}

/** A note on a line of the feature commit: stored without code, kept across a reload, previewed and sent. */
async function checkNotes(page, appData, screenshotDir) {
  const wait = { timeout: timeout.ipc };
  const { DatabaseSync } = await import('node:sqlite');
  const rows = () => {
    const db = new DatabaseSync(path.join(appData, 'state.db'), { readOnly: true });
    try {
      return { columns: db.prepare("SELECT name FROM pragma_table_info('review_notes')").all().map((row) => row.name),
        notes: db.prepare('SELECT path, side, line, text, source, line_hash FROM review_notes').all().map((row) => ({ ...row })) };
    } finally {
      db.close();
    }
  };
  const margin = page.getByRole('complementary', { name: /^Notes for / });
  const line = page.locator('.review-page .viewport:not(.waiting) [data-line-type="change-addition"]').first();
  await line.click(wait);
  const field = margin.getByRole('textbox');
  await field.fill('Say what the feature does.', wait);
  await field.press('Enter', wait);
  const card = margin.getByRole('group', { name: /^Your note on / });
  await expect(card).toHaveCount(1, wait);
  await expect(line).toHaveAttribute('data-getcontext-note', 'note', wait);
  // The app's SQLite store holds the file, line, side, note, who wrote it (you or a kept AI finding) and a hash of the line: no code.
  await expect.poll(() => rows().notes.length, wait).toBe(1);
  const stored = rows();
  assert.deepEqual(stored.columns, ['id', 'checkout', 'path', 'side', 'line', 'text', 'source', 'line_hash']);
  assert.equal(stored.notes[0].text, 'Say what the feature does.');
  assert.equal(stored.notes[0].side, 'additions');
  assert.equal(stored.notes[0].source, null, 'A handwritten note must have no Claude source');
  assert.match(stored.notes[0].line_hash, /^[0-9a-f]{1,32}$/, 'The line itself must not be stored');
  // Notes outlive the window's page.
  await page.reload(wait);
  await expect(margin.getByRole('group', { name: /^Your note on / })).toHaveCount(1, wait);
  await margin.getByRole('button', { name: 'Preview prompt' }).click(wait);
  const dialog = page.getByRole('dialog', { name: /^Prompt to copy for / });
  const prompt = (await dialog.locator('pre').textContent(wait)) ?? '';
  assert.match(prompt, /^Review notes for .+:\n\n\S+:\d+\n {4}\S.*\nSay what the feature does\.$/);
  if (screenshotDir) await page.screenshot({ path: path.join(screenshotDir, 'notes-prompt-native.png'), animations: 'disabled' });
  const before = clipboardText();
  try {
    await dialog.getByRole('button', { name: /^Copy 1 note/ }).click(wait);
    await expect(margin.getByRole('group', { name: /^Your note on / })).toHaveCount(0, wait);
    await expect.poll(() => rows().notes.length, wait).toBe(0);
    await expect.poll(() => clipboardText()?.replace(/\r\n/g, '\n'), wait).toBe(prompt);
  } finally {
    if (before !== undefined) setClipboardText(before);
  }
}

async function checkClone(page, fixture) {
  const wait = { timeout: timeout.ipc };
  const external = path.join(fixture.world, 'clones with spaces');
  await mkdir(external);
  const remote = pathToFileURL(fixture.sync.remote).href;
  const trigger = page.locator('.checkout-trigger');
  const dialog = page.getByRole('dialog', { name: 'Clone repository' });
  const name = dialog.getByLabel('Repository folder name');

  for (const parent of [external, fixture.roots[0]]) {
    await page.keyboard.press('Control+k');
    const search = page.getByRole('searchbox', { name: 'Search commands' });
    await search.fill('clone repository', wait);
    await search.press('Enter', wait);
    await dialog.getByLabel('Repository URL').fill(remote, wait);
    await dialog.getByLabel('Parent folder').fill(parent, wait);
    await expect(name).toHaveValue('sandbox-remote', wait);
    await name.fill('review copy', wait);
    const destination = path.join(parent, 'review copy');
    await expect(dialog.getByText(destination, { exact: true })).toBeVisible(wait);
    await name.press('Enter', wait);
    await expect(page.locator('.clone-notice strong')).not.toHaveText(/^(Cloning repository…|Preparing folder…)$/, wait);
    await expect(page.locator('.clone-notice strong')).toHaveText('Repository cloned', wait);
    await expect(trigger).toHaveAttribute('title', folderTitle(destination), wait);
    await expect(page.getByRole('heading', { name: /^(Nothing new here|No changes against .+)$/ })).toBeVisible(wait);
    assert(existsSync(path.join(destination, '.git', 'config')));
  }

  const roots = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('get_roots'));
  assert.deepEqual(pathSet(roots.filter((root) => root.checkoutOnly).map((root) => root.path)),
    pathSet([path.join(external, 'review copy'), path.join(fixture.roots[0], 'review copy')]));
  assert(!roots.some((root) => nativePath(root.path) === nativePath(external)),
    'Cloning should register the checkout without adding its parent');
  await page.reload(wait);
  await expect(trigger).toHaveAttribute('title', folderTitle(path.join(fixture.roots[0], 'review copy')), wait);
  await openSearch(page, wait);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await search.fill('review copy', wait);
  await expect(page.getByRole('option')).toHaveCount(2, wait);
  await search.fill(path.join(external, 'review copy'), wait);
  await search.press('Enter', wait);
  await expect(trigger).toHaveAttribute('title', folderTitle(path.join(external, 'review copy')), wait);
}

async function checkWindowControls(page, processId, executable) {
  const wait = { timeout: timeout.launch };
  const windowState = async (action = 'Read') => {
    const { stdout } = await exec('powershell.exe', [
      '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', path.join(here, 'window-state.ps1'),
      '-AppProcessId', String(processId), '-Executable', executable, '-Action', action,
    ], { windowsHide: true, timeout: 15_000 });
    return JSON.parse(stdout);
  };
  const toolbar = page.locator('.toolbar');
  const caption = toolbar.getByRole('group', { name: 'Window controls' });
  await expect(caption.getByRole('button')).toHaveCount(3, wait);
  await expect(toolbar.locator('.toolbar-drag[data-tauri-drag-region]')).toBeVisible(wait);
  const before = await toolbar.boundingBox();
  const controls = await caption.boundingBox();
  assert(before && controls && Math.abs(before.x + before.width - controls.x - controls.width) <= 1,
    'Window buttons should share the top bar and meet its outer edge');
  const maximize = caption.getByRole('button', { name: 'Maximize' });
  await maximize.focus(wait);
  await maximize.press('Enter', wait);
  const restore = caption.getByRole('button', { name: 'Restore down' });
  await expect(restore).toBeVisible(wait);
  assert.equal((await windowState()).maximized, true);
  await restore.click(wait);
  await expect(maximize).toBeVisible(wait);
  const integratedInset = (await windowState()).topInset;
  await toolbar.locator('.toolbar-drag').dispatchEvent('mousedown', { button: 0, detail: 2, bubbles: true, composed: true }, wait);
  await expect(restore).toBeVisible(wait);
  await restore.click(wait);
  await expect(maximize).toBeVisible(wait);

  const settings = page.getByRole('button', { name: 'Settings', exact: true });
  await settings.click(wait);
  const nativeTitleBar = page.getByLabel('Use Windows title bar');
  await nativeTitleBar.check(wait);
  await expect(caption).toHaveCount(0, wait);
  assert((await windowState()).topInset > integratedInset + 10, 'Windows title bar did not add a native caption inset');
  await page.reload(wait);
  await settings.click(wait);
  await expect(nativeTitleBar).toBeChecked(wait);
  await expect(caption).toHaveCount(0, wait);
  await nativeTitleBar.uncheck(wait);
  await expect(caption.getByRole('button')).toHaveCount(3, wait);
  assert(Math.abs((await windowState()).topInset - integratedInset) <= 2, 'The native caption inset remained after restoring the integrated bar');
  await page.getByRole('button', { name: 'Back', exact: true }).click(wait);

  await windowState('Narrow');
  await expect.poll(() => page.evaluate(() => innerWidth), wait).toBeLessThan(570);
  await expect(caption.getByRole('button', { name: 'Close' })).toBeVisible(wait);
  const narrowEnd = await caption.evaluate((element) => element.getBoundingClientRect().right);
  assert(Math.abs(narrowEnd - await page.evaluate(() => innerWidth)) <= 1, 'The window buttons overflow the narrow toolbar');
  await caption.getByRole('button', { name: 'Minimize' }).press('Enter', wait);
  await expect.poll(async () => (await windowState()).minimized, { ...wait, message: 'The native window should minimize' }).toBe(true);
  await windowState('Restore');
  await expect.poll(async () => (await windowState()).minimized, { ...wait, message: 'The native window should restore' }).toBe(false);
  await expect(maximize).toBeVisible(wait);
  await windowState('ResetSize');
}

async function run(args) {
  const { executable, visible, ui, review, everyday, cleanupOnly, readOnlyRoot, screenshots, liveRepo, liveHandoff } = options(args);
  assert.equal(process.platform, 'win32', 'Native acceptance requires Windows and installed WebView2');
  const exe = executable ?? await debugBuild();
  assert(path.extname(exe).toLowerCase() === '.exe' && readFileSync(exe).includes('GETCONTEXT_TEST_APP_DATA'),
    'Expected a debug executable with GETCONTEXT_TEST_APP_DATA support');

  let manifest;
  let isolated;
  let appData;
  let app;
  let appExit;
  let browser;
  let shown;
  let failure;
  let stage = 'prepare test inputs';
  const summary = { repositories: 0, linkedWorktrees: 0, scanWarnings: 0, consoleErrors: 0, pageErrors: 0 };
  try {
    const bundle = await deadline(probeBundle(), timeout.launch, 'Bundle the IPC probe');
    if (cleanupOnly) isolated = cleanupFixture();
    else if (review) isolated = reviewFixture();
    else if (everyday) isolated = everydayFixture();
    else {
      manifest = await runNode([path.join(fixtureScripts, 'generate.mjs')], {
        label: 'Generate Git fixture', limit: timeout.fixture, capture: true, quiet: true,
      });
    }
    const fixture = isolated ?? loadManifest(manifest);
    const github = liveRepo ? await prepareLiveRepo(fixture, liveRepo) : undefined;
    if (liveHandoff) {
      for (const { path: folder } of [fixture.worktrees.dirty, fixture.worktrees.detached]) {
        put(fixture.world, path.join(folder, 'native-handoff.txt'), 'Disposable note target\n');
      }
    }
    appData = await mkdtemp(path.join(temp(), 'getcontext-native-'));
    const profile = path.join(appData, 'webview2');
    const port = await localPort();
    const endpoint = `http://127.0.0.1:${port}`;

    stage = 'launch Windows app and attach to WebView2';
    const gh = github ? undefined : await fakeGh(appData);
    const env = appEnvironment(fixture, appData, profile, port, gh?.dir);
    app = visible ? spawn(exe, [], { cwd: appData, env, windowsHide: true, stdio: 'ignore' }) : spawn('powershell.exe', [
      '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(here, 'hidden-desktop.ps1'), exe, appData,
    ], {
      cwd: appData, windowsHide: true, stdio: 'ignore',
      // Edge stops drawing a window that nobody can see.
      env: { ...env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `${env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS} --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding` },
    });
    appExit = exitOf(app);
    const exited = appExit.then((code) => { throw new Error(`App exited before the IPC test completed (${code ?? 'terminated'})`); });
    // It can exit between phases. Mark the failure handled until the next race observes it.
    void exited.catch(() => {});
    await Promise.race([exited, until(async () => {
      const response = await fetch(`${endpoint}/json/version`, { signal: AbortSignal.timeout(500) }).catch(() => null);
      return response?.ok && existsSync(path.join(appData, 'state.db')) && existsSync(profile);
    }, timeout.launch, 'Isolated WebView2 CDP endpoint and app database')]);
    browser = await chromium.connectOverCDP(endpoint, { timeout: timeout.launch, noDefaults: true });
    const page = await until(async () => browser.contexts().flatMap((context) => context.pages())
      .find((candidate) => /^https?:\/\/tauri\.localhost\//.test(candidate.url())), timeout.launch, 'Packaged Tauri WebView page');
    shown = page;
    page.on('console', (message) => { if (message.type() === 'error') summary.consoleErrors += 1; });
    page.on('pageerror', (error) => { summary.pageErrors += 1; if (!readOnlyRoot) console.error('Page error:', error.stack ?? error); });
    await expect(page).toHaveTitle('GetContext', { timeout: timeout.launch });
    await page.waitForFunction(() => typeof window.__TAURI_INTERNALS__?.invoke === 'function', undefined, { timeout: timeout.launch });
    const cdp = await deadline(page.context().newCDPSession(page), timeout.launch, 'Create the IPC probe CDP session');
    const injected = await deadline(cdp.send('Runtime.evaluate', { expression: `${bundle}\nvoid 0;` }), timeout.ipc, 'Install the IPC probe');
    assert(!injected.exceptionDetails, 'The IPC probe could not initialize in WebView2');

    const ipc = (method, ...parameters) => Promise.race([exited, deadline(page.evaluate(
      ({ method, parameters }) => window.getcontextNativeProbe[method](...parameters), { method, parameters },
    ), readOnlyRoot ? 300_000 : timeout.ipc, `Tauri IPC ${method}`)]);

    if (cleanupOnly) {
      stage = 'verify cleanup scope, confirmations, branch removal and restore';
      await checkCleanup(page, ipc, fixture, summary);
      assert.equal(summary.pageErrors, 0);
      assert.equal(summary.consoleErrors, 0);
    } else if (review) {
      stage = 'verify review across actual local checkouts';
      await checkReview(page, ipc, fixture, summary);
      assert.equal(summary.pageErrors, 0);
      assert.equal(summary.consoleErrors, 0);
    } else if (everyday) {
      stage = 'verify everyday Git on a disposable repository';
      await checkEveryday(page, ipc, fixture, summary);
      assert.equal(summary.pageErrors, 0);
      assert.equal(summary.consoleErrors, 0);
    } else if (github) {
      stage = 'verify live Claude review, commit and GitHub publication in WebView2';
      const root = await ipc('addRoot', fixture.roots[0]);
      await ipc('scan', root.id);
      await page.reload({ timeout: timeout.launch });
      await checkLiveRepo(page, fixture, github, summary);
      assert.equal(summary.pageErrors, 0);
    } else if (liveHandoff) {
      stage = 'verify disposable T3 Code and Codex hand-offs in WebView2';
      await discover(ipc, fixture, summary);
      await page.reload({ timeout: timeout.launch });
      await checkLiveHandoff(page, fixture, summary, liveHandoff);
      assert.equal(summary.pageErrors, 0);
    } else if (readOnlyRoot) {
      stage = 'read-only repository discovery';
      const started = performance.now();
      const root = await ipc('addRoot', readOnlyRoot);
      const scan = await ipc('scan', root.id);
      const repos = await ipc('listRepositories');
      summary.discoveryMs = Math.round(performance.now() - started);
      summary.repositories = repos.length;
      summary.scanWarnings = scan.warnings.length;
      summary.streamed = scan.paths.length;
      summary.scanComplete = scan.result.complete;
      const checkouts = repos.flatMap((repo) => repo.checkouts.filter((checkout) => checkout.available));
      summary.linkedWorktrees = checkouts.filter((checkout) => !checkout.main).length;
      summary.agentLabels = Object.fromEntries(['claude', 'codex', 't3'].map((tool) =>
        [tool, checkouts.filter((checkout) => checkout.tool === tool).length]));
      assert(checkouts.length, 'No usable checkout was discovered');
      stage = 'read-only checkout status and cleanup inventory';
      const selected = checkouts.find((checkout) => checkout.tool === 't3') ?? checkouts[0];
      await ipc('status', selected.id);
      summary.cleanup = await ipc('cleanupInventory');
      assert(summary.cleanup.outcome, 'Cleanup run did not report its outcome');
    } else {
      stage = 'discover roots and match registered worktrees';
      const repo = await discover(ipc, fixture, summary);
      const linked = checkWorktrees(repo(fixture.repos.studio), fixture, summary);
      stage = 'read status, binary patches, history and files';
      await readReviews(ipc, fixture, repo, linked);
      stage = 'observe a Windows watcher event for the external T3 checkout';
      summary.watcherMs = await watchCheckout(ipc, fixture, linked.dirty);

      if (ui) {
        stage = 'open the production shell review tabs';
        await checkShell(page, fixture, screenshots);
        stage = 'push and fast-forward against the local fixture remote';
        await checkSync(page, fixture);
        stage = 'walk the next step: commit, push, pull request with a fake gh';
        await checkNextStep(page, fixture, gh, screenshots);
        summary.nextStep = true;
        stage = 'leave a note on a line and send it to the clipboard';
        await checkNotes(page, appData, screenshots);
        summary.notes = true;
        stage = 'clone the fixture remote inside and outside watched folders';
        await checkClone(page, fixture);
        summary.clone = true;
        stage = 'exercise the integrated window controls';
        await checkWindowControls(page, app.pid, exe);
        assert.equal(summary.pageErrors, 0, 'WebView2 reported an uncaught JavaScript error');
        await page.getByRole('group', { name: 'Window controls' }).getByRole('button', { name: 'Close' }).click()
          .catch((error) => { if (!page.isClosed()) throw error; });
        assert.equal(await deadline(appExit, timeout.cleanup, 'Close the app with its caption button'), 0);
        summary.ui = true;
      }
    }
  } catch (error) {
    // Set GETCONTEXT_TEST_FAILURE_SHOT to a .png path to see what the app showed.
    if (process.env.GETCONTEXT_TEST_FAILURE_SHOT) await shown?.screenshot({ path: process.env.GETCONTEXT_TEST_FAILURE_SHOT, timeout: 5000 }).catch(() => {});
    failure = new Error(`${stage}: ${String(error?.message ?? error).split('\n').slice(0, 12).join('\n')}`);
  } finally {
    const cleanup = async (action) => {
      try { await action(); } catch { summary.cleanupFailed = true; }
    };
    if (browser) await cleanup(() => deadline(browser.close(), timeout.cleanup, 'Disconnect Playwright'));
    if (app) await cleanup(async () => {
      stopTree(app);
      await deadline(appExit.catch(() => {}), timeout.cleanup, 'Stop the acceptance app');
    });
    if (isolated) await cleanup(() => isolated.dispose());
    if (manifest) await cleanup(() => runNode([path.join(fixtureScripts, 'dispose.mjs'), manifest], {
      label: 'Dispose of Git fixture', limit: timeout.cleanup, quiet: true,
    }));
    if (appData) await cleanup(async () => {
      assert.equal(await realpath(appData), appData);
      assert.equal(path.dirname(appData), temp());
      assert(path.basename(appData).startsWith('getcontext-native-'));
      await rm(appData, { recursive: true, maxRetries: 6, retryDelay: 100 });
    });
    console.log(JSON.stringify(summary));
  }
  if (failure) throw failure;
  assert(!summary.cleanupFailed, 'Could not remove the temporary fixture or WebView2 profile');
}

const args = process.argv.slice(2);
if (args.length === 1 && ['--help', '-h'].includes(args[0])) {
  console.log(usage);
} else {
  try {
    await run(args);
    console.log('Native WebView2 acceptance passed.');
  } catch (error) {
    // Keep machine paths and raw Chromium diagnostics out of test reports.
    const roots = [temp(), project, process.env.USERPROFILE].filter(Boolean);
    const message = roots.reduce((message, root) => message.replaceAll(root, '<local>'), String(error.message ?? error));
    console.error(message);
    process.exitCode = 1;
  }
}
