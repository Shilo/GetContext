import type { CommitRow, HistoryPage } from '../review-client';

/** The commits History has loaded so far. */
export interface HistoryList {
  tip: string | null;
  commits: CommitRow[];
  next: number | null;
}

/**
 * The list after the branch moved: new commits on top, and the older ones
 * that were already loaded kept, so the reader stays where they were. Rows
 * that did not change keep their identity. A merge can bring in commits
 * further down, and a rewrite replaces some, so then the list starts over.
 */
export function renewHistory(old: HistoryList | undefined, page: HistoryPage): HistoryList {
  const fresh: HistoryList = { tip: page.tip, commits: page.commits, next: page.next_offset };
  if (!old) return fresh;
  const known = new Map(old.commits.map((commit) => [commit.oid, commit]));
  const commits = page.commits.map((commit) => known.get(commit.oid) ?? commit);
  const added = commits.findIndex((commit) => known.has(commit.oid));
  const above = commits.slice(0, added);
  const follows = added >= 0 && above.every((commit) => commit.parents.length < 2)
    && commits.slice(added).every((commit, index) => commit === old.commits[index]);
  if (!follows || old.commits.length + added <= commits.length) return { ...fresh, commits };
  return { tip: page.tip, commits: [...above, ...old.commits], next: old.next === null ? null : old.next + added };
}

/** The commit to keep showing: the same one, unless it was on the first page and is gone from the branch. */
export function keepSelected(selected: CommitRow | undefined, old: HistoryList | undefined, now: HistoryList): CommitRow | undefined {
  if (!selected) return now.commits[0];
  const same = now.commits.find((commit) => commit.oid === selected.oid);
  if (same) return same;
  const position = old?.commits.findIndex((commit) => commit.oid === selected.oid) ?? -1;
  return position >= 0 && position < now.commits.length ? now.commits[0] : selected;
}

export function olderHistory(list: HistoryList, page: HistoryPage): HistoryList {
  const known = new Set(list.commits.map((commit) => commit.oid));
  return { ...list, commits: [...list.commits, ...page.commits.filter((commit) => !known.has(commit.oid))], next: page.next_offset };
}
