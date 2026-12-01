import { invoke } from '@tauri-apps/api/core';
import type { CheckoutStatus, FileChange } from './client';
import { bytesOf } from './review-client';

export interface CommitReceipt {
  oid: string;
  subject: string;
  hookWarnings: string[];
}

export interface CommitClient {
  prepare(checkoutId: string, files: { file: FileChange; staged: boolean }[], status: CheckoutStatus): Promise<{ id: number; files: number }>;
  confirm(checkoutId: string, confirmation: number, message: string): Promise<CommitReceipt>;
  rewrite(checkoutId: string, oid: string, message?: string): Promise<CommitReceipt | null>;
}

declare global {
  interface Window { __IGC_TEST_COMMIT__?: CommitClient; }
}

export function createCommitClient(): CommitClient {
  if (import.meta.env.DEV && window.__IGC_TEST_COMMIT__) return window.__IGC_TEST_COMMIT__;
  return {
    prepare: (checkoutId, files, status) => invoke('prepare_commit', {
      checkoutId, expectedHead: status.head, expectedBranch: status.branch,
      files: files.map(({ file, staged }) => ({ path: bytesOf(file.path), staged })),
    }),
    confirm: (checkoutId, confirmation, message) => invoke('confirm_commit', { checkoutId, confirmation, message }),
    rewrite: (checkoutId, oid, message) => invoke('rewrite_app_commit', { checkoutId, oid, message }),
  };
}
