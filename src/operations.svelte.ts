import { SvelteMap } from 'svelte/reactivity';
import { t } from 'whisper-i18n/svelte';
import type { Seen } from './branch-client';
import { seenIn } from './branches.svelte';
import type { CheckoutStatus } from './client';
import type { ConflictFile, ConflictSide, IntegrateClient, OperationState, Progress } from './integrate-client';
import { isUnfinished, operationTitle } from './operation';
import { errorText } from './write-runner.svelte';
import type { WriteRunner } from './write-runner.svelte';

export interface Unfinished {
  /** Undefined until it was read; null when Git knows nothing unfinished. */
  state?: OperationState | null;
  reading: boolean;
  /** Why the last read failed. */
  error?: string;
  /** What stopped the last step: a hook, signing, or a refusal. Kept until the next one. */
  said?: string;
}

export interface OperationsHost {
  client: Pick<IntegrateClient, 'operationState' | 'resolveConflict' | 'continueOperation' | 'skipOperation' | 'abortOperation'>;
  writes: WriteRunner;
  status(checkoutId: string): CheckoutStatus | undefined;
  /** It ended, by finishing it or by aborting. `message` is something the user should know. */
  ended(checkoutId: string, how: 'finished' | 'aborted', was: OperationState, message: string | null): void;
  /** A step did not finish it, and the panel says why. `text` is for a user who opened another checkout meanwhile. */
  stopped(checkoutId: string, text: string): void;
}

/**
 * Each checkout's unfinished merge or rebase. The state is read once for each
 * status that shows one, so it follows refreshes and never runs on a timer.
 */
export class Operations {
  readonly #open = new SvelteMap<string, Unfinished>();
  readonly #read = new Map<string, CheckoutStatus>();
  /** A read that started before a newer answer arrived is dropped. */
  readonly #turns = new Map<string, number>();

  constructor(private readonly host: OperationsHost) {}

  get(checkoutId: string | undefined): Unfinished | undefined {
    return checkoutId === undefined ? undefined : this.#open.get(checkoutId);
  }

  /** The status on screen changed. */
  follow(checkoutId: string, status: CheckoutStatus) {
    if (this.#read.get(checkoutId) === status) return;
    this.#read.set(checkoutId, status);
    if (isUnfinished(status)) void this.read(checkoutId);
    else {
      this.#turn(checkoutId);
      this.#open.delete(checkoutId);
    }
  }

  async read(checkoutId: string) {
    const turn = this.#turn(checkoutId);
    this.#set(checkoutId, { reading: true });
    try {
      const state = await this.host.client.operationState(checkoutId);
      if (turn === this.#turns.get(checkoutId)) this.#set(checkoutId, { state, reading: false, error: undefined });
    } catch (failure) {
      if (turn === this.#turns.get(checkoutId)) this.#set(checkoutId, { reading: false, error: errorText(failure) });
    }
  }

  /** Keeps what a hook or signing said about the step that just stopped. */
  say(checkoutId: string, message: string | null) {
    this.#set(checkoutId, { said: message ?? undefined });
  }

  async resolve(checkoutId: string, file: ConflictFile, side: ConflictSide) {
    const result = await this.#act(checkoutId, (seen) =>
      this.host.client.resolveConflict(checkoutId, file.path, side, file.identity, seen));
    if (result.ok) this.#answer(checkoutId, result.value);
    else this.#stopped(checkoutId, result.error);
  }

  async finish(checkoutId: string, how: 'continue' | 'skip') {
    const was = this.get(checkoutId)?.state;
    const { client } = this.host;
    const result = await this.#act(checkoutId, (seen) =>
      how === 'skip' ? client.skipOperation(checkoutId, seen) : client.continueOperation(checkoutId, seen));
    if (!result.ok) this.#stopped(checkoutId, result.error);
    else this.#progress(checkoutId, result.value, 'finished', was);
  }

  /** Resolves to why it did not abort, for the question that is still open. */
  async abort(checkoutId: string): Promise<string | undefined> {
    const was = this.get(checkoutId)?.state;
    const result = await this.#act(checkoutId, (seen) => this.host.client.abortOperation(checkoutId, seen));
    if (!result.ok) return result.error;
    this.#progress(checkoutId, result.value, 'aborted', was);
    return undefined;
  }

  #progress(checkoutId: string, { state, message, operation }: Progress, how: 'finished' | 'aborted', was: OperationState | null | undefined) {
    this.#answer(checkoutId, operation);
    if (state === 'done') {
      if (was) this.host.ended(checkoutId, how, was, message);
    } else this.#stopped(checkoutId, message, operation);
  }

  #stopped(checkoutId: string, message: string | null, state?: OperationState | null) {
    this.say(checkoutId, message);
    const text = message ?? (state && operationTitle(state));
    if (text) this.host.stopped(checkoutId, text);
  }

  /** `null` is over: until the status says so too, it is still being read. */
  #answer(checkoutId: string, state: OperationState | null) {
    this.#turn(checkoutId);
    if (state) this.#set(checkoutId, { state, reading: false, error: undefined });
    else this.#open.set(checkoutId, { reading: true });
  }

  async #act<T>(checkoutId: string, task: (seen: Seen) => Promise<T>): Promise<{ ok: true; value: T } | { ok: false; error: string }> {
    await this.host.writes.settled(checkoutId);
    const status = this.host.status(checkoutId);
    if (!status) return { ok: false, error: t('operation.changed') };
    this.say(checkoutId, null);
    const result = await this.host.writes.run(checkoutId, 'operation', () => task(seenIn(status)), { quiet: true });
    if (result.ok) return result;
    return { ok: false, error: result.busy ? t('app.writeBusy') : result.error };
  }

  #turn(checkoutId: string): number {
    const next = (this.#turns.get(checkoutId) ?? 0) + 1;
    this.#turns.set(checkoutId, next);
    return next;
  }

  #set(checkoutId: string, change: Partial<Unfinished>) {
    this.#open.set(checkoutId, { reading: false, ...this.#open.get(checkoutId), ...change });
  }
}
