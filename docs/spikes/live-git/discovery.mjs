import assert from 'node:assert/strict';
import { watch } from 'node:fs';
import { access, mkdir, readdir, realpath, rename, symlink, unlink, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { countArg, initRepo, sandbox, worktree } from './fixture.mjs';

const skipped = new Set(['node_modules', 'target', '.venv', 'build', 'dist']);
const key = (dir) => process.platform === 'win32' ? dir.toLowerCase() : dir;

async function* discover(roots) {
  const queue = [...roots];
  const visited = new Set();
  for (let cursor = 0; cursor < queue.length; cursor++) {
    const dir = await realpath(queue[cursor]);
    if (visited.has(key(dir))) continue;
    visited.add(key(dir));
    const entries = await readdir(dir, { withFileTypes: true });
    const marker = entries.find((entry) => entry.name === '.git');
    // Pass 1 only accepts ordinary checkouts. Linked worktrees and submodules
    // enter via metadata enrichment. Bare repositories are outside this walk.
    if (marker?.isDirectory()) {
      try {
        await access(path.join(dir, '.git', 'HEAD'));
        await access(path.join(dir, '.git', 'config'));
      } catch {
        continue;
      }
      yield dir;
      continue;
    }
    if (marker || entries.some((entry) => entry.name === 'HEAD') &&
      entries.some((entry) => entry.name === 'objects' && entry.isDirectory())) continue;
    for (const entry of entries) {
      if (entry.isDirectory() && !entry.isSymbolicLink() && !skipped.has(entry.name)) {
        queue.push(path.join(dir, entry.name));
      }
    }
  }
}

async function inventory(fixture, repo) {
  const { stdout } = await fixture.read(repo, 'worktree', 'list', '--porcelain', '-z');
  return stdout.split('\0\0').filter(Boolean).map((entry) =>
    Object.fromEntries(entry.split('\0').filter(Boolean).map((field) => {
      const separator = field.indexOf(' ');
      return separator === -1
        ? [field, true]
        : [field.slice(0, separator), field.slice(separator + 1)];
    })));
}

async function scan(fixture, roots, emit) {
  const repos = [];
  for await (const repo of discover(roots)) {
    repos.push(repo);
    emit('repo', repo);
  }
  const queue = repos.values();
  await Promise.all(Array.from({ length: 8 }, async () => {
    for (const repo of queue) {
      for (const tree of (await inventory(fixture, repo)).slice(1)) {
        emit('worktree', tree);
      }
      const hasModules = await access(path.join(repo, '.gitmodules')).then(() => true, (error) => {
        if (error.code === 'ENOENT') return false;
        throw error;
      });
      if (hasModules) {
        const { stdout } = await fixture.read(repo, 'config', '-z', '-f', '.gitmodules',
          '--get-regexp', String.raw`^submodule\..*\.path$`);
        for (const entry of stdout.split('\0').filter(Boolean)) {
          const modulePath = entry.slice(entry.indexOf('\n') + 1);
          emit('submodule', { repo, path: modulePath });
        }
      }
    }
  }));
}

async function waitForEvent(hasEvent) {
  const deadline = performance.now() + 2_000;
  while (!hasEvent()) {
    assert(performance.now() < deadline, 'root watcher did not signal the mutation');
    await sleep(20);
  }
}

await sandbox(async (fixture) => {
  const count = countArg(process.argv[2], 48, 8, 200);
  const { dir, home, git } = fixture;
  const roots = ['root-a', 'root-b'].map((name) => path.join(dir, name));
  const projects = Array.from({ length: count }, (_, index) =>
    path.join(roots[index % 2], 'projects', `répo-${index}`));
  const pending = projects.values();
  await Promise.all(Array.from({ length: 8 }, async () => {
    for (const repo of pending) await initRepo(fixture, repo);
  }));
  const parent = projects[0];
  const claude = await worktree(fixture, parent, path.join(parent, '.claude', 'worktrees', '山'), 'claude/session');
  const codex = await worktree(fixture, parent, path.join(home, '.codex', 'worktrees', 'a123', 'répo-0'));
  const t3 = await worktree(fixture, projects[1],
    path.join(home, '.t3', 'worktrees', 'répo-1', 't3-a123-b456'), 't3/session');
  await git(parent, 'worktree', 'lock', '--reason', 'agent running', claude);
  await initRepo(fixture, path.join(parent, 'node_modules', 'ignored-repo'));
  await initRepo(fixture, path.join(parent, 'nested-repo'));
  await git(parent, '-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', projects[2], 'dépendance');
  await mkdir(path.join(roots[0], 'broken'));
  await writeFile(path.join(roots[0], 'broken', '.git'), 'gitdir: ../missing\n');
  await git(roots[1], 'init', '-q', '--bare', 'bare.git');
  const outside = path.join(dir, 'outside');
  await initRepo(fixture, outside);
  const alias = path.join(roots[0], 'junction');
  await symlink(outside, alias, process.platform === 'win32' ? 'junction' : 'dir');
  const events = [];
  try {
    const start = performance.now();
    await scan(fixture, [...roots, path.dirname(parent)], (type, value) => {
      events.push({ type, value, ms: Math.round(performance.now() - start) });
    });
    const fullMs = Math.round(performance.now() - start);
    const found = events.filter(({ type }) => type === 'repo');
    assert.deepEqual(new Set(found.map(({ value }) => key(value))), new Set(projects.map(key)));
    assert.equal(found.length, count);
    const linked = events.filter(({ type }) => type === 'worktree');
    assert.deepEqual(new Set(linked.map(({ value }) => key(path.normalize(value.worktree)))),
      new Set([claude, codex, t3].map(key)));
    assert(linked.some(({ value }) => value.detached));
    assert(linked.some(({ value }) => value.locked === 'agent running'));
    const submodules = events.filter(({ type }) => type === 'submodule');
    assert.deepEqual(submodules.map(({ value }) => value), [{ repo: parent, path: 'dépendance' }]);

    // Root events trigger rediscovery. Reconcile after the synthetic Git
    // operation completes so a mkdir before git init is not the final view.
    const liveRepo = path.join(roots[0], 'new-live-répo');
    let added = false;
    let removed = false;
    let removing = false;
    const watcher = watch(roots[0], { recursive: true }, (_, filename) => {
      if (filename?.split(path.sep)[0] === path.basename(liveRepo)) {
        if (!added) added = true;
        else if (removing) removed = true;
      }
    });
    try {
      await initRepo(fixture, liveRepo);
      await waitForEvent(() => added);
      const updated = [];
      for await (const repo of discover(roots)) updated.push(repo);
      assert(updated.includes(liveRepo));
      removing = true;
      await rename(liveRepo, path.join(dir, 'moved-repo'));
      await waitForEvent(() => removed);
      const rescanned = [];
      for await (const repo of discover(roots)) rescanned.push(repo);
      assert(!rescanned.includes(liveRepo));
    } finally {
      watcher.close();
    }
    console.log(JSON.stringify({
      repos: found.length, linked: linked.length, submodules: submodules.length, roots: roots.length, liveAddRemove: true,
      firstRepoMs: found[0].ms, lastRepoMs: found.at(-1).ms,
      firstLinkedMs: linked[0].ms, fullMs,
    }));
  } finally {
    await unlink(alias);
  }
});
