#!/usr/bin/env node
// Reads scan.json (written by scan.mjs) and prints anonymized aggregate tables as Markdown.
// Read-only: it touches nothing except the JSON file it is given. No repo names or paths are printed.
//
// Usage: node summarize.mjs <path-to-scan.json> [--active-hours 24]

import fs from 'node:fs';

const file = process.argv[2];
if (!file) { console.error('usage: node summarize.mjs <scan.json>'); process.exit(2); }
const ai = process.argv.indexOf('--active-hours');
const ACTIVE_H = ai > 0 ? Number(process.argv[ai + 1]) : 24;
const D = JSON.parse(fs.readFileSync(file, 'utf8'));
const scanned = Date.parse(D.scannedAt);
const GB = (b) => (b / 2 ** 30).toFixed(2);
const sum = (a, f) => a.reduce((s, x) => s + (f(x) || 0), 0);
const table = (head, rows) => {
  console.log('| ' + head.join(' | ') + ' |');
  console.log('|' + head.map((_, i) => (i ? '---:' : '---')).join('|') + '|');
  for (const r of rows) console.log('| ' + r.join(' | ') + ' |');
  console.log();
};

const isMerged = (m) => !!m && (m.ancestor || m.cherry || m.squash || m.contentEqual);
for (const W of D.worktrees) {
  W.bytes = W.size?.bytes || 0;
  W.exclusive = W.bytes - (W.size?.hardlinkBytes || 0);
  W.heavyBytes = sum(W.size?.heavy || [], (h) => h.bytes);
  W.heavyIgnoredBytes = sum((W.size?.heavy || []).filter((h) => h.ignored || h.name === 'node_modules'), (h) => h.bytes);
  const last = Math.max(W.size?.maxMtimeMs || 0, W.adminMtimeMs || 0, (W.headDateUnix || 0) * 1000);
  W.ageDays = last ? (scanned - last) / 864e5 : null;
  W.merged = isMerged(W.merge);
  let tier;
  if (W.kind === 'missing-folder') tier = 'M';
  else if (W.kind.startsWith('orphan')) tier = 'O';
  else if (W.kind !== 'worktree') tier = 'C2';
  else if (W.locked) tier = 'L';
  else if (W.ageDays !== null && W.ageDays * 24 < ACTIVE_H) tier = 'L';
  else if (!W.status) tier = 'C2';
  else if (W.status.tracked > 0) tier = 'C2';
  else if (!W.merged) tier = (W.merge && W.merge.unpushed === 0 && W.status.untracked === 0) ? 'C1' : 'C2';
  else if (W.status.untracked > 0 || W.status.ignoredOther > 0) tier = 'B';
  else tier = 'A';
  W.tier = tier;
  // the same classification with the recency rule switched off
  W.state = tier !== 'L' || W.locked ? tier : !W.status || W.status.tracked > 0 ? 'C2'
    : !W.merged ? ((W.merge && W.merge.unpushed === 0 && W.status.untracked === 0) ? 'C1' : 'C2')
    : (W.status.untracked > 0 || W.status.ignoredOther > 0) ? 'B' : 'A';
}
const TIERS = [['A', 'A safe: merged, clean, nothing untracked'], ['B', 'B likely safe: merged, clean, untracked or ignored files'],
  ['C1', 'C1 review: unmerged but fully pushed, clean'], ['C2', 'C2 review: dirty, or unmerged with local-only commits'],
  ['L', `L locked or active (< ${ACTIVE_H} h)`], ['O', 'O orphan folder'], ['M', 'M stale registration (folder missing)']];
const tools = [...new Set(D.worktrees.map((w) => w.tool))].sort();
const onDisk = D.worktrees.filter((w) => w.folderExists);

