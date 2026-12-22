import { SvelteMap } from 'svelte/reactivity';
import { formatNumber, t } from 'whisper-i18n/svelte';
import { seenIn } from './branches.svelte';
import type { CheckoutStatus } from './client';
import type { IntegrateClient, MergeIntoPreview, MergeMode, MergePreview, MergeResult, MergeSource } from './integrate-client';
import type { Tone, NoticeAction } from './notices.svelte';
import { errorText } from './write-runner.svelte';
import type { WriteRunner } from './write-runner.svelte';

/** The dialog about merging something into the open checkout's branch. */
export interface MergeAsk {
  checkoutId: string;
  branch: string;
  /** Undefined while a branch is being chosen. */
  source?: MergeSource;
  /** The user chose a branch to merge in, so the dialog lists its commits and offers one commit. */
  chosen?: boolean;
  /** The branches to choose from; undefined until they are read. */
  branches?: string[];
  status: CheckoutStatus;
  preview?: MergePreview;
  error?: string;
}

/** The dialog about merging the open checkout's branch into another one. */
export interface MergeIntoAsk {
  checkoutId: string;
  branch: string;
  target: string;
  status: CheckoutStatus;
  preview?: MergeIntoPreview;
  error?: string;
}

/** The last merge of a checkout, while it can be taken back. */
export interface MergeUndo {
  token: string;
  /** Any checkout of the repository: the one the merge was started from. */
  askedIn: string;
  /** The checkout that changed, and where that left it. */
  changed: string | undefined;
  head: string;
  /** The message a squash offered to the commit form. */
  offered?: string;
  notice: number;
  /** The status showed the merge, so another commit there means it is over. */
  seen?: boolean;
}

export interface MergingHost {
  client: Pick<IntegrateClient, 'mergePreview' | 'merge' | 'mergeIntoPreview' | 'mergeInto' | 'undoMerge'>;
  writes: WriteRunner;
  status(checkoutId: string): CheckoutStatus | undefined;
  /** The checkout on screen. */
  current(): string | undefined;
  branches(checkoutId: string): Promise<string[]>;
  /** Returns the message's ID, for `unsay`. */
  say(checkoutId: string, text: string, options?: { tone?: Tone; action?: NoticeAction; second?: NoticeAction }): number;
  unsay(notice: number): void;
  /** The merge stopped halfway. `message` is what a hook or signing said. */
  stopped(checkoutId: string, message: string | null): void;
  /** A squash is staged: open that checkout with its commit form and this message. */
  commit(checkoutId: string, message: string): void;
  /** Takes the offered message out of the form again, unless it was edited. */
  withdraw(checkoutId: string, message: string): void;
  /** What to offer for a linked folder whose work was merged. */
  cleanup(checkoutId: string): NoticeAction | undefined;
}

/** Whether a merge can run without asking anything first. */
export const isPlain = (preview: MergePreview): boolean => !preview.blocked && !preview.mergeBlocked && !preview.upToDate
  && !preview.conflicts.length && !preview.dirty.length;

/** Why a way of merging cannot be chosen, or undefined when it can. */
export function modeProblem(preview: MergePreview, mode: MergeMode): string | undefined {
  if (mode === 'merge') return preview.mergeBlocked ?? undefined;
  return preview.conflicts.length ? t('merge.squashConflicts') : undefined;
}

/** The same for a merge into another branch, where a squash also needs a folder to commit in. */
export function intoProblem(preview: MergeIntoPreview, target: string, mode: MergeMode): string | undefined {
  if (mode === 'squash' && !preview.targetCheckoutId) return t('merge.squashNeedsFolder', { target });
  return modeProblem(preview, mode);
}

/** Updating this branch from the target first makes the merge possible. */
export const updateHelps = (preview: MergeIntoPreview): boolean => Boolean(preview.blocked) && !preview.upToDate
  && (preview.conflicts.length > 0 || (!preview.targetPath && !preview.fastForward));

const commits = (count: number) => ({ count, n: formatNumber(count) });

/** Merges, each on a click and after a preview, and their undo. */
export class Merging {
  ask = $state.raw<MergeAsk>();
  into = $state.raw<MergeIntoAsk>();
  readonly #checking = new SvelteMap<string, boolean>();
  readonly #undos = new SvelteMap<string, MergeUndo>();
  /** Drops an answer for a dialog that was closed or started over. */
  #turn = 0;

  constructor(private readonly host: MergingHost) {}

  /** A preview is being read for a one-click merge. */
  checking(checkoutId: string | undefined): boolean {
    return checkoutId !== undefined && this.#checking.has(checkoutId);
  }

