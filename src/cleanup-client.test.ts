import { describe, expect, it } from 'vitest';
import { canSelect, formatBytes, label, matches, measured, sections, type Item } from './cleanup-client';

const tree: Item = {
  id: 'one', kind: 'worktree', path: 'D:\\Agents\\one', repository: 'C:\\projects\\web', branch: 'topic',
  oid: '11'.repeat(20), base: 'main', bytes: 16_384, files: 4, partial: false, quiet_secs: 172800,
  updated_secs: null, origin: null, eligible: false, reason: 'Ignored paths', checkout_id: null, related: [],
};

describe('cleanup inventory', () => {
  it('counts the containing worktree once, flags partial data and excludes branch names', () => {
    const build: Item = { ...tree, id: 'output', kind: 'build', bytes: 4096, eligible: true };
    const unmatched: Item = { ...tree, id: 'old', kind: 'leftover', bytes: 2048, partial: true };
    const items: Item[] = [tree, build, unmatched, { ...tree, id: 'topic', kind: 'branch', bytes: null }];
    expect(measured(items)).toEqual({ bytes: 18432, count: 2, partial: true });
    expect(formatBytes(16384)).toBe('16 KiB');
    expect(sections(items, '').eligible).toEqual([build]);
  });

  it('never offers a protected, partial, unmatched or primary folder for selection', () => {
    expect(canSelect(tree)).toBe(false);
    expect(canSelect({ ...tree, eligible: true, partial: true })).toBe(false);
    expect(canSelect({ ...tree, eligible: true, kind: 'leftover' })).toBe(false);
    expect(canSelect({ ...tree, eligible: true, kind: 'repository' })).toBe(false);
    const copy: Item = { ...tree, kind: 'repository', related: ['C:\\dev\\web'] };
    expect(sections([copy], '').kept[0].title).toBe('Possible extra copies');
  });

  it('keeps display hints separate from Git evidence and searches across fields', () => {
    const item = { ...tree, origin: { tool: 'Codex', evidence: 'Recorded thread', session: '0abc' } };
    expect(matches(item, 'wEB 0ab CODEX')).toBe(true);
    expect(matches(item, 'ignored agents')).toBe(true);
    expect(sections([item], 'codex').eligible).toHaveLength(0);
    expect(label({ ...tree, branch: null })).toBe('one · Detached');
  });

  it('sorts largest first per action, independent of scan order', () => {
    const a = { ...tree, eligible: true };
    const b = { ...tree, eligible: true, bytes: 36000, id: 'two' };
    const items = [a, b];
    expect(sections(items, '').eligible).toEqual([b, a]);
    expect(items).toEqual([a, b]);
  });
});
