import type { CheckoutStatus, FileChange } from './client';
import type { Stash } from './worktree-client';

/** Whether the app can put this change back to the last commit. Conflicts and nested repositories need Git itself. */
export const canDiscard = (file: FileChange): boolean => file.kind !== 'conflict' && !file.path.endsWith('/');

/** The changes a discard can take, each path once. */
export function discardable(status: CheckoutStatus): FileChange[] {
  const byPath = new Map<string, FileChange>();
  for (const file of status.files) {
    const known = byPath.get(file.path);
    if (canDiscard(file) && !known?.previousPath) byPath.set(file.path, file);
  }
  return [...byPath.values()];
}

/** What "Add to .gitignore" can name for a file. `folder` and `extension` are missing when there is none. */
export function ignoreChoices(path: string): { folder?: string; extension?: string } {
  const slash = path.lastIndexOf('/');
  const name = path.slice(slash + 1);
  const dot = name.lastIndexOf('.');
  return {
    folder: slash > 0 ? path.slice(0, slash + 1) : undefined,
    extension: dot > 0 && dot < name.length - 1 ? name.slice(dot) : undefined,
  };
}

/** A file's full path, written the way its folder is. */
export const fullPath = (folder: string, path: string): string =>
  folder.includes('\\') ? `${folder.replace(/\\$/, '')}\\${path.replaceAll('/', '\\')}` : `${folder.replace(/\/$/, '')}/${path}`;

/**
 * The entries to offer on the page: made here, on the branch that is checked
 * out. All folders share one list, so without a branch only those made in
 * this folder count (`madeIn` knows them for as long as the app runs).
 */
export const forBranch = (stashes: readonly Stash[], branch: string | null, madeIn: (oid: string) => boolean): Stash[] =>
  stashes.filter((stash) => stash.app && stash.branch === branch && (branch !== null || madeIn(stash.oid)));
