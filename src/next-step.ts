import type { WhisperKey } from 'whisper-i18n';
import type { CheckoutStatus, GitOperation } from './client';
import type { GhState, PullRequest } from './next-step-client';

/** How long after the last file event a folder counts as still being written. */
export const SETTLE_MS = 45_000;

/** The one next step for the work on screen: commit, then pull request, then its status. */
export type Step =
  | { kind: 'none' }
  /** Git is in the middle of something, or files are in conflict. `operation` is null for conflicts alone. */
  | { kind: 'operation'; operation: GitOperation | null; conflicts: number }
  | { kind: 'writing'; files: number }
  /** On no branch: nothing can be committed for good or pushed until there is one. */
  | { kind: 'createBranch'; files: number; commits: number }
  | { kind: 'commit'; files: number }
  /** The branch and its upstream both have commits the other lacks. */
  | { kind: 'diverged'; ahead: number; behind: number }
  /** The branch has no remote branch of its own name yet. `enable` says how to get pull requests as well. */
  | { kind: 'publish'; branch: string; enable?: WhisperKey }
  /** The repository has no remote at all. */
  | { kind: 'publishRepository' }
  | { kind: 'pullRequest'; commits: number; unread: number; push: boolean }
  | { kind: 'push'; commits: number; enable?: WhisperKey }
  /** gh could not say whether there is a pull request. */
  | { kind: 'unavailable'; reason: string }
  | { kind: 'open'; pullRequest: PullRequest }
  /** The pull request took in everything this branch has. */
  | { kind: 'merged'; pullRequest: PullRequest };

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
  /** Undefined while gh has not answered. */
  gh: GhState | undefined;
}

/** The files a commit would take: every changed path except conflicts. */
export function commitFiles(status: CheckoutStatus): number {
  return new Set(status.files.filter((file) => file.kind !== 'conflict').map((file) => file.path)).size;
}

/** Why pull requests are off: a key, translated where it is shown. */
export const ENABLE_PULL_REQUESTS: WhisperKey = 'next.enablePullRequests';

/** Whether both sides have commits, so neither a pull nor a plain push can work. */
export const isDivergedStatus = (status: CheckoutStatus): boolean => !status.publish && status.ahead > 0 && status.behind > 0;

/** Whether a merged pull request holds every commit this branch has. */
function tookEverything(pullRequest: PullRequest, status: CheckoutStatus): boolean {
  if (pullRequest.state !== 'MERGED') return false;
  if (pullRequest.head) return pullRequest.head === status.head;
  // Without the pull request's last commit, only a branch in step with its remote is known to be in it.
  return Boolean(status.upstream) && !status.publish && status.ahead === 0;
}

export function nextStep(input: StepInput): Step {
  const { status, base, gh } = input;
  const files = commitFiles(status);
  const conflicts = new Set(status.files.filter((file) => file.kind === 'conflict').map((file) => file.path)).size;
  if (status.operation || conflicts) return { kind: 'operation', operation: status.operation, conflicts };
  if (!status.branch) {
    return files || input.branchCommits ? { kind: 'createBranch', files, commits: input.branchCommits } : { kind: 'none' };
  }
  if (files) {
    if (input.writing && !input.anyway) return { kind: 'writing', files };
    return { kind: 'commit', files };
  }
  if (!status.head) return { kind: 'none' };
  if (!status.hasRemote) {
    // A branch that added nothing yet has nothing to publish.
    return base && status.branch !== base && !input.branchCommits ? { kind: 'none' } : { kind: 'publishRepository' };
  }
  if (isDivergedStatus(status)) return { kind: 'diverged', ahead: status.ahead, behind: status.behind };
  const push: Step | undefined = status.publish ? { kind: 'publish', branch: status.branch }
    : status.upstream && status.ahead > 0 ? { kind: 'push', commits: status.ahead } : undefined;
  // The base branch goes straight to its remote. Pull requests are for the other branches.
  if (!base || status.branch === base) return push ?? { kind: 'none' };
  if (!gh) return { kind: 'none' };
  const pullRequest = gh.gh === 'ready' ? gh.pullRequest : null;
  if (pullRequest?.state === 'OPEN') return { kind: 'open', pullRequest };
  if (pullRequest && tookEverything(pullRequest, status)) return { kind: 'merged', pullRequest };
  // A branch that added nothing yet has nothing to publish.
  if (!input.branchCommits) return status.publish ? { kind: 'none' } : push ?? { kind: 'none' };
  // Without GitHub there is only the push. Nothing suggests a pull request.
  if (gh.gh === 'noGitHub') return push ?? { kind: 'none' };
  if (gh.gh === 'unavailable') return { kind: 'unavailable', reason: gh.reason };
  if (gh.gh === 'missing' || gh.gh === 'signedOut') return push ? { ...push, enable: ENABLE_PULL_REQUESTS } : { kind: 'none' };
  // GitHub would open it without the remote's newer commits, and the push it starts with is refused. The header pulls first.
  if (!status.publish && status.behind > 0) return { kind: 'none' };
  return { kind: 'pullRequest', commits: input.branchCommits, unread: input.unread, push: Boolean(push) };
}

/** What the header's one sync button does, or undefined for no button. It never repeats the next step. */
export type HeaderSync = 'pull' | 'push' | 'publish' | 'diverged';

export function headerSync(status: CheckoutStatus, step: Step | undefined, gh: GhState | undefined): HeaderSync | undefined {
  if (status.operation || !status.head || !status.branch || !status.hasRemote || !step) return undefined;
  if (isDivergedStatus(status)) return step.kind === 'diverged' ? undefined : 'diverged';
  if (!status.publish && status.behind > 0) return 'pull';
  // An open pull request whose branch is not linked here still takes new commits.
  // When gh fails, pushing must not wait for it.
  if (status.publish) return step.kind === 'unavailable' || (step.kind === 'open' && step.pullRequest.head !== status.head) ? 'publish' : undefined;
  // Until gh answers, the next step may still become this same push.
  if (status.ahead > 0 && step.kind !== 'push' && !(step.kind === 'none' && !gh)) return 'push';
  return undefined;
}

/** Whether a watcher event this recent still counts as writing. */
export const isWriting = (last: number | undefined, now: number): boolean =>
  last !== undefined && now - last < SETTLE_MS;
