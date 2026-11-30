#!/usr/bin/env node
// STRICTLY READ-ONLY worktree / branch / disk measurement spike.
//
// It never deletes, moves, prunes or modifies anything. Every git call goes through `git()` below,
// which (a) refuses any subcommand that is not on a read-only allow-list and (b) always passes
// --no-optional-locks, core.fsmonitor=false, gc.auto=0, maintenance.auto=false and
// GIT_OPTIONAL_LOCKS=0 / GIT_TERMINAL_PROMPT=0. File contents are never read: only names, sizes,
// mtimes, and the one-line `.git` / `gitdir` pointer files that link a worktree to its repo.
//
// Usage:
//   node scan.mjs --out <dir-outside-any-repo> [--root C:\Programming_Files] [--depth 4] [--skip-size]
//
// Output: <out>/scan.json (contains private paths: keep it out of the repo).

process.env.UV_THREADPOOL_SIZE ||= '16';

import fs, { promises as fsp } from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { spawn } from 'node:child_process';

const argv = process.argv.slice(2);
const arg = (name, def) => { const i = argv.indexOf('--' + name); return i >= 0 ? argv[i + 1] : def; };
const ROOT = path.resolve(arg('root', 'C:\\Programming_Files'));
const DEPTH = Number(arg('depth', 4));
const OUT = arg('out');
const SKIP_SIZE = argv.includes('--skip-size');
const FS_WORKERS = Number(arg('fs-workers', 16));
const GIT_PARALLEL = Number(arg('git-parallel', 4));
if (!OUT) { console.error('--out <dir> is required (use a folder outside the repo)'); process.exit(2); }

const HOME = os.homedir();
const HEAVY = new Set(['node_modules', 'target', 'dist', 'build', '.next', '.venv', 'venv', 'Library', '.godot',
  '.turbo', '.svelte-kit', '.nuxt', '.output', 'out', 'bin', 'obj', '.gradle', 'Pods', '__pycache__', '.cache',
  '.parcel-cache', '.vite', 'coverage', '.pnpm-store', '.yarn', 'Temp', 'Logs', '.import', 'DerivedData',
  '.angular', '.expo', '.pytest_cache', '.mypy_cache', '.ruff_cache', '.tox']);

const norm = (p) => path.resolve(p).replace(/[\\/]+$/, '').toLowerCase();
const now = Date.now();

// ---------------------------------------------------------------- git (read-only guard)
const GIT_PRE = ['--no-optional-locks', '-c', 'core.fsmonitor=false', '-c', 'gc.auto=0', '-c', 'maintenance.auto=false',
  '-c', 'core.quotepath=off'];
