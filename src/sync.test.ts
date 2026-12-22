import { describe, expect, it, vi } from 'vitest';
import type { CheckoutStatus } from './client';
import { divergedText } from './review-client';
import type { ReviewClient } from './review-client';
import { Sync } from './sync.svelte';
import { WriteRunner } from './write-runner.svelte';

const status = (over: Partial<CheckoutStatus> = {}): CheckoutStatus => ({
  branch: 'topic', head: 'a1', hasRemote: true, upstream: 'origin/topic', ahead: 1, behind: 0,
  operation: null, locked: false, upstreamGone: false, publish: false, stashCount: 0, files: [], ...over,
});

function setup() {
  let now: CheckoutStatus | undefined = status();
  const client = {
    fetch: vi.fn<ReviewClient['fetch']>(async () => {}),
    sync: vi.fn<ReviewClient['sync']>(async () => {}),
    reviewSyncTarget: vi.fn<ReviewClient['reviewSyncTarget']>(async () => 'token-1'),
    replacedCommits: vi.fn<ReviewClient['replacedCommits']>(async () => ({ upstream: 'origin/topic', oid: 'b1', commits: [], more: false })),
    cancelSync: vi.fn<ReviewClient['cancelSync']>(async () => {}),
  };
  const host = { done: vi.fn(), failed: vi.fn(), diverged: vi.fn() };
  const writeHost = { refresh: vi.fn(), failed: vi.fn(), stopped: vi.fn() };
  const writes = new WriteRunner(writeHost);
  const sync = new Sync({ client, writes, status: () => now, ...host });
  return { client, host, writeHost, writes, sync, show: (next: CheckoutStatus | undefined) => { now = next; } };
}

describe('sync', () => {
  it('pushes against the remote state that was on screen, read once', async () => {
    const { client, host, sync } = setup();
    await sync.review('a');
    await sync.push('a');
    expect(client.reviewSyncTarget).toHaveBeenCalledOnce();
    expect(client.sync.mock.calls[0].slice(0, 3)).toEqual(['a', 'push', 'token-1']);
    expect(host.done.mock.calls).toEqual([['a', 'push']]);
  });

  it('reads the token again for a newer status, and after a failed read', async () => {
    const { client, host, sync, show } = setup();
    client.reviewSyncTarget.mockRejectedValueOnce(new Error('The remote has changed.'));
    await sync.pull('a');
    expect(host.failed.mock.calls).toEqual([['a', 'The remote has changed.']]);
    expect(client.sync).not.toHaveBeenCalled();
    await sync.pull('a');
    expect(client.sync.mock.calls[0].slice(0, 3)).toEqual(['a', 'pull_fast_forward', 'token-1']);
    show(status({ head: 'a2' }));
    await sync.pull('a');
    expect(client.reviewSyncTarget).toHaveBeenCalledTimes(3);
    show(undefined);
    await sync.pull('a');
    expect(client.sync).toHaveBeenCalledTimes(2);
  });

  it('offers the choice when a push is refused because both sides changed', async () => {
    const { client, host, sync } = setup();
    client.sync.mockRejectedValueOnce('diverged: The remote has commits you don’t have.');
    await sync.push('a');
    expect(host.diverged.mock.calls).toEqual([['a', 'The remote has commits you don’t have.']]);
    expect(host.failed).not.toHaveBeenCalled();
  });

  it('force pushes with the token read before the list, and hands a failure to the dialog', async () => {
    const { client, host, sync } = setup();
    const order: string[] = [];
    client.reviewSyncTarget.mockImplementation(async () => { order.push('token'); return 'token-2'; });
    client.replacedCommits.mockImplementation(async () => { order.push('list'); return { upstream: 'origin/topic', oid: 'b1', commits: [], more: false }; });
    const replacement = await sync.replacement('a');
    expect(order).toEqual(['token', 'list']);
    expect(await sync.forcePush('a', replacement)).toBeUndefined();
    expect(client.sync.mock.calls[0].slice(0, 3)).toEqual(['a', 'force_push', 'token-2']);
    client.sync.mockRejectedValueOnce('The remote has changed.');
    expect(await sync.forcePush('a', replacement)).toBe('The remote has changed.');
    expect(host.failed).not.toHaveBeenCalled();
  });

  it('shows progress and stops through the client', async () => {
    const { client, host, writeHost, writes, sync } = setup();
    let fail = (_: string) => {};
    client.fetch.mockImplementation((_id, progress) => {
      progress({ stage: 'transferring', percent: 30 });
      return new Promise((_, reject) => { fail = reject; });
    });
    const running = sync.fetch('a');
    expect(writes.busy('a')).toEqual({ kind: 'fetch', percent: 30 });
    await sync.stop('a');
    expect(client.cancelSync.mock.calls).toEqual([['a']]);
    fail('Stopped.');
    await running;
    expect(writeHost.stopped.mock.calls).toEqual([['a']]);
    expect(host.failed).not.toHaveBeenCalled();
    expect(host.done).not.toHaveBeenCalled();
  });
});

describe('a refused push', () => {
  it('is told apart by its marker, which is not shown', () => {
    expect(divergedText('diverged: The remote has other commits.')).toBe('The remote has other commits.');
    expect(divergedText('The branches diverged: fetch first.')).toBeUndefined();
  });
});
