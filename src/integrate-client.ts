import { invoke, isTauri } from '@tauri-apps/api/core';
import type { CheckoutStatus, GitOperation } from './client';

/** What the user was looking at. A write refuses when the checkout has moved on. */
export interface Seen { head: string | null; branch: string | null }
export const seenOf = ({ head, branch }: CheckoutStatus): Seen => ({ head, branch });

/** `branch` is a local branch, or a remote one as `origin/name`. */
export type MergeSource = { kind: 'base' } | { kind: 'upstream' } | { kind: 'branch'; name: string };
export type MergeMode = 'merge' | 'squash';

export interface MergeCommit { oid: string; subject: string; authorName: string; authoredAt: number }

export interface MergePreview {
  sourceName: string;
  sourceOid: string;
  /** What the merge brings, newest first. */
  commits: MergeCommit[];
  /** There are more than the list shows. */
  more: boolean;
  commitCount: number;
  /** Files Git cannot merge by itself. */
  conflicts: string[];
  fastForward: boolean;
  upToDate: boolean;
  /** Local files in the way. */
  dirty: string[];
  /** Why nothing can be merged now. */
  blocked: string | null;
  /** Why only a squash works here. */
  mergeBlocked: string | null;
}

export interface MergeIntoPreview extends MergePreview {
  targetOid: string;
  /** Null when no folder has the branch, or the app does not list that folder. */
  targetCheckoutId: string | null;
  targetPath: string | null;
  /** Uncommitted files here, which the merge leaves out. */
  uncommitted: number;
}

export interface MergeResult {
  /** `stopped`: a hook or signing refused the commit, and the merge stays open. */
  state: 'done' | 'conflicts' | 'staged' | 'stopped';
  head: string;
  /** The prepared commit message of a squash, or what stopped the merge. */
  message: string | null;
  undo: string | null;
  targetCheckoutId: string | null;
  targetPath: string | null;
}

export type ConflictKind = 'both_modified' | 'both_added' | 'deleted_here' | 'deleted_there' | 'other';
/** `file` takes the file as it is in the folder now. */
export type ConflictSide = 'this' | 'other' | 'file';

export interface ConflictFile {
  path: string;
  kind: ConflictKind;
  /** Conflict markers are still in the file. */
  markers: boolean;
  resolved: boolean;
  binary: boolean;
  /** The content that was read. Null when the file is not in the folder. */
  identity: string | null;
  /** What happened, where `kind` is `other`. */
  detail: string | null;
}

export interface OperationState {
  /** `other` also stands for conflicts that belong to no operation, as after a stash. */
  operation: GitOperation;
  sourceName: string | null;
  targetName: string | null;
  thisSide: string;
  otherSide: string;
  step: number | null;
  steps: number | null;
  files: ConflictFile[];
  canContinue: boolean;
  /** Nothing is left of the current commit, and only skipping it leads on. */
  canSkip: boolean;
  canAbort: boolean;
  /** The prepared commit message. */
  message: string | null;
  /** A sentence about a state that needs one. */
  note: string | null;
}

export interface Progress {
  state: 'done' | 'conflicts' | 'stopped';
  head: string | null;
  message: string | null;
  operation: OperationState | null;
}

export interface IntegrateClient {
  /** Changes nothing, like `mergeIntoPreview`. */
  mergePreview(checkoutId: string, seen: Seen, source: MergeSource): Promise<MergePreview>;
  merge(checkoutId: string, seen: Seen, sourceOid: string, sourceName: string, mode: MergeMode): Promise<MergeResult>;
  mergeIntoPreview(checkoutId: string, seen: Seen, targetBranch: string): Promise<MergeIntoPreview>;
  /** Merges this checkout's branch into another one, in the folder that has it. */
  mergeInto(checkoutId: string, seen: Seen, targetBranch: string, targetOid: string, mode: MergeMode): Promise<MergeResult>;
  undoMerge(checkoutId: string, token: string): Promise<{ head: string }>;
  /** Can take over a second in a large repository: never call it on a timer. */
  operationState(checkoutId: string): Promise<OperationState | null>;
  resolveConflict(checkoutId: string, path: string, side: ConflictSide, identity: string | null, seen: Seen): Promise<OperationState | null>;
  continueOperation(checkoutId: string, seen: Seen): Promise<Progress>;
  skipOperation(checkoutId: string, seen: Seen): Promise<Progress>;
  abortOperation(checkoutId: string, seen: Seen): Promise<Progress>;
}

declare global {
  interface Window { __IGC_TEST_INTEGRATE__?: IntegrateClient; }
}

export function createIntegrateClient(): IntegrateClient {
  if (import.meta.env.DEV && window.__IGC_TEST_INTEGRATE__) return window.__IGC_TEST_INTEGRATE__;
  return {
    mergePreview: (checkoutId, seen, source) => invoke('merge_preview', { checkoutId, seen, source }),
    merge: (checkoutId, seen, sourceOid, sourceName, mode) => invoke('merge', { checkoutId, seen, sourceOid, sourceName, mode }),
    mergeIntoPreview: (checkoutId, seen, targetBranch) => invoke('merge_into_preview', { checkoutId, seen, targetBranch }),
    mergeInto: (checkoutId, seen, targetBranch, targetOid, mode) => invoke('merge_into', { checkoutId, seen, targetBranch, targetOid, mode }),
    undoMerge: (checkoutId, token) => invoke('undo_merge', { checkoutId, token }),
    // Outside the desktop app there is no Git to ask, so nothing is unfinished.
    operationState: async (checkoutId) => isTauri() ? invoke('operation_state', { checkoutId }) : null,
    resolveConflict: (checkoutId, path, side, identity, seen) => invoke('resolve_conflict', { checkoutId, path, side, identity, seen }),
    continueOperation: (checkoutId, seen) => invoke('continue_operation', { checkoutId, seen }),
    skipOperation: (checkoutId, seen) => invoke('skip_operation', { checkoutId, seen }),
    abortOperation: (checkoutId, seen) => invoke('abort_operation', { checkoutId, seen }),
  };
}
