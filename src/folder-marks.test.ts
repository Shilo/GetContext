import { SvelteMap } from 'svelte/reactivity';
import { expect, it, vi } from 'vitest';
import { FolderMarks } from './folder-marks.svelte';
import { Notices } from './notices.svelte';
import type { WorkSummary } from './recent-work';
import type { ReviewClient, ShownFolder } from './review-client';

const summary = (checkoutId: string, toReview: number): WorkSummary => ({
  checkoutId, branch: checkoutId, head: `head-${checkoutId}`, toReview, uncommitted: 0, firstUncommitted: null,
  subject: null, lastChanged: 1, readAt: 5,
});

/** `left` is how many files of a folder stay to review. A folder set to null cannot be read. */
function setup(left: Record<string, number | null> = {}, over: Partial<ReviewClient> = {}) {
  const summaries = new SvelteMap([summary('one', 3), summary('two', 2), summary('done', 0)].map((item) => [item.checkoutId, item]));
  const notices = new Notices();
  let batch = 0;
  const client = {
    markReviewed: vi.fn(async (folders: ShownFolder[], update: (item: WorkSummary) => void) => {
      await Promise.resolve();
      let files = 0;
      for (const { checkoutId } of folders) {
        const stays = left[checkoutId] === undefined ? 0 : left[checkoutId];
        if (stays === null) continue;
        files += summaries.get(checkoutId)!.toReview - stays;
        update(summary(checkoutId, stays));
      }
      return { batch: ++batch, files };
    }),
    undoReviewed: vi.fn(async (_batch: number) => {}), ...over,
  };
  const queue = { summaries, receive: (item: WorkSummary) => { summaries.set(item.checkoutId, item); }, add: vi.fn() };
  const changed = vi.fn();
  const marks = new FolderMarks({ client, queue, notices, nameOf: (id) => `web · ${id}`, changed });
  const counts = () => [...summaries.values()].map(({ toReview }) => toReview);
  return { client, queue, changed, notices, marks, counts, texts: () => notices.list.map(({ text }) => text) };
}

it('marks what the list showed, says so, and undoes exactly that', async () => {
  const { client, queue, changed, notices, marks, counts, texts } = setup();
  const running = marks.mark(['one', 'two', 'done', 'gone']);
  expect([...marks.busy]).toEqual(['one', 'two']);
  // A second click while it runs asks for nothing.
  await marks.mark(['one']);
  await running;
  expect(client.markReviewed).toHaveBeenCalledExactlyOnceWith([
    { checkoutId: 'one', head: 'head-one', readAt: 5 }, { checkoutId: 'two', head: 'head-two', readAt: 5 },
  ], expect.any(Function));
  expect([marks.busy.size, counts()]).toEqual([0, [0, 0, 0]]);
  expect(changed).toHaveBeenCalledExactlyOnceWith(['one', 'two']);
  expect(texts()).toEqual(['2 folders marked reviewed.']);

  notices.list[0].action!.run();
  await vi.waitFor(() => expect(queue.add).toHaveBeenCalledExactlyOnceWith(['one', 'two'], 0));
  expect(client.undoReviewed).toHaveBeenCalledExactlyOnceWith(1);
  expect(counts()).toEqual([3, 2, 0]);
});

it('names a single folder, and shows one message at a time', async () => {
  const { marks, notices, texts } = setup();
  await marks.mark(['one']);
  expect(texts()).toEqual(['web · one marked reviewed.']);
  await marks.mark(['two']);
  expect(texts()).toEqual(['web · two marked reviewed.']);
  expect(notices.list[0]).toMatchObject({ tone: 'success', action: { label: 'Undo' } });
});

it('says what stays to review and why', async () => {
  const { marks, counts, texts, notices } = setup({ one: 1 });
  await marks.mark(['one', 'two']);
  expect(counts()).toEqual([1, 0, 0]);
  expect(texts()).toEqual(['2 folders marked reviewed. 1 file is still to review: it has a conflict or has just changed.']);
  // Nothing was marked, so there is nothing to undo.
  const conflict = setup({ one: 3 });
  await conflict.marks.mark(['one']);
  expect(conflict.texts()).toEqual(['3 files are still to review: they have a conflict or have just changed.']);
  expect(conflict.notices.list[0].action).toBeUndefined();
  expect(notices.list[0].action).toBeDefined();
});

it('does not hide a folder it could not read, or a failure', async () => {
  const unread = setup({ two: null });
  await unread.marks.mark(['one', 'two']);
  expect(unread.counts()).toEqual([0, 2, 0]);
  expect(unread.texts()).toEqual(['web · one marked reviewed. 1 folder could not be read and stays in the list.']);
  expect(unread.notices.list[0].tone).toBe('error');

  const failed = setup({}, { markReviewed: async () => { throw 'The database is locked.'; } });
  await failed.marks.mark(['one']);
  expect([failed.marks.busy.size, failed.counts()]).toEqual([0, [3, 2, 0]]);
  expect(failed.texts()).toEqual(['Not everything was marked. The database is locked.']);
});
