import { expect, test } from '@playwright/test';
import { cleanupTransport } from './cleanup-mock';
import type { Page } from '@playwright/test';
import type { CheckoutStatus, CloneResult, FileChange, Invalidation, Repository, ScanUpdate } from '../../src/client';
import type { CommitReceipt } from '../../src/commit-client';
import type { GhState, PullRequest } from '../../src/next-step-client';
import type { Note } from '../../src/notes';
import type { Ask } from '../../src/ai-review';

const root = { id: 1, path: 'C:\\Projects' };
const firstRepo: Repository = {
  id: 'projects-web',
  name: 'web-app',
  path: 'C:\\Projects\\web-app',
  rootIds: [1],
  available: true,
  hidden: false,
  checkouts: [
    { id: 'main', path: 'C:\\Projects\\web-app', branch: 'main', head: '42',
      available: true, main: true, locked: false, tool: null },
    { id: 'agent', path: 'C:\\Agents\\web-app\\agent', branch: 't3/nav-polish', head: '42',
      available: true, main: false, locked: false, tool: 't3' },
  ],
};
const duplicateRepo: Repository = {
  ...firstRepo,
  id: 'work-web',
  path: 'C:\\Work\\web-app',
  checkouts: [{ ...firstRepo.checkouts[0], id: 'work-main', path: 'C:\\Work\\web-app' }],
};
const streamedRepo: Repository = {
  ...duplicateRepo,
  id: 'api',
  name: 'api',
  checkouts: [{ ...duplicateRepo.checkouts[0], id: 'api-main' }],
};
const firstFile: FileChange = { path: 'src/layout.ts', index: '', worktree: 'M', kind: 'ordinary' };
const newFile: FileChange = { path: 'src/header.ts', index: '?', worktree: '?', kind: 'untracked' };
const status: CheckoutStatus = {
  branch: 't3/nav-polish', head: '42', hasRemote: false, upstream: null,
  ahead: 0, behind: 0, operation: null, locked: false, upstreamGone: false, publish: false, stashCount: 0, files: [firstFile],
};

type MockControls = {
  finish: () => void;
  publish: (repo: Repository) => void;
  updateStatus: (files: FileChange[]) => void;
  statusReads: string[];
  invalidate: (ids: string[]) => void;
  releaseStatus: () => void;
  /** Request IDs the drafts started with, and the IDs Stop cancelled. */
  draftRequests: number[];
  draftPaths: string[][];
  cancelledRequests: number[];
  workReads: string[][];
  markedFolders: string[];
  patchReads: number;
  preferences: Record<string, string>;
  cloneRequest?: { remote: string; parent: string; name: string };
  finishClone: (outcome: CloneResult) => void;
  finishDownload: () => void;
  marks: Record<string, string>;
  viewedCalls: number;
  blobReads: number;
  releaseWork: () => void;
  releaseWrite: () => void;
  /** The watcher saw the agent's files change. */
  write: () => void;
  /** Next-step calls, in order: push, create, edit, open, draft. */
  calls: unknown[];
  gh: GhState;
  /** Rows the notes store holds, as the app sent them. */
  stored: (Note & { checkoutId: string })[];
  /** The last text written to the clipboard. */
  clipboard: string | undefined;
  /** Open in calls: checkout and tool. */
  opens: [string, string][];
  /** What the fake Claude was asked, in order, and "cancel". */
  aiCalls: ({ checkoutId: string; ask: Ask; input: string; paths: string[] } | 'cancel')[];
};

declare global {
  interface Window { mock: MockControls }
}

/** The title of the header's branch button: the folder it speaks for. */
const folder = (path: string) => `Switch folder · ${path}`;

/** Opens the search of every checkout from the combined checkout switcher. */
async function openSearch(page: Page) {
  await page.locator('.checkout-trigger').click();
}

interface MockOptions {
  discoveryGap?: boolean;
  parallel?: boolean;
  openFails?: boolean;
  browse?: boolean;
  many?: boolean;
  failWork?: boolean;
  delayWrites?: boolean;
  /** The commit's source file starts unread instead of reviewed. */
  unreadCommit?: boolean;
  /** Review states by path, as the store would report them. */
  states?: Record<string, string>;
  /** The reviewed version Git still has, by path. */
  reviewed?: Record<string, string>;
  /** A second uncommitted file, new and untracked. */
  extraFile?: boolean;
  /** Recent work waits for releaseWork(). */
  holdWork?: boolean;
  /** The agent CLI that drafts text; none means the gate is off. */
  assist?: string;
  /** gh as the app finds it. Without it the checkout has no remote and gh is never read. */
  gh?: 'ready' | 'missing' | 'signedOut';
  /** A file whose diff has a line too long to fit. */
  longLine?: string;
  /** Nothing uncommitted: the branch’s work is all in commits. */
  committed?: boolean;
  /** Diffs of a few lines each, a notes store, and a clipboard the test reads. */
  notes?: boolean;
  /** The tool that made the agent checkout, instead of T3 Code. */
  tool?: Repository['checkouts'][number]['tool'];
  /** A fake Claude Code for AI review: findings on two lines, or a reading order of two of the files. */
  ai?: boolean;
  /** The fake Claude reads until Stop. */
  aiHold?: boolean;
  /** The commit draft waits until Stop, then answers anyway, as a late CLI might. */
  fleet?: boolean;
  interruptRead?: boolean;
  /** The repository is on a network share, where nothing reports a change. */
  network?: boolean;
  draftHold?: boolean;
}

async function mockTransport(page: Page, cached: boolean, saved: Record<string, string> = {}, options: MockOptions = {}) {
  await page.addInitScript(({ root, firstRepo, duplicateRepo, status, cached, saved, options }) => {
    if (options.tool !== undefined) firstRepo.checkouts[1].tool = options.tool;
    if (options.network) firstRepo.network = true;
    let roots = cached ? [root] : [];
    const repositories = cached ? [firstRepo, duplicateRepo] : [];
    if (options.parallel) {
      firstRepo.checkouts.push({ ...firstRepo.checkouts[1], id: 'forms', branch: 'claude/signup-validation',
        path: 'C:\\Agents\\web-app\\signup', tool: 'claude' });
      duplicateRepo.name = 'payments';
      duplicateRepo.path = 'C:\\Work\\payments';
      duplicateRepo.checkouts[0].path = duplicateRepo.path;
      duplicateRepo.checkouts.push({ ...firstRepo.checkouts[1], id: 'billing', branch: null,
        path: 'C:\\Agents\\payments\\retry', tool: 'codex' });
    }
    if (options.fleet) {
      for (const name of ['gateway', 'mobile', 'storefront', 'notifications', 'dashboard', 'billing']) {
        const base = 'C:/Projects/' + name;
        const tasks = ['request-timeout', 'empty-state', 'access-check', 'cache-keys', 'refactor', 'api-tests', 'date-format', 'retry', 'preferences', 'offline', 'sync', 'cleanup'];
        const checkouts = tasks.map((task, index) => {
          const tool = (['t3', 'codex', 'claude'] as const)[index % 3];
          return { ...firstRepo.checkouts[1], id: name + '-' + task, path: base + '/' + task, tool, branch: tool + '/' + task };
        });
        repositories.push({ ...firstRepo, name, path: base, id: name, checkouts });
      }
    }
    let releaseStatus = () => {};
    const deferred = new Promise<void>(resolve => { releaseStatus = resolve; });
    const preferences: Record<string, string> = cached ? { selectedCheckout: 'agent', theme: 'dark', ...saved } : {};
    const statusReads: string[] = [];
    const draftRequests: number[] = [];
    const draftPaths: string[][] = [];
    const cancelledRequests: number[] = [];
    const workReads: string[][] = [];
    let patchReads = 0;
    let files = options.committed ? [] : options.extraFile ? [...status.files, { path: 'src/header.ts', index: '?', worktree: '?', kind: 'untracked' as const }] : status.files;
    // The agent branch's own state: commits made here, its head, and its upstream.
    const made: { oid: string; subject: string; paths: string[] }[] = [];
    let head = status.head!;
    let upstream: string | null = null;
    let ahead = 0;
    const calls: unknown[] = [];
    let gh: GhState = options.gh === 'ready' ? { gh: 'ready', pullRequest: null } : { gh: options.gh === 'signedOut' ? 'signedOut' : 'missing' };
    let emit: (update: ScanUpdate) => void;
    let invalidate: (event: Invalidation) => void;
    let finishScan: () => void;
    let finishClone: (outcome: CloneResult) => void;
    let finishDownload: () => void;
    const scan = new Promise<void>((resolve) => { finishScan = resolve; });
    window.__GETCONTEXT_TEST_TRANSPORT__ = {
      getRoots: async () => roots,
      chooseFolder: async () => root.path,
      cloneRepository: (remote, parent, name, onFinishing) => {
        window.mock.cloneRequest = { remote, parent, name };
        finishDownload = onFinishing;
        return new Promise((resolve) => { finishClone = resolve; });
      },
      addRoot: async () => { roots = [root]; return root; },
      removeRoot: async () => true,
      getPreferences: async () => preferences,
      setPreference: async (key, value) => { preferences[key] = value; },
      listRepositories: async () => [...repositories],
      setRepositoryHidden: async (id, hidden) => {
        const repository = repositories.find((repo) => repo.id === id);
        if (repository) repository.hidden = hidden;
      },
      scanRoot: async (_id, listener) => {
        emit = listener;
        await scan;
        if (options.discoveryGap) return { complete: false, count: repositories.length };
        return { complete: true, count: repositories.length };
      },
      checkoutStatus: async (id) => {
        statusReads.push(id);
        if (options.interruptRead && statusReads.length === 1) queueMicrotask(() => invalidate({ checkoutIds: [id], rootIds: [] }));
        if (options.interruptRead && statusReads.length === 2) await deferred;
        return id === 'agent' ? { ...status, head, upstream, ahead, hasRemote: Boolean(options.gh), publish: Boolean(options.gh) && !upstream, files } : { ...status, branch: 'main', files: [] };
      },
      watch: async (listener) => { invalidate = listener; return () => {}; },
    };
    const oid = '4'.repeat(40);
    const base = '5'.repeat(40);
    const encode = (text: string) => Array.from(new TextEncoder().encode(text));
    const decode = (bytes: number[]) => new TextDecoder().decode(Uint8Array.from(bytes));
    // Review states by path, as the store reports them; marking changes them.
    const marks: Record<string, string> = {
      'src/nav.ts': options.unreadCommit ? 'unseen' : 'seen', ...options.states,
    };
    let viewedCalls = 0;
    // What the last "Reviewed all" took.
    let markedFolders: string[] = [];
    if (options.many) files = [...files, ...['links', 'router', 'auth', 'search', 'settings', 'themes', 'content', 'profile', 'navigation', 'sidebar', 'routes', 'icons']
      .map(name => ({ ...status.files[0], path: 'src/' + name + '.ts' }))];
    let releaseWrite = () => {};
    const delay = options.delayWrites ? new Promise<void>(resolve => { releaseWrite = resolve; }) : undefined;
    const opens: [string, string][] = [];
    const stored: (Note & { checkoutId: string })[] = [];
    let clipboard: string | undefined;
    if (options.notes) {
      let next = 1;
      window.__GETCONTEXT_TEST_NOTES__ = {
        list: async (checkoutId) => stored.filter((row) => row.checkoutId === checkoutId).map(({ checkoutId: _, ...note }) => note),
        add: async (checkoutId, target, text, from) => {
          const note = { id: next++, path: target.path, side: target.side, line: target.line, text: text.trim(), ...from ? { from } : {} };
          await delay;
          stored.push({ checkoutId, ...note });
          return note;
        },
        remove: async (checkoutId, id) => {
          const index = stored.findIndex((row) => row.checkoutId === checkoutId && row.id === id);
          if (index >= 0) stored.splice(index, 1);
        },
        clear: async (checkoutId, ids) => {
          for (const id of ids) {
            const index = stored.findIndex((row) => row.checkoutId === checkoutId && row.id === id);
            if (index >= 0) stored.splice(index, 1);
          }
        },
      };
      Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (text: string) => { clipboard = text; } } });
    }
    const aiCalls: MockControls['aiCalls'] = [];
    let stopAi = () => {};
    if (options.ai) {
      window.__GETCONTEXT_TEST_AI__ = {
        run: (checkoutId, ask, input, paths) => {
          aiCalls.push({ checkoutId, ask, input, paths });
          if (options.aiHold) return new Promise((resolve) => { stopAi = () => resolve({ outcome: null, fallback: 'Stopped. Nothing was changed.' }); });
          return Promise.resolve(ask === 'review'
            ? { outcome: { kind: 'findings' as const, findings: [
              { path: 'src/layout.ts', line: 2, text: 'This label is never used outside the function.' },
              { path: 'src/nav.ts', line: 3, text: 'Returning the label drops the old fallback.' },
            ] }, fallback: null }
            : { outcome: { kind: 'readingOrder' as const, order: [
              { path: 'src/nav.ts', why: 'Start here: the navigation the header uses.' },
              { path: 'src/layout.ts', why: 'The layout now names its label.' },
            ] }, fallback: null });
        },
        cancel: async () => { aiCalls.push('cancel'); stopAi(); },
      };
    }
    const routeOf = (tool: string | undefined) => tool ? {
      key: 'claude-subscription', tool, recipient: 'Anthropic', billing: 'your Claude subscription', model: null, blocked: null,
    } : null;
    window.__GETCONTEXT_TEST_AI_SETTINGS__ = {
      options: async () => ({
        drafts: [routeOf('Claude Code')!, { ...routeOf('Codex')!, key: 'codex-chatgpt', recipient: 'OpenAI', billing: 'your ChatGPT plan' }],
        review: [routeOf('Claude Code')!],
        keys: { anthropic: false, openAi: false, deepSeek: false },
      }),
      routeInfo: async () => routeOf('Claude Code')!,
      opencodeModels: async () => ['opencode-go/deepseek-v4.1-flash'],
      saveKey: async () => {},
      deleteKey: async () => {},
    };
    let blobReads = 0;
    let releaseWork = () => {};
    const held = options.holdWork ? new Promise<void>((resolve) => { releaseWork = resolve; }) : undefined;
    const identityOf = (path: string) => ({
      path: encode(path), old_path: null, kind: 'modified' as const,
      before: { oid: base, mode: 0o100644 }, after: { oid: path.length.toString(16).padStart(40, 'a'), mode: 0o100644 },
    });
    const pageFile = (path: string, source: 'base' | 'untracked' | 'committed', generated = false) => ({
      path: encode(path), oldPath: null, status: source === 'untracked' ? 'added' as const : 'modified' as const, source,
      identity: source === 'committed' ? identityOf(path) : null,
      state: (marks[path] ?? 'unseen') as 'unseen' | 'seen' | 'changedSinceSeen',
      generated, beforeBaseline: false, reviewedBlob: options.reviewed?.[path] ?? null,
    });
    // Everything the agent's branch changed against main: its uncommitted
    // files, then one commit with a source file and a lockfile.
    const pageOf = (id: string) => {
      if (id !== 'agent') return { head: oid, base: null, before: oid, sections: [], toReview: 0, truncated: false };
      const sections = [
        ...files.length ? [{ kind: 'uncommitted' as const, files: files.map((file) => pageFile(file.path, file.kind === 'untracked' ? 'untracked' : 'base')) }] : [],
        ...made.map((commit) => ({ kind: 'commit' as const, commit: { oid: commit.oid, parents: [oid], author_name: 'Fixture', author_email: '', authored_at: Math.floor(Date.now() / 1000), subject: commit.subject },
          files: commit.paths.map((path) => pageFile(path, 'committed')) })).reverse(),
        { kind: 'commit' as const, commit: { oid, parents: [base], author_name: 'Fixture', author_email: '', authored_at: Math.floor(Date.now() / 1000) - 3600, subject: 'Build navigation' },
          files: [pageFile('src/nav.ts', 'committed'), pageFile('package-lock.json', 'committed', true)] },
      ];
      const toReview = sections.reduce((total, section) => total + section.files.filter((file) => !file.generated && file.state !== 'seen').length, 0);
      return { head: oid, base: 'main', before: base, sections, toReview, truncated: false };
    };
    window.__GETCONTEXT_TEST_REVIEW__ = {
      history: async () => ({ tip: oid, commits: Array.from({ length: options.browse ? 100 : 1 }, (_, i) => ({
        oid: i ? i.toString(16).padStart(8, '0').padEnd(40, '0') : oid, parents: [], author_name: 'Fixture', author_email: '', authored_at: Math.floor(Date.now() / 1000) - (i + 1) * 3600,
        subject: i ? 'Earlier change ' + i : 'Build navigation',
      })), next_offset: null }),
      refs: async () => ({ refs: options.browse ? [{ name: encode('refs/heads/main'), oid: base }] : [], has_more: false }),
      rangeFiles: async () => ({ range: { before: null, after: oid }, files: options.browse ? [identityOf('src/nav.ts'), identityOf('src/header.ts')] : [] }),
      tree: async (_id, _rev, dir) => ({ commit: oid, entries: dir.length ? [{ name: encode('nav.ts'), oid, mode: 0o100644, kind: 'file' }] :
        [{ name: [115, 114, 99], oid, mode: 0o040000, kind: 'directory' }] }),
      file: async () => ({ metadata: { size: 19, too_large: false, binary: false, lfs: null, line_endings: 'lf' }, bytes: new TextEncoder().encode('one\ntwo\nthree, new\n') }),
      blob: async () => {
        blobReads += 1;
        return { metadata: { size: 0, too_large: false, binary: false, lfs: null, line_endings: 'none' }, bytes: new TextEncoder().encode('one\ntwo\nthree\n') };
      },
      patch: async (_checkout, _scope, path) => {
        patchReads += 1;
        const name = decode(path);
        if (options.notes) {
          const stem = name.replace(/^.*\/|\..*$/g, '');
          // The untracked file is new, so its sample diff adds every line and removes none.
          if (name === 'src/header.ts') return {
            metadata: { change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false, review_identity: identityOf(name) },
            bytes: new TextEncoder().encode(`diff --git a/${name} b/${name}\nnew file mode 100644\n--- /dev/null\n+++ b/${name}\n@@ -0,0 +1,4 @@\n+export function ${stem}() {\n+  const label = '${stem}';\n+  return label;\n+}\n`),
          };
          return {
            metadata: { change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false, review_identity: identityOf(name) },
            bytes: new TextEncoder().encode(`diff --git a/${name} b/${name}\n--- a/${name}\n+++ b/${name}\n@@ -1,3 +1,4 @@\n export function ${stem}() {\n-  return 'before';\n+  const label = '${stem}';\n+  return label;\n }\n`),
          };
        }
        return {
          metadata: { change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false, review_identity: identityOf(name) },
          bytes: new TextEncoder().encode(`diff --git a/${name} b/${name}\n--- a/${name}\n+++ b/${name}\n@@ -1 +1 @@\n-before\n+after${name === options.longLine ? ` ${"x".repeat(400)}` : ""}\n`),
        };
      },
      setViewed: async (_checkout, identity, viewed) => {
        viewedCalls += 1;
        await delay;
        const state = viewed ? 'seen' : 'unseen';
        marks[decode(identity.path)] = state;
        return state;
      },
      page: async (id) => pageOf(id),
      markReviewed: async (folders) => {
        markedFolders = folders.map(({ checkoutId }) => checkoutId);
        return { batch: 1, files: folders.length };
      },
      undoReviewed: async () => {},
      fetch: async () => {},
      reviewSyncTarget: async () => 'target',
      sync: async () => {},
      cancelSync: async () => {},
      replacedCommits: async () => ({ upstream: 'origin/t3/nav-polish', oid, commits: [], more: false }),
      open: async (id, tool) => { opens.push([id, tool]); if (options.openFails) throw new Error('Tool unavailable.'); },
      // The agent checkout holds the only work, changed 12 minutes ago. It
      // counts what its page counts.
      recentWork: async (ids, update) => {
        workReads.push(ids);
        await held;
        if (options.failWork && workReads.length <= 2) return false;
        for (const id of ids) {
          if (options.fleet && id.includes('-') && id !== 'work-main') {
            const all = repositories.flatMap(repo => repo.checkouts);
            const i = all.findIndex(c => c.id === id);
            update({ checkoutId: id, branch: all[i].branch, head: '42', toReview: i % 7 + 1, uncommitted: i % 4,
              revised: id === 'gateway-retry' ? 1 : 0,
              firstUncommitted: null, subject: null, lastChanged: Math.floor(Date.now() / 1000) - 800 - i * 60 });
            continue;
          }
          if (options.parallel && (id === 'billing' || id === 'forms' || id === 'work-main')) {
            const from = repositories.flatMap(repo => repo.checkouts).find(item => item.id === id)!;
            update({ checkoutId: id, branch: from.branch, head: '42', toReview: id === 'work-main' ? 0 : 2, revised: id === 'forms' ? 1 : 0,
              uncommitted: id === 'forms' ? 0 : 1, firstUncommitted: id === 'billing' ? 'src/retry.ts' : null,
              subject: null, lastChanged: Math.floor(Date.now() / 1000) - (id === 'work-main' ? 864000 : id === 'billing' ? 9000 : 3600) });
            continue;
          }
          const count = id === 'agent' ? files.length : 0;
          update({
            checkoutId: id, branch: id === 'agent' ? status.branch : 'main', head: '42', toReview: pageOf(id).toReview, uncommitted: count,
            firstUncommitted: count ? files[0].path : null, subject: 'Build navigation',
            lastChanged: Math.floor(Date.now() / 1000) - 12 * 60,
          });
        }
        return true;
      },
    };
    // Committing moves the chosen files into a commit at a new HEAD; Undo moves them back.
    let receipt: CommitReceipt | undefined;
    const prepared = new Map<number, string[]>();
    window.__GETCONTEXT_TEST_COMMIT__ ??= {
      prepare: async (_id, chosen) => {
        const id = prepared.size + 1;
        prepared.set(id, chosen.map(item => item.file.path));
        return {
          id,
          files: chosen.map((item) => ({ path: encode(item.file.path), staged: item.staged, patches: [{ source: 'unstaged' as const, text: '+x\n' }] })),
        };
      },
      confirm: async (_id, confirmation, message) => {
        const paths = prepared.get(confirmation)!;
        const next = (made.length + 7).toString(16).padStart(40, 'c');
        made.push({ oid: next, subject: message.split('\n')[0], paths });
        files = files.filter(file => !paths.includes(file.path));
        head = next;
        ahead += 1;
        receipt = { oid: next, subject: message.split('\n')[0], message, hookWarnings: [] };
        calls.push(['commit', message]);
        invalidate({ checkoutIds: ['agent'], rootIds: [] });
        return { state: 'complete' as const, receipt };
      },
      rewrite: async (_id, commitOid, message) => {
        const last = made.at(-1);
        if (!last || last.oid !== commitOid) throw new Error('This commit is no longer available to edit or undo.');
        if (message === undefined) {
          made.pop();
          files = last.paths.map((path) => ({ path, index: '', worktree: 'M', kind: 'ordinary' as const }));
          head = made.at(-1)?.oid ?? status.head!;
          ahead = Math.max(0, ahead - 1);
          calls.push(['undo']);
          invalidate({ checkoutIds: ['agent'], rootIds: [] });
          return null;
        }
        last.subject = message.split('\n')[0];
        calls.push(['amend', message]);
        receipt = { oid: last.oid, subject: last.subject, message, hookWarnings: [] };
        return receipt;
      },
    };
    const pr = (title: string, body: string): PullRequest => ({ number: 42, title, body, url: 'https://github.com/fixture/web-app/pull/42', state: 'OPEN', draft: false, checkState: 'pending' });
    let releaseDraft = () => {};
    window.__GETCONTEXT_TEST_NEXT__ = {
      assist: async () => {
        const off = window.mock.preferences.aiDrafts === 'off';
        // Without a tool, the default route is shown blocked, as the backend does.
        const tool = off ? null : routeOf(options.assist) ?? { ...routeOf('Claude Code')!, blocked: 'Claude Code isn’t installed where the app looks for it.' };
        return {
          commitDraft: tool, pullRequestDraft: tool, reviewFindings: tool, readingOrder: tool,
          reason: off ? 'AI help is off in Settings › AI, so you write the text.' : null,
        };
      },
      draftCommit: async (_id, _confirmation, _route, request) => {
        calls.push(['draft commit']);
        draftRequests.push(request);
        draftPaths.push(prepared.get(_confirmation)!);
        if (options.draftHold) await new Promise<void>((resolve) => { releaseDraft = resolve; });
        return { text: 'Polish the navigation\n\nThe header reads better.', fallback: null };
      },
      draftPullRequest: async () => { calls.push(['draft pull request']); return { text: 'Navigation polish\n\nA calmer header.', fallback: null }; },
      cancelDraft: async (request) => { calls.push(['cancel draft', typeof request]); cancelledRequests.push(request); releaseDraft(); },
      push: async (_id, pushedHead, branch, setUpstream) => {
        if (pushedHead !== head || (!upstream && !setUpstream)) throw new Error('Push needs the current head and upstream confirmation.');
        calls.push(['push', branch, pushedHead]);
        upstream = `origin/${branch}`;
        ahead = 0;
        invalidate({ checkoutIds: ['agent'], rootIds: [] });
      },
      pullRequest: async (_id, branch) => { calls.push(['read', branch]); return gh; },
      pullRequestTemplate: async () => null,
      readPullRequest: async () => {
        if (gh.gh !== 'ready' || !gh.pullRequest) throw new Error('No pull request here.');
        return gh.pullRequest;
      },
      createPullRequest: async (_id, pushedHead, branch, base, title, body, setUpstream) => {
        if (gh.gh !== 'ready') throw new Error('Install GitHub CLI (gh) and sign in with “gh auth login” to open pull requests from here.');
        if (pushedHead !== head || (!upstream && !setUpstream)) throw new Error('A pull request needs the current head and upstream confirmation.');
        calls.push(['push', branch, pushedHead], ['create', base, title, body]);
        upstream = `origin/${branch}`;
        ahead = 0;
        gh = { gh: 'ready', pullRequest: pr(title, body) };
        invalidate({ checkoutIds: ['agent'], rootIds: [] });
        return pr(title, body);
      },
      editPullRequest: async (_id, number, title, body) => {
        calls.push(['edit', number, title, body]);
        gh = { gh: 'ready', pullRequest: pr(title, body) };
        return pr(title, body);
      },
      openPullRequest: async (_id, number) => { calls.push(['open', number]); },
    };
    window.mock = {
      invalidate: ids => invalidate({ checkoutIds: ids, rootIds: [] }), releaseStatus,
      draftRequests, draftPaths,
      cancelledRequests,
      write: () => invalidate({ checkoutIds: ['agent'], rootIds: [], writingIds: ['agent'] }),
      calls,
      get gh() { return gh; },
      finish: () => finishScan(),
      finishDownload: () => finishDownload(),
      finishClone: (outcome) => {
        if (outcome.kind === 'complete') {
          if (!repositories.some(({ id }) => id === outcome.repository.id)) repositories.push(outcome.repository);
          roots = [...roots, outcome.root];
        }
        finishClone(outcome);
      },
      publish: (repo) => {
        const index = repositories.findIndex(({ id }) => id === repo.id);
        if (index < 0) repositories.push(repo);
        else repositories[index] = repo;
        emit({ kind: 'repository', repository: repo });
      },
      updateStatus: (next) => { files = next; if (!options.network) invalidate({ checkoutIds: ['agent'], rootIds: [] }); },
      statusReads,
      workReads,
      get markedFolders() { return markedFolders; },
      get patchReads() { return patchReads; },
      get viewedCalls() { return viewedCalls; },
      get blobReads() { return blobReads; },
      releaseWork: () => releaseWork(),
      releaseWrite: () => releaseWrite(),
      marks,
      preferences,
      stored,
      get clipboard() { return clipboard; },
      opens,
      aiCalls,
    };
  }, { root, firstRepo, duplicateRepo, status, cached, saved, options });
  await page.goto('/');
}

