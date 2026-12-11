import assert from 'node:assert/strict';
import { unlinkSync } from 'node:fs';
import path from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { expect } from '@playwright/test';
import { ownPath, put, temp } from '../fixtures/common.mjs';
import { privateWorkingSet, project, timed, until, withNativeSandbox } from './soak-native.mjs';

const usage = 'Usage: node tests/e2e/soak.mjs [--exe <debug.exe>] [--seconds <seconds>] [--max-growth-mib <MiB>]';
const readerFile = '00-soak-reader.txt';
const burstFiles = 400;
const burstPaths = Array.from({ length: burstFiles / 10 }, (_, index) => `storm-src/edit-${index * 10}.txt`);
const wait = { timeout: 12_000 };
const mib = 1024 * 1024;
const sampleInterval = 30_000;

function options(args) {
  const result = { exe: path.join(project, 'src-tauri', 'target', 'debug', 'intuitive-git-client.exe'), seconds: 1860, growth: 60 };
  const seen = new Set();
  while (args.length) {
    const [name, value] = args.splice(0, 2);
    assert(value && !value.startsWith('--') && !seen.has(name), usage);
    seen.add(name);
    if (name === '--exe') {
      result.exe = path.resolve(value);
    } else {
      assert(['--seconds', '--max-growth-mib'].includes(name) && /^\d+$/.test(value) && Number.isSafeInteger(Number(value)), usage);
      assert(Number(value) > 0, usage);
      result[name === '--seconds' ? 'seconds' : 'growth'] = Number(value);
    }
  }
  return result;
}

function normalized(value) {
  return path.win32.normalize(value.replace(/^\\\\\?\\(?=[A-Za-z]:)/, '')).toLowerCase();
}

async function openReview({ page, ipc, fixture, installProbe }) {
  assert.deepEqual(await ipc('getRoots'), [], 'The app database must start with no roots');
  assert.deepEqual(await ipc('listRepositories'), [], 'The app catalog must start empty');
  const { world, activity } = fixture;
  put(world, path.join(activity.path, readerFile),
    Array.from({ length: 400 }, (_, index) => `Reader anchor at line ${index + 1}\n`).join(''));
  const rootPath = fixture.roots.find((root) => !path.relative(root, activity.path).startsWith('..'));
  assert(rootPath, 'The activity checkout must sit under a generated discovery root');
  const root = await ipc('addRoot', rootPath);
  await ipc('scan', root.id);
  const repos = await ipc('listRepositories');
  const repo = repos.find((entry) => normalized(entry.path) === normalized(activity.path));
  const checkout = repo?.checkouts.find((entry) => entry.main && entry.available);
  assert(checkout, 'Could not discover the generated activity checkout');
  await page.reload({ timeout: 30_000 });
  await installProbe();
  await page.locator('.repo-trigger').click(wait);
  await page.locator('#work-menu').getByRole('button', { name: /^Search / }).click(wait);
  const search = page.getByRole('combobox', { name: 'Search all checkouts' });
  await search.fill('activity', wait);
  await search.press('Enter', wait);
  const reader = page.getByRole('button', { name: `Untracked ${readerFile}`, exact: true });
  await expect(reader).toHaveAttribute('aria-current', 'true', wait);
  const viewport = page.getByRole('region', { name: `Diff for ${readerFile}` }).locator('.viewport:not(.waiting)');
  await expect(viewport).toBeVisible(wait);
  await viewport.evaluate((element) => { element.scrollTop = 500; }, undefined, wait);
  await until(async () => await viewport.evaluate((element) => element.scrollTop, undefined, wait) > 0,
    wait.timeout, 'A scrolled position in the reader diff');
  return { viewport, checkoutId: checkout.id };
}

async function observeReader(viewport) {
  await viewport.evaluate((diff, filename) => {
    const snapshot = () => {
      const row = document.querySelector('.file-row[aria-current="true"]');
      const list = document.querySelector('.file-list');
      const pane = document.querySelector('#review-panel');
      const rect = (element) => element?.getBoundingClientRect().toJSON();
      return JSON.stringify({
        connected: diff.isConnected,
        selectedPath: row?.title,
        row: rect(row), list: rect(list), diff: rect(diff), pane: rect(pane),
        diffScroll: diff.scrollTop, listScroll: list?.scrollTop, paneScroll: pane?.scrollTop,
      });
    };
    const initial = snapshot();
    if (document.querySelector('.file-row[aria-current="true"]')?.title !== filename || diff.scrollTop <= 0) {
      throw new Error('Reader diff or scroll anchor disappeared before the burst');
    }
    const result = { frames: 0, shift: null, statusError: false };
    let frame;
    const check = () => {
      result.frames += 1;
      const next = snapshot();
      if (!result.shift && initial !== next) result.shift = { before: JSON.parse(initial), after: JSON.parse(next) };
      result.statusError ||= Boolean(document.querySelector('.review-list .list-message'));
      frame = requestAnimationFrame(check);
    };
    check();
    window.finishSoakObservation = () => {
      cancelAnimationFrame(frame);
      return result;
    };
  }, readerFile, wait);
}