console.log(`## Totals\n`);
console.log(`- Scan root: depth ${D.depth}; main repos found: ${D.repos.length}; repos with at least one linked worktree: ${new Set(D.worktrees.filter((w) => w.registered).map((w) => w.repo)).size}`);
console.log(`- Worktree folders on disk: ${onDisk.length}; total ${GB(sum(onDisk, (w) => w.bytes))} GB logical, ${GB(sum(onDisk, (w) => w.size?.alloc))} GB allocated; ${sum(onDisk, (w) => w.size?.files)} files`);
console.log(`- Hard-linked files: ${GB(sum(onDisk, (w) => w.size?.hardlinkBytes))} GB counted naively, ${GB(D.timing.hardlinkUniqueBytes || 0)} GB unique\n`);

console.log(`## By tool\n`);
table(['Tool', 'Worktree folders', 'GB', 'GB excl. hard links', 'GB in heavy folders', 'Median GB', 'Largest GB'], [...tools, 'ALL'].map((tl) => {
  const ws = onDisk.filter((w) => tl === 'ALL' || w.tool === tl); const s = ws.map((w) => w.bytes).sort((a, b) => a - b);
  return [tl, ws.length, GB(sum(ws, (w) => w.bytes)), GB(sum(ws, (w) => w.exclusive)), GB(sum(ws, (w) => w.heavyBytes)), GB(s[s.length >> 1] || 0), GB(s[s.length - 1] || 0)];
}));

console.log(`## By tier and tool (count / GB)\n`);
table(['Tier', ...tools, 'All'], TIERS.map(([k, label]) => {
  const cell = (ws) => `${ws.length} / ${GB(sum(ws, (w) => w.bytes))}`;
  return [label, ...tools.map((tl) => cell(D.worktrees.filter((w) => w.tier === k && w.tool === tl))), cell(D.worktrees.filter((w) => w.tier === k))];
}));

console.log(`## Same tiers with the recency rule switched off (count / GB)
`);
table(['Tier', ...tools, 'All'], TIERS.filter(([k]) => k !== 'M').map(([k, label]) => {
  const cell = (ws) => `${ws.length} / ${GB(sum(ws, (w) => w.bytes))}`;
  return [k === 'L' ? 'L locked' : label, ...tools.map((tl) => cell(D.worktrees.filter((w) => w.state === k && w.tool === tl))), cell(D.worktrees.filter((w) => w.state === k))];
}));

console.log(`## How the "active" threshold moves the numbers (registered worktrees)
`);
{
  const regs = D.worktrees.filter((w) => w.kind === 'worktree');
  const hrs = (ms) => (ms ? (scanned - ms) / 36e5 : Infinity);
  table(['Touched within', 'Any signal', 'GB', 'Newest non-heavy file', 'Worktree index/HEAD/reflog', 'HEAD commit date'], [1, 6, 24, 72, 168, 720].map((h) => {
    const any = regs.filter((w) => w.ageDays !== null && w.ageDays * 24 < h);
    return [h + ' h', any.length, GB(sum(any, (w) => w.bytes)), regs.filter((w) => hrs(w.size?.maxMtimeMs) < h).length, regs.filter((w) => hrs(w.adminMtimeMs) < h).length, regs.filter((w) => hrs((w.headDateUnix || 0) * 1000) < h).length];
  }));
}

console.log(`## Orphan folders
`);
{
  const os_ = D.worktrees.filter((w) => w.tier === 'O');
  table(['Tool', 'Orphans', 'Empty (0 files)', 'Marker file only (1 file)', 'With leftover content', 'GB', 'GB in heavy folders'], tools.map((tl) => {
    const ws = os_.filter((w) => w.tool === tl);
    return [tl, ws.length, ws.filter((w) => w.size?.files === 0).length, ws.filter((w) => w.size?.files === 1).length, ws.filter((w) => w.size?.files > 1).length, GB(sum(ws, (w) => w.bytes)), GB(sum(ws, (w) => w.heavyBytes))];
  }).filter((r) => r[1] > 0));
}

