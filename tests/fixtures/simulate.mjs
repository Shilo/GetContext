import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { git, loadManifest, ownPath, put } from './common.mjs';

const [manifestPath, mode, amount, interval, ...extra] = process.argv.slice(2);
assert(manifestPath && mode && extra.length === 0,
  'Usage: node tests/fixtures/simulate.mjs <manifest.json> <scenario> [amount] [interval-ms]');
const manifest = loadManifest(manifestPath);
const { world, activity, cleanup } = manifest;

function number(value, fallback, maximum) {
  if (value === undefined) return fallback;
  assert(/^\d+$/.test(value), `Expected a positive integer: ${value}`);
  const parsed = Number(value);
  assert(parsed > 0 && parsed <= maximum, `Expected an integer in [1, ${maximum}]: ${value}`);
  return parsed;
}

function repo(dir) {
  const cwd = ownPath(world, dir);
  const topLevel = call(cwd, 'rev-parse', '--show-toplevel');
  assert.equal(fs.realpathSync(topLevel), cwd, 'Expected the fixture checkout root');
  for (const ref of ['--absolute-git-dir', '--git-common-dir']) {
    const metadata = call(cwd, 'rev-parse', '--path-format=absolute', ref);
    assert.equal(fs.realpathSync(metadata), ownPath(world, path.normalize(metadata)));
  }
  return cwd;
}

function call(dir, ...args) {
  return git(world, dir, args).stdout.trim();
}

function stageAndCommit(dir, filename, message) {
  call(dir, 'add', '--', filename);
  call(dir, 'commit', '-m', message, '--', filename);
}

function event(name, data = {}) {
  console.log(JSON.stringify({ event: name, scenario: mode, ...data }));
}

async function storm() {
  const checkout = repo(activity.path);
  const files = number(amount, 400, 20_000);
  const pause = number(interval, 10, 60_000);
  for (let i = 0; i < files; i++) {
    put(world, path.join(checkout, 'node_modules', `fixture-dep-${i}`, 'index.js'),
      `export const build = ${Date.now()};\n`);
    if (i % 10 === 0) {
      put(world, path.join(checkout, 'storm-src', `edit-${i}.txt`), `watchable edit ${Date.now()}\n`);
      await delay(pause);
    }
  }
  event('complete', { ignoredFiles: files, visibleFiles: Math.ceil(files / 10) });
}

async function commitLoop() {
  const checkout = repo(activity.path);
  const count = number(amount, 20, 3_600);
  const pause = number(interval, 250, 60_000);
  const filename = 'agent-progress.txt';
  for (let i = 0; i < count; i++) {
    const head = call(checkout, 'rev-parse', 'HEAD');
    put(world, path.join(checkout, filename), `Agent edit ${i + 1}, based on ${head}\n`);
    stageAndCommit(checkout, filename, `Agent edit ${i + 1}\n\nT3-Head-Moved-At: ${new Date().toISOString()}`);
    event('commit', { head: call(checkout, 'rev-parse', 'HEAD') });
    if (i < count - 1) await delay(pause);
  }
  event('complete', { commits: count });
}

async function indexLock() {
  const checkout = repo(activity.path);
  const ms = number(amount, 5_000, 3_600_000);
  const lock = ownPath(world, path.resolve(call(checkout, 'rev-parse', '--path-format=absolute', '--git-path', 'index.lock')));
  const token = `fixture simulator ${process.pid}\n`;
  fs.writeFileSync(lock, token, { flag: 'wx' });
  try {
    event('ready', { path: lock });
    await delay(ms);
    const handle = ownPath(world, lock);
    assert.equal(fs.readFileSync(handle, 'utf8'), token, 'The fixture lock changed while held');
    fs.unlinkSync(handle);
    event('complete');
  } catch (error) {
    throw new Error(`Could not release the simulator's lock at ${lock}`, { cause: error });
  }
}

