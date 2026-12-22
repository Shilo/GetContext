import { SvelteMap } from 'svelte/reactivity';
import { typedCheckouts } from './commit-drafts';
import type { NoteTarget } from './notes';

/** A note being written, or a saved one being changed (`replaces`). */
export interface NoteDraft {
  /** The line, with the hash of its text as it was when the note was started. */
  target: NoteTarget & { hash?: string | null };
  text: string;
  revision: number;
  replaces?: { id: number; text: string };
}

export interface PullRequestDraft {
  title: string;
  body: string;
  /** Why it was not published, shown with the text. */
  error?: string;
  /** The text on GitHub that an edit started from. */
  original?: { title: string; body: string };
}

/** Whether the reader typed something that would be lost. */
export const isTyped = (draft: NoteDraft | undefined): boolean =>
  Boolean(draft?.text.trim()) && draft?.text !== draft?.replaces?.text;

/**
 * Text the user typed and has not sent, per checkout, for as long as the app
 * runs. Closing a form or opening another checkout never drops it. Another
 * kind of draft gets its own map here.
 */
export class Drafts {
  /** The one note being written in each checkout, by checkout ID. */
  readonly notes = new SvelteMap<string, NoteDraft>();
  /** By checkout, and the branch a description is for or the number of the pull request it changes. */
  readonly #pullRequests = new SvelteMap<string, PullRequestDraft>();

  pullRequest(checkoutId: string, about: string | number | null): PullRequestDraft | undefined {
    return this.#pullRequests.get(JSON.stringify([checkoutId, about]));
  }

  setPullRequest(checkoutId: string, about: string | number | null, draft: PullRequestDraft | undefined) {
    const key = JSON.stringify([checkoutId, about]);
    if (draft && (draft.title.trim() || draft.body.trim())) this.#pullRequests.set(key, draft);
    else this.#pullRequests.delete(key);
  }

  /** The branch has another name now, and its description is still its own. */
  renameBranch(checkoutId: string, old: string, name: string) {
    const draft = this.pullRequest(checkoutId, old);
    if (!draft) return;
    this.setPullRequest(checkoutId, old, undefined);
    this.setPullRequest(checkoutId, name, draft);
  }

  /** Checkouts with unsent text. Cleanup asks before it removes one. */
  get checkouts(): string[] {
    const ids = [...this.notes].filter(([, draft]) => isTyped(draft)).map(([id]) => id);
    for (const key of this.#pullRequests.keys()) ids.push((JSON.parse(key) as [string])[0]);
    return [...new Set([...ids, ...typedCheckouts()])];
  }
}