const GIT_ENV = { ...process.env, GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0', GIT_PAGER: 'cat', LC_ALL: 'C' };
const READ_ONLY = new Set(['status', 'for-each-ref', 'merge-base', 'cherry', 'rev-list', 'log', 'ls-files',
  'check-ignore', 'rev-parse', 'diff', 'patch-id', 'worktree', 'symbolic-ref']);
function assertReadOnly(args) {
  const sub = args[0];
  if (!READ_ONLY.has(sub)) throw new Error('refusing non-read git subcommand: ' + sub);
  if (sub === 'worktree' && args[1] !== 'list') throw new Error('refusing git worktree ' + args[1]);
  if (sub === 'symbolic-ref' && args.slice(1).filter((a) => !a.startsWith('-')).length !== 1) throw new Error('refusing symbolic-ref write');
  if (args.includes('--output') || args.some((a) => a.startsWith('--output='))) throw new Error('refusing --output');
}
const gitStats = { calls: 0, ms: 0, timeouts: 0, bySub: {} };
function spawnGit(cwd, args) {
  assertReadOnly(args);
  return spawn('git', [...GIT_PRE, ...args], { cwd, env: GIT_ENV, windowsHide: true });
}
function collect(child, { timeout = 60000, input, cap = 256 * 1024 * 1024, label = '?' } = {}, extraKill = []) {
  return new Promise((resolve) => {
    const t0 = performance.now();
    const chunks = []; let size = 0; let err = ''; let timedOut = false;
    const timer = setTimeout(() => { timedOut = true; gitStats.timeouts++; child.kill(); extraKill.forEach((c) => c.kill()); }, timeout);
    child.stdout.on('data', (d) => { size += d.length; if (size <= cap) chunks.push(d); });
    child.stderr.on('data', (d) => { if (err.length < 4000) err += d; });
    child.on('error', (e) => { clearTimeout(timer); resolve({ code: -1, out: '', err: String(e), timedOut }); });
    child.on('close', (code) => {
      clearTimeout(timer);
      const ms = performance.now() - t0; gitStats.calls++; gitStats.ms += ms;
      const b = (gitStats.bySub[label] ||= { calls: 0, ms: 0 }); b.calls++; b.ms += ms;
      resolve({ code: timedOut ? -2 : code, out: Buffer.concat(chunks).toString('utf8'), err, timedOut, ms });
    });
    if (input !== undefined) { child.stdin.on('error', () => {}); child.stdin.end(input); }
  });
}
const git = (cwd, args, opts) => collect(spawnGit(cwd, args), { label: args[0], ...opts });
function gitPipe(cwd, argsA, argsB, opts) {
  const a = spawnGit(cwd, argsA); const b = spawnGit(cwd, argsB);
  a.stderr.resume(); a.on('error', () => {}); b.stdin.on('error', () => {});
  a.stdout.pipe(b.stdin);
  return collect(b, { label: argsA[0] + ' | patch-id', ...opts }, [a]);
}

async function pool(items, n, fn) {
  let i = 0; const out = new Array(items.length);
  await Promise.all(Array.from({ length: Math.min(n, items.length) }, async () => {
    while (i < items.length) { const k = i++; out[k] = await fn(items[k], k); }
  }));
  return out;
}

// ---------------------------------------------------------------- filesystem helpers
const exists = async (p) => { try { await fsp.lstat(p); return true; } catch { return false; } };
const lstatOrNull = async (p) => { try { return await fsp.lstat(p); } catch { return null; } };
async function readPointer(file) { // one-line `.git` / `gitdir` pointer files only
  try { const s = await fsp.readFile(file, 'utf8'); return s.length < 2000 ? s.trim() : null; } catch { return null; }
}
async function listDirs(dir) {
  try { return (await fsp.readdir(dir, { withFileTypes: true })).filter((e) => e.isDirectory() && !e.isSymbolicLink()).map((e) => e.name); }
  catch { return []; }
}

const hardlinkSeen = new Map(); // dev:ino -> size (files with nlink > 1 only)
async function sizeTree(root) {
  const acc = { bytes: 0, alloc: 0, files: 0, dirs: 0, links: 0, errors: 0, maxMtimeMs: 0, hardlinkBytes: 0, hardlinkFiles: 0, heavy: [] };
  const queue = [[root, '', null]]; let active = 0;
  const t0 = performance.now();
  await new Promise((resolve) => {
    const pump = () => {
      if (!queue.length && !active) return resolve();
      while (active < FS_WORKERS && queue.length) {
        const [dir, rel, heavy] = queue.pop(); active++;
        (async () => {
          let ents;
          try { ents = await fsp.readdir(dir, { withFileTypes: true }); } catch { acc.errors++; return; }
          acc.dirs++;
          const files = [];
          for (const e of ents) {
            if (e.isSymbolicLink()) { acc.links++; continue; } // symlinks and junctions: never followed
            const r = rel ? rel + '/' + e.name : e.name;
            if (e.isDirectory()) {
              let h = heavy;
              if (!h && HEAVY.has(e.name)) { h = { rel: r, name: e.name, bytes: 0, files: 0 }; acc.heavy.push(h); }
              queue.push([dir + path.sep + e.name, r, h]);
            } else if (e.isFile()) files.push(e.name);
          }
          for (let i = 0; i < files.length; i += 64) {
            await Promise.all(files.slice(i, i + 64).map(async (name) => {
              let st; try { st = await fsp.lstat(dir + path.sep + name, { bigint: true }); } catch { acc.errors++; return; }
              const size = Number(st.size);
              acc.files++; acc.bytes += size; acc.alloc += Number(st.blocks) * 512;
              if (heavy) { heavy.bytes += size; heavy.files++; }
              else if (Number(st.mtimeMs) > acc.maxMtimeMs) acc.maxMtimeMs = Number(st.mtimeMs);
              if (st.nlink > 1n) { acc.hardlinkBytes += size; acc.hardlinkFiles++; hardlinkSeen.set(st.dev + ':' + st.ino, size); }
            }));
          }
        })().finally(() => { active--; pump(); });
      }
    };
    pump();
  });
  acc.ms = Math.round(performance.now() - t0);
  return acc;
}

// ---------------------------------------------------------------- 1. discovery
const timing = {};
let t = performance.now();
const mainRepos = new Map();      // norm -> path
const containers = new Map();     // norm -> { path, tool }
const linkedGitFiles = [];        // dirs under ROOT whose .git is a file (worktree or submodule)
const toolOf = (p) => {
  const s = p.replace(/\\/g, '/').toLowerCase();
  if (s.includes('/.t3/worktrees/') || s.includes('/.t3-worktrees/') || s.includes('/.t3code/')) return 'T3';
  if (s.includes('/.codex/worktrees/')) return 'Codex';
  if (s.includes('/.claude/worktrees/') || s.includes('/.claude-worktrees/')) return 'Claude';
  if (s.includes('/.cursor/worktrees/')) return 'Cursor';
  return 'Other';
};
const addContainer = (p) => containers.set(norm(p), { path: p, tool: toolOf(p + path.sep) });
let discoveryDirs = 0;
async function discover(dir, depth) {
  let ents; try { ents = await fsp.readdir(dir, { withFileTypes: true }); } catch { return; }
  discoveryDirs++;
  const names = new Map(ents.map((e) => [e.name, e]));
  for (const [sub, child] of [['.claude', 'worktrees'], ['.t3-worktrees', null], ['.claude-worktrees', null]]) {
    if (names.get(sub)?.isDirectory()) { const p = child ? path.join(dir, sub, child) : path.join(dir, sub); if (await exists(p)) addContainer(p); }
  }
  const g = names.get('.git');
  if (g) {
    if (g.isDirectory()) mainRepos.set(norm(dir), dir); else linkedGitFiles.push(dir);
    return; // do not descend into repos
  }
  if (depth >= DEPTH) return;
  await pool(ents.filter((e) => e.isDirectory() && !e.isSymbolicLink() && e.name !== 'node_modules' && e.name !== '.git'), 8,
    (e) => discover(path.join(dir, e.name), depth + 1));
}
await discover(ROOT, 0);
for (const p of [path.join(HOME, '.t3', 'worktrees'), path.join(HOME, '.codex', 'worktrees'), path.join(HOME, '.claude', 'worktrees'),
  path.join(HOME, '.cursor', 'worktrees'), path.join(HOME, '.claude-worktrees')]) if (await exists(p)) addContainer(p);

// candidate folders inside tool containers (layouts are 1 or 2 levels deep)
const candidates = []; // { path, hasGit: 'file'|'dir'|null, container }
for (const c of containers.values()) {
  for (const a of await listDirs(c.path)) {
    const pa = path.join(c.path, a);
    const ga = await lstatOrNull(path.join(pa, '.git'));
    if (ga) { candidates.push({ path: pa, hasGit: ga.isDirectory() ? 'dir' : 'file', container: c.path }); continue; }
    const kids = await listDirs(pa); let found = 0;
    const loose = [];
    for (const b of kids) {
      const pb = path.join(pa, b);
      const gb = await lstatOrNull(path.join(pb, '.git'));
      if (gb) { found++; candidates.push({ path: pb, hasGit: gb.isDirectory() ? 'dir' : 'file', container: c.path }); } else loose.push(pb);
    }
    if (!found) candidates.push({ path: pa, hasGit: null, container: c.path });
    else for (const pb of loose) candidates.push({ path: pb, hasGit: null, container: c.path });
  }
}
// resolve `.git` pointer files -> owning repo (may live outside ROOT)
async function resolveGitFile(dir) {
  const ptr = await readPointer(path.join(dir, '.git'));
  const m = ptr && /^gitdir:\s*(.+)$/m.exec(ptr);
  if (!m) return { gitdir: null };
  const gitdir = path.resolve(dir, m[1]);
  const gitdirExists = await exists(gitdir);
  const mm = /^(.*)[\\/]\.git[\\/]worktrees[\\/][^\\/]+$/i.exec(gitdir);
  return { gitdir, gitdirExists, repo: mm ? mm[1] : null, isSubmodule: /[\\/]\.git[\\/]modules[\\/]/i.test(gitdir) };
}
for (const c of candidates) if (c.hasGit === 'file') {
  Object.assign(c, await resolveGitFile(c.path));
  if (c.repo && await exists(path.join(c.repo, '.git'))) mainRepos.set(norm(c.repo), c.repo);
}
for (const d of linkedGitFiles) {
  const r = await resolveGitFile(d);
  if (r.repo && await exists(path.join(r.repo, '.git'))) mainRepos.set(norm(r.repo), r.repo);
}
timing.discoveryMs = Math.round(performance.now() - t);
timing.discoveryDirs = discoveryDirs;
console.error(`discovery: ${mainRepos.size} repos, ${containers.size} containers, ${candidates.length} container folders in ${timing.discoveryMs} ms`);

// ---------------------------------------------------------------- 2. per-repo git metadata
t = performance.now();
function parseWorktreeList(out) {
  return out.split(/\r?\n\r?\n/).map((b) => b.trim()).filter(Boolean).map((b) => {
    const w = { locked: false, prunable: false, detached: false, bare: false };
    for (const line of b.split(/\r?\n/)) {
      const [k, ...rest] = line.split(' '); const v = rest.join(' ');
      if (k === 'worktree') w.path = path.resolve(v);
      else if (k === 'HEAD') w.head = v;
      else if (k === 'branch') w.branch = v.replace(/^refs\/heads\//, '');
      else if (k === 'detached') w.detached = true;
      else if (k === 'bare') w.bare = true;
      else if (k === 'locked') { w.locked = true; w.lockReason = v; }
      else if (k === 'prunable') { w.prunable = true; w.prunableReason = v; }
    }
    return w;
  });
}
const prefixOf = (name) => {
  for (const p of ['t3/', 't3code/', 'claude/', 'codex/', 'cursor/', 'archive/']) if (name.startsWith(p)) return p;
  if (name.startsWith('worktree-')) return 'worktree-';
  return 'other';
};

async function analyzeRepo(repo) {
  const tRepo = performance.now();
  const R = { path: repo, errors: [], worktrees: [], branches: [] };
  const wl = await git(repo, ['worktree', 'list', '--porcelain']);
  if (wl.code !== 0) { R.errors.push('worktree list: ' + wl.err.trim().slice(0, 200)); return R; }
  const wts = parseWorktreeList(wl.out);
  R.mainWorktree = wts[0]?.path;
  const fer = await git(repo, ['for-each-ref', '--format=%(refname:short)%09%(objectname)%09%(upstream:short)%09%(upstream:track)%09%(committerdate:unix)%09%(worktreepath)', 'refs/heads']);
  const heads = fer.out.split(/\r?\n/).filter(Boolean).map((l) => { const [name, sha, upstream, track, date, wt] = l.split('\t'); return { name, sha, upstream, track, date: Number(date), wt }; });
  const remotes = (await git(repo, ['for-each-ref', '--format=%(refname)', '--count=1', 'refs/remotes'])).out.trim();
  R.hasRemoteRefs = !!remotes;
  // default branch
  const oh = (await git(repo, ['symbolic-ref', '-q', '--short', 'refs/remotes/origin/HEAD'])).out.trim();
  let defName = oh ? oh.replace(/^origin\//, '') : null;
  if (!defName) defName = heads.find((h) => h.name === 'main') ? 'main' : heads.find((h) => h.name === 'master') ? 'master' : (wts[0]?.branch || null);
  R.defaultBranch = defName; R.defaultFrom = oh ? 'origin/HEAD' : 'guess';
  const targets = [];
  if (defName) {
    const ex = (await git(repo, ['for-each-ref', '--format=%(refname)', 'refs/remotes/origin/' + defName, 'refs/heads/' + defName])).out.split(/\r?\n/).filter(Boolean);
    targets.push(...ex);
  }
  R.targets = targets.length;
  const mergedSets = [];
  for (const tg of targets) mergedSets.push(new Set((await git(repo, ['for-each-ref', '--merged', tg, '--format=%(refname:short)', 'refs/heads'])).out.split(/\r?\n/).filter(Boolean)));

  const patchIdCache = new Map(); // base..target -> Set(patch-id)
  const infoCache = new Map();
  async function mergeInfo(sha) {
    if (infoCache.has(sha)) return infoCache.get(sha);
    const I = { ancestor: false, cherry: false, squash: false, contentEqual: false, ahead: null, behind: null, unpushed: null, skipped: false };
    infoCache.set(sha, I);
    if (!targets.length) { I.noDefault = true; return I; }
    for (const tg of targets) if ((await git(repo, ['merge-base', '--is-ancestor', sha, tg])).code === 0) { I.ancestor = true; break; }
    if (R.hasRemoteRefs) { const u = await git(repo, ['rev-list', '--count', sha, '--not', '--remotes']); if (u.code === 0) I.unpushed = Number(u.out.trim()); }
    if (I.ancestor) { I.ahead = 0; return I; }
    for (const tg of targets) {
      const lr = (await git(repo, ['rev-list', '--left-right', '--count', `${tg}...${sha}`])).out.trim().split(/\s+/).map(Number);
      if (lr.length !== 2 || Number.isNaN(lr[0])) continue;
      const [behind, ahead] = lr;
      if (I.ahead === null || ahead < I.ahead) { I.ahead = ahead; I.behind = behind; }
      if (behind > 5000 || ahead > 2000) { I.skipped = true; continue; }
      const ch = await git(repo, ['cherry', tg, sha], { timeout: 90000 });
      if (ch.code === 0) { const lines = ch.out.split(/\r?\n/).filter(Boolean); if (lines.length && lines.every((l) => l.startsWith('-'))) I.cherry = true; }
      const base = (await git(repo, ['merge-base', tg, sha])).out.trim();
      if (!base) continue;
      // content check: every file the branch touched has identical content on the default branch
      const nf = await git(repo, ['diff', '--no-ext-diff', '--no-textconv', '--name-only', '-z', base, sha]);
      if (nf.code === 0) {
        const files = nf.out.split('\0').filter(Boolean);
        if (!files.length) I.contentEqual = true;
        else if (files.length <= 3000) {
          let same = true;
          for (let i = 0; i < files.length && same;) {
            const chunk = []; let len = 0;
            while (i < files.length && len < 16000) { chunk.push(files[i]); len += files[i].length + 3; i++; }
            const d = await git(repo, ['diff', '--no-ext-diff', '--no-textconv', '--quiet', tg, sha, '--', ...chunk.map((f) => ':(literal)' + f)]);
            if (d.code !== 0) same = false;
          }
          I.contentEqual = same;
        }
      }
      // squash check: patch-id of the whole branch diff equals the patch-id of one commit on the default branch
      if (!I.cherry && !I.contentEqual && behind > 0 && behind <= 1500) {
        const key = base + '..' + tg;
        if (!patchIdCache.has(key)) {
          const pl = await gitPipe(repo, ['log', '-p', '--no-ext-diff', '--no-textconv', '--no-merges', `${base}..${tg}`], ['patch-id', '--stable'], { timeout: 120000 });
          patchIdCache.set(key, new Set(pl.out.split(/\r?\n/).filter(Boolean).map((l) => l.split(' ')[0])));
        }
        const pid = (await gitPipe(repo, ['diff', '--no-ext-diff', '--no-textconv', base, sha], ['patch-id', '--stable'], { timeout: 60000 })).out.trim().split(' ')[0];
        if (pid && patchIdCache.get(key).has(pid)) I.squash = true;
      }
      if (I.cherry || I.squash || I.contentEqual) break;
    }
    return I;
  }

  const mainNorm = norm(wts[0]?.path || repo);
  for (const h of heads) {
    const anc = mergedSets.some((s) => s.has(h.name));
    const B = { name: h.name, prefix: prefixOf(h.name), sha: h.sha, isDefault: h.name === defName, dateUnix: h.date,
      upstream: h.upstream || null, upstreamGone: /gone/.test(h.track || ''), track: h.track || '',
      checkedOut: h.wt ? (norm(h.wt) === mainNorm ? 'main' : 'linked') : null };
    const I = B.isDefault ? { ancestor: true, unpushed: null } : await mergeInfo(h.sha);
    if (B.isDefault && R.hasRemoteRefs) { const u = await git(repo, ['rev-list', '--count', h.sha, '--not', '--remotes']); I.unpushed = u.code === 0 ? Number(u.out.trim()) : null; }
    Object.assign(B, { ancestor: anc || I.ancestor, cherry: !!I.cherry, squash: !!I.squash, contentEqual: !!I.contentEqual, ahead: I.ahead ?? 0, unpushed: I.unpushed, skipped: !!I.skipped });
    R.branches.push(B);
  }
  for (let i = 1; i < wts.length; i++) {
    const w = wts[i]; if (w.bare) continue;
    const W = { ...w, repo, registered: true, folderExists: await exists(w.path) };
    if (w.head && !/^0+$/.test(w.head)) {
      W.merge = await mergeInfo(w.head);
      const cd = await git(repo, ['log', '-1', '--format=%ct', w.head]); W.headDateUnix = Number(cd.out.trim()) || null;
    }
    R.worktrees.push(W);
  }
  R.ms = Math.round(performance.now() - tRepo);
  return R;
}

const repoResults = await pool([...mainRepos.values()], GIT_PARALLEL, analyzeRepo);
timing.repoGitMs = Math.round(performance.now() - t);
console.error(`repo metadata: ${repoResults.length} repos in ${timing.repoGitMs} ms`);

// ---------------------------------------------------------------- 3. merge registrations with folders found on disk
const worktrees = new Map(); // norm path -> record
for (const R of repoResults) for (const W of R.worktrees) worktrees.set(norm(W.path), { ...W, tool: toolOf(W.path + path.sep), kind: W.folderExists ? 'worktree' : 'missing-folder' });
for (const c of candidates) {
  const k = norm(c.path);
  if (worktrees.has(k)) { worktrees.get(k).container = c.container; continue; }
  let kind;
  if (c.hasGit === null) kind = 'orphan-no-git';
  else if (c.hasGit === 'dir') kind = 'standalone-clone';
  else if (c.isSubmodule) kind = 'submodule';
  else if (!c.gitdirExists) kind = 'orphan-broken-link';
  else kind = 'orphan-unregistered';
  worktrees.set(k, { path: c.path, repo: c.repo || null, registered: false, folderExists: true, kind, tool: toolOf(c.path + path.sep), container: c.container });
}
// linked `.git` files found directly under ROOT that no repo lists (broken links outside tool containers)
for (const d of linkedGitFiles) {
  const k = norm(d); if (worktrees.has(k)) continue;
  const r = await resolveGitFile(d);
  if (r.isSubmodule) continue;
  worktrees.set(k, { path: d, repo: r.repo || null, registered: false, folderExists: true, kind: r.gitdirExists ? 'orphan-unregistered' : 'orphan-broken-link', tool: toolOf(d + path.sep) });
}

// ---------------------------------------------------------------- 4. sizing
const list = [...worktrees.values()];
t = performance.now();
if (!SKIP_SIZE) {
  let n = 0;
  for (const W of list) {
    if (!W.folderExists) continue;
    W.size = await sizeTree(W.path);
    if (++n % 20 === 0) console.error(`sized ${n}/${list.length} (${Math.round((performance.now() - t) / 1000)} s)`);
  }
}
timing.sizingMs = Math.round(performance.now() - t);
timing.sizedFiles = list.reduce((a, W) => a + (W.size?.files || 0), 0);
timing.sizedDirs = list.reduce((a, W) => a + (W.size?.dirs || 0), 0);
timing.hardlinkUniqueBytes = [...hardlinkSeen.values()].reduce((a, b) => a + b, 0);
console.error(`sizing: ${timing.sizedFiles} files in ${timing.sizingMs} ms`);

// ---------------------------------------------------------------- 5. per-worktree status
t = performance.now();
await pool(list.filter((W) => W.kind === 'worktree'), GIT_PARALLEL, async (W) => {
  const t0 = performance.now();
  const st = await git(W.path, ['status', '--porcelain=v1', '-z', '--untracked-files=normal', '--ignored=traditional'], { timeout: 300000 });
  W.statusMs = Math.round(performance.now() - t0);
  if (st.code !== 0) { W.statusError = (st.timedOut ? 'timeout ' : '') + st.err.trim().slice(0, 200); }
  else {
    const S = { tracked: 0, untracked: 0, ignoredHeavy: 0, ignoredOther: 0, ignoredOtherNames: [], untrackedNames: [] };
    const toks = st.out.split('\0');
    for (let i = 0; i < toks.length; i++) {
      const e = toks[i]; if (e.length < 4) continue;
      const xy = e.slice(0, 2); const p = e.slice(3);
      if (xy === '??') { S.untracked++; if (S.untrackedNames.length < 20) S.untrackedNames.push(p); }
      else if (xy === '!!') {
        const segs = p.replace(/\/$/, '').split('/');
        if (segs.some((s) => HEAVY.has(s))) S.ignoredHeavy++;
        else { S.ignoredOther++; if (S.ignoredOtherNames.length < 20) S.ignoredOtherNames.push(p); }
      } else { S.tracked++; if (xy[0] === 'R' || xy[0] === 'C') i++; }
    }
    W.status = S;
  }
  if (W.size?.heavy.length) {
    const ci = await git(W.path, ['check-ignore', '--stdin', '-z'], { input: W.size.heavy.map((h) => h.rel + '/').join('\0') + '\0' });
    const ign = new Set(ci.out.split('\0').filter(Boolean).map((s) => s.replace(/\/$/, '')));
    for (const h of W.size.heavy) h.ignored = ign.has(h.rel);
  }
  // activity signals from the worktree's admin dir (mtime only)
  const gd = await resolveGitFile(W.path);
  if (gd.gitdir) for (const f of ['index', 'HEAD', 'logs/HEAD']) { const s = await lstatOrNull(path.join(gd.gitdir, f)); if (s) W.adminMtimeMs = Math.max(W.adminMtimeMs || 0, s.mtimeMs); }
});
timing.statusMs = Math.round(performance.now() - t);
timing.git = { calls: gitStats.calls, totalMs: Math.round(gitStats.ms), timeouts: gitStats.timeouts,
  bySub: Object.fromEntries(Object.entries(gitStats.bySub).map(([k, v]) => [k, { calls: v.calls, ms: Math.round(v.ms) }])) };

// ---------------------------------------------------------------- output
await fsp.mkdir(OUT, { recursive: true });
const outFile = path.join(OUT, 'scan.json');
await fsp.writeFile(outFile, JSON.stringify({
  scannedAt: new Date(now).toISOString(), root: ROOT, depth: DEPTH, timing,
  containers: [...containers.values()],
  repos: repoResults.map(({ worktrees: _w, ...r }) => r),
  worktrees: list,
}, null, 1));
console.error(`status: ${timing.statusMs} ms; git calls: ${gitStats.calls}; wrote ${outFile}`);
