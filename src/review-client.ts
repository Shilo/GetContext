import { Channel, invoke } from '@tauri-apps/api/core';
import { t } from 'whisper-i18n/svelte';
import type { CheckoutStatus } from './client';
import type { WorkSummary } from './recent-work';

export type LocalDiff = 'staged' | 'unstaged' | 'untracked';
export type SyncAction = 'pull_fast_forward' | 'push' | 'force_push';
export interface SyncProgress {
  stage: 'connecting' | 'transferring' | 'updating' | 'hook';
  percent: number | null;
}

/** Why a push was refused because the remote has other commits, without the marker that says so; else undefined. */
export const divergedText = (error: string): string | undefined =>
  error.startsWith('diverged:') ? error.slice('diverged:'.length).trim() : undefined;

/** What a force push would drop from the remote branch. */
export interface ReplacedCommits {
  upstream: string;
  /** The remote branch as this app last saw it. */
  oid: string;
  commits: { oid: string; subject: string; authorName: string; authoredAt: number }[];
  /** There are more than the list shows. */
  more: boolean;
}

export type HandoffTool = 'explorer' | 'terminal' | 'vs_code' | 'cursor' | 't3_code' | 'codex';
export type ReviewRange = { before: string | null; after: string };
export type PatchScope = { kind: 'local'; source: LocalDiff } | { kind: 'range'; range: ReviewRange }
  | { kind: 'base'; before: string | null };

export interface CommitRow {
  oid: string;
  parents: string[];
  author_name: string;
  author_email: string;
  authored_at: number;
  subject: string;
  /** The message after the subject. History shows it when the core sends it. */
  body?: string;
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
  /** The file's name says it holds secrets, so its patch never goes to an AI reviewer. */
  withheld?: boolean;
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

/** A folder as the list showed it when it was marked. What came later stays to review. */
export interface ShownFolder {
  checkoutId: string;
  head: string | null;
  readAt: number;
}

export interface ReviewClient {
  history(checkoutId: string, revision?: string, offset?: number): Promise<HistoryPage>;
  refs(checkoutId: string): Promise<{ refs: ReviewRef[]; has_more: boolean }>;
  rangeFiles(checkoutId: string, revision: string, base?: number[]): Promise<RangeFiles>;
  tree(checkoutId: string, revision: number[], directory: number[]): Promise<ReviewTree>;
  file(checkoutId: string, path: number[], revision?: number[]): Promise<BinaryResponse<FileMetadata>>;
  patch(checkoutId: string, scope: PatchScope, path: number[], oldPath?: number[]): Promise<BinaryResponse<PatchMetadata>>;
  /** Updates every branch of the checkout's remote. Needs no upstream and no branch. */
  fetch(checkoutId: string, onProgress: (progress: SyncProgress) => void): Promise<void>;
  /** A token for the remote state on screen: a sync refuses when the remote moved since. */
  reviewSyncTarget(checkoutId: string, status: CheckoutStatus): Promise<string>;
  /** A push refused because both sides have new commits rejects with a message starting with "diverged:". */
  sync(checkoutId: string, action: SyncAction, reviewedTarget: string, onProgress: (progress: SyncProgress) => void): Promise<void>;
  /** Stops a transfer. Resolves once it has stopped; local steps are never interrupted. */
  cancelSync(checkoutId: string): Promise<void>;
  replacedCommits(checkoutId: string): Promise<ReplacedCommits>;
  open(checkoutId: string, tool: HandoffTool): Promise<void>;
  setViewed?(checkoutId: string, identity: ReviewIdentity, viewed: boolean): Promise<ViewedState>;
  /**
   * Streams one summary for each checkout. List a repository's checkouts
   * together, main folder first. Resolves false when some could not be read.
   */
  recentWork?(checkoutIds: string[], update: (item: WorkSummary) => void): Promise<boolean>;
  /**
   * Marks every file to review in these folders and streams each folder's new
   * summary. Resolves with how many files it marked, and what undoes them.
   */
  markReviewed?(folders: ShownFolder[], update: (item: WorkSummary) => void): Promise<{ batch: number; files: number }>;
  undoReviewed?(batch: number): Promise<void>;
  /** Everything the work changed against its base branch, in page order. */
  snapshot?(checkoutId: string): Promise<[CheckoutStatus, ReviewPage]>;
  page?(checkoutId: string): Promise<ReviewPage>;
  /** A blob by object ID: the reviewed side of "Show only what is new". */
  blob?(checkoutId: string, object: string): Promise<BinaryResponse<FileMetadata>>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_REVIEW__?: ReviewClient; }
}

