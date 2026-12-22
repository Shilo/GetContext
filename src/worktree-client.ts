import { invoke } from '@tauri-apps/api/core';
import type { Seen } from './branch-client';

export interface DiscardFile { path: string; previousPath: string | null }

export type IgnoreScope = 'file' | 'folder' | 'extension';

/** Changes set aside: an entry of the repository's stash, which all its folders share. */
export interface Stash {
  oid: string;
  message: string;
  /** The branch it was made on. */
  branch: string | null;
  /** Seconds since the Unix epoch. */
  createdAt: number;
  files: number;
  /** Made by this app. */
  app: boolean;
}

export interface WorktreeClient {
  /** Files go back to the last commit. What they held goes to the Recycle Bin first. */
  discard(checkoutId: string, seen: Seen, files: DiscardFile[]): Promise<{ discarded: number; recycled: number; undo: string | null }>;
  undoDiscard(checkoutId: string, token: string): Promise<{ restored: number }>;
  ignore(checkoutId: string, path: string, scope: IgnoreScope): Promise<void>;
  openInEditor(checkoutId: string, path: string, line: number | null, tool: 'vs_code' | 'cursor' | null): Promise<void>;
  reveal(checkoutId: string, path: string): Promise<void>;
  /** Newest first. */
  stashes(checkoutId: string): Promise<Stash[]>;
  stash(checkoutId: string, seen: Seen, message: string | null): Promise<{ oid: string }>;
  /** `kept`: the files are back, but their staged state is not, so the entry stays. */
  applyStash(checkoutId: string, seen: Seen, oid: string): Promise<{ kept: boolean }>;
  dropStash(checkoutId: string, oid: string): Promise<{ restore: string }>;
  restoreStash(checkoutId: string, oid: string, message: string): Promise<void>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_WORKTREE__?: WorktreeClient }
}

export function createWorktreeClient(): WorktreeClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_WORKTREE__) return window.__GETCONTEXT_TEST_WORKTREE__;
  return {
    discard: (checkoutId, seen, files) => invoke('discard_files', { checkoutId, seen, files }),
    undoDiscard: (checkoutId, token) => invoke('undo_discard', { checkoutId, token }),
    ignore: (checkoutId, path, scope) => invoke('ignore_path', { checkoutId, path, scope }),
    openInEditor: (checkoutId, path, line, tool) => invoke('open_in_editor', { checkoutId, path, line, tool }),
    reveal: (checkoutId, path) => invoke('reveal_file', { checkoutId, path }),
    stashes: (checkoutId) => invoke('stash_list', { checkoutId }),
    stash: (checkoutId, seen, message) => invoke('stash_changes', { checkoutId, seen, message }),
    applyStash: (checkoutId, seen, oid) => invoke('apply_stash', { checkoutId, seen, oid }),
    dropStash: (checkoutId, oid) => invoke('drop_stash', { checkoutId, oid }),
    restoreStash: (checkoutId, oid, message) => invoke('restore_stash', { checkoutId, oid, message }),
  };
}
