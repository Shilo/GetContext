import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { git, prefix, put, schemaVersion, temp } from './common.mjs';

assert.equal(process.argv.length, 2, 'Usage: node tests/fixtures/generate.mjs');
const world = fs.mkdtempSync(path.join(temp(), prefix));
const at = (...parts) => path.join(world, ...parts);
const write = (dir, name, value) => put(world, path.join(dir, name), value);
const run = (dir, ...args) => git(world, dir, args).stdout.trim();
const mkdir = (dir) => fs.mkdirSync(dir, { recursive: true });

const age = Date.UTC(2024, 0, 1);
let tick = 0;
const dated = (dir, ...args) => git(world, dir, args, {
  date: new Date(age + tick++ * 60_000).toISOString(),
}).stdout.trim();
const commit = (dir, message, trailers = []) => {
  run(dir, 'add', '-A');
  const body = trailers.length ? ['-m', trailers.join('\n')] : [];
  dated(dir, 'commit', '-m', message, ...body);
  return run(dir, 'rev-parse', 'HEAD');
};
const sha = (dir, ref = 'HEAD') => run(dir, 'rev-parse', ref);
const roots = [at('projects', 'Client Projects'), at('projects', 'Lab Projects')];
const fakeHome = at('fake-home');
for (const dir of [...roots, fakeHome, at('git-control', 'empty'), at('remotes')]) mkdir(dir);

const repos = {};
const init = (id, dir) => {
  mkdir(dir);
  run(dir, 'init', '--object-format=sha1', '-b', 'main');
  repos[id] = dir;
  return dir;
};
const project = (id, root, ...parts) => init(id, path.join(roots[root], ...parts));
const seed = (id, root, ...parts) => {
  const dir = project(id, root, ...parts);
  write(dir, 'README.md', `# ${id}\n\nAcceptance fixture for ${id}.\n`);
  commit(dir, 'Initialize project');
  return dir;
};

// Each normal discovery root spans multiple levels. Nested repos test stop-at-repo discovery.
const studio = project('studio', 0, 'studio');
write(studio, 'README.md', '# Studio\n');
write(studio, '.gitignore', '/.claude/\n/.t3-worktrees/\n/node_modules/\n/target/\n/build/\n/.env\n/ignored-nested/\n');
write(studio, 'held.txt', 'Windows sharing violation fixture\n');
const studioBase = commit(studio, 'Initialize studio');
const nestedVisible = seed('nestedVisible', 0, 'studio', 'visible-nested');
const nestedIgnored = seed('nestedIgnored', 0, 'studio', 'ignored-nested', 'hidden-tool');
// Place a regular, initialized submodule beneath a different repo to keep cleanup worktrees clean.
const library = seed('library', 1, 'support', 'common-library');
const consumer = seed('consumer', 0, 'consumer');
run(consumer, 'submodule', 'add', '--name', 'common-library', pathToFileURL(library).href, 'vendor/common');
run(consumer, 'config', '--file', '.gitmodules', 'submodule.common-library.url',
  '../../Lab Projects/support/common-library');
commit(consumer, 'Add common library submodule');
const submodule = path.join(consumer, 'vendor', 'common');
const brokenGitfile = path.join(roots[1], 'broken-gitfile');
write(brokenGitfile, '.git', 'gitdir: missing-git-directory\n');

const content = project('content', 1, 'diff-corpus');
const contentPaths = {
  large: 'src/large.txt',
  binary: 'samples/payload.bin',
  image: 'samples/pixel.png',
  lfs: 'samples/video.bin',
  minified: 'dist/bundle.min.js',
  unicode: 'src/café 日本語.txt',
  lineEndingOnly: 'src/line-endings.txt',
  mixed: 'src/mixed-endings.txt',
};
const large = (revision) => Array.from({ length: 50_000 }, (_, i) =>
  `${revision} record ${String(i).padStart(5, '0')} with a searchable value\n`).join('');
write(content, '.gitattributes',
  '*.txt text\nsrc/line-endings.txt -text\n*.png binary\nsamples/payload.bin binary\nsamples/video.bin filter=lfs diff=lfs merge=lfs -text\n');
