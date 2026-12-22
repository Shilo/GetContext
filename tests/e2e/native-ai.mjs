// Native Windows acceptance for AI routes: the real app, real agent CLIs and
// APIs, on a disposable repository under %TEMP%. It drives commit drafts per
// route, pull request drafts through IPC, review per reviewer, and the
// failure paths: Stop, a checkout change while drafting, an invalid key, an
// unknown model and a request for a route other than the chosen one.
//
// Usage: node tests/e2e/native-ai.mjs --exe <debug.exe> [--routes a,b] [--reviewers a,b]
// Needs signed-in CLIs for the subscription routes. The DeepSeek routes need
// DEEPSEEK_API_KEY: the script saves it to Windows Credential Manager for the
// run and removes it afterwards unless one was saved before.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, writeFileSync, readFileSync, readdirSync } from 'node:fs';
import { mkdir, mkdtemp, realpath, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { chromium, expect } from '@playwright/test';

const OPENCODE = 'opencode:opencode-go/deepseek-v4.1-flash';
const DEEPSEEK = 'api:deepseek:deepseek-flash';
const ROUTES = ['claude-subscription', 'codex-chatgpt', OPENCODE, DEEPSEEK];
const REVIEWERS = ['claude-subscription', OPENCODE];
const TOOL = (route) => route.startsWith('claude') ? 'Claude Code' : route.startsWith('codex') ? 'Codex'
  : route.startsWith('opencode:') ? 'OpenCode' : route.startsWith('api:deepseek:') ? 'DeepSeek API' : 'OpenAI API';
const SHORT = (tool) => tool.replace(/ Code$/, '');

function args() {
  const list = process.argv.slice(2);
  const value = (flag) => { const i = list.indexOf(flag); return i >= 0 ? list[i + 1] : undefined; };
  const exe = value('--exe');
  assert(exe && existsSync(exe), 'Pass --exe with a debug build that honors GETCONTEXT_TEST_APP_DATA');
  const subscriptions = list.includes('--subscriptions-only');
  if (subscriptions) {
    assert(!value('--routes') && !value('--reviewers'), 'Subscription smoke uses a fixed pair of writers and one reviewer');
    return { exe: path.resolve(exe), subscriptions, routes: ['claude-subscription', 'codex-chatgpt'], reviewers: ['claude-subscription'] };
  }
  return {
    subscriptions,
    exe: path.resolve(exe),
    // An empty list skips that part: --routes "" runs only the failure checks.
    routes: value('--routes')?.split(',').filter(Boolean) ?? ROUTES,
    reviewers: value('--reviewers')?.split(',').filter(Boolean) ?? REVIEWERS,
  };
}

function git(cwd, ...rest) {
  const result = spawnSync('git', ['--no-optional-locks', '-c', 'gc.auto=0', '-c', 'maintenance.auto=false', '-c', 'core.fsmonitor=false', '-c', 'core.quotepath=off', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', '-c', 'core.autocrlf=false', ...rest],
    { cwd, encoding: 'utf8', windowsHide: true });
  assert.equal(result.status, 0, `git ${rest.join(' ')}: ${result.stderr}`);
  return result.stdout.trim();
}

function fixture(world) {
  const remote = path.join(world, 'origin.git');
  const repo = path.join(world, 'repos', 'shop');
  spawnSync('git', ['init', '-q', '--bare', '-b', 'main', remote], { windowsHide: true });
  spawnSync('git', ['init', '-q', '-b', 'main', repo], { windowsHide: true });
  // The desktop app commits too. Keep its author synthetic like the setup commits.
  git(repo, 'config', '--local', 'user.name', 'Fixture');
  git(repo, 'config', '--local', 'user.email', 'fixture@example.invalid');
  writeFileSync(path.join(repo, 'payments.ts'), [
    '/**',
    ' * Charges the customer. `amount` is in whole cents and must never be',
    ' * divided or rounded: the processor rejects fractional cents.',
    ' */',
    'export function charge(amount: number): void {',
    '  if (!Number.isInteger(amount)) throw new Error("charge takes whole cents");',
    '  console.log("charging", amount);',
    '}',
    '',
  ].join('\n'));
  writeFileSync(path.join(repo, 'cart.ts'), 'import { charge } from "./payments";\n\nexport function checkout(cents: number[]): void {\n  const total = cents.reduce((sum, item) => sum + item, 0);\n  charge(total);\n}\n');
  git(repo, 'add', '.');
  git(repo, 'commit', '-q', '-m', 'Add checkout and payments');
  git(repo, 'remote', 'add', 'origin', remote);
  git(repo, 'push', '-q', '-u', 'origin', 'main');
  git(repo, 'switch', '-q', '-c', 'feature/discount');
  writeFileSync(path.join(repo, 'discount.ts'), 'export const DISCOUNT = 0.1;\n');
  git(repo, 'add', '.');
  git(repo, 'commit', '-q', '-m', 'Add a ten percent discount constant');
  git(repo, 'push', '-q', '-u', 'origin', 'feature/discount');
  return repo;
}

/** A small uncommitted change: the cents bug, worded differently each time. */
let expectedCart;
function change(repo, n) {
  expectedCart = `import { charge } from "./payments";\n\nexport function checkout(cents: number[]): void {\n  const total = cents.reduce((sum, item) => sum + item, 0);\n  // Show dollars in the receipt (${n}).\n  charge(total / 100);\n}\n`;
  writeFileSync(path.join(repo, 'cart.ts'), expectedCart);
}

async function port() {
  const server = createServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
}

async function until(check, ms, label) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const value = await check().catch(() => undefined);
    if (value) return value;
    await pause(150);
  }
  throw new Error(`${label} took longer than ${ms} ms`);
}

