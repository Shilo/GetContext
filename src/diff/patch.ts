import { parseDiffFromFile, processFile } from '@pierre/diffs';
import type { FileDiffLoadedFiles, FileDiffMetadata } from '@pierre/diffs';
import { snapshotsMatch } from './selection';

export interface DiffInput {
  patch: string;
  path: string;
  oldText?: string;
  newText?: string;
  metadata?: { previousPath?: string };
  /** Diff two texts instead of a patch: what changed since a file was reviewed. */
  compare?: { oldText: string; newText: string };
  /** What the patch leaves out, for a reader who unfolds it. Without it those lines stay folded. */
  context?: WholeVersions;
}

export interface WholeVersions {
  read(): Promise<{ oldText: string; newText: string }>;
  /** Reading failed, or the file is no longer the one in the patch. Nothing was unfolded. */
  failed(): void;
}

// Lines are matched by likeness, so an edited line is compared with its old self and not with one added above it.
const options = { throwOnError: true };
// Pierre requires a file header before the first hunk.
const withHeader = (patch: string) => patch.startsWith('@@ ') ? '--- old\n+++ new\n' + patch : patch;

/** Both whole files, if they are the versions the patch was made from. Git may have changed their line endings in it. */
export function completes({ patch, path, metadata }: DiffInput, partial: FileDiffMetadata,
  { oldText, newText }: { oldText: string; newText: string }): FileDiffLoadedFiles | undefined {
  const unix = (text: string) => text.replace(/\r\n/g, '\n');
  for (const [before, after] of [[oldText, newText], [unix(oldText), unix(newText)]]) {
    const oldFile = { name: metadata?.previousPath ?? path, contents: before };
    const newFile = { name: path, contents: after };
    const complete = processFile(withHeader(patch), { ...options, oldFile, newFile });
    if (complete && snapshotsMatch(partial, complete)) return { oldFile, newFile };
  }
}

/** Git shows three lines after a change. Fewer means the file ends there. */
export function endsFile(diff: FileDiffMetadata): boolean {
  const last = diff.hunks.at(-1)?.hunkContent.at(-1);
  return diff.isPartial && (last?.type !== 'context' || last.lines < 3);
}

export function parseDiff({ patch, path, oldText, newText, metadata, compare }: DiffInput): FileDiffMetadata | undefined {
  if (compare) {
    const diff = parseDiffFromFile({ name: path, contents: compare.oldText }, { name: path, contents: compare.newText });
    return diff.hunks.length ? diff : undefined;
  }
  if (!/^@@ /m.test(patch)) return;
  const input = withHeader(patch);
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
