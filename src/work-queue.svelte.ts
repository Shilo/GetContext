import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import type { Repository } from './client';
import { readWorkBatches } from './recent-work';
import type { WorkSummary } from './recent-work';

export interface WorkHost {
  repositories(): readonly Repository[];
  /** Undefined when the backend has no summaries. */
  read?: (checkoutIds: string[], update: (item: WorkSummary) => void) => Promise<boolean>;
  /** Free up space is open: its measurements need the disk to be quiet. */
  paused(): boolean;
}

/** Reads the Recent work summaries, a few at a time and never the same one twice at once. */
export class WorkQueue {
  readonly summaries = new SvelteMap<string, WorkSummary>();
  /** Checkouts whose last read failed. */
  readonly missing = new SvelteSet<string>();
  /** Something is queued or being read. */
  busy = $state(false);
  running = $state(false);
  /** When the last summary arrived, for "12 min". */
  clock = $state(Date.now());
  /** When everything was last asked for. */
  checked = 0;
  readonly #queued = new Set<string>();
  readonly #requested = new Set<string>();
  #timer: ReturnType<typeof setTimeout> | undefined;
  #disposed = false;

  constructor(private readonly host: WorkHost) {}

  add(ids: Iterable<string>, delay = 1500) {
    if (!this.host.read) return;
    for (const id of ids) this.#queued.add(id);
    if (!this.#queued.size || this.host.paused()) return;
    this.busy = true;
    this.#timer ??= setTimeout(() => {
      this.#timer = undefined;
      void this.#run();
    }, delay);
  }

  /** Reads the checkouts that have not been read yet. */
  addNew() {
    const fresh = this.#available().filter((id) => !this.#requested.has(id));
    fresh.forEach((id) => this.#requested.add(id));
    this.add(fresh);
  }

  readAll() {
    this.checked = Date.now();
    this.add(this.#available(), 0);
  }

  /** A summary read by something else, such as marking the folder. */
  receive(item: WorkSummary) {
    this.missing.delete(item.checkoutId);
    this.summaries.set(item.checkoutId, item);
  }

  pause() {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    this.busy = false;
  }

  dispose() {
    this.#disposed = true;
    clearTimeout(this.#timer);
  }

  #available(): string[] {
    // A repository's checkouts go together, main folder first, so commits
    // that several of them hold are counted once.
    return this.host.repositories().filter((repository) => repository.available && !repository.hidden)
      .flatMap((repository) => [...repository.checkouts].sort((a, b) => Number(b.main) - Number(a.main)))
      .filter((checkout) => checkout.available).map((checkout) => checkout.id);
  }

  async #run() {
    if (this.running || this.#disposed || !this.host.read || this.host.paused()) return;
    const ids = this.#available().filter((id) => this.#queued.has(id));
    this.#queued.clear();
    if (!ids.length) {
      this.busy = false;
      return;
    }
    this.running = true;
    let paused = false;
    const missed = await readWorkBatches(ids, this.host.read, (item) => this.receive(item), () => {
      paused ||= this.host.paused();
      return this.#disposed || paused;
    });
    this.running = false;
    if (this.#disposed) return;
    if (paused) {
      // The unread portion is still queued, not a failed summary.
      this.add(missed, 300);
      return;
    }
    this.clock = Date.now();
    for (const id of missed) {
      this.summaries.delete(id);
      this.missing.add(id);
    }
    if (this.#queued.size) this.add([], 300);
    else this.busy = false;
  }
}
