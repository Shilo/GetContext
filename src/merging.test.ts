import { describe, expect, it, vi } from 'vitest';
import type { CheckoutStatus } from './client';
import type { IntegrateClient, MergeIntoPreview, MergePreview, MergeResult } from './integrate-client';
import { intoProblem, Merging, updateHelps } from './merging.svelte';
import { WriteRunner } from './write-runner.svelte';

const status = (over: Partial<CheckoutStatus> = {}): CheckoutStatus => ({
  branch: 'topic', head: 'a1', hasRemote: true, upstream: null, ahead: 0, behind: 0,
  operation: null, locked: false, upstreamGone: false, publish: false, stashCount: 0, files: [], ...over,
});
const preview = (over: Partial<MergePreview> = {}): MergePreview => ({
  sourceName: 'main', sourceOid: 'm1', commits: [], more: false, commitCount: 3, conflicts: [], fastForward: false, upToDate: false,
  dirty: [], blocked: null, mergeBlocked: null, ...over,
});
const intoPreview = (over: Partial<MergeIntoPreview> = {}): MergeIntoPreview => ({
  ...preview({ sourceName: 'topic' }), targetOid: 'm1', targetCheckoutId: 'main', targetPath: 'C:\\main', uncommitted: 0, ...over,
});
const result = (over: Partial<MergeResult> = {}): MergeResult =>
  ({ state: 'done', head: 'b1', message: null, undo: 'token', targetCheckoutId: null, targetPath: null, ...over });

function setup() {
  let shown = status();
  let notice = 0;
  const client = {
    mergePreview: vi.fn<IntegrateClient['mergePreview']>(async () => preview()),
    merge: vi.fn<IntegrateClient['merge']>(async () => result()),
    mergeIntoPreview: vi.fn<IntegrateClient['mergeIntoPreview']>(async () => intoPreview()),
    mergeInto: vi.fn<IntegrateClient['mergeInto']>(async () => result({ targetCheckoutId: 'main' })),
    undoMerge: vi.fn<IntegrateClient['undoMerge']>(async () => ({ head: 'a1' })),
  };
  const host = {
    current: vi.fn(() => 'a'), branches: vi.fn(async () => ['main', 'topic', 'other']),
    say: vi.fn((_id: string, _text: string, _options?: object) => ++notice), unsay: vi.fn(), stopped: vi.fn(), commit: vi.fn(), withdraw: vi.fn(),
    cleanup: vi.fn(() => ({ label: 'Clean up', run: () => {} })),
  };
  const refresh = vi.fn();
  const writes = new WriteRunner({ refresh, failed: vi.fn(), stopped: vi.fn() });
  const merging = new Merging({ client, writes, status: () => shown, ...host });
  return { client, host, refresh, writes, merging, said: () => host.say.mock.calls.map(([, text]) => text), show: (over: Partial<CheckoutStatus>) => { shown = status(over); } };
}

