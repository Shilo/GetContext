import { invoke } from '@tauri-apps/api/core';
import type { CommitRow } from './review-client';

/** What the user was looking at. A write refuses when the checkout is no longer there. */
export interface Seen { head: string | null; branch: string | null }

export interface HistoryQuery {
  /** Taken literally, in any letter case: in the message or the author's name, or the start of an ID. */
  text: string | null;
  /** Only commits that changed this file, also under its earlier names. */
  path: number[] | null;
}

export interface FoundCommit extends CommitRow {
  /** The file's name in this commit, when the search is for one file. */
  path: number[] | null;
  /** Its name before, when this commit renamed it. */
  old_path: number[] | null;
}

/** A page of matches. It can be empty and still have more to search. */
export interface HistorySearchPage {
  tip: string | null;
  commits: FoundCommit[];
  next_offset: number | null;
  /** The time was up: commits from `next_offset` on were not looked at yet. */
  cut: boolean;
  /** Commits looked at so far, from the tip. */
  searched: number;
}

export interface CommitDetails {
  body: string;
  committerName: string;
  committedAt: number;
  parents: string[];
  refs: string[];
  /** A remote branch has it, as far as this PC knows. */
  published: boolean;
  isHead: boolean;
  webUrl: string | null;
}

export interface Reverted { state: 'done' | 'conflicts'; head: string }

/** Pages on the remote's website. Null when the app does not know them. */
export interface WebLinks { repository: string | null; branch: string | null }

export type WebTarget = { kind: 'repository' } | { kind: 'branch' } | { kind: 'commit'; oid: string }
  | { kind: 'file'; path: string; line: number | null };

export interface HistoryClient {
  /** A newer search in the same checkout ends an older one, which then rejects. */
  search(checkoutId: string, query: HistoryQuery, tip: string | null, offset: number | null): Promise<HistorySearchPage>;
  details(checkoutId: string, oid: string): Promise<CommitDetails>;
  /** Without `allowConflicts`, it rejects before touching a file when conflicts are predicted (see `refusalOf`). */
  revert(checkoutId: string, seen: Seen, oid: string, allowConflicts?: boolean): Promise<Reverted>;
  links(checkoutId: string): Promise<WebLinks>;
  openWeb(checkoutId: string, target: WebTarget): Promise<void>;
}

/** A write that stopped because of some files, before it changed anything. */
export interface Refusal { kind: 'blocked' | 'conflicts'; message: string; files: string[] }

/** Reads the core's `blocked:` and `conflicts:` errors. Undefined for any other error. */
export function refusalOf(error: string): Refusal | undefined {
  const [, kind, json] = /^(blocked|conflicts):(\{.*\})$/s.exec(error) ?? [];
  if (!json) return undefined;
  const { message, files } = JSON.parse(json) as { message: string; files: string[] };
  return { kind: kind as Refusal['kind'], message, files };
}

declare global {
  interface Window { __GETCONTEXT_TEST_HISTORY__?: HistoryClient; }
}

export function createHistoryClient(): HistoryClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_HISTORY__) return window.__GETCONTEXT_TEST_HISTORY__;
  return {
    search: (checkoutId, query, tip, offset) => invoke('search_history', { checkoutId, query, tip, offset }),
    details: (checkoutId, oid) => invoke('commit_details', { checkoutId, oid }),
    revert: (checkoutId, seen, oid, allowConflicts) => invoke('revert_commit', { checkoutId, seen, oid, allowConflicts }),
    links: (checkoutId) => invoke('web_links', { checkoutId }),
    openWeb: (checkoutId, target) => invoke('open_web', { checkoutId, target }),
  };
}
