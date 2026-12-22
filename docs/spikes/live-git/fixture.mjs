import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdir, mkdtemp, realpath, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';

const exec = promisify(execFile);
const encode = (filename) => filename.split(path.sep).join('/');

export async function sandbox(run) {
  const parent = await realpath(tmpdir());
  const dir = await mkdtemp(path.join(parent, 'getcontext-live-git-'));
  try {
    const home = path.join(dir, 'fake-home');
    const hooks = path.join(dir, 'empty-hooks');
    await Promise.all([mkdir(home), mkdir(hooks)]);
    // Remove inherited Git overrides, including repo selection and injected config.
    const env = Object.fromEntries(Object.entries(process.env)
      .filter(([key]) => !/^git_/i.test(key)));
    Object.assign(env, {
      GIT_CONFIG_NOSYSTEM: '1',
      GIT_CONFIG_GLOBAL: path.join(home, 'unused-gitconfig'),
      GIT_TERMINAL_PROMPT: '0',
      GIT_AUTHOR_NAME: 'Fixture',
      GIT_AUTHOR_EMAIL: 'fixture@example.invalid',
      GIT_COMMITTER_NAME: 'Fixture',
      GIT_COMMITTER_EMAIL: 'fixture@example.invalid',
    });
    const options = [
      '-c', 'gc.auto=0', '-c', 'maintenance.auto=false',
      '-c', 'core.fsmonitor=false', '-c', 'core.quotepath=off',
      '-c', `core.hooksPath=${encode(hooks)}`,
    ];
    const invoke = (cwd, args, read, input) => {
      const relative = path.relative(dir, cwd);
      assert(relative !== '..' && !relative.startsWith(`..${path.sep}`) && !path.isAbsolute(relative));
      const command = read ? ['--no-optional-locks', ...options, ...args] : [...options, ...args];
      const childEnv = read ? { ...env, GIT_OPTIONAL_LOCKS: '0' } : env;
      const result = exec('git', command, { cwd, env: childEnv, maxBuffer: 8 * 1024 * 1024 });
      result.child.stdin.on('error', () => {}); // The child result reports early exit.
      result.child.stdin.end(input);
      return result;
    };
    await run({
      dir, home,
      git: (cwd, ...args) => invoke(cwd, args, false),
      read: (cwd, ...args) => invoke(cwd, args, true),
      readInput: (cwd, input, ...args) => invoke(cwd, args, true, input),
    });
  } finally {
    const target = await realpath(dir);
    assert.equal(path.dirname(target), parent);
    assert(path.basename(target).startsWith('getcontext-live-git-'));
    await rm(target, { recursive: true, force: true, maxRetries: 8, retryDelay: 200 });
  }
}

export async function initRepo(fixture, dir) {
  const { git } = fixture;
  await mkdir(dir, { recursive: true });
  await git(dir, 'init', '-q', '--initial-branch=main', '--template=');
  await git(dir, 'config', 'core.autocrlf', 'true');
  await Promise.all([
    writeFile(path.join(dir, 'tracked.txt'), 'initial\r\n'),
    writeFile(path.join(dir, '.gitignore'), 'node_modules/\n.claude/worktrees/\n'),
  ]);
  await git(dir, 'add', '--', 'tracked.txt', '.gitignore');
  await git(dir, 'commit', '-qm', 'Seed fixture');
}

export async function worktree(fixture, repo, location, branch) {
  await mkdir(path.dirname(location), { recursive: true });
  const mode = branch ? ['-b', branch] : ['--detach'];
  await fixture.git(repo, 'worktree', 'add', '-q', ...mode, location, 'HEAD');
  return location;
}

export function summarize(values) {
  const sorted = [...values].sort((left, right) => left - right);
  const at = (fraction) => Math.round(sorted[Math.ceil(sorted.length * fraction) - 1]);
  return { p50: at(0.5), p95: at(0.95), max: at(1) };
}

export function countArg(raw, fallback, minimum, maximum) {
  const count = raw === undefined ? fallback : Number(raw);
  assert(Number.isInteger(count) && count >= minimum && count <= maximum);
  return count;
}