function finishObservation(page) {
  return timed(page.evaluate(() => window.finishSoakObservation()), wait.timeout, 'Read the layout observer');
}

function assertObservation(observation) {
  assert(observation.frames >= 2, 'WebView2 did not produce enough layout frames to verify no reflow');
  assert.equal(observation.statusError, false, 'The Changes UI reported a status error');
  assert.equal(observation.shift, null, 'The selected row, scroll position or review geometry shifted before applying the update');
}

async function runRound(context, review, round) {
  const { page, ipc, fixture, simulate, signal } = context;
  const { viewport, checkoutId } = review;
  const name = `soak-update-${round}.txt`;
  const checkout = fixture.activity.path;
  const start = performance.now();
  const pendingCount = round === 1 ? burstPaths.length + 1 : 2;
  const pill = page.locator('.refresh-button');
  const apply = pill.filter({ hasText: new RegExp(`\\b${pendingCount} files updated\\b`) });
  await observeReader(viewport);
  if (round > 1) unlinkSync(ownPath(fixture.world, path.join(checkout, `soak-update-${round - 1}.txt`)));
  put(fixture.world, path.join(checkout, name), `Fixture update ${round}\n`);
  let writersDone = false;
  const writers = Promise.allSettled([
    simulate('storm', burstFiles, 15),
    simulate('commit-loop', 3, 350),
  ]).finally(() => { writersDone = true; });
  let reads = 0;
  let readFailure;
  try {
    do {
      signal.throwIfAborted();
      await ipc('status', checkoutId);
      reads += 1;
      if (!writersDone) await pause(100, undefined, { signal });
    } while (!writersDone);
  } catch (error) {
    readFailure = error;
  }
  const [storm, commits] = await writers;
  for (const result of [storm, commits]) {
    if (result.status === 'rejected') throw result.reason;
  }
  if (readFailure) throw readFailure;
  assert(reads >= 2, 'Expected repeated status reads while the fixture writers ran');
  const events = commits.value.split(/\r?\n/).map((line) => JSON.parse(line));
  const heads = events.filter(({ event }) => event === 'commit').map(({ head }) => head);
  assert.equal(new Set(heads).size, 3, 'Expected three distinct external commits');
  const expectedPaths = [readerFile, name, ...burstPaths].sort();
  const finalStatus = await ipc('status', checkoutId);
  assert.equal(finalStatus.head, heads.at(-1), 'The final status did not see the last external commit');
  assert.deepEqual(finalStatus.files.map(({ path }) => path).sort(), expectedPaths,
    'Status missed a visible update or included ignored/staged files after the writers finished');
  try {
    await expect(apply).toBeVisible(wait);
  } catch (error) {
    const shown = (await pill.allTextContents()).map((text) => text.trim());
    throw new Error(`Round ${round} expected a watcher refresh for ${pendingCount} files. Observed: ${JSON.stringify(shown)}.\n${error.message}`);
  }
  const watcherMs = Math.round(performance.now() - start);
  const observation = await finishObservation(page);
  const pendingRow = page.getByRole('button', { name: `Untracked ${name}`, exact: true });
  assert.equal(await pendingRow.count(), 0, 'The file list applied an external change before the reader asked');
  await apply.click(wait);
  await expect(pendingRow).toBeVisible(wait);
  await expect(page.locator('.file-row')).toHaveCount(expectedPaths.length, wait);
  const shown = await page.locator('.file-row').evaluateAll((rows) => rows.map(({ title }) => title).sort());
  assert.deepEqual(shown, expectedPaths, 'The applied Changes list did not match the generated filesystem burst');
  return { reads, commits: heads.length, observation, watcherMs };
}

const median = (values) => values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)];

