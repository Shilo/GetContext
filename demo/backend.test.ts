// Keeps the live demo in step with the app it runs: the website rebuilds the demo from src/ on
// every publish, and Vite does not type check or run it, so drift would ship a broken demo.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { blockedBy, createBranchClient, unmergedIn } from '../src/branch-client';
import { createClient, createSetupClient } from '../src/client';
import { createHistoryClient } from '../src/history-client';
import { createCommitClient, groupFiles, selectionOf } from '../src/commit-client';
import { createAiSettingsClient, createNextStepClient } from '../src/next-step-client';
import { createIntegrateClient } from '../src/integrate-client';
import { createNotesClient } from '../src/notes-client';
import { createReviewClient } from '../src/review-client';
import { createWorktreeClient } from '../src/worktree-client';

// The shipped app source, as text. Unit tests are not shipped, so they may use hooks and DEV freely.
const sources = import.meta.glob<string>(['../src/**/*.ts', '../src/**/*.svelte', '!../src/**/*.test.ts'], {
  query: '?raw', import: 'default', eager: true,
});

/** Runs the backend's simulated latency to completion, then returns the answer. */
async function answer<T>(call: Promise<T>): Promise<T> {
  await vi.runAllTimersAsync();
  return call;
}

/**
 * Installs the demo the way demo/main.ts does, from a fresh copy of its modules, so the sample
 * clock (NOW in demo/model.ts) is read again at the faked time. The app itself is not imported:
 * it needs a real page.
 */
async function install(at: Date) {
  vi.setSystemTime(at);
  vi.resetModules();
  vi.stubGlobal('window', {});
  const { installDemo } = await import('./backend');
  installDemo(new URLSearchParams(''));
}

