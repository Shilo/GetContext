import { Channel, invoke } from '@tauri-apps/api/core';
import { formatNumber, getLocale, t } from 'whisper-i18n/svelte';
import { intl } from 'whisper-i18n';
import type { WhisperKey } from 'whisper-i18n';
export { formatSize as formatBytes } from './components/review-pane';

export type ScanOutcome = 'complete' | 'cancelled' | 'entry_limit' | 'time_limit' | 'protection_unverified';
export type Kind = 'build' | 'worktree' | 'branch' | 'leftover' | 'repository';
export type ActionKind = 'build' | 'worktree' | 'branch';
export type Drive = { drive: string; available: number; total: number };

export interface Item {
  id: string;
  kind: Kind;
  repository: string;
  path: string;
  branch: string | null;
  oid: string | null;
  base: string | null;
  bytes: number | null;
  files: number;
  partial: boolean;
  quiet_secs: number | null;
  updated_secs: number | null;
  origin: { tool: string; evidence: string; session: string | null } | null;
  caution?: string | null;
  eligible: boolean;
  reason: string;
  checkout_id: string | null;
  related: string[];
}

export type Receipt = Pick<Item, 'id' | 'path' | 'kind' | 'oid' | 'branch'> & {
  at: number;
  detail?: string | null;
  state: 'completed' | 'unconfirmed' | 'partial' | 'stopped' | 'restored';
};
export type Review = { token: string; items: Item[] };
export type ResultRow = { id: string; ok: boolean; message: string };
export type Issue = { path: string; message: string };
export type Progress = { phase: 'repositories' | 'folders' | 'branches'; count: number };
export type CleanupUpdate =
  | { event: 'scope'; repositories: number; drives: Drive[] }
  | ({ event: 'progress' } & Progress)
  | { event: 'checkout'; item: Item; builds: Item[] }
  | { event: 'branches'; items: Item[] }
  | ({ event: 'issue' } & Issue)
  | { event: 'finished'; outcome: ScanOutcome };

interface Operation<T> { done: Promise<T>; cancel: () => Promise<void> }
interface CleanupClient {
  scan: (onUpdate: (update: CleanupUpdate) => void, selectedCheckout?: string, matchSessions?: boolean, draftCheckouts?: string[]) => Operation<void> & { skipBranches: () => Promise<void> };
  prepare: (ids: string[]) => Promise<Review>;
  dismiss: (token: string) => Promise<void>;
  apply: (token: string, onResult: (result: ResultRow) => void, selectedCheckout?: string) => Operation<ResultRow[]>;
  history: (offset: number) => Promise<Receipt[]>;
  restore: (id: string) => Promise<void>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_CLEANUP__?: CleanupClient }
}

let sequence = 0;
export function createCleanupClient(): CleanupClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_CLEANUP__) return window.__GETCONTEXT_TEST_CLEANUP__;
  return {
    scan: scanCleanup,
    prepare: (ids) => invoke('prepare_cleanup', { ids }),
    dismiss: (token) => invoke('dismiss_cleanup', { token }),
    apply(token, onResult, selectedCheckout) {
      const scanId = ++sequence;
      return {
        done: invoke('apply_cleanup', { scanId, token, selectedCheckout, onResult: new Channel<ResultRow>(onResult) }),
        cancel: () => invoke('cancel_cleanup', { scanId }),
      };
    },
    history: (offset) => invoke('cleanup_history', { offset }),
    restore: (id) => invoke('restore_cleanup_branch', { id }),
  };
}

export function scanCleanup(onUpdate: (update: CleanupUpdate) => void, selectedCheckout?: string, matchSessions = false, draftCheckouts: string[] = []) {
  const scanId = ++sequence;
  return {
    done: invoke<void>('scan_cleanup', { scanId, selectedCheckout, matchSessions, draftCheckouts, onUpdate: new Channel<CleanupUpdate>(onUpdate) }),
    cancel: () => invoke<void>('cancel_cleanup', { scanId }),
    skipBranches: () => invoke<void>('cancel_cleanup', { scanId, skipBranches: true }),
  };
}

/** Marks where markup wraps a value inside a translated sentence; see `parts`. */
export const slot = '\u0001';

/** Splits a message translated with `slot` as one value, so the sentence stays whole around the markup. */
export function parts(text: string): [string, string] {
  const [before = '', after = ''] = text.split(slot);
  return [before, after];
}

const actionKeys: Record<ActionKind, { title: WhisperKey; note: WhisperKey; consequence: WhisperKey }> = {
  build: { title: 'cleanup.actions.build.title', note: 'cleanup.actions.build.note', consequence: 'cleanup.actions.build.consequence' },
  worktree: { title: 'cleanup.actions.worktree.title', note: 'cleanup.actions.worktree.note', consequence: 'cleanup.actions.worktree.consequence' },
  branch: { title: 'cleanup.actions.branch.title', note: 'cleanup.actions.branch.note', consequence: 'cleanup.actions.branch.consequence' },
};
export const actionOrder = Object.keys(actionKeys) as ActionKind[];