test('watcher and catalog updates leave the selected diff mounted until refresh', async ({ page }) => {
  await mockTransport(page, true);
  const viewport = page.getByRole('region', { name: 'Diff for src/layout.ts' }).locator('.viewport');
  await expect(viewport).toBeAttached();
  const original = await viewport.elementHandle();
  const initialReads = await page.evaluate(() => window.mock.patchReads);
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(page.getByRole('button', { name: /1 file updated/ })).toBeVisible();
  expect(await page.evaluate(() => window.mock.patchReads)).toBe(initialReads);
  await page.evaluate((repo) => window.mock.publish(repo), firstRepo);
  expect(await original.evaluate((element) => ({
    connected: element.isConnected,
    requests: window.mock.patchReads,
  }))).toEqual({ connected: true, requests: initialReads });
  await page.getByRole('button', { name: /1 file updated/ }).click();
  await expect(page.getByRole('region', { name: 'Diff for src/header.ts' }).locator('.viewport:not(.waiting)')).toBeVisible();
  // A refresh rereads the file on screen in place and reads the new one: two reads, no remount.
  await expect.poll(() => page.evaluate(() => window.mock.patchReads)).toBe(initialReads + 2);
  expect(await original.evaluate((element) => element.isConnected)).toBe(true);
});

test('pending feedback stays reachable after the last mark and a failed handoff', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, {}, { ...reviewOptions, committed: true, openFails: true });
  await page.evaluate(() => window.mock.finish());
  const side = page.locator('.side');
  await expect(side.locator('.work')).toBeVisible();
  await codeLine(page, 'src/nav.ts', 2).click();
  await margin(page).getByRole('textbox').fill('Please explain this line.');
  await page.getByRole('button', { name: 'Mark nav.ts reviewed' }).click();
  // The open row stays where it is until another folder opens.
  await expect(side.locator('.work')).toContainText('Draft note');
  await margin(page).getByRole('button', { name: 'Add note' }).click();
  await expect(side.locator('.work')).toContainText('1 note');
  await expect(side.locator('.pending-list')).toHaveCount(0);
  await expect(side.getByRole('button', { name: 'To review 0' })).toBeVisible();
  await expect(side.getByRole('button', { name: 'Uncommitted 0' })).toBeVisible();
  const pending = side.getByRole('region', { name: 'Notes to share' });
  await openSearch(page);
  await page.getByRole('option', { name: /Main folder/ }).click();
  await expect(pending).toContainText('nav-polish');
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
  await pending.getByRole('button').click();
  await expect(margin(page)).toContainText('Please explain this line.');
  await page.screenshot({ path: info.outputPath('feedback.png') });
  await margin(page).getByRole('button', { name: 'Copy 1 note, open T3 Code' }).click();
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('Notes kept for retry');
  expect(await page.evaluate(() => window.mock.stored)).toHaveLength(1);
  expect(await page.evaluate(() => window.mock.clipboard)).toContain('Please explain this line.');
  await margin(page).getByRole('button', { name: /Remove the note/ }).click();
  await expect(pending).toHaveCount(0);
});

test('interrupted reading returns to the opened path and its unsaved note in the right folder', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 700 });
  await mockTransport(page, true, {}, { ...reviewOptions, many: true });
  const row = page.locator('[data-wrap$="src/routes.ts"]');
  await page.locator('.side').getByRole('button', { name: 'routes.ts', exact: true }).click();
  await codeLine(page, 'src/routes.ts', 2).click();
  const field = margin(page).getByRole('textbox');
  await field.fill('Check the fallback here.');
  await page.locator('.side .group').click();
  await expect(field).toHaveCount(0);
  await expect(page.locator('.side .work')).toContainText('Draft note');
  await page.evaluate(() => window.mock.invalidate(['agent']));
  await page.keyboard.press('Control+Shift+l');
  await expect(row.locator('.fold')).toHaveAttribute('aria-expanded', 'true');
  await expect(field).toHaveValue('Check the fallback here.');
  await expect(margin(page)).toContainText('Check this line before adding your note.');
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.filter(id => id === 'agent').length)).toBe(2);
  await expect(row).toBeInViewport();
  await field.press('Enter');
  await expect(margin(page).getByRole('group', { name: 'Your note on routes.ts:2' })).toBeVisible();
  await page.getByRole('tab', { name: 'History' }).click();
  await page.getByRole('tab', { name: /Review/ }).click();
  await expect(row.locator('.fold')).toHaveAttribute('aria-expanded', 'true');
  await expect(field).toHaveCount(0);
  expect(await page.evaluate(() => window.mock.stored)).toHaveLength(1);
});

test('the switcher finds work, commands and the originating tool without opening an agent', async ({ page }, info) => {
  await page.setViewportSize({ width: 1200, height: 740 });
  await mockTransport(page, true, { theme: 'light' }, { ...reviewOptions, parallel: true });
  await page.evaluate(() => window.mock.finish());
  await page.locator('.side').getByRole('button', { name: /^Uncommitted/ }).click();
  await openSearch(page);
  const picker = page.getByRole('dialog', { name: 'Switch folder' });
  await expect(picker.getByRole('combobox')).toBeFocused();
  await expect(picker.getByRole('option', { name: /nav-polish/ })).toContainText('3 to review');
  await page.screenshot({ path: info.outputPath('picker.png') });
  await picker.getByRole('button', { name: /Commands/ }).click();
  await expect(page.getByRole('searchbox', { name: 'Search commands' })).toBeFocused();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Open in' }).click();
  const handoff = page.getByRole('dialog', { name: 'Open in' });
  await expect(handoff.getByRole('button', { name: 'T3 Code', exact: true })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(handoff.getByRole('button', { name: /Copy folder path/ })).toBeFocused();
  await page.keyboard.press('Escape');
  await page.setViewportSize({ width: 720, height: 560 });
  await page.getByRole('button', { name: /Show recent work/ }).click();
  await expect(page.locator('.work-filters').getByRole('button', { name: /^Uncommitted/ })).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => window.mock.opens)).toEqual([]);
});

test('long lists take one tab stop and a History mark returns to Review', async ({ page }, info) => {
  await mockTransport(page, true, { theme: 'light' }, { notes: true, unreadCommit: true, browse: true });
  await page.evaluate(() => window.mock.finish());
  await page.getByRole('tab', { name: 'History' }).click();
  const rows = page.locator('.commit-row');
  await expect(rows).toHaveCount(100);
  await expect(page.locator('.commit-row[tabindex="0"]')).toHaveCount(1);
  await rows.first().focus();
  await page.keyboard.press('End');
  await expect(rows.last()).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Commit actions' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.locator('.change-rows .review-pane-row').first()).toBeFocused();
  await expect(page.locator('.patch-actions .path')).toHaveText('src/nav.ts');
  // The same button as in Review, so on and off look different.
  await page.getByRole('button', { name: 'Mark nav.ts reviewed' }).click();
  await expect(page.getByRole('button', { name: /nav.ts is reviewed/ })).toHaveText('Reviewed');
  await expect(page.getByRole('tab', { name: /Review/ })).toContainText('1 left');
  await expect(page.locator('.work[aria-current]')).toBeVisible();
  await rows.first().scrollIntoViewIfNeeded();
  await page.screenshot({ path: info.outputPath('history.png') });
  await page.getByRole('tab', { name: /Review/ }).click();
  await expect(page.locator('.sec.done')).toContainText('1 file reviewed');
  await page.getByRole('tab', { name: 'Browse repo', exact: true }).click();
  await page.locator('.tree-row').first().click();
  // The files on disk: the uncommitted one beside the one HEAD has.
  await expect(page.locator('.tree-row')).toHaveCount(3);
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('.tree-file').first()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('region', { name: 'File preview' })).toContainText('three, new');
  await expect(page.locator('.file-header')).toContainText('19 B · LF');
  expect(await page.locator('.file-header').evaluate(el => el.getBoundingClientRect().height)).toBeLessThan(48);
  await page.screenshot({ path: info.outputPath('files.png') });
  await page.evaluate(files => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(page.getByRole('button', { name: /Refresh changes/ })).toBeVisible();
  await expect(page.locator('.tree-file')).toHaveCount(2);
  await page.keyboard.press('r');
  // The folder and the file stay open, and the new file on disk is there.
  await expect(page.locator('.tree-file')).toHaveCount(3);
  await expect(page.locator('.tree-file[aria-current]')).toHaveCount(1);
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('Compare branches');
  await page.keyboard.press('Enter');
  await page.getByLabel('Comparison base').selectOption('0');
  await expect(page.locator('.comparison-body')).toBeVisible();
  await page.getByLabel('Comparison base').selectOption('');
  await expect(page.locator('.comparison-body')).toHaveCount(0);
});

test('reads a network folder again on R, though nothing told of a change there', async ({ page }) => {
  await mockTransport(page, true, {}, { network: true });
  await expect(page.locator('[data-wrap$="src/layout.ts"] .fold')).toBeVisible();
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await page.keyboard.press('r');
  await expect(page.locator('[data-wrap$="src/header.ts"] .fold')).toBeVisible();
});

test('chooses a root and streams an actionable checkout before discovery completes', async ({ page }) => {
  await mockTransport(page, false);
  const issues: Error[] = [];
  page.on('pageerror', (error) => issues.push(error));
  await expect(page.getByRole('heading', { name: 'Find your repositories' })).toBeVisible();
  await page.getByRole('button', { name: 'Add folder' }).click();
  await expect(page.getByRole('heading', { name: 'Finding repositories' })).toBeVisible();
  await page.evaluate((repo) => window.mock.publish(repo), firstRepo);
  await expect(page.locator('.checkout-trigger .repo-name')).toHaveText('web-app');
  await expect(page.locator('.branch-trigger .branch')).toHaveText('main');
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
  await expect(page.getByText('Finding repositories…')).toBeVisible();
  await page.evaluate(() => window.mock.finish());
  await expect(page.getByText('Finding repositories…')).toBeHidden();
  expect(issues).toEqual([]);
});

const cloneRoot = { id: 2, path: 'C:\\My Projects\\review copy', checkoutOnly: true };
const cloneRepo: Repository = {
  ...firstRepo, id: 'new-clone', name: 'review copy', path: cloneRoot.path, rootIds: [2],
  checkouts: [{ ...firstRepo.checkouts[0], id: 'cloned-main', path: cloneRoot.path }],
};

