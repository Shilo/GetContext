import type { FileChange } from '../client';
import { bytesOf, textOf } from '../review-client';
import type { TreeEntry } from '../review-client';

/** An entry that no commit has: it is only in the folder. */
export const onlyOnDisk = (entry: TreeEntry): boolean => entry.oid === '';

/**
 * One folder of HEAD as it is on disk now: new files added, deleted ones left
 * out. Git's status is the source, so ignored files are not listed.
 */
export function onDisk(entries: readonly TreeEntry[], directory: number[], files: readonly FileChange[]): TreeEntry[] {
  const prefix = directory.length ? `${textOf(directory)}/` : '';
  const present = new Set<string>();
  const gone = new Set<string>();
  for (const file of files) {
    const deleted = file.worktree === 'D' || (file.index === 'D' && file.kind !== 'untracked');
    (deleted ? gone : present).add(file.path);
    if (file.kind === 'rename' && file.previousPath && file.index !== 'C' && file.worktree !== 'C') gone.add(file.previousPath);
  }
  const listed = new Map(entries.map((entry) => [textOf(entry.name), entry] as const)
    .filter(([name, entry]) => entry.kind === 'directory' || present.has(prefix + name) || !gone.has(prefix + name)));
  for (const path of present) {
    if (!path.startsWith(prefix)) continue;
    const [name, ...below] = path.slice(prefix.length).split('/');
    if (!name || listed.has(name)) continue;
    listed.set(name, below.length
      ? { name: bytesOf(name), oid: '', mode: 0o040000, kind: 'directory' }
      : { name: bytesOf(name), oid: '', mode: 0o100644, kind: 'file' });
  }
  return [...listed].sort(([a], [b]) => a < b ? -1 : 1).map(([, entry]) => entry);
}
