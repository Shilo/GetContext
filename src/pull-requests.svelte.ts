import { SvelteMap } from 'svelte/reactivity';
import type { GhState } from './next-step-client';

/**
 * What gh said about each checkout's branch. A state is only ever given for
 * the branch it was read for, and an older reply never replaces a newer one.
 */
export class PullRequests {
  readonly #states = new SvelteMap<string, { branch: string | null; state: GhState }>();
  readonly #asked = new Map<string, { branch: string | null; request: number }>();
  #requests = 0;

  constructor(private readonly ask: (checkoutId: string, branch: string | null) => Promise<GhState>) {}

  /** Undefined while gh has not answered for this branch. */
  get(checkoutId: string, branch: string | null): GhState | undefined {
    const known = this.#states.get(checkoutId);
    return known?.branch === branch ? known.state : undefined;
  }

  /** Reads unless this branch was already asked about since the checkout was opened. */
  ensure(checkoutId: string, branch: string | null) {
    if (this.#asked.get(checkoutId)?.branch !== branch) void this.read(checkoutId, branch);
  }

  async read(checkoutId: string, branch: string | null) {
    const request = ++this.#requests;
    this.#asked.set(checkoutId, { branch, request });
    let state: GhState;
    try {
      state = await this.ask(checkoutId, branch);
    } catch (error) {
      state = { gh: 'unavailable', reason: error instanceof Error ? error.message : String(error) };
    }
    if (this.#asked.get(checkoutId)?.request === request) this.#states.set(checkoutId, { branch, state });
  }

  /** The next `ensure` asks again. What is known stays on screen until then. */
  expire(checkoutId: string) {
    this.#asked.delete(checkoutId);
  }
}
