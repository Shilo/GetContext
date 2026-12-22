// Keeps the live demo in step with the app it runs: the website rebuilds the demo from src/ on
// every publish, and Vite does not type check or run it, so drift would ship a broken demo.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createClient } from '../src/client';
import { createCommitClient, groupFiles, selectionOf } from '../src/commit-client';
import { createAiSettingsClient, createNextStepClient } from '../src/next-step-client';
import { createNotesClient } from '../src/notes-client';
import { createReviewClient } from '../src/review-client';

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
    const read = new Set(Object.values(sources).flatMap((text) => [...text.matchAll(/__IGC_TEST_[A-Z0-9_]+?__/g)].map(([name]) => name)));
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
      const gates = line.match(/import\.meta\.env\.DEV && window\.__IGC_TEST_[A-Z0-9_]+__/g)?.length ?? 0;
      return uses > gates ? [`${file}:${index + 1}`] : [];
    }));
    expect(misuse, 'import.meta.env.DEV outside a window.__IGC_TEST_*__ gate').toEqual([]);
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
});
