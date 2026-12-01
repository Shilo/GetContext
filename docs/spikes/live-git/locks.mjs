import assert from 'node:assert/strict';
import { open, readFile, unlink, utimes, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { countArg, initRepo, sandbox, summarize, worktree } from './fixture.mjs';

const status = ['status', '--porcelain=v2', '-z', '--branch', '--untracked-files=all'];

await sandbox(async (fixture) => {
  const commits = countArg(process.argv[2], 36, 1, 400);
  const { dir, git, read } = fixture;
  const repo = path.join(dir, 'repo');
  await initRepo(fixture, repo);
  const linked = await worktree(fixture, repo, path.join(dir, 'linked'), 'agent/session');
  const index = path.join(repo, '.git', 'index');
  const lock = `${index}.lock`;
  const tracked = path.join(repo, 'tracked.txt');
  const stale = new Date('2020-01-01T00:00:00Z');
  await utimes(tracked, stale, stale);
  const before = await readFile(index);
  await read(repo, ...status);
  assert.deepEqual(await readFile(index), before);
  await git(repo, ...status);
  assert.notDeepEqual(await readFile(index), before, 'ordinary status should refresh stale stat cache');

  const held = await open(lock, 'wx');
  try {
    await held.writeFile('fixture holds lock');
    await utimes(tracked, new Date('2021-01-01T00:00:00Z'), stale);
    const lockedIndex = await readFile(index);
    assert.match((await read(repo, ...status)).stdout, /# branch.head main/);
    assert.deepEqual(await readFile(index), lockedIndex);
    assert.equal(await readFile(lock, 'utf8'), 'fixture holds lock');
    await assert.rejects(git(repo, 'add', '--', 'tracked.txt'), /index\.lock/);
  } finally {
    await held.close();
    await unlink(lock);
  }

  const durations = [];
  let running = true;
  let readsWhileWriting = 0;
  let writeInFlight = 0;
  const readers = Promise.allSettled([repo, repo, linked, linked].map(async (checkout) => {
    while (running) {
      const start = performance.now();
      const { stdout } = await read(checkout, ...status);
      durations.push(performance.now() - start);
      if (writeInFlight) readsWhileWriting++;
      assert.match(stdout, /# branch.oid [a-f0-9]+\0/);
    }
  }));
  const writeCommits = async (checkout) => {
    for (let i = 0; i < commits; i++) {
      await writeFile(path.join(checkout, 'tracked.txt'), `${i}\r\n`);
      writeInFlight++;
      try {
        await git(checkout, 'add', '--', 'tracked.txt');
        await git(checkout, 'commit', '-qm', `Agent change ${i}`);
      } finally {
        writeInFlight--;
      }
    }
  };
  const writer = Promise.allSettled([writeCommits(repo), writeCommits(linked)])
    .finally(() => { running = false; });
  for (const result of [...await writer, ...await readers]) {
    if (result.status === 'rejected') throw result.reason;
  }
  assert(readsWhileWriting > 0);
  for (const checkout of [repo, linked]) {
    assert.equal(Number((await read(checkout, 'rev-list', '--count', 'HEAD')).stdout), commits + 1);
    assert.doesNotMatch((await read(checkout, ...status)).stdout, /(?:^|\0)[12u?] /);
  }
  console.log(JSON.stringify({ commits: commits * 2, statusReads: durations.length,
    readsWhileWriting, statusMs: summarize(durations), lockErrors: 0,
    staleIndexPositiveControl: true, heldLockPositiveControl: true }));
});
