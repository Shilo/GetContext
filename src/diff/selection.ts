import type { FileDiffMetadata, SelectedLineRange, SelectionSide } from '@pierre/diffs';
import type { ViewerLine } from './line';

export type DiffLayout = 'unified' | 'split';

type SideLine = { number: number; text: string };
type Row = { deletions?: SideLine; additions?: SideLine; context?: true };

const sides = ['deletions', 'additions'] as const;
const endOfLine = /\r?\n$/;

/** Whether a line of the new file is folded away. */
type Folded = (line: number) => boolean;

/**
 * Unchanged lines the patch leaves out, starting after the given number of lines. The folded ones
 * are one stretch in their middle, so only its two ends are looked for, not every line of a long file.
 */
function* gapRows(diff: FileDiffMetadata, oldStart: number, newStart: number, count: number, folded?: Folded): Generator<Row> {
  let from = count;
  let to = count;
  if (folded) {
    for (from = 0; from < count && !folded(newStart + from + 1);) from += 1;
    while (to > from && !folded(newStart + to)) to -= 1;
  }
  for (let at = 0; at < count; at += 1) {
    if (at === from) at = to;
    if (at >= count) return;
    yield {
      context: true,
      deletions: { number: oldStart + at + 1, text: diff.deletionLines[oldStart + at] },
      additions: { number: newStart + at + 1, text: diff.additionLines[newStart + at] },
    };
  }
}

function* rows(diff: FileDiffMetadata, layout: DiffLayout, folded?: Folded): Generator<Row> {
  let oldBoundary = 0;
  let newBoundary = 0;
  for (const hunk of diff.hunks) {
    const oldStart = hunk.deletionStart - Number(hunk.deletionCount > 0);
    const newStart = hunk.additionStart - Number(hunk.additionCount > 0);
    if (!diff.isPartial) yield* gapRows(diff, oldBoundary, newBoundary, newStart - newBoundary, folded);

    let oldNumber = oldStart + 1;
    let newNumber = newStart + 1;
    for (const group of hunk.hunkContent) {
      const oldLine = (offset: number) => ({
        number: oldNumber + offset,
        text: diff.deletionLines[group.deletionLineIndex + offset],
      });
      const newLine = (offset: number) => ({
        number: newNumber + offset,
        text: diff.additionLines[group.additionLineIndex + offset],
      });

      if (group.type === 'context') {
        for (let i = 0; i < group.lines; i++) yield { context: true, deletions: oldLine(i), additions: newLine(i) };
        oldNumber += group.lines;
        newNumber += group.lines;
        continue;
      }
      if (layout === 'split') {
        for (let i = 0; i < Math.max(group.deletions, group.additions); i++) {
          yield {
            deletions: i < group.deletions ? oldLine(i) : undefined,
            additions: i < group.additions ? newLine(i) : undefined,
          };
        }
      } else {
        for (let i = 0; i < group.deletions; i++) yield { deletions: oldLine(i) };
        for (let i = 0; i < group.additions; i++) yield { additions: newLine(i) };
      }
      oldNumber += group.deletions;
      newNumber += group.additions;
    }
    oldBoundary = oldStart + hunk.deletionCount;
    newBoundary = newStart + hunk.additionCount;
  }

  if (!diff.isPartial) yield* gapRows(diff, oldBoundary, newBoundary, diff.additionLines.length - newBoundary, folded);
}

function* sideLines(diff: FileDiffMetadata, side: SelectionSide) {
  for (const row of rows(diff, 'split')) {
    const line = row[side];
    if (line) yield line;
  }
}

export function snapshotsMatch(patch: FileDiffMetadata, snapshot: FileDiffMetadata): boolean {
  for (const side of sides) {
    const contents = side === 'deletions' ? snapshot.deletionLines : snapshot.additionLines;
    for (const { number, text } of sideLines(patch, side)) {
      if (contents[number - 1] !== text) return false;
    }
  }

  // Expanding a gap must only expose identical lines on both sides.
  let oldEnd = 0;
  let newEnd = 0;
  for (const hunk of snapshot.hunks) {
    const oldStart = hunk.deletionStart - Number(hunk.deletionCount > 0);
    const newStart = hunk.additionStart - Number(hunk.additionCount > 0);
    if (!equalGap(oldStart, newStart)) return false;
    oldEnd = oldStart + hunk.deletionCount;
    newEnd = newStart + hunk.additionCount;
  }
  return equalGap(snapshot.deletionLines.length, snapshot.additionLines.length);

  function equalGap(oldStart: number, newStart: number) {
    const count = oldStart - oldEnd;
    if (count < 0 || count !== newStart - newEnd) return false;
    for (let i = 0; i < count; i++) {
      if (snapshot.deletionLines[oldEnd + i] !== snapshot.additionLines[newEnd + i]) return false;
    }
    return true;
  }
}

/** Serialize the selected source rows independently of the virtualized DOM. */
export function selectionText(diff: FileDiffMetadata, range: SelectedLineRange, layout: DiffLayout): string | null {
  const side = range.side ?? 'additions';
  const endSide = range.endSide ?? side;
  const selected: string[] = [];
  if (side === endSide) {
    const first = Math.min(range.start, range.end);
    const last = Math.max(range.start, range.end);
    let foundFirst = false;
    let foundLast = false;
    for (const { number, text } of sideLines(diff, side)) {
      if (number < first) continue;
      if (number > last) break;
      foundFirst ||= number === first;
      foundLast ||= number === last;
      selected.push(text);
    }
    if (!foundFirst || !foundLast) return null;
  } else {
    let foundEndpoint = false;
    let foundBoth = false;
    for (const row of rows(diff, layout)) {
      const start = row[side]?.number === range.start;
      const end = row[endSide]?.number === range.end;
      if (!foundEndpoint && !start && !end) continue;

      // Context appears on both sides and is copied once.
      if (row.deletions && !row.context) selected.push(row.deletions.text);
      if (row.additions) selected.push(row.additions.text);
      if ((start && end) || (foundEndpoint && (start || end))) {
        foundBoth = true;
        break;
      }
      foundEndpoint = true;
    }
    if (!foundBoth) return null;
  }

  return selected.map((line, index) => {
    if (index === selected.length - 1) return line.replace(endOfLine, '');
    return line.endsWith('\n') ? line : line + '\n';
  }).join('');
}

/**
 * An unchanged line is one line, also when it was picked in the old file's column: the new file's,
 * which is the one a note and its prompt speak of. A removed line stays on its own side.
 */
export function currentLine(diff: FileDiffMetadata, picked: ViewerLine): ViewerLine {
  if (picked.side === 'additions') return picked;
  for (const row of rows(diff, 'split')) {
    if (row.deletions?.number !== picked.line) continue;
    return row.context && row.additions ? { side: 'additions', line: row.additions.number } : picked;
  }
  return picked;
}

/** The diff's lines in reading order, one per row and without the folded ones, for moving between them with the keyboard. */
export function rowLines(diff: FileDiffMetadata, layout: DiffLayout, folded?: Folded): ViewerLine[] {
  const lines: ViewerLine[] = [];
  for (const row of rows(diff, layout, folded)) {
    const line = row.additions ?? row.deletions;
    if (line) lines.push({ side: row.additions ? 'additions' : 'deletions', line: line.number });
  }
  return lines;
}
