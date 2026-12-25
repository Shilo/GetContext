import { expect } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { Checkout, CheckoutStatus, Invalidation, Repository } from '../../src/client';
import type { HookRefusal } from '../../src/commit-client';
import type { Draft, GhState, InBrowser, PullRequest } from '../../src/next-step-client';
import type { Note } from '../../src/notes';
import type { LocalBranch, RemoteBranch } from '../../src/branch-client';
import type { WorkSummary } from '../../src/recent-work';
import type { Stash } from '../../src/worktree-client';

/** One checkout of the fake app, changed while a test runs through `change`. */
export interface FlowCheckout {
  status: CheckoutStatus;
  /** The base branch its page compares with; null on the base branch itself. */
  base: string | null;
  /** Subjects of the commits its page lists, newest first. Each changes nav.ts. */
  commits: string[];
}

/** Everything the app asked for, by command name, and the switches that shape the answers. */
export interface Flow {
  calls: [string, ...unknown[]][];
  /** The next call of a command rejects with this text, once. */
  fail: Record<string, string>;
  /** A command waits until it is taken out of here with `release`. */
  hold: Record<string, boolean>;
  release: (name: string) => void;
  /**
   * Takes the place of a command's usual answer: `prepare` (paths of new
   * secret files), `patch` (the hunks of every file), `commit`, `draftCommit`,
   * `draftPullRequest`, `template`, `createPullRequest`, `readPullRequest`.
   */
  answers: Record<string, unknown>;
  /** What gh says about each branch. A branch left out has no pull request. */
  gh: Record<string, GhState>;
  checkouts: Record<string, FlowCheckout>;
  /** Changes a checkout as Git would, and lets the watcher say so. */
  change: (id: string, status: Partial<CheckoutStatus>, page?: Partial<Omit<FlowCheckout, 'status'>>) => void;
  progress: (percent: number | null) => void;
  stored: (Note & { checkoutId: string })[];
  /** Branches that no checkout has, and remote ones without a local branch. */
  branches: LocalBranch[];
  remotes: RemoteBranch[];
  stashes: Stash[];
  /** What the folder list holds. A test adds the repositories it creates. */
  repositories: Repository[];
  clipboard: string | undefined;
}

declare global {
  interface Window { flow: Flow }
}

const clean: CheckoutStatus = {
  branch: 't3/nav', head: 'a'.repeat(40), hasRemote: true, upstream: 'origin/t3/nav', ahead: 0, behind: 0,
  operation: null, locked: false, upstreamGone: false, publish: false, stashCount: 0, files: [],
};

export const edited = (...paths: string[]): CheckoutStatus['files'] =>
  paths.map((path) => ({ path, index: '', worktree: 'M', kind: 'ordinary' as const }));

export interface FlowOptions {
  /** The open checkout: a linked worktree of T3 Code. */
  agent?: Partial<CheckoutStatus>;
  base?: string | null;
  commits?: string[];
  gh?: Record<string, GhState>;
  answers?: Record<string, unknown>;
  fail?: Record<string, string>;
  hold?: string[];
  /** The agent CLI that drafts and reviews; none unless named. */
  assist?: string;
  preferences?: Record<string, string>;
  branches?: LocalBranch[];
  remotes?: RemoteBranch[];
  stashes?: Stash[];
  /** What Recent work says of a checkout, over the usual one file to review. */
  work?: Record<string, Partial<WorkSummary>>;
  /** Repositories inside each checkout that Git leaves out. */
  nested?: string[];
  /** Starts without folders. */
  empty?: boolean;
  /** What the folder picker answers. */
  folder?: string;
}

const seconds = () => Math.floor(Date.now() / 1000);

export const branch = (name: string, over: Partial<LocalBranch> = {}): LocalBranch => ({
  name, oid: 'e'.repeat(40), subject: `Work on ${name}`, committedAt: seconds() - 5 * 3600, upstream: null, upstreamGone: false,
  ahead: 0, behind: 0, checkoutId: null, checkoutPath: null, main: false, ...over,
});

export const setAside = (over: Partial<Stash> = {}): Stash => ({
  oid: '9'.repeat(40), message: 'Set aside', branch: 't3/nav', createdAt: seconds() - 600, files: 4, app: true, ...over,
});

/**
 * The app over fakes that record every command. `agent` (t3/nav) is open;
 * `forms` (claude/forms) is a second linked worktree and `main` the main folder.
 */