const originalPixel = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGOU8tjCwMDAxAAGAAyYARpogOFTAAAAAElFTkSuQmCC';
const updatedPixel = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEklEQVR4nGO8HK3KwMDAxAAGABC8AVdnyKReAAAAAElFTkSuQmCC';
const pointer = (character, size) => `version https://git-lfs.github.com/spec/v1\noid sha256:${character.repeat(64)}\nsize ${size}\n`;
write(content, contentPaths.large, large('old'));
write(content, contentPaths.binary, Buffer.from([0, 1, 2, 0x80, 0xff]));
write(content, contentPaths.image, Buffer.from(originalPixel, 'base64'));
write(content, contentPaths.lfs, pointer('a', 2048));
write(content, contentPaths.minified, `const data=[${'1,'.repeat(20_000)}1];\n`);
write(content, contentPaths.unicode, 'café と日本語\n');
write(content, contentPaths.lineEndingOnly, 'alpha\nbeta\n');
write(content, contentPaths.mixed, 'alpha\nbeta\ngamma\n');
const contentBase = commit(content, 'Add baseline diff corpus');
run(content, 'config', '--local', 'core.autocrlf', 'true');
write(content, contentPaths.large, large('new'));
write(content, contentPaths.binary, Buffer.from([0, 3, 4, 0x90, 0xfe]));
write(content, contentPaths.image, Buffer.from(updatedPixel, 'base64'));
write(content, contentPaths.lfs, pointer('b', 4096));
write(content, contentPaths.minified, `const data=[${'2,'.repeat(20_000)}2];\n`);
write(content, contentPaths.unicode, 'café と日本語\r\nChanged by an agent.\r\n');
write(content, contentPaths.lineEndingOnly, 'alpha\r\nbeta\r\n');
write(content, contentPaths.mixed, 'alpha\r\nbeta edited\ngamma\r\n');
const crlfBlob = run(content, 'hash-object', '--path', contentPaths.unicode, contentPaths.unicode);

const bare = path.join(roots[1], 'sandbox-remote.git');
mkdir(bare);
run(bare, 'init', '--bare', '--object-format=sha1', '-b', 'main');
const remoteUrl = pathToFileURL(bare).href;
const publisher = seed('publisher', 0, 'sync', 'publisher');
run(publisher, 'remote', 'add', 'origin', remoteUrl);
run(publisher, 'push', '-u', 'origin', 'main');
run(publisher, 'push', 'origin', 'HEAD:refs/heads/will-disappear');

function clone(id, branch = 'main') {
  const dest = path.join(roots[1], 'sync', id);
  run(world, 'clone', '--branch', branch, remoteUrl, dest);
  repos[id] = dest;
  return dest;
}

const ahead = clone('ahead');
const behind = clone('behind');
const diverged = clone('diverged');
const gone = clone('gone', 'will-disappear');
write(diverged, 'diverged.txt', 'Local commit rejected by the remote\n');
commit(diverged, 'Add local divergent commit');
write(publisher, 'released.txt', 'Published change\n');
commit(publisher, 'Publish remote update');
run(publisher, 'push', 'origin', 'main');
run(ahead, 'pull', '--ff-only');
write(ahead, 'ahead.txt', 'Ready to push\n');
commit(ahead, 'Add local unpublished commit');
run(behind, 'fetch', 'origin');
run(diverged, 'fetch', 'origin');
const rejected = git(world, diverged, ['push', 'origin', 'main'], { status: 1 });
assert.match(rejected.stderr, /\[rejected\].*\(non-fast-forward\)/);
run(publisher, 'push', 'origin', '--delete', 'will-disappear');
run(gone, 'fetch', '--prune', 'origin');
// An agent's branch in a clone, with work not yet committed: the next step walks commit, push, pull request.
const feature = clone('feature');
run(feature, 'switch', '-c', 'claude/feature');
write(feature, 'feature.txt', 'Ready for a pull request\n');