console.log(`## Heavy folders per tier (GB that deleting only regenerable folders would free)\n`);
table(['Tier', 'Worktrees', 'Total GB', 'node_modules GB', 'All heavy GB', 'Heavy and git-ignored GB', 'Rest (source etc.) GB'], [...TIERS.map((x) => x[0]), 'ALL'].map((k) => {
  const ws = D.worktrees.filter((w) => (k === 'ALL' || w.tier === k) && w.folderExists);
  const nm = sum(ws, (w) => sum((w.size?.heavy || []).filter((h) => h.name === 'node_modules'), (h) => h.bytes));
  return [k, ws.length, GB(sum(ws, (w) => w.bytes)), GB(nm), GB(sum(ws, (w) => w.heavyBytes)), GB(sum(ws, (w) => w.heavyIgnoredBytes)), GB(sum(ws, (w) => w.bytes - w.heavyBytes))];
}));

console.log(`## Heavy folders by name\n`);
const byName = new Map();
for (const w of onDisk) for (const h of w.size?.heavy || []) {
  const e = byName.get(h.name) || { n: 0, bytes: 0, files: 0, ign: 0, wts: new Set() };
  e.n++; e.bytes += h.bytes; e.files += h.files; if (h.ignored) e.ign += h.bytes; e.wts.add(w.path); byName.set(h.name, e);
}
table(['Folder', 'Occurrences', 'Worktrees', 'GB', 'Git-ignored GB', 'Files'], [...byName].sort((a, b) => b[1].bytes - a[1].bytes).filter(([, e]) => e.bytes > 50 * 2 ** 20)
  .map(([n, e]) => ['`' + n + '`', e.n, e.wts.size, GB(e.bytes), GB(e.ign), e.files]));

console.log(`## Worktree state (registered worktrees with a folder)\n`);
const reg = D.worktrees.filter((w) => w.kind === 'worktree');
const cnt = (f) => reg.filter(f).length;
table(['Measure', 'Count', 'GB'], [
  ['Registered worktrees', reg.length, GB(sum(reg, (w) => w.bytes))],
  ['Locked', cnt((w) => w.locked), GB(sum(reg.filter((w) => w.locked), (w) => w.bytes))],
  ['Detached HEAD', cnt((w) => w.detached), GB(sum(reg.filter((w) => w.detached), (w) => w.bytes))],
  ['Dirty (tracked changes)', cnt((w) => w.status?.tracked > 0), GB(sum(reg.filter((w) => w.status?.tracked > 0), (w) => w.bytes))],
  ['Untracked only', cnt((w) => w.status && !w.status.tracked && w.status.untracked > 0), GB(sum(reg.filter((w) => w.status && !w.status.tracked && w.status.untracked > 0), (w) => w.bytes))],
  ['Clean (no tracked, no untracked)', cnt((w) => w.status && !w.status.tracked && !w.status.untracked), GB(sum(reg.filter((w) => w.status && !w.status.tracked && !w.status.untracked), (w) => w.bytes))],
  ['Clean but has ignored non-regenerable files', cnt((w) => w.status && !w.status.tracked && !w.status.untracked && w.status.ignoredOther > 0), ''],
  ['Status failed or timed out', cnt((w) => !w.status), ''],
  ['HEAD merged: by ancestry', cnt((w) => w.merge?.ancestor), GB(sum(reg.filter((w) => w.merge?.ancestor), (w) => w.bytes))],
  ['HEAD merged: only by `git cherry`', cnt((w) => !w.merge?.ancestor && w.merge?.cherry), ''],
  ['HEAD merged: only by squash patch-id', cnt((w) => !w.merge?.ancestor && !w.merge?.cherry && w.merge?.squash), ''],
  ['HEAD merged: only by content-equal', cnt((w) => !w.merge?.ancestor && !w.merge?.cherry && !w.merge?.squash && w.merge?.contentEqual), ''],
  ['HEAD not merged', cnt((w) => !w.merged), GB(sum(reg.filter((w) => !w.merged), (w) => w.bytes))],
  ['HEAD not merged, but every commit is on a remote', cnt((w) => !w.merged && w.merge?.unpushed === 0), ''],
  ['HEAD not merged, has local-only commits', cnt((w) => !w.merged && w.merge?.unpushed > 0), ''],
  ['Repo has no default branch or no remote refs', cnt((w) => w.merge?.noDefault || w.merge?.unpushed === null), ''],
]);