export async function openFlow(page: Page, options: FlowOptions = {}) {
  const checkout = (id: string, branch: string, tool: Checkout['tool'], main = false): Checkout =>
    ({ id, path: main ? 'C:\\Projects\\web' : `C:\\Agents\\${id}`, branch, head: clean.head, main, locked: false, available: true, tool });
  const repository: Repository = {
    id: 'web', name: 'web', path: 'C:\\Projects\\web', rootIds: [1], available: true, hidden: false,
    checkouts: [checkout('main', 'main', null, true), checkout('agent', 't3/nav', 't3'), checkout('forms', 'claude/forms', 'claude')],
  };
  const checkouts: Record<string, FlowCheckout> = {
    main: { status: { ...clean, branch: 'main', upstream: 'origin/main' }, base: null, commits: ['Start the project'] },
    agent: { status: { ...clean, stashCount: options.stashes?.length ?? 0, ...options.agent }, base: options.base === undefined ? 'main' : options.base, commits: options.commits ?? ['Polish the navigation'] },
    forms: { status: { ...clean, branch: 'claude/forms', upstream: 'origin/claude/forms' }, base: 'main', commits: ['Validate the forms'] },
  };
  await page.addInitScript(({ repository, checkouts, options }) => {
    const encode = (text: string) => Array.from(new TextEncoder().encode(text));
    const decode = (bytes: number[]) => new TextDecoder().decode(Uint8Array.from(bytes));
    const bytes = (text: string) => new TextEncoder().encode(text);
    const now = Math.floor(Date.now() / 1000);
    const preferences: Record<string, string> = { selectedCheckout: 'agent', theme: 'dark', aiNotice: 'claude-subscription', aiReviewNotice: 'claude-subscription', ...options.preferences };
    const marks: Record<string, 'unseen' | 'seen' | 'changedSinceSeen'> = {};
    /** Folders marked as a whole, by the click that did it. */
    const batches: string[][] = [];
    const cleared = (id: string) => batches.some((folders) => folders.includes(id));
    let invalidate: (event: Invalidation) => void = () => {};
    let progress: (now: { stage: 'transferring'; percent: number | null }) => void = () => {};
    const waiting = new Map<string, () => void>();
    /** Every change writes all files again. */
    let edits = 1;
    const flow: Flow = {
      calls: [], fail: options.fail ?? {}, hold: Object.fromEntries((options.hold ?? []).map((name) => [name, true])), gh: options.gh ?? {}, checkouts, answers: options.answers ?? {},
      stored: [], branches: options.branches ?? [], remotes: options.remotes ?? [], stashes: options.stashes ?? [], repositories: options.empty ? [] : [repository], clipboard: undefined,
      release: (name) => { delete flow.hold[name]; waiting.get(name)?.(); waiting.delete(name); },
      change: (id, status, rest = {}) => {
        checkouts[id] = { ...checkouts[id], ...rest, status: { ...checkouts[id].status, ...status } };
        edits += 1;
        invalidate({ checkoutIds: [id], rootIds: [] });
      },
      progress: (percent) => progress({ stage: 'transferring', percent }),
    };
    window.flow = flow;
    /** Records a command, then waits or fails as the test asked. */
    const act = async (name: string, ...args: unknown[]) => {
      flow.calls.push([name, ...args]);
      if (flow.hold[name]) await new Promise<void>((resolve) => { waiting.set(name, resolve); });
      const failure = flow.fail[name];
      if (failure === undefined) return;
      delete flow.fail[name];
      // Tauri rejects with a plain string.
      throw failure;
    };
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (text: string) => { flow.clipboard = text; } } });

    window.__GETCONTEXT_TEST_TRANSPORT__ = {
      getRoots: async () => options.empty ? [] : [{ id: 1, path: 'C:\\Projects' }],
      chooseFolder: async () => options.folder ?? null,
      cloneRepository: () => new Promise(() => {}),
      addRoot: async (path) => ({ id: options.folder ? 2 : 1, path: options.folder ? path : 'C:\\Projects' }),
      removeRoot: async () => true,
      getPreferences: async () => preferences,
      setPreference: async (key, value) => { preferences[key] = value; },
      listRepositories: async () => flow.repositories,
      setRepositoryHidden: async () => {},
      scanRoot: async (id) => ({ complete: true, count: flow.repositories.filter(({ rootIds }) => rootIds.includes(id)).length }),
      checkoutStatus: async (id) => { await act('status', id); return checkouts[id].status; },
      watch: async (listener) => { invalidate = listener; return () => {}; },
    };

    const oidOf = (subject: string) => Array.from(subject, (letter) => (letter.charCodeAt(0) % 16).toString(16)).join('').padEnd(40, '0').slice(0, 40);
    const identity = (path: string) => ({
      path: encode(path), old_path: null, kind: 'modified' as const,
      before: { oid: '5'.repeat(40), mode: 0o100644 }, after: { oid: oidOf(path + String(flow.answers.patch ?? '')), mode: 0o100644 },
    });
    const commitRow = (subject: string, index: number) => ({
      oid: oidOf(subject), parents: ['5'.repeat(40)], author_name: 'Sam', author_email: '', authored_at: now - (index + 1) * 7200, subject,
    });
    const file = (id: string, path: string, source: 'base' | 'committed' | 'conflict') => ({
      path: encode(path), oldPath: null, status: 'modified' as const, source, identity: source === 'committed' ? identity(path) : null,
      state: cleared(id) && source !== 'conflict' ? 'seen' as const : marks[path] ?? ('unseen' as const), generated: false, beforeBaseline: false, reviewedBlob: null,
      stamp: source === 'committed' ? null : `1@${edits}`,
    });
    const summaryOf = (id: string): WorkSummary => {
      const { status, commits } = checkouts[id];
      return { checkoutId: id, branch: status.branch, head: status.head, toReview: id === 'main' ? 0 : 1, uncommitted: status.files.length,
        firstUncommitted: status.files[0]?.path ?? null, subject: commits[0] ?? null, lastChanged: now - 600, ...options.work?.[id],
        // A conflict has no version to mark.
        ...cleared(id) ? { toReview: status.files.filter(({ kind }) => kind === 'conflict').length } : {} };
    };
    window.__GETCONTEXT_TEST_REVIEW__ = {
      page: async (id) => {
        const { status, base, commits } = checkouts[id];
        const sections = [
          ...status.files.length ? [{ kind: 'uncommitted' as const, files: status.files.map((change) => file(id, change.path, change.kind === 'conflict' ? 'conflict' : 'base')) }] : [],
          ...commits.map((subject, index) => ({ kind: 'commit' as const, commit: commitRow(subject, index), files: [file(id, index ? `src/older-${index}.ts` : 'src/nav.ts', 'committed')] })),
        ];
        const toReview = sections.flatMap((section) => section.files).filter((entry) => entry.state !== 'seen').length;
        return { head: status.head ?? '', base, before: '5'.repeat(40), sections, toReview, truncated: false, nestedRepositories: (options.nested ?? []).map(encode) };
      },
      history: async (id) => ({ tip: checkouts[id].status.head ?? '', commits: checkouts[id].commits.map(commitRow), next_offset: null }),
      refs: async () => ({ refs: ['develop', 'main', 't3/nav'].map((name) => ({ name: encode(`refs/heads/${name}`), oid: '5'.repeat(40) })), has_more: false }),
      rangeFiles: async () => ({ range: { before: null, after: '5'.repeat(40) }, files: [identity('src/nav.ts'), identity('src/menu.ts')] }),
      tree: async (_id, _revision, dir) => ({ commit: '5'.repeat(40), entries: dir.length
        ? ['menu.ts', 'nav.ts'].map((name) => ({ name: encode(name), oid: oidOf(name), mode: 0o100644, kind: 'file' as const }))
        : [{ name: encode('src'), oid: oidOf('src'), mode: 0o040000, kind: 'directory' as const }] }),
      file: async (id, path, revision) => {
        const conflicted = !revision && checkouts[id].status.files.some((item) => item.kind === 'conflict' && item.path === new TextDecoder().decode(new Uint8Array(path)));
        const text = conflicted ? 'one\n<<<<<<< t3/nav\ntwo\n=======\nzwei\n>>>>>>> main\n' : 'one\ntwo\n';
        return { metadata: { size: text.length, too_large: false, binary: false, lfs: null, line_endings: 'lf' }, bytes: bytes(text) };
      },
      blob: async () => ({ metadata: { size: 9, too_large: false, binary: false, lfs: null, line_endings: 'lf' }, bytes: bytes('one\ntwo\n') }),
      patch: async (_id, _scope, path) => {
        const name = decode(path);
        return {
          metadata: { change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false, review_identity: identity(name) },
          bytes: bytes(`diff --git a/${name} b/${name}\n--- a/${name}\n+++ b/${name}\n${flow.answers.patch as string | undefined ?? "@@ -1,3 +1,4 @@\n export function go() {\n-  return 'before';\n+  const label = 'after';\n+  return label;\n }\n"}`),
        };
      },
      setViewed: async (_id, { path }, viewed) => (marks[decode(path)] = viewed ? 'seen' : 'unseen'),
      fetch: async (id, listener) => { progress = listener; await act('fetch', id); },
      reviewSyncTarget: async (id, status) => { await act('target', id); return `${id}:${status.ahead}:${status.behind}`; },
      sync: async (id, action, target, listener) => {
        progress = listener;
        await act('sync', id, action, target);
        flow.change(id, { ahead: 0, behind: 0 });
      },
      cancelSync: async (id) => {
        await act('cancelSync', id);
        for (const name of ['fetch', 'sync']) if (waiting.has(name)) {
          flow.fail[name] = 'Git was stopped.';
          flow.release(name);
        }
      },
      replacedCommits: async (id) => {
        await act('replaced', id);
        return { upstream: 'origin/t3/nav', oid: 'b'.repeat(40), more: true, commits: [
          { oid: 'c'.repeat(40), subject: 'Fix the header on GitHub', authorName: 'Robin', authoredAt: now - 7200 },
          { oid: 'd'.repeat(40), subject: '', authorName: 'Robin', authoredAt: now - 90000 },
        ] };
      },
      open: async (id, tool) => { await act('openIn', id, tool); },
      recentWork: async (ids, update) => {
        await act('recentWork', ids);
        ids.forEach((id) => update(summaryOf(id)));
        return true;
      },
      markReviewed: async (folders, update) => {
        const ids = folders.map(({ checkoutId }) => checkoutId);
        await act('markReviewed', ids);
        batches.push(ids);
        ids.forEach((id) => update(summaryOf(id)));
        return { batch: batches.length - 1, files: ids.length };
      },
      undoReviewed: async (batch) => { await act('undoReviewed', batch); batches[batch] = []; },
    };

    let nextNote = 1;
    window.__GETCONTEXT_TEST_NOTES__ = {
      list: async (id) => flow.stored.filter((row) => row.checkoutId === id).map(({ checkoutId: _, ...note }) => note),
      add: async (checkoutId, target, text, from) => {
        await act('addNote', text);
        const note = { id: nextNote++, path: target.path, side: target.side, line: target.line, text, hash: target.hash, ...from ? { from } : {} };
        flow.stored.push({ checkoutId, ...note });
        return note;
      },
      remove: async (_id, note) => { await act('removeNote', note); flow.stored = flow.stored.filter((row) => row.id !== note); },
      clear: async (_id, notes) => { flow.stored = flow.stored.filter((row) => !notes.includes(row.id)); },
    };

    const goTo = (id: string, name: string) => {
      const from = checkouts[id].status;
      if (from.branch) flow.branches.push(rowOf(from.branch, from.head ?? ''));
      flow.branches = flow.branches.filter((row) => row.name !== name);
      flow.change(id, { branch: name });
    };
    const rowOf = (name: string, oid: string): LocalBranch => ({
      name, oid, subject: `Work on ${name}`, committedAt: now - 7200, upstream: null, upstreamGone: false,
      ahead: 0, behind: 0, checkoutId: null, checkoutPath: null, main: false,
    });
    window.__GETCONTEXT_TEST_BRANCHES__ = {
      branches: async (id) => {
        await act('branches', id);
        const taken = repository.checkouts.flatMap((item) => {
          const { status } = checkouts[item.id];
          return status.branch ? [{ ...rowOf(status.branch, status.head ?? ''), ahead: status.ahead, behind: status.behind,
            checkoutId: item.id, checkoutPath: item.path, main: item.main }] : [];
        });
        return { current: checkouts[id].status.branch, base: 'main', local: [...taken, ...flow.branches], remote: flow.remotes, truncated: false };
      },
      switchTo: async (id, seen, name) => { await act('switch', id, seen, name); goTo(id, name); },
      create: async (id, seen, name, start, switchTo) => { await act('create', id, seen, name, start, switchTo); goTo(id, name); },
      checkOutRemote: async (id, seen, remote, name) => { await act('checkOutRemote', id, seen, remote, name); goTo(id, name); },
      rename: async (id, seen, name, newName) => {
        await act('rename', id, seen, name, newName);
        flow.branches = flow.branches.map((row) => row.name === name ? { ...row, name: newName } : row);
        if (checkouts[id].status.branch === name) flow.change(id, { branch: newName });
      },
      remove: async (id, name, oid, evenIfUnmerged) => {
        await act('deleteBranch', id, name, evenIfUnmerged);
        flow.branches = flow.branches.filter((row) => row.name !== name);
        return { restore: { name, oid } };
      },
      restore: async (id, name, oid) => { await act('restoreBranch', id, name, oid); flow.branches.push(rowOf(name, oid)); },
      checkName: async (_id, name) => ({ problem: name.includes('~') ? `Git does not allow the name "${name}".` : null }),
    };

    let nextToken = 1;
    const discarded = new Map<string, CheckoutStatus['files']>();
    const dropped = new Map<string, Stash>();
    const counted = (id: string, files: CheckoutStatus['files']) => flow.change(id, { files, stashCount: flow.stashes.length });
    window.__GETCONTEXT_TEST_WORKTREE__ = {
      discard: async (id, _seen, chosen) => {
        await act('discard', id, chosen.map(({ path }) => path));
        const gone = (path: string) => chosen.some((item) => item.path === path);
        const token = String(nextToken++);
        discarded.set(token, checkouts[id].status.files.filter(({ path }) => gone(path)));
        flow.change(id, { files: checkouts[id].status.files.filter(({ path }) => !gone(path)) });
        return { discarded: chosen.length, recycled: chosen.length, undo: token };
      },
      undoDiscard: async (id, token) => {
        await act('undoDiscard', id, token);
        const files = discarded.get(token) ?? [];
        flow.change(id, { files: [...checkouts[id].status.files, ...files] });
        return { restored: files.length };
      },
      ignore: async (id, path, scope) => { await act('ignore', id, path, scope); },
      openInEditor: async (id, path, line, tool) => { await act('editor', id, path, line, tool); },
      reveal: async (id, path) => { await act('reveal', id, path); },
      stashes: async (id) => { await act('stashes', id); return [...flow.stashes]; },
      stash: async (id, _seen, message) => {
        await act('stash', id, message);
        const { files, branch } = checkouts[id].status;
        const oid = String(nextToken++).padStart(40, '8');
        flow.stashes.unshift({ oid, message: message ?? 'Set aside', branch, createdAt: now, files: files.length, app: true });
        counted(id, []);
        return { oid };
      },
      applyStash: async (id, _seen, oid) => {
        await act('applyStash', id, oid);
        const files = flow.stashes.find((item) => item.oid === oid)?.files ?? 0;
        flow.stashes = flow.stashes.filter((item) => item.oid !== oid);
        counted(id, Array.from({ length: files }, (_, index) => ({ path: `src/back-${index}.ts`, index: '', worktree: 'M', kind: 'ordinary' as const })));
        return { kept: false };
      },
      dropStash: async (id, oid) => {
        await act('dropStash', id, oid);
        const entry = flow.stashes.find((item) => item.oid === oid);
        if (entry) dropped.set(oid, entry);
        flow.stashes = flow.stashes.filter((item) => item.oid !== oid);
        counted(id, checkouts[id].status.files);
        return { restore: oid };
      },
      restoreStash: async (id, oid) => {
        await act('restoreStash', id, oid);
        const entry = dropped.get(oid);
        if (entry) flow.stashes.unshift(entry);
        counted(id, checkouts[id].status.files);
      },
    };

    let prepared: string[] = [];
    window.__GETCONTEXT_TEST_COMMIT__ = {
      prepare: async (id, chosen) => {
        await act('prepare', id);
        prepared = chosen.map((item) => item.file.path);
        const secret = (flow.answers.prepare ?? []) as string[];
        return { id: 1, files: chosen.map((item) => ({ path: encode(item.file.path), staged: item.staged, secretAdded: secret.includes(item.file.path), patches: [{ source: 'unstaged' as const, text: '+x\n' }] })) };
      },
      confirm: async (id, _confirmation, message) => {
        await act('commit', id, message);
        if (flow.answers.commit) return flow.answers.commit as HookRefusal;
        const { status, commits } = checkouts[id];
        const subject = message.split('\n')[0];
        flow.change(id, { head: oidOf(subject), ahead: status.ahead + 1, files: status.files.filter((change) => !prepared.includes(change.path)) }, { commits: [subject, ...commits] });
        return { state: 'complete' as const, receipt: { oid: oidOf(subject), subject, message, hookWarnings: [] } };
      },
      rewrite: async () => null,
      undoLast: async (id, oid) => {
        await act('undoLast', id, oid);
        const { status, commits } = checkouts[id];
        flow.change(id, { head: oidOf(commits[1] ?? 'parent'), ahead: Math.max(0, status.ahead - 1), files: [{ path: 'src/nav.ts', index: 'M', worktree: '', kind: 'ordinary' }] }, { commits: commits.slice(1) });
        return { oid, parent: oidOf(commits[1] ?? 'parent'), message: `${commits[0]}\n\nWhy it was made.` };
      },
    };

    const route = { key: 'claude-subscription', tool: options.assist ?? 'Claude Code', recipient: 'Anthropic', billing: 'your Claude subscription', model: null,
      blocked: options.assist ? null : 'Claude Code isn’t installed where the app looks for it.' };
    const pullRequest = (title: string, body: string): PullRequest =>
      ({ number: 42, title, body, url: 'https://github.com/fixture/web/pull/42', state: 'OPEN', draft: false, checkState: 'pending' });
    window.__GETCONTEXT_TEST_NEXT__ = {
      assist: async () => ({ commitDraft: route, pullRequestDraft: route, reviewFindings: route, readingOrder: route, reason: null }),
      draftCommit: async () => { await act('draftCommit'); return flow.answers.draftCommit as Draft | undefined ?? { text: 'Improve the menu', fallback: null }; },
      draftPullRequest: async () => { await act('draftPullRequest'); return flow.answers.draftPullRequest as Draft | undefined ?? { text: 'Calmer navigation\n\nLess noise.', fallback: null }; },
      cancelDraft: async () => { await act('cancelDraft'); },
      push: async (id, _head, branch, setUpstream) => {
        await act('push', id, branch, setUpstream);
        flow.change(id, { upstream: `origin/${branch}`, publish: false, upstreamGone: false, ahead: 0 });
      },
      pullRequest: async (id, branch) => { await act('gh', id, branch); return (branch && structuredClone(flow.gh[branch])) || { gh: 'ready' as const, pullRequest: null }; },
      pullRequestTemplate: async () => (flow.answers.template as string | undefined) ?? null,
      readPullRequest: async (id) => {
        await act('readPullRequest', id);
        if (flow.answers.readPullRequest) return flow.answers.readPullRequest as PullRequest;
        const open = Object.values(flow.gh).find((state) => state.gh === 'ready' && state.pullRequest);
        return (open as { pullRequest: PullRequest }).pullRequest;
      },
      createPullRequest: async (id, _head, branch, base, title, body, setUpstream, draft) => {
        await act('createPullRequest', id, branch, base, title, body, setUpstream, draft);
        if (flow.answers.createPullRequest) return flow.answers.createPullRequest as InBrowser;
        const made = { ...pullRequest(title, body), draft };
        flow.gh[branch] = { gh: 'ready', pullRequest: made };
        return made;
      },
      editPullRequest: async (_id, number, title, body) => { await act('editPullRequest', number, title, body); return pullRequest(title, body); },
      openPullRequest: async (id, number) => { await act('openPullRequest', id, number); },
    };
    window.__GETCONTEXT_TEST_AI__ = {
      run: async (_id, ask) => {
        await act('review', ask);
        return { outcome: { kind: 'findings' as const, findings: [{ path: 'src/nav.ts', line: 3, text: 'This drops the old fallback.' }] }, fallback: null };
      },
      cancel: async () => { await act('cancelReview'); },
    };
  }, { repository, checkouts, options });
  await page.goto('/');
}

/** The calls made to these commands, in order. */
export const callsTo = (page: Page, ...names: string[]) =>
  page.evaluate((wanted) => JSON.parse(JSON.stringify(window.flow.calls.filter(([name]) => wanted.includes(name)))) as [string, ...unknown[]][], names);

/** Runs a command by name. A command shows up once the folder it is for has been read. */
export async function command(page: Page, name: string) {
  await page.keyboard.press('Control+k');
  await page.keyboard.type(name);
  await expect(page.locator('.command-list .picker-row').first()).toBeVisible();
  await page.keyboard.press('Enter');
}
