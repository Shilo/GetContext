import { SvelteMap } from 'svelte/reactivity';
import { formatNumber, t } from 'whisper-i18n/svelte';
import { blockedBy, unmergedIn } from './branch-client';
import type { BranchClient, BranchList, CommitLine, LocalBranch, RemoteBranch, Seen } from './branch-client';
import { nameFrom } from './branches';
import type { CheckoutStatus } from './client';
import type { NoticeAction, Notify } from './notices.svelte';
import { errorText } from './write-runner.svelte';
import type { WriteKind, WriteRunner } from './write-runner.svelte';

export const seenIn = ({ head, branch }: CheckoutStatus): Seen => ({ head, branch });

/** Changed files, each counted once. */
export const changedPaths = (status: CheckoutStatus): number => new Set(status.files.map((file) => file.path)).size;

export interface BranchHost {
  client: BranchClient;
  writes: WriteRunner;
  notify(checkoutId: string): Notify;
  /** The status on screen. */
  status(checkoutId: string): CheckoutStatus | undefined;
  /** The checkout on screen: a question about another one would come out of nowhere. */
  current(): string | undefined;
  /** A branch has another name now, for text that is kept by branch. */
  renamed(checkoutId: string, old: string, name: string): void;
  /** Sets every local change aside, inside a write that is already running. */
  setAside(checkoutId: string, seen: Seen): Promise<void>;
}

/** Where a new branch starts, when not at the current commit: at a branch's newest commit, or at one from History. */
export type BranchStart = { oid: string } & ({ name: string } | { subject: string });

/** What has to be answered first. One dialog shows whichever it is. */
export type BranchQuestion = { checkoutId: string } & (
  | { kind: 'create'; name: string; error: string; start?: BranchStart }
  | { kind: 'rename'; branch: LocalBranch; error: string }
  | { kind: 'unmerged'; branch: LocalBranch; commits: CommitLine[]; more: boolean }
  /** `run` is the switch that Git refused, to do again once the changes are out of the way. */
  | { kind: 'blocked'; name: string; from: string | null; files: string[]; count: number; seen: Seen; run: () => Promise<void> }
);

/** Everything the app does with branches: the write, what it says afterwards, and its way back. */
export class Branches {
  question = $state.raw<BranchQuestion>();
  /** The last list read for each checkout, so the menu opens with rows while it reads again. */
  readonly #lists = new SvelteMap<string, BranchList>();

  constructor(private readonly host: BranchHost) {}

  list(checkoutId: string): BranchList | undefined {
    return this.#lists.get(checkoutId);
  }

  async read(checkoutId: string): Promise<void> {
    this.#lists.set(checkoutId, await this.host.client.branches(checkoutId));
  }

  checkName(checkoutId: string, name: string): Promise<{ problem: string | null }> {
    return this.host.client.checkName(checkoutId, name);
  }

  async switchTo(checkoutId: string, name: string): Promise<void> {
    const error = await this.#move(checkoutId, name, 'branch.switched', (seen) => this.host.client.switchTo(checkoutId, seen, name));
    if (error) this.host.notify(checkoutId)(error);
  }

  async checkOutRemote(checkoutId: string, { remote, name }: RemoteBranch): Promise<void> {
    const error = await this.#move(checkoutId, name, 'branch.switched', (seen) => this.host.client.checkOutRemote(checkoutId, seen, remote, name));
    if (error) this.host.notify(checkoutId)(error);
  }

  /** From the menu's "Create branch" row. A name Git refuses opens the form with the reason. */
  async create(checkoutId: string, name: string): Promise<void> {
    const error = await this.#create(checkoutId, name);
    if (!error) return;
    if (this.host.current() === checkoutId) this.askCreate(checkoutId, { name, error });
    else this.host.notify(checkoutId)(error);
  }

  askCreate(checkoutId: string, { name = '', error = '', start }: { name?: string; error?: string; start?: BranchStart } = {}) {
    this.question = { kind: 'create', checkoutId, name, error, start };
  }

  askRename(checkoutId: string, branch: LocalBranch) {
    this.question = { kind: 'rename', checkoutId, branch, error: '' };
  }

  /** The form for the branch on screen, which needs its upstream and so reads the list. */
  async askRenameCurrent(checkoutId: string): Promise<void> {
    try {
      await this.read(checkoutId);
      const list = this.list(checkoutId);
      const branch = list?.local.find(({ name }) => name === list.current);
      if (branch && this.host.current() === checkoutId) this.askRename(checkoutId, branch);
    } catch (error) {
      this.host.notify(checkoutId)(errorText(error));
    }
  }

  /** Sends the open form. A refusal goes back into it, or into a message when it was closed meanwhile. */
  async submit(typed: string): Promise<void> {
    const asked = this.question;
    if (asked?.kind !== 'create' && asked?.kind !== 'rename') return;
    const name = nameFrom(typed);
    const error = asked.kind === 'create' ? await this.#create(asked.checkoutId, name, asked.start)
      : await this.#rename(asked.checkoutId, asked.branch, name);
    if (!error) {
      if (this.question === asked) this.question = undefined;
    } else if (this.question === asked) this.question = { ...asked, error };
    else this.host.notify(asked.checkoutId)(error);
  }

