import { invoke } from '@tauri-apps/api/core';
import type { CheckoutStatus, FileChange } from './client';
import { bytesOf, decodePayload } from './review-client';

export interface CommitReceipt {
  oid: string;
  subject: string;
  message: string;
  hookWarnings: string[];
}

export type CommitOutcome = { state: 'complete'; receipt: CommitReceipt } |
  { state: 'indexNeedsReview' | 'publicationUncertain'; oid: string };

export function commitRecovery(outcome: Exclude<CommitOutcome, { state: 'complete' }>): string {
  const oid = outcome.oid.slice(0, 8);
  return outcome.state === 'indexNeedsReview'
    ? `Commit ${oid} created locally. Check staged changes before committing again.`
    : `Commit ${oid} may exist. Check History and staged changes before retrying.`;
}

export interface CommitPreview {
  id: number;
  files: ReviewedFile<{ text: string }>[];
}

interface ReviewedFile<Patch> {
  path: number[];
  staged: boolean;
  patches: ({ source: 'staged' | 'unstaged' | 'untracked' } & Patch)[];
}

export interface CommitSelection {
  file: FileChange;
  staged: boolean;
  stagedVersion?: FileChange;
}

/** The last commit in a folder, kept so its message and Undo outlive a tab switch or an empty page. */
export interface CommitMemory {
  receipt?: CommitReceipt;
  canUndo: boolean;
  notice: string;
  files: number;
  /** Who wrote the message: "You", or the agent CLI that drafted it. */
  wrote: string;
  /** Pushed since: its message can no longer change. */
  pushed: boolean;
  /** Why the push after it did not happen. */
  pushError?: string;
  dismissed?: boolean;
}

/** A path's staged and working versions, as a commit chooses between them. */
export interface CommitFile { path: string; staged?: FileChange; working?: FileChange }

export function groupFiles(snapshot: CheckoutStatus): CommitFile[] {
  const byPath = new Map<string, CommitFile>();
  for (const file of snapshot.files) {
    if (file.kind === 'conflict') continue;
    const entry = byPath.get(file.path) ?? { path: file.path };
    if (file.kind !== 'untracked' && file.index) entry.staged = file;
    if (file.kind === 'untracked' || file.worktree) entry.working = file;
    byPath.set(file.path, entry);
  }
  return [...byPath.values()];
}

/** What a commit takes: the staged version where there is one, unless a path asks for its working file. */
export function selectionOf(files: CommitFile[], included: readonly string[], workingFiles: readonly string[] = []): CommitSelection[] {
  const keep = new Set(included);
  return files.filter(({ path }) => keep.has(path)).flatMap<CommitSelection>(({ path, staged, working }) => {
    if (staged && !workingFiles.includes(path)) return [{ file: staged, staged: true, stagedVersion: staged }];
    return working ? [{ file: working, staged: false, stagedVersion: staged }] : [];
  });
}

export interface CommitClient {
  prepare(checkoutId: string, files: CommitSelection[], status: CheckoutStatus): Promise<CommitPreview>;
  confirm(checkoutId: string, confirmation: number, message: string): Promise<CommitOutcome>;
  rewrite(checkoutId: string, oid: string, message?: string): Promise<CommitReceipt | null>;
}

declare global {
  interface Window { __IGC_TEST_COMMIT__?: CommitClient; }
}

export function createCommitClient(): CommitClient {
  if (import.meta.env.DEV && window.__IGC_TEST_COMMIT__) return window.__IGC_TEST_COMMIT__;
  return {
    prepare: async (checkoutId, files, status) => decodePreview(await invoke<ArrayBuffer>('prepare_commit', {
      checkoutId, expectedHead: status.head, expectedBranch: status.branch,
      files: files.map(({ file, staged, stagedVersion }) => ({
        path: bytesOf(file.path),
        oldPath: stagedVersion?.previousPath ? bytesOf(stagedVersion.previousPath) : null,
        staged,
        hasStaged: Boolean(stagedVersion),
        untracked: file.kind === 'untracked',
      })),
    })),
    confirm: (checkoutId, confirmation, message) => invoke('confirm_commit', { checkoutId, confirmation, message }),
    rewrite: (checkoutId, oid, message) => invoke('rewrite_app_commit', { checkoutId, oid, message }),
  };
}

function decodePreview(response: ArrayBuffer): CommitPreview {
  const { metadata, bytes } = decodePayload<{ id: number; files: ReviewedFile<{ size: number }>[] }>(response);
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let offset = 0;
  const files = metadata.files.map((file) => ({
    ...file,
    patches: file.patches.map(({ source, size }) => {
      if (!Number.isSafeInteger(size) || size <= 0 || size > bytes.length - offset) {
        throw new Error('The commit review is incomplete.');
      }
      const text = decoder.decode(bytes.subarray(offset, offset + size));
      offset += size;
      return { source, text };
    }),
  }));
  if (!files.length || files.some((file) => !file.patches.length) || offset !== bytes.length) {
    throw new Error('The commit review is incomplete.');
  }
  return { id: metadata.id, files };
}
