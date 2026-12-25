import type { SelectionSide } from '@pierre/diffs';

/** Deletions count on the old file. Notes can be indexed before a viewer mounts. */
export interface ViewerLine {
  side: SelectionSide;
  line: number;
}

/** More changed lines than this take seconds to draw, so they are drawn only when asked for, and do not wrap. */
export const LONG_DIFF = 20_000;

export const lineKey = (line: ViewerLine) => `${line.side}\0${line.line}`;
