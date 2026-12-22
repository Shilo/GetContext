import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CheckoutStatus } from './client';
import { commitWork, offerMessage } from './commit-drafts';
import { refusalOf } from './history-client';
import { HistoryWrites } from './history-writes.svelte';
import type { HistoryHost } from './history-writes.svelte';
import { Notices } from './notices.svelte';
import { WriteRunner } from './write-runner.svelte';

const seen = { head: 'h', branch: 'x' };
const commit = { oid: 'c', subject: 'Add a cart' };
const status = (over: Partial<CheckoutStatus>): CheckoutStatus => ({
  branch: 'x', head: 'h', upstream: 'origin/x', ahead: 1, behind: 0, hasRemote: true, operation: null, locked: false,
  upstreamGone: false, publish: false, stashCount: 0, files: [], ...over,
});

let checkoutId = '';
let next = 0;
beforeEach(() => { checkoutId = `checkout-${next++}`; });

function setup(over: Partial<HistoryHost> = {}) {
  const notices = new Notices();
  const failed = vi.fn();
  const host = {
    client: { revert: vi.fn(async () => ({ state: 'done' as const, head: 'r' })) },
    commits: { undoLast: vi.fn(async (_id: string, oid: string) => ({ oid, parent: 'p', message: 'Add a cart\n\nWhy.' })) },
    writes: new WriteRunner({ refresh: async () => {}, failed, stopped: () => {} }),
    notices, undone: vi.fn(), ask: vi.fn(async () => true), conflicts: vi.fn(), ...over,
  };
  return { host, failed, texts: () => notices.list.map(({ text }) => text), writes: new HistoryWrites(host) };
}

describe('undoing the last commit', () => {
  it('puts the message into the commit form and says so', async () => {
    const { host, writes, texts } = setup();
    await writes.undoLast(checkoutId, commit);
    expect(host.commits.undoLast).toHaveBeenCalledExactlyOnceWith(checkoutId, 'c');
    expect(host.undone).toHaveBeenCalledExactlyOnceWith(checkoutId, 'c');
    expect(commitWork(checkoutId)).toMatchObject({ subject: 'Add a cart', body: 'Why.' });
    expect(texts()[0]).toContain('its message is in the commit form');
  });

  it('keeps what is written in the form', async () => {
    const { writes, texts } = setup();
    offerMessage(checkoutId, 'My own words');
    await writes.undoLast(checkoutId, commit);
    expect(commitWork(checkoutId)).toMatchObject({ subject: 'My own words', body: '' });
    expect(texts()[0]).toContain('keeps the text you wrote');
  });

  it('changes nothing on screen when it fails', async () => {
    const { host, failed, writes, texts } = setup({ commits: { undoLast: async () => { throw new Error('It was pushed.'); } } });
    await writes.undoLast(checkoutId, commit);
    expect(failed).toHaveBeenCalledOnce();
    expect(host.undone).not.toHaveBeenCalled();
    expect(texts()).toEqual([]);
  });
});

describe('reverting a commit', () => {
  it('asks nothing, and offers Undo until the revert is pushed', async () => {
    const { host, writes, texts } = setup();
    await writes.revert(checkoutId, seen, commit);
    expect(host.ask).not.toHaveBeenCalled();
    expect(texts()).toEqual(['Reverted “Add a cart” with a new commit.']);
    // A read that started before the revert must not take the offer away.
    writes.settle(checkoutId, status({ head: 'h' }));
    writes.settle(checkoutId, status({ head: 'r', ahead: 2 }));
    expect(texts()).toHaveLength(1);
    writes.settle(checkoutId, status({ head: 'r', ahead: 0 }));
    expect(texts()).toEqual([]);
  });

  it('takes the offer away when the branch moves on', async () => {
    const { writes, texts } = setup();
    await writes.revert(checkoutId, seen, commit);
    writes.settle(checkoutId, status({ head: 'r' }));
    writes.settle(checkoutId, status({ head: 'newer' }));
    expect(texts()).toEqual([]);
  });

  it('undoes the revert, not the commit', async () => {
    const { host, writes, texts } = setup();
    await writes.revert(checkoutId, seen, commit);
    host.notices.list[0].action!.run();
    await vi.waitFor(() => expect(host.commits.undoLast).toHaveBeenCalledExactlyOnceWith(checkoutId, 'r'));
    await vi.waitFor(() => expect(texts()).toEqual(['The revert commit is gone. The changes it made are now uncommitted.']));
  });

  it('goes into conflicts only after a yes', async () => {
    const message = 'This will conflict.';
    const revert = vi.fn(async (_id: string, _seen: unknown, _oid: string, allow?: boolean) => {
      if (!allow) throw new Error(`conflicts:${JSON.stringify({ message, files: ['a.ts'] })}`);
      return { state: 'conflicts' as const, head: 'h' };
    });
    const no = setup({ client: { revert }, ask: vi.fn(async () => false) });
    await no.writes.revert(checkoutId, seen, commit);
    expect(no.host.ask).toHaveBeenCalledExactlyOnceWith(checkoutId, { kind: 'conflicts', message, files: ['a.ts'] }, commit);
    expect([revert.mock.calls.length, no.texts()]).toEqual([1, []]);
    const yes = setup({ client: { revert } });
    await yes.writes.revert(checkoutId, seen, commit);
    expect(revert).toHaveBeenLastCalledWith(checkoutId, seen, 'c', true);
    expect(yes.host.conflicts).toHaveBeenCalledExactlyOnceWith(checkoutId);
    expect(yes.texts()[0]).toContain('stopped at conflicts');
  });
});

it('reads the files out of a refusal, and leaves other errors alone', () => {
  expect(refusalOf('blocked:{"message":"In the way.","files":["a\\nb"]}')).toEqual({ kind: 'blocked', message: 'In the way.', files: ['a\nb'] });
  expect(refusalOf('Git failed.')).toBeUndefined();
  expect(refusalOf('conflicts: none')).toBeUndefined();
});