/** Every commit ID the demo shows: each checkout's head and the history behind it. */
async function commitIds(): Promise<string[]> {
  const repositories = await answer(createClient().listRepositories());
  const review = createReviewClient();
  const ids: string[] = [];
  for (const checkout of repositories.flatMap((repository) => repository.checkouts)) {
    const history = await answer(review.history(checkout.id));
    ids.push(`${checkout.id}: ${checkout.head}`, ...history.commits.map((commit) => commit.oid));
  }
  return ids;
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('the live demo', () => {
  it('installs every test hook the app reads', async () => {
    const read = new Set(Object.values(sources).flatMap((text) => [...text.matchAll(/__GETCONTEXT_TEST_[A-Z0-9_]+?__/g)].map(([name]) => name)));
    expect(read.size).toBeGreaterThan(0);
    await install(new Date('2026-12-14T18:30:00Z'));
    const installed = window as unknown as Record<string, unknown>;
    const missing = [...read].filter((name) => installed[name] === undefined);
    expect(missing, 'The app reads these hooks, but demo/backend.ts does not install them').toEqual([]);
  });

  it('uses import.meta.env.DEV only to gate a test hook', () => {
    // The demo build defines DEV as true, so anything else behind DEV would ship on the public website.
    const misuse = Object.entries(sources).flatMap(([file, text]) => text.split('\n').flatMap((line, index) => {
      const uses = line.match(/import\.meta\.env\.DEV/g)?.length ?? 0;
      const gates = line.match(/import\.meta\.env\.DEV && window\.__GETCONTEXT_TEST_[A-Z0-9_]+__/g)?.length ?? 0;
      return uses > gates ? [`${file}:${index + 1}`] : [];
    }));
    expect(misuse, 'import.meta.env.DEV outside a window.__GETCONTEXT_TEST_*__ gate').toEqual([]);
  });

  it('answers what the app asks for at startup', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const git = createClient();
    const [roots, repositories, preferences] = await answer(Promise.all([git.getRoots(), git.listRepositories(), git.getPreferences()]));
    expect(roots.length).toBeGreaterThan(0);
    const checkoutId = preferences.selectedCheckout;
    expect(checkoutId).toBeTruthy();
    expect(repositories.flatMap((repository) => repository.checkouts).map((checkout) => checkout.id)).toContain(checkoutId);

    const review = createReviewClient();
    expect(review.snapshot, 'The app opens a checkout with snapshot when the client has it').toBeDefined();
    const [status, page] = await answer(review.snapshot!(checkoutId!));
    expect(status.files.length).toBeGreaterThan(0);
    expect(page.sections.length).toBeGreaterThan(0);

    const assist = await answer(createNextStepClient().assist());
    expect(assist.commitDraft).not.toBeNull();
    const options = await answer(createAiSettingsClient().options());
    expect(options.drafts.length).toBeGreaterThan(0);
    await answer(createNotesClient().list(checkoutId!));
  });

  it('shows the same commit IDs on every visit', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const first = await commitIds();
    await install(new Date('2027-03-02T07:05:43Z'));
    expect(await commitIds()).toEqual(first);
  });

  it('searches the history, and reverts a commit that Undo takes back', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const id = 'storefront-checkout-redesign';
    const history = createHistoryClient();
    const status = async () => (await answer(createReviewClient().snapshot!(id)))[0];
    const find = async (text: string) => (await answer(history.search(id, { text, path: null }, null, null))).commits;
    const [newest] = await find('order summary');
    expect(newest.subject).toContain('order summary');
    expect((await find(newest.oid.slice(0, 8))).map(({ oid }) => oid)).toEqual([newest.oid]);
    const before = await status();
    const { head } = await answer(history.revert(id, before, newest.oid));
    expect(await status()).toMatchObject({ head, ahead: before.ahead + 1 });
    expect(await answer(history.details(id, head))).toMatchObject({ published: false, webUrl: null, isHead: true });
    await answer(createCommitClient().undoLast!(id, head));
    expect((await status()).head).toBe(before.head);
  });

  it('creates an empty repository that opens like any other', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const { repository } = await answer(createSetupClient().createRepository('C:\\New', 'blog'));
    expect(repository).toMatchObject({ name: 'blog', path: 'C:\\New\\blog' });
    const [checkout] = repository.checkouts;
    const [status, page] = await answer(createReviewClient().snapshot!(checkout.id));
    expect(status).toMatchObject({ head: null, hasRemote: false });
    expect(page.sections).toEqual([]);
    expect((await answer(createReviewClient().history(checkout.id))).commits).toEqual([]);
    expect(await answer(createSetupClient().folderKind('C:\\New\\blog\\posts'))).toMatchObject({ inside: 'C:\\New\\blog' });
  });

  it('takes back the last commit with its message, and only that one', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const id = 'storefront-checkout-redesign';
    const commits = createCommitClient();
    const read = async () => (await answer(createReviewClient().snapshot!(id)))[0];
    const before = await read();
    const files = groupFiles(before);
    const preview = await answer(commits.prepare(id, selectionOf(files, files.map((file) => file.path)), before));
    await answer(commits.confirm(id, preview.id!, 'Take me back\n\nWhy.'));
    const { head } = await read();
    expect(await answer(commits.undoLast!(id, head!))).toEqual({ oid: head, parent: before.head, message: 'Take me back\n\nWhy.' });
    expect(await read()).toMatchObject({ head: before.head, files: before.files });
    const refused = expect(commits.undoLast!(id, before.head!)).rejects.toThrow('can undo only commits you make in it');
    await vi.runAllTimersAsync();
    await refused;
  });

  const refusal = async (call: Promise<unknown>) => {
    const caught = call.then(() => 'no error', (error: Error) => error.message);
    await vi.runAllTimersAsync();
    return caught;
  };
  const changes = async (id: string) => (await answer(createReviewClient().snapshot!(id)))[0];

  it('switches with changes along, unless a file is in the way', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const git = createBranchClient();
    const id = 'storefront-checkout-redesign';
    const before = await changes(id);
    expect(before.files.length).toBeGreaterThan(0);
    expect(blockedBy(await refusal(git.switchTo(id, before, 'spike/wallet-button')))?.files).toEqual(['src/lib/money.ts']);
    await answer(git.create(id, before, 'try/again', null, true));
    expect(await changes(id)).toMatchObject({ branch: 'try/again', head: before.head, files: before.files });
    const list = await answer(git.branches(id));
    expect(list.current).toBe('try/again');
    expect(list.local.find(({ name }) => name === before.branch)).toMatchObject({ checkoutId: null });
    expect(list.remote.map(({ name }) => name)).toEqual(['sam/gift-cards']);
  });

  it('asks before it deletes commits that exist nowhere else, and brings the branch back', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const git = createBranchClient();
    const id = 'storefront-main';
    const row = async (name: string) => (await answer(git.branches(id))).local.find((branch) => branch.name === name);
    const merged = (await row('fix/image-sizes'))!;
    await answer(git.remove(id, merged.name, merged.oid, false));
    expect(await row('fix/image-sizes')).toBeUndefined();
    await answer(git.restore(id, merged.name, merged.oid));
    expect(await row('fix/image-sizes')).toEqual(merged);
    const spike = (await row('spike/wallet-button'))!;
    expect(unmergedIn(await refusal(git.remove(id, spike.name, spike.oid, false)))?.commits.map(({ subject }) => subject)).toEqual(['spike: pay with a wallet button']);
  });

  it('updates a branch from main, and takes it back', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const git = createIntegrateClient();
    const id = 'api-healthcheck';
    const before = await changes(id);
    const { sourceOid, ...plan } = await answer(git.mergePreview(id, before, { kind: 'base' }));
    expect(plan).toMatchObject({ sourceName: 'main', commitCount: 1, fastForward: true, conflicts: [], dirty: [] });
    const { undo } = await answer(git.merge(id, before, sourceOid, 'main', 'merge'));
    expect(await changes(id)).toMatchObject({ head: sourceOid, files: before.files });
    await answer(git.undoMerge(id, undo!));
    expect(await changes(id)).toEqual(before);
  });

  it('shows a real conflict, and finishes or aborts it', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const git = createIntegrateClient();
    const id = 'api-rate-limits';
    const before = await changes(id);
    expect(await answer(git.mergeIntoPreview(id, before, 'main'))).toMatchObject({ conflicts: ['src/routes/orders.ts'], blocked: expect.stringContaining('from main first') });
    const { sourceOid } = await answer(git.mergePreview(id, before, { kind: 'base' }));
    const start = async () => (await answer(git.merge(id, before, sourceOid, 'main', 'merge'))).state;
    expect(await start()).toBe('conflicts');
    expect(await changes(id)).toMatchObject({ operation: 'merge', files: expect.arrayContaining([expect.objectContaining({ path: 'src/routes/orders.ts', kind: 'conflict' })]) });
    await answer(git.abortOperation(id, before));
    expect(await changes(id)).toEqual(before);

    await start();
    const [open] = (await answer(git.operationState(id)))!.files;
    expect(open).toMatchObject({ kind: 'both_modified', markers: true });
    expect(open.identity!.match(/^<<<<<<< claude\/rate-limits$/gm)).toHaveLength(2);
    expect((await answer(git.resolveConflict(id, open.path, 'other', open.identity, before)))!.canContinue).toBe(true);
    expect(await answer(git.continueOperation(id, before))).toMatchObject({ state: 'done' });
    const after = await changes(id);
    expect(after).toMatchObject({ operation: null, files: before.files });
    // Main has nothing this branch lacks now, so it only moves forward.
    const into = await answer(git.mergeIntoPreview(id, after, 'main'));
    expect(into).toMatchObject({ conflicts: [], blocked: null, fastForward: true, uncommitted: 1, targetCheckoutId: 'api-main' });
    const main = await changes('api-main');
    expect(await answer(git.mergeInto(id, after, 'main', into.targetOid, 'squash'))).toMatchObject({ state: 'staged', head: main.head });
    expect((await changes('api-main')).files.length).toBeGreaterThan(main.files.length);
  });

  it('gives back what was discarded and what was set aside', async () => {
    await install(new Date('2026-12-14T18:30:00Z'));
    const files = createWorktreeClient();
    const id = 'storefront-checkout-redesign';
    const before = await changes(id);
    const [first] = before.files;
    const { undo } = await answer(files.discard(id, before, [{ path: first.path, previousPath: null }]));
    expect((await changes(id)).files).not.toContainEqual(first);
    await answer(files.undoDiscard(id, undo!));
    expect(new Set((await changes(id)).files)).toEqual(new Set(before.files));
    const { oid } = await answer(files.stash(id, before, 'Later'));
    expect(await changes(id)).toMatchObject({ files: [], stashCount: 1 });
    expect(await answer(files.stashes(id))).toMatchObject([{ oid, message: 'Later', branch: before.branch, app: true }]);
    await answer(files.applyStash(id, before, oid));
    expect(new Set((await changes(id)).files)).toEqual(new Set(before.files));
  });
});
