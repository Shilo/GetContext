import { SvelteMap } from 'svelte/reactivity';
import { formatNumber, t } from 'whisper-i18n/svelte';
import type { Seen } from './branch-client';
import { changedPaths, seenIn } from './branches.svelte';
import type { CheckoutStatus, FileChange } from './client';
import type { Drafts } from './drafts.svelte';
import { baseName } from './notes';
import type { Note } from './notes';
import type { NotesClient } from './notes-client';
import type { NoticeAction, Notices, Notify } from './notices.svelte';
import { discardable, forBranch, fullPath } from './working-files';
import type { IgnoreScope, Stash, WorktreeClient } from './worktree-client';
import { errorText } from './write-runner.svelte';
import type { WriteKind, WriteRunner } from './write-runner.svelte';

export interface WorkingFilesHost {
  client: WorktreeClient;
  writes: WriteRunner;
  notices: Notices;
  status(checkoutId: string): CheckoutStatus | undefined;
  current(): string | undefined;
  /** The notes on lines, which go with a discarded file and come back with it. */
  notesClient: Pick<NotesClient, 'add' | 'clear'>;
  notes: SvelteMap<string, Note[]>;
  drafts: Drafts;
}

/** `seen` is the state the question describes: a read can replace the status under the open dialog. */
export type FilesQuestion = { checkoutId: string } & (
  | { kind: 'discard'; files: FileChange[]; seen: Seen }
  | { kind: 'setAside'; count: number; seen: Seen; name: string }
  | { kind: 'list' }
);

type Restore = () => Promise<void>;

/** Discards whose Undo is still on screen, as one message. */
interface Discards { notice: number; files: string[]; count: number; recycled: number; notes: number; undo: { token: string; notes: Restore | undefined }[] }

/** What the app does with files in a folder: open, ignore, discard, and set aside. */
export class WorkingFiles {
  question = $state.raw<FilesQuestion>();
  readonly #stashes = new SvelteMap<string, Stash[]>();
  /** Names whose changes could not be set aside, for the next try. */
  readonly #names = new Map<string, string>();
  /** How many entries each checkout's status counted when they were last read. */
  readonly #counted = new Map<string, number>();
  /** The folder each entry was made in, for as long as the app runs. */
  readonly #madeIn = new SvelteMap<string, string>();
  readonly #discards = new Map<string, Discards>();

  constructor(private readonly host: WorkingFilesHost) {}

  // ── one file ─────────────────────────────────────────────────────────
  async open(checkoutId: string, path: string, line?: number): Promise<void> {
    await this.#try(checkoutId, () => this.host.client.openInEditor(checkoutId, path, line ?? null, null));
  }

  async reveal(checkoutId: string, path: string): Promise<void> {
    await this.#try(checkoutId, () => this.host.client.reveal(checkoutId, path));
  }

