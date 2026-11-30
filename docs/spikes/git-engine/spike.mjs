// Read-only git spike: discovery walk, status timing, log timing.
// Never writes into scanned repos: uses --no-optional-locks, GIT_OPTIONAL_LOCKS=0,
// -c core.fsmonitor=false (no daemon start), no fetch/gc/config writes.
import { opendir, readFile, stat, writeFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import path from 'node:path';
import { performance } from 'node:perf_hooks';

const ROOT = process.argv[2] || 'C:\\Programming_Files';
const OUT = process.argv[3] || 'results.json';
const MAX_DEPTH = 12;
const WALK_CONCURRENCY = 32;

const SKIP = new Set([
  'node_modules', 'target', '.venv', 'venv', '__pycache__', '.tox', '.mypy_cache', '.pytest_cache',
  'build', 'dist', 'out', 'bin', 'obj', '.next', '.nuxt', '.svelte-kit', '.turbo', '.cache', '.gradle',
  '.idea', '.vs', '.vscode', 'Library', 'Temp', 'Logs', 'DerivedData', 'Pods', '.godot', '.import',
  'vendor', 'packages', '.pnpm-store', '.yarn', 'coverage', '.terraform', 'site-packages', '.angular',
  '$RECYCLE.BIN', 'System Volume Information',
]);

const t0 = performance.now();
let firstRepoMs = null;
let dirsVisited = 0, dirsSkipped = 0, symlinksSkipped = 0, errors = 0, maxDepthHits = 0;
const repos = []; // {path, kind, depth, nestedIn}

async function classifyGitFile(p) {
  try {
    const txt = await readFile(p, 'utf8');
    const m = txt.match(/^gitdir:\s*(.+)$/m);
    const gd = m ? m[1].trim().replace(/\\/g, '/') : '';
    if (gd.includes('/worktrees/')) return 'worktree';
    if (gd.includes('/modules/')) return 'submodule';
    return 'gitfile-other';
  } catch { return 'gitfile-unreadable'; }
}

function nestedParent(p) {
  let best = null;
  for (const r of repos) {
    if (p.startsWith(r.path + path.sep) && (!best || r.path.length > best.length)) best = r.path;
  }
  return best;
}

async function visit(dir, depth) {
  dirsVisited++;
  let d;
  try { d = await opendir(dir, { bufferSize: 256 }); } catch { errors++; return []; }
  const subdirs = [];
  let hasHEAD = false, hasObjects = false, hasRefs = false;
  try {
    for await (const e of d) {
      const name = e.name;
      if (name === '.git') {
        const kind = e.isDirectory() ? 'repo' : e.isFile() ? await classifyGitFile(path.join(dir, name)) : 'other';
        const rec = { path: dir, kind, depth, nestedIn: nestedParent(dir), foundMs: performance.now() - t0 };
        repos.push(rec);
        if (firstRepoMs === null) firstRepoMs = rec.foundMs;
        continue; // never descend into .git
      }
      if (e.isSymbolicLink()) { symlinksSkipped++; continue; } // junctions show up as symlinks in Node on Windows
      if (!e.isDirectory()) {
        if (name === 'HEAD') hasHEAD = true;
        continue;
      }
      if (name === 'objects') hasObjects = true;
      if (name === 'refs') hasRefs = true;
      if (SKIP.has(name)) { dirsSkipped++; continue; }
      subdirs.push(path.join(dir, name));
    }
  } catch { errors++; }
  if (hasHEAD && hasObjects && hasRefs) {
    repos.push({ path: dir, kind: 'bare', depth, nestedIn: nestedParent(dir), foundMs: performance.now() - t0 });
    return []; // do not descend into bare repo internals
  }
  if (depth >= MAX_DEPTH) { if (subdirs.length) maxDepthHits++; return []; }
  return subdirs.map(s => [s, depth + 1]);
}

async function walk(root) {
  const queue = [[root, 0]];
  let active = 0;
  return new Promise(resolve => {
    const pump = () => {
      while (active < WALK_CONCURRENCY && queue.length) {
        const [d, dep] = queue.shift();
        active++;
        visit(d, dep).then(children => {
          active--;
          queue.push(...children);
          if (!queue.length && !active) resolve(); else pump();
        });
      }
    };
    pump();
  });
}

function run(args, cwd) {
  return new Promise(resolve => {
    const s = performance.now();
    const p = spawn('git', args, {
      cwd, windowsHide: true,
      env: { ...process.env, GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0' },
    });
    let bytes = 0, lines = 0, err = '';
    p.stdout.on('data', b => { bytes += b.length; for (const c of b) if (c === 10) lines++; });
    p.stderr.on('data', b => { err += b; });
    p.on('close', code => resolve({ ms: performance.now() - s, code, bytes, lines, err: err.slice(0, 200) }));
    p.on('error', e => resolve({ ms: performance.now() - s, code: -1, bytes: 0, lines: 0, err: String(e) }));
  });
}

const BASE = ['--no-optional-locks', '-c', 'core.fsmonitor=false'];
const statusArgs = [...BASE, 'status', '--porcelain=v2', '--branch'];
const logArgs = [...BASE, 'log', '-200', '--topo-order', '--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%D%x00%s'];

async function pool(items, n, fn) {
  const res = new Array(items.length); let i = 0;
  await Promise.all(Array.from({ length: n }, async () => {
    while (i < items.length) { const k = i++; res[k] = await fn(items[k], k); }
  }));
  return res;
}

function stats(arr) {
  const a = [...arr].sort((x, y) => x - y);
  if (!a.length) return {};
  const q = p => a[Math.min(a.length - 1, Math.floor(p * a.length))];
  return { n: a.length, min: a[0], p50: q(0.5), p90: q(0.9), p99: q(0.99), max: a[a.length - 1], sum: a.reduce((s, x) => s + x, 0) };
}
const r1 = o => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, typeof v === 'number' ? Math.round(v * 10) / 10 : v]));