test('first-run clone shows the destination, retains inputs on conflict, and opens the checkout', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });

  await mockTransport(page, false);
  const launch = page.getByRole('button', { name: 'Clone repository' });
  await expect(page.getByRole('button', { name: 'Add folder' })).toBeVisible();
  await launch.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Clone repository' });
  const remote = dialog.getByLabel('Repository URL');
  const parent = dialog.getByLabel('Parent folder');
  const name = dialog.getByLabel('Repository folder name');
  await expect(remote).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(launch).toBeFocused();
  await page.keyboard.press('Enter');
  const url = 'https://example.com/team/review%20copy.git';
  await remote.fill(url);
  await expect(name).toHaveValue('review copy');
  await page.keyboard.press('Tab');
  await expect(parent).toBeFocused();
  await parent.fill('C:\\My Projects');
  await expect(dialog.getByText(cloneRoot.path, { exact: true })).toBeVisible();
  await page.screenshot({ path: info.outputPath('clone-empty-light.png') });
  await name.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Cloning repository…')).toBeVisible();
  await page.evaluate((path) => window.mock.finishClone({
    kind: 'failed', problem: 'destination_exists', path, remaining: null, downloaded: false,
  }), cloneRoot.path);
  await expect(dialog.getByText(/already exists/)).toBeVisible();
  await expect(remote).toHaveValue(url);
  await expect(parent).toHaveValue('C:\\My Projects');
  await expect(name).toBeFocused();
  // The mistake is said once, beside its field.
  await expect(page.locator('.clone-notice')).toBeHidden();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(page.locator('.clone-notice')).toBeHidden();
  await page.keyboard.press('Enter');
  await remote.fill(url);
  await parent.fill('C:\\My Projects');
  await name.fill('review copy 2');
  await name.press('Enter');
  await expect.poll(() => page.evaluate(() => window.mock.cloneRequest?.name)).toBe('review copy 2');
  await page.evaluate(() => window.mock.finishDownload());
  await expect(page.getByText('Preparing folder…')).toBeVisible();
  const path = cloneRoot.path + ' 2';
  await page.evaluate((outcome) => window.mock.finishClone(outcome), {
    kind: 'complete', root: { ...cloneRoot, path },
    repository: { ...cloneRepo, path, checkouts: [{ ...cloneRepo.checkouts[0], path }] },
  });
  await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', folder(path));
  await expect(page.locator('.checkout-trigger')).toBeFocused();
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.cloneParent)).toBe('C:\\My Projects');
});

test('palette clone lets review switch, reports incomplete files, and deduplicates discovery', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  await mockTransport(page, true);
  const trigger = page.locator('.checkout-trigger');
  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.checkout-trigger');
  await expect(folderOf).toHaveAttribute('title', folder(firstRepo.checkouts[1].path));
  await expect(page.getByRole('region', { name: 'Diff for src/layout.ts' })).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('clone');
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Clone repository' });
  const remote = dialog.getByLabel('Repository URL');
  const url = 'git@example.com:team/review-copy.git';
  await remote.fill(url);
  await dialog.getByRole('button', { name: 'Browse…' }).click();
  const name = dialog.getByLabel('Repository folder name');
  await expect(name).toBeFocused();
  await name.fill('review copy');
  await page.screenshot({ path: info.outputPath('clone-populated-dark.png') });
  await name.press('Enter');
  await page.evaluate(() => window.mock.finishClone({
    kind: 'failed', problem: 'connection', path: 'C:\\Projects\\review copy',
    remaining: 'C:\\Projects\\.getcontext-clone-fixture', downloaded: false,
  }));
  await expect(page.getByText(/An incomplete clone may remain at/)).toBeVisible();
  await page.getByRole('button', { name: 'Edit and retry' }).click();
  await expect(remote).toBeFocused();
  await expect(remote).toHaveValue(url);
  await expect(name).toHaveValue('review copy');
  await name.press('Enter');
  await openSearch(page);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await search.fill(duplicateRepo.path);
  await search.press('Enter');
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.path));
  await page.evaluate((repo) => window.mock.publish(repo), cloneRepo);
  await page.evaluate((repository) => window.mock.finishClone({
    kind: 'complete', root: { id: 2, path: repository.path, checkoutOnly: true }, repository,
  }), cloneRepo);
  const open = page.getByRole('button', { name: 'Open repository' });
  await expect(open).toBeVisible();
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.path));
  await open.click();
  await expect(folderOf).toHaveAttribute('title', folder(cloneRepo.path));
  await expect(trigger).toBeFocused();
  await openSearch(page);
  await search.fill(cloneRepo.path);
  await expect(page.getByRole('option')).toHaveCount(1);
});

test('restores cached identity, searches and browses exact checkouts, and applies updates in place', async ({ page }) => {
  await mockTransport(page, true);
  const trigger = page.locator('.checkout-trigger');
  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.checkout-trigger');
  await expect(branch).toHaveText('t3/nav-polish');
  await expect(trigger.locator('.repo-name')).toHaveText('web-app (in Projects)');
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeVisible();
  const file = page.locator('[data-wrap$="src/layout.ts"] .fold');
  await expect(file).toBeVisible();
  const originalPosition = await file.boundingBox();
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(page.getByRole('button', { name: /1 file updated/ })).toBeVisible();
  expect(await file.boundingBox()).toEqual(originalPosition);
  await expect(page.locator('[data-wrap$="src/header.ts"] .fold')).toBeHidden();
  await page.keyboard.press('r');
  await expect(page.locator('[data-wrap$="src/header.ts"] .fold')).toBeVisible();

  await openSearch(page);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await expect(search).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await openSearch(page);
  await page.getByRole('button', { name: 'Browse repositories' }).click();
  const picker = page.getByRole('dialog', { name: 'Switch folder' });
  await page.evaluate((repo) => window.mock.publish(repo), streamedRepo);
  await expect(picker.getByRole('button', { name: /^api / })).toBeHidden();
  await page.getByRole('button', { name: /C:\\Work\\web-app/ }).click();
  await expect(branch).toHaveText('t3/nav-polish');
  await page.getByRole('option', { name: /C:\\Work\\web-app/ }).click();
  await expect(branch).toHaveText('main');
  await expect(trigger.locator('.repo-name')).toHaveText('web-app (in Work)');
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.at(-1))).toBe('work-main');

  await openSearch(page);
  await page.getByRole('button', { name: 'Browse repositories' }).click();
  await expect(picker.getByRole('button', { name: /^api / })).toBeVisible();
  await page.getByRole('button', { name: 'Back to folders' }).click();
  await search.fill('t3/nav-polish');
  await search.press('Enter');
  await expect(branch).toHaveText('t3/nav-polish');
  await expect.poll(() => page.evaluate(() => window.mock.preferences.selectedCheckout)).toBe('agent');

  await page.getByRole('button', { name: 'Open in' }).click();
  await expect(page.getByRole('textbox', { name: 'Folder path' })).toHaveValue(firstRepo.checkouts[1].path);
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('settings');
  await page.keyboard.press('Enter');
  await page.getByLabel('Theme').selectOption('light');
  // Settings are about the whole app, so no folder or branch is named above them.
  await expect(page.locator('.checkout-trigger')).toHaveCount(0);
  await page.getByLabel(/^Colorblind colors/).check();
  await expect(page.locator('.shell')).toHaveAttribute('data-theme', 'light');
  await expect(page.locator('.shell')).toHaveAttribute('data-colorblind', 'true');
  await page.setViewportSize({ width: 720, height: 480 });
  await expect.poll(() => page.evaluate(() => window.mock.preferences.colorblindDiff)).toBe('true');
  // A narrow window keeps the rail, and its Work button opens the list as a menu.
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeHidden();
  await page.getByRole('button', { name: 'Show recent work, 1 to review' }).click();
  await page.getByRole('dialog', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ }).click();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.sidebar)).toBeUndefined();
  await page.getByRole('tab', { name: /Review/ }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'History' })).toBeFocused();
  await expect(page.getByRole('tabpanel').getByRole('heading', { name: 'Build navigation' })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tabpanel').getByRole('button', { name: /src/ })).toBeVisible();
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('hide current repository');
  await page.keyboard.press('Enter');
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.checkouts[0].path));
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  const hidden = page.getByRole('region', { name: 'Hidden repositories' });
  await expect(hidden).toContainText('web-app');
  await hidden.getByRole('button', { name: 'Show repository' }).click();
  await expect(hidden).toBeHidden();
  await page.evaluate(() => window.mock.finish());
});

test('Recent work lists what there is to review and opens the row or the repository', async ({ page }) => {
  await mockTransport(page, true);
  const side = page.getByRole('complementary', { name: 'Recent work' });
  await expect(side.getByRole('heading', { name: 'Recent work' })).toBeVisible();
  await expect(side.getByRole('button', { name: 'To review 1' })).toBeVisible();
  // One call reads each repository's checkouts together, the main folder first.
  await expect.poll(() => page.evaluate(() => window.mock.workReads[0])).toEqual(['main', 'agent', 'work-main']);

  const heading = side.getByRole('button', { name: /^web-app in Projects/ });
  await expect(heading).toHaveAttribute('title', `Open the main folder · ${firstRepo.path}`);
  await expect(heading).toContainText('main');
  const row = side.getByRole('button', { name: /^nav-polish/ });
  await expect(row.locator('.file-count')).toHaveText('1');
  await expect(row).toHaveAttribute('title', /12 min · 1 to review · 1 uncommitted/);
  await expect(row).toHaveAttribute('aria-current', 'true');
  await expect(row.locator('.tool')).toHaveText('T');
  await expect(side.getByRole('button', { name: 'Older uncommitted work' })).toBeHidden();

  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.checkout-trigger');
  await heading.click();
  await expect(folderOf).toHaveAttribute('title', folder(firstRepo.path));
  await expect(branch).toHaveText('main');
  await expect(heading).toHaveAttribute('aria-current', 'true');
  await expect.poll(() => page.evaluate(() => window.mock.preferences.selectedCheckout)).toBe('main');
  await row.click();
  await expect(branch).toHaveText('t3/nav-polish');

  // Quiet repositories remain available by exact path from the header.
  await openSearch(page);
  await page.getByRole('combobox', { name: 'Search all folders' }).fill(duplicateRepo.path);
  await page.keyboard.press('Enter');
  await expect(folderOf).toHaveAttribute('title', folder(duplicateRepo.path));

  // A second file changes what the row says without a new catalog read.
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await expect(row).toContainText('2 to review · 2 uncommitted');
  await expect(side.getByRole('button', { name: 'To review 1' })).toBeVisible();
});

test('the sidebar opens as it was left, and the header menus work beside the rail', async ({ page }) => {
  await mockTransport(page, true, { sidebar: 'collapsed' });
  const side = page.getByRole('complementary', { name: 'Recent work' });
  const rail = page.getByRole('navigation', { name: 'Workspace' });
  await expect(rail).toBeVisible();
  await expect(side).toBeHidden();
  const work = rail.getByRole('button', { name: 'Show recent work, 1 to review' });
  await expect(work).toHaveText(/1\s*Work/);
  await expect(rail.getByRole('button', { name: 'Settings' })).toHaveText('Settings');
  expect((await rail.boundingBox())?.width).toBe(64);

  const branch = page.locator('.branch-trigger .branch');
  const folderOf = page.locator('.checkout-trigger');
  await folderOf.click();
  const picker = page.getByRole('dialog', { name: 'Switch folder' });
  await expect(picker).toContainText(firstRepo.checkouts[1].path);
  await expect(picker).toHaveAccessibleDescription(/Its Git branch stays unchanged/);
  await expect(picker.getByRole('option', { name: /nav-polish/ })).toHaveAttribute('aria-current', 'true');
  await picker.getByRole('option', { name: /Main folder/ }).click();
  await expect(branch).toHaveText('main');
  await folderOf.click();
  await picker.getByRole('option', { name: /nav-polish/ }).click();
  await expect(branch).toHaveText('t3/nav-polish');
  await folderOf.click();
  await expect(picker.getByRole('option')).toHaveCount(2);
  await page.keyboard.press('Escape');

  await work.click();
  await expect(side).toBeVisible();
  await expect(rail).toBeHidden();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.sidebar)).toBe('open');
  await side.getByRole('button', { name: 'Hide sidebar' }).click();
  await expect(rail).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.sidebar)).toBe('collapsed');
  await page.keyboard.press('Control+\\');
  await expect(side).toBeVisible();
  await page.evaluate(() => window.mock.finish());
});

test('the sidebar is open on first run', async ({ page }) => {
  await mockTransport(page, true);
  await expect(page.getByRole('complementary', { name: 'Recent work' })).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Workspace' })).toBeHidden();
  expect(await page.evaluate(() => window.mock.preferences.sidebar)).toBeUndefined();
});

/** The section headings of the Review page, top to bottom. */
const sectionTitles = (page: Page) => page.locator('.sec .title').allTextContents();

test('Review is one page beside the sidebar: Uncommitted, then each commit, generated files folded', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true });
  // Two columns: the sidebar, with this review's files under its folder, and the page.
  await expect(page.getByRole('complementary', { name: 'Recent work' }).getByRole('navigation', { name: 'Changed files' })
    .getByRole('button')).toHaveText([/layout\.ts/, /nav\.ts/, /1 generated file/]);
  await expect(page.locator('.file-list')).toHaveCount(0);
  await expect(page.getByRole('tab', { name: /^Review/ })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tab')).toHaveText([/Review\s*2 left/, 'History', 'Browse repo']);
  await expect.poll(() => sectionTitles(page)).toEqual(['Uncommitted', 'Build navigation']);
  const column = await page.locator('.review-column').boundingBox();
  const side = await page.getByRole('complementary', { name: 'Recent work' }).boundingBox();
  expect(column && side && Math.round(column.x) >= Math.round(side.x + side.width) - 1).toBe(true);
  expect(column && Math.round(column.x + column.width)).toBe(1280);

  // Every file is on the page under its own header; the lockfile folds under one line.
  await expect(page.getByRole('region', { name: 'Diff for src/layout.ts' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Diff for src/nav.ts' })).toBeVisible();
  const generated = page.locator('.review-column').getByRole('button', { name: /1 generated file/ });
  await expect(generated).toHaveAttribute('aria-expanded', 'false');
  await expect(generated).toContainText('package-lock.json');
  await expect(generated).not.toContainText(/Show|Hide/);
  await expect(page.getByRole('region', { name: 'Diff for package-lock.json' })).toHaveCount(0);
  await expect(page.locator('.file-chip')).toHaveAttribute('title', /layout\.ts/);
  // The row in Recent work counts the same files as the tab.
  await expect(page.getByRole('button', { name: /^nav-polish/ })).toContainText('2 to review · 1 uncommitted');
  await page.screenshot({ path: info.outputPath('review-dark.png') });
  await generated.click();
  await expect(generated).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByRole('region', { name: 'Diff for package-lock.json' })).toBeVisible();
  await expect(page.locator('.file-chip')).toHaveAttribute('title', /layout\.ts/);


  await page.getByRole('region', { name: 'Diff for package-lock.json' }).locator('.viewport:not(.waiting)').waitFor();
  await page.screenshot({ path: info.outputPath('review-generated-dark.png') });
});

test('the Review page in the light theme', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, { theme: 'light' }, { unreadCommit: true });
  await expect(page.getByRole('region', { name: 'Diff for src/nav.ts' }).locator('.viewport:not(.waiting)')).toBeVisible();
  await page.screenshot({ path: info.outputPath('review-light.png') });
});

test('Mark reviewed folds the file, moves on, and a finished commit folds to one line', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true, extraFile: true });
  const layout = page.locator('[data-wrap$="src/layout.ts"]');
  const chip = page.locator('.file-chip');
  const tab = page.getByRole('tab', { name: /^Review/ });
  const sidebar = page.getByRole('complementary', { name: 'Recent work' });
  await expect(tab).toContainText('3 left');
  await expect(sidebar.getByRole('button', { name: 'To review 1' })).toBeVisible();
  await layout.getByRole('button', { name: 'Mark layout.ts reviewed' }).click();
  // The file folds where it stands and the page moves on to the next unread file.
  await expect(layout.getByRole('button', { name: 'layout.ts is reviewed. Mark as not reviewed' })).toBeVisible();
  await expect(layout.getByRole('region')).toHaveCount(0);
  await expect(chip).toHaveAttribute('title', /header\.ts/);
  await expect(tab).toContainText('2 left');
  expect(await page.evaluate(() => window.mock.marks['src/layout.ts'])).toBe('seen');
  const uncommitted = page.locator('.sec', { hasText: 'Uncommitted' }).getByRole('button');
  await expect(uncommitted).toHaveAttribute('aria-expanded', 'true');
  // An uncommitted file is marked on the version its diff showed.
  await page.locator('[data-wrap$="src/header.ts"]').getByRole('button', { name: 'Mark header.ts reviewed' }).click();
  // Every file in it is reviewed, so the section folds to one line.
  await expect(uncommitted).toHaveAttribute('aria-expanded', 'false');
  await expect(uncommitted).toContainText('2 files reviewed');
  await expect(chip).toHaveAttribute('title', /nav\.ts/);

  const nav = page.locator('[data-wrap$="src/nav.ts"]');
  await nav.getByRole('button', { name: 'Mark nav.ts reviewed' }).click();
  const commit = page.locator('.sec', { hasText: 'Build navigation' }).getByRole('button');
  await expect(commit).toHaveAttribute('aria-expanded', 'false');
  await expect(commit).toContainText('1 file reviewed');
  await expect(chip).toHaveAttribute('title', /Overview/);
  await expect(tab).toContainText('Reviewed');
  // With everything read, the page says what is left to do here.
  await expect(page.getByRole('status').filter({ hasText: 'All 3 files are reviewed' }))
    .toContainText('2 files are still uncommitted.');
  // Marking asks Recent work to count again. The folder no longer counts, and keeps its row while it is open.
  await expect(sidebar.getByRole('button', { name: 'To review 0' })).toBeVisible({ timeout: 10_000 });
  await expect(sidebar.getByRole('button', { name: /^nav-polish/ })).toBeVisible();

  await sidebar.getByRole('button', { name: 'Uncommitted 1' }).click();
  await expect(sidebar.getByRole('button', { name: /^nav-polish/ })).toContainText('2 uncommitted');
  await sidebar.getByRole('button', { name: 'To review 0' }).click();

  // Unfolding the commit and unmarking brings the file back.
  await commit.click();
  await nav.getByRole('button', { name: 'nav.ts is reviewed. Mark as not reviewed' }).click();
  await expect(chip).toHaveAttribute('title', /nav\.ts/);
  await expect(nav.getByRole('region', { name: 'Diff for src/nav.ts' })).toBeVisible();
  await expect(page.getByRole('complementary', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ }))
    .toContainText('1 to review · 2 uncommitted', { timeout: 10_000 });
});

test('opening and scrolling mark nothing: marking is explicit', async ({ page }) => {
  await mockTransport(page, true, {}, { unreadCommit: true });
  await expect(page.getByRole('region', { name: 'Diff for src/nav.ts' }).locator('.viewport:not(.waiting)')).toBeVisible();
  await page.waitForTimeout(1500);
  expect(await page.evaluate(() => window.mock.viewedCalls)).toBe(0);
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('settings');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Mark diffs viewed after opening them')).toHaveCount(0);
});

