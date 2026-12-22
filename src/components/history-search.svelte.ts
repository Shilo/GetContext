import { errorMessage } from './review-pane';
import { t } from 'whisper-i18n/svelte';
import type { FoundCommit, HistoryClient, HistoryQuery, HistorySearchPage } from '../history-client';

/** Typing a word asks once. */
export const SEARCH_DELAY_MS = 200;

/** The matches found so far, and what they are matches of. */
export interface Found {
  query: HistoryQuery;
  tip: string | null;
  commits: FoundCommit[];
  next: number | null;
  /** The last page ran out of time, so there may be matches further back. */
  cut: boolean;
  searched: number;
}

/** History's search field: text, one file, or both. Only the newest request counts. */
export class HistorySearch {
  text = $state('');
  file = $state.raw<number[]>();
  found = $state.raw<Found>();
  busy = $state(false);
  error = $state('');
  readonly active = $derived(Boolean(this.text.trim() || this.file));
  #request = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly read: (...query: Parameters<HistoryClient['search']> extends [string, ...infer Rest] ? Rest : never) => Promise<HistorySearchPage>) {}

  type(text: string) {
    const same = text.trim() === this.text.trim();
    this.text = text;
    if (same) return;
    this.#reset();
    if (!this.active) return;
    this.busy = true;
    this.#timer = setTimeout(() => void this.start(), SEARCH_DELAY_MS);
  }

  /** Limits the list to one file, or to none. Resolves when its first matches are there. */
  async follow(file: number[] | undefined) {
    this.file = file;
    this.found = undefined;
    await this.start();
  }

  /** Searches from the newest commit. The last matches stay until the new ones are there. */
  async start() {
    this.#reset();
    if (!this.active) return;
    await this.#ask({ text: this.text.trim() || null, path: this.file ?? null });
  }

  /** Goes on where the last page ended. */
  async more() {
    const { found } = this;
    if (!found || found.next === null || this.busy) return;
    await this.#ask(found.query, found);
  }

  dispose() {
    this.#request += 1;
    clearTimeout(this.#timer);
  }

  #reset() {
    this.dispose();
    this.busy = false;
    this.error = '';
    if (!this.active) this.found = undefined;
  }

  async #ask(query: HistoryQuery, from?: Found) {
    const mine = ++this.#request;
    this.busy = true;
    this.error = '';
    try {
      const page = await this.read(query, from?.tip ?? null, from?.next ?? null);
      if (mine !== this.#request) return;
      this.found = {
        query, tip: page.tip, commits: [...from?.commits ?? [], ...page.commits],
        next: page.next_offset, cut: page.cut, searched: page.searched,
      };
    } catch (error) {
      // A search that a newer one replaced ends here too, and is not worth a word.
      if (mine === this.#request) this.error = errorMessage(error, t('history.searchFailed'));
    } finally {
      if (mine === this.#request) this.busy = false;
    }
  }
}

/** A text in pieces, with the ones that match what was searched for. */
export function marked(text: string, query: string | null): { text: string; hit: boolean }[] {
  if (!query) return [{ text, hit: false }];
  const literal = query.replace(/[\\^$.*+?()[\]{}|/]/g, '\\$&');
  // Splitting on a group keeps the matches, at the odd places.
  return text.split(new RegExp(`(${literal})`, 'iu')).map((part, index) => ({ text: part, hit: index % 2 === 1 }))
    .filter((part) => part.text);
}
