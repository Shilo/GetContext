import { Channel, invoke } from '@tauri-apps/api/core';
import { t } from 'whisper-i18n/svelte';
import type { CheckoutStatus, FileChange } from './client';
import { bytesOf, decodePayload } from './review-client';

export interface CommitReceipt {
  oid: string;
  subject: string;
  message: string;
  hookWarnings: string[];
}

/** What a commit is doing. A hook or a signature can take minutes and has no time limit. */
export type CommitStep = { step: 'saving' | 'signing' } | { step: 'hook'; hook: string };

/** A hook changed files, so nothing was committed yet. */
export interface HookChange {
  state: 'hookChanged';
  reason: string;
  output: string;
  paths: number[][];
  /** The version the hook staged, ready to commit. Without it, the files changed on disk. */
  preview: CommitPreview | null;
}

/** A hook refused the commit. Nothing was committed. */
export interface HookRefusal {
  state: 'hookRefused';
  /** The message for the user. */
  reason: string;
  /** For the text an agent gets: which hook, its redacted output and its exit code. */
  hook: string;
  output: string;
  code: number | null;
}

type Unsettled = { state: 'indexNeedsReview' | 'publicationUncertain'; oid: string };
export type CommitOutcome = { state: 'complete'; receipt: CommitReceipt } | HookChange | HookRefusal | Unsettled;

export function commitRecovery(outcome: Unsettled): string {
  const oid = outcome.oid.slice(0, 8);
  return outcome.state === 'indexNeedsReview'
    ? t('commit.indexNeedsReview', { oid })
    : t('commit.publicationUncertain', { oid });
}

export interface CommitPreview {
  /** Null when some files can't be committed: see `problems`. */
  id: number | null;
  files: CommitPreviewFile[];
  /** Selected files with nothing to store, such as line endings Git normalizes. */
  unchanged?: number[][];
  problems?: { path: number[]; reason: string }[];
  /** The message Git kept for a squash merge. */
  message?: string | null;
  /** Set when Git has no author: what is configured so far. */
  identity?: CommitIdentity | null;
}

export interface CommitIdentity { name: string; email: string }
export type CommitPreviewFile = ReviewedFile<{ text: string }>;

interface ReviewedFile<Patch> {
  path: number[];
  oldPath?: number[] | null;
  staged: boolean;
  /** A new file that usually holds secrets: committed only when the user ticks it. */
  secretAdded?: boolean;
  /** Text when missing. Other files are committed too, but have no patch to show. */
  content?: 'text' | 'binary' | 'tooLarge' | 'notUtf8';
  size?: number | null;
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
  /** The commit the page has shown as the newest one here. */
  arrived?: string;
}

/** A path's staged and working versions, as a commit chooses between them. */
export interface CommitFile { path: string; staged?: FileChange; working?: FileChange }

export function groupFiles(snapshot: CheckoutStatus): CommitFile[] {
  const byPath = new Map<string, CommitFile>();
  for (const file of snapshot.files) {
    // A nested repository or worktree is listed as a folder. It can't be committed from here.
    if (file.kind === 'conflict' || file.path.endsWith('/')) continue;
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
    // A hook can change a file that was only staged when the status was read.
    const file = working ?? staged;
    return file ? [{ file, staged: false, stagedVersion: staged }] : [];
  });
}

export interface UndoneCommit { oid: string; parent: string; message: string }

export interface CommitClient {
  prepare(checkoutId: string, files: CommitSelection[], status: CheckoutStatus): Promise<CommitPreview>;
  confirm(checkoutId: string, confirmation: number, message: string, onStep?: (step: CommitStep) => void): Promise<CommitOutcome>;
  /** Changes the message of the app's last commit, or takes the commit back without one. */
  rewrite(checkoutId: string, oid: string, message?: string, onStep?: (step: CommitStep) => void): Promise<CommitReceipt | null>;
  /** Ends the hook or signature the checkout's commit is waiting for. */
  stop?(checkoutId: string): Promise<void>;
  /** Takes back the newest commit, whoever made it, while it is only on this PC. Files and staging stay. */
  undoLast?(checkoutId: string, head: string): Promise<UndoneCommit>;
  /** Saves the commit author in this repository's own Git config. */
  setIdentity?(checkoutId: string, name: string, email: string): Promise<void>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_COMMIT__?: CommitClient; }
}

export function createCommitClient(): CommitClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_COMMIT__) return window.__GETCONTEXT_TEST_COMMIT__;
  return {
    prepare: async (checkoutId, files, status) => decodePreview(await invoke<ArrayBuffer>('prepare_commit', {
      checkoutId, expectedHead: status.head, expectedBranch: status.branch,
      files: files.map(({ file, staged }) => ({ path: bytesOf(file.path), staged })),
    })),
    confirm: async (checkoutId, confirmation, message, onStep) => decodeOutcome(await invoke<ArrayBuffer>('confirm_commit', {
      checkoutId, confirmation, message, progress: new Channel<CommitStep>(onStep),
    })),
    rewrite: (checkoutId, oid, message, onStep) => invoke('rewrite_app_commit', {
      checkoutId, oid, message, progress: new Channel<CommitStep>(onStep),
    }),
    stop: (checkoutId) => invoke('stop_commit', { checkoutId }),
    undoLast: (checkoutId, head) => invoke('undo_last_commit', { checkoutId, expectedHead: head }),
    setIdentity: (checkoutId, name, email) => invoke('set_commit_identity', { checkoutId, name, email }),
  };
}

type SentPreview = Omit<CommitPreview, 'files'> & { files: ReviewedFile<{ size: number }>[] };

export function decodePreview(response: ArrayBuffer): CommitPreview {
  const { metadata, bytes } = decodePayload<SentPreview>(response);
  return readPreview(metadata, bytes);
}

export function decodeOutcome(response: ArrayBuffer): CommitOutcome {
  type Sent = Exclude<CommitOutcome, HookChange> | (Omit<HookChange, 'preview'> & { preview: SentPreview | null });
  const { metadata, bytes } = decodePayload<Sent>(response);
  if (metadata.state !== 'hookChanged') return metadata;
  return { ...metadata, preview: metadata.preview && readPreview(metadata.preview, bytes) };
}

/** Splits the patch text among its files. Every byte must belong to one, so no change goes unseen. */
function readPreview(sent: SentPreview, bytes: Uint8Array): CommitPreview {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let offset = 0;
  const files = sent.files.map((file) => ({
    ...file,
    patches: file.patches.map(({ source, size }) => {
      if (!Number.isSafeInteger(size) || size <= 0 || size > bytes.length - offset) {
        throw new Error(t('commit.reviewIncomplete'));
      }
      const text = decoder.decode(bytes.subarray(offset, offset + size));
      offset += size;
      return { source, text };
    }),
  }));
  const unseen = files.some((file) => (file.content ?? 'text') === 'text' && !file.patches.length);
  if (unseen || offset !== bytes.length || (sent.id === null ? !sent.problems?.length : !files.length)) {
    throw new Error(t('commit.reviewIncomplete'));
  }
  return { ...sent, files };
}
