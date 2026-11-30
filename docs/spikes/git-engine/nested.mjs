// Classify nested repos vs their nearest parent repo. Read-only: check-ignore, ls-files --stage (gitlink).
import { opendir, readFile } from 'node:fs/promises';
import { execFile } from 'node:child_process';
import path from 'node:path';
const ROOT = process.argv[2];
const SKIP = new Set(['node_modules','target','.venv','venv','__pycache__','.tox','.mypy_cache','.pytest_cache','build','dist','out','bin','obj','.next','.nuxt','.svelte-kit','.turbo','.cache','.gradle','.idea','.vs','.vscode','Library','Temp','Logs','DerivedData','Pods','.godot','.import','vendor','packages','.pnpm-store','.yarn','coverage','.terraform','site-packages','.angular']);
const repos = [];
async function walk(dir, depth, parent) {
  let d; try { d = await opendir(dir); } catch { return; }
  const subs = []; let me = parent, gitKind = null;
  for await (const e of d) {
    if (e.name === '.git') { gitKind = e.isDirectory() ? 'dir' : 'file'; continue; }
    if (e.isDirectory() && !e.isSymbolicLink() && !SKIP.has(e.name)) subs.push(e.name);
  }
  if (gitKind) { let gf = ''; if (gitKind === 'file') { try { gf = (await readFile(path.join(dir, '.git'), 'utf8')).trim(); } catch {} }
    repos.push({ dir, parent, gitKind, gf }); me = dir; }
  if (depth < 12) await Promise.all(subs.map(s => walk(path.join(dir, s), depth + 1, me)));
}
await walk(ROOT, 0, null);
const git = (args, cwd) => new Promise(r => execFile('git', ['--no-optional-locks', ...args], { cwd, env: { ...process.env, GIT_OPTIONAL_LOCKS: '0' } }, (e, out) => r({ code: e ? e.code : 0, out })));
const cls = {};
for (const r of repos.filter(r => r.parent)) {
  const rel = path.relative(r.parent, r.dir).split(path.sep).join('/');
  let c;
  const st = await git(['ls-files', '--stage', '--', rel], r.parent);
  if (st.code === 0 && /^160000 /m.test(st.out)) c = 'gitlink(submodule entry)';
  else if (/worktrees\//.test(r.gf)) c = 'linked worktree inside parent';
  else { const ci = await git(['check-ignore', '-q', rel + '/'], r.parent); c = ci.code === 0 ? 'ignored by parent' : ci.code === 1 ? 'untracked, not ignored' : 'check failed'; }
  cls[c] = (cls[c] || 0) + 1;
}
const wt = repos.filter(r => /worktrees\//.test(r.gf));
const wtUnderDot = wt.filter(r => path.relative(ROOT, r.dir).split(path.sep).some(s => s.startsWith('.'))).length;
console.log(JSON.stringify({ total: repos.length, nested: repos.filter(r => r.parent).length, cls, worktrees: wt.length, worktreesUnderDotDir: wtUnderDot,
  worktreeParentDirs: [...new Set(wt.map(r => path.basename(path.dirname(r.dir))))] }));
