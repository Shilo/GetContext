// The demo's branches, discards and changes set aside, all in memory.
import type { BranchClient, LocalBranch, Seen } from '../src/branch-client';
import type { Stash, WorktreeClient } from '../src/worktree-client';
import { oidOf, treeAt, workingContent } from './model';
import type { DemoBranch, DemoCheckout, DemoRepository } from './model';

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const now = () => Math.floor(Date.now() / 1000);

/** What moves with the branch when a folder goes to another one. */
const parked = (checkout: DemoCheckout, name: string): DemoBranch => ({
  name, head: checkout.head, fork: checkout.fork, base: checkout.base, upstream: checkout.upstream,
  ahead: checkout.ahead, behind: checkout.behind, gh: checkout.gh, made: checkout.made,
});

function onto(checkout: DemoCheckout, { name, ...branch }: DemoBranch) {
  Object.assign(checkout, branch, { lastChanged: now() });
  checkout.checkout.branch = name;
}

/** Every commit a branch holds. */
export function reach(repository: DemoRepository, head: string): Set<string> {
  const seen = new Set<string>();
  const next = [head];
  for (let oid = next.pop(); oid; oid = next.pop()) {
    if (seen.has(oid)) continue;
    seen.add(oid);
    next.push(...repository.commits.get(oid)?.parents ?? []);
  }
  return seen;
}

/** Every write says what its button was about, and refuses when that moved on. */
export function expectSeen(checkout: DemoCheckout, seen: Seen) {
  if (checkout.head !== seen.head || checkout.checkout.branch !== seen.branch) {
    throw new Error('This folder changed since you looked. Refresh the review and try again.');
  }
}

