import type { CheckoutStatus } from './client';
import { divergedText } from './review-client';
import type { ReplacedCommits, ReviewClient, SyncProgress } from './review-client';
import type { WriteKind, WriteRunner } from './write-runner.svelte';

export interface SyncHost {
  client: Pick<ReviewClient, 'fetch' | 'sync' | 'reviewSyncTarget' | 'replacedCommits' | 'cancelSync'>;
  writes: WriteRunner;
  /** The checkout's status as it is on screen. */
  status(checkoutId: string): CheckoutStatus | undefined;
  done(checkoutId: string, kind: WriteKind): void;
  failed(checkoutId: string, error: string): void;
  /** A push was refused because the remote has other commits. */
  diverged(checkoutId: string, reason: string): void;
}

/** What a force push would replace, with the token that pins it to what was shown. */
export interface Replacement extends ReplacedCommits { token: string }

/**
 * Fetch, pull and push. Pulls and pushes carry a token for the remote state
 * that was on screen, so they refuse when the remote moved since.
 */
export class Sync {
  readonly #targets = new WeakMap<CheckoutStatus, Promise<string>>();

  constructor(private readonly host: SyncHost) {}

  /** Reads the token for the status on screen before it is needed. A click waits for it, or reads it again. */
  review(checkoutId: string): Promise<string> | undefined {
    const status = this.host.status(checkoutId);
    if (!status) return undefined;
    const known = this.#targets.get(status);
    if (known) return known;
    const target = this.host.client.reviewSyncTarget(checkoutId, status);
    this.#targets.set(status, target);
    target.catch(() => { this.#targets.delete(status); });
    return target;
  }

  async fetch(checkoutId: string) {
    await this.#run(checkoutId, 'fetch', (progress) => this.host.client.fetch(checkoutId, progress));
  }

  async pull(checkoutId: string) {
    await this.#withTarget(checkoutId, 'pull', 'pull_fast_forward');
  }

  async push(checkoutId: string) {
    await this.#withTarget(checkoutId, 'push', 'push');
  }

  /** The commits a force push drops from the remote. The token comes first: if the remote moves after it, the push refuses. */
  async replacement(checkoutId: string): Promise<Replacement> {
    const status = this.host.status(checkoutId);
    if (!status) throw new Error();
    const token = await this.host.client.reviewSyncTarget(checkoutId, status);
    return { ...await this.host.client.replacedCommits(checkoutId), token };
  }

  /** Replaces the remote branch with this one. Only ever after its commits were listed and confirmed. */
  forcePush(checkoutId: string, { token }: Replacement): Promise<string | undefined> {
    return this.#run(checkoutId, 'forcePush', (progress) => this.host.client.sync(checkoutId, 'force_push', token, progress), true);
  }

  stop(checkoutId: string) {
    return this.host.writes.stop(checkoutId, () => this.host.client.cancelSync(checkoutId));
  }

  async #withTarget(checkoutId: string, kind: 'pull' | 'push', action: 'pull_fast_forward' | 'push') {
    await this.host.writes.settled(checkoutId);
    const target = this.review(checkoutId);
    if (target) await this.#run(checkoutId, kind, async (progress) => this.host.client.sync(checkoutId, action, await target, progress));
  }

  /** Resolves to why it failed, for a form that shows it itself. */
  async #run(checkoutId: string, kind: WriteKind, task: (progress: (now: SyncProgress) => void) => Promise<void>, inForm = false): Promise<string | undefined> {
    const result = await this.host.writes.run(checkoutId, kind, (progress) => task((now) => progress(now.percent)), { quiet: true });
    if (result.ok) {
      this.host.done(checkoutId, kind);
      return undefined;
    }
    if (result.busy || result.stopped) return undefined;
    const diverged = divergedText(result.error);
    if (inForm) return diverged ?? result.error;
    if (diverged !== undefined) this.host.diverged(checkoutId, diverged);
    else this.host.failed(checkoutId, result.error);
    return undefined;
  }
}