console.log(`## Other kinds\n`);
const kinds = new Map(); for (const w of D.worktrees) { const e = kinds.get(w.kind) || { n: 0, b: 0 }; e.n++; e.b += w.bytes; kinds.set(w.kind, e); }
table(['Kind', 'Count', 'GB'], [...kinds].map(([k, e]) => [k, e.n, GB(e.b)]));

console.log(`## Age since last activity (folders on disk)\n`);
const buckets = [['< 1 day', 0, 1], ['1-7 days', 1, 7], ['7-30 days', 7, 30], ['30-90 days', 30, 90], ['> 90 days', 90, Infinity]];
table(['Age', 'Worktrees', 'GB', ...tools], buckets.map(([l, a, b]) => {
  const ws = onDisk.filter((w) => w.ageDays !== null && w.ageDays >= a && w.ageDays < b);
  return [l, ws.length, GB(sum(ws, (w) => w.bytes)), ...tools.map((tl) => ws.filter((w) => w.tool === tl).length)];
}));

console.log(`## Concentration (anonymized)\n`);
const byRepo = new Map(); for (const w of onDisk) { if (!w.repo) continue; const k = w.repo; const e = byRepo.get(k) || { n: 0, b: 0, tools: new Set() }; e.n++; e.b += w.bytes; e.tools.add(w.tool); byRepo.set(k, e); }
const top = [...byRepo.values()].sort((a, b) => b.b - a.b);
table(['Repo', 'Worktrees', 'GB', 'Tools'], top.slice(0, 10).map((e, i) => ['repo-' + String.fromCharCode(65 + i), e.n, GB(e.b), [...e.tools].join(', ')]));
const big = [...onDisk].sort((a, b) => b.bytes - a.bytes).slice(0, 10);
table(['Largest worktrees', 'Tool', 'Tier', 'GB', 'Heavy GB', 'Files', 'Age days', 'Sizing ms'], big.map((w, i) => ['wt-' + (i + 1), w.tool, w.tier, GB(w.bytes), GB(w.heavyBytes), w.size?.files, w.ageDays?.toFixed(0), w.size?.ms]));

console.log(`## Branches (local, across ${D.repos.length} main repos)\n`);
const br = D.repos.flatMap((r) => r.branches.map((b) => ({ ...b, hasRemote: r.hasRemoteRefs })));
const nonDef = br.filter((b) => !b.isDefault);
const pm = (b) => !b.ancestor && (b.cherry || b.squash || b.contentEqual);
const prefixes = ['t3/', 't3code/', 'claude/', 'codex/', 'cursor/', 'worktree-', 'archive/', 'other'];
table(['Prefix', 'Branches', 'Merged (ancestry)', 'Patch-merged (cherry/squash/content)', 'Unmerged', 'Upstream gone', 'No upstream', 'Local-only commits', 'In a linked worktree', 'Safe to delete*'],
  [...prefixes, 'ALL non-default'].map((p) => {
    const bs = nonDef.filter((b) => p.startsWith('ALL') || b.prefix === p);
    return [p.startsWith('ALL') ? p : '`' + p + '`', bs.length, bs.filter((b) => b.ancestor).length, bs.filter(pm).length, bs.filter((b) => !b.ancestor && !pm(b)).length,
      bs.filter((b) => b.upstreamGone).length, bs.filter((b) => !b.upstream).length, bs.filter((b) => b.unpushed > 0).length,
      bs.filter((b) => b.checkedOut === 'linked').length, bs.filter((b) => (b.ancestor || pm(b)) && !b.checkedOut).length];
  }).filter((r) => r[1] > 0));
