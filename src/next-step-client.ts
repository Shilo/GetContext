import { Channel, invoke } from '@tauri-apps/api/core';
import type { SyncProgress } from './review-client';

/** The pull request's checks together, as a code. */
export type CheckState = 'passing' | 'failing' | 'pending' | 'none';

/** A pull request as `gh` reads it. */
export interface PullRequest {
  number: number;
  title: string;
  body: string;
  url: string;
  state: 'OPEN' | 'CLOSED' | 'MERGED';
  draft: boolean;
  checkState: CheckState;
  /** The commit the pull request ends at, when the core sends it (gh's headRefOid). */
  head?: string;
}

/** What the last pull request action did in a folder, kept like the last commit. */
export interface PullRequestMemory { pullRequest: PullRequest; wrote: string; edited?: boolean; dismissed?: boolean }

/** `gh` as the app found it when the checkout was opened or fetched. */
export type GhState =
  /** No remote of this repository is on GitHub, so there are no pull requests here. */
  | { gh: 'noGitHub' }
  | { gh: 'missing' }
  | { gh: 'signedOut' }
  | { gh: 'ready'; pullRequest: PullRequest | null }
  | { gh: 'unavailable'; reason: string };

/** A route chosen in Settings › AI: the tool, who receives the data and who pays. */
export interface RouteInfo {
  key: string;
  tool: string;
  recipient: string;
  billing: string;
  model: string | null;
  /** Why the button is off, when it is. */
  blocked: string | null;
}

/** The route for each task, or null when nothing serves it. */
export interface Assist {
  commitDraft: RouteInfo | null;
  pullRequestDraft: RouteInfo | null;
  reviewFindings: RouteInfo | null;
  readingOrder: RouteInfo | null;
  reason: string | null;
}

/** A route that can run now: chosen, and not blocked. */
export function usable(route: RouteInfo | null | undefined): RouteInfo | null {
  return route && !route.blocked ? route : null;
}

export type Credential = 'anthropic' | 'openAi' | 'deepSeek';

/** What Settings › AI offers. Keys are only ever reported as present or not. */
export interface AiOptions {
  drafts: RouteInfo[];
  review: RouteInfo[];
  keys: Record<Credential, boolean>;
}

export interface AiSettingsClient {
  options(): Promise<AiOptions>;
  routeInfo(route: string): Promise<RouteInfo>;
  opencodeModels(): Promise<string[]>;
  saveKey(credential: Credential, key: string): Promise<void>;
  deleteKey(credential: Credential): Promise<void>;
}

export function createAiSettingsClient(): AiSettingsClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_AI_SETTINGS__) return window.__GETCONTEXT_TEST_AI_SETTINGS__;
  return {
    options: () => invoke('ai_options'),
    routeInfo: (route) => invoke('ai_route_info', { route }),
    opencodeModels: () => invoke('opencode_models'),
    saveKey: (credential, key) => invoke('save_ai_key', { credential, key }),
    deleteKey: (credential) => invoke('delete_ai_key', { credential }),
  };
}

/** Whether the user accepted the notice for `route`: the setting lists accepted routes, one per line. */
export function noticed(accepted: string | undefined, route: string): boolean {
  return (accepted ?? '').split('\n').includes(route);
}

/** The accepted list with `route` added, newest last, at most eight. */
export function withNotice(accepted: string | undefined, route: string): string {
  const kept = (accepted ?? '').split('\n').filter((key) => key && key !== route);
  return [...kept, route].slice(-8).join('\n');
}

let lastRequest = 0;
/**
 * A number naming one AI request, so Stop reaches it even before it starts.
 * Always larger than the last, even if the clock goes back: the app treats a
 * smaller number as an older request.
 */
export function newRequest(): number {
  lastRequest = Math.max(lastRequest + 1, Date.now() * 1000);
  return lastRequest;
}

/** What to look at in a drafted text whose layout isn't the usual one. */
export type DraftCheck = 'secondLine' | 'longSubject' | 'longBody' | 'extraText';

