import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

const gitEnv = Object.fromEntries(
  Object.entries(process.env).filter(([name]) => !name.toUpperCase().startsWith('GIT_')),
);
const flags = [
  '--no-optional-locks',
  '-c', 'gc.auto=0', '-c', 'maintenance.auto=false',
  '-c', 'core.fsmonitor=false', '-c', 'core.quotepath=off',
  '-c', 'core.autocrlf=false', '-c', 'commit.gpgsign=false',
  '-c', 'user.name=Diff benchmark', '-c', 'user.email=fixture@example.invalid',
];

export function createFixture() {
  const temp = realpathSync(tmpdir());
  const repo = mkdtempSync(join(temp, 'diff-viewer-spike-'));
  const git = (...args) => execFileSync('git', [...flags, ...args], {
    cwd: repo,
    env: {
      ...gitEnv,
      GIT_CONFIG_GLOBAL: join(repo, 'empty-config'),
      GIT_CONFIG_NOSYSTEM: '1',
      GIT_OPTIONAL_LOCKS: '0',
      GIT_TERMINAL_PROMPT: '0',
    },
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
  });
  const previous = [];
  const current = [];
  const name = 'review.js';
  const makeLine = (kind, index, marker = '') =>
    `const ${kind}_${String(index).padStart(5, '0')} = "${kind}${marker}";`;
  for (let block = 0; block < 25; block++) {
    for (let row = 0; row < 1050; row++) {
      const index = block * 1050 + row;
      if (block !== 0) previous.push(makeLine('old', index, index === 25337 ? '_removed_needle' : ''));
      if (block !== 1) current.push(makeLine('new', index, index === 25337 ? '_added_needle' : ''));
    }
    for (let row = 0; row < 992; row++) {
      const common = makeLine('common', block * 992 + row);
      previous.push(common);
      current.push(common);
    }
  }
  assert.equal(previous.length, 50_000);
  assert.equal(current.length, 50_000);
  try {
    git('init', '--quiet', '--template=');
    writeFileSync(join(repo, name), previous.join('\n') + '\n');
    git('add', '--', name);
    git('commit', '--quiet', '--no-verify', '-m', 'Fixture baseline');
    writeFileSync(join(repo, name), current.join('\n') + '\n');
    const patch = git('diff', '--no-color', '--no-ext-diff', '--no-textconv', '--', name);
    const patchZeroContext = git('diff', '--unified=0', '--no-color', '--no-ext-diff', '--no-textconv', '--', name);
    const numstat = git('diff', '--numstat', '--', name).trim().split('\t');
    assert.deepEqual(numstat, ['25200', '25200', name]);
    assert.equal((patch.match(/^@@ /gm) ?? []).length, 25);
    return {
      name, patch, patchZeroContext,
      oldText: git('show', `HEAD:${name}`),
      newText: current.join('\n') + '\n',
    };
  } finally {
    const resolved = realpathSync(repo);
    assert.equal(resolved, repo);
    assert.equal(dirname(resolved), temp);
    rmSync(resolved, { recursive: true });
  }
}
