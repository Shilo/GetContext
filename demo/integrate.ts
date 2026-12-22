// The demo's merges, in memory: previews, a real three-way merge of the lines,
// conflicts to settle, and the way back.
import type { Seen } from '../src/branch-client';
import type {
  ConflictFile, IntegrateClient, MergeIntoPreview, MergeMode, MergePreview, MergeResult, MergeSource, OperationState, Progress,
} from '../src/integrate-client';
import { createCommit, treeAt } from './model';
import type { DemoCheckout, DemoRepository, Files } from './model';
import { expectSeen, reach } from './working';

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const now = () => Math.floor(Date.now() / 1000);

/** Base lines and where each stands in another version, by the longest common subsequence. */
function matches(base: string[], other: string[]): (number | undefined)[] {
  const table = Array.from({ length: base.length + 1 }, () => new Uint16Array(other.length + 1));
  for (let i = base.length - 1; i >= 0; i--) {
    for (let j = other.length - 1; j >= 0; j--) {
      table[i][j] = base[i] === other[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
    }
  }
  const found: (number | undefined)[] = base.map(() => undefined);
  for (let i = 0, j = 0; i < base.length && j < other.length;) {
    if (base[i] === other[j]) found[i++] = j++;
    else if (table[i + 1][j] >= table[i][j + 1]) i++;
    else j++;
  }
  return found;
}

/** Merges two versions of a file line by line, with Git's markers where both changed the same lines. */
export function mergeText(base: string, ours: string, theirs: string, names: [string, string]): { text: string; conflict: boolean } {
  const [b, o, t] = [base, ours, theirs].map((text) => text.split('\n'));
  const [inOurs, inTheirs] = [matches(b, o), matches(b, t)];
  const out: string[] = [];
  let conflict = false;
  let [i, j, k] = [0, 0, 0];
  for (let line = 0; line <= b.length; line++) {
    const [atOurs, atTheirs] = line < b.length ? [inOurs[line], inTheirs[line]] : [o.length, t.length];
    if (atOurs === undefined || atTheirs === undefined) continue;
    const [was, mine, other] = [b.slice(i, line), o.slice(j, atOurs), t.slice(k, atTheirs)];
    const same = (left: string[], right: string[]) => left.join('\n') === right.join('\n') && left.length === right.length;
    if (same(mine, was)) out.push(...other);
    else if (same(other, was) || same(mine, other)) out.push(...mine);
    else {
      conflict = true;
      out.push(`<<<<<<< ${names[0]}`, ...mine, '=======', ...other, `>>>>>>> ${names[1]}`);
    }
    if (line < b.length) out.push(b[line]);
    [i, j, k] = [line + 1, atOurs + 1, atTheirs + 1];
  }
  return { text: out.join('\n'), conflict };
}

interface Clash { ours: string | null; theirs: string | null; merged: string }
/** What a merge changes in the first side's files. */
interface Merged { files: Map<string, string | null>; clashes: Map<string, Clash> }

function mergeTrees(repository: DemoRepository, base: string, ours: string, theirs: string, names: [string, string]): Merged {
  const [b, o, t] = [base, ours, theirs].map((oid) => treeAt(repository, oid));
  const files: Merged['files'] = new Map();
  const clashes: Merged['clashes'] = new Map();
  for (const path of [...new Set([...b.keys(), ...t.keys()])].sort()) {
    const [was, mine, other] = [b, o, t].map((tree) => tree.get(path) ?? null);
    if (other === was || other === mine) continue;
    if (mine === was) files.set(path, other);
    else {
      const { text, conflict } = mergeText(was ?? '', mine ?? '', other ?? '', names);
      if (conflict || mine === null || other === null) clashes.set(path, { ours: mine, theirs: other, merged: text });
      else files.set(path, text);
    }
  }
  return { files, clashes };
}

/** A merge that stopped on conflicts, until it is finished or aborted. */
export interface DemoMerge {
  source: string;
  sourceOid: string;
  clashes: Map<string, Clash>;
  settled: Set<string>;
  /** Files that were uncommitted before, which the merge commit leaves out. */
  own: Set<string>;
  undo: string;
}

type Snapshot = Pick<DemoCheckout, 'head' | 'fork' | 'ahead' | 'made' | 'working' | 'untracked'>;
const snapshot = ({ head, fork, ahead, made, working, untracked }: DemoCheckout): Snapshot =>
  ({ head, fork, ahead, made: [...made], working: new Map(working), untracked: new Set(untracked) });

const hasMarkers = (checkout: DemoCheckout, path: string) => Boolean(checkout.working.get(path)?.includes('<<<<<<< '));

export function createIntegrate(find: (checkoutId: string) => DemoCheckout, resolve: (checkout: DemoCheckout, revision: string) => string): Required<IntegrateClient> {
  let nextToken = 1;
  const undos = new Map<string, { checkout: DemoCheckout; before: Snapshot; after?: { head: string; staged: string } }[]>();

  function remember(...checkouts: DemoCheckout[]): string {
    const token = String(nextToken++);
    undos.set(token, [...new Set(checkouts)].map((checkout) => ({ checkout, before: snapshot(checkout) })));
    return token;
  }
  const stateOf = ({ head, working }: DemoCheckout) => ({ head, staged: JSON.stringify([...working]) });
  function restore(token: string) {
    for (const { checkout, before } of undos.get(token) ?? []) Object.assign(checkout, before, { merge: undefined, lastChanged: now() });
    undos.delete(token);
  }

  const mergeBase = (repository: DemoRepository, a: string, b: string) => {
    const known = reach(repository, a);
    return [...reach(repository, b)].filter((oid) => known.has(oid))
      .reduce((best, oid) => reach(repository, oid).has(best) ? oid : best);
  };
  const holderOf = (repository: DemoRepository, branch: string) => repository.checkouts.find((item) => item.checkout.branch === branch);
  /** Review compares with the last commit a branch shares with its base, which a merge moves. */
  function refork(checkout: DemoCheckout) {
    if (checkout.base) checkout.fork = mergeBase(checkout.repository, checkout.head, resolve(checkout, checkout.base));
  }

  const nameOf = (checkout: DemoCheckout, source: MergeSource) =>
    source.kind === 'branch' ? source.name : (source.kind === 'base' ? checkout.base : checkout.upstream) ?? 'main';

  /** What merging `theirs` into `ours` does. */
  function plan(repository: DemoRepository, ours: string, theirs: string, sourceName: string, targetName: string) {
    const have = reach(repository, ours);
    const commits = [...reach(repository, theirs)].filter((oid) => !have.has(oid)).map((oid) => repository.commits.get(oid)!).sort((a, b) => b.at - a.at);
    const upToDate = !commits.length;
    const fastForward = !upToDate && reach(repository, theirs).has(ours);
    const merged = mergeTrees(repository, mergeBase(repository, ours, theirs), ours, theirs, [targetName, sourceName]);
    const preview: MergePreview = {
      sourceName, sourceOid: theirs, more: false, commitCount: commits.length, fastForward, upToDate, dirty: [], blocked: null, mergeBlocked: null,
      commits: commits.map(({ oid, subject, author, at }) => ({ oid, subject, authorName: author, authoredAt: at })),
      conflicts: [...merged.clashes.keys()],
    };
    return { preview, merged };
  }
  const dirtyIn = (checkout: DemoCheckout, { files, clashes }: Merged) => [...files.keys(), ...clashes.keys()].filter((path) => checkout.working.has(path));

  function planHere(checkout: DemoCheckout, sourceOid: string, sourceName: string) {
    const planned = plan(checkout.repository, checkout.head, sourceOid, sourceName, checkout.checkout.branch ?? 'HEAD');
    planned.preview.dirty = dirtyIn(checkout, planned.merged);
    return planned;
  }

  function put(checkout: DemoCheckout, files: Merged['files']) {
    const tree = treeAt(checkout.repository, checkout.head);
    for (const [path, content] of files) {
      checkout.working.set(path, content);
      if (!tree.has(path)) checkout.untracked.add(path);
    }
  }
  function commit(checkout: DemoCheckout, files: Files, sourceOid: string, subject: string) {
    const made = createCommit(checkout.repository, checkout.head, { subject, at: now(), files });
    made.parents.push(sourceOid);
    return made.oid;
  }
  function move(checkout: DemoCheckout, head: string) {
    const had = reach(checkout.repository, checkout.head);
    checkout.ahead += [...reach(checkout.repository, head)].filter((oid) => !had.has(oid)).length;
    checkout.head = head;
    checkout.lastChanged = now();
    refork(checkout);
  }

  /** Merges into a folder. `started` is the folder that asked, which Undo restores as well. */
  function mergeHere(checkout: DemoCheckout, started: DemoCheckout, sourceOid: string, sourceName: string, mode: MergeMode): MergeResult {
    const { preview, merged } = planHere(checkout, sourceOid, sourceName);
    if (preview.upToDate) throw new Error(`This branch already has everything from ${sourceName}.`);
    if (preview.dirty.length) {
      throw new Error(`Local files are in the way of this merge, so nothing changed: ${preview.dirty.join(', ')}. Commit them, set them aside or move them first.`);
    }
    const own = new Set(checkout.working.keys());
    const undo = remember(checkout, started);
    const target = checkout.checkout.branch ?? 'HEAD';
    const answer = (state: MergeResult['state'], message: string | null = null): MergeResult => {
      for (const entry of undos.get(undo) ?? []) entry.after = stateOf(entry.checkout);
      return { state, head: checkout.head, message, undo: state === 'conflicts' ? null : undo, targetCheckoutId: checkout.checkout.id, targetPath: checkout.checkout.path };
    };
    if (preview.conflicts.length) {
      if (mode === 'squash') throw new Error('A squash needs a merge without conflicts.');
      put(checkout, merged.files);
      put(checkout, new Map([...merged.clashes].map(([path, { merged: text }]) => [path, text])));
      checkout.merge = { source: sourceName, sourceOid, clashes: merged.clashes, settled: new Set(), own, undo };
      checkout.lastChanged = now();
      return answer('conflicts');
    }
    if (mode === 'squash') {
      put(checkout, merged.files);
      checkout.lastChanged = now();
      const [only] = preview.commits;
      return answer('staged', preview.commitCount === 1 ? checkout.repository.commits.get(only.oid)!.message
        : `Merge ${sourceName}\n\n${preview.commits.map(({ subject }) => `- ${subject}`).reverse().join('\n')}`);
    }
    move(checkout, preview.fastForward ? sourceOid : commit(checkout, Object.fromEntries(merged.files), sourceOid, `Merge branch '${sourceName}' into ${target}`));
    refork(started);
    return answer('done');
  }

  function planInto(checkout: DemoCheckout, targetBranch: string): MergeIntoPreview {
    const { repository } = checkout;
    const holder = holderOf(repository, targetBranch);
    const targetOid = resolve(checkout, `refs/heads/${targetBranch}`);
    const { preview, merged } = plan(repository, targetOid, checkout.head, checkout.checkout.branch ?? 'HEAD', targetBranch);
    if (holder) preview.dirty = dirtyIn(holder, merged);
    if (holder?.merge) preview.blocked = `A merge of ${targetBranch} is not finished in ${holder.checkout.path}. Finish or abort it there first.`;
    else if (preview.conflicts.length) {
      const count = preview.conflicts.length;
      preview.blocked = `${count === 1 ? '1 file' : `${count} files`} changed on both ${checkout.checkout.branch} and ${targetBranch}. Update this branch from ${targetBranch} first and resolve the conflicts here, then merge.`;
    }
    return { ...preview, targetOid, targetCheckoutId: holder?.checkout.id ?? null, targetPath: holder?.checkout.path ?? null, uncommitted: checkout.working.size };
  }

  function operationOf(checkout: DemoCheckout): OperationState | null {
    const { merge } = checkout;
    if (!merge) return null;
    const target = checkout.checkout.branch ?? 'HEAD';
    const files = [...merge.clashes].map(([path, { ours, theirs }]): ConflictFile => ({
      path, markers: hasMarkers(checkout, path), resolved: merge.settled.has(path), binary: false, detail: null,
      kind: ours === null ? 'deleted_here' : theirs === null ? 'deleted_there' : 'both_modified',
      identity: checkout.working.get(path) ?? null,
    }));
    return {
      operation: 'merge', sourceName: merge.source, targetName: target, thisSide: target, otherSide: merge.source, step: null, steps: null, files,
      canContinue: files.every((file) => file.resolved), canSkip: false, canAbort: true, message: `Merge branch '${merge.source}' into ${target}`, note: null,
    };
  }
  function unfinished(checkoutId: string, seen: Seen): { checkout: DemoCheckout; merge: DemoMerge } {
    const checkout = find(checkoutId);
    expectSeen(checkout, seen);
    if (!checkout.merge) throw new Error('This operation has already ended. Refresh the review.');
    return { checkout, merge: checkout.merge };
  }
  const ended = (checkout: DemoCheckout): Progress => ({ state: 'done', head: checkout.head, message: null, operation: null });

  return {
    async mergePreview(checkoutId, seen, source) {
      await wait(200);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      const name = nameOf(checkout, source);
      return planHere(checkout, resolve(checkout, name), name).preview;
    },
    async merge(checkoutId, seen, sourceOid, sourceName, mode) {
      await wait(400);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      return mergeHere(checkout, checkout, sourceOid, sourceName, mode);
    },
    async mergeIntoPreview(checkoutId, seen, targetBranch) {
      await wait(200);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      return planInto(checkout, targetBranch);
    },
    async mergeInto(checkoutId, seen, targetBranch, targetOid, mode) {
      await wait(450);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      const { blocked, targetOid: at } = planInto(checkout, targetBranch);
      if (at !== targetOid) throw new Error(`${targetBranch} has new commits. Look at the merge again.`);
      if (blocked) throw new Error(blocked);
      const holder = holderOf(checkout.repository, targetBranch);
      if (!holder) throw new Error(`The live demo merges only into branches that a folder has checked out.`);
      return mergeHere(holder, checkout, checkout.head, checkout.checkout.branch ?? 'HEAD', mode);
    },
    async undoMerge(checkoutId, token) {
      await wait(250);
      const entries = undos.get(token);
      if (!entries || entries.some(({ checkout, after }) => JSON.stringify(stateOf(checkout)) !== JSON.stringify(after))) {
        throw new Error('The files or commits changed since the merge, so nothing was undone.');
      }
      restore(token);
      return { head: find(checkoutId).head };
    },
    async operationState(checkoutId) {
      await wait(120);
      return operationOf(find(checkoutId));
    },
    async resolveConflict(checkoutId, path, side, identity, seen) {
      await wait(200);
      const { checkout, merge } = unfinished(checkoutId, seen);
      const clash = merge.clashes.get(path);
      if (!clash || (checkout.working.get(path) ?? null) !== identity) throw new Error(`${path} changed since you looked at it, so nothing was changed.`);
      if (side !== 'file') checkout.working.set(path, side === 'this' ? clash.ours : clash.theirs);
      else if (hasMarkers(checkout, path)) throw new Error(`${path} still has conflict markers.`);
      merge.settled.add(path);
      checkout.lastChanged = now();
      return operationOf(checkout);
    },
    async continueOperation(checkoutId, seen) {
      await wait(350);
      const { checkout, merge } = unfinished(checkoutId, seen);
      if (operationOf(checkout)?.canContinue !== true) throw new Error('Some files are still in conflict.');
      const tree = treeAt(checkout.repository, checkout.head);
      const taken = [...checkout.working].filter(([path]) => !merge.own.has(path));
      const head = commit(checkout, Object.fromEntries(taken.filter(([path, content]) => (tree.get(path) ?? null) !== content)), merge.sourceOid,
        `Merge branch '${merge.source}' into ${checkout.checkout.branch}`);
      for (const [path] of taken) {
        checkout.working.delete(path);
        checkout.untracked.delete(path);
      }
      checkout.merge = undefined;
      move(checkout, head);
      return ended(checkout);
    },
    // Only a rebase has commits to skip, and the demo starts none.
    async skipOperation() {
      throw new Error('There is nothing to skip in a merge.');
    },
    async abortOperation(checkoutId, seen) {
      await wait(300);
      const { checkout, merge } = unfinished(checkoutId, seen);
      restore(merge.undo);
      return ended(checkout);
    },
  };
}
