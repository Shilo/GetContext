import { describe, expect, it } from 'vitest';
import { dismiss, findingTarget, flaggedLabel, openFindings, reviewedMessage, reviewInput, walkOrder } from './ai-review';
import type { AiState, Finding } from './ai-review';
import { promptText } from './notes';
import type { Note } from './notes';

const patch = (path: string, lines = 1) =>
  `diff --git a/${path} b/${path}\n--- a/${path}\n+++ b/${path}\n@@ -1 +1,${lines} @@\n${'+x\n'.repeat(lines)}`;

describe('what Claude is sent', () => {
  it('lists every unread file, then their patches', () => {
    const { input, paths, left } = reviewInput([
      { path: 'src/a.ts', patch: patch('src/a.ts') },
      { path: 'src/b.ts', note: 'new file', patch: patch('src/b.ts') },
    ]);
    expect(paths).toEqual(['src/a.ts', 'src/b.ts']);
    expect(left).toEqual([]);
    expect(input.startsWith('Files to review (2):\n- src/a.ts\n- src/b.ts (new file)\n\ndiff --git a/src/a.ts')).toBe(true);
    expect(input).toContain('diff --git a/src/b.ts');
    expect(input).not.toContain('Not included');
  });

  it('stays under the cap: a file that does not fit is listed for Claude to read in the folder', () => {
    const files = [
      { path: 'small.ts', patch: patch('small.ts') },
      { path: 'large.ts', patch: patch('large.ts', 4000) },
      { path: 'after.ts', patch: patch('after.ts') },
    ];
    const cap = 2000;
    const { input, paths, left } = reviewInput(files, cap);
    expect(new TextEncoder().encode(input).length).toBeLessThanOrEqual(cap);
    expect(paths).toEqual(['small.ts', 'large.ts', 'after.ts']);
    // Order is kept: once one file does not fit, the files after it are listed too.
    expect(left).toEqual(['large.ts', 'after.ts']);
    expect(input).toContain('diff --git a/small.ts');
    expect(input).not.toContain('diff --git a/large.ts');
    expect(input).toContain('Not included for size; read these in the folder if you need them:\n- large.ts\n- after.ts\n');
  });
});

describe('findings', () => {
  const findings: Finding[] = [
    { path: 'src/a.ts', line: 2, text: 'Off by one.' },
    { path: 'src/b.ts', line: 5, text: 'Never closed.' },
    { path: 'src/gone.ts', line: 1, text: 'No longer on the page.' },
  ];
  const onPage = new Map([['src/a.ts', 'v1'], ['src/b.ts', 'v1']]);
  const state: AiState = { findings, readOn: { 'src/a.ts': 'v1', 'src/b.ts': 'v1', 'src/gone.ts': 'v1' } };

  it('show until dismissed or kept, and only on files still on the page as Claude read them', () => {
    expect(openFindings(undefined, [], onPage)).toEqual([]);
    expect(openFindings(state, [], onPage)).toEqual(findings.slice(0, 2));
    expect(openFindings(dismiss(state, findings[0]), [], onPage)).toEqual([findings[1]]);
    const kept: Note = { id: 1, path: 'src/b.ts', side: 'additions', line: 5, text: 'Never closed.', from: 'claude' };
    expect(openFindings(state, [kept], onPage)).toEqual([findings[0]]);
    // The reader's own note with the same words does not hide it.
    expect(openFindings(state, [{ ...kept, from: null }], onPage)).toEqual(findings.slice(0, 2));
    // The agent changed a file after Claude read it: its finding may point at the wrong line now.
    expect(openFindings(state, [], new Map([['src/a.ts', 'v2'], ['src/b.ts', 'v1']]))).toEqual([findings[1]]);
  });

  it('sit on the new line, or the old one in a deleted file', () => {
    expect(findingTarget(findings[0])).toEqual({ path: 'src/a.ts', side: 'additions', line: 2 });
    expect(findingTarget(findings[0], true)).toEqual({ path: 'src/a.ts', side: 'deletions', line: 2 });
  });

  it('are counted on the button and in the message', () => {
    expect(flaggedLabel(2, 3)).toBe('Claude flagged 2');
    expect(flaggedLabel(0, 3)).toBe('Claude flagged nothing else');
    expect(flaggedLabel(0, 0)).toBe('Claude flagged nothing');
    expect(reviewedMessage(3, 2, 0)).toBe('Claude read 3 files and flagged 2 lines. They are in the margin beside the code: add each to your notes or dismiss it.');
    expect(reviewedMessage(1, 0, 0)).toBe('Claude read 1 file and flagged nothing. That is a suggestion, not a check: read the changes as usual.');
    expect(reviewedMessage(3, 1, 1)).toContain('(1 file too large to send, listed for it to read in the folder)');
  });

  it('kept as a note go to the agent saying whose they were', () => {
    const notes: Note[] = [
      { id: 1, path: 'src/a.ts', side: 'additions', line: 2, text: 'Off by one.', from: 'claude' },
      { id: 2, path: 'src/a.ts', side: 'additions', line: 3, text: 'Rename this.' },
    ];
    const text = promptText({ repository: 'shop', branch: 'fix', folder: 'C:\\w' }, notes, new Map());
    expect(text).toBe('Review notes for shop, fix, in C:\\w:\n\nsrc/a.ts:2\nFrom Claude’s review: Off by one.\n\nsrc/a.ts:3\nRename this.');
  });
});

describe('the reading order', () => {
  const entries = ['a.ts', 'b.ts', 'c.ts', 'd.ts'].map((path) => ({ path }));

  it('follows Claude, numbers its files, and keeps every other file after them', () => {
    const { guided, rest } = walkOrder(entries, [
      { path: 'c.ts', why: 'Start here.' },
      { path: 'missing.ts', why: 'Not on the page.' },
      { path: 'a.ts', why: 'Then this.' },
      { path: 'c.ts', why: 'Twice.' },
    ]);
    expect(guided).toEqual([
      { entry: { path: 'c.ts' }, why: 'Start here.', index: 1 },
      { entry: { path: 'a.ts' }, why: 'Then this.', index: 2 },
    ]);
    expect(rest).toEqual([{ path: 'b.ts' }, { path: 'd.ts' }]);
    // No file is ever left out.
    expect(guided.length + rest.length).toBe(entries.length);
  });
});