async function openFile() {
  assert.equal(process.platform, 'win32', 'open-file requires Windows file sharing semantics');
  const filename = ownPath(world, cleanup.openFile);
  const ms = number(amount, 5_000, 3_600_000);
  const script = `
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $handle = [System.IO.File]::Open($env:GETCONTEXT_FIXTURE_HELD_FILE, 'Open', 'Read', 'Read')
    try {
      [Console]::WriteLine('READY')
      Start-Sleep -Milliseconds ([int]$env:GETCONTEXT_FIXTURE_HOLD_MS)
    } finally {
      $handle.Dispose()
    }`;
  const child = spawn('powershell.exe', [
    '-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64'),
  ], {
    env: { ...process.env, GETCONTEXT_FIXTURE_HELD_FILE: filename, GETCONTEXT_FIXTURE_HOLD_MS: String(ms) },
    stdio: ['ignore', 'pipe', 'inherit'],
    windowsHide: true,
  });
  const closed = once(child, 'close');
  let output = '';
  let ready = false;
  child.stdout.setEncoding('utf8');
  child.stdout.on('data', (chunk) => {
    output += chunk;
    if (!ready && /^READY\r?\n/.test(output)) {
      ready = true;
      event('ready', { path: filename });
    }
  });
  const [code] = await closed;
  assert.equal(code, 0, `Windows file holder exited with code ${code}`);
  assert(ready, 'Windows file holder never reported readiness');
  event('complete');
}

function commitReviewed() {
  const checkout = repo(activity.review.path);
  const { file, blob } = activity.review;
  assert.equal(call(checkout, 'hash-object', '--', file), blob);
  stageAndCommit(checkout, file, 'Commit previously reviewed content');
  assert.equal(call(checkout, 'rev-parse', `HEAD:${file}`), blob);
  event('complete', { head: call(checkout, 'rev-parse', 'HEAD'), blob });
}

function amend() {
  const checkout = repo(activity.review.path);
  const { file, blob } = activity.review;
  assert.equal(call(checkout, 'rev-parse', `HEAD:${file}`), blob, 'Run commit-reviewed first');
  const before = call(checkout, 'rev-parse', 'HEAD');
  const tree = call(checkout, 'rev-parse', 'HEAD^{tree}');
  call(checkout, 'commit', '--amend', '-m', `Reword reviewed commit ${before}`, '--only');
  const head = call(checkout, 'rev-parse', 'HEAD');
  assert.notEqual(head, before);
  assert.equal(call(checkout, 'rev-parse', 'HEAD^{tree}'), tree);
  event('complete', { before, head, blob });
}

function rebase(conflict) {
  const scenario = conflict ? activity.rebaseConflict : activity.rebaseClean;
  const checkout = repo(scenario.path);
  const { before, upstream } = scenario;
  assert.equal(call(checkout, 'rev-parse', 'HEAD'), before, 'Expected the original fixture HEAD');
  const result = git(world, checkout, ['rebase', upstream], { status: conflict ? 1 : 0 });
  if (conflict) {
    assert.match(result.stdout + result.stderr, /CONFLICT \(content\)/);
    assert(call(checkout, 'ls-files', '--unmerged'));
    event('ready', { path: checkout, abort: ['git', '-C', checkout, 'rebase', '--abort'] });
    return;
  }
  const head = call(checkout, 'rev-parse', 'HEAD');
  const blob = call(checkout, 'rev-parse', 'HEAD:reviewed.txt');
  assert.notEqual(head, before);
  assert.equal(blob, call(checkout, 'rev-parse', `${before}:reviewed.txt`));
  event('complete', { before, head, blob });
}

switch (mode) {
  case 'storm': await storm(); break;
  case 'commit-loop': await commitLoop(); break;
  case 'index-lock': await indexLock(); break;
  case 'open-file': await openFile(); break;
  case 'commit-reviewed': commitReviewed(); break;
  case 'amend': amend(); break;
  case 'rebase-clean': rebase(false); break;
  case 'rebase-conflict': rebase(true); break;
  default: throw new Error(`Unknown scenario: ${mode}`);
}
