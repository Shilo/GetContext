// The demo's in-memory Git: commits, trees, working files and review marks.
// Nothing here touches the disk, the network or storage; a reload starts over.
import type { AgentTool, Checkout } from '../src/client';
import type { GhState } from '../src/next-step-client';
import type { Finding, Step } from '../src/ai-review';
import type { NoteSide } from '../src/notes';
import type { Stash } from '../src/worktree-client';
import type { DemoMerge } from './integrate';

export const NOW = Math.floor(Date.now() / 1000);
export const minutesAgo = (minutes: number) => NOW - Math.round(minutes * 60);
export const hoursAgo = (hours: number) => minutesAgo(hours * 60);
export const daysAgo = (days: number) => minutesAgo(days * 24 * 60);

export const USER = { name: 'Maya Chen', email: 'maya@example.com' };

/** A stable, Git-looking object ID for any text. */
export function oidOf(text: string): string {
  let out = '';
  for (let seed = 0; out.length < 40; seed++) {
    let hash = (0x811c9dc5 ^ Math.imul(seed + 1, 0x9e3779b1)) >>> 0;
    for (let i = 0; i < text.length; i++) {
      hash ^= text.charCodeAt(i);
      hash = Math.imul(hash, 0x01000193);
    }
    out += (hash >>> 0).toString(16).padStart(8, '0');
  }
  return out.slice(0, 40);
}

const blobs = new Map<string, string>();

/** Registers a file version and returns its blob ID, so "only what is new" can read it back. */
export function blob(text: string): string {
  const oid = oidOf(`blob\0${text}`);
  blobs.set(oid, text);
  return oid;
}

export const blobText = (oid: string): string | undefined => blobs.get(oid);

const linesOf = (text: string | null): string[] => {
  if (!text) return [];
  const lines = text.split('\n');
  if (lines.at(-1) === '') lines.pop();
  return lines;
};

/** A unified diff with three lines of context and the function a change is in, as `git diff` writes it. `from` numbers an excerpt's first line. */
export function unifiedDiff(path: string, before: string | null, after: string | null, from = 1): string {
  if (before === after) return '';
  const a = linesOf(before);
  const b = linesOf(after);
  const table = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    }
  }
  const ops: { sign: ' ' | '-' | '+'; text: string; old: number; new: number }[] = [];
  let i = 0;
  let j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      ops.push({ sign: ' ', text: a[i], old: i, new: j });
      i++;
      j++;
    } else if (j >= b.length || (i < a.length && table[i + 1][j] >= table[i][j + 1])) {
      ops.push({ sign: '-', text: a[i], old: i, new: j });
      i++;
    } else {
      ops.push({ sign: '+', text: b[j], old: i, new: j });
      j++;
    }
  }
  const changed = ops.flatMap((op, index) => op.sign === ' ' ? [] : [index]);
  const hunks: [number, number][] = [];
  for (const index of changed) {
    const last = hunks.at(-1);
    if (last && index - last[1] <= 6) last[1] = index;
    else hunks.push([index, index]);
  }
  const offset = from - 1;
  const out = [`diff --git a/${path} b/${path}`];
  if (before === null) out.push('new file mode 100644');
  if (after === null) out.push('deleted file mode 100644');
  out.push(before === null ? '--- /dev/null' : `--- a/${path}`, after === null ? '+++ /dev/null' : `+++ b/${path}`);
  for (const [first, last] of hunks) {
    const start = Math.max(0, first - 3);
    const end = Math.min(ops.length - 1, last + 3);
    const slice = ops.slice(start, end + 1);
    const oldCount = slice.filter((op) => op.sign !== '+').length;
    const newCount = slice.filter((op) => op.sign !== '-').length;
    const oldStart = ops[start].old + (oldCount ? 1 : 0) + offset;
    const newStart = ops[start].new + (newCount ? 1 : 0) + offset;
    const range = (startLine: number, count: number) => count === 1 ? `${startLine}` : `${startLine},${count}`;
    const section = a.slice(0, ops[start].old).findLast((line) => /^[A-Za-z_$]/.test(line));
    out.push(`@@ -${range(oldStart, oldCount)} +${range(newStart, newCount)} @@${section ? ` ${section.slice(0, 80)}` : ''}`);
    for (const op of slice) out.push(`${op.sign}${op.text}`);
  }
  return `${out.join('\n')}\n`;
}