describe('updating from the base branch', () => {
  it('merges at once what was previewed when nothing is in the way, and can take it back', async () => {
    const { client, merging, said } = setup();
    await merging.start('a', { kind: 'base' });
    expect(client.merge.mock.calls).toEqual([['a', { head: 'a1', branch: 'topic' }, 'm1', 'main', 'merge']]);
    expect(said()).toEqual(['Updated from main: 3 commits.']);
    expect(merging.ask).toBeUndefined();
    await merging.undo('a');
    expect(client.undoMerge.mock.calls).toEqual([['a', 'token']]);
    expect(said().at(-1)).toBe('The merge was undone.');
    expect(merging.canUndo('a')).toBe(false);
  });

  it('says when there is nothing to bring in', async () => {
    const { client, merging, said } = setup();
    client.mergePreview.mockResolvedValueOnce(preview({ upToDate: true }));
    await merging.start('a', { kind: 'base' });
    expect(said()).toEqual(['Already up to date with main.']);
    expect(client.merge).not.toHaveBeenCalled();
  });

  it.each([{ conflicts: ['a.ts'] }, { dirty: ['a.ts'] }, { blocked: 'A rebase is not finished.' }, { mergeBlocked: 'Only fast-forward.' }])('asks first with %o', async (over) => {
    const { client, merging } = setup();
    client.mergePreview.mockResolvedValueOnce(preview(over));
    await merging.start('a', { kind: 'base' });
    expect(client.merge).not.toHaveBeenCalled();
    expect(merging.ask?.preview).toMatchObject(over);
  });

  it('opens no dialog over another checkout after waiting for the last write', async () => {
    const { host, merging, writes } = setup();
    vi.spyOn(writes, 'settled').mockImplementation(async () => { host.current.mockReturnValue('b'); });
    await merging.start('a', { kind: 'branch', name: 'other' }, { confirm: true });
    host.current.mockReturnValue('a');
    await merging.openInto('a', 'main');
    expect(merging.ask).toBeUndefined();
    expect(merging.into).toBeUndefined();
  });

  it('keeps a failed merge’s reason on screen while the folder is read again', async () => {
    const { client, merging, writes } = setup();
    await merging.openInto('a', 'main');
    client.mergeInto.mockRejectedValueOnce(new Error('A hook said no.'));
    let go = () => {};
    vi.spyOn(writes, 'settled').mockReturnValue(new Promise((resolve) => { go = resolve; }));
    const confirmed = merging.confirmInto('merge');
    await vi.waitFor(() => expect(merging.into?.error).toBe('A hook said no.'));
    go();
    await confirmed;
    expect(merging.into).toMatchObject({ error: 'A hook said no.', preview: { targetOid: 'm1' } });
  });

  it('opens no dialog about a checkout that is no longer on screen', async () => {
    const { client, host, merging, said } = setup();
    client.mergePreview.mockResolvedValueOnce(preview({ conflicts: ['a.ts'] }));
    host.current.mockReturnValue('b');
    await merging.start('a', { kind: 'base' });
    expect(merging.ask).toBeUndefined();
    expect(said()[0]).toContain('nothing changed');
  });

  it('hands a merge that stopped over to the review, with what the hook said', async () => {
    const { client, host, merging } = setup();
    client.mergePreview.mockResolvedValueOnce(preview({ conflicts: ['a.ts'] }));
    client.merge.mockResolvedValueOnce(result({ state: 'conflicts', undo: null }));
    await merging.start('a', { kind: 'base' });
    await merging.confirm('merge');
    expect(merging.ask).toBeUndefined();
    expect(host.stopped.mock.calls).toEqual([['a', null]]);
    client.merge.mockResolvedValueOnce(result({ state: 'stopped', message: 'A hook stopped it.' }));
    await merging.start('a', { kind: 'base' });
    expect(host.stopped.mock.calls.at(-1)).toEqual(['a', 'A hook stopped it.']);
    expect(merging.canUndo('a')).toBe(false);
  });

  it('keeps a refusal in the dialog that caused it', async () => {
    const { client, merging, said } = setup();
    await merging.start('a', { kind: 'branch', name: 'other' }, { confirm: true });
    client.merge.mockRejectedValueOnce(new Error('This folder changed.'));
    await merging.confirm('merge');
    expect(merging.ask?.error).toBe('This folder changed.');
    expect(said()).toEqual([]);
  });
});

describe('merging another branch', () => {
  it('offers every branch but this one, and always asks', async () => {
    const { client, merging } = setup();
    await merging.choose('a');
    expect(merging.ask?.branches).toEqual(['main', 'other']);
    await merging.start('a', { kind: 'branch', name: 'other' }, { confirm: true });
    expect(client.merge).not.toHaveBeenCalled();
    expect(merging.ask).toMatchObject({ source: { name: 'other' }, preview: { commitCount: 3 } });
  });
});