test('J and K step between files, and the file menu jumps to one', async ({ page }) => {
  await page.setViewportSize({ width: 1140, height: 420 });
  await mockTransport(page, true, {}, { unreadCommit: true });
  const chip = page.locator('.file-chip');
  await expect(chip).toHaveAttribute('title', /layout\.ts/);
  const scroller = page.locator('.page-scroll');
  await page.locator('body').click({ position: { x: 5, y: 300 } });
  await page.keyboard.press('j');
  await expect(chip).toHaveAttribute('title', /layout\.ts/);
  await page.keyboard.press('j');
  await expect(chip).toHaveAttribute('title', /nav\.ts/);
  // The file reaches the top of the page, unless the page ends first.
  const reached = () => page.locator('[data-wrap$="src/nav.ts"]').evaluate((element) => {
    const box = element.closest('.page-scroll')!;
    const top = element.getBoundingClientRect().top - box.getBoundingClientRect().top;
    return box.scrollTop > 0 && (top <= 1 || box.scrollTop + box.clientHeight >= box.scrollHeight - 1);
  });
  await expect.poll(reached).toBe(true);
  await page.keyboard.press('k');
  await expect(chip).toHaveAttribute('title', /layout\.ts/);
  expect(await scroller.evaluate((element) => element.scrollTop)).toBeLessThan(200);

  await chip.click();
  const menu = page.getByRole('dialog', { name: 'Files in this review' });
  await expect(menu.getByRole('heading')).toHaveText(['Uncommitted', 'Build navigation']);
  await expect(menu.getByRole('button', { name: /package-lock.json.*Generated/ })).toBeVisible();
  await menu.getByRole('button', { name: /^nav\.ts/ }).click();
  await expect(menu).toBeHidden();
  await expect(chip).toHaveAttribute('title', /nav\.ts/);
  await expect.poll(reached).toBe(true);
  // Folding the section being read moves on to a file that can be seen.
  await page.keyboard.press('k');
  await expect(chip).toHaveAttribute('title', /layout\.ts/);
  const section = (name: RegExp) => page.locator('.sec').getByRole('button', { name });
  await section(/^Uncommitted/).click();
  await expect(chip).toHaveAttribute('title', /nav\.ts/);
  // With everything folded the sidebar names no file, and unfolding one section reads that one.
  const inSidebar = page.locator('.side .changed-file[aria-current]');
  await expect(inSidebar).toHaveText(/nav\.ts/);
  await section(/^Build navigation/).click();
  await expect(inSidebar).toHaveCount(0);
  await section(/^Uncommitted/).click();
  await expect(inSidebar).toHaveText(/layout\.ts/);
  await section(/^Build navigation/).click();
  await expect(inSidebar).toHaveText(/layout\.ts/);
  // J and K stay out of the way while typing.
  await page.keyboard.press('Control+k');
  await page.keyboard.type('jk');
  await expect(page.getByRole('searchbox', { name: 'Search commands' })).toHaveValue('jk');
});

test('a file changed since it was reviewed comes back, and shows only what is new when Git has the old version', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, {
    states: { 'src/layout.ts': 'changedSinceSeen', 'src/nav.ts': 'changedSinceSeen' },
    reviewed: { 'src/nav.ts': 'b'.repeat(40) },
  });
  const layout = page.locator('[data-wrap$="src/layout.ts"]');
  const nav = page.locator('[data-wrap$="src/nav.ts"]');
  await expect(layout.locator('.changed')).toContainText('Changed since review');
  await expect(nav.locator('.changed')).toContainText('Changed since review');
  // Reviewed while uncommitted: Git never had that version, so the whole change shows.
  await expect(layout.getByRole('button', { name: /Show only what is new|Only new/ })).toHaveCount(0);
  const onlyNew = nav.getByRole('button', { name: 'Show only what is new' });
  await onlyNew.click();
  await expect(nav.getByText('Only what changed since you reviewed this file.')).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.blobReads)).toBe(2);
  await expect(nav.getByRole('button', { name: 'Show the whole change' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('.file-chip')).toHaveAttribute('title', /layout\.ts/);
  await page.locator('.file-chip').click();
  await expect(page.getByRole('dialog', { name: 'Files in this review' }).getByText('Changed since review')).toHaveCount(2);
});

test('the Recent work menu fills in when it was opened before the first read finished', async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 650 });
  await mockTransport(page, true, { sidebar: 'collapsed' }, { holdWork: true });
  await page.getByRole('button', { name: /^Show recent work/ }).click();
  const menu = page.getByRole('dialog', { name: 'Recent work' });
  await expect(menu.getByText('Checking your folders…')).toBeVisible();
  await page.evaluate(() => window.mock.releaseWork());
  await expect(menu.getByRole('button', { name: /^nav-polish/ })).toBeVisible();
  await expect(menu.getByText('Checking your folders…')).toHaveCount(0);
});


/** The next-step area at the top right of the page bar. */
const nextStepArea = (page: Page) => page.locator('.page-bar .next-step');
const calls = (page: Page) => page.evaluate(() => JSON.parse(JSON.stringify(window.mock.calls)) as unknown[][]);

test('a reviewed file stays folded when the page reads the folder again, and an unfolded one stays open', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true, extraFile: true });
  const layout = page.locator('[data-wrap$="src/layout.ts"]');
  const fold = layout.locator('.fold');
  await layout.getByRole('button', { name: 'Mark layout.ts reviewed' }).click();
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  // The agent touches the folder: the newer read waits behind the pill, then shows.
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  const pill = page.locator('.refresh-button');
  await pill.click();
  await expect(pill).toBeHidden();
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  await expect(layout.getByRole('region')).toHaveCount(0);
  // Unfolded by the reader, it stays open across the next read.
  await fold.click();
  await expect(layout.getByRole('region', { name: 'Diff for src/layout.ts' })).toBeVisible();
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile, newFile]);
  await pill.click();
  await expect(pill).toBeHidden();
  await expect(fold).toHaveAttribute('aria-expanded', 'true');
  // A fold chosen on one version does not carry over to a new one: the file changed again, so it is open.
  await fold.click();
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  await fold.click();
  await page.evaluate((files) => {
    window.mock.marks['src/layout.ts'] = 'changedSinceSeen';
    window.mock.updateStatus(files);
  }, [firstFile, newFile]);
  await pill.click();
  await expect(layout.locator('.changed')).toBeVisible();
  await expect(fold).toHaveAttribute('aria-expanded', 'true');
});

test('a line too long to fit wraps, so code never scrolls sideways', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true, longLine: 'src/nav.ts' });
  const code = (path: string) => page.locator(`[data-wrap$="${path}"] .viewport:not(.waiting)`).evaluate((viewport) => {
    const find = (node: Element | ShadowRoot): HTMLElement | null => {
      for (const child of node.querySelectorAll('*')) {
        const inner = child.shadowRoot?.querySelector<HTMLElement>('[data-code]') ?? (child.shadowRoot ? find(child.shadowRoot) : null);
        if (inner) return inner;
      }
      return null;
    };
    const element = find(viewport)!;
    return { strip: element.offsetHeight - element.clientHeight, wide: element.scrollWidth > element.clientWidth };
  });
  await expect.poll(() => code('src/layout.ts').catch(() => null), { timeout: 20_000 }).toEqual({ strip: 0, wide: false });
  await expect.poll(() => code('src/nav.ts').catch(() => null), { timeout: 20_000 }).toEqual({ strip: 0, wide: false });
  // The end of the long line is on screen, on a row below its start.
  expect((await page.locator('[data-wrap$="src/nav.ts"] [data-line][data-line-type="change-addition"]').boundingBox())!.height).toBeGreaterThan(40);
});

test('with the gate off, the next step commits with your message, then Edit message and Undo work', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true });
  const area = nextStepArea(page);
  const main = area.locator('.go-main');
  await expect(main).toHaveText('Commit 1 file');
  await expect(main).toHaveAttribute('title', /Claude Code isn’t installed/);
  // It is the only high-contrast button on screen.
  await expect(page.locator('.go')).toHaveCount(1);
  await expect(page.locator('.button.primary:visible')).toHaveCount(0);
  await main.click();
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await commit.getByLabel('Summary').fill('Polish the navigation');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click();
  const last = page.getByRole('region', { name: 'Last commit' });
  await expect(last).toContainText('Committed 1 file: “Polish the navigation”.');
  // The branch's work is committed, and gh is not set up here: nothing to push to.
  await expect(main).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('committed-dark.png') });

  await last.getByRole('button', { name: 'Edit message' }).click();
  const edit = page.getByRole('dialog', { name: 'Edit commit message' });
  await edit.getByLabel('Commit message').fill('Polish the navigation header');
  await edit.getByRole('button', { name: 'Save message' }).click();
  await expect(last).toContainText('“Polish the navigation header”');
  expect((await calls(page)).at(-1)).toEqual(['amend', 'Polish the navigation header']);

  // The message and its Undo outlive a trip to History.
  await page.getByRole('tab', { name: 'History' }).click();
  await page.getByRole('tab', { name: /Review/ }).click();
  await last.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect(main).toHaveText('Commit 1 file');
  await expect.poll(() => sectionTitles(page)).toEqual(['Uncommitted', 'Build navigation']);
});

test('with an agent CLI, one click writes the message and commits, after naming the tool once', async ({ page }) => {
  await mockTransport(page, true, {}, { assist: 'Claude Code' });
  const main = nextStepArea(page).locator('.go-main');
  await expect(main).toHaveText('Commit 1 file');
  await expect(main.locator('svg')).toHaveCount(0);
  await expect(main).toHaveAccessibleDescription(/Claude Code writes the message/);
  await main.click();
  const notice = page.getByRole('dialog', { name: 'Claude Code writes it' });
  await expect(notice).toContainText('It’s paid by your Claude subscription');
  await notice.getByRole('button', { name: 'Continue' }).click();
  const last = page.getByRole('region', { name: 'Last commit' });
  await expect(last).toContainText('Drafted by Claude Code.');
  expect(await calls(page)).toEqual([['draft commit'], ['commit', 'Polish the navigation\n\nThe header reads better.']]);
  await expect.poll(() => page.evaluate(() => window.mock.preferences.aiNotice)).toBe('claude-subscription');
  await expect(last.getByRole('button', { name: 'Undo', exact: true })).toBeVisible();
});

test('the disclosure comes before the first AI commit, and Settings turns drafting off and on', async ({ page }) => {
  await mockTransport(page, true, {}, { assist: 'Claude Code' });
  const main = nextStepArea(page).locator('.go-main');
  await expect(main).toHaveText('Commit 1 file');
  // Cancelling the notice sends nothing and remembers nothing.
  await main.click();
  const notice = page.getByRole('dialog', { name: 'Claude Code writes it' });
  await expect(notice).toContainText('gives Claude Code the selected patch');
  await expect(notice).toContainText('This goes to Anthropic. It’s paid by your Claude subscription.');
  await notice.getByRole('button', { name: 'Cancel' }).click();
  expect(await calls(page)).toEqual([]);
  expect(await page.evaluate(() => window.mock.preferences.aiNotice)).toBeUndefined();

  // Turned off in Settings: the button opens the manual form and says why.
  await page.getByRole('button', { name: 'Settings' }).first().click();
  const toggle = page.getByLabel('AI writes commit messages and pull requests');
  await expect(toggle).toBeChecked();
  await expect(page.getByLabel('Writer')).toHaveValue('claude-subscription');
  await expect(page.locator('.settings-page')).toContainText('Sends to Anthropic. Paid by your Claude subscription.');
  await toggle.uncheck();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.aiDrafts)).toBe('off');
  await expect(page.locator('.settings-page')).toContainText('AI help is off in Settings › AI');
  await page.getByRole('button', { name: 'Back' }).click();
  await expect(main.locator('svg')).toHaveCount(0);
  await main.click();
  await expect(page.getByRole('dialog', { name: 'Commit changes' })).toBeVisible();
  expect(await calls(page)).toEqual([]);
});

test('Stop during an AI commit commits nothing, even when the answer arrives late', async ({ page }) => {
  await mockTransport(page, true, { aiNotice: 'claude-subscription' }, { assist: 'Claude Code', draftHold: true });
  const area = nextStepArea(page);
  await area.locator('.go-main').click();
  await area.getByRole('button', { name: 'Stop' }).click();
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await expect(commit).toContainText('Stopped. Nothing was committed.');
  expect(await calls(page)).toEqual([['draft commit'], ['cancel draft', 'number']]);
  // Stop cancels the very request that started, not some other ID.
  const ids = await page.evaluate(() => [window.mock.draftRequests, window.mock.cancelledRequests]);
  expect(ids[1]).toEqual(ids[0]);
  expect(ids[0]).toHaveLength(1);
});

test('a draft that arrives after switching folders commits nowhere', async ({ page }) => {
  await mockTransport(page, true, { aiNotice: 'claude-subscription' }, { assist: 'Claude Code', draftHold: true });
  await nextStepArea(page).locator('.go-main').click();
  await expect(nextStepArea(page).getByRole('button', { name: 'Stop' })).toBeVisible();
  await openSearch(page);
  const search = page.getByRole('combobox', { name: 'Search all folders' });
  await search.fill('Work\\web-app');
  await search.press('Enter');
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.at(-1))).toBe('work-main');
  // Leaving the folder stops the request; the held answer then arrives and is dropped.
  await expect.poll(() => calls(page)).toContainEqual(['cancel draft', 'number']);
  await page.waitForTimeout(500);
  expect((await calls(page)).filter(([kind]) => kind === 'commit')).toEqual([]);
  await expect(page.getByRole('dialog', { name: 'Commit changes' })).toBeHidden();
});

test('Settings › AI saves the writer and keeps a key out of the page and the settings', async ({ page }) => {
  await mockTransport(page, true, {}, { assist: 'Claude Code' });
  await page.evaluate(() => {
    const settings = window.__GETCONTEXT_TEST_AI_SETTINGS__!;
    const saved: string[] = [];
    (window as unknown as { savedKeys: string[] }).savedKeys = saved;
    settings.saveKey = async (credential) => { saved.push(credential); };
  });
  await page.getByRole('button', { name: 'Settings' }).first().click();
  const writer = page.getByLabel('Writer');
  await expect(writer).toHaveValue('claude-subscription');
  await writer.selectOption('codex-chatgpt');
  await expect.poll(() => page.evaluate(() => window.mock.preferences.aiDraftRoute)).toBe('codex-chatgpt');
  await writer.selectOption('opencode');
  // The model decides billing, so nothing changes until one is chosen.
  await expect(page.locator('.ai-where')).toHaveCount(1); // the reviewer's only
  expect(await page.evaluate(() => window.mock.preferences.aiDraftRoute)).toBe('codex-chatgpt');
  await page.getByLabel('OpenCode model').selectOption('opencode-go/deepseek-v4.1-flash');
  await expect.poll(() => page.evaluate(() => window.mock.preferences.aiDraftRoute)).toBe('opencode:opencode-go/deepseek-v4.1-flash');
  await expect(page.getByLabel('OpenCode model')).toHaveValue('opencode-go/deepseek-v4.1-flash');

  const key = page.getByLabel('DeepSeek API key');
  await expect(key).toBeHidden();
  await page.locator('.key-settings summary').click();
  await key.fill('sk-test-never-shown-0001');
  await page.locator('.setting-row', { has: key }).getByRole('button', { name: 'Save' }).click();
  await expect(key).toHaveValue('');
  expect(await page.evaluate(() => (window as unknown as { savedKeys: string[] }).savedKeys)).toEqual(['deepSeek']);
  expect(JSON.stringify(await page.evaluate(() => window.mock.preferences))).not.toContain('sk-test');
  await expect(page.locator('.settings-page')).not.toContainText('sk-test');
});

test('without a proven agent CLI the commit button says so and opens the manual form', async ({ page }) => {
  await mockTransport(page, true);
  const area = nextStepArea(page);
  await expect(area.locator('.go-main svg')).toHaveCount(0);
  await area.getByRole('button', { name: 'Commit options', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'Other ways to do this' })).toContainText('Claude Code isn’t installed');
});

test('with Claude Code available, Write the message myself commits without drafting', async ({ page }) => {
  await mockTransport(page, true, {}, { assist: 'Claude Code' });
  await nextStepArea(page).getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Write the message myself…' }).click();
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await commit.getByLabel('Summary').fill('Write this message by hand');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click();
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Write this message by hand');
  expect(await calls(page)).not.toContainEqual(['draft commit']);
});

test('the next step walks commit, then open pull request, then its status', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, { theme: 'light' }, { unreadCommit: true, gh: 'ready' });
  const area = nextStepArea(page);
  const main = area.locator('.go-main');
  // Opening the checkout read its pull request through gh, once.
  await expect.poll(() => calls(page)).toEqual([['read', 't3/nav-polish']]);
  await expect(main).toHaveText('Commit 1 file');
  // Commit and push is one click from the menu.
  await area.getByRole('button', { name: 'Commit options', exact: true }).click();
  const menu = page.getByRole('dialog', { name: 'Other ways to do this' });
  await expect(menu.getByRole('button')).toHaveText(['Choose which files to commit…', 'Write the message myself…', 'Commit and push', 'Set changes aside…', 'Discard changes…']);
  await expect(menu.getByRole('button', { name: 'Choose which files to commit…' })).toBeFocused();
  await page.keyboard.press('Enter');
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await expect(commit.locator('details.file-options')).toHaveAttribute('open', '');
  await commit.getByLabel('Summary').fill('Polish the navigation');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click();

  // Committed, not pushed, on its own branch: open a pull request, saying what is not reviewed.
  await expect(main).toHaveText('Open pull request');
  await expect(area.locator('.status.warn')).toHaveText('2 files not reviewed');
  await area.getByRole('button', { name: 'Other ways to do this' }).click();
  await expect(menu.getByRole('button')).toHaveText(['Publish only', 'Open as draft', 'Write the title and description myself…', 'Update from main', 'Merge into main…']);
  await page.keyboard.press('Escape');
  await main.click();
  const form = page.getByRole('dialog', { name: 'Open a pull request on main' });
  await form.getByLabel('Title').fill('Navigation polish');
  await form.getByLabel('Description').fill('A calmer header.');
  await form.getByRole('button', { name: 'Open pull request' }).click();
  await page.getByRole('button', { name: 'Publish branch' }).click();
  const opened = page.getByRole('region', { name: 'Pull request' });
  await expect(opened).toContainText('Opened PR #42 “Navigation polish”.');
  // One message is enough: the commit it is about has nothing left to do.
  await expect(page.getByRole('region', { name: 'Last commit' })).toHaveCount(0);
  expect((await calls(page)).filter((call) => call[0] !== 'read' && call[0] !== 'commit'))
    .toEqual([['push', 't3/nav-polish', 'c'.repeat(39) + '7'], ['create', 'main', 'Navigation polish', 'A calmer header.']]);

  // From then on the page bar shows its number and checks, and Open on GitHub.
  await expect(area.locator('.pr-status')).toHaveText('PR #42 · Checks running');
  await expect(main).toHaveCount(0);
  await page.mouse.move(1, 1);
  await page.screenshot({ path: info.outputPath('pull-request-light.png') });
  await opened.getByRole('button', { name: 'Edit title and description' }).click();
  const edit = page.getByRole('dialog', { name: 'Edit the pull request' });
  await expect(edit.getByLabel('Description')).toHaveValue('A calmer header.');
  await edit.getByLabel('Title').fill('Calmer navigation');
  await edit.getByRole('button', { name: 'Save' }).click();
  await expect(opened).toContainText('Updated PR #42 “Calmer navigation”.');
  await area.getByRole('button', { name: 'Open on GitHub' }).click();
  expect((await calls(page)).filter((call) => call[0] !== 'read').slice(-2))
    .toEqual([['edit', 42, 'Calmer navigation', 'A calmer header.'], ['open', 42]]);
});

