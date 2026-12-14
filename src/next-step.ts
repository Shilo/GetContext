import { t } from 'whisper-i18n/svelte';
import type { WhisperKey } from 'whisper-i18n';
import type { CheckoutStatus } from './client';
import type { GhState, PullRequest } from './next-step-client';

/** How long after the last file event a folder counts as still being written. */
export const SETTLE_MS = 45_000;

/** The one next step for the work on screen: commit, then pull request, then its status. */
export type Step =
  | { kind: 'none' }
  | { kind: 'blocked'; text: string }
  | { kind: 'writing'; files: number }
  | { kind: 'commit'; files: number }
  | { kind: 'pullRequest'; commits: number; unread: number; push: boolean }
  | { kind: 'push'; commits: number; enable?: WhisperKey }
  | { kind: 'open'; pullRequest: PullRequest };

export interface StepInput {
  status: CheckoutStatus;
  /** Commits the work added to its base branch. */
  branchCommits: number;
  /** Files on the page not reviewed yet. */
  unread: number;
  /** The base branch, or null on the base branch itself. */
  base: string | null;
  /** Files are still changing in this folder, by the watcher. */
  writing: boolean;
  /** The wait for the last file event was skipped for this visit. */
  anyway: boolean;
  gh: GhState | undefined;
}

/** The files a commit would take: every changed path except conflicts. */
export function commitFiles(status: CheckoutStatus): number {
  return new Set(status.files.filter((file) => file.kind !== 'conflict').map((file) => file.path)).size;
}

/** Why pull requests are off: a key, translated where it is shown. */
export const ENABLE_PULL_REQUESTS: WhisperKey = 'next.enablePullRequests';

export function nextStep(input: StepInput): Step {
  const { status, base, gh } = input;
  const files = commitFiles(status);
  const unpushed = !status.upstream || status.ahead > 0;
  if (status.operation) return { kind: 'blocked', text: t('next.finishOperation', { operation: status.operation }) };
  if (status.files.some((file) => file.kind === 'conflict')) return { kind: 'blocked', text: t('next.resolveConflicts') };
  if (files) {
    if (!status.branch) return { kind: 'blocked', text: t('next.noBranchCommit') };
    if (input.writing && !input.anyway) return { kind: 'writing', files };
    return { kind: 'commit', files };
  }
  if (!status.branch || !status.head) return { kind: 'none' };
  const pullRequest = gh?.gh === 'ready' ? gh.pullRequest : null;
  if (pullRequest?.state === 'OPEN') return { kind: 'open', pullRequest };
  const ownBranch = Boolean(base) && status.branch !== base;
  if (ownBranch && input.branchCommits > 0 && status.hasRemote) {
    if (gh?.gh === 'missing' || gh?.gh === 'signedOut') {
      return unpushed ? { kind: 'push', commits: status.upstream ? status.ahead : input.branchCommits, enable: ENABLE_PULL_REQUESTS } : { kind: 'none' };
    }
    return { kind: 'pullRequest', commits: input.branchCommits, unread: input.unread, push: unpushed };
  }
  if (status.upstream && status.ahead > 0) return { kind: 'push', commits: status.ahead };
  return { kind: 'none' };
}

/** Whether a watcher event this recent still counts as writing. */
export const isWriting = (last: number | undefined, now: number): boolean =>
  last !== undefined && now - last < SETTLE_MS;