const { exe, routes, reviewers, subscriptions } = args();
// The app accepts test data only in a getcontext-native-* folder directly inside temp.
const world = await realpath(await mkdtemp(path.join(os.tmpdir(), 'getcontext-native-ai-')));
const appData = world;
const profile = path.join(appData, 'webview2');
const results = { drafts: {}, pullRequests: {}, reviews: {}, failures: {} };
let app;
let browser;
let page;
let removeKey = false;
let repo;
function checkFixture() {
  assert.equal(path.dirname(world), os.tmpdir());
  assert(path.basename(world).startsWith('getcontext-native-ai-'));
  assert(!readdirSync(world, { recursive: true, withFileTypes: true }).some(item => item.isSymbolicLink()));
  for (const cwd of [repo, path.join(world, 'origin.git')]) {
    // The local origin is bare. Checking its ref works without a working tree.
    assert.equal(git(cwd, 'for-each-ref', '--format=%(refname)', 'refs/stash'), '');
    assert.equal(git(cwd, 'rev-list', 'HEAD', '--not', '--branches', '--remotes'), '');
    // A discarded draft may leave an unreferenced candidate commit. Check its exact change.
    const objects = git(cwd, 'fsck', '--no-reflogs', '--unreachable');
    for (const [, oid] of objects.matchAll(/^unreachable commit ([a-f0-9]+)$/gm)) {
      assert.equal(cwd, repo);
      assert.equal(git(repo, 'diff', '--name-only', oid + '^', oid), 'cart.ts');
      const content = git(repo, 'show', oid + ':cart.ts');
      assert.equal(content.replace(/receipt \(\d+\)/, 'receipt (n)'), expectedCart.trim().replace(/receipt \(\d+\)/, 'receipt (n)'));
    }
  }
  assert.equal(git(repo, 'branch', '--show-current'), 'feature/discount');
  assert.equal(git(repo, 'worktree', 'list', '--porcelain').split('worktree ').length, 2);
  const status = git(repo, 'status', '--porcelain', '--ignored', '-uall');
  if (status) {
    assert.equal(status, 'M cart.ts');
    assert.equal(git(repo, 'diff', '--cached', '--name-only'), '');
    assert.equal(readFileSync(path.join(repo, 'cart.ts'), 'utf8'), expectedCart);
  }
}