test('the next step resets Skip wait on another save, a checkout switch or a commit', async ({ page }, info) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { unreadCommit: true });
  const area = nextStepArea(page);
  await expect(area.locator('.go-main')).toHaveText('Commit 1 file');
  await page.evaluate(() => window.mock.write());
  await expect(area.locator('.status.writing')).toHaveText('Files changed just now');
  await expect(area.locator('.go-main')).toHaveCount(0);
  // The Recent work row says so, and the branch menu will not switch this folder.
  await expect(page.getByRole('button', { name: /^nav-polish/ }).locator('.when')).toHaveText('just changed');
  await page.locator('.checkout-trigger').click();
  await expect(page.getByRole('dialog', { name: 'Switch folder' })).toContainText('Files changed just now');
  await page.keyboard.press('Escape');
  await page.mouse.move(1, 1);
  await page.screenshot({ path: info.outputPath('settle-gate-dark.png') });
  const skip = area.getByRole('button', { name: 'Skip wait' });
  await skip.click();
  await expect(area.locator('.go-main')).toBeVisible();
  await page.evaluate(() => window.mock.write());
  await skip.click();
  await page.locator('.side .group').first().click();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('main');
  await page.keyboard.press('Control+Shift+l');
  await skip.click();
  expect(await calls(page)).toEqual([]);
  // The saves are not on the page yet, so nothing commits them unseen.
  await expect(area.locator('.go-main')).toHaveText('Show new changes');
  await area.locator('.go-main').click();
  await expect(area.locator('.go-main')).toHaveText('Commit 1 file');
  await area.locator('.go-main').click();
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await commit.getByLabel('Summary').fill('Commit while writing');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click();
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Commit while writing');
  // Once: new writing after the commit holds the next commit again.
  await page.evaluate((files) => window.mock.updateStatus(files), [firstFile]);
  await page.evaluate(() => window.mock.write());
  await page.locator('.refresh-button').click();
  await expect(area.locator('.status.writing')).toHaveText('Files changed just now');
});

test('the manual pull request form can generate both fields without publishing', async ({ page }) => {
  await mockTransport(page, true, {}, { gh: 'ready', committed: true, assist: 'Claude Code' });
  const area = nextStepArea(page);
  await area.getByRole('button', { name: 'Other ways to do this' }).click();
  await page.getByRole('button', { name: 'Write the title and description myself…' }).click();
  const form = page.getByRole('dialog', { name: /^Open a pull request/ });
  await form.getByRole('button', { name: 'Generate title and description' }).click();
  await page.getByRole('dialog', { name: 'Claude Code writes it' }).getByRole('button', { name: 'Continue' }).click();
  await expect(form.getByLabel('Title')).toHaveValue('Navigation polish');
  await expect(form.getByLabel('Description')).toHaveValue('A calmer header.');
  expect((await calls(page)).filter(([action]) => action !== 'read')).toEqual([['draft pull request']]);
});

test('a rejected automatic pull request draft opens the manual form', async ({ page }) => {
  await mockTransport(page, true, { aiNotice: 'claude-subscription' }, { gh: 'ready', committed: true, assist: 'Claude Code' });
  await page.evaluate(() => {
    window.__GETCONTEXT_TEST_NEXT__!.draftPullRequest = async () => { throw new Error('This folder changed.'); };
  });
  await nextStepArea(page).getByRole('button', { name: 'Open pull request', exact: true }).click();
  // The question about the upstream comes before the draft, so a "no" loses no text.
  await page.getByRole('button', { name: 'Publish branch' }).click();
  const form = page.getByRole('dialog', { name: /^Open a pull request/ });
  await expect(form).toBeVisible({ timeout: 2500 });
  await expect(form).toContainText('This folder changed.');
});

test('without gh the next step after a commit is Publish, and its menu says how to enable pull requests', async ({ page }) => {
  await mockTransport(page, true, {}, { gh: 'missing', committed: true });
  const area = nextStepArea(page);
  const main = area.locator('.go-main');
  await expect(main).toHaveText('Publish branch');
  await area.getByRole('button', { name: 'About pull requests' }).click();
  await expect(page.getByRole('dialog', { name: 'Other ways to do this' })).toContainText('install GitHub CLI and run “gh auth login” once');
  await page.keyboard.press('Escape');
  // The toolbar does not repeat the push.
  await expect(page.locator('.toolbar-actions').getByRole('button', { name: /Push/ })).toHaveCount(0);
  await main.click();
  const publish = page.getByRole('dialog', { name: /^Publish .*\?$/ });
  await expect(publish).toContainText('Git settings');
  await publish.getByRole('button', { name: 'Cancel', exact: true }).click();
  expect((await calls(page)).filter(([action]) => action === 'push')).toEqual([]);
  await main.click();
  await publish.getByRole('button', { name: 'Publish branch' }).click();
  await expect.poll(() => calls(page)).toContainEqual(['push', 't3/nav-polish', '42']);
  await expect(main).toHaveCount(0);
});

for (const assist of [undefined, 'Claude Code']) {
  test(`Commit and push publishes the new commit with ${assist ?? 'a manual message'}`, async ({ page }) => {
    await mockTransport(page, true, { aiNotice: 'claude-subscription' }, { gh: 'missing', assist });
    await nextStepArea(page).getByRole('button', { name: 'Commit options', exact: true }).click();
    await page.getByRole('button', { name: 'Commit and push', exact: true }).click();
    if (!assist) {
      const commit = page.getByRole('dialog', { name: 'Commit changes' });
      await commit.getByLabel('Summary').fill('Publish the reviewed changes');
      await commit.getByRole('button', { name: 'Commit and push', exact: true }).click();
    }
    await page.getByRole('button', { name: 'Publish branch' }).click();
    await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Pushed.');
    await expect.poll(() => calls(page)).toContainEqual(['push', 't3/nav-polish', 'c'.repeat(39) + '7']);
  });
}

// ── Notes on lines, handed to the agent (redesign step 4) ──

/** Screenshots for the hand-off report live outside test-results, which Playwright clears. */
const shot = (info: { outputPath: (name: string) => string }, name: string) =>
  process.env.GETCONTEXT_SHOTS ? `${process.env.GETCONTEXT_SHOTS}/${name}` : info.outputPath(name);

test('Cleanup opens directly from the sidebar, rail and command palette without applying changes', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await cleanupTransport(page);
  await mockTransport(page, true, { theme: 'dark' }, reviewOptions);
  await page.evaluate(() => window.mock.finish());
  const entry = page.getByRole('button', { name: 'Cleanup', exact: true });
  const pane = page.getByRole('region', { name: 'Free up space' });
  const back = pane.getByRole('button', { name: 'Back' });
  await expect(page.locator('.work[aria-current]')).toBeVisible();
  await expect(page.locator('.viewport:not(.waiting)')).toHaveCount(3);
  await expect(page.locator('.side-foot')).toContainText('Cleanup');
  await page.screenshot({ path: shot(info, 'workspace-cleanup.png') });
  await entry.press('Enter');
  await expect(pane.getByRole('heading', { name: 'Free up space' })).toBeFocused();
  await expect(entry).toHaveAttribute('aria-current', 'page');
  await expect(pane.getByText(/Scan complete/)).toBeVisible();
  const group = pane.getByRole('checkbox', { name: 'Select all · Compress build files' });
  await expect(group).not.toBeChecked();
  await group.check();
  await entry.click();
  await expect(group).toBeChecked();
  await page.setViewportSize({ width: 500, height: 640 });
  await expect(page.locator('.rail')).toContainText('Cleanup');
  await expect(entry).toHaveAttribute('aria-current', 'page');
  expect(await entry.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await back.click();
  await expect(entry).toBeFocused();
  await expect(page.getByRole('tab', { name: /^Review/ })).toBeVisible();
  await entry.click();
  await expect(group).not.toBeChecked();
  await back.click();
  await page.keyboard.press('Control+k');
  const search = page.getByRole('searchbox', { name: 'Search commands' });
  await search.fill('cleanup');
  await search.press('Enter');
  await expect(pane.getByText(/Scan complete/)).toBeVisible();
  await back.click();
  await expect(entry).toBeFocused();
  expect(await page.evaluate(() => window.mock.calls)).toEqual([]);
});

async function openCleanup(page: Page, theme: string, hold: Parameters<typeof cleanupTransport>[1] = false) {
  await cleanupTransport(page, hold);
  await mockTransport(page, true, { theme });
  await page.evaluate(() => window.mock.finish());
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click();
  await page.getByRole('button', { name: 'Free up space' }).click();
  await expect(page.getByRole('heading', { name: 'Free up space' })).toBeVisible();
}

