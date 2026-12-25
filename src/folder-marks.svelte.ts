import { SvelteSet } from 'svelte/reactivity';
import { formatNumber, t } from 'whisper-i18n/svelte';
import type { Notices } from './notices.svelte';
import type { WorkSummary } from './recent-work';
import type { ReviewClient } from './review-client';
import type { WorkQueue } from './work-queue.svelte';
import { errorText } from './write-runner.svelte';

/** Folders sent at once. The app reads them within a time limit. */
const BATCH = 100;

export interface FolderMarksHost {
  client: Pick<ReviewClient, 'markReviewed' | 'undoReviewed'>;
  queue: Pick<WorkQueue, 'summaries' | 'receive' | 'add'>;
  notices: Pick<Notices, 'add' | 'dismiss'>;
  /** What a folder is called in the message. */
  nameOf(checkoutId: string): string;
  /** Marks in these folders changed: open pages and the folders that share them show it. */
  changed(checkoutIds: string[]): void;
}

/**
 * Marks whole folders reviewed: the Reviewed checkbox of each of their files,
 * in one click. It takes the files the list had counted, and its Undo takes
 * back exactly those marks.
 */
export class FolderMarks {
  /** Folders being marked now. */
  readonly busy = new SvelteSet<string>();
  /** Only the last click can be undone from its message, so only one is shown. */
  #notice: number | undefined;

  constructor(private readonly host: FolderMarksHost) {}

  get available(): boolean {
    return Boolean(this.host.client.markReviewed);
  }

  async mark(checkoutIds: readonly string[]): Promise<void> {
    const { client, queue } = this.host;
    const listed = checkoutIds.flatMap((id) => {
      const summary = queue.summaries.get(id);
      return summary?.toReview && !this.busy.has(id) ? [summary] : [];
    });
    if (!client.markReviewed || !listed.length) return;
    const ids = listed.map(({ checkoutId }) => checkoutId);
    ids.forEach((id) => this.busy.add(id));
    const after = new Map<string, WorkSummary>();
    const batches: number[] = [];
    let failure: unknown;
    try {
      for (let at = 0; at < listed.length; at += BATCH) {
        const folders = listed.slice(at, at + BATCH)
          .map(({ checkoutId, head, readAt = Date.now() }) => ({ checkoutId, head, readAt }));
        const { batch, files } = await client.markReviewed(folders, (summary) => {
          after.set(summary.checkoutId, summary);
          this.busy.delete(summary.checkoutId);
          queue.receive(summary);
        });
        if (files) batches.push(batch);
      }
    } catch (error) {
      failure = error;
    } finally {
      ids.forEach((id) => this.busy.delete(id));
    }
    this.host.changed(ids);
    this.#say(listed, after, batches, failure);
  }

  #say(listed: WorkSummary[], after: ReadonlyMap<string, WorkSummary>, batches: number[], failure: unknown) {
    const { notices } = this.host;
    const unread = listed.filter(({ checkoutId }) => !after.has(checkoutId)).length;
    const left = [...after.values()].reduce((sum, { toReview }) => sum + toReview, 0);
    const said: string[] = [];
    if (batches.length) {
      said.push(after.size === 1 ? t('work.markedFolder', { name: this.host.nameOf([...after.keys()][0]) })
        : t('work.markedFolders', { count: after.size, n: formatNumber(after.size) }));
    }
    if (left) said.push(t('work.markLeft', { count: left, n: formatNumber(left) }));
    if (failure) said.push(t('work.markFailed', { error: errorText(failure) }));
    else if (unread) said.push(t('work.markUnread', { count: unread, n: formatNumber(unread) }));
    if (this.#notice !== undefined) notices.dismiss(this.#notice);
    this.#notice = notices.add({
      text: said.join(' '),
      tone: failure || unread ? 'error' : 'success',
      action: batches.length ? { label: t('work.undoMarks'), run: () => void this.#undo(listed, batches) } : undefined,
    });
  }

  async #undo(listed: WorkSummary[], batches: number[]) {
    const { client, queue, notices } = this.host;
    this.#notice = undefined;
    const ids = listed.map(({ checkoutId }) => checkoutId);
    try {
      for (const batch of batches) await client.undoReviewed?.(batch);
      // The folders come back at once, as they were. The next read corrects them.
      listed.forEach((summary) => queue.receive(summary));
    } catch (error) {
      notices.add({ text: t('work.undoMarksFailed', { error: errorText(error) }) });
    }
    queue.add(ids, 0);
    this.host.changed(ids);
  }
}
