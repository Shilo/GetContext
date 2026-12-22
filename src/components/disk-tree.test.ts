import { describe, expect, it } from 'vitest';
import type { FileChange } from '../client';
import { bytesOf, textOf } from '../review-client';
import type { TreeEntry } from '../review-client';
import { onDisk, onlyOnDisk } from './disk-tree';

const entry = (name: string, kind: TreeEntry['kind'] = 'file'): TreeEntry => ({ name: bytesOf(name), oid: 'a', mode: 0, kind });
const change = (path: string, change: Partial<FileChange> = {}): FileChange => ({ path, index: '', worktree: 'M', kind: 'ordinary', ...change });
const names = (entries: TreeEntry[]) => entries.map((item) => `${textOf(item.name)}${item.kind === 'directory' ? '/' : ''}${onlyOnDisk(item) ? ' new' : ''}`);

describe('the files on disk', () => {
  const root = [entry('README.md'), entry('src', 'directory')];
  const files = [
    change('docs/plan/next.md', { index: '?', worktree: '?', kind: 'untracked' }),
    change('src/new.ts', { index: '?', worktree: '?', kind: 'untracked' }),
    change('README.md', { worktree: 'D' }),
    change('src/a.ts'),
    change('src/moved.ts', { index: 'R', worktree: '', kind: 'rename', previousPath: 'src/old.ts' }),
  ];

  it('adds new files and folders and leaves out deleted ones', () => {
    expect(names(onDisk(root, [], files))).toEqual(['docs/ new', 'src/']);
    expect(names(onDisk([], bytesOf('docs'), files))).toEqual(['plan/ new']);
    expect(names(onDisk([entry('a.ts'), entry('old.ts')], bytesOf('src'), files))).toEqual(['a.ts', 'moved.ts new', 'new.ts new']);
  });

  it('keeps a file that was deleted in the index and written again', () => {
    const again = [change('README.md', { index: 'D', worktree: '' }), change('README.md', { index: '?', worktree: '?', kind: 'untracked' })];
    expect(names(onDisk(root, [], again))).toEqual(['README.md', 'src/']);
  });
});
