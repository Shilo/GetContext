import { describe, expect, it } from 'vitest';
import { dismiss, findingTarget, flaggedLabel, openFindings, reviewInput, walkOrder } from './ai-review';
import type { AiState, Finding } from './ai-review';
import { promptText } from './notes';
import type { Note } from './notes';

const patch = (path: string, lines = 1) =>
  `diff --git a/${path} b/${path}\n--- a/${path}\n+++ b/${path}\n@@ -1 +1,${lines} @@\n${'+x\n'.repeat(lines)}`;

describe('what Claude is sent', () => {
  it('lists every unread file, then their patches', async () => {
    const { input, paths, left } = await reviewInput([
      { path: 'src/a.ts', patch: async () => patch('src/a.ts') },
      { path: 'src/b.ts', note: 'new file', patch: async () => patch('src/b.ts') },
    ]);
    expect(paths).toEqual(['src/a.ts', 'src/b.ts']);
    expect(left).toEqual([]);
    expect(input.startsWith('Files to review (2):\n- src/a.ts\n- src/b.ts (new file)\n\ndiff --git a/src/a.ts')).toBe(true);
    expect(input).toContain('diff --git a/src/b.ts');
    expect(input).not.toContain('Not included');
  });

  it('names a file whose contents are withheld, without its patch', async () => {
    const { input } = await reviewInput([
      { path: '.env', patch: async () => null },
      { path: 'a.ts', patch: async () => patch('a.ts') },
    ]);
    expect(input).toContain('usually holds secrets. Do not read it: .env');
    expect(input).toContain('diff --git a/a.ts');
  });

  it('stays under the cap: a file that does not fit is listed for Claude to read in the folder', async () => {
    const files = [
      { path: 'small.ts', patch: async () => patch('small.ts') },
      { path: 'large.ts', patch: async () => patch('large.ts', 4000) },
      { path: 'after.ts', patch: async () => patch('after.ts') },
    ];
    const cap = 2000;
    const { input, paths, left } = await reviewInput(files, cap);
    expect(new TextEncoder().encode(input).length).toBeLessThanOrEqual(cap);
    expect(paths).toEqual(['small.ts', 'large.ts', 'after.ts']);
    // Order is kept: once one file does not fit, the files after it are listed too.
    expect(left).toEqual(['large.ts', 'after.ts']);
    expect(input).toContain('diff --git a/small.ts');
    expect(input).not.toContain('diff --git a/large.ts');
    expect(input).toContain('Not included for size; read these in the folder if you need them:\n- large.ts\n- after.ts\n');
  });
  it('stops requesting patches after the first oversized batch and enforces the manifest limit', async () => {
    let reads = 0;
    const files = Array.from({ length: 500 }, (_, i) => ({
      path: 'src/' + i + '.ts',
      patch: async () => { reads++; return '雪'.repeat(24000); },
    }));
    const result = await reviewInput(files);
    expect(reads).toBe(4);
    expect(result.left).toHaveLength(500);
    expect(new TextEncoder().encode(result.input).length).toBeLessThanOrEqual(65536);
    await expect(reviewInput(files, 1024)).rejects.toThrow('Too many file names');
    expect(reads).toBe(4);
  });

  it('stops between batches when the checkout changes', async () => {
    let reads = 0;
    const files = Array.from({ length: 12 }, (_, i) => ({
      path: String(i), patch: async () => { reads++; return 'diff'; },
    }));
    await reviewInput(files, 1024, () => reads > 0);
    expect(reads).toBe(4);
  });
});

describe('findings', () => {
  const findings: Finding[] = [
    { path: 'src/a.ts', line: 2, text: 'Off by one.' },
    { path: 'src/b.ts', line: 5, text: 'Never closed.' },
    { path: 'src/gone.ts', line: 1, text: 'No longer on the page.' },
  ];
  const read = (blob: string | null, source = 'committed') => ({ source, status: 'modified', blob });
  const onPage = new Map([['src/a.ts', read('v1')], ['src/b.ts', read('v1')]]);
  const state: AiState = { findings, readOn: { 'src/a.ts': read('v1'), 'src/b.ts': read('v1'), 'src/gone.ts': read('v1') } };

  it('stay when an uncommitted file is marked reviewed, which gives its version a blob', () => {
    const uncommitted: AiState = { findings: [findings[0]], readOn: { 'src/a.ts': read(null, 'base') } };
    expect(openFindings(uncommitted, [], new Map([['src/a.ts', read('v1', 'base')]]))).toEqual([findings[0]]);
    // Committed since: the page that showed it is gone.
    expect(openFindings(uncommitted, [], new Map([['src/a.ts', read('v1')]]))).toEqual([]);
  });

  it('show until dismissed or kept, and only on files still on the page as Claude read them', () => {
    expect(openFindings(undefined, [], onPage)).toEqual([]);
    expect(openFindings(state, [], onPage)).toEqual(findings.slice(0, 2));
    expect(openFindings(dismiss(state, findings[0]), [], onPage)).toEqual([findings[1]]);
    const kept: Note = { id: 1, path: 'src/b.ts', side: 'additions', line: 5, text: 'Never closed.', from: 'claude' };
    expect(openFindings(state, [kept], onPage)).toEqual([findings[0]]);
    // The reader's own note with the same words does not hide it.
    expect(openFindings(state, [{ ...kept, from: null }], onPage)).toEqual(findings.slice(0, 2));
    // The agent changed a file after Claude read it: its finding may point at the wrong line now.
    expect(openFindings(state, [], new Map([['src/a.ts', read('v2')], ['src/b.ts', read('v1')]]))).toEqual([findings[1]]);
  });

  it('sit on the new line, or the old one in a deleted file', () => {
    expect(findingTarget(findings[0])).toEqual({ path: 'src/a.ts', side: 'additions', line: 2 });
    expect(findingTarget(findings[0], true)).toEqual({ path: 'src/a.ts', side: 'deletions', line: 2 });
  });

  it('are counted on the button', () => {
    expect(flaggedLabel(2, 3)).toBe('Claude flagged 2');
    expect(flaggedLabel(0, 3)).toBe('Claude flagged nothing else');
    expect(flaggedLabel(0, 0)).toBe('Claude flagged nothing');
  });

  it('kept as a note go to the agent marked as from an AI review', () => {
    const notes: Note[] = [
      { id: 1, path: 'src/a.ts', side: 'additions', line: 2, text: 'Off by one.', from: 'claude' },
      { id: 2, path: 'src/a.ts', side: 'additions', line: 3, text: 'Rename this.' },
    ];
    const text = promptText({ repository: 'shop', branch: 'fix', folder: 'C:\\w' }, notes, new Map());
    expect(text).toBe('Review notes for shop, fix, in C:\\w:\n\nsrc/a.ts:2\nFrom an AI review: Off by one.\n\nsrc/a.ts:3\nRename this.');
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