async function soak(context, settings) {
  const { page, ipc, pid, profile, signal } = context;
  signal.throwIfAborted();
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('crash', () => errors.push('WebView2 renderer crashed'));
  await page.waitForFunction(() => typeof window.__TAURI_INTERNALS__?.invoke === 'function', undefined, wait);
  const review = await openReview(context);
  await observeReader(review.viewport);
  await pause(1000, undefined, { signal });
  assertObservation(await finishObservation(page));
  const start = performance.now();
  const ms = () => Math.round(performance.now() - start);
  const samples = [];
  let nextSample = sampleInterval;
  let round = 0;
  let commits = 0;
  let reads = 0;
  let frames = 0;
  let slowestWatcherMs = 0;
  let observationFailure;
  const growthChecked = settings.seconds >= 1800;
  const sample = async () => {
    const memory = await privateWorkingSet(pid, profile, signal);
    const measurement = { elapsedMs: ms(), ...memory };
    samples.push(measurement);
    console.log(JSON.stringify({ event: 'memory', ...measurement }));
  };
  await sample();
  while (ms() < settings.seconds * 1000 || round < 2) {
    signal.throwIfAborted();
    const roundStart = ms();
    // Explicit refresh may rebuild the diff. Wait for it and set the reader anchor for the next burst.
    await expect(review.viewport).toBeVisible(wait);
    await review.viewport.evaluate((element) => { element.scrollTop = 500; }, undefined, wait);
    const result = await runRound(context, review, ++round);
    commits += result.commits;
    reads += result.reads;
    frames += result.observation.frames;
    slowestWatcherMs = Math.max(slowestWatcherMs, result.watcherMs);
    try {
      assertObservation(result.observation);
    } catch (error) {
      if (growthChecked) throw error;
      observationFailure ??= error;
    }
    assert.deepEqual(errors, [], 'WebView2 reported an uncaught error');
    if (ms() >= nextSample) {
      await sample();
      nextSample = ms() + sampleInterval;
    }
    if (round % 5 === 0) console.log(JSON.stringify({ event: 'progress', elapsedMs: ms(), round, commits }));
    const remaining = settings.seconds * 1000 - ms();
    if (remaining > 0) await pause(Math.max(0, Math.min(roundStart + 12_000 - ms(), remaining)), undefined, { signal });
  }
  if (samples.length < 2 || ms() >= nextSample - sampleInterval / 2) await sample();
  assert.deepEqual(errors, [], 'WebView2 reported an uncaught error');
  let growthBytes;
  if (growthChecked) {
    assert(samples.length >= 6, 'Expected independent initial and final memory windows');
    growthBytes = median(samples.slice(-3).map(({ totalBytes }) => totalBytes)) -
      median(samples.slice(0, 3).map(({ totalBytes }) => totalBytes));
  }
  console.log(JSON.stringify({ event: 'summary', elapsedMs: ms(), rounds: round, commits, statusReads: reads,
    layoutFrames: frames, slowestWatcherMs, memorySamples: samples.length, growthChecked, growthBytes }));
  if (growthChecked) assert(growthBytes <= settings.growth * mib,
    `Private working set grew ${(growthBytes / mib).toFixed(1)} MiB (limit ${settings.growth} MiB)`);
  if (observationFailure) throw observationFailure;
}

const args = process.argv.slice(2);
if (args.length === 1 && ['--help', '-h'].includes(args[0])) {
  console.log(`${usage}

Run from the project root after npm ci. Build an unpackaged debug app with
npm run tauri -- build --debug --no-bundle, or pass a matching build with --exe.
Windows needs Git, WebView2, and an interactive desktop session.

The default run holds the app open for at least 31 minutes after setup.
Use --seconds 20 for a short smoke. Runs under 1800 seconds sample memory
without enforcing the growth limit. Full runs compare three early and three
late private-working-set samples for the app and its WebView2 processes.
The default growth limit is 60 MiB.

The runner emits JSON lines for memory, progress, and the final summary.
All repository writes are in generated temporary fixtures.`);
} else {
  try {
    const settings = options(args);
    await withNativeSandbox(settings.exe, (context) => soak(context, settings));
    console.log(settings.seconds >= 1800 ? 'Native WebView2 soak passed.' : 'Native WebView2 soak smoke passed.');
  } catch (error) {
    let message = error.message;
    for (const root of [temp(), project, process.env.USERPROFILE].filter(Boolean)) message = message.replaceAll(root, '<local>');
    console.error(message);
    process.exitCode = 1;
  }
}
