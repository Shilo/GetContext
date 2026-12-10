// Read-only inventory of every checkout under a root folder: how big is the "what needs review" set?
//   node scan.mjs <root-folder> <raw-output.json>
// The raw output lists private paths and branch names: write it outside the repository.
// Every git call is a read with the background-read flags from AGENTS.md.
import { execFile } from 'node:child_process';
import { readdirSync, statSync, existsSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
const [ROOT, OUT] = process.argv.slice(2);
if (!ROOT || !OUT) { console.error('usage: node scan.mjs <root-folder> <raw-output.json>'); process.exit(2); }
const env = { ...process.env, GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0' };
const base = ['--no-optional-locks', '-c', 'gc.auto=0', '-c', 'maintenance.auto=false', '-c', 'core.fsmonitor=false', '-c', 'core.quotepath=off'];
const git = (cwd, args, timeout = 60000) => new Promise((res) => execFile('git', ['-C', cwd, ...base, ...args], { env, timeout, maxBuffer: 64 << 20, windowsHide: true }, (e, out) => res(e ? null : out)));
const SKIP = new Set(['node_modules', '.git', 'target', 'dist', 'build', '.venv', 'vendor']);
const repos = [];
(function walk(dir, depth) {
  let ents; try { ents = readdirSync(dir, { withFileTypes: true }); } catch { return; }
  const g = ents.find((e) => e.name === '.git');
  if (g) { if (g.isDirectory()) repos.push(dir); return; }
  if (depth >= 4) return;
  for (const e of ents) if (e.isDirectory() && !SKIP.has(e.name) && !e.name.startsWith('.')) walk(join(dir, e.name), depth + 1);
})(ROOT, 0);
const now = Date.now() / 1000;
const pool = async (items, n, fn) => { const out = []; let i = 0; await Promise.all(Array.from({ length: n }, async () => { while (i < items.length) { const k = i++; out[k] = await fn(items[k]); } })); return out; };
const tool = (p) => { p = p.replace(/\\/g, '/').toLowerCase(); return p.includes('/.t3/worktrees/') || p.includes('/.t3-worktrees/') ? 't3' : p.includes('/.claude/worktrees/') ? 'claude' : p.includes('/.codex/worktrees/') ? 'codex' : p.includes('/temp/') ? 'temp' : 'other'; };
const checkouts = [];
const t0 = Date.now();
await pool(repos, 6, async (repo) => {
  const out = await git(repo, ['worktree', 'list', '--porcelain']);
  if (!out) return;
  const mainRef = (await git(repo, ['rev-parse', '--verify', '-q', 'refs/heads/main'])) ? 'main' : (await git(repo, ['rev-parse', '--verify', '-q', 'refs/heads/master'])) ? 'master' : null;
  let first = true;
  for (const block of out.trim().split(/\n\n+/)) {
    const f = Object.fromEntries(block.split('\n').map((l) => { const i = l.indexOf(' '); return i < 0 ? [l, true] : [l.slice(0, i), l.slice(i + 1)]; }));
    const c = { repo, path: f.worktree, main: first, branch: f.branch ? f.branch.replace('refs/heads/', '') : null, detached: !!f.detached, locked: 'locked' in f, prunable: 'prunable' in f, tool: first ? 'main' : tool(f.worktree), mainRef };
    first = false;
    if (f.bare) continue;
    checkouts.push(c);
  }
});
await pool(checkouts, 6, async (c) => {
  if (!existsSync(c.path)) { c.missing = true; return; }
  const st = await git(c.path, ['status', '--porcelain=v2', '-z', '--untracked-files=normal', '--no-renames'], 90000);
  if (st === null) { c.statusFailed = true; return; }
  const entries = st.split('\0').filter(Boolean);
  c.dirty = entries.length;
  let latest = 0;
  for (const e of entries.slice(0, 300)) {
    const p = e[0] === '?' ? e.slice(2) : e.split(' ').slice(8).join(' ');
    try { latest = Math.max(latest, statSync(join(c.path, p)).mtimeMs / 1000); } catch {}
  }
  c.dirtyMtime = latest;
  const head = await git(c.path, ['log', '-1', '--format=%ct', 'HEAD']);
  c.headTime = head ? +head.trim() : 0;
  const rl = await git(c.path, ['reflog', '-1', '--format=%ct', '--date=unix', 'HEAD']);
  const gd = await git(c.path, ['reflog', '-1', '--format=%gd', '--date=unix', 'HEAD']);
  const m = gd && gd.match(/@\{(\d+)\}/); c.reflogTime = m ? +m[1] : 0;
  if (c.mainRef && !c.main) { const n = await git(c.path, ['rev-list', '--count', 'HEAD', '--not', c.mainRef]); c.ahead = n ? +n.trim() : null; }
  c.last = Math.max(c.dirtyMtime || 0, c.reflogTime || 0);
});
writeFileSync(OUT, JSON.stringify({ scannedAt: now, scanMs: Date.now() - t0, repos: repos.length, checkouts }, null, 1));
console.log(`Scanned ${repos.length} repositories and ${checkouts.length} checkouts in ${Date.now() - t0} ms. Now run: node summarize.mjs ${OUT}`);