/** The 1-based line of the first line that contains `text`. */
export function lineOf(content: string, text: string): number {
  const index = content.split('\n').findIndex((line) => line.includes(text));
  if (index < 0) throw new Error(`Demo data: “${text}” is not in the file.`);
  return index + 1;
}

export const isGenerated = (path: string) => /(^|\/)(package-lock\.json|pnpm-lock\.yaml|yarn\.lock|Cargo\.lock)$/.test(path);

/** A file's whole new version, or null when the commit deletes it. */
export type Files = Record<string, string | null>;

/** Part of an older commit: enough of the file to show its patch. */
export interface Excerpt {
  path: string;
  /** The excerpt's first line in the file. */
  at: number;
  before: string;
  after: string;
  kind?: 'added' | 'deleted';
}

export interface Commit {
  oid: string;
  parents: string[];
  author: string;
  email: string;
  at: number;
  subject: string;
  message: string;
  /** Whole files, replayed onto the parent's tree. */
  files: Files;
  /** Older history: patches only, never replayed. */
  excerpts: Excerpt[];
}

export interface CommitInput {
  subject: string;
  body?: string;
  author?: { name: string; email: string };
  at: number;
  files?: Files;
  excerpts?: Excerpt[];
}

/** What a coding tool would say about this checkout's unread files. */
export interface AiScript {
  findings: { path: string; find: string; text: string }[];
  walk: Step[];
  /** The commit message for the whole uncommitted set, and a subject per file for smaller selections. */
  commit: string;
  subjects?: Record<string, string>;
  pullRequest: string;
}

export interface NoteSeed { path: string; find: string; side?: NoteSide; text: string }

export interface DemoCheckout {
  checkout: Checkout;
  repository: DemoRepository;
  /** The commit Review compares with, and the base branch's name; null on the main folder. */
  fork: string;
  base: string | null;
  head: string;
  /** Uncommitted files: path to working content, null when deleted. */
  working: Map<string, string | null>;
  untracked: Set<string>;
  /** Path to the versions the reader marked reviewed, oldest first. */
  marks: Map<string, string[]>;
  upstream: string | null;
  ahead: number;
  behind: number;
  hasRemote: boolean;
  gh: GhState;
  lastChanged: number;
  /** Commits made in the demo, newest last, for Undo and Edit message. */
  made: Commit[];
  /** What a merge put in the folder, as staged changes. */
  staged: Set<string>;
  /** A merge that waits for its conflicts. */
  merge?: DemoMerge;
  ai?: AiScript;
}

/** A branch no folder has checked out, with what a folder needs to show it. */
export type DemoBranch = { name: string } & Pick<DemoCheckout, 'head' | 'fork' | 'base' | 'upstream' | 'ahead' | 'behind' | 'gh' | 'made'>;

export interface DemoRepository {
  id: string;
  name: string;
  path: string;
  rootIds: number[];
  hidden: boolean;
  remote: string;
  commits: Map<string, Commit>;
  trees: Map<string, Map<string, string>>;
  checkouts: DemoCheckout[];
  branches: DemoBranch[];
  remotes: DemoBranch[];
  /** Changes set aside, newest first. */
  stashes: { entry: Stash; working: Map<string, string | null>; untracked: string[] }[];
}

export function createCommit(repository: DemoRepository, parent: string | null, input: CommitInput): Commit {
  const author = input.author ?? USER;
  const message = input.body ? `${input.subject}\n\n${input.body}` : input.subject;
  const commit: Commit = {
    // The age, not the time: sample dates follow the clock, but a visitor sees the same IDs on every visit.
    oid: oidOf(`commit\0${repository.id}\0${parent}\0${message}\0${NOW - input.at}`),
    parents: parent ? [parent] : [],
    author: author.name,
    email: author.email,
    at: input.at,
    subject: input.subject,
    message,
    files: input.files ?? {},
    excerpts: input.excerpts ?? [],
  };
  repository.commits.set(commit.oid, commit);
  return commit;
}

