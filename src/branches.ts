import type { BranchList, LocalBranch, RemoteBranch } from './branch-client';

/** Rows drawn for each kind. Past this, typing finds the rest faster than scrolling. */
export const ROW_LIMIT = 300;

export interface BranchRows {
  local: LocalBranch[];
  remote: RemoteBranch[];
  /** Matches past the row limit. */
  hidden: number;
  /** Remote branches that wait behind "Show N remote branches". */
  folded: number;
  /** The name a "Create branch" row offers, or undefined when a branch has it already. */
  create: string | undefined;
}

/** What was typed, as a branch name. Spaces are not allowed in one. */
export const nameFrom = (text: string): string => text.trim().replace(/\s+/g, '-');

/** The menu's rows for what was typed: an exact name first, then the newest. */
export function branchRows(list: BranchList, query: string, showRemote: boolean): BranchRows {
  const name = nameFrom(query);
  const wanted = name.toLowerCase();
  const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
  const find = <T extends { name: string }>(branches: T[], full: (branch: T) => string): T[] => {
    if (!wanted) return branches;
    const found = branches.filter((branch) => {
      const text = full(branch).toLowerCase();
      return text.includes(wanted) || terms.every((term) => text.includes(term));
    });
    return found.toSorted((a, b) => Number(b.name.toLowerCase() === wanted) - Number(a.name.toLowerCase() === wanted));
  };
  const local = find(list.local, (branch) => branch.name);
  const remote = find(list.remote, (branch) => `${branch.remote}/${branch.name}`);
  const listed = wanted || showRemote ? remote : [];
  // On Windows two names that differ only in case are the same file.
  const taken = [...list.local, ...list.remote].some((branch) => branch.name.toLowerCase() === wanted);
  return {
    local: local.slice(0, ROW_LIMIT),
    remote: listed.slice(0, ROW_LIMIT),
    hidden: Math.max(0, local.length - ROW_LIMIT) + Math.max(0, listed.length - ROW_LIMIT),
    folded: remote.length - listed.length,
    create: wanted && !taken ? name : undefined,
  };
}

const NAME_LENGTH = 50;

/**
 * A name for work that is on no branch: the newest commit's subject without
 * its "feat(cart):", or else the folder's name. Whole words only.
 */
export function suggestName(subject: string | undefined, folder: string): string {
  const slug = (text: string) => {
    const words = text.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
    let name = words[0]?.slice(0, NAME_LENGTH) ?? '';
    for (const word of words.slice(1)) {
      if (name.length + word.length >= NAME_LENGTH) break;
      name += `-${word}`;
    }
    return name;
  };
  return slug((subject ?? '').replace(/^\w+(\([^)]*\))?!?:\s*/, '')) || slug(folder.split(/[\\/]/).filter(Boolean).at(-1) ?? '');
}

/** "forms" for C:\Agents\forms. */
export const folderName = (path: string): string => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
