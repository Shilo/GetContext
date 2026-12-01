import { createClient } from '../../src/client.ts';
import { bytesOf, createReviewClient, textOf } from '../../src/review-client.ts';
import { scanCleanup } from '../../src/cleanup-client.ts';

const client = createClient();
const review = createReviewClient();

export const getRoots = client.getRoots;
export const addRoot = client.addRoot;
export const listRepositories = client.listRepositories;
export const status = client.checkoutStatus;
export const history = review.history;

export async function cleanupInventory() {
  let checkouts = 0;
  let issues = 0;
  let outcome;
  const scan = scanCleanup((update) => {
    if (update.event === 'checkout') checkouts += 1;
    if (update.event === 'root_issue' || update.event === 'registration_issue') issues += 1;
    if (update.event === 'finished') outcome = update.outcome;
  });
  await scan.done;
  return { checkouts, issues, outcome };
}

export async function scan(rootId) {
  const updates = [];
  const result = await client.scanRoot(rootId, (update) => updates.push(update));
  return {
    result,
    paths: updates.flatMap((update) => update.kind === 'repository' ? [update.repository.path] : []),
    candidates: updates.filter((update) => update.kind === 'candidate').length,
    warnings: updates.flatMap((update) => update.kind === 'warning' ? [update.path] : []),
  };
}

export async function patch(checkout, path, source) {
  const { metadata, bytes } = await review.patch(checkout, { kind: 'local', source }, bytesOf(path));
  return { metadata, text: textOf(bytes) };
}

export async function range(checkout, commit) {
  const { range, files } = await review.rangeFiles(checkout, commit);
  return { range, files: files.map(({ path }) => textOf(path)) };
}

export async function tree(checkout, directory) {
  const { commit, entries } = await review.tree(checkout, bytesOf('HEAD'), bytesOf(directory));
  return { commit, entries: entries.map(({ name, kind }) => ({ name: textOf(name), kind })) };
}

export async function file(checkout, path, revision) {
  const { metadata, bytes } = await review.file(checkout, bytesOf(path), revision && bytesOf(revision));
  return { metadata, bytes: [...bytes] };
}

let unlisten;
let invalidations = [];

export async function subscribe() {
  unlisten = await client.watch((event) => invalidations.push(event));
}

export function drainInvalidations() {
  const events = invalidations;
  invalidations = [];
  return events;
}

export async function unsubscribe() {
  unlisten?.();
  unlisten = undefined;
}
