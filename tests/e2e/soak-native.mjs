import assert from 'node:assert/strict';
import { execFile, spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { mkdtemp, realpath, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import path from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { chromium } from '@playwright/test';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { build } from 'vite';
import { loadManifest, temp } from '../fixtures/common.mjs';

export const project = fileURLToPath(new URL('../../', import.meta.url));
const fixtures = path.join(project, 'tests', 'fixtures');
const exec = promisify(execFile);

export function timed(promise, milliseconds, label) {
  const timer = new AbortController();
  return Promise.race([
    promise,
    pause(milliseconds, undefined, { signal: timer.signal }).then(() => {
      throw new Error(`${label} exceeded ${milliseconds} ms`);
    }),
  ]).finally(() => timer.abort());
}

export async function until(check, milliseconds, label) {
  const end = performance.now() + milliseconds;
  while (performance.now() < end) {
    const result = await timed(check(), Math.max(1, end - performance.now()), label);
    if (result) return result;
    await pause(100);
  }
  throw new Error(`${label} exceeded ${milliseconds} ms`);
}

function stopTree(child) {
  if (!child.pid || child.exitCode !== null || child.signalCode !== null) return;
  const result = spawnSync(path.join(process.env.SystemRoot, 'System32', 'taskkill.exe'),
    ['/PID', String(child.pid), '/T', '/F'], { timeout: 10_000, windowsHide: true, stdio: 'ignore' });
  if (result.status !== 0) child.kill();
}

function runScript(script, args, { timeout, signal } = {}) {
  return exec(process.execPath, [path.join(fixtures, script), ...args], {
    cwd: project, windowsHide: true, timeout, signal,
  }).then(({ stdout }) => stdout.trim());
}

async function loopbackPort() {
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

async function bundleProbe() {
  const bundle = await build({
    configFile: false, plugins: [svelte({ configFile: false })], logLevel: 'silent',
    build: {
      target: 'chrome130', write: false,
      lib: { entry: fileURLToPath(new URL('./native-ipc.mjs', import.meta.url)), name: 'getcontextNativeProbe', formats: ['iife'] },
    },
  });
  const [output] = Array.isArray(bundle) ? bundle : [bundle];
  const [chunk] = output.output;
  assert.equal(chunk.type, 'chunk', 'Expected the bundled native IPC probe');
  return chunk.code;
}

export async function withNativeSandbox(executable, run) {
  assert.equal(process.platform, 'win32', 'The WebView2 soak requires Windows');
  assert(path.extname(executable).toLowerCase() === '.exe' && readFileSync(executable).includes('GETCONTEXT_TEST_APP_DATA'),
    'Expected a debug Tauri executable with GETCONTEXT_TEST_APP_DATA support');
  let manifest;
  let appData;
  let app;
  let appExit;
  let browser;
  let failure;
  const controller = new AbortController();
  const interrupted = () => controller.abort(new Error('Soak interrupted'));
  process.once('SIGINT', interrupted);
  try {
    const bundle = await timed(bundleProbe(), 30_000, 'Bundle native IPC probe');
    manifest = await runScript('generate.mjs', [], { timeout: 120_000 });
    const fixture = loadManifest(manifest);
    appData = await mkdtemp(path.join(temp(), 'getcontext-native-soak-'));
    const profile = path.join(appData, 'webview2');
    const port = await loopbackPort();
    const endpoint = `http://127.0.0.1:${port}`;
    const cleanEnv = Object.fromEntries(Object.entries(process.env)
      .filter(([key]) => !/^(?:GIT_|WEBVIEW2_|GETCONTEXT_TEST_APP_DATA$|CODEX_HOME$)/i.test(key)));
    const gitControl = path.join(fixture.world, 'git-control');
    app = spawn(executable, [], {
      cwd: appData, windowsHide: true, stdio: 'ignore',
      env: {
        ...cleanEnv,
        GETCONTEXT_TEST_APP_DATA: appData,
        WEBVIEW2_USER_DATA_FOLDER: profile,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-address=127.0.0.1 --remote-debugging-port=${port}`,
        CODEX_HOME: path.join(fixture.fakeHome, '.codex'),
        GIT_CONFIG_NOSYSTEM: '1',
        GIT_CONFIG_GLOBAL: path.join(gitControl, 'global'),
        GIT_CONFIG_SYSTEM: path.join(gitControl, 'system'),
        GIT_TEMPLATE_DIR: path.join(gitControl, 'empty'),
        GIT_ALLOW_PROTOCOL: 'file',
      },
    });
    appExit = new Promise((resolve, reject) => {
      app.once('exit', resolve);
      app.once('error', reject);
    });
    const exited = appExit.then((code) => { throw new Error(`App exited during the soak (${code ?? 'terminated'})`); });
    void exited.catch(() => {});
    await Promise.race([exited, until(async () => {
      const response = await fetch(`${endpoint}/json/version`, { signal: AbortSignal.timeout(500) }).catch(() => null);
      return response?.ok && existsSync(path.join(appData, 'state.db')) && existsSync(profile);
    }, 30_000, 'Isolated WebView2 profile, CDP endpoint and app database')]);
    browser = await chromium.connectOverCDP(endpoint, { timeout: 30_000, noDefaults: true });
    const page = await until(async () => browser.contexts().flatMap((context) => context.pages())
      .find((candidate) => /^https?:\/\/tauri\.localhost\//.test(candidate.url())), 30_000, 'Packaged Tauri page');
    const installProbe = async () => {
      const cdp = await page.context().newCDPSession(page);
      try {
        const installed = await timed(cdp.send('Runtime.evaluate', { expression: `${bundle}\nvoid 0;` }),
          15_000, 'Install the native IPC probe');
        assert(!installed.exceptionDetails, 'Could not inject the native IPC probe');
      } finally {
        await cdp.detach();
      }
    };
    await installProbe();
    const ipc = (method, ...parameters) => Promise.race([exited, timed(page.evaluate(
      ({ method, parameters }) => window.getcontextNativeProbe[method](...parameters), { method, parameters },
    ), 15_000, `Tauri IPC ${method}`)]);
    await run({
      page, ipc, fixture, installProbe, signal: controller.signal, pid: app.pid, profile,
      simulate: (scenario, ...args) => runScript('simulate.mjs', [manifest, scenario, ...args.map(String)], {
        timeout: 30_000, signal: controller.signal,
      }),
    });
  } catch (error) {
    failure = error;
  } finally {
    process.off('SIGINT', interrupted);
    const cleanup = async (action) => {
      try { await action(); } catch (error) {
        failure = failure ? new AggregateError([failure, error], `${failure.message}\nCleanup: ${error.message}`) : error;
      }
    };
    if (browser) await cleanup(() => timed(browser.close(), 10_000, 'Disconnect Playwright'));
    if (app) await cleanup(async () => {
      stopTree(app);
      await timed(appExit.catch(() => {}), 10_000, 'Stop the soak app');
    });
    if (manifest) await cleanup(() => runScript('dispose.mjs', [manifest], { timeout: 20_000 }));
    if (appData) await cleanup(async () => {
      assert.equal(await realpath(appData), appData);
      assert.equal(path.dirname(appData), temp());
      assert(path.basename(appData).startsWith('getcontext-native-soak-'));
      await rm(appData, { recursive: true, maxRetries: 6, retryDelay: 100 });
    });
  }
  if (failure) throw failure;
}

export async function privateWorkingSet(pid, profile, signal) {
  const script = String.raw`
    $ErrorActionPreference = 'Stop'
    $appId = [int]$env:GETCONTEXT_SOAK_PID
    $profile = $env:GETCONTEXT_SOAK_PROFILE
    $processes = @(Get-CimInstance Win32_Process -Filter "ProcessId = $appId OR Name = 'msedgewebview2.exe'")
    $family = [Collections.Generic.HashSet[uint32]]::new()
    [void]$family.Add($appId)
    do {
      $oldCount = $family.Count
      foreach ($proc in $processes) {
        if ($family.Contains($proc.ParentProcessId) -or
            ($proc.CommandLine -and $proc.CommandLine.IndexOf($profile, [StringComparison]::OrdinalIgnoreCase) -ge 0)) {
          [void]$family.Add($proc.ProcessId)
        }
      }
    } while ($oldCount -ne $family.Count)
    $filter = ($family | ForEach-Object { "IDProcess = $_" }) -join ' OR '
    $counters = @{}
    Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter $filter |
      ForEach-Object { $counters[[uint32]$_.IDProcess] = $_.WorkingSetPrivate }
    $targets = @($processes | Where-Object { $family.Contains($_.ProcessId) })
    if ($null -eq $counters[[uint32]$appId] -or
        -not ($targets | Where-Object { $_.CommandLine -match '--type=renderer' })) {
      throw 'Expected both the isolated app and its WebView2 renderer'
    }
    $samples = @(foreach ($proc in $targets) {
      $bytes = $counters[$proc.ProcessId]
      if ($null -eq $bytes) { throw 'Private working set missing for a sampled process' }
      $role = if ($proc.ProcessId -eq $appId) { 'app' }
        elseif ($proc.CommandLine -match '--type=([^\s"]+)') { $Matches[1] }
        else { 'browser' }
      @{ pid = $proc.ProcessId; role = $role; privateWorkingSetBytes = [long]$bytes }
    })
    ConvertTo-Json -InputObject $samples -Compress
  `;
  const { stdout } = await exec('powershell.exe', [
    '-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64'),
  ], {
    env: { ...process.env, GETCONTEXT_SOAK_PID: String(pid), GETCONTEXT_SOAK_PROFILE: profile },
    windowsHide: true, timeout: 15_000, signal,
  });
  const processes = JSON.parse(stdout.trim());
  const totalBytes = processes.reduce((total, entry) => total + entry.privateWorkingSetBytes, 0);
  return { totalBytes, processes };
}