export function createReviewClient(): ReviewClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_REVIEW__) return window.__GETCONTEXT_TEST_REVIEW__;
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
    fetch: (checkoutId, onProgress) => invoke('fetch_checkout', { checkoutId, progress: new Channel(onProgress) }),
    sync: (checkoutId, action, reviewedTarget, onProgress) => invoke('sync_checkout', {
      checkoutId, action, reviewedTarget, progress: new Channel(onProgress),
    }),
    cancelSync: (checkoutId) => invoke('cancel_sync', { checkoutId }),
    replacedCommits: (checkoutId) => invoke('replaced_commits', { checkoutId }),
    open: (checkoutId, tool) => invoke('open_checkout', { checkoutId, tool }),
    setViewed: (checkoutId, identity, viewed) => invoke('set_viewed', { checkoutId, identity, viewed }),
    recentWork: (checkoutIds, update) => invoke('recent_work', { checkoutIds, updates: new Channel(update) }),
    markReviewed: (folders, update) => invoke('mark_reviewed', { folders, updates: new Channel(update) }),
    undoReviewed: (batch) => invoke('undo_reviewed', { batch }),
    snapshot: (checkoutId) => invoke('review_snapshot', { checkoutId }),
    page: (checkoutId) => invoke('review_page', { checkoutId }),
    blob: (checkoutId, object) => payload('review_blob', { checkoutId, object }),
  };
}

async function payload<T>(command: string, args: Record<string, unknown>): Promise<BinaryResponse<T>> {
  return decodePayload<T>(await invoke<ArrayBuffer>(command, args));
}

export function decodePayload<T>(response: ArrayBuffer): BinaryResponse<T> {
  if (response.byteLength < 4) throw new Error(t('review.responseIncomplete'));
  const size = new DataView(response, 0, 4).getUint32(0, true);
  if (size > response.byteLength - 4) throw new Error(t('review.metadataIncomplete'));
  const metadata = JSON.parse(new TextDecoder().decode(new Uint8Array(response, 4, size))) as T;
  return { metadata, bytes: new Uint8Array(response, 4 + size) };
}

export const bytesOf = (name: string): number[] => Array.from(new TextEncoder().encode(name));
export const textOf = (bytes: ArrayLike<number>): string => new TextDecoder().decode(Uint8Array.from(bytes));


export type PageSource = 'base' | 'untracked' | 'committed' | 'conflict';
export type PageStatus = 'added' | 'modified' | 'deleted' | 'renamed' | 'copied' | 'conflict';

export interface PageFile {
  path: number[];
  oldPath: number[] | null;
  status: PageStatus;
  source: PageSource;
  /** Committed files only. An uncommitted file's identity comes with its patch. */
  identity: ReviewIdentity | null;
  state: ViewedState;
  generated: boolean;
  /** Counted as reviewed: its commit is older than the review baseline. */
  beforeBaseline: boolean;
  /** The reviewed version of a file that changed since, when Git still has it. */
  reviewedBlob: string | null;
  /** Differs once an uncommitted file is written again. Absent when that is unknown. */
  stamp?: string | null;
}

export type PageSection =
  | { kind: 'uncommitted'; files: PageFile[] }
  | { kind: 'commit'; commit: CommitRow; files: PageFile[] }
  | { kind: 'earlier'; files: PageFile[] };

export interface ReviewPage {
  head: string | null;
  /** The base branch, or null when the page lists the base branch's own recent commits. */
  base: string | null;
  before: string | null;
  sections: PageSection[];
  toReview: number;
  /** Folders that are repositories or worktrees of their own. Their files belong to them. */
  nestedRepositories?: number[][];
  truncated: boolean;
}

/** Both whole versions of a changed file. One in the folder is read as it is now. */
export async function wholeVersions(client: ReviewClient, checkoutId: string, identity: ReviewIdentity | null | undefined, committed: boolean) {
  if (!identity?.before || !client.blob) throw new Error('This change has no earlier version.');
  const [before, after] = await Promise.all([
    client.blob(checkoutId, identity.before.oid),
    committed && identity.after ? client.blob(checkoutId, identity.after.oid) : client.file(checkoutId, identity.path),
  ]);
  return { oldText: textOf(before.bytes), newText: textOf(after.bytes) };
}