const firstParty = {
  claude: ['Co-Authored-By: Claude <noreply@anthropic.com>', 'Claude-Session: fixture-0001'],
  codex: ['Co-Authored-By: Codex <fixture@example.invalid>'],
  t3: ['T3-Head-Moved-At: 2024-01-01T00:00:00Z'],
};
const claude = (name) => path.join(studio, '.claude', 'worktrees', name);
const codex = (key) => path.join(fakeHome, '.codex', 'worktrees', key, 'studio');
const t3 = (key) => path.join(fakeHome, '.t3', 'worktrees', 'studio', `t3-${key}-1234567890abcdef`);
const worktrees = {};
function worktree(id, tool, dir, branch, state, { noCheckout = false } = {}) {
  mkdir(path.dirname(dir));
  const mode = branch ? ['-b', branch] : ['--detach'];
  const checkout = noCheckout ? ['--no-checkout'] : [];
  run(studio, 'worktree', 'add', ...mode, ...checkout, dir, studioBase);
  worktrees[id] = { path: dir, tool, branch, state };
  return dir;
}
function agentCommit(dir, tool, name, text, message) {
  write(dir, name, text);
  return commit(dir, message, firstParty[tool]);
}

const merged = worktree('merged', 'claude', claude('merged'), 'claude/merged', 'merged-by-ancestry');
agentCommit(merged, 'claude', 'ancestry.txt', 'Reachable from main\n', 'Add ancestry case');
dated(studio, 'merge', '--no-ff', '-m', 'Merge Claude ancestry case', 'claude/merged');
const squash = worktree('squashed', 'claude', claude('squashed'), 'worktree-squashed', 'squash-merged');
agentCommit(squash, 'claude', 'squash.txt', 'First commit\n', 'Start feature');
agentCommit(squash, 'claude', 'squash.txt', 'First commit\nSecond commit\n', 'Finish feature');
run(studio, 'merge', '--squash', 'worktree-squashed');
commit(studio, 'Squash multi-commit feature');
const detached = worktree('detached', 'codex', codex('a1b2'), null, 'detached-unmerged');
agentCommit(detached, 'codex', 'detached.txt', 'Only reachable from a detached HEAD\n', 'Add detached work');
const locked = worktree('locked', 'claude', claude('locked'), 'worktree-locked', 'locked');
run(studio, 'worktree', 'lock', '--reason', 'Fixture agent is using this checkout', locked);
const unique = worktree('unmerged', 't3', t3('11111111'), 't3/unmerged', 'unmerged');
agentCommit(unique, 't3', 'agent-only.txt', 'Only on the agent branch\n', 'Add unmerged work');
const dirty = worktree('dirty', 't3', t3('22222222'), 't3/dirty', 'staged-and-unstaged');
write(dirty, 'README.md', '# Staged content\n');
run(dirty, 'add', 'README.md');
write(dirty, 'README.md', '# Unstaged content on top\n');
const untracked = worktree('untracked', 't3', t3('33333333'), 't3/untracked', 'untracked-only');
write(untracked, 'scratch.txt', 'Unique untracked work\n');
const ignored = worktree('ignored', 't3', t3('44444444'), 't3/ignored', 'ignored-only');
write(ignored, '.env', 'FIXTURE_ONLY=true\n');
const rebuildable = worktree('rebuildable', 't3', t3('55555555'), 't3/rebuildable', 'rebuildable-only');
const rebuildableDirs = ['node_modules/.cache', 'target/debug', 'build'];
const rebuildableFileSize = 256 * 1024;
for (const dir of rebuildableDirs) {
  for (let i = 0; i < 8; i++) {
    write(rebuildable, `${dir}/artifact-${i}.dat`, Buffer.alloc(rebuildableFileSize, i + 1));
  }
}

const orphan = worktree('orphan', 't3', t3('66666666'), 't3/orphan', 'leftover-folder');
fs.unlinkSync(path.join(orphan, '.git'));
write(orphan, 'orphan-only.txt', 'Left behind by a disabled tool\n');
run(studio, 'worktree', 'prune', '--expire', 'now');
const stale = worktree('stale', 'codex', codex('dead'), null, 'stale-registration', { noCheckout: true });
fs.unlinkSync(path.join(stale, '.git'));
fs.rmdirSync(stale);