/** The texts of an action in the active locale; call it where they are shown. */
export function action(kind: ActionKind) {
  const keys = actionKeys[kind];
  return { title: t(keys.title), note: t(keys.note), consequence: t(keys.consequence) };
}

const reviewKeys: Record<ActionKind, [WhisperKey, WhisperKey]> = {
  build: ['cleanup.review.build', 'cleanup.review.buildMatching'],
  worktree: ['cleanup.review.worktree', 'cleanup.review.worktreeMatching'],
  branch: ['cleanup.review.branch', 'cleanup.review.branchMatching'],
};

export function reviewLabel(kind: ActionKind, count: number, filtered: boolean) {
  return t(reviewKeys[kind][filtered ? 1 : 0], { count, n: formatNumber(count) });
}

/** Native execution may reorder the rows, but must return each requested item exactly once. */
export function sameSelection(ids: readonly string[], items: Item[]) {
  const pending = new Set(ids);
  return ids.length > 0 && pending.size === ids.length && items.length === ids.length
    && items.every((item) => canSelect(item) && pending.delete(item.id));
}
export const nouns: Record<Kind, WhisperKey> = {
  build: 'cleanup.nouns.build', worktree: 'cleanup.nouns.worktree', branch: 'cleanup.nouns.branch',
  leftover: 'cleanup.nouns.leftover', repository: 'cleanup.nouns.repository',
};

export function name(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

export function label(item: Pick<Item, 'kind' | 'path' | 'branch'>): string {
  if (item.kind === 'branch') return item.branch ?? name(item.path);
  if (item.kind === 'worktree') return item.branch ?? t('cleanup.detached', { name: name(item.path) });
  return name(item.path);
}

/** The primary project and its linked checkout can be on different drives. */
export function targetDrive(item: Item) {
  return /^[a-z]:[\\/]/i.test(item.path) ? item.path.slice(0, 2).toUpperCase() : '';
}

export function matches(item: Item, query: string) {
  const terms = query.toLowerCase().trim().split(/\s+/);
  const haystack = [item.path, item.branch, item.repository, item.origin?.tool, item.origin?.session,
    item.reason, item.caution, item.oid, ...item.related, t(nouns[item.kind])].filter(Boolean).join(' ').toLowerCase();
  return terms.every((term) => /^[a-z]:/.test(term)
    ? item.path.toLowerCase().replaceAll('/', '\\').startsWith(term.replaceAll('/', '\\'))
    : haystack.includes(term));
}

export function canSelect(item: Item): item is Item & { kind: ActionKind } {
  return item.eligible && !item.partial && actionOrder.some((kind) => kind === item.kind);
}

export function sections(items: Item[], query: string) {
  const compare = intl('Collator', undefined, getLocale()).compare;
  const list = items.filter((item) => !query.trim() || matches(item, query))
    .sort((a, b) => (b.bytes ?? 0) - (a.bytes ?? 0) || compare(a.repository, b.repository) || compare(label(a), label(b)));
  const protectedRows = list.filter((item) => !canSelect(item));
  const groups = actionOrder.map((kind) => ({
    kind, ...action(kind), rows: list.filter((item) => canSelect(item) && item.kind === kind),
  })).filter((group) => group.rows.length);
  const kept = [
    { title: t('cleanup.kept.leftover'), rows: protectedRows.filter((item) => item.kind === 'leftover') },
    { title: t('cleanup.kept.copies'), rows: protectedRows.filter((item) => item.kind === 'repository' && item.related.length) },
    { title: t('cleanup.kept.worktrees'), rows: protectedRows.filter((item) => item.kind === 'worktree') },
    { title: t('cleanup.kept.builds'), rows: protectedRows.filter((item) => item.kind === 'build') },
    { title: t('cleanup.kept.branches'), rows: protectedRows.filter((item) => item.kind === 'branch') },
    { title: t('cleanup.kept.repositories'), rows: protectedRows.filter((item) => item.kind === 'repository' && !item.related.length) },
  ].filter((group) => group.rows.length);
  const storage = groups.filter((group) => group.kind !== 'branch').flatMap((group) => group.rows);
  return { groups, kept, storage, eligible: groups.flatMap((g) => g.rows) };
}

/** Do not count a build a second time inside its containing checkout. */
export function measured(items: Item[]) {
  const folders = items.filter((item) => (item.kind === 'worktree' || item.kind === 'leftover') && item.bytes !== null);
  return { bytes: folders.reduce((sum, item) => sum + (item.bytes ?? 0), 0),
    partial: folders.some((item) => item.partial), count: folders.length };
}
