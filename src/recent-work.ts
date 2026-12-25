import { formatNumber, t, getLocale } from 'whisper-i18n/svelte';
import { intl } from 'whisper-i18n';
import { repoPathQualifier, distinctSuffix } from './checkouts';
import type { AgentTool, Checkout, Repository } from './client';

/** Work that last changed longer ago than this leaves Recent work. */
export const RECENT_WORK_DAYS = 3;
/** Rows shown for one repository before "+N more". */
export const REPOSITORY_ROW_LIMIT = 5;

const DAY = 1440;

/** What the app read for one checkout. Times are seconds since the Unix epoch. */
export interface WorkSummary {
  checkoutId: string;
  branch: string | null;
  head: string | null;
  toReview: number;
  revised?: number;
  noteCount?: number;
  uncommitted: number;
  firstUncommitted: string | null;
  subject: string | null;
  lastChanged: number | null;
  /** Commits on this branch that no remote has, when the core counts them. */
  unpushed?: number;
  /** When the folder was read, in milliseconds since the Unix epoch. */
  readAt?: number;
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
  branchless: boolean;
  letter: ToolLetter;
  tool: AgentTool | null;
  when: string;
  detail: string;
  revised: number;
  noteCount: number;
  draft?: boolean;
  path: string;
  main: boolean;
  toReview: number;
  uncommitted: number;
  /** Commits no remote has yet. */
  unpushed: number;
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
  /** Work past the row limit, behind "+N more". */
  more: WorkRow[];
  /** Original order, unaffected by the display cap. */
  matches: WorkRow[];
}

export interface RecentWork {
  groups: WorkGroup[];
  /** Recent folders with nothing left to review, whose commits no remote has. */
  toPush: WorkRow[];
  /** All folders with local edits, independent of age or review marks. */
  uncommitted: WorkGroup[];
  dirtyCount: number;
  currentId?: string;
  /** Every checkout that counts as recent work, including rows past the limit. */
  count: number;
  /** A row for every available checkout, listed or not. */
  all: ReadonlyMap<string, WorkRow>;
  /** Folders whose work is not known, so the counts may still grow. */
  unknown: number;
}

const letters: Partial<Record<AgentTool, ToolLetter>> = { t3: 'T', claude: 'C', codex: 'X' };

export function toolLetter(tool: AgentTool | null): ToolLetter {
  return (tool && letters[tool]) || '';
}

/** "12 min", "3 h", "yesterday", "2 days": how long ago, without "ago". */
export function ago(minutes: number): string {
  const m = Math.max(0, Math.floor(minutes));
  if (m < 3) return t('work.ago.now');
  if (m < 60) return t('work.ago.minutes', { count: m });
  if (m < DAY) return t('work.ago.hours', { count: Math.round(m / 60) });
  if (m < 2 * DAY) return t('work.ago.yesterday');
  if (m < 14 * DAY) return t('work.ago.days', { count: Math.round(m / DAY) });
  if (m < 60 * DAY) return t('work.ago.weeks', { count: Math.round(m / (7 * DAY)) });
  return t('work.ago.months', { count: Math.round(m / (30 * DAY)) });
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
    const file = baseName(summary.firstUncommitted);
    return others > 0 ? t('work.fileAndMore', { file, count: others }) : file;
  }
  if (summary?.subject) return summary.subject;
  const head = summary?.head ?? checkout.head;
  return head ? t('work.noBranchHead', { head: head.slice(0, 7) }) : t('checkouts.noCommits');
}

