import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import type { CheckoutStatus } from './client';
import type { ReviewPage } from './review-client';
import { changedFiles, unreadCount } from './review-page';
import type { ReadingPlace } from './review-page';
import { errorText } from './write-runner.svelte';

/** A newer read the reader has not asked for yet, or why the last one failed. */
interface Update {
  pending?: CheckoutStatus;
  page?: ReviewPage;
  error?: string;
}

export interface SessionHost {
  read(checkoutId: string): Promise<readonly [CheckoutStatus, ReviewPage | undefined]>;
  /** The page alone, after a mark made elsewhere. */
  readPage?(checkoutId: string): Promise<ReviewPage>;
  /** The checkout on screen. Only that one is read when something changes. */
  current(): string | undefined;
  /** Free up space is open: reads can update shared index timestamps, so they wait. */
  paused(): boolean;
  /** A page was replaced or let go. What was said about its lines no longer holds. */
  replaced(checkoutId: string): void;
}

/** When to read again while another Git process holds the index. A lock left behind is not watched forever. */
export const LOCK_RETRIES_MS = [700, 1500, 3000, 6000, 12_000];

/**
 * What each checkout shows: its status and page as last put on screen, and a
 * newer read kept beside them until the reader asks for it.
 */
export class CheckoutSessions {
  /** Where the reader was in each checkout. */
  readonly places = new Map<string, ReadingPlace>();
  readonly #statuses = new SvelteMap<string, CheckoutStatus>();
  readonly #pages = new SvelteMap<string, ReviewPage>();
  readonly #revisions = new SvelteMap<string, number>();
  readonly #updates = new SvelteMap<string, Update>();
  readonly #reading = new SvelteSet<string>();
  readonly #queued = new Set<string>();
  readonly #applying = new Set<string>();
  readonly #deferred = new Set<string>();
  readonly #locks = new Map<string, { tries: number; timer?: ReturnType<typeof setTimeout> }>();
  #disposed = false;

  constructor(private readonly host: SessionHost) {}

  status(id: string | undefined): CheckoutStatus | undefined {
    return id === undefined ? undefined : this.#statuses.get(id);
  }

  page(id: string | undefined): ReviewPage | undefined {
    return id === undefined ? undefined : this.#pages.get(id);
  }

  /** Changes each time a newer read of the page is put on screen. */
  revision(id: string): number {
    return this.#revisions.get(id) ?? 0;
  }

  /** Why the last read failed. What is on screen, if anything, is older. */
  error(id: string | undefined): string | undefined {
    return id === undefined ? undefined : this.#updates.get(id)?.error;
  }

  /** Files that differ in a newer read, or undefined when there is none. */
  updated(id: string | undefined): number | undefined {
    const update = id === undefined ? undefined : this.#updates.get(id);
    if (!update?.pending) return undefined;
    const page = this.page(id);
    return page && update.page ? changedFiles(page, update.page) : 0;
  }

  get reading(): boolean {
    return this.#reading.size > 0;
  }