/** The files at a commit. Older history keeps the newest tree it was given. */
export function treeAt(repository: DemoRepository, oid: string | null): Map<string, string> {
  if (!oid) return new Map();
  const cached = repository.trees.get(oid);
  if (cached) return cached;
  const commit = repository.commits.get(oid);
  if (!commit) throw new Error(`Git doesn’t know the commit ${oid.slice(0, 8)}.`);
  const tree = new Map(treeAt(repository, commit.parents[0] ?? null));
  for (const [path, content] of Object.entries(commit.files)) {
    if (content === null) tree.delete(path);
    else tree.set(path, content);
  }
  repository.trees.set(oid, tree);
  return tree;
}

/**
 * Builds a repository's main line, newest commit first. The newest gets the
 * full file tree; older ones carry only their patches.
 */
export function mainLine(repository: DemoRepository, files: Record<string, string>, history: CommitInput[]): string {
  let parent: string | null = null;
  const made: Commit[] = [];
  for (const input of [...history].reverse()) {
    const commit = createCommit(repository, parent, { ...input, files: {} });
    made.push(commit);
    parent = commit.oid;
  }
  const head = made.at(-1)!;
  const tree = new Map(Object.entries(files));
  for (const commit of made) repository.trees.set(commit.oid, tree);
  return head.oid;
}

/** Commits on top of `parent`, oldest first, each with whole files. Returns the new head. */
export function branchLine(repository: DemoRepository, parent: string, commits: CommitInput[]): string {
  let head = parent;
  for (const input of commits) head = createCommit(repository, head, input).oid;
  return head;
}

export interface CheckoutInput {
  id: string;
  path: string;
  branch: string;
  tool: AgentTool | null;
  main?: boolean;
  head: string;
  fork: string;
  base: string | null;
  working?: Files;
  untracked?: string[];
  lastChanged: number;
  upstream?: string | null;
  ahead?: number;
  behind?: number;
  gh?: GhState;
  ai?: AiScript;
}

export function addCheckout(repository: DemoRepository, input: CheckoutInput): DemoCheckout {
  const checkout: DemoCheckout = {
    checkout: {
      id: input.id, path: input.path, branch: input.branch, head: input.head, main: Boolean(input.main),
      locked: false, available: true, tool: input.tool,
    },
    repository,
    fork: input.fork,
    base: input.base,
    head: input.head,
    working: new Map(Object.entries(input.working ?? {})),
    untracked: new Set(input.untracked ?? []),
    marks: new Map(),
    upstream: input.upstream === undefined ? `origin/${input.branch}` : input.upstream,
    ahead: input.ahead ?? 0,
    behind: input.behind ?? 0,
    hasRemote: true,
    gh: input.gh ?? { gh: 'ready', pullRequest: null },
    lastChanged: input.lastChanged,
    made: [],
    staged: new Set(),
    ai: input.ai,
  };
  repository.checkouts.push(checkout);
  return checkout;
}

export function newRepository(id: string, name: string, path: string, remote: string): DemoRepository {
  return { id, name, path, rootIds: [1], hidden: false, remote, commits: new Map(), trees: new Map(), checkouts: [], branches: [], remotes: [], stashes: [] };
}

export function demoBranch(name: string, head: string, fork: string, upstream: string | null = `origin/${name}`): DemoBranch {
  return { name, head, fork, base: 'main', upstream, ahead: 0, behind: 0, gh: { gh: 'ready', pullRequest: null }, made: [] };
}

/** The file as the folder has it now: working edits over the checkout's HEAD. */
export function workingContent(checkout: DemoCheckout, path: string): string | null {
  if (checkout.working.has(path)) return checkout.working.get(path)!;
  return treeAt(checkout.repository, checkout.head).get(path) ?? null;
}

/** The version a review mark speaks for: the file's blob, or its deletion. */
export function versionOf(before: string | null, after: string | null): string {
  return after !== null ? blob(after) : `deleted:${before === null ? '' : blob(before)}`;
}

/** Marks a file reviewed at a version the reader saw earlier. */
export function markReviewed(checkout: DemoCheckout, path: string, content: string | 'current') {
  const before = treeAt(checkout.repository, checkout.fork).get(path) ?? null;
  const version = content === 'current' ? versionOf(before, workingContent(checkout, path)) : blob(content);
  checkout.marks.set(path, [...checkout.marks.get(path) ?? [], version]);
}

export type { Finding };