describe('merging into the base branch', () => {
  it('sends the target that was previewed, keeps both folders busy and offers cleanup', async () => {
    const { client, host, refresh, writes, merging, said } = setup();
    client.mergeInto.mockImplementationOnce(async () => {
      expect([writes.busy('a')?.kind, writes.busy('main')?.kind]).toEqual(['merge', 'merge']);
      return result({ targetCheckoutId: 'main' });
    });
    await merging.openInto('a', 'main');
    await merging.confirmInto('merge');
    expect(client.mergeInto.mock.calls).toEqual([['a', { head: 'a1', branch: 'topic' }, 'main', 'm1', 'merge']]);
    expect(new Set(refresh.mock.calls.flat())).toEqual(new Set(['a', 'main']));
    expect(said()).toEqual(['Merged topic into main: 3 commits.']);
    expect(host.say.mock.calls[0][2]).toMatchObject({ action: { label: 'Undo' }, second: { label: 'Clean up' } });
  });

  it('leaves a squash in the other folder’s commit form, and Undo there takes the message back', async () => {
    const { client, host, merging } = setup();
    client.mergeInto.mockResolvedValueOnce(result({ state: 'staged', message: 'Add search', head: 'm1', targetCheckoutId: 'main' }));
    await merging.openInto('a', 'main');
    await merging.confirmInto('squash');
    expect(host.commit.mock.calls).toEqual([['main', 'Add search']]);
    expect(merging.canUndo('a')).toBe(false);
    await merging.undo('main');
    expect(client.undoMerge.mock.calls).toEqual([['a', 'token']]);
    expect(host.withdraw.mock.calls).toEqual([['main', 'Add search']]);
  });

  it('shows the merge as it is now after a refusal, with the reason', async () => {
    const { client, merging } = setup();
    await merging.openInto('a', 'main');
    client.mergeInto.mockRejectedValueOnce(new Error('main has new commits.'));
    client.mergeIntoPreview.mockResolvedValueOnce(intoPreview({ targetOid: 'm2' }));
    await merging.confirmInto('merge');
    expect(merging.into).toMatchObject({ error: 'main has new commits.', preview: { targetOid: 'm2' } });
  });

  it('refuses while the other folder is busy', async () => {
    const { client, writes, merging } = setup();
    await merging.openInto('a', 'main');
    let release!: () => void;
    const other = writes.run('main', 'fetch', () => new Promise<void>((resolve) => { release = resolve; }));
    await merging.confirmInto('merge');
    expect(client.mergeInto).not.toHaveBeenCalled();
    expect(merging.into?.error).toContain('folder that has main');
    release();
    await other;
  });

  it('knows when updating first helps, and that a squash needs a folder', () => {
    expect(updateHelps(intoPreview({ blocked: 'Conflicts.', conflicts: ['a.ts'] }))).toBe(true);
    expect(updateHelps(intoPreview({ blocked: 'No folder.', targetPath: null }))).toBe(true);
    expect(updateHelps(intoPreview({ blocked: 'A rebase is not finished.' }))).toBe(false);
    expect(intoProblem(intoPreview({ targetCheckoutId: null }), 'main', 'squash')).toContain('main');
    expect(intoProblem(intoPreview({ mergeBlocked: 'Only fast-forward.' }), 'main', 'squash')).toBeUndefined();
    expect(intoProblem(intoPreview({ mergeBlocked: 'Only fast-forward.' }), 'main', 'merge')).toBe('Only fast-forward.');
  });
});

it('stops offering Undo once the branch has another commit', async () => {
  const { host, merging } = setup();
  await merging.start('a', { kind: 'base' });
  // A read from before the merge says nothing about it.
  merging.follow('a', status({ head: 'a1' }));
  expect(merging.canUndo('a')).toBe(true);
  merging.follow('a', status({ head: 'b1' }));
  merging.follow('a', status({ head: 'c1' }));
  expect(merging.canUndo('a')).toBe(false);
  expect(host.unsay.mock.calls).toEqual([[1]]);
});
