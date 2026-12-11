import { repoPathQualifier, distinctSuffix } from './checkouts';
import type { AgentTool, Checkout, Repository } from './client';

/** Work that last changed longer ago than this leaves Recent work. */
export const RECENT_WORK_DAYS = 3;
/** Rows shown for one repository before "+N more with changes". */
export const REPOSITORY_ROW_LIMIT = 5;

const DAY = 1440;

/** What the app read for one checkout. Times are seconds since the Unix epoch. */
export interface WorkSummary {
  checkoutId: string;
  branch: string | null;
  head: string | null;
  toReview: number;
  uncommitted: number;
  firstUncommitted: string | null;
  subject: string | null;
  lastChanged: number | null;
}

export type ToolLetter = 'T' | 'C' | 'X' | '';

export interface WorkRow {
  id: string;
  repositoryId: string;
  /** The repository as text, for a row shown outside its group. */
  repository: string;
  name: string;
  /** The folder, shown only when two rows of a repository would read the same. */
  folder: string;
  letter: ToolLetter;
  tool: AgentTool | null;
  when: string;
  detail: string;
  path: string;
  main: boolean;
  toReview: number;
  uncommitted: number;
  lastChanged: number | null;
}

export interface WorkGroup {
  id: string;
  name: string;
  /** The parent folder, shown only when two repositories share a name. */
  qualifier: string;
  path: string;
  /** The repository's main folder, opened by its heading. */
  main?: { id: string; label: string };
  rows: WorkRow[];
  /** Work past the row limit, behind "+N more with changes". */
  more: WorkRow[];
}

export interface QuietRepository {
  id: string;
  name: string;
  qualifier: string;
  path: string;
  checkoutId?: string;
  when: string;
  available: boolean;
}

export interface RecentWork {
  groups: WorkGroup[];
  /** Uncommitted work that last changed before the window. */
  older: WorkRow[];
  /** Repositories with nothing in the list above. */
  quiet: QuietRepository[];
  /** Every checkout that counts as recent work, including rows past the limit. */
  count: number;
  /** A row for every available checkout, listed or not. */
  all: ReadonlyMap<string, WorkRow>;
}

const letters: Partial<Record<AgentTool, ToolLetter>> = { t3: 'T', claude: 'C', codex: 'X' };

export function toolLetter(tool: AgentTool | null): ToolLetter {
  return (tool && letters[tool]) || '';
}

/** "12 min", "3 h", "yesterday", "2 days": how long ago, without "ago". */
export function ago(minutes: number): string {
  const m = Math.max(0, Math.floor(minutes));
  if (m < 3) return 'now';
  if (m < 60) return `${m} min`;
  if (m < DAY) return `${Math.round(m / 60)} h`;
  if (m < 2 * DAY) return 'yesterday';
  if (m < 14 * DAY) return `${Math.round(m / DAY)} days`;
  if (m < 60 * DAY) return `${Math.round(m / (7 * DAY))} weeks`;
  return `${Math.round(m / (30 * DAY))} months`;
}

function baseName(path: string): string {
  return path.slice(path.lastIndexOf('/') + 1);
}

/** The branch a checkout is on now. Its summary is newer than the catalog. */
export function currentBranch(checkout: Checkout, summary: WorkSummary | undefined): string | null {
  return summary ? summary.branch : checkout.branch;
}

/** A branch as the header shows it: the tool's prefix apart from the rest. */
export function splitBranch(branch: string, tool: AgentTool | null): { prefix: string; rest: string } {
  const prefix = tool && branch.startsWith(`${tool}/`) ? `${tool}/` : '';
  return { prefix, rest: branch.slice(prefix.length) };
}

/**
 * What a row is called. The tool's letter already says who made the work, so
 * the branch drops that prefix. A checkout with no branch is named by its work.
 */
export function workName(checkout: Checkout, summary: WorkSummary | undefined): string {
  const branch = currentBranch(checkout, summary);
  if (branch) return splitBranch(branch, checkout.tool).rest;
  if (summary?.firstUncommitted) {
    const others = summary.uncommitted - 1;
    return `${baseName(summary.firstUncommitted)}${others > 0 ? ` and ${others} more` : ''}`;
  }
  if (summary?.subject) return summary.subject;
  const head = summary?.head ?? checkout.head;
  return head ? `No branch · ${head.slice(0, 7)}` : 'No commits';
}

function detailOf(summary: WorkSummary | undefined, branchless: boolean, folder: string): string {
  const parts: string[] = [];
  if (summary?.toReview) parts.push(`${summary.toReview} to review`);
  if (summary?.uncommitted) parts.push(`${summary.uncommitted} uncommitted`);
  if (summary && !parts.length) parts.push('Nothing to review');
  if (branchless) parts.push('no branch');
  if (folder) parts.push(`folder ${folder}`);
  return parts.join(' · ');
}

function whenOf(lastChanged: number | null | undefined, now: number): string {
  return lastChanged == null ? '' : ago((now / 1000 - lastChanged) / 60);
}

