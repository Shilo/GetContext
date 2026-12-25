// The live demo's backend: every desktop command the app can send, answered
// from memory with sample data. It implements the same hooks the Playwright
// tests use (window.__GETCONTEXT_TEST_*__), so the app itself runs unchanged.
import type {
  CheckoutStatus, CloneResult, FileChange, GitClient, Invalidation, Preference, Repository, RootFolder,
} from '../src/client';
import type { CommitClient, CommitReceipt } from '../src/commit-client';
import type {
  AiOptions, AiSettingsClient, Assist, Credential, Draft, NextStepClient, PullRequest, RouteInfo,
} from '../src/next-step-client';
import type { NotesClient } from '../src/notes-client';
import type { Note } from '../src/notes';
import type { AiReviewClient } from '../src/ai-review-client';
import type { Help } from '../src/ai-review';
import { bytesOf, textOf } from '../src/review-client';
import type {
  FileMetadata, HandoffTool, PageFile, PageSection, PatchMetadata, ReviewChange, ReviewClient, ReviewIdentity, ReviewPage,
  SyncProgress, ViewedState,
} from '../src/review-client';
import type { WorkSummary } from '../src/recent-work';
import { version } from '../package.json';
import type { ShellClient } from '../src/shell-client';
import {
  blob, blobText, createCommit, isGenerated, lineOf, oidOf, treeAt, unifiedDiff, versionOf, workingContent,
} from './model';
import type { Commit, DemoCheckout, DemoRepository } from './model';
import { storefront, storefrontNotes } from './data/storefront';
import { api } from './data/api';
import { clonedRepository, designTokens } from './data/tokens';
import { createCleanup } from './cleanup';
import { createHistory } from './history';
import { createIntegrate } from './integrate';
import { createWorking, reach } from './working';

/** Latency like the desktop app's: reads take a moment, AI takes a little longer. */
const wait = (min: number, max = min) => new Promise<void>((resolve) => setTimeout(resolve, min + Math.random() * (max - min)));
const now = () => Math.floor(Date.now() / 1000);
/** Paths in the order Git lists them. */
const sorted = <T>(files: Map<string, T>) => [...files].sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0);

const FILE: Omit<FileMetadata, 'size'> = { too_large: false, binary: false, lfs: null, line_endings: 'lf' };
const encode = (text: string) => new TextEncoder().encode(text);

const DEFAULT_CHECKOUT = 'storefront-checkout-redesign';

const handoffNames: Record<HandoffTool, string> = {
  explorer: 'File Explorer', terminal: 'a terminal', vs_code: 'Visual Studio Code', cursor: 'Cursor', t3_code: 'T3 Code', codex: 'Codex',
};