// ---- (a) discovery
await walk(ROOT);
const walkMs = performance.now() - t0;
const kinds = {};
for (const r of repos) kinds[r.kind] = (kinds[r.kind] || 0) + 1;
const nested = repos.filter(r => r.nestedIn).length;
const discovery = {
  root: ROOT, totalMs: walkMs, firstRepoMs, reposFound: repos.length, kinds, nested,
  dirsVisited, dirsSkipped, symlinksSkipped, errors, maxDepthHits,
  depthDist: repos.reduce((m, r) => (m[r.depth] = (m[r.depth] || 0) + 1, m), {}),
  foundAt: { p50: stats(repos.map(r => r.foundMs)).p50, p90: stats(repos.map(r => r.foundMs)).p90 },
};
console.log('DISCOVERY', JSON.stringify(r1({ ...discovery, kinds: 0, depthDist: 0, foundAt: 0 })), JSON.stringify(kinds), JSON.stringify(discovery.depthDist), JSON.stringify(r1(discovery.foundAt)));

// ---- spawn baseline
const spawnTimes = [];
for (let i = 0; i < 30; i++) spawnTimes.push((await run(['--version'], ROOT)).ms);
console.log('SPAWN git --version', JSON.stringify(r1(stats(spawnTimes))));

// ---- (b) status
const work = repos.filter(r => r.kind !== 'bare');
// warm-up pass (OS file cache) so seq vs parallel compare fairly; record cold too
const cold = await pool(work, 1, r => run(statusArgs, r.path));
const seqStart = performance.now();
const seq = await pool(work, 1, r => run(statusArgs, r.path));
const seqTotal = performance.now() - seqStart;
const par = {};
for (const n of [4, 8, 16]) {
  const s = performance.now();
  const rs = await pool(work, n, r => run(statusArgs, r.path));
  par[n] = { totalMs: performance.now() - s, per: stats(rs.map(x => x.ms)) };
}
const okIdx = seq.map((x, i) => i).filter(i => seq[i].code === 0);
const statusSummary = {
  repos: work.length, ok: okIdx.length, failed: work.length - okIdx.length,
  failSamples: seq.filter(x => x.code !== 0).slice(0, 5).map(x => x.err.trim().split('\n')[0]),
  coldSeqTotalMs: cold.reduce((s, x) => s + x.ms, 0), coldPer: stats(cold.map(x => x.ms)),
  seqTotalMs: seqTotal, seqPer: stats(seq.map(x => x.ms)),
  parallel: Object.fromEntries(Object.entries(par).map(([k, v]) => [k, { totalMs: v.totalMs, per: v.per }])),
  outputLines: stats(seq.map(x => x.lines)),
};
console.log('STATUS', JSON.stringify(statusSummary, (k, v) => typeof v === 'number' ? Math.round(v * 10) / 10 : v));

// tail: slowest repos (anonymised: depth + output size only)
const slow = seq.map((x, i) => ({ ms: x.ms, lines: x.lines, i })).sort((a, b) => b.ms - a.ms).slice(0, 8);
const anon = [];
for (const s of slow) {
  const r = work[s.i];
  let commitGraph = false, indexKB = null;
  try { await stat(path.join(r.path, '.git', 'objects', 'info', 'commit-graph')); commitGraph = true; } catch {}
  try { indexKB = Math.round((await stat(path.join(r.path, '.git', 'index'))).size / 1024); } catch {}
  const lsLines = (await run([...BASE, 'ls-files'], r.path)).lines;
  anon.push({ ms: Math.round(s.ms), statusLines: s.lines, trackedFiles: lsLines, indexKB, kind: r.kind, commitGraph });
}
console.log('SLOWEST', JSON.stringify(anon));

// ---- (c) log -200 on every repo (read-only)
const logs = await pool(work, 1, r => run(logArgs, r.path));
const logOk = logs.filter(x => x.code === 0);
const logSummary = { per: stats(logOk.map(x => x.ms)), bytes: stats(logOk.map(x => x.bytes)), commits: stats(logOk.map(x => x.lines)) };
// repos with full 200 commits: compare with and without --topo-order
const deep = work.filter((r, i) => logs[i].code === 0 && logs[i].lines >= 200).slice(0, 10);
const topo = [], plain = [];
for (const r of deep) {
  topo.push((await run(logArgs, r.path)).ms);
  plain.push((await run([...BASE, 'log', '-200', '--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%D%x00%s'], r.path)).ms);
}
let cgCount = 0;
for (const r of work) { try { await stat(path.join(r.path, '.git', 'objects', 'info', 'commit-graph')); cgCount++; } catch {} }
console.log('LOG', JSON.stringify({ ...logSummary, deepRepos: deep.length, topo: stats(topo), plain: stats(plain), reposWithCommitGraph: cgCount }, (k, v) => typeof v === 'number' ? Math.round(v * 10) / 10 : v));

await writeFile(OUT, JSON.stringify({ discovery, spawn: stats(spawnTimes), statusSummary, slowest: anon, logSummary, topo: stats(topo), plain: stats(plain), cgCount }, null, 2));
