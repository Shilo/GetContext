import { describe, expect, it } from 'vitest';
import { fileLines, findLine, lineHash, lineText, patchLines, placeCards, promptText, routeFor, sendHint, sendLabel, sentMessage, targetKey } from './notes';
import type { Note } from './notes';

describe('the send button says what will really happen', () => {
  it('copies and opens T3 Code and Codex at the folder, proven on 2026-12-10', () => {
    for (const [tool, name, open] of [['t3', 'T3 Code', 't3_code'], ['codex', 'Codex', 'codex']] as const) {
      const route = routeFor(tool);
      expect(route).toEqual({ tool: name, open });
      expect(sendLabel(route, 2)).toBe(`Copy 2 notes, open ${name}`);
      expect(sendHint(route)).toBe(`Paste into ${name}’s chat.`);
    }
  });

  it('only copies for Claude, whose link opens a worktree at the main checkout', () => {
    const route = routeFor('claude');
    expect(route).toEqual({ tool: 'Claude', open: null });
    expect(sendLabel(route, 1)).toBe('Copy 1 note for Claude');
    expect(sendHint(route)).toBe('Paste into Claude’s chat.');
  });

  it('copies and opens where the Open in path already opens the tool at the folder', () => {
    const route = routeFor('cursor');
    expect(route).toEqual({ tool: 'Cursor', open: 'cursor' });
    expect(sendLabel(route, 2)).toBe('Copy 2 notes, open Cursor');
    expect(sendHint(route)).toBe('Paste into Cursor’s chat.');
    expect(sentMessage(route, 2)).toBe('2 notes copied. Paste into Cursor’s chat.');
    expect(sentMessage(route, 2, 'Cursor isn’t installed.')).toBe('2 notes copied. Cursor isn’t installed.');
  });

  it('names no tool when the folder’s tool is unknown', () => {
    const route = routeFor(null);
    expect(sendLabel(route, 3)).toBe('Copy 3 notes');
    expect(sentMessage(route, 1)).toBe('1 note copied. Paste into your agent’s chat.');
  });
});

describe('lineText', () => {
  const patch = [
    'diff --git a/a.ts b/a.ts', '--- a/a.ts', '+++ b/a.ts',
    '@@ -10,4 +10,4 @@ function a() {', ' keep();', '-old();', '+fresh();', '+more();', ' end();', '\\ No newline at end of file',
    '@@ -40 +41 @@', '-x', '+y\r',
  ].join('\n');

  it('finds a line on either side, counting context on both', () => {
    expect(lineText(patch, 'additions', 10)).toBe('keep();');
    expect(lineText(patch, 'deletions', 10)).toBe('keep();');
    expect(lineText(patch, 'deletions', 11)).toBe('old();');
    expect(lineText(patch, 'additions', 11)).toBe('fresh();');
    expect(lineText(patch, 'additions', 12)).toBe('more();');
    expect(lineText(patch, 'additions', 13)).toBe('end();');
    expect(lineText(patch, 'deletions', 12)).toBe('end();');
    expect(lineText(patch, 'additions', 41)).toBe('y');
  });

  it('returns nothing for a line the patch does not show', () => {
    expect(lineText(patch, 'additions', 30)).toBeUndefined();
    expect(lineText('', 'additions', 1)).toBeUndefined();
  });
});

describe('finding a noted line again', () => {
  const note = (line: number, text: string): Note => ({ id: 1, path: 'a.ts', side: 'additions', line, text: 'x', hash: lineHash(text) });

  it('ignores indentation, tells lines apart, and gives blank lines no hash', () => {
    expect(lineHash('  a();\r')).toBe(lineHash('a();'));
    expect(lineHash('a();')).not.toBe(lineHash('b();'));
    expect(lineHash('a();')).toMatch(/^[0-9a-f]{16}$/);
    expect(lineHash('   ')).toBeUndefined();
    expect(lineHash(undefined)).toBeUndefined();
  });

  it('keeps the line when it still matches, else takes the nearest with the same text', () => {
    const lines = fileLines('}\nx\n}\na\nb\nc\n}\n');
    expect(findLine(note(3, '}'), lines)).toBe(3);
    expect(findLine(note(6, '}'), lines)).toBe(7);
    expect(findLine(note(2, 'gone();'), lines)).toBeUndefined();
    // Notes from before the hash have nothing to look for.
    expect(findLine({ ...note(2, 'x'), hash: null }, lines)).toBeUndefined();
  });

  it('follows a line that moved in the diff', () => {
    const patch = '@@ -1,2 +1,4 @@\n keep();\n+one();\n+two();\n end();\n';
    expect(findLine(note(2, 'end();'), patchLines(patch, 'additions'))).toBe(4);
  });
});

describe('promptText', () => {
  it('says when the line changed, cuts long lines, and names the old path of a removed line', () => {
    const context = { repository: 'web', branch: 'b', folder: 'f' };
    const long: Note = { id: 1, path: 'min.js', side: 'additions', line: 1, text: 'Why?' };
    const removed = { id: 2, path: 'new.ts', oldPath: 'old.ts', side: 'deletions' as const, line: 5, text: 'Keep it.' };
    const added = { ...removed, id: 3, side: 'additions' as const, line: 6, changed: true };
    const text = promptText(context, [long, removed, added],
      new Map([[targetKey(long), 'a'.repeat(5000)], [targetKey(added), 'other code']]));
    expect(text).toContain(`    ${'a'.repeat(200)}…\n`);
    expect(text).toContain('old.ts:5 (removed line)\nKeep it.');
    expect(text).toContain('new.ts:6 (this line has changed since the note)\nKeep it.');
    expect(text).not.toContain('other code');
  });

  const notes: Note[] = [
    { id: 3, path: 'src/nav.ts', side: 'additions', line: 4, text: 'Use the shared helper.' },
    { id: 1, path: 'src/layout.ts', side: 'additions', line: 12, text: 'Rename this.' },
    { id: 2, path: 'src/layout.ts', side: 'deletions', line: 2, text: 'Why was this removed?' },
  ];
  const quotes = new Map([[targetKey(notes[0]), '  helper();  '], [targetKey(notes[1]), 'const x = 1;']]);

  it('writes one entry per note in path:line form, in page order, with the quoted line', () => {
    expect(promptText({ repository: 'web-app', branch: 't3/nav-polish', folder: 'C:\\w' }, notes, quotes, ['src/layout.ts', 'src/nav.ts']))
      .toBe([
        'Review notes for web-app, t3/nav-polish, in C:\\w:',
        '',
        'src/layout.ts:2 (removed line)',
        'Why was this removed?',
        '',
        'src/layout.ts:12',
        '    const x = 1;',
        'Rename this.',
        '',
        'src/nav.ts:4',
        '    helper();',
        'Use the shared helper.',
      ].join('\n'));
  });
});

describe('placeCards', () => {
  it('puts each card beside its line and pushes overlapping cards down', () => {
    const { places, bottom } = placeCards([
      { key: 'b', y: 110, height: 80 },
      { key: 'a', y: 100, height: 60 },
      { key: 'c', y: 400, height: 50 },
      { key: 'lost', y: undefined, height: 40 },
    ]);
    expect(places.get('a')).toEqual({ top: 94, moved: false });
    expect(places.get('b')).toEqual({ top: 162, moved: true });
    expect(places.get('c')).toEqual({ top: 394, moved: false });
    expect(places.get('lost')).toEqual({ top: 452, moved: true });
    expect(bottom).toBe(500);
  });
});