const invoke = (command, payload) => page.evaluate(([c, p]) => window.__TAURI_INTERNALS__.invoke(c, p), [command, payload]);
const setPref = (preference, value) => invoke('set_preference', { preference, value });

try {
  repo = fixture(world);
  await mkdir(profile, { recursive: true });
  const cdp = await port();
  app = spawn(exe, [], {
    cwd: world, windowsHide: true, stdio: 'ignore',
    env: {
      ...process.env,
      GETCONTEXT_TEST_APP_DATA: appData,
      WEBVIEW2_USER_DATA_FOLDER: profile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-address=127.0.0.1 --remote-debugging-port=${cdp}`,
    },
  });
  await until(async () => (await fetch(`http://127.0.0.1:${cdp}/json/version`)).ok, 30_000, 'WebView2 endpoint');
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${cdp}`, { noDefaults: true });
  page = await until(async () => browser.contexts().flatMap((c) => c.pages()).find((p) => /tauri\.localhost/.test(p.url())), 30_000, 'App page');
  await page.waitForFunction(() => typeof window.__TAURI_INTERNALS__?.invoke === 'function');

  const root = await invoke('add_root', { path: path.dirname(repo) });
  assert(root.id, 'The fixture folder was not added');
  const options = await invoke('ai_options');
  const hadKey = options.keys.deepSeek;
  // The failure checks use the DeepSeek route, so the key is needed either way.
  if (!subscriptions && !hadKey) {
    assert(process.env.DEEPSEEK_API_KEY, 'DEEPSEEK_API_KEY is needed for the DeepSeek routes');
    await invoke('save_ai_key', { credential: 'deepSeek', key: process.env.DEEPSEEK_API_KEY });
    removeKey = true;
  }

  const wait = { timeout: 30_000 };
  // The next step waits 45 s after the last file write (SETTLE_MS) before it offers a commit.
  const settled = { timeout: 120_000 };
  const head = () => git(repo, 'rev-parse', 'HEAD');
  async function open() {
    await page.reload();
    await page.waitForFunction(() => typeof window.__TAURI_INTERNALS__?.invoke === 'function');
    // Wait for the scan to list the fixture, then open it from search.
    await until(async () => (await invoke('list_repositories')).length > 0, 60_000, 'Fixture listed');
    await page.locator('.checkout-trigger').click(wait);

    const search = page.getByRole('combobox', { name: 'Search all folders' });
    await search.fill(repo, wait);
    await search.press('Enter', wait);
  }
  async function scanOnce() {
    // The app scans a new root when it loads; a reload triggers that.
    await page.reload();
    await until(async () => (await invoke('list_repositories')).length > 0, 60_000, 'Fixture scanned');
  }
  await scanOnce();
  const checkoutId = (await invoke('list_repositories'))[0].checkouts[0].id;
  const continueNotice = async (name) => {
    const notice = page.getByRole('dialog', { name });
    // Shown once per route; isVisible doesn't wait, so wait for it briefly.
    const shown = await notice.waitFor({ state: 'visible', timeout: 4_000 }).then(() => true, () => false);
    if (shown) await notice.getByRole('button', { name: 'Continue' }).click();
  };
  const commitButton = () => page.getByRole('button', { name: 'Commit 1 file', exact: true });
  const manualForm = page.getByRole('dialog', { name: 'Commit changes' });
  async function closeForm() {
    await manualForm.getByRole('button', { name: 'Cancel' }).click().catch(() => page.keyboard.press('Escape'));
    await expect(manualForm).toBeHidden(wait);
  }

  let n = 0;
  for (const route of routes) {
    const tool = TOOL(route);
    await setPref('aiDraftRoute', route);
    change(repo, ++n);
    await open();
    await expect(commitButton()).toBeVisible(settled);
    const before = head();
    const started = Date.now();
    await commitButton().click();
    await continueNotice(`${tool} writes it`);
    const receipt = page.getByRole('region', { name: 'Last commit' });
    await expect(receipt.or(manualForm)).toBeVisible({ timeout: 120_000 });
    if (await manualForm.isVisible()) throw new Error(`${tool} draft could not finish: ${await manualForm.locator('.warning-text, [role="alert"]').allTextContents()}`);
    await expect(receipt).toContainText(`Drafted by ${tool}.`, wait);
    const ms = Date.now() - started;
    assert.notEqual(head(), before, `${route} must commit`);
    results.drafts[route] = { ms, subject: git(repo, 'log', '-1', '--format=%s') };

    const prStarted = Date.now();
    const pr = await invoke('draft_pull_request', { checkoutId, route, request: Date.now() * 1000 + n, expectedHead: head() });
    results.pullRequests[route] = { ms: Date.now() - prStarted, title: pr.text?.split('\n')[0] ?? null, fallback: pr.fallback };
    assert(pr.text, `${route} PR draft: ${pr.fallback}`);
    console.log(route, results.drafts[route], results.pullRequests[route]);
  }

  // A request for a route other than the chosen one sends nothing.
  {
    await setPref('aiDraftRoute', 'claude-subscription');
    // A fresh, newest request ID: only the route check can refuse it.
    const other = await invoke('draft_pull_request', { checkoutId, route: DEEPSEEK, request: Date.now() * 1000 + 999, expectedHead: head() });
    assert.equal(other.text, null);
    assert.match(other.fallback ?? '', /^AI settings changed/);
    results.failures.otherRoute = other.fallback;
  }

  // Stop: the draft is discarded and nothing commits.
  {
    await setPref('aiDraftRoute', 'claude-subscription');
    change(repo, ++n);
    await open();
    const before = head();
    await commitButton().click(settled);
    await continueNotice('Claude Code writes it');
    await page.getByRole('button', { name: 'Stop' }).first().click(wait);
    // Either the draft never started (nothing was sent) or its answer was dropped.
    await expect(manualForm).toContainText(/Stopped\. (Nothing was committed|Your changes weren’t sent after that)\./, { timeout: 30_000 });
    await pause(8_000);
    assert.equal(head(), before, 'Stop must not commit');
    results.failures.stop = (await manualForm.innerText()).match(/Stopped\. [^.]*\./)?.[0];
    await closeForm();
  }

  // The checkout changes while the draft is written: nothing commits.
  {
    await setPref('aiDraftRoute', 'codex-chatgpt');
    await open();
    const before = head();
    await commitButton().click(settled);
    await continueNotice('Codex writes it');
    // Change the file once the draft is in flight (Codex takes several seconds).
    await expect(page.getByRole('button', { name: 'Stop' }).first()).toBeVisible(wait);
    // The commit is prepared first; change the file only once Codex is running.
    // Preparing takes about a second here and Codex then several, so 4 s
    // lands inside the draft. (Process detection is unreliable: the Codex
    // desktop app runs codex.exe too.) If the change lands before preparing,
    // the commit is of the new content, which is correct; the check below says so.
    await pause(4_000);
    const prepared = git(repo, 'diff', 'HEAD', '--', 'cart.ts');
    change(repo, ++n);
    const changedAt = Date.now();
    await until(async () => await manualForm.isVisible() || head() !== before, 60_000, 'Form or commit');
    results.failures.changedDuringDraftMs = Date.now() - changedAt;
    if (await manualForm.isVisible()) {
      const shown = await manualForm.innerText();
      results.failures.changedDuringDraft = shown.split('\n').find((line) => /changed|stale|again/i.test(line)) ?? shown.slice(0, 300);
    }
    if (head() !== before) {
      results.failures.preparedBeforeChange = prepared.split('\n').filter((line) => /^[+-] /.test(line));
      results.failures.changedDuringDraftCommit = {
        log: git(repo, 'log', '-3', '--format=%h %s'),
        committed: git(repo, 'show', 'HEAD:cart.ts').split('\n').find((line) => line.includes('receipt')),
        working: git(repo, 'diff', 'HEAD', '--', 'cart.ts').split('\n').filter((line) => /^[+-] /.test(line)),
        changeNumber: n,
      };
    }
    if (head() !== before) {
      // Only acceptable when the change landed before preparing: then the
      // commit holds exactly what is in the folder now.
      assert.equal(git(repo, 'diff', 'HEAD', '--', 'cart.ts'), '', 'A changed checkout must not commit the old content');
      results.failures.changedDuringDraft = 'inconclusive: the change landed before preparing; the commit holds the new content';
    }
    if (await manualForm.isVisible()) await closeForm();
  }

  // An invalid key falls back without trying anything else. Skipped when the
  // user already saved a key, which this would overwrite.
  if (!subscriptions && !hadKey) {
    await invoke('save_ai_key', { credential: 'deepSeek', key: 'sk-invalid-getcontext-native-0000000000' });
    await setPref('aiDraftRoute', DEEPSEEK);
    await open();
    const before = head();
    await commitButton().click(settled);
    await continueNotice('DeepSeek API writes it');
    await expect(manualForm).toContainText('DeepSeek refused the key', { timeout: 30_000 });
    assert.equal(head(), before);
    results.failures.invalidKey = 'DeepSeek refused the key or sign-in.';
    await closeForm();
    await invoke('save_ai_key', { credential: 'deepSeek', key: process.env.DEEPSEEK_API_KEY });
  }

  // An unknown model falls back without substituting another.
  if (!subscriptions) {
    await setPref('aiDraftRoute', 'api:deepseek:no-such-model-getcontext');
    await open();
    const before = head();
    await commitButton().click(settled);
    await continueNotice('DeepSeek API writes it');
    await expect(manualForm).toContainText('doesn’t offer that model', { timeout: 30_000 });
    assert.equal(head(), before);
    results.failures.unknownModel = 'DeepSeek doesn’t offer that model to this account.';
    await closeForm();
  }

  // Give the reviewer a fresh change even when the concurrent edit was committed.
  if (subscriptions) change(repo, ++n);
  // Review: the bug is only visible against the unchanged payments.ts.
  for (const route of reviewers) {
    const tool = TOOL(route);
    await setPref('aiReviewRoute', route);
    await open();
    const before = head();
    const status = git(repo, 'status', '--porcelain');
    const started = Date.now();
    await page.getByRole('button', { name: `Ask ${SHORT(tool)}`, exact: true }).click(wait);
    await page.getByRole('button', { name: /^Review changes/ }).click(wait);
    await continueNotice(`${tool} reads this`);
    const finding = page.getByRole('group', { name: new RegExp(`^${SHORT(tool)} flagged cart\\.ts:`) }).first();
    await expect(finding).toBeVisible({ timeout: 200_000 });
    const text = await finding.innerText();
    results.reviews[route] = { ms: Date.now() - started, mentionsCents: /cent|100|divid|fraction|integer/i.test(text) };
    assert.equal(head(), before, 'Review must not commit');
    assert.equal(git(repo, 'status', '--porcelain'), status, 'Review must not change the checkout');
    console.log(route, results.reviews[route]);
  }
} finally {
  if (removeKey && page) await invoke('delete_ai_key', { credential: 'deepSeek' }).catch(() => { results.keyLeft = true; });
  await browser?.close().catch(() => {});
  if (app?.pid) spawnSync('taskkill', ['/PID', String(app.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' });
  await pause(1_000);
  try {
    checkFixture();
    await rm(world, { recursive: true, force: true, maxRetries: 6, retryDelay: 200 });
  } catch (error) {
    results.leftFixture = world;
    console.error('Fixture retained for inspection', error);
    process.exitCode = 1;
  }
  console.log(JSON.stringify(results, null, 2));
}
