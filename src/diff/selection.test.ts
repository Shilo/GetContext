import { describe, expect, it } from 'vitest';
import { parseDiff } from './patch';
import { currentLine, rowLines, selectionText } from './selection';

const path = 'script.ts';
const patch = [
  'diff --git a/script.ts b/script.ts',
  '--- a/script.ts',
  '+++ b/script.ts',
  '@@ -2,3 +2,4 @@ example',
  ' first',
  '-old',
  '+new',
  '+extra',
  ' last',
  '@@ -100 +101 @@',
  '-final old',
  '\\ No newline at end of file',
  '+final new',
  '\\ No newline at end of file',
  '',
].join('\n');

describe('Git patch selection', () => {
  it('retains hunk headers, line numbers, changes and missing final newlines', () => {
    const diff = parseDiff({ patch, path })!;
    expect(diff.isPartial).toBe(true);
    expect(diff.hunks.map(({ hunkSpecs, deletionLines, additionLines }) =>
      [hunkSpecs?.trimEnd(), deletionLines, additionLines])).toEqual([
      ['@@ -2,3 +2,4 @@ example', 1, 2],
      ['@@ -100 +101 @@', 1, 1],
    ]);
    expect(diff.hunks[1]).toMatchObject({ noEOFCRDeletions: true, noEOFCRAdditions: true });
    expect(selectionText(diff, { start: 100, end: 100, side: 'deletions' }, 'unified')).toBe('final old');
  });

  it('copies 230 lines from an addition starting after a zero-count old range', () => {
    const lines = Array.from({ length: 230 }, (_, i) => `  line ${i + 1}\t`);
    const diff = parseDiff({
      path,
      patch: '@@ -20,0 +21,230 @@\n' + lines.map((line) => '+' + line + '\n').join(''),
    })!;
    const range = { start: 250, end: 21, side: 'additions' } as const;
    expect(selectionText(diff, range, 'unified')).toBe(lines.join('\n'));
  });

  it('copies mixed sides in rendered order across hunks, in either direction', () => {
    const diff = parseDiff({ path, patch })!;
    const reverse = { start: 101, side: 'additions', end: 3, endSide: 'deletions' } as const;
    const forward = { start: 3, side: 'deletions', end: 101, endSide: 'additions' } as const;
    const expected = 'old\nnew\nextra\nlast\nfinal old\nfinal new';
    expect(selectionText(diff, reverse, 'unified')).toBe(expected);
    expect(selectionText(diff, forward, 'unified')).toBe(expected);
    expect(selectionText(diff, forward, 'split')).toBe(expected);
    expect(selectionText(diff, { ...forward, end: 40 }, 'unified')).toBeNull();
  });

  it('copies both columns of a selected split row even when their text is equal', () => {
    const diff = parseDiff({ path, patch: '@@ -1 +1 @@\n-same\n+same\n' })!;
    expect(selectionText(
      diff, { start: 1, side: 'additions', end: 1, endSide: 'deletions' }, 'split',
    )).toBe('same\nsame');
  });

  it('includes hidden context when validated full file contents are supplied', () => {
    const gap = Array(95).fill('hidden\n').join('');
    const oldText = 'start\nfirst\nold\nlast\n' + gap + 'final old';
    const newText = 'start\nfirst\nnew\nextra\nlast\n' + gap + 'final new';
    const diff = parseDiff({ path, patch, oldText, newText })!;
    expect(diff.isPartial).toBe(false);
    expect(selectionText(diff, { start: 4, end: 100 }, 'unified')).toBe('extra\nlast\n' + gap.trimEnd());
    expect(parseDiff({ path, patch, oldText: oldText.replace('hidden', 'stale'), newText })?.isPartial).toBe(true);
    expect(parseDiff({ path, patch, oldText, newText: newText.replace('extra', 'stale') })?.isPartial).toBe(true);
  });

  it('preserves interior CRLF and trailing tabs without including the patch prefix', () => {
    const diff = parseDiff({ path, patch: '@@ -0,0 +1,2 @@\n+one \r\n+two\t\r\n' })!;
    expect(selectionText(diff, { start: 1, end: 2 }, 'unified')).toBe('one \r\ntwo\t');
  });
});

describe('Lines around the changes', () => {
  const lines = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => `line ${from + i}`);
  const oldText = lines(1, 60).join('\n') + '\n';
  const newText = oldText.replace('line 5\n', 'line five\nand a half\n').replace('line 50\n', 'line fifty\n');
  const long = [
    '--- a/a.txt', '+++ b/a.txt',
    '@@ -2,7 +2,8 @@', ' line 2', ' line 3', ' line 4', '-line 5', '+line five', '+and a half', ' line 6', ' line 7', ' line 8',
    '@@ -47,7 +48,7 @@', ' line 47', ' line 48', ' line 49', '-line 50', '+line fifty', ' line 51', ' line 52', ' line 53', '',
  ].join('\n');
  const whole = parseDiff({ path: 'a.txt', patch: long, oldText, newText })!;

  it('are skipped where they are folded, by looking at the edges of a gap only', () => {
    const asked: number[] = [];
    // Three lines after the first change and two before the second are unfolded.
    const folded = (line: number) => { asked.push(line); return (line > 12 && line < 46) || line > 54 || line < 2; };
    const moves = rowLines(whole, 'unified', folded).map(({ side, line }) => `${side === 'deletions' ? '-' : ''}${line}`);
    expect(moves).toEqual(['2', '3', '4', '-5', '5', '6', '7', '8', '9', '10', '11', '12', '46', '47', '48', '49', '50', '-50', '51', '52', '53', '54']);
    expect(asked.length).toBeLessThan(16);
    expect(rowLines(whole, 'unified')).toHaveLength(63);
  });

  it('are the new file’s lines, also when picked in the old file’s column', () => {
    expect(currentLine(whole, { side: 'deletions', line: 30 })).toEqual({ side: 'additions', line: 31 });
    expect(currentLine(whole, { side: 'deletions', line: 6 })).toEqual({ side: 'additions', line: 7 });
    expect(currentLine(whole, { side: 'deletions', line: 50 })).toEqual({ side: 'deletions', line: 50 });
    expect(currentLine(whole, { side: 'additions', line: 6 })).toEqual({ side: 'additions', line: 6 });
  });
});
