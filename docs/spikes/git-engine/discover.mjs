// Discovery-only variants. Usage: node discover.mjs ROOT MODE MAXDEPTH  (MODE: full | stopAtRepo | noDot)
import { opendir, readFile } from 'node:fs/promises';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
const [ROOT, MODE = 'full', MD = '12'] = process.argv.slice(2);
const MAX_DEPTH = +MD;
const SKIP = new Set(['node_modules','target','.venv','venv','__pycache__','.tox','.mypy_cache','.pytest_cache','build','dist','out','bin','obj','.next','.nuxt','.svelte-kit','.turbo','.cache','.gradle','.idea','.vs','.vscode','Library','Temp','Logs','DerivedData','Pods','.godot','.import','vendor','packages','.pnpm-store','.yarn','coverage','.terraform','site-packages','.angular','$RECYCLE.BIN','System Volume Information']);
const t0 = performance.now(); let first = null, visited = 0, depthHits = 0; const repos = [];
async function visit(dir, depth, inRepo) {
  visited++; let d; try { d = await opendir(dir, { bufferSize: 256 }); } catch { return []; }
  const subs = []; let isRepo = false;
  for await (const e of d) {
    if (e.name === '.git') { isRepo = true; repos.push({ dir, depth, nested: inRepo }); if (first === null) first = performance.now() - t0; continue; }
    if (!e.isDirectory() || e.isSymbolicLink() || SKIP.has(e.name)) continue;
    if (MODE === 'noDot' && e.name.startsWith('.') && e.name !== '.github') continue;
    subs.push(path.join(dir, e.name));
  }
  if (isRepo && MODE === 'stopAtRepo') return [];
  if (depth >= MAX_DEPTH) { if (subs.length) depthHits++; return []; }
  return subs.map(s => [s, depth + 1, inRepo || isRepo]);
}
const q = [[ROOT, 0, false]]; let active = 0;
await new Promise(res => { const pump = () => { while (active < 32 && q.length) { const [d, dep, ir] = q.shift(); active++; visit(d, dep, ir).then(c => { active--; q.push(...c); if (!q.length && !active) res(); else pump(); }); } }; pump(); });
const total = performance.now() - t0;
const nestedInDot = repos.filter(r => r.nested && r.dir.split(path.sep).some(s => s.startsWith('.'))).length;
console.log(JSON.stringify({ MODE, MAX_DEPTH, totalMs: Math.round(total), firstMs: Math.round(first), repos: repos.length, nested: repos.filter(r => r.nested).length, nestedInDotPath: nestedInDot, visited, depthHits }));
