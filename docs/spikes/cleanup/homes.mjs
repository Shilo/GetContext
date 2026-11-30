#!/usr/bin/env node
// READ-ONLY: sizes the top-level children of the agent tools' home folders (~/.t3, ~/.codex, ~/.claude, ...)
// to show what else, besides worktrees, those tools keep on disk. Only names, sizes and counts are read:
// no file is opened. Symlinks and junctions are not followed.
//
// Usage: node homes.mjs [minMB=50] [folder ...]

process.env.UV_THREADPOOL_SIZE ||= '16';
import { promises as fsp } from 'node:fs';
import path from 'node:path';
import os from 'node:os';

const minMB = Number(process.argv[2] || 50);
const homes = process.argv.length > 3 ? process.argv.slice(3) : ['.t3', '.codex', '.claude', '.cursor', '.gemini'].map((d) => path.join(os.homedir(), d));

async function size(root) {
  const acc = { bytes: 0, files: 0 }; const queue = [root]; let active = 0;
  await new Promise((resolve) => {
    const pump = () => {
      if (!queue.length && !active) return resolve();
      while (active < 16 && queue.length) {
        const dir = queue.pop(); active++;
        (async () => {
          let ents; try { ents = await fsp.readdir(dir, { withFileTypes: true }); } catch { return; }
          const files = [];
          for (const e of ents) {
            if (e.isSymbolicLink()) continue;
            if (e.isDirectory()) queue.push(path.join(dir, e.name)); else if (e.isFile()) files.push(e.name);
          }
          for (let i = 0; i < files.length; i += 64) await Promise.all(files.slice(i, i + 64).map(async (n) => {
            try { const st = await fsp.lstat(path.join(dir, n)); acc.bytes += st.size; acc.files++; } catch {}
          }));
        })().finally(() => { active--; pump(); });
      }
    };
    pump();
  });
  return acc;
}

for (const home of homes) {
  let ents; try { ents = await fsp.readdir(home, { withFileTypes: true }); } catch { continue; }
  const t0 = performance.now(); const rows = []; let loose = 0;
  for (const e of ents) {
    if (e.isSymbolicLink()) continue;
    if (e.isDirectory()) rows.push({ name: e.name, ...(await size(path.join(home, e.name))) });
    else if (e.isFile()) { try { loose += (await fsp.lstat(path.join(home, e.name))).size; } catch {} }
  }
  rows.push({ name: '(files at top level)', bytes: loose, files: 0 });
  const total = rows.reduce((s, r) => s + r.bytes, 0);
  console.log(`\n${home}: ${(total / 2 ** 30).toFixed(2)} GB, ${Math.round(performance.now() - t0)} ms`);
  for (const r of rows.sort((a, b) => b.bytes - a.bytes)) if (r.bytes >= minMB * 2 ** 20) console.log(`  ${(r.bytes / 2 ** 30).toFixed(2).padStart(7)} GB  ${String(r.files).padStart(8)} files  ${r.name}`);
}