  /** Chooses a branch to merge in first. */
  async choose(checkoutId: string) {
    const status = this.host.status(checkoutId);
    if (!status?.branch) return;
    const turn = ++this.#turn;
    this.ask = { checkoutId, branch: status.branch, status };
    try {
      const branches = await this.host.branches(checkoutId);
      if (turn === this.#turn && this.ask) this.ask = { ...this.ask, branches: branches.filter((name) => name !== status.branch) };
    } catch (failure) {
      if (turn === this.#turn && this.ask) this.ask = { ...this.ask, branches: [], error: errorText(failure) };
    }
  }

  /**
   * Merges `source` into the checkout. Goes ahead at once when nothing is in
   * the way, and otherwise asks. `confirm` always asks, with the commits listed.
   */
  async start(checkoutId: string, source: MergeSource, { confirm = false }: { confirm?: boolean } = {}) {
    if (this.checking(checkoutId)) return;
    if (this.host.writes.busy(checkoutId)) {
      this.host.say(checkoutId, t('app.writeBusy'));
      return;
    }
    const turn = ++this.#turn;
    await this.host.writes.settled(checkoutId);
    const status = this.host.status(checkoutId);
    if (!status?.branch || confirm && !this.#asks(checkoutId, turn) || this.checking(checkoutId)) return;
    const ask: MergeAsk = { checkoutId, branch: status.branch, source, chosen: confirm, status };
    if (confirm) this.ask = ask;
    else this.#checking.set(checkoutId, true);
    let preview: MergePreview;
    try {
      preview = await this.host.client.mergePreview(checkoutId, seenIn(status), source);
    } catch (failure) {
      if (!confirm) this.host.say(checkoutId, errorText(failure));
      else if (turn === this.#turn) this.ask = { ...ask, error: errorText(failure) };
      return;
    } finally {
      this.#checking.delete(checkoutId);
    }
    if (confirm) {
      if (turn === this.#turn) this.ask = { ...ask, preview };
    } else if (preview.upToDate) {
      this.host.say(checkoutId, t('merge.upToDate', { source: preview.sourceName }), { tone: 'success' });
    } else if (isPlain(preview)) await this.#merge(ask, preview, 'merge');
    // Never a dialog about a checkout that is no longer on screen.
    else if (this.host.current() !== checkoutId) this.host.say(checkoutId, t('merge.needsLook', { source: preview.sourceName }));
    else if (turn === this.#turn) this.ask = { ...ask, preview };
  }

  /** The dialog's button: merges what its preview shows. */
  async confirm(mode: MergeMode) {
    const ask = this.ask;
    if (ask?.preview) await this.#merge(ask, ask.preview, mode);
  }

  /** Reads the preview again, after something in the way was moved. */
  async retry() {
    const ask = this.ask;
    if (!ask?.source) return;
    this.close();
    await this.start(ask.checkoutId, ask.source, { confirm: ask.chosen });
  }

  /** Whether a question from this turn may still open: never over another checkout. */
  #asks(checkoutId: string, turn: number): boolean {
    return turn === this.#turn && this.host.current() === checkoutId;
  }

  close() {
    this.#turn += 1;
    this.ask = undefined;
    this.into = undefined;
  }

  async #merge(ask: MergeAsk, preview: MergePreview, mode: MergeMode) {
    const { checkoutId, status, branch, chosen } = ask;
    const result = await this.host.writes.run(checkoutId, 'merge',
      () => this.host.client.merge(checkoutId, seenIn(status), preview.sourceOid, preview.sourceName, mode), { quiet: true });
    if (!result.ok) {
      const error = result.busy ? t('app.writeBusy') : result.error;
      if (this.ask === ask) this.ask = { ...ask, error };
      else this.host.say(checkoutId, error);
      return;
    }
    if (this.ask === ask) this.close();
    const { value } = result;
    if (value.state === 'conflicts' || value.state === 'stopped') this.host.stopped(checkoutId, value.message);
    else if (value.state === 'staged') this.#staged(checkoutId, checkoutId, value, preview.sourceName);
    else {
      const said = { ...commits(preview.commitCount), source: preview.sourceName, target: branch };
      this.#remember(checkoutId, checkoutId, checkoutId, value, chosen ? t('merge.merged', said) : t('merge.updated', said));
    }
  }

  /** Shows what merging the checkout's branch into `target` would do. */
  async openInto(checkoutId: string, target: string, error?: string) {
    const turn = ++this.#turn;
    await this.host.writes.settled(checkoutId);
    const status = this.host.status(checkoutId);
    if (!status?.branch || !this.#asks(checkoutId, turn)) return;
    const ask: MergeIntoAsk = { checkoutId, branch: status.branch, target, status, error };
    this.into = ask;
    try {
      const preview = await this.host.client.mergeIntoPreview(checkoutId, seenIn(status), target);
      if (turn === this.#turn) this.into = { ...ask, preview };
    } catch (failure) {
      if (turn === this.#turn) this.into = { ...ask, error: error ?? errorText(failure) };
    }
  }

  async confirmInto(mode: MergeMode) {
    const ask = this.into;
    if (!ask?.preview) return;
    const { checkoutId, status, target, branch, preview } = ask;
    const merge = () => this.host.client.mergeInto(checkoutId, seenIn(status), target, preview.targetOid, mode);
    const other = preview.targetCheckoutId;
    // Two folders take part, so neither gets another write meanwhile.
    const result = await this.host.writes.run(checkoutId, 'merge', async () => {
      if (!other || other === checkoutId) return merge();
      const inner = await this.host.writes.run(other, 'merge', merge, { quiet: true });
      if (inner.ok) return inner.value;
      throw new Error(inner.busy ? t('merge.targetBusy', { target }) : inner.error);
    }, { quiet: true });
    if (!result.ok) {
      const error = result.busy ? t('app.writeBusy') : result.error;
      // The other branch may have moved: show the merge as it is now, with what went wrong.
      if (this.into !== ask) return void this.host.say(checkoutId, error);
      this.into = { ...ask, error };
      await this.openInto(checkoutId, target, error);
      return;
    }
    if (this.into === ask) this.close();
    const { value } = result;
    const changed = value.targetCheckoutId ?? undefined;
    if (value.state === 'staged' && changed) this.#staged(checkoutId, changed, value, branch);
    else this.#remember(checkoutId, checkoutId, changed, value, t('merge.merged', { ...commits(preview.commitCount), source: branch, target }),
      this.host.cleanup(checkoutId));
  }

  /** Whether the checkout's last merge can still be taken back, as far as the screen knows. */
  canUndo(checkoutId: string | undefined): boolean {
    return checkoutId !== undefined && this.#undos.has(checkoutId);
  }

  async undo(checkoutId: string) {
    const undo = this.#undos.get(checkoutId);
    if (!undo) return;
    const take = () => this.host.client.undoMerge(undo.askedIn, undo.token);
    const { changed } = undo;
    const result = await this.host.writes.run(checkoutId, 'merge', async () => {
      if (!changed || changed === checkoutId) return take();
      const inner = await this.host.writes.run(changed, 'merge', take, { quiet: true });
      if (inner.ok) return inner.value;
      throw new Error(inner.busy ? t('app.writeBusy') : inner.error);
    }, { quiet: true });
    if (!result.ok) {
      this.host.say(checkoutId, result.busy ? t('app.writeBusy') : result.error);
      return;
    }
    this.#forget(checkoutId);
    if (undo.offered !== undefined) this.host.withdraw(checkoutId, undo.offered);
    this.host.say(checkoutId, t('merge.undone'), { tone: 'success' });
  }

  /** A newer status: once the branch has another commit, the merge is not the last thing there anymore. */
  follow(checkoutId: string, status: CheckoutStatus) {
    for (const [key, undo] of this.#undos) {
      if (undo.changed !== checkoutId) continue;
      if (status.head === undo.head) undo.seen = true;
      else if (undo.seen) this.#forget(key);
    }
  }

  #forget(checkoutId: string) {
    const undo = this.#undos.get(checkoutId);
    if (undo) this.host.unsay(undo.notice);
    this.#undos.delete(checkoutId);
  }

  #staged(askedIn: string, checkoutId: string, result: MergeResult, source: string) {
    this.#remember(checkoutId, askedIn, checkoutId, result, t('merge.staged', { source }), undefined, result.message ?? '');
    this.host.commit(checkoutId, result.message ?? '');
  }

  #remember(checkoutId: string, askedIn: string, changed: string | undefined, { undo: token, head }: MergeResult, text: string,
    second?: NoticeAction, offered?: string) {
    this.#forget(checkoutId);
    const action = token ? { label: t('app.undo'), run: () => void this.undo(checkoutId) } : undefined;
    const notice = this.host.say(checkoutId, text, { tone: 'success', action, second });
    if (token) this.#undos.set(checkoutId, { token, askedIn, changed, head, offered, notice });
  }
}