test('cleanup reviews the exact batch, retains filtered selections and stops on a stale item', async ({ page }, info) => {
  await page.setViewportSize({ width: 1260, height: 860 });
  await openCleanup(page, 'dark');
  const pane = page.getByRole('region', { name: 'Free up space' });
  await expect(pane.getByText('Scan complete', { exact: false })).toBeVisible();
  await expect(pane.locator('input:checked')).toHaveCount(0);
  await page.screenshot({ path: shot(info, 'cleanup-dark.png') });
  const group = pane.getByRole('region', { name: 'Delete local branches' });
  const all = group.getByRole('checkbox', { name: /^Select all/ });
  await all.check();
  await expect(group.locator('input:checked')).toHaveCount(3);
  const search = pane.getByRole('searchbox');
  await search.fill('claude');
  await expect(pane.getByRole('button', { name: 'Show selected (1 hidden)' })).toBeVisible();
  const review = pane.getByRole('button', { name: 'Review 2 selected' });
  await review.click();
  const modal = page.getByRole('dialog', { name: 'Review cleanup' });
  await expect(modal.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await expect(modal).toContainText('t3/remove-alert');
  await expect(modal).toContainText('claude/update-colors');
  await page.screenshot({ path: shot(info, 'cleanup-confirm.png') });
  await page.keyboard.press('Escape');
  await expect(modal).not.toBeVisible();
  expect(await page.evaluate(() => window.mock.calls)).toEqual([['prepare', 'branch0', 'branch1'], ['dismiss', 'reviewed']]);
  await review.click();
  await modal.getByRole('button', { name: 'Delete 2 local branches' }).click();
  await expect(page.getByRole('heading', { name: 'Cleanup stopped' })).toBeVisible();
  await expect(page.getByRole('dialog')).toContainText('This folder changed.');
  await page.getByRole('button', { name: 'Done and rescan' }).click();
  await pane.getByRole('button', { name: 'Cleanup history' }).click();
  await page.getByRole('button', { name: 'Restore branch' }).click();
  await expect(page.getByRole('dialog')).toContainText('t3/remove-alert');
  await page.getByRole('button', { name: 'Recreate branch' }).click();
  await expect(page.getByRole('dialog')).toContainText('Branch restored');
  expect((await page.evaluate(() => window.mock.calls)).slice(-2)).toEqual([['apply', 'reviewed'], ['restore', 'branch0']]);
});

test('cleanup distinguishes likely tools, unmatched folders and explicit thread lookup', async ({ page }, info) => {
  await openCleanup(page, 'light');
  const pane = page.getByRole('region', { name: 'Free up space' });
  await expect(pane.getByRole('searchbox')).toBeVisible();
  await page.screenshot({ path: shot(info, 'cleanup-light.png') });
  await pane.getByText('Unmatched folders', { exact: false }).click();
  await expect(pane.getByText('old-worktree', { exact: true })).toBeVisible();
  await expect(pane.getByRole('checkbox', { name: /old-worktree/ })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Scan locations' }).click();
  await pane.getByRole('checkbox', { name: /Look for Codex/ }).check();
  await pane.getByRole('searchbox').fill('abcd-1234');
  const build = pane.getByRole('region', { name: 'Compress build files' });
  const reason = build.getByText(/Ignored build files/);
  await expect(reason).toBeHidden();
  await build.getByText('Codex thread', { exact: true }).click();
  await expect(reason).toBeVisible();
  await expect(build.getByText('Thread ID', { exact: false })).toBeVisible();
  await page.setViewportSize({ width: 500, height: 660 });
  await page.screenshot({ path: shot(info, 'cleanup-narrow.png') });
  expect(await pane.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  expect(await page.evaluate(() => window.mock.calls)).toEqual([]);
});

test('cleanup keeps Select all for one item and scopes it to visible matches in each group', async ({ page }) => {
  await openCleanup(page, 'light');
  const pane = page.getByRole('region', { name: 'Free up space' });
  const selectAll = pane.getByRole('checkbox', { name: /^Select all/ });
  const builds = pane.getByRole('region', { name: 'Compress build files' });
  const buildAll = builds.getByRole('checkbox', { name: 'Select all · Compress build files' });
  const build = builds.getByRole('checkbox', { name: /node_modules/ });
  const announcement = pane.locator('[aria-live="polite"]').filter({ hasText: /\d+ selected/ });
  await expect(selectAll).toHaveCount(3);
  await expect(announcement).toHaveText('0 selected');
  await buildAll.focus();
  await page.keyboard.press('Space');
  await expect(build).toBeChecked();
  await expect(announcement).toHaveText('1 selected');
  await build.uncheck();
  await expect(buildAll).not.toBeChecked();

  const search = pane.getByRole('searchbox');
  await search.fill('claude');
  await expect(selectAll).toHaveCount(1);
  await expect(selectAll).toHaveAccessibleName('Select all · Delete local branches');
  await selectAll.check();
  await search.clear();
  const branchAll = pane.getByRole('region', { name: 'Delete local branches' }).getByRole('checkbox', { name: /^Select all/ });
  await expect(branchAll).toBeChecked({ indeterminate: true });
  await expect(pane.getByRole('checkbox', { name: /t3\/remove-alert/ })).not.toBeChecked();
  await buildAll.check();
  await pane.getByRole('button', { name: 'Show selected' }).click();
  await expect(branchAll).toBeChecked();
  await branchAll.click();
  await expect(buildAll).toBeChecked();
  await expect(announcement).toHaveText('1 selected');
  await buildAll.uncheck();
  await expect(announcement).toHaveText('0 selected');
  await search.fill('old-worktree');
  await expect(pane.getByText('No matching cleanup actions')).toBeVisible();
  await expect(selectAll).toHaveCount(0);
  expect(await page.evaluate(() => window.mock.calls)).toEqual([]);
});

test('cleanup waits for active reads and resumes unfinished Recent work without reporting failures', async ({ page }) => {
  await cleanupTransport(page);
  await mockTransport(page, true, {}, { holdWork: true, interruptRead: true });
  await page.evaluate(() => window.mock.finish());
  const workReads = () => page.evaluate(() => window.mock.workReads);
  await expect.poll(workReads).toHaveLength(1);
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.length)).toBe(2);
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click();
  await page.getByRole('button', { name: 'Free up space' }).click();
  const pane = page.getByRole('region', { name: 'Free up space' });
  await expect(pane.getByText(/Finishing current Git checks/)).toBeVisible();
  await expect(page.getByText(/Recent work resumes/)).toBeVisible();
  await page.evaluate(() => window.mock.releaseWork());
  await expect(pane.getByText(/Finishing current Git checks/)).toBeVisible();
  await page.evaluate(() => window.mock.releaseStatus());
  await expect(pane.getByText(/Scan complete/)).toBeVisible();
  expect(await workReads()).toHaveLength(1);
  await pane.getByRole('button', { name: 'Back' }).click();
  await expect(page.getByRole('button', { name: 'Free up space' })).toBeFocused();
  await expect.poll(workReads).toHaveLength(2);
  const [original, resumed] = await workReads();
  expect(resumed).toEqual(original);
  await expect(page.getByText(/Partial results/)).toHaveCount(0);
});

test('cleanup keeps a draft in another checkout and resumes deferred status reads on return', async ({ page }) => {
  await cleanupTransport(page);
  await mockTransport(page, true, {}, { notes: true });
  await page.evaluate(() => window.mock.finish());
  await codeLine(page, 'src/layout.ts', 2).click();
  const field = margin(page).getByRole('textbox');
  await field.fill('This note should stay in the editor.');
  await page.locator('.side .group').click();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('main');
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click();
  await page.getByRole('button', { name: 'Free up space' }).click();
  const pane = page.getByRole('region', { name: 'Free up space' });
  const reads = () => page.evaluate(() => window.mock.statusReads.filter(id => id === 'main').length);
  await expect(pane.getByText(/Scan complete/)).toBeVisible();
  const before = await reads();
  await page.evaluate(() => window.mock.invalidate(['main']));
  await pane.getByRole('searchbox').fill('feature/navigation');
  await expect(pane.getByText('This worktree has pending feedback.')).toBeVisible();
  await expect(pane.getByRole('checkbox', { name: /^Select all/ })).toHaveCount(0);
  expect(await reads()).toBe(before);
  await pane.getByRole('button', { name: 'Back' }).click();
  await expect.poll(reads).toBe(before + 1);
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await page.keyboard.press('Control+Shift+l');
  await expect(field).toHaveValue('This note should stay in the editor.');
});

test('cleanup reports the untouched worktree when the first folder fails', async ({ page }) => {
  await openCleanup(page, 'dark', 'locked');
  await page.getByRole('button', { name: 'Review all folders (2)' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'Compress files and remove worktrees' }).click();
  await expect(dialog.getByRole('status')).toHaveText('0 of 2 completed · 1 skipped');
  await expect(dialog.getByText('A build file is in use.')).toBeVisible();
  await expect(dialog.getByText('Skipped', { exact: true })).toBeVisible();
});

test('cleanup keeps mixed consequences visible and respects a compression-only confirmation', async ({ page }) => {
  await openCleanup(page, 'dark');
  const pane = page.getByRole('region', { name: 'Free up space' });
  const group = (name: string) => pane.getByRole('region', { name }).getByRole('checkbox', { name: /^Select all/ });
  await group('Remove worktrees').check();
  await group('Compress build files').check();
  await group('Delete local branches').check();
  await pane.getByRole('button', { name: 'Review 4 selected' }).click();
  const modal = page.getByRole('dialog', { name: 'Review cleanup' });
  await expect(modal).toContainText('Compress build files (1) · Delete local branches (2) · Remove worktrees (1)');
  await expect(modal.getByRole('button', { name: 'Compress files, delete branches and remove worktrees' })).toBeVisible();
  await expect(modal).toContainText('Savings aren’t guaranteed');
  await expect(modal).toContainText('permanently removed');
  await modal.getByRole('button', { name: 'Cancel' }).click();
  await group('Remove worktrees').uncheck();
  await group('Delete local branches').uncheck();
  await pane.getByRole('button', { name: 'Review 1 selected' }).click();
  await expect(modal).not.toContainText('permanently removed');
  await expect(modal).toContainText('421 files');
  await modal.getByRole('button', { name: 'Compress files' }).click();
  await expect(page.getByRole('dialog')).toContainText('1 of 1 completed');
});

test('cleanup quick review is scoped to matches, can be edited and never applies on cancel', async ({ page }, info) => {
  await openCleanup(page, 'dark');
  const pane = page.getByRole('region', { name: 'Free up space' });
  const dialog = page.getByRole('dialog', { name: 'Review cleanup' });
  const shortcut = pane.getByRole('button', { name: 'Review 2 local branches' });
  await shortcut.focus();
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await expect(dialog).toContainText('t3/remove-alert');
  await expect(dialog).not.toContainText('node_modules');
  await page.keyboard.press('Escape');
  await expect(shortcut).toBeFocused();
  await expect(pane.locator('input:checked')).toHaveCount(0);
  const search = pane.getByRole('searchbox');
  await search.fill('claude');
  await pane.getByRole('button', { name: 'Review 1 matching local branch' }).click();
  await expect(dialog).toContainText('claude/update-colors');
  await expect(dialog).not.toContainText('t3/remove-alert');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await search.fill('');
  await pane.getByRole('button', { name: 'Review all folders (2)' }).click();
  await expect(dialog).toContainText('421 files');
  await expect(dialog).toContainText('feature/navigation');
  await expect(dialog).not.toContainText('old-worktree');
  await expect(dialog).not.toContainText('Delete local branches');
  await expect(dialog).not.toContainText('reflog');
  await expect(dialog).not.toContainText('Review this folder in the original tool');
  await page.screenshot({ path: shot(info, 'cleanup-all.png') });
  await page.setViewportSize({ width: 500, height: 580 });
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  const details = dialog.getByRole('region', { name: 'Cleanup details' });
  await details.focus();
  await page.keyboard.press('End');
  await expect.poll(() => details.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await expect(dialog.getByText(/bypass the Recycle Bin/)).toBeInViewport();
  await dialog.getByRole('button', { name: 'Edit selection' }).click();
  await expect(search).toBeFocused();
  await expect(pane.getByRole('button', { name: 'Review 2 selected' })).toBeVisible();
  await search.fill('codex');
  await expect(pane.getByRole('button', { name: 'Show selected (1 hidden)' })).toBeVisible();
  await expect(pane.getByRole('group', { name: 'Review matching items' })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Clear', exact: true }).click();
  await pane.getByRole('button', { name: 'Review 1 matching build folder' }).click();
  await expect(dialog).not.toContainText('Recycle Bin');
  await expect(dialog.getByRole('button', { name: 'Compress files' })).toBeVisible();
  await page.keyboard.press('Escape');
  const calls = await page.evaluate(() => window.mock.calls);
  expect(calls.filter(([kind]) => kind === 'prepare')).toEqual([
    ['prepare', 'branch0', 'branch1'], ['prepare', 'branch1'],
    ['prepare', 'c', 'a'], ['prepare', 'c'],
  ]);
  expect(calls.some(([kind]) => kind === 'apply')).toBe(false);
});

test('cleanup drive scope is the target folder, even when the owning repository is on another drive', async ({ page }) => {
  await openCleanup(page, 'light');
  const pane = page.getByRole('region', { name: 'Free up space' });
  const drives = pane.getByRole('combobox', { name: 'Filter by target drive' });
  await drives.selectOption('D:');
  await expect(pane.getByRole('meter')).toHaveCount(1);
  await expect(pane.getByText(/eligible for review/)).toContainText('17.4 MiB');
  await pane.getByRole('checkbox', { name: /feature\/navigation/ }).check();
  await drives.selectOption('C:');
  await expect(pane.locator('input:checked')).toHaveCount(0);
  await expect(pane.getByText(/eligible for review/)).toContainText('1.7 GiB');
  await expect(pane.getByRole('region', { name: 'Remove worktrees' })).toHaveCount(0);
  await drives.selectOption('');
  await pane.getByRole('searchbox').fill('C:\\');
  await expect(pane.getByRole('region', { name: 'Remove worktrees' })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Review 1 matching build folder' }).click();
  await expect(page.getByRole('dialog')).not.toContainText('D:\\');
  await page.keyboard.press('Escape');
  expect(await page.evaluate(() => window.mock.calls)).toEqual([['prepare', 'c'], ['dismiss', 'reviewed']]);
});

test('cleanup shows every selected result beyond the visible list without widening the selection', async ({ page }) => {
  await openCleanup(page, 'dark', 'many');
  const pane = page.getByRole('region', { name: 'Free up space' });
  const group = pane.getByRole('region', { name: 'Delete local branches' });
  await expect(group.getByText('Select all 12', { exact: true })).toBeVisible();
  await group.getByRole('checkbox', { name: /^Select all/ }).check();
  await pane.getByRole('searchbox').fill('claude');
  await pane.getByRole('button', { name: 'Show selected (11 hidden)' }).click();
  await expect(group.getByRole('checkbox', { name: /topic\/last-9/ })).toBeVisible();
  await expect(group.getByRole('checkbox')).toHaveCount(13);
  await expect(pane.getByRole('region', { name: 'Remove worktrees' })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Show all results' }).click();
  await expect(pane.getByRole('button', { name: 'Review 12 selected' })).toBeVisible();
  expect(await page.evaluate(() => window.mock.calls)).toEqual([]);
});

test('cleanup can finish after folders without publishing unfinished branches', async ({ page }) => {
  await openCleanup(page, 'dark', 'branches');
  const pane = page.getByRole('region', { name: 'Free up space' });
  await pane.getByRole('button', { name: 'Skip remaining branches' }).click();
  await expect(pane.getByText(/Scan finished with gaps/)).toBeVisible();
  await expect(pane.getByRole('region', { name: 'Delete local branches' })).toHaveCount(0);
  await pane.getByRole('button', { name: 'Review all folders (2)' }).click();
  await expect(page.getByRole('dialog')).not.toContainText('Delete local branches');
  await page.keyboard.press('Escape');
  expect(await page.evaluate(() => window.mock.calls)).toEqual([['prepare', 'c', 'a'], ['dismiss', 'reviewed']]);
});

test('cleanup reports a discovery gap even when the native scan completes', async ({ page }) => {
  await cleanupTransport(page);
  await mockTransport(page, true, {}, { discoveryGap: true });
  await page.evaluate(() => window.mock.finish());
  await page.getByRole('button', { name: 'Settings', exact: true }).first().click();
  await page.getByRole('button', { name: 'Free up space' }).click();
  const pane = page.getByRole('region', { name: 'Free up space' });
  await expect(pane.getByText(/Scan finished with gaps/)).toBeVisible();
  await pane.getByText(/1 check skipped/).click();
  await expect(pane.getByText(/The scan did not finish/)).toContainText(root.path);
});

test('cleanup cancellation leaves partial results read only', async ({ page }) => {
  await openCleanup(page, 'dark', true);
  const pane = page.getByRole('region', { name: 'Free up space' });
  await pane.getByRole('button', { name: 'Stop scan' }).click();
  await expect(pane.getByText('Scan stopped.', { exact: false })).toBeVisible();
  await expect(pane.getByRole('checkbox', { name: /feature\/navigation/ })).toBeDisabled();
  await expect(pane.getByRole('checkbox', { name: /^Select all/ })).toHaveCount(0);
  await expect(pane.getByRole('group', { name: 'Review eligible items' })).toHaveCount(0);
  expect(await page.evaluate(() => window.mock.calls)).toEqual([]);
});


/** A line of a file's diff, inside Pierre's shadow root. */
const codeLine = (page: Page, path: string, line: number, type = 'change-addition') =>
  page.locator(`[data-wrap$="${path}"] [data-line="${line}"][data-line-type="${type}"]`);
const margin = (page: Page) => page.getByRole('complementary', { name: /^Notes for / });

async function addNote(page: Page, path: string, line: number, text: string) {
  await codeLine(page, path, line).click();
  const field = margin(page).getByRole('textbox', { name: new RegExp(`^Note for .* on ${path.replace(/^.*\//, '').replace('.', '\\.')}:${line}$`) });
  await expect(field).toBeFocused();
  await field.fill(text);
  await field.press('Enter');
  await expect(field).toHaveCount(0);
}

test.describe('Touch review', () => {
  test.use({ hasTouch: true });
  test('the line hint stays available without hover', async ({ page }) => {
    await page.setViewportSize({ width: 500, height: 580 });
    await mockTransport(page, true, {}, { notes: true, unreadCommit: true });
    await expect(page.locator('.note-tip')).toBeVisible();
    await codeLine(page, 'src/layout.ts', 2).tap();
    await expect(margin(page).getByRole('textbox')).toBeInViewport();
  });
});

test('notes on two files survive switching away and back, preview as the prompt and are cleared when sent', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, {}, { notes: true, unreadCommit: true });
  const side = margin(page);
  await page.evaluate(() => window.mock.finish());
  await expect(page.locator('.work[aria-current]')).toBeVisible();
  const line = codeLine(page, 'src/layout.ts', 2);
  await line.hover();
  await expect(page.locator('.note-tip')).toBeHidden();
  await expect(line).toHaveCSS('cursor', 'pointer');
  await expect.poll(() => line.evaluate(el => getComputedStyle(el, '::after').content)).toContain('Add note');
  await page.screenshot({ path: shot(info, 'line-hover.png') });
  const guide = page.locator('.file-chip');
  const start = await guide.boundingBox();

  await addNote(page, 'src/layout.ts', 2, 'Name this after what it lays out.');
  await addNote(page, 'src/nav.ts', 3, 'Return the label from a shared helper.');
  await expect(side.locator('.margin-head')).toContainText('2 notes');
  expect(await guide.boundingBox()).toEqual(start);
  // Each line is tinted and labelled; its card sits beside it.
  await expect(codeLine(page, 'src/layout.ts', 2)).toHaveAttribute('data-getcontext-note', 'note');
  await expect(codeLine(page, 'src/nav.ts', 3)).toHaveAttribute('data-getcontext-note', 'note');
  const card = side.getByRole('group', { name: 'Your note on layout.ts:2' });
  // The margin lays cards out on the animation frame after the diff renders.
  await expect.poll(async () => {
    const lineBox = await codeLine(page, 'src/layout.ts', 2).boundingBox();
    const cardBox = await card.boundingBox();
    return cardBox && lineBox ? Math.abs(cardBox.y - lineBox.y) : Infinity;
  }).toBeLessThan(10);
  const send = side.getByRole('button', { name: 'Copy 2 notes, open T3 Code' });
  await expect(send).toBeVisible();
  await expect(side.locator('.send p')).toContainText('Paste into T3 Code’s chat.');
  // The store holds the file, line, side and note: no code.
  expect(await page.evaluate(() => window.mock.stored)).toEqual([
    { checkoutId: 'agent', id: 1, path: 'src/layout.ts', side: 'additions', line: 2, text: 'Name this after what it lays out.' },
    { checkoutId: 'agent', id: 2, path: 'src/nav.ts', side: 'additions', line: 3, text: 'Return the label from a shared helper.' },
  ]);
  await expect(page.getByRole('complementary', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ })).toBeVisible();
  await page.mouse.move(1, 1);
  await page.screenshot({ path: shot(info, 'notes-dark.png') });

  // Notes belong to the checkout: away to the main folder and back.
  const work = page.getByRole('complementary', { name: 'Recent work' });
  await work.getByRole('button', { name: /^web-app in Projects/ }).click();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('main');
  await work.getByRole('button', { name: /^nav-polish/ }).click();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('t3/nav-polish');
  await expect(margin(page).locator('.margin-head')).toContainText('2 notes');
  await expect(codeLine(page, 'src/layout.ts', 2)).toHaveAttribute('data-getcontext-note', 'note');

  const expected = [
    'Review notes for web-app, t3/nav-polish, in C:\\Agents\\web-app\\agent:',
    '',
    'src/layout.ts:2',
    '    const label = \'layout\';',
    'Name this after what it lays out.',
    '',
    'src/nav.ts:3',
    '    return label;',
    'Return the label from a shared helper.',
  ].join('\n');
  await margin(page).getByRole('button', { name: 'Preview prompt' }).click();
  const dialog = page.getByRole('dialog', { name: 'Prompt to copy for T3 Code' });
  await expect(dialog.locator('pre')).toHaveText(expected);
  const readsBeforeCopy = await page.evaluate(() => window.mock.patchReads);
  await page.screenshot({ path: shot(info, 'prompt-dark.png') });
  await dialog.getByRole('button', { name: 'Copy 2 notes, open T3 Code' }).click();

  await expect.poll(() => page.evaluate(() => window.mock.clipboard)).toBe(expected);
  expect(await page.evaluate(() => window.mock.patchReads)).toBe(readsBeforeCopy);
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('2 notes copied. Paste into T3 Code’s chat.');
  await expect(side).toBeHidden();
  await expect(codeLine(page, 'src/layout.ts', 2)).not.toHaveAttribute('data-getcontext-note');
  expect(await page.evaluate(() => window.mock.stored)).toEqual([]);
  // T3 Code opens at the folder (verified 2026-12-10); the message is pasted.
  expect(await page.evaluate(() => window.mock.opens)).toEqual([['agent', 't3_code']]);
});

test('a note can be removed, Escape lets one go, and plain Open in keeps the notes', async ({ page }) => {
  await mockTransport(page, true, {}, { notes: true });
  await addNote(page, 'src/layout.ts', 3, 'Inline this.');
  const side = margin(page);
  await expect(side.getByRole('group', { name: 'Your note on layout.ts:3' })).toContainText('Inline this.');

  await page.getByRole('button', { name: 'Open in' }).click();
  await page.getByRole('button', { name: 'Cursor' }).click();
  await expect(page.locator('.notice:not(.clone-notice)')).toHaveCount(0);
  expect(await page.evaluate(() => window.mock.opens)).toEqual([['agent', 'cursor']]);

  await side.getByRole('button', { name: 'Remove the note on layout.ts:3' }).click();
  await expect(side.getByRole('group', { name: /^Your note/ })).toHaveCount(0);
  await expect(codeLine(page, 'src/layout.ts', 3)).not.toHaveAttribute('data-getcontext-note');
  expect(await page.evaluate(() => window.mock.stored)).toEqual([]);

  // An empty note is not added; Escape lets the line go.
  await codeLine(page, 'src/layout.ts', 2).click();
  const field = side.getByRole('textbox');
  await expect(codeLine(page, 'src/layout.ts', 2)).toHaveAttribute('data-getcontext-note', 'picked');
  await field.press('Enter');
  await expect(side).toContainText('Type the note first.');
  await field.press('Escape');
  await expect(field).toHaveCount(0);
  await expect(codeLine(page, 'src/layout.ts', 2)).not.toHaveAttribute('data-getcontext-note');
  // A second click on the same line lets it go too.
  await codeLine(page, 'src/layout.ts', 2).click();
  await expect(side.getByRole('textbox')).toBeVisible();
  await codeLine(page, 'src/layout.ts', 2).click();
  await expect(side.getByRole('textbox')).toHaveCount(0);
});

test('keyboard: Tab reaches the code lines, arrows move between them and Enter starts a note', async ({ page }) => {
  await mockTransport(page, true, {}, { notes: true });
  const wrap = page.locator('[data-wrap$="src/layout.ts"]');
  await expect(wrap.locator('.viewport:not(.waiting)')).toBeVisible();
  await wrap.getByRole('button', { name: 'Mark layout.ts reviewed' }).focus();
  await page.keyboard.press('Tab');
  const viewport = wrap.locator('.viewport');
  await expect(viewport).toBeFocused();
  // Context, then the removed line, then the added one.
  await page.keyboard.press('ArrowDown');
  await expect(wrap.getByRole('status').filter({ hasText: /^Line/ })).toHaveText('Line 1. export function layout() { Enter adds a note.');
  await page.keyboard.press('ArrowDown');
  await expect(wrap.getByRole('status').filter({ hasText: /^Line/ })).toHaveText("Line 2, removed. return 'before'; Enter adds a note.");
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await expect(wrap.getByRole('status').filter({ hasText: /^Line/ })).toHaveText("Line 2. const label = 'layout'; Enter adds a note.");
  await page.keyboard.press('Enter');
  const field = margin(page).getByRole('textbox', { name: 'Note for T3 Code on layout.ts:2' });
  await expect(field).toBeFocused();
  await page.keyboard.type('Keep the old return.');
  await page.keyboard.press('Enter');
  await expect(margin(page).getByRole('group', { name: 'Your note on layout.ts:2' })).toBeVisible();
  // The keyboard is back in the diff, on the same line.
  await expect(viewport).toBeFocused();
  // A removed line takes a note on the old file's numbering.
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Why was this removed?');
  await page.keyboard.press('Enter');
  await expect(margin(page).getByRole('group', { name: 'Your note on layout.ts:2' })).toHaveCount(2);
  expect((await page.evaluate(() => window.mock.stored)).map((row) => [row.side, row.line])).toEqual([['additions', 2], ['deletions', 2]]);
});

test('where the app can open the tool at the folder, the button copies and opens it', async ({ page }, info) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await mockTransport(page, true, { theme: 'light' }, { notes: true, tool: 'cursor' });
  // Below about 1240 px the margin narrows, and the page bar keeps its controls.
  await expect(margin(page)).toHaveCount(0);
  await expect(nextStepArea(page).locator('.go-main')).toBeVisible();
  await expect(page.locator('.file-chip')).toBeVisible();
  // The default 1200 px window leaves the page about 600 px: section subtitles still show.
  await expect(page.locator('.sec .sub').first()).toBeVisible();
  await addNote(page, 'src/layout.ts', 2, 'Use a constant.');
  expect((await margin(page).boundingBox())?.width).toBe(288);
  await page.evaluate(() => window.mock.finish());
  await page.mouse.move(1, 1);
  await expect(page.locator('.work[aria-current]')).toBeVisible();
  await expect(margin(page).locator('[data-card]').first()).toHaveCSS('opacity', '1');
  await page.screenshot({ path: shot(info, 'notes-1200-light.png') });
  const send = margin(page).getByRole('button', { name: 'Copy 1 note, open Cursor' });
  await expect(margin(page).locator('.send p')).toContainText('Paste into Cursor’s chat.');
  await send.click();
  await expect.poll(() => page.evaluate(() => window.mock.opens)).toEqual([['agent', 'cursor']]);
  expect(await page.evaluate(() => window.mock.clipboard)).toContain('src/layout.ts:2\n    const label = \'layout\';\nUse a constant.');
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('Paste into Cursor’s chat.');
});

test('Codex opens at the folder with the notes copied', async ({ page }) => {
  await mockTransport(page, true, {}, { notes: true, tool: 'codex' });
  await addNote(page, 'src/layout.ts', 2, 'Use a constant.');
  await margin(page).getByRole('button', { name: 'Copy 1 note, open Codex' }).click();
  await expect.poll(() => page.evaluate(() => window.mock.opens)).toEqual([['agent', 'codex']]);
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('Paste into Codex’s chat.');
});

test('a Claude worktree only copies: its link would open the main checkout', async ({ page }) => {
  await mockTransport(page, true, {}, { notes: true, tool: 'claude' });
  await addNote(page, 'src/layout.ts', 2, 'Use a constant.');
  await margin(page).getByRole('button', { name: 'Copy 1 note for Claude' }).click();
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('Paste into Claude’s chat');
  expect(await page.evaluate(() => window.mock.opens)).toEqual([]);
});

test('notes in light, with a card pushed down beside a neighbour', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, { theme: 'light' }, { notes: true, unreadCommit: true });
  await addNote(page, 'src/layout.ts', 2, 'Name this after what it lays out.');
  await addNote(page, 'src/layout.ts', 3, 'And return it directly.');
  const first = await margin(page).getByRole('group', { name: 'Your note on layout.ts:2' }).boundingBox();
  const second = await margin(page).getByRole('group', { name: 'Your note on layout.ts:3' }).boundingBox();
  expect((second?.y ?? 0)).toBeGreaterThanOrEqual((first?.y ?? 0) + (first?.height ?? 0));
  await codeLine(page, 'src/nav.ts', 2).click();
  await margin(page).getByRole('textbox').fill('Is the label translated?');
  await expect(page.getByRole('complementary', { name: 'Recent work' }).getByRole('button', { name: /^nav-polish/ })).toBeVisible();
  await page.mouse.move(1, 1);
  await expect(margin(page).locator('.send')).toContainText('Your draft won’t be copied');
  await expect(page.locator('.side .work .pending')).toHaveText('2 notes · Draft note');
  await page.screenshot({ path: shot(info, 'notes-light.png') });
  await margin(page).getByRole('button', { name: /Copy 2 notes/ }).click();
  await expect.poll(() => page.evaluate(() => window.mock.clipboard)).toContain('And return it directly.');
  expect(await page.evaluate(() => window.mock.clipboard)).not.toContain('Is the label translated?');
  await expect(margin(page).getByRole('textbox')).toHaveValue('Is the label translated?');
});

