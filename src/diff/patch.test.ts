import { describe, expect, it } from 'vitest';
import { completes, endsFile, parseDiff } from './patch';

const lines = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => `line ${from + i}`);
const before = [...lines(1, 20), ''].join('\n');
const after = before.replace('line 10\n', 'line ten\n');
const patch = ['--- a/a.txt', '+++ b/a.txt', '@@ -7,7 +7,7 @@', ...lines(7, 9).map((line) => ` ${line}`), '-line 10', '+line ten',
  ...lines(11, 13).map((line) => ` ${line}`), ''].join('\n');
const input = { patch, path: 'a.txt' };

describe('an edited line', () => {
  it('is compared with its old self, not with a line added above it', () => {
    const diff = parseDiff({ path: 'a.ts', patch: '@@ -1 +1,2 @@\n-const total = price * count;\n+const rate = 0.2;\n+const total = price * count * rate;\n' })!;
    const pairs = diff.hunks[0].hunkContent.flatMap((part) => part.type === 'change' && part.deletions
      ? [diff.additionLines[part.additionLineIndex]?.trim()] : []);
    expect(pairs).toEqual(['const total = price * count * rate;']);
  });
});

describe('the lines around a change', () => {
  const partial = parseDiff(input)!;

  it('come from the two versions the patch was made from', () => {
    const files = completes(input, partial, { oldText: before, newText: after });
    expect(files?.oldFile?.contents).toBe(before);
    expect(files?.newFile?.contents).toBe(after);
  });

  it('come from a folder with Windows line endings too', () => {
    const files = completes(input, partial, { oldText: before, newText: after.replaceAll('\n', '\r\n') });
    expect(files?.newFile?.contents).toBe(after);
  });

  it('are refused when the file changed since', () => {
    expect(completes(input, partial, { oldText: before, newText: after.replace('line 12', 'line twelve') })).toBeUndefined();
  });

  it('end where Git had fewer than three lines to show', () => {
    expect(endsFile(partial)).toBe(false);
    const last = patch.replace(' line 13\n', '').replace('-7,7 +7,7', '-7,6 +7,6');
    expect(endsFile(parseDiff({ patch: last, path: 'a.txt' })!)).toBe(true);
  });
});
