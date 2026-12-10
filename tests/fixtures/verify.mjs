import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { git, loadManifest } from './common.mjs';

assert.equal(process.argv.length, 3, 'Usage: node tests/fixtures/verify.mjs <manifest.json>');
const fixture = loadManifest(process.argv[2]);
const { world, roots, repos, discovery, sync, worktrees, cleanup, content, activity } = fixture;
const call = (dir, ...args) => git(world, dir, args).stdout.trimEnd();
const status = (dir, ...args) => call(dir, 'status', '--porcelain=v1', ...args);

assert.equal(roots.length, 2);
assert.equal(discovery.expectedTopLevel.length, 21);
assert.equal(Object.keys(repos).length, 23);
for (const dir of Object.values(repos)) {
  assert.equal(fs.realpathSync(call(dir, 'rev-parse', '--show-toplevel')), dir);
}
assert.equal(call(discovery.bare, 'rev-parse', '--is-bare-repository'), 'true');
assert.equal(fs.realpathSync(discovery.link), roots[1]);
assert(fs.lstatSync(discovery.link).isSymbolicLink());
assert.equal(git(world, discovery.brokenGitfile, ['status'], { status: 128 }).status, 128);
assert.equal(git(world, repos.studio, ['check-ignore', 'visible-nested'], { status: 1 }).status, 1);
assert.equal(call(repos.studio, 'check-ignore', 'ignored-nested/hidden-tool'), 'ignored-nested/hidden-tool');
assert.match(call(repos.consumer, 'ls-files', '--stage', 'vendor/common'), /^160000 /);
assert.equal(fs.realpathSync(call(discovery.submodule, 'rev-parse', '--show-toplevel')), discovery.submodule);
assert.match(fs.readFileSync(path.join(discovery.submodule, '.git'), 'utf8'), /^gitdir: /);

for (const [key, ahead, behind] of [['publisher', 0, 0], ['ahead', 1, 0], ['behind', 0, 1], ['diverged', 1, 1]]) {
  assert.match(call(sync[key], 'status', '--porcelain=v2', '--branch'),
    new RegExp(`# branch\\.ab \\+${ahead} -${behind}$`, 'm'), key);
}
assert.match(call(sync.gone, 'status', '--short', '--branch'), /\[gone\]/);
assert.equal(sync.rejectedExit, 1);
assert.equal(call(sync.feature, 'branch', '--show-current'), 'claude/feature');
assert.equal(call(sync.feature, 'status', '--porcelain'), '?? feature.txt');

const registrations = new Map(call(repos.studio, 'worktree', 'list', '--porcelain', '-z')
  .split('\0\0').filter(Boolean).map((entry) => {
    const fields = entry.split('\0');
    return [path.normalize(fields[0].slice('worktree '.length)), fields.slice(1)];
  }));