test('messages at the foot of the window stack instead of overlapping', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 760 });
  await mockTransport(page, true, {}, { gh: 'ready', notes: true });
  const area = nextStepArea(page);
  await area.locator('.go-main').click();
  const commit = page.getByRole('dialog', { name: 'Commit changes' });
  await commit.getByLabel('Summary').fill('Polish the navigation');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click();
  await area.locator('.go-main').click();
  const form = page.getByRole('dialog', { name: /^Open a pull request/ });
  await form.getByLabel('Title').fill('Navigation polish');
  await form.getByRole('button', { name: 'Open pull request' }).click();
  await page.getByRole('button', { name: 'Publish branch' }).click();
  // The agent goes on after the pull request, and that work is committed too.
  await expect(page.getByRole('region', { name: 'Pull request' })).toBeVisible();
  await page.evaluate(() => window.mock.updateStatus([{ path: 'src/header.ts', index: '?', worktree: '?', kind: 'untracked' }]));
  await page.locator('.refresh-button').click();
  await expect(area.locator('.go-main')).toHaveText('Commit 1 file');
  await area.locator('.go-main').click();
  await commit.getByLabel('Summary').fill('Add the header');
  await commit.getByRole('button', { name: /^Commit \d+ files?$/ }).click();
  await expect(commit).toHaveCount(0);
  // The commit, the pull request and a notice, all at once.
  await page.getByRole('button', { name: 'Open in' }).click();
  await page.getByRole('button', { name: /^Copy folder path/ }).click();
  const boxes = await Promise.all([
    page.getByRole('region', { name: 'Last commit' }),
    page.getByRole('region', { name: 'Pull request' }),
    page.locator('.notice:not(.clone-notice)').filter({ hasText: 'Folder path copied.' }),
  ].map(async (item) => { await expect(item).toBeVisible(); return (await item.boundingBox())!; }));
  for (let a = 0; a < boxes.length; a++) {
    for (let b = a + 1; b < boxes.length; b++) {
      const apart = boxes[a].y + boxes[a].height <= boxes[b].y || boxes[b].y + boxes[b].height <= boxes[a].y;
      expect(apart, `messages ${a} and ${b} overlap`).toBe(true);
    }
  }
  // None covers the notes margin's foot or the window's right edge.
  const right = Math.max(...boxes.map((box) => box.x + box.width));
  expect(right).toBeLessThan(1280 - 16);
});

const aiCalls = (page: Page) => page.evaluate(() => JSON.parse(JSON.stringify(window.mock.aiCalls)) as MockControls['aiCalls']);
const filesOnPage = (page: Page) => page.locator('.page [data-wrap]').evaluateAll((elements) =>
  elements.map((element) => (element as HTMLElement).dataset.wrap?.split('\0')[1]));
const reviewOptions = { notes: true, unreadCommit: true, extraFile: true, assist: 'Claude Code', ai: true } as const;

test('Ask Claude to review puts findings beside their lines; one kept as a note, one dismissed, nothing committed', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, {}, reviewOptions);
  await expect(page.getByRole('button', { name: 'Ask Claude', exact: true })).toBeVisible();
  const sidebar = page.getByRole('complementary', { name: 'Recent work' });
  await expect(sidebar.getByRole('button', { name: /^nav-polish/ })).toBeVisible();
  const countControls = () => page.evaluate(() => {
    const count = (selector: string) => [...document.querySelectorAll(selector)].filter((element) => {
      const rect = element.getBoundingClientRect();
      return getComputedStyle(element).opacity !== '0' && rect.width > 0 && rect.height > 0 && rect.top >= 0 && rect.bottom <= innerHeight;
    }).length;
    return {
      toolbar: count('.toolbar button:not(.window-controls button)'),
      sidebar: count('.side-head button, .side-foot button, .work-filters button, .rail button'),
      reviewBar: count('.page-bar button'),
      workRows: count('.side .work-list button'),
      fileHeaders: count('.file > button'),
      sectionToggles: count('.page-scroll .sec button, .page-scroll button.mech'),
    };
  });
  const open = await countControls();
  // Catch a future toolbar even when it sits outside the known bar selectors.
  const outsideContent = () => page.locator('.shell button:not(.page-scroll *, .work-list *, .window-controls *):visible').count();
  // One workspace-wide Cleanup shortcut beside Settings, never on a file or checkout.
  // One more since the branch name became its own button.
  expect(await outsideContent()).toBeLessThanOrEqual(14);
  await page.getByRole('button', { name: 'Hide sidebar' }).click();
  const collapsed = await countControls();
  expect(await outsideContent()).toBeLessThanOrEqual(12);
  console.log('Review control inventory', { open, collapsed });
  expect([open, collapsed].map(count => count.toolbar + count.sidebar + count.reviewBar)).toEqual([14, 12]);
  await page.getByRole('button', { name: /^Show recent work/ }).click();
  await page.getByRole('button', { name: 'Ask Claude', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Review changes/ })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('button', { name: /^Walk me through it/ })).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  // The first run names the tool and what it may read, once.
  const notice = page.getByRole('dialog', { name: 'Claude Code reads this' });
  await expect(notice).toContainText('can read other files in this folder, read-only, and sends what it reads to Anthropic');
  await notice.getByRole('button', { name: 'Continue' }).click();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.aiReviewNotice)).toBe('claude-subscription');

  // Claude got the three unread files in page order, with their patches; not the generated lockfile.
  await expect.poll(async () => (await aiCalls(page)).length).toBe(1);
  const [sent] = await aiCalls(page);
  if (sent === 'cancel') throw new Error('unexpected cancel');
  expect(sent.ask).toBe('review');
  expect(sent.paths).toEqual(['src/layout.ts', 'src/header.ts', 'src/nav.ts']);
  expect(sent.input).toContain('Files to review (3):\n- src/layout.ts\n- src/header.ts (new file)\n- src/nav.ts\n');
  expect(sent.input).toContain('diff --git a/src/nav.ts');
  expect(sent.input).not.toContain('package-lock.json');

  const side = margin(page);
  await expect(page.locator('.notice:not(.clone-notice)')).toHaveCount(0);
  await expect(side.locator('.margin-head')).toContainText('2 flagged by Claude');
  const first = side.getByRole('group', { name: 'Claude flagged layout.ts:2' });
  await expect(first).toContainText('This label is never used outside the function.');
  await expect(codeLine(page, 'src/layout.ts', 2)).toHaveAttribute('data-getcontext-note', 'flag');
  await expect(codeLine(page, 'src/nav.ts', 3)).toHaveAttribute('data-getcontext-note', 'flag');
  await expect(page.locator('.page-bar').getByRole('button', { name: 'Claude flagged 2' })).toBeEnabled();
  await page.mouse.move(1, 1);
  await page.screenshot({ path: shot(info, 'ai-findings-dark.png') });

  // Kept: an ordinary note that says where it came from.
  await first.getByRole('button', { name: 'Add Claude’s finding on layout.ts:2 to your notes' }).click();
  const kept = side.getByRole('group', { name: 'Note from an AI review on layout.ts:2' });
  await expect(kept.locator('h3')).toContainText('From AI review');
  await expect(codeLine(page, 'src/layout.ts', 2)).toHaveAttribute('data-getcontext-note', 'kept');
  expect(await page.evaluate(() => window.mock.stored)).toEqual([
    { checkoutId: 'agent', id: 1, path: 'src/layout.ts', side: 'additions', line: 2, text: 'This label is never used outside the function.', from: 'claude' },
  ]);
  // Dismissed: gone.
  await side.getByRole('button', { name: 'Dismiss Claude’s finding on nav.ts:3' }).click();
  await expect(side.getByRole('group', { name: 'Claude flagged nav.ts:3' })).toHaveCount(0);
  await expect(codeLine(page, 'src/nav.ts', 3)).not.toHaveAttribute('data-getcontext-note');
  await expect(page.locator('.page-bar').getByRole('button', { name: 'Claude flagged nothing else' })).toBeDisabled();

  // The kept finding goes to the agent with the other notes, saying whose it was.
  await side.getByRole('button', { name: 'Preview prompt' }).click();
  await expect(page.getByRole('dialog', { name: 'Prompt to copy for T3 Code' }).locator('pre')).toHaveText([
    'Review notes for web-app, t3/nav-polish, in C:\\Agents\\web-app\\agent:',
    '',
    'src/layout.ts:2',
    '    const label = \'layout\';',
    'From an AI review: This label is never used outside the function.',
  ].join('\n'));
  await page.keyboard.press('Escape');
  // Review never commits, pushes or opens anything.
  expect(await calls(page)).toEqual([]);
  expect(await page.evaluate(() => window.mock.opens)).toEqual([]);
});

test('Walk me through it reads the page in Claude’s order with a sentence on each file, and hides none', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, { aiReviewNotice: 'claude-subscription', theme: 'light' }, reviewOptions);
  await expect.poll(() => filesOnPage(page)).toEqual(['src/layout.ts', 'src/header.ts', 'src/nav.ts']);
  await page.getByRole('button', { name: 'Ask Claude', exact: true }).click();
  const menu = page.getByRole('dialog', { name: 'Claude can help' });
  await expect(menu).toContainText('Claude Code can read this folder during review and reading order.');
  await menu.getByRole('button', { name: /^Walk me through it/ }).click();
  // Already told about this tool: no notice.
  await expect(page.getByRole('dialog', { name: 'Claude Code reads this' })).toBeHidden();

  await expect(page.getByRole('tabpanel').getByRole('heading', { name: 'Claude’s reading order' })).toBeVisible();
  await expect(page.locator('.walk-head')).toContainText('2 files in the order to read them');
  await expect(page.locator('.why:not(.rest)')).toHaveText(['1Start here: the navigation the header uses.', '2The layout now names its label.']);
  // The file Claude did not place still follows, without an invented sentence.
  await expect(page.locator('.why.rest')).toHaveText('+Claude didn’t place this file. It is still part of the change.');
  await expect.poll(() => filesOnPage(page)).toEqual(['src/nav.ts', 'src/layout.ts', 'src/header.ts']);
  await expect(page.locator('.notice:not(.clone-notice)')).toHaveCount(0);
  const [sent] = await aiCalls(page);
  expect(sent !== 'cancel' && sent.ask).toBe('walk');
  await page.mouse.move(1, 1);
  await page.screenshot({ path: shot(info, 'ai-reading-order-light.png') });

  // J steps through the files in that order.
  await page.locator('.page-scroll').focus();
  await page.keyboard.press('j');
  await expect(page.locator('.file-chip')).toHaveAttribute('title', /nav\.ts/);

  await page.getByRole('button', { name: 'Back to commit order' }).click();
  await expect(page.getByRole('heading', { name: 'Claude’s reading order' })).toHaveCount(0);
  await expect.poll(() => filesOnPage(page)).toEqual(['src/layout.ts', 'src/header.ts', 'src/nav.ts']);
  expect(await calls(page)).toEqual([]);
});

test('Stop ends a review and changes nothing; with the agent turned off in Settings the button is gone', async ({ page }) => {
  await mockTransport(page, true, { aiReviewNotice: 'claude-subscription' }, { ...reviewOptions, aiHold: true });
  await page.getByRole('button', { name: 'Ask Claude', exact: true }).click();
  await page.getByRole('button', { name: /^Review changes/ }).click();
  await expect(page.locator('.ai-help .status')).toHaveText('Claude is reading 3 files…');
  await page.locator('.ai-help').getByRole('button', { name: 'Stop' }).click();
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('Stopped. Nothing was changed.');
  await expect(page.getByRole('button', { name: 'Ask Claude', exact: true })).toBeVisible();
  expect((await aiCalls(page)).at(-1)).toBe('cancel');
  await expect(margin(page).getByRole('group', { name: /^Claude flagged/ })).toHaveCount(0);

  await page.getByRole('button', { name: 'Settings' }).first().click();
  const toggle = page.getByLabel('AI writes commit messages and pull requests, and reviews when asked');
  await expect(page.locator('.settings-page')).toContainText('Review may read other files in the folder, read-only');
  await toggle.uncheck();
  await expect.poll(() => page.evaluate(() => window.mock.preferences.aiDrafts)).toBe('off');
  await page.getByRole('button', { name: 'Back' }).click();
  await expect(page.getByRole('button', { name: 'Ask Claude', exact: true })).toHaveCount(0);
});

