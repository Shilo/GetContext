// Prototype: reads the text that snap.sh writes and turns it into the in-memory
// repositories the live demo's backend already serves. Real Git produced every
// diff and blob ID in the snapshot; this file only parses.
import type { AgentTool } from '../../../src/client';
import { addCheckout, newRepository } from '../../../demo/model';
import type { Commit, DemoCheckout, DemoRepository } from '../../../demo/model';

interface CommitLine { oid: string; at: number; author: string; email: string; subject: string; names: string[] }

interface SnapWorktree {
  path: string;
  head: string;
  branch: string;
  upstream: string | null;
  ahead: number;
  behind: number;
  headCommit: CommitLine | null;
  fork: CommitLine | null;
  commits: CommitLine[];
  committed: string[];
  status: string[];
  changed: number;
  uncommitted: string[];
  untracked: { path: string; lines: string[] }[];
  large: string[];
}

interface SnapRepository { path: string; base: string; worktrees: SnapWorktree[] }

export interface Snapshot { takenAt: number; roots: string[]; repositories: SnapRepository[] }

interface DiffFile { path: string; before: string | null; after: string | null; binary: boolean }

const SECTIONS = new Set([
  'snapshot', 'root', 'repo', 'base', 'worktree', 'branch.oid', 'branch.head', 'branch.upstream', 'branch.ab',
  'commit', 'fork', 'commits', 'committed', 'status', 'changed', 'stale', 'uncommitted', 'untracked', 'large', 'end',
]);

/** snap.sh cuts each diff here. A diff this long lost its last file, and perhaps more. */
const CUT = 400_000;
const whole = (lines: string[]) => lines.reduce((total, line) => total + line.length + 1, 0) < CUT - 2_000;

function commitLine(text: string): CommitLine {
  const [oid, at, author, email, ...subject] = text.split('\t');
  return { oid, at: Number(at), author: author ?? '', email: email ?? '', subject: subject.join('\t'), names: [] };
}

export function parseSnapshot(text: string): Snapshot {
  const snapshot: Snapshot = { takenAt: 0, roots: [], repositories: [] };
  let repository: SnapRepository | undefined;
  let worktree: SnapWorktree | undefined;
  let sink: string[] | undefined;
  let inCommits = false;
  for (const line of text.split('\n')) {
    const marker = line.startsWith('@@@ ') ? line.slice(4).split(' ', 1)[0] : '';
    if (!SECTIONS.has(marker)) {
      if (inCommits) {
        if (line && worktree?.commits.length) worktree.commits.at(-1)!.names.push(line);
      } else sink?.push(line);
      continue;
    }
    const rest = line.slice(4 + marker.length + 1);
    sink = undefined;
    if (marker === 'snapshot') snapshot.takenAt = Number(rest.split(' ')[1]);
    else if (marker === 'root') snapshot.roots.push(rest);
    else if (marker === 'repo') {
      repository = { path: rest, base: '', worktrees: [] };
      snapshot.repositories.push(repository);
      worktree = undefined;
      inCommits = false;
    } else if (marker === 'base' && repository) repository.base = rest;
    else if (marker === 'worktree' && repository) {
      worktree = {
        path: rest, head: '', branch: '', upstream: null, ahead: 0, behind: 0, headCommit: null, fork: null,
        commits: [], committed: [], status: [], changed: 0, uncommitted: [], untracked: [], large: [],
      };
      repository.worktrees.push(worktree);
      inCommits = false;
    } else if (!worktree) continue;
    else if (marker === 'branch.oid') worktree.head = rest;
    else if (marker === 'branch.head') worktree.branch = rest;
    else if (marker === 'branch.upstream') worktree.upstream = rest;
    else if (marker === 'branch.ab') {
      const [ahead, behind] = rest.split(' ');
      worktree.ahead = Number(ahead);
      worktree.behind = -Number(behind);
    } else if (marker === 'commit') {
      if (inCommits) worktree.commits.push(commitLine(rest));
      else worktree.headCommit = commitLine(rest);
    } else if (marker === 'fork') worktree.fork = commitLine(rest);
    else if (marker === 'commits') inCommits = true;
    else {
      inCommits = false;
      if (marker === 'committed') sink = worktree.committed;
      else if (marker === 'status') sink = worktree.status;
      else if (marker === 'changed') worktree.changed = Number(rest);
      else if (marker === 'uncommitted') sink = worktree.uncommitted;
      else if (marker === 'untracked') {
        const entry = { path: rest, lines: [] as string[] };
        worktree.untracked.push(entry);
        sink = entry.lines;
      } else if (marker === 'large') worktree.large.push(rest);
    }
  }
  return snapshot;
}