function detailOf(summary: WorkSummary | undefined): string {
  const parts: string[] = [];
  if (summary?.toReview) parts.push(t('work.toReviewCount', { count: summary.toReview }));
  if (summary?.uncommitted) parts.push(t('work.uncommittedCount', { count: summary.uncommitted }));
  if (summary?.unpushed) parts.push(t('work.unpushedCount', { count: summary.unpushed, n: formatNumber(summary.unpushed) }));
  if (summary && !parts.length) parts.push(t('work.nothingToReview'));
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
      detail: detailOf(summary),
      revised: summary?.revised ?? 0,
      noteCount: summary?.noteCount ?? 0,
      branchless: !currentBranch(checkout, summary),
      path: checkout.path,
      main: checkout.main,
      toReview: summary?.toReview ?? 0,
      uncommitted: summary?.uncommitted ?? 0,
      unpushed: summary?.unpushed ?? 0,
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
 * inside the window, grouped by repository, and apart from them the work that
 * was reviewed but not pushed. `keptId` stays listed after its last file is
 * reviewed, until the reader opens another checkout. `now` is in milliseconds.
 */
export function recentWork(
  repositories: readonly Repository[],
  summaries: ReadonlyMap<string, WorkSummary>,
  now: number,
  currentId?: string,
  notes?: ReadonlyMap<string, readonly unknown[]>,
  drafts?: ReadonlyMap<string, { text: string }>,
  keptId?: string,
): RecentWork {
  const shown = repositories.filter((repository) => !repository.hidden);
  const groups: WorkGroup[] = [];
  const toPush: WorkRow[] = [];
  const uncommitted: WorkGroup[] = [];
  let dirtyCount = 0;
  const all = new Map<string, WorkRow>();
  let count = 0;

  for (const repository of shown) {
    const qualifier = repoPathQualifier(repository, shown) ?? '';
    const usable = new Set(repository.checkouts
      .filter((checkout) => repository.available && checkout.available).map((checkout) => checkout.id));
    const label = qualifier ? t('work.repositoryIn', { name: repository.name, folder: qualifier }) : repository.name;
    const rows = rowsOf(repository, label, summaries, now).filter((row) => usable.has(row.id));
    for (const row of rows) {
      // Live edits take precedence over a summary already in flight.
      row.draft = Boolean(drafts?.get(row.id)?.text.trim());
      row.noteCount = notes?.get(row.id)?.length ?? row.noteCount;
      all.set(row.id, row);
    }
    const listed = rows.filter((row) => row.id === keptId || (row.toReview > 0 && withinWindow(row, now))).sort(newestFirst);
    toPush.push(...rows.filter((row) => row.unpushed > 0 && !row.toReview && row.id !== keptId && withinWindow(row, now)));
    const mainCheckout = repository.checkouts.find((checkout) => checkout.main && usable.has(checkout.id));
    count += listed.filter((row) => row.toReview > 0).length;
    const dirty = rows.filter((row) => row.uncommitted > 0).sort(newestFirst);
    dirtyCount += dirty.length;

    function addGroup(groups: WorkGroup[], matches: WorkRow[]) {
      if (!matches.length) return;
      const listed = matches.slice(0, REPOSITORY_ROW_LIMIT);
      const current = matches.find((row) => row.id === currentId);
      if (current && !listed.includes(current)) listed.push(current);
      groups.push({
        id: repository.id, name: repository.name, qualifier, path: repository.path,
        main: mainCheckout && {
          id: mainCheckout.id,
          label: currentBranch(mainCheckout, summaries.get(mainCheckout.id)) ?? workName(mainCheckout, summaries.get(mainCheckout.id)),
        },
        rows: listed, matches,
        more: matches.slice(REPOSITORY_ROW_LIMIT).filter((row) => row !== current),
      });
    }
    addGroup(groups, listed);
    addGroup(uncommitted, dirty);
  }

  const byName = intl('Collator', undefined, getLocale()).compare;
  const newest = (a: WorkGroup, b: WorkGroup) => newestFirst(a.rows[0], b.rows[0]) || byName(a.name, b.name);
  groups.sort(newest);
  uncommitted.sort(newest);
  toPush.sort(newestFirst);
  const unknown = [...all.keys()].filter((id) => !summaries.has(id)).length;
  return { groups, toPush, uncommitted, dirtyCount, count, all, unknown, currentId };
}

/** Preserve relative order while interacting, without freezing membership or counts. */
export function holdOrder(shown: RecentWork, latest: RecentWork): RecentWork {
  function stable<T extends { id: string }>(before: T[], after: T[]): T[] {
    const order = new Map(before.map((item, i) => [item.id, i]));
    return [...after].sort((a, b) => (order.get(a.id) ?? before.length) - (order.get(b.id) ?? before.length));
  }
  function refresh(before: WorkGroup[], after: WorkGroup[]) {
    const previous = new Map(before.map(group => [group.id, group]));
    return stable(before, after).map(group => {
      const old = previous.get(group.id);
      if (!old) return group;
      const matches = stable([...old.rows, ...old.more], group.matches);
      const rows = matches.slice(0, REPOSITORY_ROW_LIMIT);
      const active = matches.find(row => row.id === latest.currentId);
      if (active && !rows.includes(active)) rows.push(active);
      return { ...group, rows, more: matches.filter(row => !rows.includes(row)) };
    });
  }
  return { ...latest, groups: refresh(shown.groups, latest.groups), uncommitted: refresh(shown.uncommitted, latest.uncommitted) };
}

/** The checkouts "Next folder to review" goes through. */
export function workOrder(work: RecentWork, writing?: ReadonlySet<string>): string[] {
  return work.groups.flatMap(group => group.matches.filter(row => row.toReview > 0 && !writing?.has(row.id)).map(row => row.id));
}

/** The native bridge accepts at most 500 IDs and has a time limit per call. */
export async function readWorkBatches(
  ids: string[], read: (ids: string[], update: (row: WorkSummary) => void) => Promise<boolean>,
  update: (row: WorkSummary) => void, stopped: () => boolean,
): Promise<string[]> {
  const missing = new Set(ids);
  async function pass(input: string[], size: number) {
    for (let i = 0; i < input.length && !stopped(); i += size) {
      const batch = input.slice(i, i + size);
      try {
        await read(batch, row => {
          if (!stopped() && missing.delete(row.checkoutId)) update(row);
        });
      } catch {
        // Keep partial updates. A bounded retry below covers missing IDs.
      }
    }
  }
  await pass(ids, 100);
  if (missing.size) await pass([...missing], 25);
  return [...missing];
}
