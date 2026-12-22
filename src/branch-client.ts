import { invoke } from '@tauri-apps/api/core';

/** What was on screen when the user clicked. Every write refuses when the checkout moved on since. */
export interface Seen { head: string | null; branch: string | null }

export interface LocalBranch {
  name: string;
  oid: string;
  subject: string;
  /** Seconds since the Unix epoch. */
  committedAt: number;
  upstream: string | null;
  upstreamGone: boolean;
  ahead: number;
  behind: number;
  /** The checkout that has it, also the one on screen. Null when the app does not list that folder. */
  checkoutId: string | null;
  checkoutPath: string | null;
  /** That checkout is the repository's main folder. */
  main: boolean;
}

/** A remote branch without a local one of the same name. `name` leaves out the remote. */
export interface RemoteBranch { name: string; remote: string; oid: string; subject: string; committedAt: number }

export interface BranchList {
  current: string | null;
  base: string | null;
  /** Newest commit first. */
  local: LocalBranch[];
  remote: RemoteBranch[];
  truncated: boolean;
}

export interface CommitLine { oid: string; subject: string }

export interface BranchClient {
  branches(checkoutId: string): Promise<BranchList>;
  /** Local changes travel along. Rejects with "blocked:" when Git would overwrite some (see `blockedBy`). */
  switchTo(checkoutId: string, seen: Seen, name: string): Promise<void>;
  /** `start` is a commit, or null for the one checked out. */
  create(checkoutId: string, seen: Seen, name: string, start: string | null, switchTo: boolean): Promise<void>;
  checkOutRemote(checkoutId: string, seen: Seen, remote: string, name: string): Promise<void>;
  rename(checkoutId: string, seen: Seen, name: string, newName: string): Promise<void>;
  /** Rejects with "unmerged:" when commits would be on no branch and no remote (see `unmergedIn`). */
  remove(checkoutId: string, name: string, expectedOid: string, evenIfUnmerged: boolean): Promise<{ restore: { name: string; oid: string } }>;
  restore(checkoutId: string, name: string, oid: string): Promise<void>;
  checkName(checkoutId: string, name: string): Promise<{ problem: string | null }>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_BRANCHES__?: BranchClient }
}

export function createBranchClient(): BranchClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_BRANCHES__) return window.__GETCONTEXT_TEST_BRANCHES__;
  return {
    branches: (checkoutId) => invoke('branches', { checkoutId }),
    switchTo: (checkoutId, seen, name) => invoke('switch_branch', { checkoutId, seen, name }),
    create: (checkoutId, seen, name, start, switchTo) => invoke('create_branch', { checkoutId, seen, name, start, switchTo }),
    checkOutRemote: (checkoutId, seen, remote, name) => invoke('check_out_remote_branch', { checkoutId, seen, remote, name }),
    rename: (checkoutId, seen, name, newName) => invoke('rename_branch', { checkoutId, seen, name, newName }),
    remove: (checkoutId, name, expectedOid, evenIfUnmerged) => invoke('delete_branch', { checkoutId, name, expectedOid, evenIfUnmerged }),
    restore: (checkoutId, name, oid) => invoke('restore_branch', { checkoutId, name, oid }),
    checkName: (checkoutId, name) => invoke('check_branch_name', { checkoutId, name }),
  };
}

function detail<T>(error: string, code: string): T | undefined {
  return error.startsWith(code) ? JSON.parse(error.slice(code.length)) as T : undefined;
}

/** The uncommitted files a switch would overwrite, if that is why it was refused. */
export const blockedBy = (error: string) => detail<{ message: string; files: string[] }>(error, 'blocked:');

/** The commits a deletion would leave without a name, if that is why it was refused. */
export const unmergedIn = (error: string) => detail<{ message: string; commits: CommitLine[]; more: boolean }>(error, 'unmerged:');
