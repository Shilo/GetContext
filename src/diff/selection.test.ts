import { describe, expect, it } from 'vitest';
import { parseDiff } from './patch';
import { selectionText } from './selection';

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
