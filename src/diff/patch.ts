import { parseDiffFromFile, processFile } from '@pierre/diffs';
import type { FileDiffMetadata } from '@pierre/diffs';
import { snapshotsMatch } from './selection';

export interface DiffInput {
  patch: string;
  path: string;
  oldText?: string;
  newText?: string;
  metadata?: { previousPath?: string };
  /** Diff two texts instead of a patch: what changed since a file was reviewed. */
  compare?: { oldText: string; newText: string };
}

export function parseDiff({ patch, path, oldText, newText, metadata, compare }: DiffInput): FileDiffMetadata | undefined {
  if (compare) {
    const diff = parseDiffFromFile({ name: path, contents: compare.oldText }, { name: path, contents: compare.newText });
    return diff.hunks.length ? diff : undefined;
  }
  if (!/^@@ /m.test(patch)) return;
  // Pierre requires a file header before the first hunk.
  const input = patch.startsWith('@@ ') ? '--- old\n+++ new\n' + patch : patch;
  const options = { disableLineMatching: true, throwOnError: true };
  const partial = processFile(input, options);
  if (!partial?.hunks.length) return;

  let diff = partial;
  if (oldText !== undefined && newText !== undefined) {
    const complete = processFile(input, {
      ...options,
      oldFile: { name: metadata?.previousPath ?? path, contents: oldText },
      newFile: { name: path, contents: newText },
    });
    if (complete && snapshotsMatch(partial, complete)) diff = complete;
  }
  diff.name = path;
  diff.prevName = metadata?.previousPath ?? (patch.startsWith('@@ ') ? undefined : diff.prevName);
  return diff;
}
