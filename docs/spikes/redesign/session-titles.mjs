// Read-only: can a checkout be labelled with the title of the agent session that made it?
//   node session-titles.mjs <raw-output.json from scan.mjs>
// Reads only folder, title and name fields from the tools' local state, and prints counts and lengths.
// It prints no title, path or prompt text. These stores are internal to each tool and can change shape.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { homedir } from 'node:os';

const FILE = process.argv[2];
if (!FILE) { console.error('usage: node session-titles.mjs <raw-output.json>'); process.exit(2); }
const raw = JSON.parse(readFileSync(FILE, 'utf8'));
const checkouts = Array.isArray(raw) ? raw : raw.checkouts;
const norm = (p) => (p || '').replace(/^\\\\\?\\/, '').replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
const linked = new Set(checkouts.filter((c) => !c.main).map((c) => norm(c.path)));
const median = (list) => list.sort((a, b) => a - b)[list.length >> 1] ?? null;
const home = homedir();
const out = {};

// Claude Code: one small file per live session.
try {
  const dir = join(home, '.claude', 'sessions');
  let files = 0, named = 0, inLinked = 0;
  for (const name of readdirSync(dir).filter((f) => f.endsWith('.json'))) {
    try { const j = JSON.parse(readFileSync(join(dir, name), 'utf8')); files++; if (j.name || j.title) named++; if (linked.has(norm(j.cwd))) inLinked++; } catch { /* skip unreadable */ }
  }
  out.claude = { liveSessionFiles: files, withName: named, inLinkedCheckouts: inLinked };
} catch { out.claude = 'not found'; }

const { DatabaseSync } = await import('node:sqlite');

// Codex: the threads table. "title" is the prompt; "name" is a short label that is often empty.
try {
  const db = new DatabaseSync(join(home, '.codex', 'state_5.sqlite'), { readOnly: true });
  const rows = db.prepare("select cwd, length(title) tl, length(name) nl, name is not null and name <> '' hasName, originator from threads").all();
  const mine = rows.filter((r) => linked.has(norm(r.cwd)));
  out.codex = {
    threads: rows.length, inLinkedCheckouts: mine.length, withShortName: mine.filter((r) => r.hasName).length,
    nameLengthMedian: median(mine.filter((r) => r.hasName).map((r) => r.nl)), titleLengthMedian: median(mine.map((r) => r.tl)),
    titleUnder80: mine.filter((r) => r.tl <= 80).length, originators: [...new Set(mine.map((r) => r.originator))].slice(0, 8),
  };
  db.close();
} catch (error) { out.codex = `not readable: ${String(error).slice(0, 120)}`; }

// T3 Code: an internal database. The supported route is `t3 thread list --json`.
try {
  const db = new DatabaseSync(join(home, '.t3', 'userdata', 'statev2.sqlite'), { readOnly: true });
  const rows = db.prepare('select worktree_path p, length(title) tl from projection_threads where worktree_path is not null').all();
  const t3 = checkouts.filter((c) => c.tool === 't3');
  const byPath = new Set(rows.map((r) => norm(r.p)));
  out.t3 = { threadsWithWorktreePath: rows.length, t3Checkouts: t3.length, matched: t3.filter((c) => byPath.has(norm(c.path))).length, titleLengthMedian: median(rows.map((r) => r.tl)) };
  db.close();
} catch (error) { out.t3 = `not readable: ${String(error).slice(0, 120)}`; }

console.log(JSON.stringify(out, null, 1));
