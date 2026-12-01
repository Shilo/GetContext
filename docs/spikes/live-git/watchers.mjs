import assert from 'node:assert/strict';
import { watch } from 'node:fs';
import { mkdir, rename, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { countArg, initRepo, sandbox, summarize, worktree } from './fixture.mjs';

const quietMs = 300;
const maxWaitMs = 2_000;
const stormThreshold = 1_000;
const statusArgs = ['status', '--porcelain=v2', '-z', '--branch', '--untracked-files=all'];

async function until(predicate, reason, timeoutMs = 8_000) {
  const deadline = performance.now() + timeoutMs;
  while (!predicate()) {
    assert(performance.now() < deadline, reason);
    await sleep(20);
  }
}

await sandbox(async (fixture) => {
  const count = countArg(process.argv[2], 230, 2, 260);
  const files = countArg(process.argv[3], 5_000, 100, 25_000);
  const { dir, git, read } = fixture;
  const groups = Array.from({ length: Math.min(count - 1, 8) }, (_, index) => ({
    repo: path.join(dir, `root-${index % 2}`, `repo-${index}`), trees: [],
  }));
  await Promise.all(groups.map(async (group, index) => {
    await initRepo(fixture, group.repo);
    group.trees.push(group.repo);
    for (let n = groups.length + index; n < count; n += groups.length) {
      group.trees.push(await worktree(fixture, group.repo, path.join(dir, 'worktrees', `linked-${n}`),
        n === groups.length ? null : `agent/task-${n}`));
    }
  }));
  const main = groups[0].repo;
  const linked = groups[0].trees[1];
  await git(main, 'branch', 'alternate');
  const watchers = [];
  const states = new Map();
  const errors = [];
  const timings = [];
  const maxWaitFirings = [];
  const inFlight = new Set();
  const refreshQueue = [];
  let raw = 0;
  let ignored = 0;
  let unnamed = 0;
  let nativeErrors = 0;
  let stormFallbacks = 0;
  let injectedFallbacks = 0;
  let pollingRefreshes = 0;
  const recovered = 'poll-only.txt';
  let suppressRecoveryEvent = false;
  const metadata = new Set();

  function flush(state, source) {
    clearTimeout(state.timer);
    state.timer = undefined;
    state.first = undefined;
    if (state.running) {
      state.pending = true;
      return;
    }
    state.running = true;
    refreshQueue.push({ state, source });
    pump();
  }

  function pump() {
    while (inFlight.size < 8 && refreshQueue.length) {
      const { state, source } = refreshQueue.shift();
      refresh(state, source);
    }
  }

  function refresh(state, source) {
    const began = performance.now();
    if (source === 'poll') pollingRefreshes++;
    const task = read(state.dir, ...statusArgs).then(({ stdout }) => {
      state.stdout = stdout;
      timings.push(performance.now() - began);
    }).catch((error) => errors.push(error)).finally(() => {
      inFlight.delete(task);
      state.running = false;
      if (state.pending) {
        state.pending = false;
        dirty(state);
      }
      pump();
    });
    inFlight.add(task);
  }

  function dirty(state) {
    const now = performance.now();
    state.first ??= now;
    clearTimeout(state.timer);
    const remaining = maxWaitMs - (now - state.first);
    state.timer = setTimeout(() => {
      if (remaining <= quietMs) maxWaitFirings.push(performance.now() - state.first);
      flush(state, 'event');
    }, Math.min(quietMs, Math.max(0, remaining)));
  }

  function fallback(state) {
    if (state.poll) return;
    // Exercise the transition and two full reconciliations. Production can
    // keep polling while the watcher is unhealthy and retry registration.
    let rounds = 0;
    state.poll = setInterval(() => {
      flush(state, 'poll');
      if (++rounds === 2) {
        clearInterval(state.poll);
        state.poll = undefined;
      }
    }, 400);
  }

  function addWatcher(dir, recursive, receive, affected) {
    const handle = watch(dir, { recursive }, (_, filename) => {
      raw++;
      if (filename === null) {
        unnamed++;
        affected.forEach(fallback);
      } else {
        receive(filename.split(path.sep).join('/'));
      }
    });
    handle.on('error', () => {
      nativeErrors++;
      affected.forEach(fallback);
    });
    watchers.push(handle);
  }

  try {
    // Resolve all admin dirs before timing subscription setup.
    const adminDirs = new Map();
    await Promise.all(groups.map(async (group) => {
      for (const dir of group.trees) {
        const { stdout } = await read(dir, 'rev-parse', '--absolute-git-dir');
        adminDirs.set(dir, stdout.trim());
      }
    }));
    const registrationStart = performance.now();
    const memoryBefore = process.memoryUsage().rss;
    for (const group of groups) {
      const groupStates = group.trees.map((dir) => {
        const state = { dir, eventCount: 0, lastEvent: 0 };
        states.set(dir, state);
        addWatcher(dir, true, (filename) => {
          if (filename === '.git' || filename.startsWith('.git/')) return;
          if (state.dir === main && suppressRecoveryEvent && filename === recovered) return;
          const now = performance.now();
          if (now - state.lastEvent > quietMs) state.eventCount = 0;
          state.lastEvent = now;
          if (++state.eventCount === stormThreshold) {
            stormFallbacks++;
            fallback(state);
          }
          if (filename.split('/').includes('node_modules') ||
            /^(?:\.claude\/worktrees|\.t3-worktrees)(?:\/|$)/.test(filename)) {
            ignored++;
            return;
          }
          dirty(state);
        }, [state]);
        addWatcher(adminDirs.get(dir), false, (filename) => {
          if (filename === 'index' || filename === 'HEAD' || filename === 'packed-refs') {
            metadata.add(`${dir === linked ? 'linked' : 'main'}:${filename}`);
            if (filename === 'packed-refs') group.trees.forEach((tree) => dirty(states.get(tree)));
            else dirty(state);
          }
        }, [state]);
        return state;
      });
      addWatcher(path.join(group.repo, '.git', 'refs'), true, (filename) => {
        if (filename.endsWith('.lock')) return;
        if (group.repo === main) metadata.add(`ref:${filename}`);
        groupStates.forEach(dirty);
      }, groupStates);
    }
    const setupMs = Math.round(performance.now() - registrationStart);
    const registrationRssMiB = Math.round((process.memoryUsage().rss - memoryBefore) / 1024 / 1024);
    const mainState = states.get(main);
    const linkState = states.get(linked);
    await git(main, 'switch', '-q', 'alternate');
    await until(() => mainState.stdout?.includes('# branch.head alternate'), 'missed main HEAD switch');
    const utf8Name = 'café 山.txt';
    await writeFile(path.join(linked, utf8Name), 'worktree edit\r\n');
    await until(() => linkState.stdout?.includes(`? ${utf8Name}\0`), 'missed UTF-8 path');
    await git(linked, 'add', '--', utf8Name);
    await until(() => linkState.stdout?.includes('1 A.'), 'missed linked index-only update');
    await git(linked, 'commit', '-qm', 'Detached commit');
    const detachedOid = (await read(linked, 'rev-parse', 'HEAD')).stdout.trim();
    await until(() => linkState.stdout?.includes(detachedOid), 'missed detached HEAD commit');
    // Move only the symbolic branch and its reflog.
    const refOid = (await read(main, 'rev-parse', 'alternate')).stdout.trim();
    assert.notEqual(detachedOid, refOid);
    await git(main, 'update-ref', 'refs/heads/alternate', detachedOid);
    await until(() => mainState.stdout?.includes(detachedOid), 'missed shared branch ref update');
    await git(main, 'pack-refs', '--all');
    await until(() => metadata.has('main:packed-refs'), 'missed packed-refs replacement');
    for (const expected of ['main:HEAD', 'linked:index', 'linked:HEAD', 'ref:heads/alternate']) {
      assert(metadata.has(expected), `missing metadata event ${expected}`);
    }
    const renamed = '山 café.txt';
    await rename(path.join(linked, utf8Name), path.join(linked, renamed));
    await until(() => linkState.stdout?.includes(`? ${renamed}\0`), 'missed UTF-8 rename');

    await until(() => [...states.values()].every((state) => !state.timer && !state.running && !state.poll),
      'metadata fanout did not settle', 30_000);
    const ignoredDir = path.join(main, 'node_modules');
    await mkdir(ignoredDir);
    const burstRawStart = raw;
    const burstIgnoreStart = ignored;
    const burstRefreshStart = timings.length;
    const burstFallbackStart = stormFallbacks;
    const burstPollStart = pollingRefreshes;
    const burstStart = performance.now();
    for (let offset = 0; offset < files; offset += 32) {
      const names = Array.from({ length: Math.min(32, files - offset) }, (_, i) =>
        `simulated-package-${offset + i}.txt`);
      await Promise.all(names.map((name) => writeFile(path.join(ignoredDir, name), 'dependency')));
    }
    const marker = path.join(main, 'after-burst.txt');
    await writeFile(marker, 'landed');
    const reconcileStart = performance.now();
    await until(() => mainState.stdout?.includes('? after-burst.txt\0'), 'missed final burst state');
    assert(!mainState.stdout.includes('node_modules'));
    const burst = {
      files, elapsedMs: Math.round(performance.now() - burstStart), notifications: raw - burstRawStart,
      ignoredNotifications: ignored - burstIgnoreStart, statusRefreshes: timings.length - burstRefreshStart,
      finalReconcileMs: Math.round(performance.now() - reconcileStart),
      stormFallbacks: stormFallbacks - burstFallbackStart, pollingRefreshes: pollingRefreshes - burstPollStart,
    };
    assert(burst.ignoredNotifications > 0);

    await until(() => !mainState.timer && !mainState.running && !mainState.poll, 'burst never went idle');
    const maxWaitBefore = maxWaitFirings.length;
    for (let i = 0; i < 32; i++) {
      await writeFile(path.join(main, `sustained-${i}.txt`), String(i));
      await sleep(90);
    }
    await until(() => maxWaitFirings.length > maxWaitBefore, 'sustained changes starved status');

    // Simulate a lost dirty event by making the write while the subscriber is
    // intentionally ignoring callbacks for this exact fixture filename.
    const pollingBefore = pollingRefreshes;
    // Same recovery entry point as overflow/unnamed notifications.
    injectedFallbacks++;
    suppressRecoveryEvent = true;
    await until(() => !mainState.timer && !mainState.running && !mainState.poll, 'fixture never went idle');
    fallback(mainState);
    await writeFile(path.join(main, recovered), 'polled');
    await until(() => mainState.stdout?.includes(`? ${recovered}\0`), 'polling did not recover lost change');
    assert(pollingRefreshes > pollingBefore);

    console.log(JSON.stringify({
      worktrees: count, watchSubscriptions: watchers.length, setupMs, registrationRssMiB,
      probeMs: Math.round(performance.now() - registrationStart),
      burst, raw, ignored, nativeErrors, unnamed, stormFallbacks, injectedFallbacks, pollingRefreshes,
      maxWaitMsObserved: maxWaitFirings.map(Math.round), statusMs: summarize(timings),
      branchIndexHeadAndPackedRefsObserved: true,
    }));
  } finally {
    watchers.forEach((watcher) => watcher.close());
    refreshQueue.length = 0;
    for (const state of states.values()) {
      clearTimeout(state.timer);
      clearInterval(state.poll);
      state.pending = false;
    }
    await Promise.all(inFlight);
  }
  if (errors.length) throw errors[0];
});