  /** Reads a checkout that has nothing to show yet. */
  ensure(id: string) {
    if (!this.#statuses.has(id) && !this.#updates.has(id) && !this.#reading.has(id)) void this.#load(id);
  }

  /** Something changed on disk. */
  invalidate(id: string) {
    if (id === this.host.current()) {
      if (this.host.paused()) this.#deferred.add(id);
      else void this.#load(id);
      return;
    }
    // A shared ref event can name every sibling. Keep foreground slots for the reader.
    this.#statuses.delete(id);
    this.#updates.delete(id);
    this.#pages.delete(id);
    this.host.replaced(id);
    if (this.#reading.has(id)) this.#queued.add(id);
  }

  /** Reads again and shows the result at once. */
  refresh(id: string) {
    this.#applying.add(id);
    void this.#load(id);
  }

  /** The reader asked for the newer read. False when there was none, so the caller refreshes instead. */
  apply(id: string): boolean {
    const update = this.#updates.get(id);
    if (!update?.pending || update.error) return false;
    this.#statuses.set(id, update.pending);
    this.#show(id, update.page);
    this.#updates.delete(id);
    return true;
  }

  /** Changes the page on screen in place, unless a newer one was put there since. */
  change(id: string, revision: number, update: (page: ReviewPage) => ReviewPage): ReviewPage | undefined {
    const previous = this.#pages.get(id);
    if (!previous || this.#revisions.get(id) !== revision) return undefined;
    const next = update(previous);
    this.#pages.set(id, next);
    return next;
  }

  /**
   * A history mark can describe a different patch than the aggregate review.
   * Asks Git for the matching states without replacing a pending working tree.
   */
  async reconcileMarks(id: string) {
    const previous = this.#pages.get(id);
    if (!previous || !this.host.readPage) return;
    const fresh = await this.host.readPage(id);
    if (previous !== this.#pages.get(id) || fresh.head !== previous.head || fresh.before !== previous.before) return;
    const committed = new Map(fresh.sections.flatMap((section) => section.files)
      .filter((file) => file.source === 'committed').map((file) => [JSON.stringify(file.path), file]));
    const next = { ...previous, sections: previous.sections.map((section) => ({
      ...section, files: section.files.map((file) => file.source === 'committed'
        ? committed.get(JSON.stringify(file.path)) ?? file : file),
    })) };
    this.#pages.set(id, { ...next, toReview: unreadCount(next) });
  }

  /** Free up space closed: catch up on what it held back. */
  resume() {
    const ids = [...this.#deferred];
    this.#deferred.clear();
    ids.forEach((id) => this.invalidate(id));
  }

  dispose() {
    this.#disposed = true;
    for (const { timer } of this.#locks.values()) clearTimeout(timer);
  }

  async #load(id: string, afterLock = false) {
    if (this.#reading.has(id)) {
      this.#queued.add(id);
      return;
    }
    this.#reading.add(id);
    try {
      do {
        if (this.host.paused()) {
          this.#deferred.add(id);
          break;
        }
        this.#queued.delete(id);
        try {
          const [next, page] = await this.host.read(id);
          if (this.#disposed || (this.#queued.has(id) && id !== this.host.current())) continue;
          this.#receive(id, next, page, afterLock);
          this.#watchLock(id, next);
        } catch (error) {
          if (!this.#disposed && !this.#queued.has(id)) this.#updates.set(id, { ...this.#updates.get(id), error: errorText(error) });
        }
        afterLock = false;
        // A write that ended meanwhile makes this read old, also off screen, where nothing else would replace it.
      } while (!this.#disposed && this.#queued.has(id) && (id === this.host.current() || this.#applying.has(id)));
    } finally {
      this.#reading.delete(id);
      this.#queued.delete(id);
      this.#applying.delete(id);
    }
  }

  #receive(id: string, next: CheckoutStatus, page: ReviewPage | undefined, afterLock: boolean) {
    const previous = this.#statuses.get(id);
    const shown = this.#pages.get(id);
    const applying = this.#applying.has(id);
    // The lock went away and nothing else is new: no reason to offer a refresh.
    if (afterLock && !applying && previous && shown && page && !this.#updates.has(id)
      && sameStatus(previous, next) && !changedFiles(shown, page)) {
      this.#statuses.set(id, next);
      return;
    }
    // An event during the first read requests a follow-up, without starving first paint.
    // Status cannot detect a second edit to an already-modified path.
    if (!applying && previous && (previous.files.length || next.files.length || previous.head !== next.head)) {
      this.#updates.set(id, { pending: next, page });
      return;
    }
    this.#statuses.set(id, next);
    const sameBase = previous && previous.branch === next.branch && previous.head === next.head
      && !previous.files.length && !next.files.length && shown && page
      && shown.before === page.before && shown.base === page.base;
    if (sameBase && !applying) this.#pages.set(id, page);
    else this.#show(id, page);
    this.#updates.delete(id);
  }

  /** A newer read of a page replaces what is on screen only here, so nothing moves under the reader. */
  #show(id: string, next: ReviewPage | undefined) {
    if (!next) return;
    // Working files can change without a new HEAD or status code.
    if (this.#pages.has(id)) this.host.replaced(id);
    const revision = this.revision(id) + 1;
    const saved = this.places.get(id);
    // A watcher evicted this inactive checkout. Keep its anchor, never its old patch or folds.
    if (!this.#pages.has(id) && saved) this.places.set(id, { revision, at: saved.at, folds: [] });
    else this.places.delete(id);
    this.#pages.set(id, next);
    this.#revisions.set(id, revision);
  }

  #watchLock(id: string, status: CheckoutStatus) {
    const lock = this.#locks.get(id);
    clearTimeout(lock?.timer);
    if (!status.locked) {
      this.#locks.delete(id);
      return;
    }
    const tries = lock?.tries ?? 0;
    const delay = LOCK_RETRIES_MS[tries];
    if (delay === undefined) return;
    this.#locks.set(id, { tries: tries + 1, timer: setTimeout(() => {
      if (id === this.host.current()) void this.#load(id, true);
      else this.#locks.delete(id);
    }, delay) });
  }
}

/** Whether two reads differ only in the lock. */
function sameStatus(a: CheckoutStatus, b: CheckoutStatus): boolean {
  return JSON.stringify({ ...a, locked: false }) === JSON.stringify({ ...b, locked: false });
}
