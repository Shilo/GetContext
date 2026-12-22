// The demo's history search, commit actions, new repositories and publishing, all in memory.
import type { CreatedRepository, SetupClient } from '../src/client';
import type { HistoryClient, WebTarget } from '../src/history-client';
import { bytesOf, textOf } from '../src/review-client';
import type { CommitRow } from '../src/review-client';
import { addCheckout, createCommit, newRepository, treeAt } from './model';
import type { Commit, DemoCheckout, DemoRepository, Files } from './model';

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const now = () => Math.floor(Date.now() / 1000);
const PAGE = 50;

export interface DemoHost {
  find(checkoutId: string): DemoCheckout;
  rowOf(commit: Commit): CommitRow;
  /** Adds a new repository's folder to the list. */
  add(path: string, create: (rootId: number) => DemoRepository): CreatedRepository;
  /** A repository at this path or around it. */
  around(path: string): string | undefined;
}

/** The commit's change of a file, if it has one. */
const touches = (commit: Commit, path: string) => path in commit.files || commit.excerpts.some((item) => item.path === path);

/** The commits behind `head`, newest first. */
function line(repository: DemoRepository, head: string): Commit[] {
  const commits: Commit[] = [];
  for (let commit = repository.commits.get(head); commit; commit = repository.commits.get(commit.parents[0] ?? '')) commits.push(commit);
  return commits;
}

/** Commits made here that were not pushed. */
const unpushed = (checkout: DemoCheckout) => {
  const { made, ahead } = checkout;
  return new Set((checkout.hasRemote ? made.slice(Math.max(0, made.length - ahead)) : made).map((commit) => commit.oid));
};