export function installDemo(params: URLSearchParams) {
  const repositories: DemoRepository[] = [storefront(), api(), designTokens()];
  const codeRoot: RootFolder = { id: 1, path: 'C:\\Code' };
  let roots: RootFolder[] = [codeRoot];
  let nextRoot = 2;
  let nextPullRequest = 131;
  const keys: Record<Credential, boolean> = { anthropic: false, openAi: false, deepSeek: false };

  const all = () => repositories.flatMap((repository) => repository.checkouts);
  const visible = () => repositories.filter((repository) => repository.rootIds.some((id) => roots.some((root) => root.id === id)));
  function find(id: string): DemoCheckout {
    const checkout = all().find((item) => item.checkout.id === id);
    if (!checkout) throw new Error('This checkout is no longer available. Choose another one.');
    return checkout;
  }

  const theme = params.get('theme');
  const chosen = params.get('checkout');
  const preferences: Partial<Record<Preference, string>> = {
    selectedCheckout: chosen && all().some((item) => item.checkout.id === chosen) ? chosen : DEFAULT_CHECKOUT,
    // The first-use notices name who receives the code and who pays. The demo sends nothing, so they start accepted.
    aiNotice: 'claude-subscription',
    aiReviewNotice: 'claude-subscription',
    cloneParent: 'C:\\Code',
    ...(theme === 'dark' || theme === 'light' ? { theme } : {}),
  };

  let invalidate: ((event: Invalidation) => void) | undefined;

  function catalogEntry(repository: DemoRepository): Repository {
    return {
      id: repository.id, name: repository.name, path: repository.path, rootIds: repository.rootIds,
      available: true, hidden: repository.hidden,
      checkouts: repository.checkouts.map((item) => ({ ...item.checkout, head: item.head || null })),
    };
  }

  const inConflict = ({ merge }: DemoCheckout, path: string) => Boolean(merge?.clashes.has(path) && !merge.settled.has(path));

  function statusOf(checkout: DemoCheckout): CheckoutStatus {
    const { merge } = checkout;
    const files: FileChange[] = sorted(checkout.working).map(([path, content]) => inConflict(checkout, path)
      ? { path, index: 'U', worktree: 'U', kind: 'conflict' } : checkout.staged.has(path)
      ? { path, index: content === null ? 'D' : checkout.untracked.has(path) ? 'A' : 'M', worktree: '', kind: 'ordinary' } : checkout.untracked.has(path)
      ? { path, index: '?', worktree: '?', kind: 'untracked' }
      : { path, index: '', worktree: content === null ? 'D' : 'M', kind: 'ordinary' });
    return {
      branch: checkout.checkout.branch, head: checkout.head || null, upstream: checkout.upstream, ahead: checkout.ahead,
      behind: checkout.behind, hasRemote: checkout.hasRemote, operation: merge ? 'merge' : null, locked: false, upstreamGone: false,
      publish: checkout.hasRemote && checkout.checkout.branch !== null && checkout.upstream !== `origin/${checkout.checkout.branch}`,
      stashCount: checkout.repository.stashes.length, files,
    };
  }

  // Review marks follow file versions: a newer version of a reviewed file comes back as changed.
  function stateOf(checkout: DemoCheckout, path: string, before: string | null, after: string | null) {
    const marks = checkout.marks.get(path) ?? [];
    if (!marks.length) return { state: 'unseen' as ViewedState, reviewedBlob: null };
    if (marks.includes(versionOf(before, after))) return { state: 'seen' as ViewedState, reviewedBlob: null };
    const reviewed = [...marks].reverse().find((oid) => blobText(oid) !== undefined) ?? null;
    return { state: 'changedSinceSeen' as ViewedState, reviewedBlob: reviewed };
  }

  const side = (content: string | null): { oid: string; mode: number } | null => content === null ? null : { oid: blob(content), mode: 0o100644 };
  const kindOf = (before: string | null, after: string | null) => before === null ? 'added' : after === null ? 'deleted' : 'modified';

  function identityOf(path: string, before: string | null, after: string | null): ReviewIdentity {
    return { path: bytesOf(path), old_path: null, kind: kindOf(before, after), before: side(before), after: side(after) };
  }

  /** The commits a checkout added since its base, newest first. */
  function ownCommits(checkout: DemoCheckout): Commit[] {
    const shared = reach(checkout.repository, checkout.fork);
    const commits: Commit[] = [];
    let oid: string | undefined = checkout.head;
    while (oid && !shared.has(oid)) {
      const commit = checkout.repository.commits.get(oid);
      if (!commit) break;
      commits.push(commit);
      oid = commit.parents[0];
    }
    return commits;
  }

  function pageOf(checkout: DemoCheckout): ReviewPage {
    const repository = checkout.repository;
    const base = treeAt(repository, checkout.fork);
    const head = treeAt(repository, checkout.head);
    const listed = new Set<string>();
    const file = (path: string, source: PageFile['source'], before: string | null, after: string | null, committed: boolean): PageFile => ({
      path: bytesOf(path), oldPath: null, status: kindOf(before, after), source,
      identity: committed ? identityOf(path, before, after) : null,
      ...stateOf(checkout, path, before, after),
      generated: isGenerated(path), beforeBaseline: false,
      stamp: committed ? null : versionOf(before, after),
    });
    const sections: PageSection[] = [];
    if (checkout.working.size) {
      sections.push({ kind: 'uncommitted', files: sorted(checkout.working).map(([path, content]) => {
        listed.add(path);
        return file(path, inConflict(checkout, path) ? 'conflict' : checkout.untracked.has(path) ? 'untracked' : 'base', base.get(path) ?? null, content, false);
      }) });
    }
    for (const commit of ownCommits(checkout)) {
      const files = Object.keys(commit.files).sort().filter((path) => !listed.has(path)).flatMap((path) => {
        listed.add(path);
        const before = base.get(path) ?? null;
        const after = head.get(path) ?? null;
        return before === after ? [] : [file(path, 'committed', before, after, true)];
      });
      if (files.length) sections.push({ kind: 'commit', commit: rowOf(commit), files });
    }
    const toReview = sections.reduce((total, section) => total + section.files.filter((item) => !item.generated && item.state !== 'seen').length, 0);
    return { head: checkout.head || null, base: checkout.base, before: checkout.fork || null, sections, toReview, truncated: false, nestedRepositories: [] };
  }

  const rowOf = (commit: Commit) => ({
    oid: commit.oid, parents: commit.parents, author_name: commit.author, author_email: commit.email,
    authored_at: commit.at, subject: commit.subject,
    body: commit.message.split('\n').slice(1).join('\n').trim(),
  });

  /** A branch, ref, HEAD or (abbreviated) commit ID, as Git would resolve it here. */
  function resolve(checkout: DemoCheckout, revision: string): string {
    const text = revision.trim();
    if (!text || text === 'HEAD') return checkout.head;
    const name = text.replace(/^refs\/(heads|remotes\/origin)\//, '').replace(/^origin\//, '');
    const branch = checkout.repository.checkouts.find((item) => item.checkout.branch === name);
    if (branch) return branch.head;
    const other = [...checkout.repository.branches, ...checkout.repository.remotes].find((item) => item.name === name);
    if (other) return other.head;
    if (/^[0-9a-f]{4,40}$/i.test(text)) {
      const oid = [...checkout.repository.commits.keys()].find((key) => key.startsWith(text.toLowerCase()));
      if (oid) return oid;
    }
    throw new Error(`Git doesn’t know the revision “${text}”.`);
  }

  function summaryOf(checkout: DemoCheckout): WorkSummary {
    const page = pageOf(checkout);
    const files = page.sections.flatMap((section) => section.files);
    return {
      checkoutId: checkout.checkout.id, branch: checkout.checkout.branch, head: checkout.head || null,
      toReview: page.toReview, revised: files.filter((item) => item.state === 'changedSinceSeen').length,
      noteCount: notes.filter((note) => note.checkoutId === checkout.checkout.id).length,
      uncommitted: checkout.working.size, firstUncommitted: sorted(checkout.working)[0]?.[0] ?? null,
      subject: checkout.repository.commits.get(checkout.head)?.subject ?? null, lastChanged: checkout.lastChanged,
      unpushed: !checkout.hasRemote ? 0 : checkout.upstream ? checkout.ahead : ownCommits(checkout).length,
    };
  }

  // A draft or review in progress, so Stop can end it.
  const running = new Map<number, () => void>();
  async function think(request: number, min: number, max: number): Promise<boolean> {
    let stopped = false;
    await Promise.race([wait(min, max), new Promise<void>((resolve) => running.set(request, () => {
      stopped = true;
      resolve();
    }))]);
    running.delete(request);
    return !stopped;
  }
  function stop(request: number) {
    running.get(request)?.();
  }

  // Notes on lines, as the desktop app's store keeps them until they are sent.
  let nextNote = 1;
  const notes: (Note & { checkoutId: string })[] = storefrontNotes.map((seed) => ({
    id: nextNote++, checkoutId: seed.checkoutId, path: seed.path, side: 'additions' as const,
    line: lineOf(workingContent(find(seed.checkoutId), seed.path) ?? '', seed.find), text: seed.text, from: null,
  }));

  // Every client is Required<>, so a method the app adds, even an optional one, fails the type check
  // here instead of going missing from the published demo.
  const git: Required<GitClient> = {
    getRoots: async () => {
      await wait(20, 60);
      return [...roots];
    },
    // A picker cannot open in a browser. Cancel it, unless the sample folder was removed: then it comes back.
    chooseFolder: async (forClone) => {
      await wait(200);
      return !forClone && !roots.some((root) => root.id === codeRoot.id) ? codeRoot.path : null;
    },
    async cloneRepository(remote, parent, name, onFinishing): Promise<CloneResult> {
      const failed = (problem: Extract<CloneResult, { kind: 'failed' }>['problem'], path: string | null = null): CloneResult =>
        ({ kind: 'failed', problem, path, remaining: null, downloaded: false });
      await wait(300);
      if (!/^(https?:\/\/|ssh:\/\/|git@)[\w.@:/~-]+$/.test(remote)) return failed('remote');
      if (!/^[a-z]:\\/i.test(parent)) return failed('parent');
      if (!name.trim() || /[\\/:*?"<>|]/.test(name)) return failed('name');
      const path = `${parent.replace(/\\+$/, '')}\\${name}`;
      if (repositories.some((repository) => repository.path.toLowerCase() === path.toLowerCase())) {
        return failed('destination_exists', path);
      }
      await wait(1400, 1900);
      onFinishing();
      await wait(600);
      const root: RootFolder = { id: nextRoot++, path, checkoutOnly: true };
      const repository = clonedRepository(`clone-${root.id}`, name, path, root.id, remote);
      repositories.push(repository);
      roots = [...roots, root];
      return { kind: 'complete', root, repository: catalogEntry(repository) };
    },
    addRoot: async (path) => {
      await wait(80);
      const root = path.toLowerCase() === codeRoot.path.toLowerCase() ? codeRoot : { id: nextRoot++, path };
      if (!roots.some((item) => item.id === root.id)) roots = [...roots, root];
      return root;
    },
    removeRoot: async (id) => {
      await wait(80);
      roots = roots.filter((root) => root.id !== id);
      return true;
    },
    getPreferences: async () => {
      await wait(20, 50);
      return { ...preferences };
    },
    setPreference: async (preference, value) => {
      preferences[preference] = value;
    },
    listRepositories: async () => {
      await wait(30, 80);
      return visible().map(catalogEntry);
    },
    setRepositoryHidden: async (id, hidden) => {
      await wait(60);
      const repository = repositories.find((item) => item.id === id);
      if (repository) repository.hidden = hidden;
    },
    async scanRoot(rootId, onUpdate) {
      const found = visible().filter((repository) => repository.rootIds.includes(rootId));
      for (const repository of found) {
        await wait(90, 180);
        onUpdate({ kind: 'candidate', path: repository.path });
        onUpdate({ kind: 'repository', repository: catalogEntry(repository) });
      }
      return { complete: true, count: found.length };
    },
    checkoutStatus: async (id) => {
      await wait(80, 160);
      return statusOf(find(id));
    },
    watch: async (callback) => {
      invalidate = callback;
      return () => { invalidate = undefined; };
    },
  };

  function patchOf(checkout: DemoCheckout, path: string, before: string | null, after: string | null, from = 1) {
    const metadata: PatchMetadata = {
      change: null, before: null, after: null, binary: false, line_endings_only: false, too_large: false,
      // An excerpt has no whole file around it to unfold.
      review_identity: { ...identityOf(path, before, after), ...from > 1 && { before: null } }, review_state: stateOf(checkout, path, before, after).state,
    };
    return { metadata, bytes: encode(unifiedDiff(path, before, after, from)) };
  }

  function changeOf(path: string, before: string | null, after: string | null): ReviewChange {
    return { path: bytesOf(path), old_path: null, kind: kindOf(before, after), before: side(before), after: side(after) };
  }

  /** A network transfer, in a few steps, until it is stopped. */
  const transfers = new Map<string, () => void>();
  async function transfer(checkoutId: string, onProgress: (progress: SyncProgress) => void) {
    let stopped = false;
    transfers.set(checkoutId, () => { stopped = true; });
    onProgress({ stage: 'connecting', percent: null });
    for (const percent of [20, 60, 100]) {
      await wait(180, 300);
      if (stopped) break;
      onProgress({ stage: 'transferring', percent });
    }
    transfers.delete(checkoutId);
    if (stopped) throw new Error('The sync was stopped. Nothing was changed.');
  }

  // What each click on "Reviewed all" or a folder's checkbox marked, for its Undo.
  interface MarkedVersion { checkout: DemoCheckout; path: string; version: string }
  const batches = new Map<number, MarkedVersion[]>();
  let nextBatch = 1;

  const review: Required<ReviewClient> = {
    async history(checkoutId, revision, offset = 0) {
      await wait(120, 260);
      const checkout = find(checkoutId);
      const tip = revision ? resolve(checkout, revision) : checkout.head;
      const commits = [...reach(checkout.repository, tip)].map((oid) => checkout.repository.commits.get(oid)!).sort((a, b) => b.at - a.at);
      const page = commits.slice(offset, offset + 50);
      return { tip: tip || null, commits: page.map(rowOf), next_offset: offset + 50 < commits.length ? offset + 50 : null };
    },
    async refs(checkoutId) {
      await wait(60, 120);
      const checkout = find(checkoutId);
      const main = checkout.repository.checkouts.find((item) => item.checkout.main);
      const branches = [
        ...checkout.repository.checkouts.map((item) => ({ name: item.checkout.branch, head: item.head })), ...checkout.repository.branches,
      ].flatMap(({ name, head }) => name ? [{ name, head }] : [])
        .sort((a, b) => Number(b.name === 'main') - Number(a.name === 'main') || a.name.localeCompare(b.name))
        .map(({ name, head }) => ({ name: bytesOf(`refs/heads/${name}`), oid: head }));
      const remote = main ? [{ name: bytesOf('refs/remotes/origin/main'), oid: main.head }] : [];
      return { refs: [...branches, ...remote], has_more: false };
    },
    async rangeFiles(checkoutId, revision, base) {
      await wait(100, 220);
      const checkout = find(checkoutId);
      const repository = checkout.repository;
      const after = resolve(checkout, revision);
      if (base) {
        const before = resolve(checkout, textOf(base));
        const from = treeAt(repository, before);
        const to = treeAt(repository, after);
        const paths = [...new Set([...from.keys(), ...to.keys()])].sort();
        const files = paths.filter((path) => from.get(path) !== to.get(path))
          .map((path) => changeOf(path, from.get(path) ?? null, to.get(path) ?? null));
        return { range: { before, after }, files };
      }
      const commit = repository.commits.get(after);
      if (!commit) throw new Error(`Git doesn’t know the commit ${after.slice(0, 8)}.`);
      const parent = treeAt(repository, commit.parents[0] ?? null);
      const files = [
        ...Object.entries(commit.files).map(([path, content]) => changeOf(path, parent.get(path) ?? null, content)),
        ...commit.excerpts.map((item) => changeOf(item.path, item.kind === 'added' ? null : item.before, item.kind === 'deleted' ? null : item.after)),
      ];
      return { range: { before: commit.parents[0] ?? null, after: commit.oid }, files };
    },
    async tree(checkoutId, revision, directory) {
      await wait(60, 140);
      const checkout = find(checkoutId);
      const commit = resolve(checkout, textOf(revision));
      const files = treeAt(checkout.repository, commit);
      const folder = textOf(directory);
      const prefix = folder ? `${folder}/` : '';
      const entries = new Map<string, string | null>();
      for (const [path, content] of files) {
        if (!path.startsWith(prefix)) continue;
        const rest = path.slice(prefix.length);
        const slash = rest.indexOf('/');
        if (slash < 0) entries.set(rest, content);
        else if (!entries.has(rest.slice(0, slash))) entries.set(rest.slice(0, slash), null);
      }
      return {
        commit,
        entries: [...entries].sort(([a, aFile], [b, bFile]) => Number(aFile !== null) - Number(bFile !== null) || a.localeCompare(b))
          .map(([name, content]) => content === null
            ? { name: bytesOf(name), oid: oidOf(`tree\0${commit}\0${prefix}${name}`), mode: 0o040000, kind: 'directory' as const }
            : { name: bytesOf(name), oid: blob(content), mode: 0o100644, kind: 'file' as const }),
      };
    },
    async file(checkoutId, path, revision) {
      await wait(60, 140);
      const checkout = find(checkoutId);
      const name = textOf(path);
      const content = revision
        ? treeAt(checkout.repository, resolve(checkout, textOf(revision))).get(name) ?? null
        : workingContent(checkout, name);
      if (content === null) throw new Error(`${name} isn’t in this checkout.`);
      const bytes = encode(content);
      return { metadata: { ...FILE, size: bytes.length }, bytes };
    },
    async blob(_checkoutId, object) {
      await wait(60, 120);
      const content = blobText(object);
      if (content === undefined) throw new Error('Git no longer has that version of the file.');
      const bytes = encode(content);
      return { metadata: { ...FILE, size: bytes.length }, bytes };
    },
    async patch(checkoutId, scope, path) {
      await wait(80, 200);
      const checkout = find(checkoutId);
      const repository = checkout.repository;
      const name = textOf(path);
      if (scope.kind === 'local') {
        const before = scope.source === 'untracked' ? null : treeAt(repository, checkout.head).get(name) ?? null;
        return patchOf(checkout, name, before, workingContent(checkout, name));
      }
      if (scope.kind === 'base') {
        return patchOf(checkout, name, treeAt(repository, scope.before).get(name) ?? null, workingContent(checkout, name));
      }
      const { before, after } = scope.range;
      const commit = repository.commits.get(after);
      const excerpt = commit && (commit.parents[0] ?? null) === before ? commit.excerpts.find((item) => item.path === name) : undefined;
      if (excerpt) {
        return patchOf(checkout, name, excerpt.kind === 'added' ? null : excerpt.before,
          excerpt.kind === 'deleted' ? null : excerpt.after, excerpt.at);
      }
      return patchOf(checkout, name, treeAt(repository, before).get(name) ?? null, treeAt(repository, after).get(name) ?? null);
    },
    reviewSyncTarget: async (_checkoutId, status) => `${status.head}:${status.upstream}`,
    async fetch(checkoutId, onProgress) {
      find(checkoutId);
      await transfer(checkoutId, onProgress);
    },
    async sync(checkoutId, action, _reviewedTarget, onProgress) {
      const checkout = find(checkoutId);
      await transfer(checkoutId, onProgress);
      if (action !== 'push') checkout.behind = 0;
      if (action !== 'pull_fast_forward') checkout.ahead = 0;
    },
    async cancelSync(checkoutId) {
      transfers.get(checkoutId)?.();
    },
    // No sample branch has diverged from its remote.
    async replacedCommits(checkoutId) {
      await wait(200);
      const checkout = find(checkoutId);
      return { upstream: checkout.upstream ?? '', oid: checkout.head, commits: [], more: false };
    },
    // Opening another program needs the desktop app. The Open in menu says so; a note
    // hand-off still copies the prompt, so it reports success like the desktop app.
    async open(this: unknown, checkoutId: string, tool: HandoffTool) {
      await wait(150);
      // The hand-off calls this without its client object; the Open in menu calls it as a method.
      if (this === undefined) return;
      throw new Error(`The live demo can’t open ${handoffNames[tool]}. In the desktop app, this opens ${find(checkoutId).checkout.path}.`);
    },
    async setViewed(checkoutId, identity, viewed) {
      await wait(40, 90);
      const checkout = find(checkoutId);
      const path = textOf(identity.path);
      const version = identity.after ? identity.after.oid : `deleted:${identity.before?.oid ?? ''}`;
      if (viewed) checkout.marks.set(path, [...(checkout.marks.get(path) ?? []).filter((item) => item !== version), version]);
      else checkout.marks.delete(path);
      return viewed ? 'seen' : 'unseen';
    },
    async recentWork(checkoutIds, update) {
      await wait(200, 400);
      for (const id of checkoutIds) {
        const checkout = all().find((item) => item.checkout.id === id);
        if (checkout) update(summaryOf(checkout));
      }
      return true;
    },
    async markReviewed(folders, update) {
      await wait(200, 400);
      const batch = nextBatch++;
      const marked: MarkedVersion[] = [];
      for (const { checkoutId, head } of folders) {
        const checkout = find(checkoutId);
        const page = pageOf(checkout);
        const base = treeAt(checkout.repository, checkout.fork);
        for (const file of page.head === head ? page.sections.flatMap((section) => section.files) : []) {
          if (file.generated || file.state === 'seen' || file.source === 'conflict') continue;
          const path = textOf(file.path);
          const after = file.source === 'committed' ? treeAt(checkout.repository, checkout.head).get(path) ?? null : workingContent(checkout, path);
          const version = versionOf(base.get(path) ?? null, after);
          checkout.marks.set(path, [...checkout.marks.get(path) ?? [], version]);
          marked.push({ checkout, path, version });
        }
        update(summaryOf(checkout));
      }
      batches.set(batch, marked);
      return { batch, files: marked.length };
    },
    async undoReviewed(batch) {
      await wait(60, 120);
      for (const { checkout, path, version } of batches.get(batch) ?? []) {
        const left = (checkout.marks.get(path) ?? []).filter((item) => item !== version);
        if (left.length) checkout.marks.set(path, left);
        else checkout.marks.delete(path);
      }
      batches.delete(batch);
    },
    async snapshot(checkoutId) {
      await wait(140, 280);
      const checkout = find(checkoutId);
      return [statusOf(checkout), pageOf(checkout)];
    },
    async page(checkoutId) {
      await wait(100, 200);
      return pageOf(find(checkoutId));
    },
  };

  // Committing moves the chosen files into a new commit; Undo moves them back.
  const prepared = new Map<number, { checkoutId: string; paths: string[] }>();
  let nextPrepare = 1;
  const receiptOf = (commit: Commit): CommitReceipt => ({ oid: commit.oid, subject: commit.subject, message: commit.message, hookWarnings: [] });

  function takeBack(checkout: DemoCheckout, last: Commit) {
    const parent = treeAt(checkout.repository, last.parents[0] ?? null);
    for (const [path, content] of Object.entries(last.files)) {
      // An edit made after the commit stays as it is.
      if (!checkout.working.has(path)) checkout.working.set(path, content);
      if (!parent.has(path)) checkout.untracked.add(path);
    }
    checkout.made.pop();
    checkout.head = last.parents[0] ?? '';
    checkout.ahead = Math.max(0, checkout.ahead - 1);
    checkout.lastChanged = now();
  }

  const commits: Required<CommitClient> = {
    async prepare(checkoutId, files) {
      await wait(120, 220);
      const checkout = find(checkoutId);
      const head = treeAt(checkout.repository, checkout.head);
      const id = nextPrepare++;
      const paths = files.map((item) => item.file.path);
      if (paths.some((path) => !checkout.working.has(path))) throw new Error('These files changed. Review them again.');
      prepared.set(id, { checkoutId, paths });
      return {
        id,
        files: files.map((item) => ({
          path: bytesOf(item.file.path), staged: item.staged,
          patches: [{
            source: item.file.kind === 'untracked' ? 'untracked' as const : item.staged ? 'staged' as const : 'unstaged' as const,
            text: unifiedDiff(item.file.path, head.get(item.file.path) ?? null, checkout.working.get(item.file.path) ?? null),
          }],
        })),
      };
    },
    async confirm(checkoutId, confirmation, message, onStep) {
      onStep?.({ step: 'saving' });
      await wait(300, 500);
      const checkout = find(checkoutId);
      const selection = prepared.get(confirmation);
      if (!selection || selection.checkoutId !== checkoutId || selection.paths.some((path) => !checkout.working.has(path))) {
        throw new Error('The files changed since you reviewed them. Nothing was committed.');
      }
      const [subject, ...rest] = message.replace(/\r\n/g, '\n').trim().split('\n');
      const commit = createCommit(checkout.repository, checkout.head, {
        subject: subject.trim(), body: rest.join('\n').trim() || undefined, at: now(),
        files: Object.fromEntries(selection.paths.map((path) => [path, checkout.working.get(path) ?? null])),
      });
      for (const path of selection.paths) {
        checkout.working.delete(path);
        checkout.untracked.delete(path);
        checkout.staged.delete(path);
      }
      checkout.head = commit.oid;
      checkout.ahead += 1;
      checkout.lastChanged = now();
      checkout.made.push(commit);
      prepared.delete(confirmation);
      return { state: 'complete', receipt: receiptOf(commit) };
    },
    async rewrite(checkoutId, oid, message) {
      await wait(250, 400);
      const checkout = find(checkoutId);
      const last = checkout.made.at(-1);
      if (!last || last.oid !== oid || checkout.head !== oid) throw new Error('This commit is no longer available to edit or undo.');
      if (message === undefined) {
        takeBack(checkout, last);
        return null;
      }
      const [subject, ...rest] = message.replace(/\r\n/g, '\n').trim().split('\n');
      last.subject = subject.trim();
      last.message = [last.subject, rest.join('\n').trim()].filter(Boolean).join('\n\n');
      return receiptOf(last);
    },
    stop: async () => {},
    async undoLast(checkoutId, head) {
      await wait(250, 400);
      const checkout = find(checkoutId);
      const last = checkout.made.at(-1);
      if (!last || last.oid !== head || checkout.head !== head || !checkout.ahead || !last.parents.length) {
        throw new Error('The live demo can undo only commits you make in it, before you push them.');
      }
      takeBack(checkout, last);
      return { oid: last.oid, parent: last.parents[0]!, message: last.message };
    },
    // The sample repositories already have an author.
    setIdentity: async () => {},
  };

  // Settings › AI: the routes the app offers, each with who receives the text and who pays.
  const routes: Record<string, Omit<RouteInfo, 'key' | 'blocked'> & { credential?: Credential }> = {
    'claude-subscription': { tool: 'Claude Code', recipient: 'Anthropic', model: null,
      billing: 'your Claude subscription, plus extra usage at API rates if you turned that on' },
    'claude-api-key': { tool: 'Claude Code', recipient: 'Anthropic', model: null, billing: 'your Anthropic API key, billed per request', credential: 'anthropic' },
    'codex-chatgpt': { tool: 'Codex', recipient: 'OpenAI', model: null, billing: 'your ChatGPT plan, plus any credits you added for extra usage' },
    'codex-api-key': { tool: 'Codex', recipient: 'OpenAI', model: null, billing: 'your OpenAI API key, billed per request', credential: 'openAi' },
  };
  const keyNames: Record<Credential, string> = { anthropic: 'Anthropic', openAi: 'OpenAI', deepSeek: 'DeepSeek' };

  function routeInfo(key: string): RouteInfo {
    const known = routes[key];
    if (known) {
      const { credential, ...route } = known;
      return { key, ...route, blocked: credential && !keys[credential] ? `Save an ${keyNames[credential]} API key in Settings › AI first.` : null };
    }
    if (key.startsWith('opencode:')) {
      const model = key.slice('opencode:'.length);
      return { key, tool: 'OpenCode', recipient: 'OpenCode Go', billing: 'your OpenCode Go plan', model, blocked: null };
    }
    const api = /^api:(openai|deepseek):(.+)$/.exec(key);
    if (api) {
      const credential: Credential = api[1] === 'openai' ? 'openAi' : 'deepSeek';
      return {
        key, tool: `${keyNames[credential]} API`, recipient: keyNames[credential], model: api[2],
        billing: `your ${keyNames[credential]} API key, billed per request`,
        blocked: keys[credential] ? null : `Save an ${keyNames[credential]} API key below first.`,
      };
    }
    return { ...routeInfo('claude-subscription'), key };
  }

  const settings: Required<AiSettingsClient> = {
    options: async (): Promise<AiOptions> => {
      await wait(120, 220);
      return {
        drafts: [routeInfo('claude-subscription'), routeInfo('codex-chatgpt')],
        review: [routeInfo('claude-subscription')],
        keys: { ...keys },
      };
    },
    routeInfo: async (route) => routeInfo(route),
    opencodeModels: async () => {
      await wait(400, 700);
      return ['opencode-go/deepseek-v4.1-flash'];
    },
    // Only whether a key was saved is kept; the demo never holds the key itself.
    saveKey: async (credential) => {
      await wait(200);
      keys[credential] = true;
    },
    deleteKey: async (credential) => {
      await wait(150);
      keys[credential] = false;
    },
  };

  function commitDraft(checkout: DemoCheckout, paths: string[]): string {
    const script = checkout.ai;
    const everything = paths.length === checkout.working.size;
    if (script && everything) return script.commit;
    const subjects = paths.map((path) => script?.subjects?.[path]).filter((subject): subject is string => Boolean(subject));
    if (subjects.length === paths.length && subjects.length) {
      const [first, ...others] = subjects;
      return others.length ? `${first}\n\n${others.map((subject) => `- ${subject.replace(/^\w+(\([^)]*\))?: /, '')}`).join('\n')}` : first;
    }
    const names = paths.map((path) => path.slice(path.lastIndexOf('/') + 1));
    return `chore: update ${names.slice(0, 3).join(', ')}${names.length > 3 ? ` and ${names.length - 3} more` : ''}\n\n${paths.map((path) => `- ${path}`).join('\n')}`;
  }

  function pullRequestDraft(checkout: DemoCheckout): string {
    if (checkout.ai) return checkout.ai.pullRequest;
    const subjects = ownCommits(checkout).map((commit) => commit.subject);
    return `${subjects.at(-1) ?? checkout.checkout.branch}\n\n${subjects.map((subject) => `- ${subject}`).join('\n')}`;
  }

  function publish(checkout: DemoCheckout, branch: string, setUpstream: boolean) {
    if (!checkout.upstream && !setUpstream) throw new Error('Publishing this branch needs your confirmation first.');
    if (setUpstream) checkout.upstream = `origin/${branch}`;
    checkout.ahead = 0;
  }

  const next: Required<NextStepClient> = {
    assist: async (): Promise<Assist> => {
      await wait(40, 90);
      if (preferences.aiDrafts === 'off') {
        return { commitDraft: null, pullRequestDraft: null, reviewFindings: null, readingOrder: null,
          reason: 'AI help is off in Settings › AI, so you write the text.' };
      }
      const draft = routeInfo(preferences.aiDraftRoute ?? 'claude-subscription');
      const reviewer = routeInfo(preferences.aiReviewRoute ?? 'claude-subscription');
      return { commitDraft: draft, pullRequestDraft: draft, reviewFindings: reviewer, readingOrder: reviewer, reason: null };
    },
    async draftCommit(checkoutId, confirmation, _route, request): Promise<Draft> {
      const selection = prepared.get(confirmation);
      if (!(await think(request, 1100, 1600))) return { text: null, fallback: 'Stopped. Nothing was committed.' };
      if (!selection) return { text: null, fallback: 'The files changed. Choose them again.' };
      return { text: commitDraft(find(checkoutId), selection.paths), fallback: null };
    },
    async draftPullRequest(checkoutId, _route, request): Promise<Draft> {
      if (!(await think(request, 1200, 1700))) return { text: null, fallback: 'Stopped. Nothing was published.' };
      return { text: pullRequestDraft(find(checkoutId)), fallback: null };
    },
    cancelDraft: async (request) => stop(request),
    async push(checkoutId, head, branch, setUpstream) {
      await wait(700, 1100);
      const checkout = find(checkoutId);
      if (checkout.head !== head) throw new Error('The branch moved. Nothing was pushed.');
      publish(checkout, branch, setUpstream);
    },
    async pullRequest(checkoutId) {
      await wait(250, 450);
      return find(checkoutId).gh;
    },
    pullRequestTemplate: async () => null,
    async readPullRequest(checkoutId, number) {
      await wait(250, 450);
      const { gh } = find(checkoutId);
      if (gh.gh !== 'ready' || gh.pullRequest?.number !== number) throw new Error(`Pull request #${number} isn’t open here.`);
      return gh.pullRequest;
    },
    async createPullRequest(checkoutId, head, branch, _base, title, body, setUpstream, draft): Promise<PullRequest> {
      await wait(1100, 1500);
      const checkout = find(checkoutId);
      if (checkout.head !== head) throw new Error('The branch moved. Nothing was published.');
      publish(checkout, branch, setUpstream);
      const number = nextPullRequest++;
      const pullRequest: PullRequest = {
        number, title, body, state: 'OPEN', draft, checkState: 'pending',
        url: `https://github.com/example/${checkout.repository.name}/pull/${number}`, head,
      };
      checkout.gh = { gh: 'ready', pullRequest };
      return pullRequest;
    },
    async editPullRequest(checkoutId, number, title, body) {
      await wait(600, 900);
      const checkout = find(checkoutId);
      const current = checkout.gh.gh === 'ready' ? checkout.gh.pullRequest : null;
      if (!current || current.number !== number) throw new Error(`Pull request #${number} isn’t open here.`);
      const pullRequest = { ...current, title, body };
      checkout.gh = { gh: 'ready', pullRequest };
      return pullRequest;
    },
    async openPullRequest(_checkoutId, number) {
      await wait(150);
      throw new Error(`The live demo doesn’t open GitHub. In the desktop app, this opens pull request #${number} in your browser.`);
    },
  };

  const notesClient: Required<NotesClient> = {
    list: async (checkoutId) => {
      await wait(40, 90);
      return notes.filter((note) => note.checkoutId === checkoutId).map(({ checkoutId: _, ...note }) => note);
    },
    add: async (checkoutId, target, text, from) => {
      await wait(60, 120);
      const note = { id: nextNote++, path: target.path, side: target.side, line: target.line, text: text.trim(), from: from ?? null, hash: target.hash };
      notes.push({ checkoutId, ...note });
      return note;
    },
    remove: async (checkoutId, id) => {
      await wait(40);
      const index = notes.findIndex((note) => note.checkoutId === checkoutId && note.id === id);
      if (index >= 0) notes.splice(index, 1);
    },
    clear: async (checkoutId, ids) => {
      await wait(40);
      for (let index = notes.length - 1; index >= 0; index--) {
        if (notes[index].checkoutId === checkoutId && ids.includes(notes[index].id)) notes.splice(index, 1);
      }
    },
  };

  const reviewer: Required<AiReviewClient> = {
    async run(checkoutId, ask, _input, paths, _route, request): Promise<Help> {
      if (!(await think(request, 1300, 1700))) return { outcome: null, fallback: 'Stopped. Nothing was changed.' };
      const checkout = find(checkoutId);
      const script = checkout.ai;
      if (ask === 'review') {
        const findings = (script?.findings ?? []).filter((finding) => paths.includes(finding.path)).flatMap((finding) => {
          const content = workingContent(checkout, finding.path);
          return content === null || !content.includes(finding.find) ? []
            : [{ path: finding.path, line: lineOf(content, finding.find), text: finding.text }];
        });
        return { outcome: { kind: 'findings', findings }, fallback: null };
      }
      const order = script?.walk.filter((step) => paths.includes(step.path))
        ?? paths.map((path) => ({ path, why: 'Changed in this checkout.' }));
      return { outcome: { kind: 'readingOrder', order }, fallback: null };
    },
    cancel: async (request) => stop(request),
  };

  // A PC where everything is in order. Links stay in the demo.
  const shell: Required<ShellClient> = {
    gitStatus: async () => ({ version: '2.52', path: 'C:\\Program Files\\Git\\cmd\\git.exe', problem: null, minimum: '2.47' }),
    untrustedFolders: async () => [],
    trustFolder: async () => {},
    forgetRepository: async (id) => {
      const index = repositories.findIndex((repository) => repository.id === id);
      if (index >= 0) repositories.splice(index, 1);
      return [];
    },
    appInfo: async () => ({ version, commit: null }),
    diagnostics: async () => 'GetContext live demo',
    reportError: async () => {},
    openLink: async () => {
      await wait(150);
      throw new Error('The live demo can’t open this. The desktop app opens it on your PC.');
    },
  };

  window.__GETCONTEXT_TEST_TRANSPORT__ = git;
  window.__GETCONTEXT_TEST_SHELL__ = shell;
  window.__GETCONTEXT_TEST_REVIEW__ = review;
  window.__GETCONTEXT_TEST_COMMIT__ = commits;
  const working = createWorking(find);
  window.__GETCONTEXT_TEST_BRANCHES__ = working.branches;
  window.__GETCONTEXT_TEST_WORKTREE__ = working.worktree;
  window.__GETCONTEXT_TEST_INTEGRATE__ = createIntegrate(find, resolve);
  const past = createHistory({
    find, rowOf,
    around: (path) => repositories.find((repository) => `${path}\\`.toLowerCase().startsWith(`${repository.path}\\`.toLowerCase()))?.path,
    add(path, create) {
      const root = roots.find((item) => item.path.toLowerCase() === path.toLowerCase()) ?? { id: nextRoot++, path };
      const repository = create(root.id);
      repositories.push(repository);
      if (!roots.includes(root)) roots = [...roots, root];
      return { root, repository: catalogEntry(repository) };
    },
  });
  window.__GETCONTEXT_TEST_HISTORY__ = past.history;
  window.__GETCONTEXT_TEST_SETUP__ = past.setup;
  window.__GETCONTEXT_TEST_AI_SETTINGS__ = settings;
  window.__GETCONTEXT_TEST_NEXT__ = next;
  window.__GETCONTEXT_TEST_NOTES__ = notesClient;
  window.__GETCONTEXT_TEST_AI__ = reviewer;
  window.__GETCONTEXT_TEST_CLEANUP__ = createCleanup({
    repositories: () => visible().filter((repository) => !repository.hidden),
    removeCheckout(id) {
      for (const repository of repositories) repository.checkouts = repository.checkouts.filter((item) => item.checkout.id !== id);
      invalidate?.({ checkoutIds: [id], rootIds: [] });
    },
  });
}