  async #rename(checkoutId: string, branch: LocalBranch, name: string): Promise<string | undefined> {
    const status = this.host.status(checkoutId);
    if (!status || name === branch.name) return undefined;
    const error = await this.#write(checkoutId, 'branch', () => this.host.client.rename(checkoutId, seenIn(status), branch.name, name));
    if (error) return error;
    this.host.renamed(checkoutId, branch.name, name);
    this.host.notify(checkoutId)(t('branch.renamed', { old: branch.name, branch: name }), { tone: 'success' });
    return undefined;
  }

  /** Merged work goes at once, with a way back. Commits that exist nowhere else are listed first. */
  async remove(checkoutId: string, branch: LocalBranch, evenIfUnmerged = false): Promise<void> {
    this.question = undefined;
    const notify = this.host.notify(checkoutId);
    let restore: { name: string; oid: string } | undefined;
    const error = await this.#write(checkoutId, 'branch', async () => {
      ({ restore } = await this.host.client.remove(checkoutId, branch.name, branch.oid, evenIfUnmerged));
    });
    const unmerged = error === undefined ? undefined : unmergedIn(error);
    if (unmerged && this.host.current() === checkoutId) {
      this.question = { kind: 'unmerged', checkoutId, branch, commits: unmerged.commits, more: unmerged.more };
    } else if (error !== undefined) notify(unmerged?.message ?? error);
    else if (restore) {
      const { name, oid } = restore;
      notify(t('branch.deleted', { branch: name }), { tone: 'success', action: this.#undo(checkoutId, name, oid) });
    }
  }

  /** The way on from a refused switch: put every change away, then switch. */
  async setAsideAndSwitch(): Promise<void> {
    const asked = this.question;
    if (asked?.kind !== 'blocked') return;
    this.question = undefined;
    const { checkoutId, name, from, seen, run } = asked;
    let aside = false;
    const error = await this.#write(checkoutId, 'switch', async () => {
      await this.host.setAside(checkoutId, seen);
      aside = true;
      await run();
    });
    const notify = this.host.notify(checkoutId);
    const where = from ? t('branch.asideOn', { branch: from }) : t('branch.aside');
    if (error === undefined) notify(`${t('branch.switched', { branch: name })} ${where}`, { tone: 'success' });
    else notify(aside ? `${blockedBy(error)?.message ?? error}\n\n${where}` : error);
  }

  #create(checkoutId: string, name: string, start?: BranchStart): Promise<string | undefined> {
    return this.#move(checkoutId, name, 'branch.created', (seen) => this.host.client.create(checkoutId, seen, name, start?.oid ?? null, true));
  }

  #undo(checkoutId: string, name: string, oid: string): NoticeAction {
    return { label: t('app.undo'), run: () => void this.#restore(checkoutId, name, oid) };
  }

  async #restore(checkoutId: string, name: string, oid: string): Promise<void> {
    const error = await this.#write(checkoutId, 'branch', () => this.host.client.restore(checkoutId, name, oid));
    const notify = this.host.notify(checkoutId);
    if (error === undefined) notify(t('branch.restored', { branch: name }), { tone: 'success' });
    // Nothing else in the app brings the branch back, so the offer stays.
    else notify(error, { action: this.#undo(checkoutId, name, oid) });
  }

  /** Puts the checkout on another branch. Says what came along, or asks when files are in the way. */
  async #move(checkoutId: string, name: string, done: 'branch.switched' | 'branch.created', task: (seen: Seen) => Promise<void>): Promise<string | undefined> {
    await this.host.writes.settled(checkoutId);
    const status = this.host.status(checkoutId);
    if (!status) return undefined;
    const seen = seenIn(status);
    const count = changedPaths(status);
    const error = await this.#write(checkoutId, 'switch', () => task(seen));
    if (error === undefined) {
      const came = count ? ` ${t('branch.cameAlong', { count, n: formatNumber(count) })}` : '';
      this.host.notify(checkoutId)(t(done, { branch: name }) + came, { tone: 'success' });
      return undefined;
    }
    const blocked = blockedBy(error);
    if (!blocked) return error;
    if (this.host.current() !== checkoutId) return blocked.message;
    this.question = { kind: 'blocked', checkoutId, name, from: seen.branch, files: blocked.files, count, seen, run: () => task(seen) };
    return undefined;
  }

  /** Resolves to why it failed. The checkout is read again either way: Git may have got half way. */
  async #write(checkoutId: string, kind: WriteKind, task: () => Promise<void>): Promise<string | undefined> {
    const result = await this.host.writes.run(checkoutId, kind, task, { quiet: true });
    if (result.ok) return undefined;
    return result.busy ? t('app.writeBusy') : result.error;
  }
}
