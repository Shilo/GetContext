import { describe, expect, it } from 'vitest';
import type { CommitRow } from '../review-client';
import { keepSelected, olderHistory, renewHistory } from './history-list';

const commit = (oid: string, parents: string[] = ['p']): CommitRow =>
  ({ oid, parents, author_name: 'A', author_email: '', authored_at: 1, subject: oid });
const page = (oids: string[], next: number | null = null) => ({ tip: oids[0] ?? null, commits: oids.map((oid) => commit(oid)), next_offset: next });
const oids = (list: { commits: CommitRow[] }) => list.commits.map((item) => item.oid);

describe('the History list', () => {
  const first = renewHistory(undefined, page(['c', 'b'], 2));
  const loaded = olderHistory(first, { ...page(['b', 'a']), next_offset: 4 });

  it('puts a new commit on top and keeps what was loaded', () => {
    expect(oids(loaded)).toEqual(['c', 'b', 'a']);
    const renewed = renewHistory(loaded, page(['d', 'c'], 2));
    expect(oids(renewed)).toEqual(['d', 'c', 'b', 'a']);
    expect(renewed.next).toBe(5);
    expect(renewed.commits[1]).toBe(loaded.commits[0]);
    expect(keepSelected(loaded.commits[2], loaded, renewed)).toBe(loaded.commits[2]);
  });

  it('starts over after a rewrite or a merge', () => {
    expect(renewHistory(loaded, page(['x', 'b'], 2))).toMatchObject({ next: 2, commits: [{ oid: 'x' }, { oid: 'b' }] });
    const merge = { ...page(['m', 'c'], 2), commits: [commit('m', ['c', 'z']), commit('c')] };
    expect(oids(renewHistory(loaded, merge))).toEqual(['m', 'c']);
  });

  it('lets go of a selected commit only when the branch dropped it', () => {
    const undone = renewHistory(loaded, page(['b', 'a']));
    expect(keepSelected(loaded.commits[0], loaded, undone)?.oid).toBe('b');
    const deep = loaded.commits[2];
    expect(keepSelected(deep, loaded, renewHistory(loaded, page(['x', 'b'], 2)))).toBe(deep);
    expect(keepSelected(undefined, undefined, first)?.oid).toBe('c');
  });
});