function rowsOf(repository: Repository, label: string, summaries: ReadonlyMap<string, WorkSummary>, now: number): WorkRow[] {
  const named = repository.checkouts.map((checkout) => ({
    checkout, summary: summaries.get(checkout.id), name: workName(checkout, summaries.get(checkout.id)),
  }));
  return named.map(({ checkout, summary, name }) => {
    const twins = named.filter((other) => other.checkout.id !== checkout.id && other.name === name);
    const folder = twins.length ? distinctSuffix(checkout.path, twins.map((twin) => twin.checkout.path), 1) : '';
    return {
      id: checkout.id,
      repositoryId: repository.id,
      repository: label,
      name,
      folder,
      letter: toolLetter(checkout.tool),
      tool: checkout.tool,
      when: whenOf(summary?.lastChanged, now),
      detail: detailOf(summary, !currentBranch(checkout, summary), folder),
      path: checkout.path,
      main: checkout.main,
      toReview: summary?.toReview ?? 0,
      uncommitted: summary?.uncommitted ?? 0,
      lastChanged: summary?.lastChanged ?? null,
    };
  });
}

const newestFirst = (a: WorkRow, b: WorkRow) => (b.lastChanged ?? 0) - (a.lastChanged ?? 0);

function withinWindow(row: WorkRow, now: number): boolean {
  return row.lastChanged != null && now / 1000 - row.lastChanged <= RECENT_WORK_DAYS * DAY * 60;
}

/**
 * Recent work: every available checkout with files to review that changed
 * inside the window, grouped by repository. `now` is in milliseconds.
 */
export function recentWork(
  repositories: readonly Repository[],
  summaries: ReadonlyMap<string, WorkSummary>,
  now: number,
  currentId?: string,
): RecentWork {
  const shown = repositories.filter((repository) => !repository.hidden);
  const groups: WorkGroup[] = [];
  const older: WorkRow[] = [];
  const quiet: QuietRepository[] = [];
  const all = new Map<string, WorkRow>();
  let count = 0;

  for (const repository of shown) {
    const qualifier = repoPathQualifier(repository, shown) ?? '';
    const usable = new Set(repository.checkouts
      .filter((checkout) => repository.available && checkout.available).map((checkout) => checkout.id));
    const label = qualifier ? `${repository.name} (in ${qualifier})` : repository.name;
    const rows = rowsOf(repository, label, summaries, now).filter((row) => usable.has(row.id));
    for (const row of rows) all.set(row.id, row);
    const fresh = rows.filter((row) => row.toReview > 0 && withinWindow(row, now)).sort(newestFirst);
    const mainCheckout = repository.checkouts.find((checkout) => checkout.main && usable.has(checkout.id));
    count += fresh.length;
    older.push(...rows.filter((row) => row.uncommitted > 0 && row.lastChanged != null && !withinWindow(row, now)));

    if (!fresh.length) {
      const first = mainCheckout ?? repository.checkouts.find((checkout) => usable.has(checkout.id)) ?? repository.checkouts[0];
      quiet.push({
        id: repository.id, name: repository.name, qualifier, path: repository.path, checkoutId: first?.id,
        when: usable.size ? whenOf(first && summaries.get(first.id)?.lastChanged, now) : '',
        available: usable.size > 0,
      });
      continue;
    }

    const listed = fresh.slice(0, REPOSITORY_ROW_LIMIT);
    let more = fresh.slice(REPOSITORY_ROW_LIMIT);
    // The open checkout stays visible in its repository, without counting as recent work.
    const current = rows.find((row) => row.id === currentId);
    if (current && !listed.includes(current) && !(current.main && !fresh.includes(current))) {
      more = more.filter((row) => row !== current);
      listed.push(current);
    }
    groups.push({
      id: repository.id,
      name: repository.name,
      qualifier,
      path: repository.path,
      main: mainCheckout && {
        id: mainCheckout.id,
        label: currentBranch(mainCheckout, summaries.get(mainCheckout.id)) ?? workName(mainCheckout, summaries.get(mainCheckout.id)),
      },
      rows: listed,
      more,
    });
  }

  const newest = (group: WorkGroup) => Math.max(...[...group.rows, ...group.more].map((row) => row.lastChanged ?? 0));
  groups.sort((a, b) => newest(b) - newest(a) || a.name.localeCompare(b.name));
  older.sort(newestFirst);
  quiet.sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
  return { groups, older, quiet, count, all };
}

/**
 * The list as it was, with what each row says brought up to date. Used while
 * the pointer is over the list: nothing moves, joins or leaves under it.
 */
export function holdOrder(shown: RecentWork, latest: RecentWork): RecentWork {
  const groups = new Map(latest.groups.map((group) => [group.id, group]));
  const refresh = (rows: WorkRow[]) => rows.flatMap((row) => latest.all.get(row.id) ?? []);
  return {
    groups: shown.groups.map((group) => ({
      ...group, main: groups.get(group.id)?.main ?? group.main, rows: refresh(group.rows), more: refresh(group.more),
    })),
    older: refresh(shown.older),
    quiet: shown.quiet,
    count: latest.count,
    all: latest.all,
  };
}

/** The checkouts with work to review, in the order the list shows them. */
export function workOrder(work: RecentWork): string[] {
  return work.groups.flatMap((group) => [...group.rows, ...group.more])
    .filter((row) => row.toReview > 0).map((row) => row.id);
}
