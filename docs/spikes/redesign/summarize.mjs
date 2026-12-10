// Aggregates only, from the raw output of scan.mjs. Prints no path, repository or branch name.
//   node summarize.mjs <raw-output.json>
import { readFileSync, statSync } from 'node:fs';
const FILE = process.argv[2];
if (!FILE) { console.error('usage: node summarize.mjs <raw-output.json>'); process.exit(2); }
const raw = JSON.parse(readFileSync(FILE, 'utf8'));
// The first run saved a bare list; its scan time is the file's own timestamp.
const checkouts = Array.isArray(raw) ? raw : raw.checkouts;
const now = Array.isArray(raw) ? statSync(FILE).mtimeMs / 1000 : raw.scannedAt;
const t0 = Date.now() - (raw.scanMs ?? 0);
const repos = { length: raw.repos ?? new Set(checkouts.map((c) => c.repo)).size };
const ok = checkouts.filter((c) => !c.missing && !c.statusFailed);
const bucket = (age) => age < 3600 ? '<1h' : age < 86400 ? '<24h' : age < 3 * 86400 ? '<3d' : age < 7 * 86400 ? '<7d' : age < 30 * 86400 ? '<30d' : '30d+';
const order = ['<1h', '<24h', '<3d', '<7d', '<30d', '30d+'];
const tab = {};
for (const c of ok) { const b = bucket(now - c.last); tab[b] ??= { all: 0, dirty: 0, linked: 0, linkedDirty: 0, aheadClean: 0 }; tab[b].all++; if (c.dirty) tab[b].dirty++; if (!c.main) { tab[b].linked++; if (c.dirty) tab[b].linkedDirty++; if (!c.dirty && c.ahead > 0) tab[b].aheadClean++; } }
const perRepo = new Map(); for (const c of checkouts) perRepo.set(c.repo, (perRepo.get(c.repo) || 0) + 1);
const counts = [...perRepo.values()].sort((a, b) => b - a);
const multi = counts.filter((n) => n > 1);
console.log(JSON.stringify({
  scanMs: Date.now() - t0, repos: repos.length, checkouts: checkouts.length, missing: checkouts.filter((c) => c.missing).length, statusFailed: checkouts.filter((c) => c.statusFailed).length,
  reposWithLinked: multi.length, checkoutsPerMultiRepo: multi, tools: ok.reduce((a, c) => (a[c.tool] = (a[c.tool] || 0) + 1, a), {}),
  detached: ok.filter((c) => c.detached).length, locked: ok.filter((c) => c.locked).length,
  activityBuckets: order.map((b) => [b, tab[b] || {}]),
  reposWithActivity: Object.fromEntries(order.map((b, i) => [b, new Set(ok.filter((c) => order.indexOf(bucket(now - c.last)) <= i).map((c) => c.repo)).size])),
  linkedAheadOfMain: ok.filter((c) => !c.main && c.ahead > 0).length, linkedMergedClean: ok.filter((c) => !c.main && c.ahead === 0 && !c.dirty).length,
  branchLen: (() => { const l = ok.filter((c) => c.branch && !c.main).map((c) => c.branch.length).sort((a, b) => a - b); return { n: l.length, median: l[l.length >> 1], p90: l[Math.floor(l.length * 0.9)], max: l[l.length - 1] }; })(),
  similarPrefix: (() => { let n = 0; const byRepo = new Map(); for (const c of ok) if (c.branch && !c.main) (byRepo.get(c.repo) ?? byRepo.set(c.repo, []).get(c.repo)).push(c.branch); for (const list of byRepo.values()) for (const b of list) { const key = b.replace(/^[^/]+\//, '').split(/[-_/]/).slice(0, 2).join('-'); if (list.some((o) => o !== b && o.replace(/^[^/]+\//, '').split(/[-_/]/).slice(0, 2).join('-') === key)) n++; } return n; })(),
}, null, 1));
