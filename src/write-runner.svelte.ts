import { SvelteMap } from 'svelte/reactivity';

/** What is being written, for the words on screen. A feature adds its own. */
export type WriteKind = 'push' | 'pull' | 'fetch' | 'forcePush' | 'pullRequest'
  | 'switch' | 'branch' | 'files' | 'stash' | 'revert' | 'undoCommit' | 'merge' | 'mergeCheck' | 'operation';

/** What can put other contents into the files of a folder. */
const CHANGES_FILES: ReadonlySet<WriteKind> = new Set(['pull', 'switch', 'files', 'stash', 'revert', 'merge', 'operation']);
/** Talks to a remote and can take long, so the header offers to stop it. The rest ends soon on this PC. */
export const STOPPABLE: ReadonlySet<WriteKind> = new Set(['push', 'pull', 'fetch', 'forcePush']);
/** File events are held back for up to two seconds, so ours still arrive after the write. */
export const OWN_EVENTS_MS = 2500;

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
  /** Resolves once what the last write left behind is on screen. */
  settled?(checkoutId: string): Promise<void>;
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
  /** When a write last changed the files of a checkout. */
  readonly #changed = new Map<string, number>();

  constructor(private readonly host: WriteHost) {}

  busy(checkoutId: string | undefined): RunningWrite | undefined {
    return checkoutId === undefined ? undefined : this.#running.get(checkoutId);
  }

  /** Wait for this before sending the state on screen along with an action. */
  async settled(checkoutId: string): Promise<void> {
    await this.host.settled?.(checkoutId);
  }

  /** Whether files that change there now are most likely the app's own doing, and not an agent's. */
  changesFiles(checkoutId: string): boolean {
    const kind = this.#running.get(checkoutId)?.kind;
    return kind !== undefined && CHANGES_FILES.has(kind) || Date.now() - (this.#changed.get(checkoutId) ?? 0) < OWN_EVENTS_MS;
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
      if (CHANGES_FILES.has(kind)) this.#changed.set(checkoutId, Date.now());
      this.host.refresh(checkoutId);
    }
  }
}