const junction = worktree('junction', 't3', t3('77777777'), 't3/junction', 'junction-to-precious');
const preciousDir = at('precious');
const preciousFile = path.join(preciousDir, 'keep.txt');
const preciousText = 'This sentinel must survive cleanup.\n';
write(preciousDir, 'keep.txt', preciousText);
const cleanupLink = path.join(junction, 'node_modules', '.shared-store');
mkdir(path.dirname(cleanupLink));
const linkType = process.platform === 'win32' ? 'junction' : 'dir';
fs.symlinkSync(preciousDir, cleanupLink, linkType);
const discoveryLink = path.join(roots[0], 'lab-root-link');
fs.symlinkSync(roots[1], discoveryLink, linkType);
const openFile = worktree('openFile', 't3', t3('88888888'), 't3/open-file', 'file-can-be-held-open');
const quietTime = new Date(age);
for (const id of ['merged', 'squashed', 'rebuildable', 'junction', 'openFile']) {
  fs.utimesSync(worktrees[id].path, quietTime, quietTime);
}

const activity = seed('activity', 0, 'activity');
write(activity, '.gitignore', '/node_modules/\n');
commit(activity, 'Ignore generated dependency files');
const review = seed('review', 0, 'review');
write(review, 'review.txt', 'Previously reviewed working copy\n');
const reviewBlob = run(review, 'hash-object', '--', 'review.txt');

function rebaseFixture(id, conflict) {
  const dir = seed(id, 1, 'in-progress', id);
  write(dir, 'conflict.txt', 'base\n');
  commit(dir, 'Set up rebase baseline');
  run(dir, 'checkout', '-b', 'agent');
  write(dir, conflict ? 'conflict.txt' : 'reviewed.txt', 'agent changes\n');
  const before = commit(dir, 'Agent changes');
  run(dir, 'checkout', 'main');
  write(dir, conflict ? 'conflict.txt' : 'upstream.txt', 'upstream changes\n');
  commit(dir, 'Upstream changes');
  run(dir, 'checkout', 'agent');
  return { path: dir, before, upstream: 'main' };
}

const rebaseConflict = rebaseFixture('rebaseConflict', true);
const rebaseClean = rebaseFixture('rebaseClean', false);
for (let i = 1; i <= 7; i++) {
  const label = `project-${String(i).padStart(2, '0')}`;
  const dir = seed(label, i % 2, 'teams', i < 4 ? 'web' : 'platform', label);
  for (let file = 0; file < i * i; file++) {
    write(dir, `src/module-${file}.js`, `export const item${file} = ${file};\n`);
  }
  commit(dir, 'Add sample modules');
}

const manifest = {
  schemaVersion,
  world,
  roots,
  fakeHome,
  repos,
  discovery: {
    bare,
    brokenGitfile,
    link: discoveryLink,
    linkType,
    nestedVisible,
    nestedIgnored,
    submodule,
    expectedTopLevel: Object.entries(repos)
      .filter(([id]) => !['nestedVisible', 'nestedIgnored'].includes(id))
      .map(([, dir]) => dir),
  },
  sync: { remote: bare, publisher, ahead, behind, diverged, gone, feature, rejectedExit: rejected.status },
  worktrees,
  cleanup: {
    baseRef: 'main',
    ancestryHead: sha(merged),
    squashHead: sha(squash),
    rebuildableDirs,
    rebuildableBytes: rebuildableDirs.length * 8 * rebuildableFileSize,
    ignoredSecret: path.join(ignored, '.env'),
    openFile: path.join(openFile, 'held.txt'),
    junction: cleanupLink,
    preciousFile,
    preciousText,
  },
  content: { path: content, base: contentBase, largeLinesPerSide: 50_000, paths: contentPaths, crlfBlob },
  activity: { path: activity, review: { path: review, file: 'review.txt', blob: reviewBlob }, rebaseConflict, rebaseClean },
};
const manifestPath = at('manifest.json');
write(world, 'manifest.json', `${JSON.stringify(manifest, null, 2)}\n`);
console.log(manifestPath);
