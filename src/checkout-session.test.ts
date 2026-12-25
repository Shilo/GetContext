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
const page = (...paths: string[]): ReviewPage => written('1@1', ...paths);
const written = (stamp: string | null, ...paths: string[]): ReviewPage => ({
  head: 'a', base: 'main', before: 'b', toReview: paths.length, truncated: false,
  sections: paths.length ? [{ kind: 'uncommitted', files: paths.map((path) => ({
    path: bytesOf(path), oldPath: null, status: 'modified', source: 'base', identity: null, state: 'unseen',
    generated: false, beforeBaseline: false, reviewedBlob: null, stamp,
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

  it('offers a refresh for a second edit to a changed file, and not when nothing differs', async () => {
    let answer: readonly [CheckoutStatus, ReviewPage] = [edited('a.ts'), page('a.ts')];
    const { all, replaced } = sessions(async () => answer);
    all.ensure('a');
    await settle();
    // Another process ran a Git command that changed only Git's own files.
    answer = [{ ...edited('a.ts'), ahead: 1 }, page('a.ts')];
    all.invalidate('a');
    await settle();
    expect(all.updated('a')).toBeUndefined();
    expect(all.status('a')?.ahead).toBe(1);
    answer = [edited('a.ts'), written('1@2', 'a.ts')];
    all.invalidate('a');
    await settle();
    expect(all.updated('a')).toBe(1);
    // The edit was taken back before the reader looked.
    answer = [edited('a.ts'), page('a.ts')];
    all.invalidate('a');
    await settle();
    expect(all.updated('a')).toBeUndefined();
    // Not known to be the same: say so rather than hide an edit.
    answer = [edited('a.ts'), written(null, 'a.ts')];
    all.invalidate('a');
    await settle();
    expect(all.updated('a')).toBeDefined();
    expect(replaced).not.toHaveBeenCalled();
  });

  it('takes marks made for the whole folder, except on a file written since', async () => {
    const seen = (from: ReviewPage): ReviewPage => ({ ...from, toReview: 0,
      sections: from.sections.map((section) => ({ ...section, files: section.files.map((file) => ({ ...file, state: 'seen' as const })) })) });
    const shown = { ...page('a.ts', 'b.ts') };
    const fresh = seen(page('a.ts', 'b.ts'));
    fresh.sections[0].files[1].stamp = '2@2';
    const all = new CheckoutSessions({ read: async () => [edited('a.ts', 'b.ts'), shown], readPage: async () => fresh,
      current: () => 'a', paused: () => false, replaced: vi.fn() });
    all.ensure('a');
    await settle();
    const revision = all.revision('a');
    await all.reconcileMarks('a');
    expect(all.page('a')?.sections[0].files.map(({ state }) => state)).toEqual(['seen', 'unseen']);
    // The page changed in place, so the reader keeps their spot.
    expect([all.page('a')?.toReview, all.revision('a')]).toEqual([1, revision]);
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

  it('lets an action wait for what the last write left behind', async () => {
    let answer = edited('a.ts');
    const { all } = sessions(async () => [answer, page()]);
    all.ensure('a');
    await settle();
    const now = vi.fn();
    await all.settled('a');
    answer = status({ head: 'b' });
    all.refresh('a');
    void all.settled('a').then(() => now(all.status('a')?.head));
    expect(now).not.toHaveBeenCalled();
    await settle();
    expect(now.mock.calls).toEqual([['b']]);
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
