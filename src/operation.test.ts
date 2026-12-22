import { describe, expect, it } from 'vitest';
import { conflictPrompt } from './conflict-prompt';
import type { ConflictFile, OperationState } from './integrate-client';
import { conflictText, keepLabel, needsChoice, openFiles, operationTitle, sideLabel, splitOutput } from './operation';

const file = (path: string, over: Partial<ConflictFile> = {}): ConflictFile => ({
  path, kind: 'both_modified', markers: true, resolved: false, binary: false, identity: 'v1', detail: null, ...over,
});
const state = (over: Partial<OperationState> = {}): OperationState => ({
  operation: 'merge', sourceName: 'main', targetName: 'topic', thisSide: 'topic', otherSide: 'main', step: null, steps: null,
  files: [], canContinue: false, canSkip: false, canAbort: true, message: null, note: null, ...over,
});
const about = { repository: 'shop', branch: 'topic', folder: 'C:\\Code\\shop' };

describe('an unfinished operation in words', () => {
  it('says what is merged or rebased where, and how far it is', () => {
    expect(operationTitle(state())).toBe('Merging main into topic');
    expect(operationTitle(state({ operation: 'rebase', sourceName: 'topic', targetName: 'main', step: 2, steps: 5 }))).toBe('Rebasing topic onto main, step 2 of 5');
    // Without names, the sides still have some.
    expect(operationTitle(state({ sourceName: null, targetName: null }))).toBe('Merging main into topic');
    expect(operationTitle(state({ operation: 'other', files: [file('a')] }))).toBe('Files in conflict');
    expect(operationTitle(state({ operation: 'other' }))).toBe('A Git operation is not finished');
  });

  it('names the sides, never "ours" and "theirs"', () => {
    const gone = file('a', { kind: 'deleted_here', markers: false });
    expect(conflictText(gone, state())).toBe('Deleted in topic, changed in main');
    expect(sideLabel(gone, 'this', state())).toBe('Delete the file, as in topic');
    expect(sideLabel(gone, 'other', state())).toBe('Use the version from main');
    expect(conflictText(file('a', { kind: 'other', detail: 'Renamed in both.' }), state())).toBe('Renamed in both.');
  });

  it('asks for a choice only where cleaning up markers cannot settle it', () => {
    expect(needsChoice(file('a'))).toBe(false);
    expect(needsChoice(file('a', { markers: false }))).toBe(false);
    expect(needsChoice(file('a', { markers: false, binary: true }))).toBe(true);
    expect(needsChoice(file('a', { markers: false, kind: 'deleted_there' }))).toBe(true);
    expect(needsChoice(file('a', { markers: false, kind: 'deleted_there', resolved: true }))).toBe(false);
    expect(keepLabel(file('a', { markers: false }))).toBe('Mark resolved');
    expect(keepLabel(file('a', { identity: null }))).toBe('Leave the file deleted');
  });

  it('counts a file marked resolved with markers in it as still open', () => {
    const files = [file('a', { resolved: true }), file('b', { resolved: true, markers: false }), file('c')];
    expect(openFiles(state({ files })).map(({ path }) => path)).toEqual(['a', 'c']);
  });

  it('keeps what a hook printed apart from the sentence', () => {
    expect(splitOutput('A hook stopped it.\n\nlint failed\n\n2 errors\n')).toEqual({ text: 'A hook stopped it.', output: 'lint failed\n\n2 errors' });
    expect(splitOutput('Plain.')).toEqual({ text: 'Plain.', output: '' });
  });
});

describe('the prompt about conflicts', () => {
  it('names the folder, both sides and only the open files', () => {
    const text = conflictPrompt(about, state({ files: [
      file('src/a.ts'), file('src/b.ts', { kind: 'deleted_there', markers: false }), file('src/done.ts', { markers: false, resolved: true }),
    ] }));
    expect(text).toContain('Resolve the merge conflicts in C:\\Code\\shop (repository shop, branch topic).');
    expect(text).toContain('Git is in the middle of a merge: topic with main.\nFiles in conflict (2):\n- src/a.ts (both changed)\n- src/b.ts (changed in topic, deleted in main)\n\n');
    expect(text).toContain('Do not commit, stage, abort or continue the merge.');
    expect(text).not.toMatch(/done\.ts|\bours\b|\btheirs\b/);
  });

  it('lists 50 files and counts the rest', () => {
    const text = conflictPrompt(about, state({ files: Array.from({ length: 53 }, (_, index) => file(`f${index}`)) }));
    expect(text.match(/^- f/gm)).toHaveLength(50);
    expect(text).toContain('Files in conflict (53):');
    expect(text).toContain('- f49 (both changed)\nand 3 more\n');
  });
});
