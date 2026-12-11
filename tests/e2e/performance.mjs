import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdtemp, readFile, realpath, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import path from 'node:path';
import { parseArgs, promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';
import { gzipSync } from 'node:zlib';
import { chromium } from '@playwright/test';
import { build } from 'vite';
import { loadManifest, put, temp } from '../fixtures/common.mjs';

const runFile = promisify(execFile);
const project = fileURLToPath(new URL('../../', import.meta.url));
const localFile = (relative) => path.join(project, relative);
const windowsTool = (relative) => path.join(process.env.SystemRoot, 'System32', relative);
const timeout = 30_000;
const median = (values) => {
  const ordered = [...values].sort((a, b) => a - b);
  return (ordered[Math.floor((ordered.length - 1) / 2)] + ordered[Math.floor(ordered.length / 2)]) / 2;
};
const rounded = (value) => Math.round(value * 10) / 10;

async function artifact(filename) {
  const data = await readFile(filename);
  return { bytes: data.length, sha256: createHash('sha256').update(data).digest('hex') };
}

async function nodeScript(script, args = []) {
  return (await runFile(process.execPath, [localFile(script), ...args], {
    windowsHide: true, timeout: 120_000,
  })).stdout.trim();
}

async function portForWebView() {
  const server = createServer();
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
}

async function windowsProbe(mode, profile, pid = 0) {
  const { stdout } = await runFile(windowsTool('WindowsPowerShell/v1.0/powershell.exe'), [
    '-NoProfile', '-NonInteractive', '-File', localFile('tests/e2e/performance-counters.ps1'),
    '-Mode', mode, '-ProfilePath', profile, '-AppId', String(pid),
  ], { timeout, windowsHide: true });
  return JSON.parse(stdout);
}

function applicationEnv(fixture, appData, profile, port) {
  const env = Object.fromEntries(Object.entries(process.env)
    .filter(([key]) => !/^(GIT_|WEBVIEW2_|IGC_TEST_|CODEX_HOME$)/i.test(key)));
  const control = path.join(fixture.world, 'git-control');
  return {
    ...env,
    IGC_TEST_APP_DATA: appData,
    IGC_TEST_CLEANUP_HOME: fixture.fakeHome,
    CODEX_HOME: path.join(fixture.fakeHome, '.codex'),
    WEBVIEW2_USER_DATA_FOLDER: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-address=127.0.0.1 --remote-debugging-port=${port}`,
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: path.join(control, 'global'),
    GIT_CONFIG_SYSTEM: path.join(control, 'system'),
    GIT_TEMPLATE_DIR: path.join(control, 'empty'),
    GIT_ALLOW_PROTOCOL: 'file',
  };
}

async function launch(exe, fixture, appData, profile, ready, inspect) {
  const port = await portForWebView();
  const endpoint = `http://127.0.0.1:${port}`;
  assert(existsSync(exe), 'The application executable is missing');
  const started = performance.now();
  const proc = spawn(exe, [], {
    cwd: appData, env: applicationEnv(fixture, appData, profile, port), stdio: 'ignore', windowsHide: true,
  });
  const exited = new Promise((resolve, reject) => {
    proc.once('exit', resolve);
    proc.once('error', reject);
  });
  const unexpectedExit = exited.then((code) => { throw new Error(`App exited early (${code ?? 'terminated'})`); });
  void unexpectedExit.catch(() => {});
  let browser;
  try {
    const work = async () => {
      let isolated = false;
      while (performance.now() - started < timeout) {
        const debug = await fetch(`${endpoint}/json/version`, { signal: AbortSignal.timeout(500) }).catch(() => null);
        isolated = Boolean(debug?.ok && existsSync(path.join(appData, 'state.db')) && existsSync(profile));
        if (isolated) break;
        await sleep(20);
      }
      assert(isolated, 'Sandbox state, WebView2 profile and loopback CDP must exist before attaching');
      browser = await chromium.connectOverCDP(endpoint, { timeout, noDefaults: true });
      const pages = browser.contexts()[0].pages();
      const page = pages[0] ?? await browser.contexts()[0].waitForEvent('page', { timeout });
      await page.waitForURL(/^https?:\/\/tauri\.localhost\//, { timeout });
      await ready(page).waitFor({ timeout, state: 'visible' });
      const observedAt = performance.now();
      return {
        readyMs: rounded(observedAt - started),
        ...(await inspect(page, proc.pid, observedAt)),
      };
    };
    return await Promise.race([work(), unexpectedExit]);
  } finally {
    try {
      // Windows tracks the spawned handle even if the PID later becomes reusable.
      if (proc.pid && proc.exitCode === null && proc.signalCode === null) proc.kill();
      await exited.catch(() => {});
    } finally {
      await browser?.close().catch(() => {});
      if (existsSync(profile)) {
        const drained = await windowsProbe('Drain', profile);
        if (drained.orphaned) console.error(`Ended ${drained.orphaned} orphaned fixture WebView2 processes after 25 s`);
      }
    }
  }
}

async function initialFrontend(page) {
  // Snapshot before fetching bodies. Tauri serves embedded assets without HTTP gzip.
  const resources = await page.evaluate(async () => {
    const urls = [...new Set([
      location.href,
      ...performance.getEntriesByType('resource').map((entry) => entry.name),
    ])].filter((name) => new URL(name).origin === location.origin);
    return Promise.all(urls.map(async (url) => {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`Failed to read initial asset ${url}: ${response.status}`);
      const asset = new URL(url).pathname;
      const bytes = new Uint8Array(await response.arrayBuffer());
      let binary = '';
      for (let i = 0; i < bytes.length; i += 8192) {
        binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
      }
      return { asset, data: btoa(binary) };
    }));
  });
  const assets = resources.map(({ asset, data }) => ({
    asset, gzipBytes: gzipSync(Buffer.from(data, 'base64')).length,
  }));
  const scripts = assets.filter(({ asset }) => /\.[cm]?js$/.test(asset));
  assert(scripts.length > 0, 'Expected embedded production JS in the initial asset set');
  const total = (entries) => entries.reduce((sum, asset) => sum + asset.gzipBytes, 0);
  return { gzipBytes: total(assets), jsGzipBytes: total(scripts), assets };
}

async function seedCache(page, fixture, bundle) {
  const cdp = await page.context().newCDPSession(page);
  try {
    const injected = await cdp.send('Runtime.evaluate', { expression: `${bundle}\nvoid 0;` });
    assert(!injected.exceptionDetails, 'Failed to set up the real Tauri IPC probe');
    return await page.evaluate(async ({ paths, contentPath }) => {
      const client = window.igcNativeProbe;
      if ((await client.getRoots()).length || (await client.listRepositories()).length) {
        throw new Error('Expected an empty application database before creating fixture roots');
      }
      const scans = [];
      for (const rootPath of paths) {
        const root = await client.addRoot(rootPath);
        const began = performance.now();
        const { result } = await client.scan(root.id);
        if (!result.count) throw new Error('Fixture discovery found no repositories');
        scans.push({ repositories: result.count, complete: result.complete, ms: performance.now() - began });
      }
      const repos = await client.listRepositories();
      const normalize = (value) => value.startsWith('\\\\?\\') ? value.slice(4).toLowerCase() : value.toLowerCase();
      const checkout = repos.find((repo) => normalize(repo.path) === normalize(contentPath))
        ?.checkouts.find((tree) => tree.main)?.id;
      if (!checkout) throw new Error('Fixture content checkout missing from the saved catalog');
      return { scans, repositories: repos.length, checkout };
    }, { paths: fixture.roots, contentPath: fixture.content.path });
  } finally {
    await cdp.detach();
  }
}

async function hotRefresh(page, checkoutId) {
  return page.evaluate(async (id) => {
    const status = () => window.__TAURI_INTERNALS__.invoke('checkout_status', { checkoutId: id });
    await status();
    const samples = [];
    for (let n = 0; n < 11; n++) {
      const started = performance.now();
      await status();
      samples.push(Math.round((performance.now() - started) * 10) / 10);
    }
    return samples;
  }, checkoutId);
}

async function reviewScroll(page, fixture, files) {
  await page.locator('.repo-trigger').click({ timeout });
  await page.locator('#work-menu').getByRole('button', { name: /^Search / }).click({ timeout });
  const search = page.getByRole('combobox', { name: 'Search all checkouts' });
  await search.fill(fixture.content.path, { timeout });
  await search.press('Enter', { timeout });
  const viewport = page.locator('.review-page .page-scroll');
  const first = viewport.getByRole('region', { name: files[0], exact: true });
  await first.waitFor({ timeout, state: 'attached' });
  const fold = first.locator('.fold');
  if (await fold.getAttribute('aria-expanded') === 'false') await fold.click({ timeout });
  await first.scrollIntoViewIfNeeded({ timeout });
  await first.locator('[data-line-type="change-addition"]').first().waitFor({ timeout, state: 'attached' });
  return viewport.evaluate(async (node, fixtureFiles) => {
    const count = 120;
    const wanted = new Set(fixtureFiles);
    const blocks = [...node.querySelectorAll('.filewrap')]
      .filter((block) => wanted.has(block.getAttribute('aria-label')));
    if (blocks.length !== wanted.size) throw new Error('Missing files from the continuous Review fixture');
    const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
    const visited = new Set();
    let scrollDistancePx = 0;
    const start = await frame();
    let prior = start;
    const periods = [];
    node.scrollTop = 0;
    for (let n = 0; n < count; n++) {
      const before = node.scrollTop;
      const direction = n < count / 2 ? 1 : -1;
      node.scrollTop += direction * node.clientHeight * 0.75;
      scrollDistancePx += Math.abs(node.scrollTop - before);
      const current = await frame();
      periods.push(current - prior);
      prior = current;
      const viewport = node.getBoundingClientRect();
      for (const block of blocks) {
        const rect = block.getBoundingClientRect();
        if (rect.bottom > viewport.top && rect.top < viewport.bottom) visited.add(block);
      }
    }
    node.scrollTop = 0;
    if (visited.size < 5 || scrollDistancePx <= node.clientHeight) {
      throw new Error('The benchmark did not scroll through at least five fixture files');
    }
    const p95FrameMs = periods.sort((a, b) => a - b)[Math.ceil(0.95 * count) - 1];
    return { frames: count, files: wanted.size, filesVisited: visited.size, scrollDistancePx, fps: count * 1000 / (prior - start), p95FrameMs };
  }, files, { timeout });
}

function prepareReviewScroll(fixture) {
  return Array.from({ length: 30 }, (_, fileIndex) => {
    const filename = `000-scroll-${String(fileIndex).padStart(2, '0')}.txt`;
    const content = Array.from({ length: 160 }, (_, lineIndex) => `Fixture ${fileIndex} line ${lineIndex}\n`).join('');
    put(fixture.world, path.join(fixture.content.path, filename), content);
    return filename;
  });
}

async function run({ exe, installer, runs, diagnostic, scroll, baseline: baselineFile }) {
  assert.equal(process.platform, 'win32', 'This harness requires Windows and the installed WebView2 Runtime');
  assert(Number.isInteger(runs) && runs > 0, '--runs must be a positive integer');
  const executable = path.resolve(exe);
  const binary = await readFile(executable);
  assert(path.extname(executable).toLowerCase() === '.exe' &&
    binary.includes('Test app data must be an existing igc-native directory'),
  'Use a debug or fixture-profile release executable with the temp app-state guard');
  const baseline = JSON.parse(await readFile(baselineFile, 'utf8'));
  const baselineBytes = median(baseline.runs.flatMap((sample) => sample.idleMemory.map(({ totalBytes }) => totalBytes)));
  assert(baselineBytes > 0 && baseline.vscodeSnapshot.privateWorkingSetBytes > 0,
    'Baseline must include blank-shell and VS Code private working-set samples');
  const probe = await build({
    configFile: false, logLevel: 'silent',
    build: { write: false, lib: { entry: localFile('tests/e2e/native-ipc.mjs'), name: 'igcNativeProbe', formats: ['iife'] } },
  });
  const [output] = Array.isArray(probe) ? probe : [probe];
  const bundle = output.output.find((entry) => entry.type === 'chunk').code;
  let manifest;
  let appData;
  try {
    manifest = await nodeScript('tests/fixtures/generate.mjs');
    const fixture = loadManifest(manifest);
    const scrollFiles = scroll ? prepareReviewScroll(fixture) : undefined;
    appData = await mkdtemp(path.join(temp(), 'igc-native-'));
    const profile = path.join(appData, 'webview2');
    const setup = await launch(executable, fixture, appData, profile,
      (page) => page.getByRole('heading', { name: 'Find your repositories' }),
      async (page) => ({ initialFrontend: await initialFrontend(page), ...await seedCache(page, fixture, bundle) }));
    assert.equal(setup.repositories, fixture.discovery.expectedTopLevel.length + 1,
      'The saved catalog must contain all expected fixture checkouts and its submodule');
    const warm = [];
    for (let n = 0; n < runs; n++) {
      warm.push(await launch(executable, fixture, appData, profile,
        (page) => page.locator('.repo-trigger'),
        async (page, pid, readyAt) => {
          if (n !== runs - 1) return {};
          const idle = [];
          for (const seconds of [10, 15, 20]) {
            await sleep(Math.max(0, readyAt + seconds * 1000 - performance.now()));
            idle.push(await windowsProbe('Memory', profile, pid));
          }
          const hotRefreshMs = await hotRefresh(page, setup.checkout);
          return { idle, hotRefreshMs, ...(scrollFiles ? { reviewScroll: await reviewScroll(page, fixture, scrollFiles) } : {}) };
        }));
    }
    const last = warm.at(-1);
    const measuredInstaller = installer ? await artifact(path.resolve(installer)) : null;
    const idleBytes = median(last.idle.map((sample) => sample.privateWorkingSetBytes));
    const p50StartMs = median(warm.map(({ readyMs }) => readyMs));
    const p50RefreshMs = median(last.hotRefreshMs);
    const budget = (actual, limit) => ({ actual, limit, pass: actual <= limit });
    const budgets = {
      installerBytes: measuredInstaller ? budget(measuredInstaller.bytes, 10_000_000) : null,
      initialFrontendGzipBytes: budget(setup.initialFrontend.gzipBytes, 150_000),
      warmCachedSidebarP50Ms: budget(p50StartMs, 1000),
      hotCheckoutStatusP50Ms: budget(p50RefreshMs, 100),
      idleVsBlankShellBytes: budget(idleBytes, baselineBytes + 60 * 1024 ** 2),
      idleVsReferenceVSCodeBytes: budget(idleBytes, baseline.vscodeSnapshot.privateWorkingSetBytes / 4),
    };
    console.log(JSON.stringify({
      diagnostic, executable: await artifact(executable), installer: measuredInstaller,
      machine: await windowsProbe('Host', profile),
      memoryReference: { blankShellBytes: baselineBytes, vscodeBytes: baseline.vscodeSnapshot.privateWorkingSetBytes },
      initialFrontend: setup.initialFrontend,
      fixture: { repositories: setup.repositories, scans: setup.scans },
      firstRunFreshProfileMs: setup.readyMs, warm, budgets,
    }, null, 2));
    if (!diagnostic && Object.values(budgets).some((check) => check && !check.pass)) process.exitCode = 1;
  } finally {
    try {
      if (manifest) await nodeScript('tests/fixtures/dispose.mjs', [manifest]);
    } finally {
      if (appData) {
        assert.equal(await realpath(appData), appData);
        assert.equal(path.dirname(appData), temp());
        assert(path.basename(appData).startsWith('igc-native-'));
        await rm(appData, { recursive: true, maxRetries: 6, retryDelay: 100 });
      }
    }
  }
}

const { values } = parseArgs({
  options: {
    exe: { type: 'string' }, installer: { type: 'string' }, runs: { type: 'string', default: '5' },
    baseline: { type: 'string', default: localFile('docs/spikes/tauri/results.json') },
    diagnostic: { type: 'boolean', default: false }, scroll: { type: 'boolean' }, help: { type: 'boolean' },
  },
});
if (values.help) {
  console.log('Usage: node tests/e2e/performance.mjs --exe <exe> [--installer <nsis.exe>] [--runs <count>] [--baseline <json>] [--diagnostic] [--scroll]');
} else {
  assert(values.exe, 'Specify --exe or see --help');
  await run({ ...values, runs: Number(values.runs) });
}