/** Both sides of every file in a `git diff` that was written with whole files as context. */
export function parseDiff(lines: string[], stripCarriageReturns = false): DiffFile[] {
  const files: DiffFile[] = [];
  let before: string[] = [];
  let after: string[] = [];
  let file: (DiffFile & { hasBefore: boolean; hasAfter: boolean; openBefore: boolean; openAfter: boolean }) | undefined;
  let inHunk = false;
  let last: ' ' | '-' | '+' = ' ';
  const close = () => {
    if (!file) return;
    const join = (parts: string[], open: boolean) => parts.length ? parts.join('\n') + (open ? '' : '\n') : '';
    file.before = file.hasBefore ? join(before, file.openBefore) : null;
    file.after = file.hasAfter ? join(after, file.openAfter) : null;
    files.push({ path: file.path, before: file.before, after: file.after, binary: file.binary });
    file = undefined;
  };
  for (const raw of lines) {
    if (raw.startsWith('diff --git ')) {
      close();
      // Without rename detection both names are the same: "a/<path> b/<path>".
      const names = raw.slice('diff --git '.length);
      const path = names.slice(2, 2 + (names.length - 5) / 2);
      file = { path, before: null, after: null, binary: false, hasBefore: true, hasAfter: true, openBefore: false, openAfter: false };
      before = [];
      after = [];
      inHunk = false;
      continue;
    }
    if (!file) continue;
    if (!inHunk) {
      if (raw.startsWith('new file mode')) file.hasBefore = false;
      else if (raw.startsWith('deleted file mode')) file.hasAfter = false;
      else if (raw.startsWith('Binary files ') || raw.startsWith('GIT binary patch')) file.binary = true;
      else if (raw.startsWith('@@ ')) inHunk = true;
      continue;
    }
    if (raw.startsWith('@@ ')) continue;
    const sign = raw[0];
    const line = stripCarriageReturns && raw.endsWith('\r') ? raw.slice(1, -1) : raw.slice(1);
    if (sign === '\\') {
      if (last !== '+') file.openBefore = true;
      if (last !== '-') file.openAfter = true;
    } else if (sign === '-') {
      before.push(line);
      last = '-';
    } else if (sign === '+') {
      after.push(line);
      last = '+';
    } else {
      before.push(line);
      after.push(line);
      last = ' ';
    }
  }
  close();
  return files;
}

const OMITTED = '(This file’s content was left out of the snapshot: it is binary, a lock file or over 200 kB.)\n';
const OMITTED_BEFORE = '(The previous version was left out of the snapshot.)\n';

const display = (path: string) => /^[a-z]:\//i.test(path) ? path.replaceAll('/', '\\') : path;
const slug = (path: string) => path.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');

function toolOf(path: string): AgentTool | null {
  if (path.includes('/.t3/')) return 't3';
  if (path.includes('/.codex/')) return 'codex';
  if (path.includes('/.claude/')) return 'claude';
  if (path.includes('/.cursor/')) return 'cursor';
  return null;
}

/** The tracked paths `git status --porcelain=v2` lists as changed. */
function statusPaths(lines: string[]): string[] {
  return lines.flatMap((line) => {
    if (line.startsWith('1 ')) return [line.split(' ').slice(8).join(' ')];
    if (line.startsWith('2 ')) return [line.split(' ').slice(9).join(' ').split('\t')[0]];
    return [];
  });
}

export interface Built {
  repositories: DemoRepository[];
  checkouts: DemoCheckout[];
  root: string;
  selected: string;
  counts: { repositories: number; worktrees: number; withWork: number; agentWorktrees: number; files: number };
}