console.log(`\\* Safe to delete = merged by ancestry or patch-equivalence and not checked out anywhere.\n`);
console.log(`- Default branches: ${br.filter((b) => b.isDefault).length}; default branches with local-only commits: ${br.filter((b) => b.isDefault && b.unpushed > 0).length}`);
console.log(`- Repos without any remote-tracking refs: ${D.repos.filter((r) => !r.hasRemoteRefs).length}; repos where the default branch was guessed (no origin/HEAD): ${D.repos.filter((r) => r.defaultFrom === 'guess').length}; repos with errors: ${D.repos.filter((r) => r.errors.length).length}`);
const perRepo = D.repos.map((r) => r.branches.length).sort((a, b) => b - a);
console.log(`- Branches per repo: max ${perRepo[0]}, median ${perRepo[perRepo.length >> 1]}; repos with more than 10 branches: ${perRepo.filter((n) => n > 10).length}`);
console.log(`- Unmerged branches where the checks were skipped (too far diverged): ${nonDef.filter((b) => b.skipped).length}\n`);

console.log(`## Timing\n`);
const T = D.timing;
table(['Phase', 'Time', 'Notes'], [
  ['Discovery (walk to depth ' + D.depth + ')', T.discoveryMs + ' ms', T.discoveryDirs + ' directories read'],
  ['Per-repo git metadata (worktree list, refs, merge checks)', (T.repoGitMs / 1000).toFixed(1) + ' s', D.repos.length + ' repos'],
  ['Sizing (stat walk)', (T.sizingMs / 1000).toFixed(1) + ' s', `${T.sizedFiles} files, ${T.sizedDirs} dirs, ${Math.round(T.sizedFiles / (T.sizingMs / 1000))} files/s`],
  ['Worktree status + check-ignore', (T.statusMs / 1000).toFixed(1) + ' s', reg.length + ' worktrees'],
  ['git processes spawned', T.git.calls, `${(T.git.totalMs / 1000).toFixed(0)} s summed, ${T.git.timeouts} timeouts`],
]);
if (T.git.bySub) table(['git subcommand', 'Calls', 'Summed s', 'Mean ms'], Object.entries(T.git.bySub).sort((a, b) => b[1].ms - a[1].ms).map(([k, v]) => ['`' + k + '`', v.calls, (v.ms / 1000).toFixed(1), Math.round(v.ms / v.calls)]));
const rm = D.repos.map((r) => r.ms || 0).sort((a, b) => a - b);
console.log(`- git metadata per repo: median ${rm[rm.length >> 1]} ms, p90 ${rm[Math.floor(rm.length * 0.9)]} ms, max ${rm[rm.length - 1]} ms; the 3 slowest repos take ${Math.round(rm.slice(-3).reduce((a, b) => a + b, 0) / 1000)} s`);
const sm = reg.map((w) => w.statusMs || 0).sort((a, b) => a - b);
console.log(`- git status per worktree: median ${sm[sm.length >> 1]} ms, p90 ${sm[Math.floor(sm.length * 0.9)]} ms, max ${sm[sm.length - 1]} ms`);
const zm = onDisk.map((w) => w.size?.ms || 0).sort((a, b) => a - b);
console.log(`- sizing per worktree: median ${zm[zm.length >> 1]} ms, p90 ${zm[Math.floor(zm.length * 0.9)]} ms, max ${zm[zm.length - 1]} ms`);
console.log(`- symlinks/junctions skipped: ${sum(onDisk, (w) => w.size?.links)}; stat errors: ${sum(onDisk, (w) => w.size?.errors)}`);