test('refreshing a changed file retires findings on its previous lines', async ({ page }) => {
  await mockTransport(page, true, { aiReviewNotice: 'claude-subscription' }, reviewOptions);
  await page.getByRole('button', { name: 'Ask Claude', exact: true }).click();
  await page.getByRole('button', { name: /^Review changes/ }).click();
  await expect(margin(page).locator('.margin-head')).toContainText('2 flagged by Claude');
  await page.evaluate(files => window.mock.updateStatus(files), [firstFile]);
  await page.getByRole('button', { name: /file(s)? updated/ }).click();
  await expect(margin(page).getByRole('group', { name: /^Claude flagged/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Ask Claude', exact: true })).toBeVisible();
  expect(await aiCalls(page)).toHaveLength(1);
});

test('leaving Review cancels an in-flight reviewer', async ({ page }) => {
  await mockTransport(page, true, { aiReviewNotice: 'claude-subscription' }, { ...reviewOptions, aiHold: true });
  await page.getByRole('button', { name: 'Ask Claude', exact: true }).click();
  await page.getByRole('button', { name: /^Review changes/ }).click();
  await expect.poll(() => aiCalls(page)).toHaveLength(1);
  await page.getByRole('button', { name: 'Settings' }).first().click();
  await expect(page.getByLabel('AI writes commit messages and pull requests, and reviews when asked')).toBeVisible();
  await expect.poll(() => aiCalls(page), { timeout: 2500 }).toContain('cancel');
});


test('selected files get their own AI draft, and only confirmation commits that selection', async ({ page }, info) => {
  await mockTransport(page, true, {}, { extraFile: true, assist: 'Claude Code' });
  await page.evaluate(() => window.mock.finish());
  await expect(page.locator('.work[aria-current]')).toBeVisible();
  await page.getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Choose which files to commit…' }).click();
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  const layout = form.getByRole('checkbox', { name: 'src/layout.ts' });
  await expect(form.getByRole('checkbox', { checked: true })).toHaveCount(0);
  await expect(form.locator('.commit-review')).toHaveCount(0);
  await expect(form.getByRole('button', { name: /^Generate message/ })).toBeDisabled();
  await expect(form.locator('footer .primary')).toBeDisabled();
  await form.getByRole('checkbox', { name: 'src/header.ts' }).check();
  const generate = form.getByRole('button', { name: /^Generate message/ });
  await generate.click();
  expect(await calls(page)).toEqual([]);
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(form.getByLabel('Summary')).toHaveValue('Polish the navigation');
  await expect(form.getByLabel('Description')).toHaveValue('The header reads better.');
  expect(await page.evaluate(() => window.mock.draftPaths)).toEqual([['src/header.ts']]);
  await layout.check();
  await expect(form.getByLabel('Summary')).toHaveValue('');
  await layout.uncheck();
  await generate.click();
  await expect(form.getByLabel('Summary')).toHaveValue('Polish the navigation');
  await expect(form).toContainText('C:\\Agents\\web-app\\agent');
  await expect(form.getByRole('button', { name: 'Commit 1 file' })).toBeEnabled();
  await expect(form).toContainText('Drafted by Claude Code');
  await page.screenshot({ path: info.outputPath('selected-commit.png') });
  expect(await calls(page)).toEqual([['draft commit'], ['draft commit']]);
  await form.getByRole('button', { name: /^Commit \d+ files?$/ }).click();
  await expect(nextStepArea(page).locator('.go-main')).toHaveText('Commit 1 file');
  await expect(page.locator('.sec').first()).toContainText('Uncommitted');
  await expect(page.locator('[data-wrap]').first()).toHaveAttribute('aria-label', 'src/layout.ts');
});

test('filtering a large commit keeps hidden choices explicit and never expands the selection', async ({ page }, info) => {
  await page.setViewportSize({ width: 500, height: 460 });
  await mockTransport(page, true, { theme: 'light', aiNotice: 'claude-subscription' }, { ...reviewOptions, many: true });
  await page.evaluate(() => window.mock.finish());
  await page.getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Choose which files to commit…' }).click();
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  const filter = form.getByRole('searchbox');
  await filter.fill('THEMES');
  await form.getByRole('checkbox', { name: 'src/themes.ts' }).check();
  await filter.fill('layout');
  await expect(form).toContainText('1 selected outside this filter');
  await expect(form.getByRole('button', { name: 'Select all' })).toHaveCount(0);
  await expect(form.getByRole('button', { name: 'Commit 1 file' })).toBeInViewport({ ratio: 1 });
  await expect(form.locator('.commit-review')).toContainText('src/themes.ts');
  await page.screenshot({ path: info.outputPath('filter-commit.png') });
  await filter.press('Escape');
  await expect(form.getByRole('checkbox', { checked: true })).toHaveCount(1);
  await form.getByRole('button', { name: /^Generate message/ }).click();
  await expect(form.getByRole('button', { name: 'Commit 1 file' })).toBeEnabled();
  expect(await page.evaluate(() => window.mock.draftPaths)).toEqual([['src/themes.ts']]);
  expect(await calls(page)).toEqual([['draft commit']]);
});

test('mixed versions require a human choice before automatic drafting or publishing', async ({ page }, info) => {
  await mockTransport(page, true, { aiNotice: 'claude-subscription' }, { assist: 'Claude Code' });
  await expect(page.locator('.go-main')).toHaveText('Commit 1 file');
  await page.evaluate(files => window.mock.updateStatus(files), [{ ...firstFile, index: 'M' }, newFile]);
  await page.locator('.refresh-button').click();
  await page.evaluate(() => window.mock.finish());
  await expect(page.locator('.work[aria-current]')).toBeVisible();
  const check = page.getByRole('button', { name: 'Check versions…', exact: true });
  await check.click();
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  const versions = form.getByLabel('Version of src/layout.ts');
  await expect(versions).toHaveValue('staged');
  await expect(form.getByRole('checkbox', { checked: true })).toHaveCount(2);
  await versions.selectOption('working');
  await expect(form.locator('.review-files summary').first()).toContainText('Working file');
  await expect(form.getByRole('button', { name: 'Commit 2 files' })).toBeInViewport({ ratio: 1 });
  await page.screenshot({ path: info.outputPath('versions.png') });
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Check versions and push…' }).click();
  await expect(form.getByRole('button', { name: 'Commit and push' })).toBeDisabled();
  await expect(versions).toHaveValue('staged');
  expect(await calls(page)).toEqual([]);
});

test('a save during the first writer notice prevents an automatic commit', async ({ page }) => {
  await mockTransport(page, true, {}, { assist: 'Claude Code' });
  await page.locator('.go-main').click();
  const notice = page.getByRole('dialog', { name: 'Claude Code writes it' });
  await expect(notice).toBeVisible();
  await page.evaluate(() => window.mock.write());
  await expect(page.locator('.status.writing')).toBeVisible();
  await notice.getByRole('button', { name: 'Continue' }).click();
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText('Check your files');
  expect(await calls(page)).toEqual([]);
});

test('stopping a selected draft ignores a late answer and preserves the selection', async ({ page }) => {
  await mockTransport(page, true, { aiNotice: 'claude-subscription' }, { extraFile: true, assist: 'Claude Code', draftHold: true });
  await page.getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Choose which files to commit…' }).click();
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  const header = form.getByRole('checkbox', { name: 'src/header.ts' });
  await form.getByRole('checkbox', { name: 'src/layout.ts' }).check();
  await form.getByRole('button', { name: /^Generate message/ }).click();
  await expect(header).toBeDisabled();
  await form.getByRole('button', { name: 'Stop' }).click();
  await expect(header).not.toBeChecked();
  await expect(form.getByLabel('Summary')).toHaveValue('');
  expect(await calls(page)).toEqual([['draft commit'], ['cancel draft', 'number']]);
});

test('overview opens exact files, including generated ones, and fits the minimum window', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, { theme: 'dark' }, reviewOptions);
  await page.evaluate(() => window.mock.finish());
  const sidebar = page.getByRole('complementary', { name: 'Recent work' });
  await expect(sidebar.getByRole('button', { name: /^nav-polish/ })).toBeVisible();
  const overview = page.getByRole('dialog', { name: 'Files in this review' });
  const review = page.getByRole('tab', { name: /^Review/ });
  await expect(review).toHaveAccessibleDescription(/changed files list/);
  await review.press('ArrowDown');
  await expect(overview.getByRole('searchbox')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(review).toBeFocused();
  await review.press('Shift+F10');
  await expect(overview).toBeVisible();
  await page.keyboard.press('Escape');
  await review.press('Enter');
  await expect(overview).toContainText('0 of 3 reviewed · 1 generated');
  await expect(page.locator('.viewport:not(.waiting)')).toHaveCount(3);
  await page.screenshot({ path: info.outputPath('overview-dark.png') });
  await overview.getByRole('button', { name: 'Not reviewed' }).click();
  await expect(overview.getByRole('button', { name: /package-lock.json/ })).toHaveCount(0);
  await overview.getByRole('button', { name: 'Not reviewed' }).click();
  await overview.getByRole('button', { name: /package-lock.json/ }).click();
  await expect(page.getByRole('region', { name: 'Diff for package-lock.json' })).toBeVisible();
  await page.setViewportSize({ width: 500, height: 460 });
  await expect(overview).not.toBeVisible();
  await page.locator('.page-scroll').evaluate(el => { el.scrollTop = 0; });
  await expect(page.getByRole('tab', { name: /^Review/ })).toHaveAttribute('aria-haspopup', 'dialog');
  await page.screenshot({ path: info.outputPath('review-500.png') });
  await page.locator('.file-chip').click();
  const search = page.getByRole('searchbox', { name: 'Find a changed file' });
  await search.fill('src/nav');
  await search.press('Enter');
  await expect(page.locator('[data-wrap$="nav.ts"] .fold')).toBeFocused();
  await expect(page.locator('[data-wrap$="nav.ts"] .fold')).toHaveAttribute('aria-expanded', 'true');
  await codeLine(page, 'src/nav.ts', 2).click();
  await expect(margin(page).getByRole('textbox')).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(margin(page)).toHaveCount(0);
  await page.setViewportSize({ width: 901, height: 690 });
  await codeLine(page, 'src/nav.ts', 2).click();
  await expect(margin(page).getByRole('textbox')).toBeInViewport();
  expect((await page.locator('.page').boundingBox())!.width).toBeGreaterThan(550);
  await page.keyboard.press('Escape');
  for (const width of [500, 690, 810, 901, 1024, 1200, 1339, 1440]) {
    await page.setViewportSize({ width, height: 690 });
    // The matchMedia listener must have switched between the rail and full sidebar.
    await expect(page.locator('.side')).toHaveCount(width <= 900 ? 0 : 1);
    expect(await page.evaluate(() => ['.toolbar', '.page-bar', '.page-scroll'].filter(selector => {
      const el = document.querySelector(selector)!;
      return el.scrollWidth > el.clientWidth + 1;
    })), String(width)).toEqual([]);
  }
  expect(await page.evaluate(() => [window.mock.viewedCalls, window.mock.aiCalls.length, window.mock.calls.length])).toEqual([0, 0, 0]);
});

test('next review moves from an empty folder to another checkout without writing', async ({ page }) => {
  await mockTransport(page, true);
  await page.locator('.side .group').click();
  await page.getByRole('button', { name: /Next review.*nav-polish/ }).click();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('t3/nav-polish');
  await page.locator('.side .group').click();
  await page.keyboard.press('Control+Shift+j');
  await expect(page.locator('.branch-trigger .branch')).toHaveText('t3/nav-polish');
  expect(await calls(page)).toEqual([]);
});

for (const theme of ['dark', 'light']) {
  test('parallel work separates older edits from unread files in ' + theme, async ({ page }, info) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await mockTransport(page, true, { theme }, { ...reviewOptions, parallel: true });
    await page.evaluate(() => window.mock.finish());
    const side = page.getByRole('complementary', { name: 'Recent work' });
    await expect(side.getByRole('button', { name: 'To review 3' })).toBeVisible();
    await expect(side.locator('.work .name')).toHaveText(['nav-polish', 'signup-validation', 'retry.ts · no branch']);
    await expect(side.getByRole('button', { name: /^retry.ts/ })).toContainText('no branch');
    await expect(page.locator('.viewport:not(.waiting)')).toHaveCount(3);
    const review = page.getByRole('tab', { name: /^Review/ });
    await expect(review).toHaveText(/^(\s*)Review\s*3 left\s*$/);
    await expect(review.locator('svg')).toBeVisible();
    await expect(review).toHaveAccessibleDescription(/changed files list/);
    const options = page.getByRole('button', { name: 'Commit options', exact: true });
    await expect(options).toHaveText('');
    await expect(options.locator('svg')).toBeVisible();
    await expect(options).toHaveAccessibleDescription(/Choose files/);
    await expect(page.getByRole('button', { name: 'Commit all 2 files' })).toBeVisible();
    await expect(side.locator('.filter-scope')).toHaveText(/Reviewed all\s*Last 3 days/);
    await expect(side.locator('.file-count')).toHaveText(['3', '2', '2']);
    const geometry = await page.evaluate(() => {
      const box = (selector: string) => {
        const { x, y, width, height } = document.querySelector(selector)!.getBoundingClientRect();
        return [x, y, width, height];
      };
      return { review: box('.file-chip'), changed: box('.work:has(.revised)'), commitMenu: box('.go .caret'),
        diff: box('.viewport:not(.waiting)'), reader: box('.page-scroll') };
    });
    console.log('Review measurements', theme, JSON.stringify(geometry));
    expect(geometry.commitMenu[2]).toBeGreaterThanOrEqual(36);
    expect(geometry.reader[1]).toBeLessThanOrEqual(96);
    expect(geometry.diff[1]).toBeLessThan(200);
    expect(geometry.diff[2]).toBeGreaterThanOrEqual(1122);
    await expect(page.locator('.page-bar')).toContainText('Ask Claude');
    await expect(page.locator('.next-unread')).toHaveCount(0);
    await page.screenshot({ path: info.outputPath('parallel-' + theme + '.png') });
    await side.getByRole('button', { name: 'Uncommitted 3' }).click();
    await expect(side.locator('.work .name')).toHaveText(['nav-polish', 'retry.ts · no branch', 'main']);
    await expect(side.locator('.work').last()).toContainText('10 days');
    await page.keyboard.press('Control+p');
    const search = page.getByRole('combobox', { name: 'Search all folders' });
    await expect(search).toBeFocused();
    await search.fill('Codex');
    await search.press('Enter');
    await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', folder('C:\\Agents\\payments\\retry'));
    expect(await calls(page)).toEqual([]);
  });
}

test('scan a large review without reading every patch, revisit a changed file and expand', async ({ page }, info) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await mockTransport(page, true, { theme: 'light', sidebar: 'collapsed' }, { ...reviewOptions, many: true, states: { 'src/themes.ts': 'changedSinceSeen' } });
  await page.evaluate(() => window.mock.finish());
  await expect(page.locator('.file-chip')).toContainText('1 changed');
  await expect(page.locator('.rail')).toBeVisible();
  expect(await page.evaluate(() => window.mock.patchReads)).toBe(0);
  await page.screenshot({ path: info.outputPath('large-review.png') });
  await page.locator('.file-chip').click();
  await page.getByRole('button', { name: 'Revisit 1 changed file' }).click();
  await expect(page.getByRole('region', { name: 'Diff for src/themes.ts' })).toBeVisible();
  await expect.poll(() => page.evaluate(() => window.mock.patchReads)).toBe(1);
  await page.locator('.file-chip').click();
  await page.getByRole('button', { name: 'Unfold files to review' }).click();
  await expect(page.locator('.page .filewrap:not(.shut)')).toHaveCount(15);
  await page.locator('.file-chip').click();
  await page.getByRole('button', { name: 'Scan file names' }).click();
  await expect(page.locator('.page .filewrap:not(.shut)')).toHaveCount(0);
  expect(await page.evaluate(() => [window.mock.viewedCalls, window.mock.aiCalls.length])).toEqual([0, 0]);
});

test('the sidebar lists a large review, follows the page and leads to each file', async ({ page }, info) => {
  await page.setViewportSize({ width: 1200, height: 600 });
  await mockTransport(page, true, {}, { ...reviewOptions, many: true, states: { 'src/themes.ts': 'changedSinceSeen', 'src/header.ts': 'seen' } });
  await page.evaluate(() => window.mock.finish());
  const files = page.locator('.side').getByRole('navigation', { name: 'Changed files' });
  await expect(files).toContainText('1 of 15 reviewed');
  await expect(files.getByRole('button', { name: /^themes\.ts/ })).toContainText('changed again');
  // It can be out of sight in a long list, so the tab says it too.
  await expect(page.getByRole('tab', { name: /^Review/ })).toContainText('1 changed');
  await expect(files.getByRole('button', { name: /header\.ts/ }).getByLabel('Reviewed')).toBeVisible();
  // With the names beside it, the page opens on the code.
  await expect(page.getByRole('region', { name: 'Diff for src/layout.ts' })).toBeVisible();
  await expect(files.locator('[aria-current]')).toHaveText(/layout\.ts/);
  await page.screenshot({ path: info.outputPath('large-listed.png') });

  // One Tab stop, and the arrows inside it.
  await expect(files.locator('button[tabindex="0"]')).toHaveCount(1);
  await files.locator('[aria-current]').focus();
  await page.keyboard.press('ArrowDown');
  await expect(files.locator('button').nth(1)).toBeFocused();
  await page.keyboard.press('Home');
  await expect(files.locator('button').first()).toBeFocused();

  const last = files.getByRole('button', { name: /^nav\.ts/ });
  await expect(last).not.toBeInViewport();
  await page.locator('.page-scroll').evaluate((el) => { el.scrollTop = el.scrollHeight; });
  await expect(files.locator('[aria-current]')).toBeInViewport();
  // The list moves in its own space: the filters above it stay.
  await expect(page.locator('.side').getByRole('button', { name: /^To review/ })).toBeInViewport();
  await files.getByRole('button', { name: /^themes\.ts/ }).click();
  await expect(page.locator('[data-wrap$="src/themes.ts"] .fold')).toBeFocused();
  await expect(files.locator('[aria-current]')).toHaveText(/themes\.ts/);
  // The files above it have loaded by now, and do not push it away.
  await expect(page.locator('[data-wrap$="src/settings.ts"] .viewport.waiting')).toBeAttached();
  await expect(page.locator('[data-wrap$="src/themes.ts"] .viewport:not(.waiting)')).toBeInViewport();
  // Nor does the one above when scrolling back to it draws it, once the jump has settled.
  await page.waitForTimeout(300);
  const themesTop = () => page.locator('[data-wrap$="src/themes.ts"]').evaluate((el) => Math.round(el.getBoundingClientRect().top));
  const settled = await themesTop();
  await page.locator('.page-scroll').evaluate((el) => { el.scrollTop -= 60; });
  await expect(page.locator('[data-wrap$="src/settings.ts"] .viewport:not(.waiting)')).toBeAttached();
  expect(Math.abs(await themesTop() - settled - 60)).toBeLessThanOrEqual(2);
  await page.getByRole('button', { name: 'Mark themes.ts reviewed' }).click();
  await expect(files).toContainText('2 of 15 reviewed');
  // Another view has its own list.
  await page.getByRole('tab', { name: 'History' }).click();
  await expect(files).toHaveCount(0);
});

test('the open review keeps its file list under a filter that leaves its folder out', async ({ page }) => {
  await mockTransport(page, true, {}, { ...reviewOptions, committed: true });
  const side = page.locator('.side');
  const files = side.getByRole('navigation', { name: 'Changed files' });
  await expect(files).toBeVisible();
  await expect(side.locator('.open-folder')).toHaveCount(0);
  await side.getByRole('button', { name: /^Uncommitted/ }).click();
  await expect(side.locator('.work')).toHaveCount(0);
  await expect(side.locator('.open-folder')).toContainText('nav-polish');
  await expect(files.getByRole('button', { name: /^nav\.ts/ })).toBeVisible();
});

test('failed work reads remain explicit until retry', async ({ page }) => {
  await mockTransport(page, true, {}, { failWork: true });
  const side = page.locator('.side');
  await expect(side).toContainText('Partial results');
  await side.getByRole('button', { name: /^Uncommitted/ }).click();
  await expect(side).not.toContainText('No uncommitted changes');
  await side.getByRole('button', { name: 'Retry' }).click();
  await expect(side.locator('.work')).toHaveCount(1);
  await expect(side).not.toContainText('Partial results');
});

test('late notes and review marks stay with their original folder', async ({ page }) => {
  await mockTransport(page, true, {}, { notes: true, delayWrites: true });
  await expect(page.locator('.side .group')).toBeVisible();
  await codeLine(page, 'src/layout.ts', 2).click();
  const note = margin(page).getByRole('textbox');
  await note.fill('Only for this checkout');
  await note.press('Enter');
  await page.getByRole('button', { name: 'Mark layout.ts reviewed' }).click();
  await page.locator('.side .group').click();
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
  await page.evaluate(() => window.mock.releaseWrite());
  await expect.poll(() => page.evaluate(() => window.mock.stored.length)).toBe(1);
  await expect(page.getByRole('heading', { name: 'Nothing new here' })).toBeVisible();
  await expect(margin(page)).toHaveCount(0);
  await page.keyboard.press('Control+Shift+l');
  await expect(margin(page)).toContainText('Only for this checkout');
  await expect(page.locator('.sec').first()).toContainText('1 file reviewed');
  await page.locator('.sec button').first().click();
  await expect(page.getByRole('button', { name: /layout.ts is reviewed/ })).toBeVisible();
});

test('welcome and settings explain the local and remote choices at compact width', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 520 });
  await mockTransport(page, false);
  await expect(page.getByRole('button', { name: 'Add folder' })).toHaveAccessibleDescription(/local projects and linked worktrees in a parent folder/);
  await expect(page.getByRole('button', { name: 'Clone repository' })).toHaveAccessibleDescription(/Git URL/);
  await expect(page.locator('.side')).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('welcome.png') });
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByText('Repository folders')).toBeAttached();
  expect(await page.locator('.main-content').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.screenshot({ path: info.outputPath('settings.png') });
});

test('large workspace filters beyond five siblings and keeps the correct scope', async ({ page }, info) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockTransport(page, true, { theme: 'dark' }, { ...reviewOptions, fleet: true });
  await page.evaluate(() => window.mock.finish());
  const side = page.locator('.side');
  const filter = side.getByRole('searchbox');
  await expect(side.getByRole('button', { name: 'To review 73' })).toBeVisible();
  const selected = side.locator('.work[aria-current]');
  await expect(selected.locator('.file-count')).toHaveText('3');
  await side.getByRole('button', { name: /^Uncommitted/ }).click();
  await expect(selected.locator('.file-count')).toHaveText('2');
  await side.getByRole('button', { name: /^To review/ }).click();
  await expect(page.locator('.viewport:not(.waiting)')).toHaveCount(3);
  await page.screenshot({ path: info.outputPath('busy-dark.png') });
  const extra = side.getByRole('button', { name: /7 more.*1 changed since review/ });
  await extra.click();
  await expect(side.locator('.work:has(.revised) .name')).toHaveText('retry');
  await side.getByRole('button', { name: 'Show fewer' }).click();
  await filter.fill('cleanup');
  const markMatching = side.getByRole('button', { name: 'Reviewed all 6 matching' });
  await expect(markMatching).toBeVisible();
  await filter.press('Enter');
  await expect(side.locator('.work').first()).toBeFocused();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('t3/nav-polish');
  await markMatching.click();
  const marked = await page.evaluate(() => window.mock.markedFolders);
  expect(marked).toHaveLength(6);
  expect(marked.filter((id) => !id.includes('cleanup'))).toEqual([]);
  await filter.fill('mobile cleanup claude');
  await expect(side.locator('.work')).toHaveCount(1);
  await expect(side.locator('.work')).toHaveAttribute('title', /mobile\/cleanup/);
  await filter.fill('no such folder');
  await expect(side).toContainText('No matching folders');
  await filter.press('Escape');
  await expect(side.locator('.work')).toHaveCount(31);
  await filter.fill('mobile cleanup');
  await filter.press('Enter');
  await expect(page.locator('.checkout-trigger')).toHaveAttribute('title', /mobile\/cleanup/);
  expect(await calls(page)).toEqual([]);
});

test('next unread skips reviewed files, wraps and never marks on navigation', async ({ page }) => {
  await mockTransport(page, true, {}, { ...reviewOptions, states: { 'src/header.ts': 'seen' } });
  await page.locator('.file-chip').click();
  await page.getByRole('button', { name: 'Next to review' }).click();
  await expect(page.locator('[data-wrap$="nav.ts"] .fold')).toBeFocused();
  await page.keyboard.press('n');
  await expect(page.locator('[data-wrap$="layout.ts"] .fold')).toBeFocused();
  expect(await page.evaluate(() => window.mock.viewedCalls)).toBe(0);
});

test('a fresh event during the first read cannot starve the reader', async ({ page }) => {
  await mockTransport(page, true, {}, { ...reviewOptions, interruptRead: true });
  await expect.poll(() => page.evaluate(() => window.mock.statusReads.length)).toBe(2);
  await expect(page.locator('.file-chip')).toBeVisible();
  await page.evaluate(() => window.mock.releaseStatus());
  await expect(page.locator('.refresh-button')).toBeVisible();
});

test('a sibling event leaves the clean file browser intact and defers inactive reads', async ({ page }) => {
  await mockTransport(page, true, {}, { browse: true });
  await page.locator('.side .group').click();
  await page.getByRole('tab', { name: 'Browse repo', exact: true }).click();
  await page.locator('.tree-row').first().click();
  await page.locator('.tree-file').click();
  await expect(page.getByRole('region', { name: 'File preview' })).toContainText('three, new');
  await page.evaluate(() => window.mock.invalidate(['agent', 'main']));
  await expect.poll(() => page.evaluate(() => window.mock.statusReads)).toEqual(['agent', 'main', 'main']);
  await expect(page.getByRole('region', { name: 'File preview' })).toContainText('three, new');
  await page.keyboard.press('Control+Shift+l');
  await expect.poll(() => page.evaluate(() => window.mock.statusReads)).toEqual(['agent', 'main', 'main', 'agent']);
});
