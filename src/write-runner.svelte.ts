import { SvelteMap } from 'svelte/reactivity';

/** What is being written, for the words on screen. A feature adds its own. */
export type WriteKind = 'push' | 'pull' | 'fetch' | 'forcePush' | 'pullRequest'
  | 'switch' | 'branch' | 'files' | 'stash' | 'revert' | 'undoCommit' | 'merge' | 'mergeCheck' | 'operation';

export interface RunningWrite {
  kind: WriteKind;
  /** The whole percent done, while the write reports one. */
  percent?: number;
  /** The user asked to stop it; it may still finish first. */
  stopping?: boolean;
}

export type WriteResult<T> = { ok: true; value: T } | { ok: false; error: string; busy?: boolean; stopped?: boolean };

export interface WriteHost {
  /** Reads the checkout again. Called after every write, also a failed one: it may have got half way. */
  refresh(checkoutId: string): void;
  /** Tells the user, naming the checkout when it is not the one on screen. */
  failed(checkoutId: string, error: string): void;
  /** The user stopped it. That is not a failure. */
  stopped(checkoutId: string): void;
}

export const errorText = (error: unknown): string => error instanceof Error ? error.message : String(error);

/**
 * Runs everything that changes a checkout. One write at a time in each
 * checkout; others are not held up. A result always belongs to the checkout
 * the write started in, whatever is on screen when it ends.
 */
export class WriteRunner {
  readonly #running = new SvelteMap<string, RunningWrite>();

  constructor(private readonly host: WriteHost) {}

  busy(checkoutId: string | undefined): RunningWrite | undefined {
    return checkoutId === undefined ? undefined : this.#running.get(checkoutId);
  }

  /** Asks a running write to end. `cancel` reaches the process that does the work. */
  async stop(checkoutId: string, cancel: () => Promise<void>) {
    const now = this.#running.get(checkoutId);
    if (!now || now.stopping) return;
    this.#running.set(checkoutId, { ...now, stopping: true });
    try {
      await cancel();
    } catch {
      // It could not be reached: it runs to its own end, and Stop is offered again.
      const still = this.#running.get(checkoutId);
      if (still) this.#running.set(checkoutId, { ...still, stopping: false });
    }
  }

  /** `quiet` leaves the failure to the caller, which shows it in its own form. */
  async run<T>(checkoutId: string, kind: WriteKind, task: (progress: (percent: number | null) => void) => Promise<T>,
    { quiet = false }: { quiet?: boolean } = {}): Promise<WriteResult<T>> {
    if (this.#running.has(checkoutId)) return { ok: false, error: '', busy: true };
    this.#running.set(checkoutId, { kind });
    try {
      const value = await task((percent) => {
        const now = this.#running.get(checkoutId);
        if (now?.kind === kind) this.#running.set(checkoutId, { ...now, percent: percent ?? undefined });
      });
      return { ok: true, value };
    } catch (failure) {
      const error = errorText(failure);
      if (this.#running.get(checkoutId)?.stopping) {
        this.host.stopped(checkoutId);
        return { ok: false, error, stopped: true };
      }
      if (!quiet) this.host.failed(checkoutId, error);
      return { ok: false, error };
    } finally {
      this.#running.delete(checkoutId);
      this.host.refresh(checkoutId);
    }
  }
}
