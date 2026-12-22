import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CheckoutSessions, LOCK_RETRIES_MS } from './checkout-session.svelte';
import type { SessionHost } from './checkout-session.svelte';
import type { CheckoutStatus } from './client';
import { bytesOf } from './review-client';
import type { ReviewPage } from './review-client';

const status = (change: Partial<CheckoutStatus> = {}): CheckoutStatus => ({
  branch: 'feat', head: 'a', upstream: null, ahead: 0, behind: 0, hasRemote: true, operation: null,
  locked: false, upstreamGone: false, publish: true, stashCount: 0, files: [], ...change,
});
const edited = (...paths: string[]) => status({ files: paths.map((path) => ({ path, index: '', worktree: 'M', kind: 'ordinary' as const })) });
const page = (...paths: string[]): ReviewPage => ({
  head: 'a', base: 'main', before: 'b', toReview: paths.length, truncated: false,
  sections: paths.length ? [{ kind: 'uncommitted', files: paths.map((path) => ({
    path: bytesOf(path), oldPath: null, status: 'modified', source: 'base', identity: null, state: 'unseen',
    generated: false, beforeBaseline: false, reviewedBlob: null,
  })) }] : [],
});

let current = 'a';
let paused = false;
beforeEach(() => { vi.useFakeTimers(); current = 'a'; paused = false; });
afterEach(() => { vi.useRealTimers(); });

function sessions(read: SessionHost['read']) {
  const replaced = vi.fn();
  const reads = vi.fn(read);
  return { replaced, reads, all: new CheckoutSessions({ read: reads, current: () => current, paused: () => paused, replaced }) };
}
const settle = () => vi.advanceTimersByTimeAsync(0);

describe('a checkout on screen', () => {
  it('keeps what is shown until the reader asks for the newer read', async () => {
    const answers = [[edited('a.ts'), page('a.ts')], [edited('a.ts', 'b.ts'), page('a.ts', 'b.ts')]] as const;
    let next = 0;
    const { all, replaced } = sessions(async () => answers[next++]);
    all.ensure('a');
    await settle();
    expect(all.status('a')?.files).toHaveLength(1);
    all.invalidate('a');
    await settle();
    expect(all.status('a')?.files).toHaveLength(1);
    expect(all.updated('a')).toBe(1);
    expect(replaced).not.toHaveBeenCalled();
    expect(all.apply('a')).toBe(true);
    expect(all.status('a')?.files).toHaveLength(2);
    expect(all.updated('a')).toBeUndefined();
    expect(replaced.mock.calls).toEqual([['a']]);
    expect(all.apply('a')).toBe(false);
  });

  it('says a refresh failed while the older page stays', async () => {
    let fail = false;
    const { all } = sessions(async () => {
      if (fail) throw new Error('Git timed out.');
      return [edited('a.ts'), page('a.ts')];
    });
    all.ensure('a');
    await settle();
    fail = true;
    all.refresh('a');
    await settle();
    expect(all.page('a')).toBeDefined();
    expect(all.error('a')).toBe('Git timed out.');
    fail = false;
    all.refresh('a');
    await settle();
    expect(all.error('a')).toBeUndefined();
  });

  it('reads again by itself while the index is locked, without offering a refresh', async () => {
    let locked = true;
    const { all, reads } = sessions(async () => [{ ...edited('a.ts'), locked }, page('a.ts')]);
    all.ensure('a');
    await settle();
    expect(all.status('a')?.locked).toBe(true);
    locked = false;
    await vi.advanceTimersByTimeAsync(LOCK_RETRIES_MS[0]);
    expect(all.status('a')?.locked).toBe(false);
    expect(all.updated('a')).toBeUndefined();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(reads).toHaveBeenCalledTimes(2);
  });

  it('gives up on a lock that stays', async () => {
    const { all, reads } = sessions(async () => [{ ...edited('a.ts'), locked: true }, page('a.ts')]);
    all.ensure('a');
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(reads).toHaveBeenCalledTimes(1 + LOCK_RETRIES_MS.length);
  });

  it('never keeps the status from before a write that ended off screen', async () => {
    let release = () => {};
    let head = 'first';
    const { all } = sessions(async () => {
      const seen = head;
      if (head === 'before') await new Promise<void>((resolve) => { release = resolve; });
      return [{ ...edited('a.ts'), head: seen }, page('a.ts')];
    });
    all.ensure('a');
    await settle();
    head = 'before';
    all.invalidate('a');
    current = 'b';
    head = 'after';
    all.refresh('a');
    release();
    await settle();
    current = 'a';
    all.ensure('a');
    await settle();
    expect(all.status('a')?.head).toBe('after');
  });

  it('lets go of other checkouts without reading them, and waits while cleanup is open', async () => {
    const { all, reads, replaced } = sessions(async () => [edited('a.ts'), page('a.ts')]);
    all.ensure('a');
    await settle();
    current = 'b';
    all.invalidate('a');
    expect(all.page('a')).toBeUndefined();
    expect(replaced).toHaveBeenCalledWith('a');
    current = 'a';
    paused = true;
    all.invalidate('a');
    expect(reads).toHaveBeenCalledTimes(1);
    paused = false;
    all.resume();
    await settle();
    expect(reads).toHaveBeenCalledTimes(2);
  });
});
