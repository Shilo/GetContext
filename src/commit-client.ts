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
