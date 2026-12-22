import { describe, expect, it, vi } from 'vitest';
import type { CheckoutStatus, GitOperation } from './client';
import type { IntegrateClient, OperationState } from './integrate-client';
import { Operations } from './operations.svelte';
import { WriteRunner } from './write-runner.svelte';

const status = (operation: GitOperation | null = 'merge'): CheckoutStatus => ({
  branch: 'topic', head: 'a1', hasRemote: true, upstream: null, ahead: 0, behind: 0,
  operation, locked: false, upstreamGone: false, publish: false, stashCount: 0, files: [],
});
const conflict = { path: 'a.ts', kind: 'both_modified', markers: true, resolved: false, binary: false, identity: 'v1', detail: null } as const;
const state = (over: Partial<OperationState> = {}): OperationState => ({
  operation: 'merge', sourceName: 'main', targetName: 'topic', thisSide: 'topic', otherSide: 'main', step: null, steps: null,
  files: [conflict], canContinue: false, canSkip: false, canAbort: true, message: null, note: null, ...over,
});
const settle = () => new Promise((resolve) => setTimeout(resolve));

function setup() {
  const shown = status();
  const client = {
    operationState: vi.fn<IntegrateClient['operationState']>(async () => state()),
    resolveConflict: vi.fn<IntegrateClient['resolveConflict']>(async () => state({ files: [], canContinue: true })),
    continueOperation: vi.fn<IntegrateClient['continueOperation']>(async () => ({ state: 'done', head: 'b1', message: null, operation: null })),
    skipOperation: vi.fn<IntegrateClient['skipOperation']>(async () => ({ state: 'conflicts', head: 'a1', message: null, operation: state({ step: 2 }) })),
    abortOperation: vi.fn<IntegrateClient['abortOperation']>(async () => ({ state: 'done', head: 'a0', message: null, operation: null })),
  };
  const ended = vi.fn();
  const stopped = vi.fn();
  const writes = new WriteRunner({ refresh: vi.fn(), failed: vi.fn(), stopped: vi.fn() });
  return { shown, client, ended, stopped, writes, operations: new Operations({ client, writes, status: () => shown, ended, stopped }) };
}

describe('an unfinished operation', () => {
  it('is read once for each status that shows one, and never for a clean one', async () => {
    const { shown, client, operations } = setup();
    operations.follow('a', status(null));
    expect(client.operationState).not.toHaveBeenCalled();
    operations.follow('a', shown);
    operations.follow('a', shown);
    await settle();
    expect(client.operationState).toHaveBeenCalledOnce();
    expect(operations.get('a')).toMatchObject({ reading: false, state: { operation: 'merge' } });
    operations.follow('a', status());
    expect(client.operationState).toHaveBeenCalledTimes(2);
    operations.follow('a', status(null));
    await settle();
    expect(operations.get('a')).toBeUndefined();
  });

  it('settles a file at the version that was read, and shows a refusal in place', async () => {
    const { client, operations } = setup();
    await operations.resolve('a', conflict, 'other');
    expect(client.resolveConflict.mock.calls).toEqual([['a', 'a.ts', 'other', 'v1', { head: 'a1', branch: 'topic' }]]);
    expect(operations.get('a')?.state?.canContinue).toBe(true);
    client.resolveConflict.mockRejectedValueOnce(new Error('a.ts changed.'));
    await operations.resolve('a', conflict, 'this');
    expect(operations.get('a')).toMatchObject({ said: 'a.ts changed.', state: { canContinue: true } });
  });

  it('reports a step that did not finish it, for a user who is elsewhere', async () => {
    const { shown, client, stopped, operations } = setup();
    operations.follow('a', shown);
    await settle();
    await operations.finish('a', 'skip');
    client.continueOperation.mockRejectedValueOnce(new Error('A hook stopped it.'));
    await operations.finish('a', 'continue');
    expect(stopped.mock.calls).toEqual([['a', expect.stringContaining('main')], ['a', 'A hook stopped it.']]);
  });

  it('keeps what a hook said until the next step, and says when it is over', async () => {
    const { shown, client, ended, operations } = setup();
    operations.follow('a', shown);
    await settle();
    client.continueOperation.mockResolvedValueOnce({ state: 'stopped', head: 'a1', message: 'A hook stopped it.', operation: state({ files: [], canContinue: true }) });
    await operations.finish('a', 'continue');
    expect(operations.get('a')?.said).toBe('A hook stopped it.');
    // The refresh after the write brings a new status: the message stays through it.
    operations.follow('a', status());
    await settle();
    expect(operations.get('a')?.said).toBe('A hook stopped it.');
    expect(ended).not.toHaveBeenCalled();
    await operations.finish('a', 'continue');
    expect(ended).toHaveBeenCalledExactlyOnceWith('a', 'finished', expect.objectContaining({ operation: 'merge' }), null);
    expect(operations.get('a')?.said).toBeUndefined();
  });

  it('goes on to the next conflicts of a rebase', async () => {
    const { ended, operations } = setup();
    await operations.finish('a', 'skip');
    expect(operations.get('a')?.state?.step).toBe(2);
    expect(ended).not.toHaveBeenCalled();
  });

  it('leaves a refused abort to its question', async () => {
    const { shown, client, ended, writes, operations } = setup();
    operations.follow('a', shown);
    await settle();
    client.abortOperation.mockRejectedValueOnce(new Error('Git is busy.'));
    expect(await operations.abort('a')).toBe('Git is busy.');
    expect(operations.get('a')?.said).toBeUndefined();
    let release!: () => void;
    const other = writes.run('a', 'fetch', () => new Promise<void>((resolve) => { release = resolve; }));
    expect(await operations.abort('a')).toBe('Another action is still running in this checkout. Try again when it’s done.');
    release();
    await other;
    expect(await operations.abort('a')).toBeUndefined();
    expect(ended.mock.calls[0].slice(0, 2)).toEqual(['a', 'aborted']);
  });

  it('drops a read that a newer answer overtook', async () => {
    const { shown, client, operations } = setup();
    let answer!: (value: OperationState) => void;
    client.operationState.mockReturnValueOnce(new Promise((resolve) => { answer = resolve; }));
    operations.follow('a', shown);
    await operations.resolve('a', conflict, 'other');
    answer(state());
    await settle();
    expect(operations.get('a')?.state?.canContinue).toBe(true);
  });
});
