import { expect, it } from 'vitest';
import { patchLines } from './commit-patch';

const header = 'diff --git a/a.txt b/a.txt\n';

it('shows only the changed lines, without Git’s file headers', () => {
  const { lines, hidden } = patchLines(`${header}index 1..2 100644\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n same\n--- old\n+new\n\\ No newline at end of file\n`);
  expect(lines.map(({ kind }) => kind)).toEqual(['hunk', 'context', 'remove', 'add', 'note']);
  expect(lines[2].text).toBe('--- old');
  expect(hidden).toBe(0);
});

it('keeps a header that is the whole change', () => {
  const rename = patchLines(`${header}similarity index 100%\nrename from a.txt\nrename to b.txt\n`);
  expect(rename.lines).toEqual([{ kind: 'note', text: 'rename from a.txt' }, { kind: 'note', text: 'rename to b.txt' }]);
  const mode = patchLines(`${header}old mode 100644\nnew mode 100755\nindex 1..2\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n`);
  expect(mode.lines.slice(0, 2).map(({ text }) => text)).toEqual(['old mode 100644', 'new mode 100755']);
});

it('says how many lines it left out', () => {
  const { lines, hidden } = patchLines(`${header}@@ -0,0 +1,9 @@\n${'+x\n'.repeat(9)}`, 4);
  expect(lines).toHaveLength(4);
  expect(hidden).toBe(6);
});
