import { t } from 'whisper-i18n/svelte';
import type { CheckoutStatus } from './client';
import { commitWork, hasText, offerMessage } from './commit-drafts';
import type { CommitClient } from './commit-client';
import { refusalOf } from './history-client';
import type { HistoryClient, Refusal, Seen } from './history-client';
import type { Notices } from './notices.svelte';
import type { WriteRunner } from './write-runner.svelte';

export interface NamedCommit { oid: string; subject: string }

export interface HistoryHost {
  client: Pick<HistoryClient, 'revert'>;
  commits: Pick<CommitClient, 'undoLast'>;
  writes: WriteRunner;
  notices: Notices;
  /** A commit is gone from the branch, so nothing should offer to change it any more. */
  undone(checkoutId: string, oid: string): void;
  /** Lists the files in the way. Resolves true when the user goes on into conflicts. */
  ask(checkoutId: string, refusal: Refusal, commit: NamedCommit): Promise<boolean>;
  /** A revert stopped in conflicts, which now wait for the user. */
  conflicts(checkoutId: string): void;
}

const nameOf = ({ subject }: NamedCommit) => subject || t('history.noSubject');

/** What a commit's menu changes: undoing the newest one, and reverting any. */
export class HistoryWrites {
  /** The message that still offers to undo a revert, by checkout. */
  readonly #offers = new Map<string, { oid: string; notice: number; shown?: boolean }>();

  constructor(private readonly host: HistoryHost) {}

  /** Takes back the newest commit. Its message goes into the commit form, unless something is written there. */
  async undoLast(checkoutId: string, commit: NamedCommit) {
    const message = await this.#undo(checkoutId, commit.oid);
    if (message === undefined) return;
    const kept = !hasText(commitWork(checkoutId));
    offerMessage(checkoutId, message);
    this.host.notices.add({
      text: t(kept ? 'history.undone' : 'history.undoneOwnText', { subject: nameOf(commit) }), tone: 'success', checkoutId,
    });
  }

  async revert(checkoutId: string, seen: Seen, commit: NamedCommit, allowConflicts = false): Promise<void> {
    const { client, writes, notices } = this.host;
    const result = await writes.run(checkoutId, 'revert', () => client.revert(checkoutId, seen, commit.oid, allowConflicts), { quiet: true });
    if (!result.ok) {
      const refusal = refusalOf(result.error);
      if (!refusal) notices.add({ text: result.busy ? t('next.busy') : result.error, checkoutId });
      else if (await this.host.ask(checkoutId, refusal, commit)) await this.revert(checkoutId, seen, commit, true);
      return;
    }
    if (result.value.state === 'conflicts') {
      notices.add({ text: t('history.revertConflicts', { subject: nameOf(commit) }), checkoutId });
      this.host.conflicts(checkoutId);
      return;
    }
    const { head } = result.value;
    this.#drop(checkoutId);
    this.#offers.set(checkoutId, { oid: head, notice: notices.add({
      text: t('history.reverted', { subject: nameOf(commit) }), tone: 'success', checkoutId,
      action: { label: t('commit.undo'), run: () => void this.#undoRevert(checkoutId, head) },
    }) });
  }

  /** The branch moved on, or the revert was pushed: it can no longer be undone. */
  settle(checkoutId: string, status: CheckoutStatus) {
    const offer = this.#offers.get(checkoutId);
    if (!offer) return;
    if (status.head === offer.oid) {
      offer.shown = true;
      if (status.upstream && !status.publish && status.ahead === 0) this.#drop(checkoutId);
      // A read from before the revert can still arrive after it.
    } else if (offer.shown) this.#drop(checkoutId);
  }

  async #undoRevert(checkoutId: string, oid: string) {
    if (await this.#undo(checkoutId, oid) !== undefined) {
      this.host.notices.add({ text: t('history.revertUndone'), tone: 'success', checkoutId });
    }
  }

  /** Resolves to the commit's message, or to undefined when it was not undone and the user was told why. */
  async #undo(checkoutId: string, oid: string): Promise<string | undefined> {
    const { commits, writes, notices } = this.host;
    const result = await writes.run(checkoutId, 'undoCommit', async () => commits.undoLast?.(checkoutId, oid));
    if (!result.ok) {
      if (result.busy) notices.add({ text: t('next.busy'), checkoutId });
      return undefined;
    }
    this.#drop(checkoutId);
    this.host.undone(checkoutId, oid);
    return result.value?.message;
  }

  #drop(checkoutId: string) {
    const offer = this.#offers.get(checkoutId);
    if (offer) this.host.notices.dismiss(offer.notice);
    this.#offers.delete(checkoutId);
  }
}