export function toRepositories(snapshot: Snapshot): Built {
  const repositories: DemoRepository[] = [];
  const checkouts: DemoCheckout[] = [];
  const counts = { repositories: 0, worktrees: 0, withWork: 0, agentWorktrees: 0, files: 0 };
  for (const source of snapshot.repositories) {
    if (!source.worktrees.length) continue;
    const repository = newRepository(slug(source.path), source.path.split('/').at(-1) ?? source.path, display(source.path), '');
    repositories.push(repository);
    counts.repositories++;
    const tree = (oid: string) => {
      let files = repository.trees.get(oid);
      if (!files) repository.trees.set(oid, files = new Map());
      return files;
    };
    const stub = (line: CommitLine, parents: string[]): Commit => ({
      oid: line.oid, parents, author: line.author, email: line.email, at: line.at, subject: line.subject,
      message: line.subject, files: {}, excerpts: [],
    });
    const finish: (() => void)[] = [];
    for (const worktree of source.worktrees) {
      const head = worktree.head;
      const fork = worktree.fork?.oid ?? head;
      const committed = parseDiff(worktree.committed);
      const uncommitted = parseDiff(worktree.uncommitted);
      if (!whole(worktree.committed)) committed.pop();
      if (!whole(worktree.uncommitted)) uncommitted.pop();
      const untracked = worktree.untracked.flatMap((entry) => {
        const [parsed] = parseDiff(entry.lines, true);
        return parsed ? [{ ...parsed, path: entry.path }] : [];
      });

      const forkTree = tree(fork);
      const headTree = tree(head);
      const deleted = new Set<string>();
      for (const file of committed) {
        if (file.before !== null) forkTree.set(file.path, file.binary ? OMITTED_BEFORE : file.before);
        if (file.after === null) deleted.add(file.path);
        else headTree.set(file.path, file.binary ? OMITTED : file.after);
      }
      // A committed file the diff left out (a lock file, or past the cut) is still listed.
      const inDiff = new Set(committed.map((file) => file.path));
      for (const name of new Set(worktree.commits.flatMap((line) => line.names))) {
        if (inDiff.has(name)) continue;
        if (!forkTree.has(name)) forkTree.set(name, OMITTED_BEFORE);
        if (!headTree.has(name) || fork === head) headTree.set(name, OMITTED);
      }
      // An uncommitted file's "before" is its content at HEAD.
      for (const file of uncommitted) {
        if (file.before !== null && !headTree.has(file.path)) headTree.set(file.path, file.binary ? OMITTED_BEFORE : file.before);
      }
      // Trees hold only changed files, so a path one worktree learned must not look deleted in another.
      finish.push(() => {
        if (fork === head) return;
        for (const [path, content] of forkTree) if (!headTree.has(path) && !deleted.has(path)) headTree.set(path, content);
        for (const [path, content] of headTree) {
          if (!forkTree.has(path) && !committed.some((file) => file.path === path)) forkTree.set(path, content);
        }
      });

      if (worktree.fork && !repository.commits.has(fork)) repository.commits.set(fork, stub(worktree.fork, []));
      if (worktree.headCommit && !repository.commits.has(head)) repository.commits.set(head, stub(worktree.headCommit, []));
      // Newest first. Each commit carries its files as they are at HEAD, which is what the review page compares.
      worktree.commits.forEach((line, index) => {
        const parent = worktree.commits[index + 1]?.oid ?? fork;
        const commit = stub(line, [parent]);
        for (const name of line.names) commit.files[name] = deleted.has(name) ? null : headTree.get(name) ?? null;
        repository.commits.set(line.oid, commit);
      });

      const working: Record<string, string | null> = {};
      for (const file of uncommitted) working[file.path] = file.binary ? OMITTED : file.after;
      for (const file of untracked) working[file.path] = file.binary ? OMITTED : file.after ?? '';
      for (const path of worktree.large) working[path] = OMITTED;
      // Listed by status but left out of the diff, such as lock files.
      for (const path of statusPaths(worktree.status)) {
        if (path in working) continue;
        working[path] = OMITTED;
        if (!headTree.has(path)) headTree.set(path, OMITTED_BEFORE);
      }

      const main = worktree.path === source.path;
      const checkout = addCheckout(repository, {
        id: slug(worktree.path), path: display(worktree.path), branch: worktree.branch, tool: toolOf(worktree.path), main,
        head, fork, base: main ? null : source.base || null, working,
        untracked: [...untracked.map((file) => file.path), ...worktree.large],
        lastChanged: worktree.changed || worktree.headCommit?.at || snapshot.takenAt,
        upstream: worktree.upstream, ahead: worktree.ahead, behind: worktree.behind,
      });
      checkouts.push(checkout);
      counts.worktrees++;
      if (checkout.checkout.tool) counts.agentWorktrees++;
      const files = Object.keys(working).length + committed.length;
      if (files) counts.withWork++;
      counts.files += files;
    }
    for (const run of finish) run();
  }
  const newest = [...checkouts].sort((a, b) => Number(b.working.size > 0) - Number(a.working.size > 0) || b.lastChanged - a.lastChanged)[0];
  return {
    repositories, checkouts, counts,
    root: display(snapshot.roots[0] ?? 'C:/'),
    selected: newest?.checkout.id ?? '',
  };
}
