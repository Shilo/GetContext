import type { SelectionSide } from '@pierre/diffs';

/** Deletions count on the old file. Notes can be indexed before a viewer mounts. */
export interface ViewerLine {
  side: SelectionSide;
  line: number;
}

export const lineKey = (line: ViewerLine) => `${line.side}\0${line.line}`;