  /** `folder` makes it a full path. */
  async copyPath(checkoutId: string, path: string, folder?: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(folder === undefined ? path : fullPath(folder, path));
      this.#notify(checkoutId)(t('working.pathCopied'), { tone: 'success' });
    } catch {
      this.#notify(checkoutId)(t('review.file.clipboardFailed'));
    }
  }

  async ignore(checkoutId: string, path: string, scope: IgnoreScope): Promise<void> {
    const done = await this.#write(checkoutId, 'files', () => this.host.client.ignore(checkoutId, path, scope));
    if (done) this.#notify(checkoutId)(t('working.ignored'), { tone: 'success' });
  }

  // ── discard ──────────────────────────────────────────────────────────
  askDiscard(checkoutId: string) {
    const status = this.host.status(checkoutId);
    if (status) this.question = { kind: 'discard', checkoutId, files: discardable(status), seen: seenIn(status) };
  }

  /** From a file's own menu, or from the open question, which knows the state it listed. */
  async discard(checkoutId: string, files: readonly FileChange[]): Promise<void> {
    const asked = this.question?.kind === 'discard' ? this.question.seen : undefined;
    this.question = undefined;
    const status = this.host.status(checkoutId);
    const seen = asked ?? (status && seenIn(status));
    if (!seen || !files.length) return;
    const paths = files.map(({ path }) => path);
    const done = await this.#write(checkoutId, 'files', () => this.host.client.discard(checkoutId, seen,
      files.map(({ path, previousPath }) => ({ path, previousPath: previousPath ?? null }))));
    if (!done) return;
    const { recycled, undo } = done.value;
    const notes = await this.#takeNotes(checkoutId, paths);
    // Discarding file after file keeps one message, and its Undo brings all of them back.
    const last = this.#discards.get(checkoutId);
    const open = last && this.host.notices.list.some(({ id }) => id === last.notice) ? last : undefined;
    if (open) this.host.notices.dismiss(open.notice);
    const all = {
      files: [...open?.files ?? [], ...paths],
      count: (open?.count ?? 0) + paths.length,
      recycled: (open?.recycled ?? 0) + recycled,
      notes: (open?.notes ?? 0) + notes.count,
      undo: [...open?.undo ?? [], ...undo === null ? [] : [{ token: undo, notes: notes.restore }]],
    };
    const said = all.count === 1 ? t('working.discardedOne', { file: baseName(all.files[0]) })
      : t('working.discarded', { count: all.count, n: formatNumber(all.count) });
    const kept = all.recycled ? ` ${t('working.inBin', { count: all.recycled })}` : '';
    const without = all.notes ? ` ${t('working.notesGone', { count: all.notes, n: formatNumber(all.notes) })}` : '';
    const notice = this.host.notices.add({
      checkoutId, tone: 'success', text: said + kept + without,
      action: all.undo.length ? { label: t('app.undo'), run: () => void this.#undoDiscard(checkoutId, all.undo) } : undefined,
    });
    this.#discards.set(checkoutId, { ...all, notice });
  }

  async #undoDiscard(checkoutId: string, undo: Discards['undo']): Promise<void> {
    this.#discards.delete(checkoutId);
    let restored = 0;
    const back: Restore[] = [];
    const failed = new Map<string, Discards['undo']>();
    const again = (left: Discards['undo']) => ({ label: t('app.undo'), run: () => void this.#undoDiscard(checkoutId, left) });
    const result = await this.host.writes.run(checkoutId, 'files', async () => {
      for (const entry of undo.toReversed()) {
        const { token, notes } = entry;
        try {
          restored += (await this.host.client.undoDiscard(checkoutId, token)).restored;
          if (notes) back.push(notes);
        } catch (error) {
          const text = errorText(error);
          failed.set(text, [entry, ...failed.get(text) ?? []]);
        }
      }
    }, { quiet: true });
    if (!result.ok) {
      this.#notify(checkoutId)(t('app.writeBusy'), { action: again(undo) });
      return;
    }
    for (const restore of back) await restore();
    if (restored) this.#notify(checkoutId)(t('working.undone', { count: restored, n: formatNumber(restored) }), { tone: 'success' });
    for (const [error, left] of failed) this.#notify(checkoutId)(error, { action: again(left) });
  }

  /** Takes a discarded file's notes away, so none names a line that is gone. Undo puts them back. */
  async #takeNotes(checkoutId: string, paths: readonly string[]): Promise<{ count: number; restore: Restore | undefined }> {
    const { notes, notesClient, drafts } = this.host;
    const taken = (notes.get(checkoutId) ?? []).filter((note) => paths.includes(note.path));
    const draft = drafts.notes.get(checkoutId);
    const typed = draft && paths.includes(draft.target.path) ? draft : undefined;
    if (!taken.length && !typed) return { count: 0, restore: undefined };
    try {
      const ids = taken.map((note) => note.id);
      if (ids.length) await notesClient.clear(checkoutId, ids);
      notes.set(checkoutId, (notes.get(checkoutId) ?? []).filter((note) => !ids.includes(note.id)));
    } catch (error) {
      this.#notify(checkoutId)(t('working.notesKept', { error: errorText(error) }));
      return { count: 0, restore: undefined };
    }
    if (typed) drafts.notes.delete(checkoutId);
    return { count: taken.length, restore: async () => {
      let draft = typed;
      try {
        for (const note of taken) {
          const again = await notesClient.add(checkoutId, note, note.text, note.from ?? undefined);
          if (draft?.replaces?.id === note.id) draft = { ...draft, replaces: { ...draft.replaces, id: again.id } };
          notes.set(checkoutId, [...notes.get(checkoutId) ?? [], again]);
        }
      } catch (error) {
        this.#notify(checkoutId)(t('notes.saveFailed', { error: errorText(error) }));
      }
      if (draft && !drafts.notes.has(checkoutId)) drafts.notes.set(checkoutId, draft);
    } };
  }

  // ── set aside ────────────────────────────────────────────────────────
  stashes(checkoutId: string | undefined): readonly Stash[] | undefined {
    return checkoutId === undefined ? undefined : this.#stashes.get(checkoutId);
  }

  /** The entries the page offers to bring back, newest first. */
  offered(checkoutId: string, branch: string | null): Stash[] {
    return forBranch(this.#stashes.get(checkoutId) ?? [], branch, (oid) => this.#madeIn.get(oid) === checkoutId);
  }

  /** The status already counts the entries, so the list is read only when that number changed. */
  ensure(checkoutId: string, count: number) {
    if ((this.#counted.get(checkoutId) ?? 0) === count) return;
    this.read(checkoutId, count).catch(() => { /* The list says why when it is opened. */ });
  }

  async read(checkoutId: string, count?: number): Promise<void> {
    if (count !== undefined) this.#counted.set(checkoutId, count);
    try {
      const list = count === 0 ? [] : await this.host.client.stashes(checkoutId);
      this.#stashes.set(checkoutId, list);
      if (count === undefined) this.#counted.set(checkoutId, list.length);
    } catch (error) {
      this.#counted.delete(checkoutId);
      throw error;
    }
  }

  askSetAside(checkoutId: string) {
    const status = this.host.status(checkoutId);
    if (status) this.question = { kind: 'setAside', checkoutId, count: changedPaths(status), seen: seenIn(status), name: this.#names.get(checkoutId) ?? '' };
  }

  showList(checkoutId: string) {
    this.question = { kind: 'list', checkoutId };
  }

  /** Inside a write that is already running. */
  async putAside(checkoutId: string, seen: Seen, name: string | null = null): Promise<void> {
    const { oid } = await this.host.client.stash(checkoutId, seen, name);
    this.#madeIn.set(oid, checkoutId);
    await this.#reread(checkoutId);
  }

  /** The open question's button. */
  async setAside(name: string): Promise<void> {
    const asked = this.question;
    if (asked?.kind !== 'setAside') return;
    this.question = undefined;
    const { checkoutId, count, seen } = asked;
    const done = await this.#write(checkoutId, 'stash', () => this.putAside(checkoutId, seen, name.trim() || null));
    if (!done) return void this.#names.set(checkoutId, name);
    this.#names.delete(checkoutId);
    this.#notify(checkoutId)(t('aside.done', { count, n: formatNumber(count) }), { tone: 'success' });
  }

  async restore(checkoutId: string, stash: Stash): Promise<void> {
    this.question = undefined;
    await this.host.writes.settled(checkoutId);
    const status = this.host.status(checkoutId);
    if (!status) return;
    const done = await this.#write(checkoutId, 'stash', async () => {
      const result = await this.host.client.applyStash(checkoutId, seenIn(status), stash.oid);
      await this.#reread(checkoutId);
      return result;
    });
    if (!done) return;
    if (done.value.kept) this.#notify(checkoutId)(t('aside.kept'));
    else this.#notify(checkoutId)(t('aside.restored', { count: stash.files, n: formatNumber(stash.files) }), { tone: 'success' });
  }

  async drop(checkoutId: string, stash: Stash): Promise<void> {
    this.question = undefined;
    const done = await this.#write(checkoutId, 'stash', async () => {
      await this.host.client.dropStash(checkoutId, stash.oid);
      await this.#reread(checkoutId);
    });
    if (!done) return;
    this.#notify(checkoutId)(t('aside.deleted', { count: stash.files, n: formatNumber(stash.files) }), {
      tone: 'success', action: this.#undoDrop(checkoutId, stash),
    });
  }

  #undoDrop(checkoutId: string, stash: Stash): NoticeAction {
    return { label: t('app.undo'), run: () => void this.#undrop(checkoutId, stash) };
  }

  async #undrop(checkoutId: string, stash: Stash): Promise<void> {
    const result = await this.host.writes.run(checkoutId, 'stash', async () => {
      await this.host.client.restoreStash(checkoutId, stash.oid, stash.message);
      await this.#reread(checkoutId);
    }, { quiet: true });
    if (result.ok) this.#notify(checkoutId)(t('aside.back'), { tone: 'success' });
    // Nothing else in the app brings the entry back, so the offer stays.
    else this.#notify(checkoutId)(result.busy ? t('app.writeBusy') : result.error, { action: this.#undoDrop(checkoutId, stash) });
  }

  /** The write itself worked, so a failed read is not its failure. The next status reads again. */
  async #reread(checkoutId: string): Promise<void> {
    await this.read(checkoutId).catch(() => {});
  }

  // ── shared ───────────────────────────────────────────────────────────
  #notify(checkoutId: string): Notify {
    return this.host.notices.about(checkoutId);
  }

  async #try(checkoutId: string, task: () => Promise<void>): Promise<void> {
    try {
      await task();
    } catch (error) {
      this.#notify(checkoutId)(errorText(error));
    }
  }

  /** The runner reports a failure. A second write is refused with a word, never silently. */
  async #write<T>(checkoutId: string, kind: WriteKind, task: () => Promise<T>): Promise<{ value: T } | undefined> {
    const result = await this.host.writes.run(checkoutId, kind, task);
    if (result.ok) return { value: result.value };
    if (result.busy) this.#notify(checkoutId)(t('app.writeBusy'));
    // The entry may be gone: another folder or tool can change the shared list.
    else if (kind === 'stash') await this.#reread(checkoutId);
    return undefined;
  }
}
