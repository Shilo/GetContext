import { describe, expect, test } from 'vitest';
import type { AgentTool, Checkout, Repository } from './client';
import {
  RECENT_WORK_DAYS, REPOSITORY_ROW_LIMIT, ago, holdOrder, readWorkBatches, recentWork, splitBranch, workName, workOrder,
} from './recent-work';
import type { WorkSummary } from './recent-work';

const NOW = Date.UTC(2026, 11, 10, 12);
const MINUTE = 60;
const DAY = 24 * 60 * MINUTE;

function checkout(id: string, branch: string | null, tool: AgentTool | null = null, main = false): Checkout {
  return { id, path: `C:\\agents\\${id}`, branch, head: 'd5e2b935c7e7d8cd', main, locked: false, available: true, tool };
}

function repository(name: string, checkouts: Checkout[], path = `C:\\Projects\\${name}`): Repository {
  return { id: path, name, path, checkouts, rootIds: [1], available: true, hidden: false };
}

/** A summary that last changed `age` seconds before NOW. */
function summary(checkoutId: string, age: number, toReview: number, uncommitted = 0, more: Partial<WorkSummary> = {}): WorkSummary {
  return {
    checkoutId, branch: null, head: 'd5e2b935c7e7d8cd', toReview, uncommitted, firstUncommitted: null,
    subject: null, lastChanged: NOW / 1000 - age, ...more,
  };
}

function summaries(...items: WorkSummary[]): Map<string, WorkSummary> {
  return new Map(items.map((item) => [item.checkoutId, item]));
}

