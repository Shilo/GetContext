import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Checkout, Repository } from './client';
import type { WorkSummary } from './recent-work';
import { WorkQueue } from './work-queue.svelte';

const checkout = (id: string, main = false): Checkout =>
  ({ id, path: id, branch: 'main', head: 'a', main, locked: false, available: true, tool: null });
const repository = (id: string, checkouts: Checkout[], change: Partial<Repository> = {}): Repository =>
  ({ id, name: id, path: id, rootIds: [1], available: true, hidden: false, checkouts, ...change });
const summary = (checkoutId: string): WorkSummary =>
  ({ checkoutId, branch: 'main', head: 'a', toReview: 1, uncommitted: 0, firstUncommitted: null, subject: null, lastChanged: 1 });

let paused = false;
beforeEach(() => { vi.useFakeTimers(); paused = false; });
afterEach(() => { vi.useRealTimers(); });

function queue(fails: string[] = []) {
  const reads: string[][] = [];
  const work = new WorkQueue({
    repositories: () => [
      repository('one', [checkout('agent'), checkout('main', true)]),
      repository('secret', [checkout('hidden', true)], { hidden: true }),
    ],
    read: async (ids, update) => {
      reads.push(ids);
      ids.filter((id) => !fails.includes(id)).forEach((id) => update(summary(id)));
      return true;
    },
    paused: () => paused,
  });
  return { reads, work };
}

describe('the Recent work queue', () => {
  it('reads each new checkout once, main folder first, and no hidden one', async () => {
    const { reads, work } = queue();
    work.addNew();
    work.addNew();
    expect(work.busy).toBe(true);
    await vi.runAllTimersAsync();
    expect(reads).toEqual([['main', 'agent']]);
    expect([...work.summaries.keys()]).toEqual(['main', 'agent']);
    expect(work.busy).toBe(false);
  });

  it('names what could not be read', async () => {
    const { work } = queue(['agent']);
    work.readAll();
    await vi.runAllTimersAsync();
    expect([...work.missing]).toEqual(['agent']);
  });

  it('holds what is queued while cleanup is open', async () => {
    const { reads, work } = queue();
    paused = true;
    work.add(['agent']);
    await vi.runAllTimersAsync();
    expect(reads).toEqual([]);
    paused = false;
    work.add([]);
    await vi.runAllTimersAsync();
    expect(reads).toEqual([['agent']]);
  });
});
