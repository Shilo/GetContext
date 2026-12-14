// Installs or unpacks the package that `npm run tauri build -- --debug --bundles <kind>` made, starts it with an
// isolated app profile, and checks it opens its window and keeps running. Saves a screenshot of the screen.
// It needs a desktop session; on Linux run it under xvfb-run with a D-Bus session. See tests/e2e/README.md.
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, readdirSync, statSync } from 'node:fs';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const project = fileURLToPath(new URL('../../', import.meta.url));
const usage = 'Usage: node tests/e2e/native-launch.mjs --bundle nsis|app|deb [--target <cargo target folder>] [--out <folder>]';
const kinds = { nsis: 'win32', app: 'darwin', deb: 'linux' };

const args = process.argv.slice(2);
const option = (name) => {
  const index = args.indexOf(name);
  return index >= 0 ? args[index + 1] : undefined;
};
const kind = option('--bundle');
if (!kinds[kind]) throw new Error(usage);
// The installer registers itself for the current user, which would disturb an installed GetContext.
if (kind === 'nsis' && !process.env.CI) throw new Error('The NSIS check installs the app for this user; it runs only in CI.');
if (kinds[kind] !== process.platform) throw new Error(`A ${kind} package runs on ${kinds[kind]}, not ${process.platform}.`);
const target = path.resolve(option('--target') ?? process.env.CARGO_TARGET_DIR ?? path.join(project, 'src-tauri', 'target'));
const out = path.resolve(option('--out') ?? path.join(process.env.RUNNER_TEMP ?? os.tmpdir(), 'igc-launch'));

async function until(check, milliseconds, label) {
  const end = Date.now() + milliseconds;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() > end) throw new Error(`Timed out waiting for ${label}`);
    await pause(250);
  }
}

function only(folder, test, label) {
  const found = existsSync(folder) ? readdirSync(folder).filter(test) : [];
  assert.equal(found.length, 1, `Expected one ${label} in ${folder}, found ${JSON.stringify(found)}`);
  return path.join(folder, found[0]);
}

const run = (file, list, options = {}) => execFileSync(file, list, { encoding: 'utf8', ...options }).trim();

/** Puts the package where it can run and returns its executable and a way to remove it. */
function unpack(bundle) {
  const folder = path.join(out, 'installed');
  if (kind === 'nsis') {
    const setup = only(bundle, (name) => name.endsWith('-setup.exe'), 'NSIS installer');
    // A per-user silent install into a disposable folder. /D must come last and stay unquoted.
    const result = spawnSync(setup, ['/S', `/D=${folder}`], { stdio: 'inherit' });
    assert.equal(result.status, 0, 'The installer failed');
    const exe = only(folder, (name) => name.endsWith('.exe') && !/^uninstall/i.test(name), 'installed executable');
    return {
      exe,
      remove: () => {
        const uninstaller = only(folder, (name) => /^uninstall.*\.exe$/i.test(name), 'uninstaller');
        spawnSync(uninstaller, ['/S'], { stdio: 'inherit' });
      },
    };
  }
  if (kind === 'app') {
    const app = only(bundle, (name) => name.endsWith('.app'), 'app bundle');
    const macos = path.join(app, 'Contents', 'MacOS');
    assert.ok(existsSync(path.join(app, 'Contents', 'Resources', 'icon.icns')), 'The app has no icon');
    return { exe: only(macos, () => true, 'app executable'), remove: () => {} };
  }
  const deb = only(bundle, (name) => name.endsWith('.deb'), 'Debian package');
  run('dpkg-deb', ['--extract', deb, folder]);
  const depends = run('dpkg-deb', ['--field', deb, 'Depends']);
  assert.match(depends, /(?:^|,\s*)git(?:\s|,|$)/, `The package must depend on git: ${depends}`);
  const share = path.join(folder, 'usr', 'share');
  only(path.join(share, 'applications'), (name) => name.endsWith('.desktop'), 'desktop entry');
  assert.ok(existsSync(path.join(share, 'icons', 'hicolor')), 'The package installs no icons');
  return { exe: only(path.join(folder, 'usr', 'bin'), () => true, 'executable'), remove: () => {} };
}

/** The titles of the app's visible top-level windows, as the desktop reports them. */
function windowTitles(pid) {
  try {
    if (kind === 'nsis') {
      return [run('powershell', ['-NoProfile', '-Command', `(Get-Process -Id ${pid}).MainWindowTitle`])].filter(Boolean);
    }
    if (kind === 'app') {
      const script = `tell application "System Events" to get name of windows of (first process whose unix id is ${pid})`;
      return run('osascript', ['-e', script]).split(', ').filter(Boolean);
    }
    const tree = run('xwininfo', ['-root', '-tree']);
    return [...tree.matchAll(/^\s*0x[0-9a-f]+ "([^"]+)"/gim)].map((match) => match[1]);
  } catch {
    return [];
  }
}

function screenshot(file) {
  if (kind === 'nsis') {
    const script = `Add-Type -AssemblyName System.Windows.Forms,System.Drawing;
      $b = [System.Windows.Forms.SystemInformation]::VirtualScreen;
      $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height;
      [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Left, $b.Top, 0, 0, $i.Size);
      $i.Save('${file.replace(/'/g, "''")}')`;
    run('powershell', ['-NoProfile', '-Command', script]);
  } else if (kind === 'app') {
    run('screencapture', ['-x', file]);
  } else {
    run('import', ['-window', 'root', file]);
  }
}

await rm(out, { recursive: true, force: true });
await mkdir(out, { recursive: true });
const bundle = path.join(target, 'debug', 'bundle', kind === 'app' ? 'macos' : kind);
const installed = unpack(bundle);
console.log(`Package: ${path.relative(target, bundle)} -> ${installed.exe}`);

// The debug build honors IGC_TEST_APP_DATA only for an igc-native-* folder directly inside the system temp folder.
const appData = await mkdtemp(path.join(os.tmpdir(), 'igc-native-'));
const env = { ...process.env, IGC_TEST_APP_DATA: appData };
const app = spawn(installed.exe, [], { cwd: appData, env, stdio: ['ignore', 'pipe', 'pipe'] });
let output = '';
app.stdout.on('data', (chunk) => { output += chunk; });
app.stderr.on('data', (chunk) => { output += chunk; });
let exitCode;
app.on('exit', (code, signal) => { exitCode = code ?? signal; });
const alive = () => {
  if (exitCode !== undefined) throw new Error(`The app exited early (${exitCode}).\n${output}`);
  return true;
};

try {
  await until(() => alive() && existsSync(path.join(appData, 'state.db')), 60_000, 'the app database');
  const titles = await until(() => {
    alive();
    const titles = windowTitles(app.pid);
    return titles.includes('GetContext') && titles;
  }, 60_000, 'the GetContext window');
  console.log(`Windows: ${JSON.stringify(titles)}`);
  // Let the page render the first screen before the picture, then make sure it is still running.
  await pause(5_000);
  screenshot(path.join(out, `${kind}.png`));
  alive();
  assert.ok(statSync(path.join(appData, 'state.db')).size > 0, 'The app database is empty');
  console.log('The app opened its window and kept running.');
} finally {
  if (exitCode === undefined) {
    if (kind === 'nsis') spawnSync('taskkill', ['/PID', String(app.pid), '/T', '/F']);
    else app.kill('SIGTERM');
    await until(() => exitCode !== undefined, 10_000, 'the app to exit').catch(() => app.kill('SIGKILL'));
  }
  installed.remove();
  await rm(appData, { recursive: true, force: true, maxRetries: 5 });
}