export function createHistory({ find, rowOf, add, around }: DemoHost) {
  const website = (checkout: DemoCheckout) => checkout.hasRemote ? checkout.repository.remote.replace(/\.git$/, '') : null;

  const history: Required<HistoryClient> = {
    async search(checkoutId, { text, path }, tip, offset) {
      await wait(180);
      const checkout = find(checkoutId);
      const commits = line(checkout.repository, tip ?? checkout.head);
      const wanted = text?.trim().toLowerCase();
      const file = path && textOf(path);
      const matches = commits.filter((commit) => (!file || touches(commit, file))
        && (!wanted || commit.message.toLowerCase().includes(wanted) || commit.author.toLowerCase().includes(wanted)
          || (/^[0-9a-f]{4,}$/.test(wanted) && commit.oid.startsWith(wanted))));
      const from = offset ?? 0;
      return {
        tip: tip ?? (checkout.head || null),
        commits: matches.slice(from, from + PAGE).map((commit) => ({ ...rowOf(commit), path: file ? bytesOf(file) : null, old_path: null })),
        next_offset: from + PAGE < matches.length ? from + PAGE : null, cut: false, searched: commits.length,
      };
    },
    async details(checkoutId, oid) {
      await wait(90);
      const checkout = find(checkoutId);
      const commit = checkout.repository.commits.get(oid);
      if (!commit) throw new Error('This commit is not in the repository anymore.');
      const published = checkout.hasRemote && !unpushed(checkout).has(oid);
      const site = website(checkout);
      return {
        body: rowOf(commit).body ?? '', committerName: commit.author, committedAt: commit.at, parents: commit.parents, refs: [],
        published, isHead: checkout.head === oid, webUrl: published && site ? `${site}/commit/${oid}` : null,
      };
    },
    async revert(checkoutId, seen, oid) {
      await wait(350);
      const checkout = find(checkoutId);
      if ((checkout.head || null) !== seen.head || checkout.checkout.branch !== seen.branch) {
        throw new Error('This folder changed since you looked. Refresh the review and try again.');
      }
      const { repository } = checkout;
      const commit = repository.commits.get(oid);
      if (!commit) throw new Error('This commit is not in the repository anymore.');
      const paths = Object.keys(commit.files);
      // Older sample commits hold only parts of their files, so nothing can be taken back from them.
      if (!paths.length) throw new Error('The live demo can revert only the commits a branch added. The desktop app can revert this one too.');
      const head = treeAt(repository, checkout.head);
      const parent = treeAt(repository, commit.parents[0] ?? null);
      const after = treeAt(repository, oid);
      const inWay = paths.filter((path) => checkout.working.has(path));
      if (inWay.length) {
        const message = 'Uncommitted changes are in these files, so nothing was reverted. Commit your changes or set them aside first.';
        throw new Error(`blocked:${JSON.stringify({ message, files: inWay })}`);
      }
      const later = paths.filter((path) => head.get(path) !== after.get(path));
      if (later.length) throw new Error('Later commits changed the same files. The live demo can’t resolve conflicts, so nothing was reverted.');
      const files: Files = Object.fromEntries(paths.map((path) => [path, parent.get(path) ?? null]));
      const made = createCommit(repository, checkout.head, {
        subject: `Revert "${commit.subject}"`, body: `This reverts commit ${oid}.`, at: now(), files,
      });
      Object.assign(checkout, { head: made.oid, ahead: checkout.ahead + 1, lastChanged: now() });
      checkout.made.push(made);
      return { state: 'done', head: made.oid };
    },
    async links(checkoutId) {
      await wait(40);
      const checkout = find(checkoutId);
      const repository = website(checkout);
      const branch = checkout.upstream?.replace(/^origin\//, '');
      return { repository, branch: repository && branch ? `${repository}/tree/${branch}` : null };
    },
    async openWeb(checkoutId, target) {
      await wait(150);
      find(checkoutId);
      const what: Record<WebTarget['kind'], string> = { repository: 'the repository', branch: 'this branch', commit: 'this commit', file: 'this file' };
      throw new Error(`The live demo doesn’t open GitHub. In the desktop app, this opens ${what[target.kind]} in your browser.`);
    },
  };

  const setup: Required<SetupClient> = {
    async folderKind(path) {
      await wait(60);
      const inside = around(path) ?? null;
      const repository = inside?.toLowerCase() === path.toLowerCase();
      return {
        repository, empty: true, inside: repository ? null : inside,
        problem: repository ? 'This folder already is a repository. Add it instead of creating one.'
          : inside ? `This folder is inside the repository ${inside}. Choose a folder outside it.` : null,
      };
    },
    async createRepository(folder, name) {
      await wait(300);
      if (!/^[a-z]:\\[^\\]/i.test(folder)) throw new Error('This is a whole drive. Choose or create a folder for the project.');
      const path = name ? `${folder.replace(/\\+$/, '')}\\${name}` : folder.replace(/\\+$/, '');
      const { problem } = await setup.folderKind(path);
      if (problem) throw new Error(problem);
      return add(path, (rootId) => {
        const repository = newRepository(`new-${rootId}`, path.slice(path.lastIndexOf('\\') + 1), path, '');
        repository.rootIds = [rootId];
        const checkout = addCheckout(repository, {
          id: `new-${rootId}-main`, path, branch: 'main', tool: null, main: true, head: '', fork: '', base: null, lastChanged: now(), upstream: null,
        });
        checkout.hasRemote = false;
        return repository;
      });
    },
    async publishTarget(checkoutId) {
      await wait(250);
      return { account: 'example', host: 'github.com', suggestedName: find(checkoutId).repository.name.replace(/[^\w.-]+/g, '-') };
    },
    async publishRepository(checkoutId, seen, name) {
      await wait(1200);
      const checkout = find(checkoutId);
      if (!checkout.head) throw new Error('There is nothing to publish yet. Make the first commit, then try again.');
      if (checkout.head !== seen.head) throw new Error('The branch moved. Nothing was published.');
      checkout.repository.remote = `https://github.com/example/${name}.git`;
      for (const item of checkout.repository.checkouts) item.hasRemote = true;
      Object.assign(checkout, { upstream: `origin/${checkout.checkout.branch}`, ahead: 0, behind: 0, fork: checkout.head });
      return { url: `https://github.com/example/${name}` };
    },
  };

  return { history, setup };
}