export function createWorking(find: (checkoutId: string) => DemoCheckout) {
  const names = (repository: DemoRepository) => [
    ...repository.checkouts.flatMap((item) => item.checkout.branch ?? []), ...repository.branches.map((branch) => branch.name),
  ];

  function nameProblem(repository: DemoRepository, name: string, renamed?: string): string | null {
    if (!name) return 'Enter a name for the branch.';
    if (!/^[^\s~^:?*[\\/.-][^\s~^:?*[\\]*$/.test(name) || /\.\.|\/\/|@\{|\/$|\.$|\.lock$/.test(name)) {
      return `Git does not allow the name "${name}". Use letters, digits, dots, dashes and slashes, without spaces.`;
    }
    const other = names(repository).find((known) => known !== renamed
      && (known.toLowerCase() === name.toLowerCase() || known.startsWith(`${name}/`) || name.startsWith(`${known}/`)));
    if (!other) return null;
    return other.toLowerCase() === name.toLowerCase() ? `A branch named ${other} already exists.`
      : `Git cannot have both ${other} and ${name}, because one name continues the other.`;
  }
  function requireName(repository: DemoRepository, name: string, renamed?: string) {
    const problem = nameProblem(repository, name, renamed);
    if (problem) throw new Error(problem);
  }

  /** Moves the folder, unless an uncommitted file differs between the two commits. */
  function move(checkout: DemoCheckout, target: DemoBranch) {
    const { repository } = checkout;
    const from = treeAt(repository, checkout.head);
    const to = treeAt(repository, target.head);
    const files = [...checkout.working.keys()].filter((path) => from.get(path) !== to.get(path));
    if (files.length) {
      const message = `${files.length === 1 ? files[0] : `${files[0]} and ${files.length - 1} more`} would be overwritten, so nothing changed. Commit your changes or set them aside first.`;
      throw new Error(`blocked:${JSON.stringify({ message, files })}`);
    }
    if (checkout.checkout.branch) repository.branches.push(parked(checkout, checkout.checkout.branch));
    repository.branches = repository.branches.filter((branch) => branch !== target);
    onto(checkout, target);
  }

  const branches: Required<BranchClient> = {
    async branches(checkoutId) {
      await wait(90);
      const { repository, checkout, base } = find(checkoutId);
      const row = (branch: DemoBranch, at?: DemoCheckout): LocalBranch => {
        const commit = repository.commits.get(branch.head)!;
        return {
          name: branch.name, oid: branch.head, subject: commit.subject, committedAt: commit.at,
          upstream: branch.upstream, upstreamGone: false, ahead: branch.upstream ? branch.ahead : 0, behind: branch.behind,
          checkoutId: at?.checkout.id ?? null, checkoutPath: at?.checkout.path ?? null, main: at?.checkout.main ?? false,
        };
      };
      const local = [
        ...repository.checkouts.flatMap((item) => item.checkout.branch ? [row(parked(item, item.checkout.branch), item)] : []),
        ...repository.branches.map((branch) => row(branch)),
      ].sort((a, b) => b.committedAt - a.committedAt);
      const remote = repository.remotes.filter(({ name }) => !names(repository).includes(name)).map(({ name, head }) => {
        const commit = repository.commits.get(head)!;
        return { name, remote: 'origin', oid: head, subject: commit.subject, committedAt: commit.at };
      });
      return { current: checkout.branch, base, local, remote, truncated: false };
    },
    async switchTo(checkoutId, seen, name) {
      await wait(250);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      const target = checkout.repository.branches.find((branch) => branch.name === name);
      if (!target) throw new Error(`The branch ${name} is not here anymore, or another folder has it.`);
      move(checkout, target);
    },
    async create(checkoutId, seen, name, start, switchTo) {
      await wait(200);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      const { repository } = checkout;
      requireName(repository, name);
      const from = start ? [...repository.branches, ...repository.checkouts.map((item) => parked(item, ''))].find((branch) => branch.head === start) : undefined;
      const branch: DemoBranch = { ...from ?? parked(checkout, name), name, base: 'main', upstream: null, ahead: 0, behind: 0, gh: { gh: 'ready', pullRequest: null }, made: [] };
      if (switchTo) move(checkout, branch);
      else repository.branches.push(branch);
    },
    async checkOutRemote(checkoutId, seen, _remote, name) {
      await wait(300);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      requireName(checkout.repository, name);
      const remote = checkout.repository.remotes.find((branch) => branch.name === name);
      if (!remote) throw new Error(`origin/${name} no longer exists here. Fetch and try again.`);
      move(checkout, { ...remote, made: [] });
    },
    async rename(checkoutId, seen, name, newName) {
      await wait(150);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      requireName(checkout.repository, newName, name);
      const other = checkout.repository.branches.find((branch) => branch.name === name);
      if (other) other.name = newName;
      else if (checkout.checkout.branch === name) checkout.checkout.branch = newName;
      else throw new Error(`Another folder has ${name} checked out. Rename it there.`);
    },
    async remove(checkoutId, name, expectedOid, evenIfUnmerged) {
      await wait(200);
      const { repository } = find(checkoutId);
      const branch = repository.branches.find((item) => item.name === name);
      if (!branch || branch.head !== expectedOid) throw new Error(`${name} has new commits or is in use. Look at it again.`);
      const kept = new Set([
        ...repository.branches.filter((item) => item !== branch).map((item) => item.head), ...repository.checkouts.map((item) => item.head),
        ...branch.upstream && !branch.ahead ? [branch.head] : [],
      ].flatMap((head) => [...reach(repository, head)]));
      const commits = [...reach(repository, branch.head)].filter((oid) => !kept.has(oid)).map((oid) => ({ oid, subject: repository.commits.get(oid)!.subject }));
      if (commits.length && !evenIfUnmerged) {
        const message = `${name} has commits that are on no other branch and on no remote. Deleting it removes the last name they have.`;
        throw new Error(`unmerged:${JSON.stringify({ message, commits, more: false })}`);
      }
      repository.branches = repository.branches.filter((item) => item !== branch);
      deleted.set(`${repository.id}\0${name}\0${branch.head}`, branch);
      return { restore: { name, oid: branch.head } };
    },
    async restore(checkoutId, name, oid) {
      await wait(150);
      const { repository } = find(checkoutId);
      requireName(repository, name);
      const branch = deleted.get(`${repository.id}\0${name}\0${oid}`);
      if (!branch) throw new Error('This branch can no longer be restored.');
      repository.branches.push(branch);
    },
    async checkName(checkoutId, name) {
      await wait(60);
      return { problem: nameProblem(find(checkoutId).repository, name) };
    },
  };
  const deleted = new Map<string, DemoBranch>();

  // Discarded files wait here instead of in a Recycle Bin.
  let nextToken = 1;
  const discards = new Map<string, { working: Map<string, string | null>; untracked: string[] }>();

  function takeOut(checkout: DemoCheckout, paths: string[]) {
    const taken = { working: new Map(paths.map((path) => [path, checkout.working.get(path) ?? null])), untracked: paths.filter((path) => checkout.untracked.has(path)) };
    for (const path of paths) {
      checkout.working.delete(path);
      checkout.untracked.delete(path);
      checkout.staged.delete(path);
    }
    checkout.lastChanged = now();
    return taken;
  }
  function putBack(checkout: DemoCheckout, taken: { working: Map<string, string | null>; untracked: string[] }) {
    for (const [path, content] of taken.working) checkout.working.set(path, content);
    for (const path of taken.untracked) checkout.untracked.add(path);
    checkout.lastChanged = now();
  }

  const elsewhere = (what: string) => async () => {
    await wait(120);
    throw new Error(`The live demo has no files on disk. The desktop app ${what}.`);
  };

  let nextStash = 1;
  const dropped = new Map<string, DemoRepository['stashes'][number]>();
  function stashOf(checkout: DemoCheckout, oid: string) {
    const found = checkout.repository.stashes.find(({ entry }) => entry.oid === oid);
    if (!found) throw new Error('This entry is not in the list anymore. Another folder or tool may have restored it.');
    return found;
  }

  const worktree: Required<WorktreeClient> = {
    async discard(checkoutId, seen, files) {
      await wait(250);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      const paths = files.map((file) => file.path);
      const gone = paths.find((path) => !checkout.working.has(path));
      if (gone) throw new Error(`${gone} changed since you looked at it, so nothing was discarded.`);
      const taken = takeOut(checkout, paths);
      const undo = String(nextToken++);
      discards.set(undo, taken);
      return { discarded: paths.length, recycled: [...taken.working.values()].filter((content) => content !== null).length, undo };
    },
    async undoDiscard(checkoutId, token) {
      await wait(200);
      const checkout = find(checkoutId);
      const taken = discards.get(token);
      if (!taken || [...taken.working.keys()].some((path) => checkout.working.has(path))) {
        throw new Error('These files changed since they were discarded, so nothing was restored.');
      }
      discards.delete(token);
      putBack(checkout, taken);
      return { restored: taken.working.size };
    },
    async ignore(checkoutId, path, scope) {
      await wait(150);
      const checkout = find(checkoutId);
      const folder = path.slice(0, path.lastIndexOf('/') + 1);
      const extension = path.slice(path.lastIndexOf('.'));
      const rule = scope === 'file' ? `/${path}` : scope === 'folder' ? `/${folder}` : `*${extension}`;
      const before = workingContent(checkout, '.gitignore');
      const matches = (other: string) => scope === 'file' ? other === path : scope === 'folder' ? other.startsWith(folder) : other.endsWith(extension);
      for (const other of [...checkout.untracked].filter(matches)) {
        checkout.untracked.delete(other);
        checkout.working.delete(other);
      }
      if (before === null) checkout.untracked.add('.gitignore');
      checkout.working.set('.gitignore', `${before ?? ''}${rule}\n`);
      checkout.lastChanged = now();
    },
    openInEditor: elsewhere('opens this file in your editor'),
    reveal: elsewhere('shows this file in Explorer'),
    async stashes(checkoutId) {
      await wait(60);
      return find(checkoutId).repository.stashes.map(({ entry }) => ({ ...entry }));
    },
    async stash(checkoutId, seen, message) {
      await wait(250);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      if (!checkout.working.size) throw new Error('There are no changes to set aside.');
      const taken = takeOut(checkout, [...checkout.working.keys()]);
      const entry: Stash = {
        oid: oidOf(`stash\0${nextStash++}`), message: message ?? 'Set aside', branch: checkout.checkout.branch,
        createdAt: now(), files: taken.working.size, app: true,
      };
      checkout.repository.stashes.unshift({ entry, ...taken });
      return { oid: entry.oid };
    },
    async applyStash(checkoutId, seen, oid) {
      await wait(250);
      const checkout = find(checkoutId);
      expectSeen(checkout, seen);
      const found = stashOf(checkout, oid);
      const inWay = [...found.working.keys()].filter((path) => checkout.working.has(path));
      if (inWay.length) {
        throw new Error(`The changes set aside do not fit here right now, so nothing changed. Commit, discard or move these files first:\n\n${inWay.join('\n')}`);
      }
      putBack(checkout, found);
      checkout.repository.stashes.splice(checkout.repository.stashes.indexOf(found), 1);
      return { kept: false };
    },
    async dropStash(checkoutId, oid) {
      await wait(120);
      const checkout = find(checkoutId);
      const found = stashOf(checkout, oid);
      checkout.repository.stashes.splice(checkout.repository.stashes.indexOf(found), 1);
      dropped.set(oid, found);
      return { restore: oid };
    },
    async restoreStash(checkoutId, oid) {
      await wait(120);
      const found = dropped.get(oid);
      if (!found) throw new Error('This entry is not in the repository anymore, so it cannot be restored.');
      dropped.delete(oid);
      find(checkoutId).repository.stashes.unshift(found);
    },
  };

  return { branches, worktree };
}