/** A draft from the agent CLI, or why the user writes the text. */
export interface Draft {
  text: string | null;
  fallback: string | null;
  /** Set when the text goes into the form for a look. Nothing is committed or opened with it on its own. */
  check?: DraftCheck | null;
}

/**
 * GitHub's own page to open the pull request is in the browser, because gh
 * can't open one from an organization's fork. `complete` when the title and
 * description are filled in there.
 */
export interface InBrowser { complete: boolean }

export interface NextStepClient {
  assist(): Promise<Assist>;
  draftCommit(checkoutId: string, confirmation: number, route: string, request: number): Promise<Draft>;
  draftPullRequest(checkoutId: string, route: string, request: number, head: string): Promise<Draft>;
  cancelDraft(request: number): Promise<void>;
  push(checkoutId: string, head: string, branch: string, setUpstream: boolean, onProgress?: (now: SyncProgress) => void): Promise<void>;
  pullRequest(checkoutId: string, branch: string | null): Promise<GhState>;
  /** The repository's pull request template at `head`, if it has one. */
  pullRequestTemplate(checkoutId: string, head: string): Promise<string | null>;
  createPullRequest(checkoutId: string, head: string, branch: string, base: string, title: string, body: string, setUpstream: boolean, draft: boolean): Promise<PullRequest | InBrowser>;
  /** The pull request as GitHub has it now. */
  readPullRequest(checkoutId: string, number: number): Promise<PullRequest>;
  editPullRequest(checkoutId: string, number: number, title: string, body: string): Promise<PullRequest>;
  openPullRequest(checkoutId: string, number: number): Promise<void>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_NEXT__?: NextStepClient; __GETCONTEXT_TEST_AI_SETTINGS__?: AiSettingsClient; }
}

export function createNextStepClient(): NextStepClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_NEXT__) return window.__GETCONTEXT_TEST_NEXT__;
  return {
    assist: () => invoke('ai_assist'),
    draftCommit: (checkoutId, confirmation, route, request) => invoke('draft_commit_message', { checkoutId, confirmation, route, request }),
    draftPullRequest: (checkoutId, route, request, head) => invoke('draft_pull_request', { checkoutId, route, request, expectedHead: head }),
    cancelDraft: (request) => invoke('cancel_draft', { request }),
    push: (checkoutId, head, branch, setUpstream, onProgress = () => {}) => invoke('push_branch', {
      checkoutId, expectedHead: head, expectedBranch: branch, setUpstream, progress: new Channel(onProgress),
    }),
    pullRequest: (checkoutId, branch) => invoke('pull_request_state', { checkoutId, branch }),
    pullRequestTemplate: (checkoutId, head) => invoke('pull_request_template', { checkoutId, expectedHead: head }),
    createPullRequest: (checkoutId, head, branch, base, title, body, setUpstream, draft) => invoke('create_pull_request', {
      checkoutId, expectedHead: head, expectedBranch: branch, base, title, body, setUpstream, draft,
    }),
    readPullRequest: (checkoutId, number) => invoke('read_pull_request', { checkoutId, number }),
    editPullRequest: (checkoutId, number, title, body) => invoke('edit_pull_request', { checkoutId, number, title, body }),
    openPullRequest: (checkoutId, number) => invoke('open_pull_request', { checkoutId, number }),
  };
}

/** Whether two versions of a pull request's text say the same. GitHub's editor stores Windows line ends. */
export function sameText(a: { title: string; body: string }, b: { title: string; body: string }): boolean {
  const plain = (text: string) => text.replace(/\r\n/g, '\n').trim();
  return plain(a.title) === plain(b.title) && plain(a.body) === plain(b.body);
}

/** A drafted description above the repository's template, which the user fills in. */
export const withTemplate = (body: string, template: string | null | undefined): string =>
  [body.trim(), template?.trim()].filter(Boolean).join('\n\n');

/** A draft's first line is the title or subject; the rest after a blank line is the body. */
export function splitDraft(text: string): { title: string; body: string } {
  const lines = text.replace(/\r\n/g, '\n').trim().split('\n');
  const title = lines.shift()?.trim() ?? '';
  while (lines.length && !lines[0].trim()) lines.shift();
  return { title, body: lines.join('\n').trim() };
}
