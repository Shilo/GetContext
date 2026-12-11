import { invoke } from '@tauri-apps/api/core';

/** A pull request as `gh pr view` reads it. */
export interface PullRequest {
  number: number;
  title: string;
  body: string;
  url: string;
  state: 'OPEN' | 'CLOSED' | 'MERGED';
  draft: boolean;
  /** "Checks passing", "Checks failing", "Checks running" or "No checks". */
  checks: string;
}

/** What the last pull request action did in a folder, kept like the last commit. */
export interface PullRequestMemory { pullRequest: PullRequest; wrote: string; edited?: boolean; dismissed?: boolean }

/** `gh` as the app found it when the checkout was opened or fetched. */
export type GhState =
  | { gh: 'missing' }
  | { gh: 'signedOut' }
  | { gh: 'ready'; pullRequest: PullRequest | null }
  | { gh: 'unavailable'; reason: string };

/** The agent CLI available for each task. */
export interface Assist {
  commitDraft: string | null;
  pullRequestDraft: string | null;
  reviewFindings: string | null;
  readingOrder: string | null;
  reason: string | null;
}

/** A draft from the agent CLI, or why the user writes the text. */
export interface Draft {
  text: string | null;
  fallback: string | null;
}

export interface NextStepClient {
  assist(): Promise<Assist>;
  draftCommit(checkoutId: string, confirmation: number): Promise<Draft>;
  draftPullRequest(checkoutId: string): Promise<Draft>;
  cancelDraft(): Promise<void>;
  push(checkoutId: string, head: string, branch: string, setUpstream: boolean): Promise<void>;
  pullRequest(checkoutId: string, branch: string | null): Promise<GhState>;
  createPullRequest(checkoutId: string, head: string, branch: string, base: string, title: string, body: string, setUpstream: boolean): Promise<PullRequest>;
  editPullRequest(checkoutId: string, number: number, title: string, body: string): Promise<PullRequest>;
  openPullRequest(checkoutId: string, number: number): Promise<void>;
}

declare global {
  interface Window { __IGC_TEST_NEXT__?: NextStepClient; }
}

export function createNextStepClient(): NextStepClient {
  if (import.meta.env.DEV && window.__IGC_TEST_NEXT__) return window.__IGC_TEST_NEXT__;
  return {
    assist: () => invoke('commit_assist'),
    draftCommit: (checkoutId, confirmation) => invoke('draft_commit_message', { checkoutId, confirmation }),
    draftPullRequest: (checkoutId) => invoke('draft_pull_request', { checkoutId }),
    cancelDraft: () => invoke('cancel_draft'),
    push: (checkoutId, head, branch, setUpstream) => invoke('push_branch', { checkoutId, expectedHead: head, expectedBranch: branch, setUpstream }),
    pullRequest: (checkoutId, branch) => invoke('pull_request_state', { checkoutId, branch }),
    createPullRequest: (checkoutId, head, branch, base, title, body, setUpstream) => invoke('create_pull_request', {
      checkoutId, expectedHead: head, expectedBranch: branch, base, title, body, setUpstream,
    }),
    editPullRequest: (checkoutId, number, title, body) => invoke('edit_pull_request', { checkoutId, number, title, body }),
    openPullRequest: (checkoutId, number) => invoke('open_pull_request', { checkoutId, number }),
  };
}

/** A draft's first line is the title or subject; the rest after a blank line is the body. */
export function splitDraft(text: string): { title: string; body: string } {
  const lines = text.replace(/\r\n/g, '\n').trim().split('\n');
  const title = lines.shift()?.trim() ?? '';
  while (lines.length && !lines[0].trim()) lines.shift();
  return { title, body: lines.join('\n').trim() };
}