assert.equal(registrations.size, Object.keys(worktrees).length);
for (const [id, entry] of Object.entries(worktrees)) {
  const fields = registrations.get(entry.path);
  if (id === 'orphan') {
    assert(!fields && fs.existsSync(path.join(entry.path, 'orphan-only.txt')));
    continue;
  }
  assert(fields, `Missing registration for ${id}`);
  assert(fields.includes(entry.branch ? `branch refs/heads/${entry.branch}` : 'detached'), id);
  if (id === 'stale') {
    assert(!fs.existsSync(entry.path));
    assert(fields.some((field) => field.startsWith('prunable ')));
    continue;
  }
  assert.match(fs.readFileSync(path.join(entry.path, '.git'), 'utf8'), /^gitdir: /);
  assert.equal(fs.realpathSync(call(entry.path, 'rev-parse', '--path-format=absolute', '--git-common-dir')),
    path.join(repos.studio, '.git'));
  assert.equal(fields.some((field) => field.startsWith('locked ')), id === 'locked');
}
assert.match(call(worktrees.merged.path, 'log', '-1', '--format=%B'), /Claude-Session: fixture-0001/);
assert.match(call(worktrees.unmerged.path, 'log', '-1', '--format=%B'), /T3-Head-Moved-At:/);
assert.match(call(worktrees.detached.path, 'log', '-1', '--format=%B'), /Co-Authored-By: Codex/);
assert.equal(call(repos.studio, 'rev-parse', 'claude/merged'), cleanup.ancestryHead);
call(repos.studio, 'merge-base', '--is-ancestor', cleanup.ancestryHead, cleanup.baseRef);
git(world, repos.studio, ['merge-base', '--is-ancestor', cleanup.squashHead, cleanup.baseRef], { status: 1 });
assert.equal(call(repos.studio, 'diff', cleanup.squashHead, cleanup.baseRef, '--', 'squash.txt'), '');
assert.equal(call(repos.studio, 'cherry', cleanup.baseRef, 'worktree-squashed').split(/\r?\n/).length, 2);
assert.match(call(repos.studio, 'cherry', cleanup.baseRef, 't3/unmerged'), /^\+ /);
assert.equal(status(worktrees.dirty.path), 'MM README.md');
assert.equal(status(worktrees.untracked.path), '?? scratch.txt');
assert.equal(status(worktrees.ignored.path), '');
assert.equal(status(worktrees.ignored.path, '--ignored'), '!! .env');
assert.equal(fs.realpathSync(cleanup.junction), path.dirname(cleanup.preciousFile));
assert.equal(fs.readFileSync(cleanup.preciousFile, 'utf8'), cleanup.preciousText);
assert(fs.statSync(cleanup.openFile).isFile());
let bytes = 0;
for (const dirname of cleanup.rebuildableDirs) {
  const dir = path.join(worktrees.rebuildable.path, dirname);
  for (const file of fs.readdirSync(dir)) bytes += fs.statSync(path.join(dir, file)).size;
}
assert.equal(bytes, cleanup.rebuildableBytes);
assert.equal(status(worktrees.rebuildable.path), '');

const sides = content.largeLinesPerSide;
assert.equal(call(content.path, 'diff', '--numstat', '--', content.paths.large),
  `${sides}\t${sides}\t${content.paths.large}`);
assert.equal(call(content.path, 'diff', '--numstat', '--', content.paths.binary, content.paths.image),
  [content.paths.binary, content.paths.image].map((file) => `-\t-\t${file}`).join('\n'));
assert.match(call(content.path, 'diff', '--', content.paths.lfs), /^\+oid sha256:b{64}$/m);
assert.equal(call(content.path, 'diff', '--ignore-space-at-eol', '--', content.paths.lineEndingOnly), '');
assert(call(content.path, 'diff', '--', content.paths.lineEndingOnly));
assert.equal(call(content.path, 'config', '--get', 'core.autocrlf'), 'true');
assert.equal(call(content.path, 'hash-object', '--path', content.paths.unicode, content.paths.unicode), content.crlfBlob);
assert.notEqual(call(content.path, 'hash-object', '--no-filters', '--', content.paths.unicode), content.crlfBlob);
const normalized = fs.readFileSync(path.join(content.path, content.paths.unicode), 'utf8').replaceAll('\r\n', '\n');
assert.equal(git(world, content.path, ['hash-object', '--stdin'], { input: normalized }).stdout.trim(), content.crlfBlob);
assert.equal(call(content.path, 'diff', '--numstat', '--', content.paths.minified),
  `1\t1\t${content.paths.minified}`);
assert.equal(call(activity.review.path, 'hash-object', '--', activity.review.file), activity.review.blob);
for (const scenario of [activity.rebaseClean, activity.rebaseConflict]) {
  assert.equal(call(scenario.path, 'rev-parse', 'HEAD'), scenario.before);
}

console.log(`Verified ${discovery.expectedTopLevel.length} top-level checkouts and ${Object.keys(worktrees).length} worktree scenarios.`);
