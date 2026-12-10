import { Channel, invoke } from '@tauri-apps/api/core';
import type { CheckoutStatus, FileChange } from './client';
import type { WorkSummary } from './recent-work';

export type LocalDiff = 'staged' | 'unstaged' | 'untracked';
export type SyncAction = 'fetch' | 'pull_fast_forward' | 'push';
export type HandoffTool = 'explorer' | 'terminal' | 'vs_code' | 'cursor';
export type ReviewRange = { before: string | null; after: string };
export type PatchScope = { kind: 'local'; source: LocalDiff } | { kind: 'range'; range: ReviewRange };

export interface CommitRow {
  oid: string;
  parents: string[];
  author_name: string;
  author_email: string;
  authored_at: number;
  subject: string;
}

export interface HistoryPage {
  tip: string | null;
  commits: CommitRow[];
  next_offset: number | null;
}

export interface ReviewRef {
  name: number[];
  oid: string;
}

export interface TreeEntry {
  name: number[];
  oid: string;
  mode: number;
  kind: 'directory' | 'file' | 'symlink' | 'submodule';
}

export interface ReviewTree {
  commit: string | null;
  entries: TreeEntry[];
}

export interface ReviewSide {
  oid: string | null;
  mode: number;
}

export interface ReviewChange {
  path: number[];
  old_path: number[] | null;
  kind: 'added' | 'modified' | 'deleted' | 'renamed' | 'copied' | 'type_changed' | 'unmerged';
  before: ReviewSide | null;
  after: ReviewSide | null;
}

export interface RangeFiles {
  range: ReviewRange;
  files: ReviewChange[];
  viewed_paths?: number[][];
}

export interface FileMetadata {
  size: number;
  too_large: boolean;
  binary: boolean | null;
  lfs: { sha256: string; size: number } | null;
  line_endings: 'none' | 'lf' | 'crlf' | 'mixed' | null;
}

export interface PatchMetadata {
  change: ReviewChange | null;
  before: FileMetadata | null;
  after: FileMetadata | null;
  binary: boolean;
  line_endings_only: boolean;
  too_large: boolean;
  review_identity?: ReviewIdentity | null;
  review_state?: ViewedState | null;
}

export type ViewedState = 'unseen' | 'seen' | 'changedSinceSeen';
export interface ReviewIdentity {
  path: number[];
  old_path: number[] | null;
  kind: ReviewChange['kind'];
  before: { oid: string; mode: number } | null;
  after: { oid: string; mode: number } | null;
}

export interface BinaryResponse<T> {
  metadata: T;
  bytes: Uint8Array<ArrayBuffer>;
}

export interface ReviewClient {
  history(checkoutId: string, revision?: string, offset?: number): Promise<HistoryPage>;
  refs(checkoutId: string): Promise<{ refs: ReviewRef[]; has_more: boolean }>;
  rangeFiles(checkoutId: string, revision: string, base?: number[]): Promise<RangeFiles>;
  tree(checkoutId: string, revision: number[], directory: number[]): Promise<ReviewTree>;
  file(checkoutId: string, path: number[], revision?: number[]): Promise<BinaryResponse<FileMetadata>>;
  patch(checkoutId: string, scope: PatchScope, path: number[], oldPath?: number[]): Promise<BinaryResponse<PatchMetadata>>;
  reviewSyncTarget?(checkoutId: string, status: CheckoutStatus): Promise<string>;
  sync(checkoutId: string, action: SyncAction, reviewedTarget: string): Promise<void>;
  open(checkoutId: string, tool: HandoffTool): Promise<void>;
  setViewed?(checkoutId: string, identity: ReviewIdentity, viewed: boolean): Promise<ViewedState>;
  /**
   * Streams one summary for each checkout. List a repository's checkouts
   * together, main folder first. Resolves false when some could not be read.
   */
  recentWork?(checkoutIds: string[], update: (item: WorkSummary) => void): Promise<boolean>;
}

declare global {
  interface Window { __IGC_TEST_REVIEW__?: ReviewClient; }
}

export function createReviewClient(): ReviewClient {
  if (import.meta.env.DEV && window.__IGC_TEST_REVIEW__) return window.__IGC_TEST_REVIEW__;
  return {
    history: (checkoutId, revision, offset) => invoke('history', { checkoutId, revision, offset }),
    refs: (checkoutId) => invoke('review_refs', { checkoutId }),
    rangeFiles: (checkoutId, revision, base) => invoke('range_files', { checkoutId, revision, base }),
    tree: (checkoutId, revision, directory) => invoke('review_tree', { checkoutId, revision, directory }),
    file: (checkoutId, path, revision) => payload('review_file', { checkoutId, path, revision }),
    patch: (checkoutId, scope, path, oldPath) => payload('review_patch', { checkoutId, scope, path, oldPath }),
    reviewSyncTarget: (checkoutId, status) => invoke('review_sync_target', {
      checkoutId, expectedBranch: status.branch, expectedHead: status.head, expectedUpstream: status.upstream,
    }),
    sync: (checkoutId, action, reviewedTarget) => invoke('sync_checkout', { checkoutId, action, reviewedTarget }),
    open: (checkoutId, tool) => invoke('open_checkout', { checkoutId, tool }),
    setViewed: (checkoutId, identity, viewed) => invoke('set_viewed', { checkoutId, identity, viewed }),
    recentWork: (checkoutIds, update) => invoke('recent_work', { checkoutIds, updates: new Channel(update) }),
  };
}

async function payload<T>(command: string, args: Record<string, unknown>): Promise<BinaryResponse<T>> {
  return decodePayload<T>(await invoke<ArrayBuffer>(command, args));
}

export function decodePayload<T>(response: ArrayBuffer): BinaryResponse<T> {
  if (response.byteLength < 4) throw new Error('The review response is incomplete.');
  const size = new DataView(response, 0, 4).getUint32(0, true);
  if (size > response.byteLength - 4) throw new Error('The review metadata is incomplete.');
  const metadata = JSON.parse(new TextDecoder().decode(new Uint8Array(response, 4, size))) as T;
  return { metadata, bytes: new Uint8Array(response, 4 + size) };
}

export const bytesOf = (name: string): number[] => Array.from(new TextEncoder().encode(name));
export const textOf = (bytes: ArrayLike<number>): string => new TextDecoder().decode(Uint8Array.from(bytes));

export function localScopes(file: FileChange): LocalDiff[] {
  if (file.kind === 'untracked') return ['untracked'];
  if (file.kind === 'conflict') return [];
  const sources: LocalDiff[] = [];
  if (file.index) sources.push('staged');
  if (file.worktree) sources.push('unstaged');
  return sources;
}
