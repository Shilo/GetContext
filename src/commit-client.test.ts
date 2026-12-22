import { describe, expect, it } from 'vitest';
import type { CheckoutStatus, FileChange } from './client';
import { decodeOutcome, decodePreview, groupFiles, selectionOf } from './commit-client';

function response(metadata: unknown, text = ''): ArrayBuffer {
  const head = new TextEncoder().encode(JSON.stringify(metadata));
  const body = new TextEncoder().encode(text);
  const bytes = new Uint8Array(4 + head.length + body.length);
  new DataView(bytes.buffer).setUint32(0, head.length, true);
  bytes.set(head, 4);
  bytes.set(body, 4 + head.length);
  return bytes.buffer;
}

const path = [97];
const file = (size: number, extra = {}) => ({ path, staged: false, content: 'text', size: 9, patches: [{ source: 'unstaged', size }], ...extra });

describe('a prepared commit', () => {
  it('gives each file its own patch', () => {
    const preview = decodePreview(response({ id: 3, files: [file(3), file(2)] }, '+a\n+b'));
    expect(preview.files.map(({ patches }) => patches[0].text)).toEqual(['+a\n', '+b']);
  });

  it('accepts files without text, and refuses a text file whose patch is missing', () => {
    const binary = file(0, { content: 'binary', patches: [] });
    expect(decodePreview(response({ id: 3, files: [binary] })).files[0].content).toBe('binary');
    expect(() => decodePreview(response({ id: 3, files: [{ ...binary, content: 'text' }] }))).toThrow('incomplete');
    expect(() => decodePreview(response({ id: 3, files: [file(3)] }, '+a\nmore'))).toThrow('incomplete');
    expect(() => decodePreview(response({ id: 3, files: [file(30)] }, '+a\n'))).toThrow('incomplete');
  });

  it('has no confirmation when files can’t be committed', () => {
    const problems = [{ path, reason: 'It is a submodule.' }];
    expect(decodePreview(response({ id: null, files: [], problems })).problems).toEqual(problems);
    expect(() => decodePreview(response({ id: null, files: [], problems: [] }))).toThrow('incomplete');
  });

  it('comes back with the version a hook formatted', () => {
    const change = { state: 'hookChanged', reason: 'Formatted.', output: '', paths: [path] };
    const outcome = decodeOutcome(response({ ...change, preview: { id: 4, files: [file(3)] } }, '+a\n'));
    expect(outcome).toMatchObject({ state: 'hookChanged', preview: { id: 4, files: [{ patches: [{ text: '+a\n' }] }] } });
    expect(decodeOutcome(response({ ...change, preview: null }))).toMatchObject({ preview: null });
  });
});

describe('the files a commit offers', () => {
  const change = (name: string, index: string, worktree: string, kind: FileChange['kind'] = 'ordinary'): FileChange => ({ path: name, index, worktree, kind });
  const status = (files: FileChange[]) => ({ files }) as CheckoutStatus;

  it('leaves out conflicts and nested worktrees', () => {
    const files = groupFiles(status([change('a', '', 'M'), change('b', 'U', 'U', 'conflict'), change('.claude/worktrees/x/', '?', '?', 'untracked')]));
    expect(files.map((item) => item.path)).toEqual(['a']);
  });

  it('takes the file on disk when a hook changed one that was only staged', () => {
    const files = groupFiles(status([change('a', 'M', '')]));
    expect(selectionOf(files, ['a'])).toMatchObject([{ staged: true }]);
    expect(selectionOf(files, ['a'], ['a'])).toMatchObject([{ staged: false, file: { path: 'a' } }]);
  });
});