describe('recent work', () => {
  const store = repository('storefront', [
    checkout('store-main', 'main', null, true),
    checkout('redesign', 't3/checkout-redesign', 't3'),
    checkout('errors', 'claude/error-pages', 'claude'),
    checkout('idle', 'codex/idle', 'codex'),
  ]);
  const api = repository('api', [checkout('api-main', 'main', null, true)]);
  const docs = repository('docs', [checkout('docs-main', 'main', null, true)]);

  test('pending notes survive both filters, without inflating their counts or reappearing after copy', () => {
    const saved = summaries(summary('idle', 12 * DAY, 0, 0, { noteCount: 2 }));
    const work = recentWork([store], saved, NOW);
    expect([work.count, work.dirtyCount, work.all.get('idle')?.noteCount]).toEqual([0, 0, 2]);
    const live = new Map([['idle', []], ['errors', [1]]]);
    const after = recentWork([store], saved, NOW, undefined, live);
    expect(after.all.get('idle')?.noteCount).toBe(0);
    expect(after.all.get('errors')?.noteCount).toBe(1);
  });

  test('groups unreviewed work by repository, newest first, and leaves quiet repositories out', () => {
    const work = recentWork([api, docs, store], summaries(
      summary('store-main', 5 * DAY, 0, 0, { branch: 'main' }),
      summary('redesign', 2 * 60 * MINUTE, 3, 1, { branch: 't3/checkout-redesign' }),
      summary('errors', 12 * MINUTE, 2, 2, { branch: 'claude/error-pages' }),
      summary('idle', 30 * MINUTE, 0, 0, { branch: 'codex/idle' }),
      summary('api-main', 1 * DAY + 60, 4, 0, { branch: 'main' }),
      summary('docs-main', 60, 0, 0, { branch: 'main' }),
    ), NOW);

    expect(work.groups.map((group) => group.name)).toEqual(['storefront', 'api']);
    expect(work.count).toBe(3);
    const [storefront, apiGroup] = work.groups;
    expect(storefront.main).toEqual({ id: 'store-main', label: 'main' });
    expect(storefront.rows.map((row) => [row.letter, row.name, row.when, row.detail])).toEqual([
      ['C', 'error-pages', '12 min', '2 to review · 2 uncommitted'],
      ['T', 'checkout-redesign', '2 h', '3 to review · 1 uncommitted'],
    ]);
    // A repository whose only work is in its main folder lists that folder as a row.
    expect(apiGroup.rows.map((row) => [row.letter, row.name, row.when, row.detail])).toEqual([
      ['', 'main', 'yesterday', '4 to review'],
    ]);
    expect(work.dirtyCount).toBe(2);
    expect(workOrder(work, new Set(['errors']))).toEqual(['redesign', 'api-main']);
    expect(workOrder(work)).toEqual(['errors', 'redesign', 'api-main']);
  });

  test(`lists work that changed in the last ${RECENT_WORK_DAYS} days and keeps older uncommitted work reachable`, () => {
    const edge = RECENT_WORK_DAYS * DAY;
    const work = recentWork([store], summaries(
      summary('redesign', edge - 60, 2, 1, { branch: 't3/checkout-redesign' }),
      summary('errors', edge + 60, 2, 1, { branch: 'claude/error-pages' }),
      summary('idle', edge + 5 * DAY, 5, 0, { branch: 'codex/idle' }),
    ), NOW);

    expect(work.groups[0].rows.map((row) => row.id)).toEqual(['redesign']);
    expect(work.count).toBe(1);
    expect(work.uncommitted[0].rows.map((row) => row.id)).toEqual(['redesign', 'errors']);
    const leftovers = recentWork([store], summaries(summary('idle', 50 * DAY, 0, 1),
      summary('errors', 0, 0, 3, { lastChanged: null })), NOW);
    expect(leftovers.count).toBe(0);
    expect(leftovers.dirtyCount).toBe(2);
    expect(leftovers.uncommitted[0].rows.map((row) => row.id)).toEqual(['idle', 'errors']);
    expect(recentWork([store], summaries(summary('redesign', edge - 60, 0, 4)), NOW).groups).toEqual([]);
    expect(recentWork([store], summaries({ ...summary('redesign', 0, 2), lastChanged: null }), NOW).groups).toEqual([]);
  });

  test(`shows ${REPOSITORY_ROW_LIMIT} rows for a repository, then how many more have changes`, () => {
    const many = repository('monorepo', [
      checkout('mono-main', 'main', null, true),
      ...Array.from({ length: 8 }, (_, index) => checkout(`work-${index}`, `t3/task-${index}`, 't3')),
    ]);
    const all = summaries(...many.checkouts.slice(1).map((item, index) =>
      summary(item.id, (index + 1) * 60 * MINUTE, 1, 0, { branch: item.branch })));
    const work = recentWork([many], all, NOW);

    expect(work.groups[0].rows.map((row) => row.name)).toEqual(['task-0', 'task-1', 'task-2', 'task-3', 'task-4']);
    expect(work.groups[0].more.map((row) => row.name)).toEqual(['task-5', 'task-6', 'task-7']);
    expect(work.count).toBe(8);

    // The open checkout stays visible in its repository without changing the count.
    for (const checkout of many.checkouts) {
      expect(workOrder(recentWork([many], all, NOW, checkout.id))).toEqual(workOrder(work));
    }
    const pinned = recentWork([many], all, NOW, 'work-7').groups[0];
    expect(pinned.rows.map((row) => row.name)).toEqual(['task-0', 'task-1', 'task-2', 'task-3', 'task-4', 'task-7']);
    expect(pinned.more.map((row) => row.name)).toEqual(['task-5', 'task-6']);
    expect(recentWork([many], all, NOW, 'mono-main').groups[0].rows).toHaveLength(REPOSITORY_ROW_LIMIT);
  });

  test('keeps the open checkout listed after its last file, and reviewed work apart until it is pushed', () => {
    const all = summaries(
      summary('redesign', 60, 0, 0, { branch: 't3/checkout-redesign' }),
      summary('errors', 120, 0, 0, { branch: 'claude/error-pages', unpushed: 1 }),
      summary('idle', 180, 2, 0, { branch: 'codex/idle' }),
    );
    const work = recentWork([store], all, NOW, 'redesign', undefined, undefined, 'redesign');
    expect(work.groups[0].rows.map((row) => [row.id, row.detail])).toEqual([
      ['redesign', 'Nothing to review'], ['idle', '2 to review'],
    ]);
    expect(work.toPush.map((row) => [row.id, row.detail])).toEqual([['errors', '1 to push']]);
    // Only work to review is counted, and only that comes next.
    expect(work.count).toBe(1);
    expect(workOrder(work)).toEqual(['idle']);
    expect(recentWork([store], all, NOW, 'idle').groups[0].rows.map((row) => row.id)).toEqual(['idle']);
    // Open and reviewed, it is not listed twice. Old work is not a reminder.
    expect(recentWork([store], all, NOW, 'errors', undefined, undefined, 'errors').toPush).toEqual([]);
    expect(recentWork([store], all, NOW + (RECENT_WORK_DAYS + 1) * DAY * 1000).toPush).toEqual([]);
  });

  test('names a checkout with no branch by its work', () => {
    const detached = checkout('detached', null, 'codex');
    expect(workName(detached, summary('detached', 0, 2, 2, { firstUncommitted: 'src/lib/cart/coupon.ts' })))
      .toBe('coupon.ts and 1 more');
    expect(workName(detached, summary('detached', 0, 1, 1, { firstUncommitted: 'coupon.ts' }))).toBe('coupon.ts');
    expect(workName(detached, summary('detached', 0, 1, 0, { subject: 'Add coupon codes' }))).toBe('Add coupon codes');
    expect(workName(detached, summary('detached', 0, 0))).toBe('No branch · d5e2b93');
    expect(workName(detached, undefined)).toBe('No branch · d5e2b93');
    expect(workName({ ...detached, head: null }, undefined)).toBe('No commits');

    const repo = repository('storefront', [checkout('store-main', 'main', null, true), detached]);
    const row = recentWork([repo], summaries(
      summary('detached', 60, 2, 2, { firstUncommitted: 'src/lib/cart/coupon.ts' }),
    ), NOW).groups[0].rows[0];
    expect([row.letter, row.name, row.detail, row.branchless]).toEqual(['X', 'coupon.ts and 1 more', '2 to review · 2 uncommitted', true]);
  });

  test('drops the tool prefix from a branch and follows the branch the checkout is on now', () => {
    expect(splitBranch('t3/nav-polish', 't3')).toEqual({ prefix: 't3/', rest: 'nav-polish' });
    expect(splitBranch('feature/t3/nav', 't3')).toEqual({ prefix: '', rest: 'feature/t3/nav' });
    expect(workName(checkout('a', 'claude/fix-login', 'claude'), undefined)).toBe('fix-login');
    expect(workName(checkout('a', 'claude/fix-login', null), undefined)).toBe('claude/fix-login');
    // The summary is read after the catalog, so it wins when the branch changed.
    expect(workName(checkout('a', 'claude/fix-login', 'claude'), summary('a', 0, 1, 0, { branch: 'claude/retry' }))).toBe('retry');
  });

  test('adds the folder to rows that would otherwise read the same, and the parent to repositories', () => {
    const blue = { ...checkout('blue', null, 't3'), path: 'C:\\agents\\blue\\storefront' };
    const amber = { ...checkout('amber', null, 't3'), path: 'C:\\agents\\amber\\storefront' };
    const north = repository('storefront', [checkout('north-main', 'main', null, true), blue, amber], 'C:\\north\\storefront');
    const south = repository('storefront', [checkout('south-main', 'main', null, true)], 'C:\\south\\storefront');
    const work = recentWork([north, south], summaries(
      summary('blue', 60, 1, 1, { firstUncommitted: 'coupon.ts' }),
      summary('amber', 120, 1, 1, { firstUncommitted: 'coupon.ts' }),
      summary('south-main', 180, 1, 0, { branch: 'main' }),
    ), NOW);

    expect(work.groups.map((group) => [group.name, group.qualifier])).toEqual([['storefront', 'north'], ['storefront', 'south']]);
    expect(work.groups[0].rows.map((row) => [row.name, row.folder, row.detail])).toEqual([
      ['coupon.ts', 'blue/storefront', '1 to review · 1 uncommitted'],
      ['coupon.ts', 'amber/storefront', '1 to review · 1 uncommitted'],
    ]);
    expect(work.groups[1].rows[0].folder).toBe('');
  });

  test('leaves out hidden repositories and unavailable checkouts', () => {
    const gone = { ...checkout('gone', 't3/gone', 't3'), available: false };
    const repo = repository('storefront', [checkout('store-main', 'main', null, true), gone]);
    const all = summaries(summary('gone', 60, 2, 2), summary('store-main', 60, 1, 0, { branch: 'main' }));
    expect(recentWork([repo], all, NOW).groups[0].rows.map((row) => row.id)).toEqual(['store-main']);
    expect(recentWork([{ ...repo, hidden: true }], all, NOW)).toMatchObject({ groups: [], uncommitted: [], dirtyCount: 0, count: 0 });
    const offline = recentWork([{ ...repo, available: false }], all, NOW);
    expect(offline.groups).toEqual([]);
    expect(offline.dirtyCount).toBe(0);
  });

  test('keeps rows where they are while the pointer is over the list', () => {
    const before = recentWork([store, api], summaries(
      summary('redesign', 2 * 60 * MINUTE, 3, 1, { branch: 't3/checkout-redesign' }),
      summary('errors', 3 * 60 * MINUTE, 2, 2, { branch: 'claude/error-pages' }),
      summary('api-main', 4 * 60 * MINUTE, 1, 0, { branch: 'main' }),
    ), NOW);
    expect(before.groups.map((group) => group.rows.map((row) => row.id))).toEqual([['redesign', 'errors'], ['api-main']]);

    // The older row changes, one is reviewed, and new work appears in another checkout.
    const latest = recentWork([store, api], summaries(
      summary('redesign', 2 * 60 * MINUTE, 0, 1, { branch: 't3/checkout-redesign' }),
      summary('errors', 0, 5, 2, { branch: 'claude/error-pages' }),
      summary('idle', 0, 1, 1, { branch: 'codex/idle' }),
      summary('api-main', 0, 2, 0, { branch: 'main' }),
    ), NOW);
    expect(latest.groups.map((group) => group.rows.map((row) => row.id))).toEqual([['api-main'], ['errors', 'idle']]);

    const held = holdOrder(before, latest);
    expect(held.groups.map((group) => group.rows.map((row) => row.id))).toEqual([['errors', 'idle'], ['api-main']]);
    expect(held.groups[0].rows.map((row) => row.detail)).toEqual(['5 to review · 2 uncommitted', '1 to review · 1 uncommitted']);
    expect(held.groups[0].rows[1].when).toBe('now');
    expect(held.count).toBe(3);

    // A checkout that is gone leaves even a held list.
    const removed = recentWork([{ ...store, checkouts: store.checkouts.filter((item) => item.id !== 'redesign') }, api],
      summaries(summary('errors', 0, 5, 2, { branch: 'claude/error-pages' })), NOW);
    expect(holdOrder(before, removed).groups[0].rows.map((row) => row.id)).toEqual(['errors']);
  });

  test('checks beyond the native cap and retries only missing summaries once', async () => {
    const ids = Array.from({ length: 521 }, (_, i) => String(i));
    const calls: string[][] = [];
    const seen: string[] = [];
    const missed = await readWorkBatches(ids, async (batch, update) => {
      calls.push(batch);
      for (const id of batch) {
        if (id === '3' || (id === '4' && calls.length === 1)) continue;
        update(summary(id, 0, 1));
      }
      if (calls.length === 1) throw new Error('partial');
      return true;
    }, item => seen.push(item.checkoutId), () => false);
    expect(calls.map(batch => batch.length)).toEqual([100, 100, 100, 100, 100, 21, 2]);
    expect(calls.at(-1)).toEqual(['3', '4']);
    expect(missed).toEqual(['3']);
    expect(new Set(seen).size).toBe(520);
    expect(seen).toContain('520');
  });

  test('says how long ago in the words the rows use', () => {
    expect([0, 2, 3, 59, 60, 23 * 60, 24 * 60, 47 * 60, 48 * 60, 13 * 1440, 14 * 1440, 60 * 1440].map(ago)).toEqual([
      'now', 'now', '3 min', '59 min', '1 h', '23 h', 'yesterday', 'yesterday', '2 days', '13 days', '2 weeks', '2 months',
    ]);
  });
});
