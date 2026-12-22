// "Free up space" in the demo: two drives, merged agent worktrees with build
// folders, a few merged branches and one folder no Git registration claims.
// Applying a selection changes only this in-memory picture.
import { formatBytes } from '../src/cleanup-client';
import type { CleanupUpdate, Drive, Item, Receipt, ResultRow } from '../src/cleanup-client';
import { daysAgo, hoursAgo, oidOf } from './model';
import type { DemoRepository } from './model';

type CleanupClient = NonNullable<Window['__GETCONTEXT_TEST_CLEANUP__']>;

const MiB = 1024 ** 2;
const GiB = 1024 ** 3;
const HOUR = 3600;
const DAY = 24 * HOUR;

const wait = (min: number, max = min) => new Promise<void>((resolve) => setTimeout(resolve, min + Math.random() * (max - min)));
const now = () => Math.floor(Date.now() / 1000);

const REASONS = {
  main: 'Main project folder. Always kept.',
  open: 'Open in this app. Switch to another folder before cleaning it up.',
  tool: 'Review this folder in the original tool. A session may still use it.',
  recent: 'Files changed in the past 24 hours or their age is unknown.',
  merged: 'Clean, merged and quiet for 24 hours. The branch stays.',
  feedback: 'This worktree has pending feedback. Review its notes or draft before removing it.',
  inside: 'Included in the worktree above.',
  build: 'Ignored build files. Windows can compress them in place.',
  compressed: 'No eligible uncompressed files larger than 4 KiB.',
  branch: 'Merged into main. No folder uses this branch.',
  leftover: 'No matching Git registration in this scan. Check the original project or agent before moving anything.',
};

/** A checkout as the scan measures it, with the build folders inside. */
interface Folder {
  checkoutId: string;
  bytes: number;
  files: number;
  /** Seconds since the last file change. */
  quiet: number;
  origin?: { tool: string; session: string };
  /** Merged and clean: the worktree itself can go. */
  merged?: boolean;
  builds: { name: string; bytes: number; files: number; compressed?: boolean }[];
}

const folders: Folder[] = [
  { checkoutId: 'storefront-main', bytes: 1.86 * GiB, files: 41_906, quiet: 5 * HOUR,
    builds: [{ name: 'node_modules', bytes: 1.71 * GiB, files: 40_118 }, { name: 'dist', bytes: 21.4 * MiB, files: 46 }] },
  { checkoutId: 'storefront-checkout-redesign', bytes: 1.79 * GiB, files: 40_377, quiet: 240, origin: { tool: 'Claude', session: '6f2d1c' },
    builds: [{ name: 'node_modules', bytes: 1.74 * GiB, files: 40_204 }] },
  { checkoutId: 'storefront-fix-cart-totals', bytes: 1.77 * GiB, files: 40_311, quiet: 3.4 * HOUR, origin: { tool: 'Codex', session: '019a7f3a' },
    builds: [{ name: 'node_modules', bytes: 1.72 * GiB, files: 40_150 }] },
  { checkoutId: 'storefront-search-filters', bytes: 1.75 * GiB, files: 40_288, quiet: 26 * 60, origin: { tool: 'T3 Code', session: 't3-5c1e9a02' },
    builds: [{ name: 'node_modules', bytes: 1.71 * GiB, files: 40_118 }] },
  { checkoutId: 'storefront-product-gallery', bytes: 1.66 * GiB, files: 39_842, quiet: 2 * DAY, origin: { tool: 'Claude', session: '3a90e4' },
    builds: [{ name: 'node_modules', bytes: 1.62 * GiB, files: 39_660 }, { name: 'dist', bytes: 19.8 * MiB, files: 44 }] },
  { checkoutId: 'storefront-image-alt', bytes: 1.61 * GiB, files: 39_517, quiet: 2.2 * DAY, origin: { tool: 'Codex', session: '019a6b20' },
    builds: [{ name: 'node_modules', bytes: 1.58 * GiB, files: 39_402 }] },
  { checkoutId: 'storefront-promo-banner', bytes: 1.52 * GiB, files: 38_870, quiet: 9 * DAY, merged: true,
    builds: [{ name: 'node_modules', bytes: 1.48 * GiB, files: 38_701 }] },
  { checkoutId: 'api-main', bytes: 512 * MiB, files: 9_214, quiet: 38 * 60, builds: [{ name: 'node_modules', bytes: 488 * MiB, files: 9_102 }] },
  { checkoutId: 'api-rate-limits', bytes: 508 * MiB, files: 9_190, quiet: 15 * 60, origin: { tool: 'Claude', session: 'b81c47' },
    builds: [{ name: 'node_modules', bytes: 488 * MiB, files: 9_102 }] },
  { checkoutId: 'api-healthcheck', bytes: 503 * MiB, files: 9_160, quiet: 3.5 * DAY, origin: { tool: 'T3 Code', session: 't3-81be22d0' },
    builds: [{ name: 'node_modules', bytes: 486 * MiB, files: 9_088 }] },
  { checkoutId: 'api-retry-queue', bytes: 655 * MiB, files: 11_420, quiet: 12 * DAY, merged: true,
    builds: [{ name: 'node_modules', bytes: 631 * MiB, files: 11_270 }] },
  { checkoutId: 'design-tokens-main', bytes: 38.2 * MiB, files: 1_204, quiet: 1.2 * HOUR, builds: [{ name: 'node_modules', bytes: 37.6 * MiB, files: 1_180 }] },
];

interface BranchSeed { repository: string; branch: string; tool?: string; mergedAt: number }

const branchSeeds: BranchSeed[] = [
  { repository: 'storefront', branch: 'claude/cart-badge', tool: 'Claude', mergedAt: daysAgo(6) },
  { repository: 'storefront', branch: 'codex/lazy-images', tool: 'Codex', mergedAt: daysAgo(4) },
  { repository: 'storefront', branch: 't3/footer-links', tool: 'T3 Code', mergedAt: daysAgo(3) },
  { repository: 'storefront', branch: 'feature/newsletter-form', mergedAt: daysAgo(6) },
  { repository: 'api', branch: 'claude/revoked-keys', tool: 'Claude', mergedAt: daysAgo(4) },
  { repository: 'api', branch: 'fix/empty-orders', mergedAt: hoursAgo(20) },
];

export function createCleanup(deps: { repositories: () => DemoRepository[]; removeCheckout: (id: string) => void }): Required<CleanupClient> {
  const drives: Drive[] = [
    { drive: 'C:', total: 1_000_202_273_280, available: 51_874_011_136 },
    { drive: 'D:', total: 2_000_381_014_016, available: 1_214_036_221_952 },
  ];
  const compressed = new Set<string>();
  const removed = new Set<string>();
  const branches = new Map(branchSeeds.map((seed) => [`branch:${seed.repository}:${seed.branch}`, seed]));
  const history: Receipt[] = [
    { id: 'branch:storefront:claude/wishlist-icon', kind: 'branch', path: 'C:\\Code\\storefront', branch: 'claude/wishlist-icon',
      oid: oidOf('claude/wishlist-icon'), at: daysAgo(3), detail: 'Deleted. Its last commit is on main.', state: 'completed' },
    { id: 'worktree:holiday-sale', kind: 'worktree', path: 'D:\\worktrees\\storefront\\holiday-sale', branch: 'feature/holiday-sale',
      oid: oidOf('feature/holiday-sale'), at: daysAgo(6), detail: 'Removed 1.4 GiB. The branch stays.', state: 'completed' },
  ];
  let latest: Item[] = [];
  const reviews = new Map<string, Item[]>();
  let nextToken = 1;

  const driveOf = (path: string) => drives.find((drive) => path.toUpperCase().startsWith(drive.drive));
  const free = (path: string, bytes: number) => {
    const drive = driveOf(path);
    if (drive) drive.available += Math.round(bytes);
  };

  /** What one scan finds, given the app's current checkout and folders with pending feedback. */
  function survey(selected: string | undefined, sessions: boolean, feedback: string[]) {
    const repositories = deps.repositories();
    const checkouts = new Map(repositories.flatMap((repository) => repository.checkouts.map((item) => [item.checkout.id, { item, repository }] as const)));
    const found: { item: Item; builds: Item[] }[] = [];
    for (const folder of folders) {
      const entry = checkouts.get(folder.checkoutId);
      if (!entry || removed.has(folder.checkoutId)) continue;
      const { item: checkout, repository } = entry;
      const path = checkout.checkout.path;
      const blocked = checkout.checkout.main ? REASONS.main
        : folder.checkoutId === selected ? REASONS.open
          : folder.quiet < DAY ? REASONS.recent : undefined;
      const eligible = !blocked && Boolean(folder.merged) && !feedback.includes(folder.checkoutId);
      const item: Item = {
        id: `checkout:${folder.checkoutId}`, kind: checkout.checkout.main ? 'repository' : 'worktree', repository: repository.path, path,
        branch: checkout.checkout.branch, oid: checkout.head, base: checkout.checkout.main ? null : 'main',
        bytes: Math.round(folder.bytes), files: folder.files, partial: false, quiet_secs: Math.round(folder.quiet),
        updated_secs: now() - Math.round(folder.quiet),
        origin: folder.origin ? {
          tool: folder.origin.tool,
          evidence: sessions && folder.origin.tool === 'Codex' ? 'This worktree’s Git metadata lists a Codex thread' : 'Folder layout suggests this tool',
          session: sessions && folder.origin.tool === 'Codex' ? folder.origin.session : null,
        } : null,
        eligible,
        reason: blocked ?? (folder.origin ? REASONS.tool : feedback.includes(folder.checkoutId) ? REASONS.feedback : REASONS.merged),
        checkout_id: folder.checkoutId, related: [],
      };
      const builds = folder.builds.map((build): Item => {
        const id = `build:${folder.checkoutId}:${build.name}`;
        const done = compressed.has(id);
        return {
          ...item, id, kind: 'build', path: `${path}\\${build.name}`, bytes: Math.round(build.bytes), files: build.files,
          eligible: !blocked && !eligible && !done,
          reason: blocked ?? (eligible ? REASONS.inside : done ? REASONS.compressed : REASONS.build),
        };
      });
      found.push({ item, builds });
    }
    const leftover: Item = {
      id: 'leftover:checkout-v1', kind: 'leftover', repository: '', path: 'D:\\worktrees\\storefront\\checkout-v1', branch: null, oid: null,
      base: null, bytes: Math.round(864 * MiB), files: 21_870, partial: false, quiet_secs: 41 * DAY, updated_secs: daysAgo(41), origin: null,
      eligible: false, reason: REASONS.leftover, checkout_id: null, related: [],
    };
    found.push({ item: leftover, builds: [] });
    const branchItems = [...branches].flatMap(([id, seed]): Item[] => {
      const repository = repositories.find((item) => item.id === seed.repository);
      if (!repository) return [];
      return [{
        id, kind: 'branch', repository: repository.path, path: repository.path, branch: seed.branch, oid: oidOf(seed.branch), base: 'main',
        bytes: null, files: 0, partial: false, quiet_secs: now() - seed.mergedAt, updated_secs: seed.mergedAt,
        origin: seed.tool ? { tool: seed.tool, evidence: 'Possible match from the branch prefix alone', session: null } : null,
        eligible: true, reason: REASONS.branch, checkout_id: null, related: [],
      }];
    });
    return { repositories: repositories.length, found, branchItems };
  }

  return {
    scan(onUpdate, selectedCheckout, matchSessions = false, draftCheckouts = []) {
      let finished = false;
      let skip = false;
      const send = (update: CleanupUpdate) => {
        if (finished) return;
        if (update.event === 'finished') finished = true;
        onUpdate(update);
      };
      const done = (async () => {
        const { repositories, found, branchItems } = survey(selectedCheckout, matchSessions, draftCheckouts);
        latest = [...found.flatMap(({ item, builds }) => [item, ...builds]), ...branchItems];
        await wait(150);
        send({ event: 'scope', repositories, drives: drives.map((drive) => ({ ...drive })) });
        send({ event: 'progress', phase: 'repositories', count: repositories });
        for (const { item, builds } of found) {
          await wait(90, 200);
          send({ event: 'checkout', item, builds });
        }
        send({ event: 'progress', phase: 'branches', count: branchItems.length });
        await wait(350, 550);
        if (skip) return;
        send({ event: 'branches', items: branchItems });
        send({ event: 'finished', outcome: 'complete' });
      })();
      return {
        done,
        cancel: async () => send({ event: 'finished', outcome: 'cancelled' }),
        skipBranches: async () => {
          skip = true;
          send({ event: 'issue', path: 'Local branches', message: 'Remaining branch checks were skipped. Only fully checked items are shown.' });
          send({ event: 'finished', outcome: 'complete' });
        },
      };
    },
    async prepare(ids) {
      await wait(250, 450);
      // Builds first, then branches, then worktrees, as the desktop app applies them.
      const order = { build: 0, branch: 1, worktree: 2 } as Record<string, number>;
      const items = latest.filter((item) => item.eligible && ids.includes(item.id)).sort((a, b) => order[a.kind] - order[b.kind]);
      const token = `review-${nextToken++}`;
      reviews.set(token, items);
      return { token, items };
    },
    dismiss: async (token) => { reviews.delete(token); },
    apply(token, onResult) {
      const items = reviews.get(token) ?? [];
      reviews.delete(token);
      let stopped = false;
      const done = (async () => {
        const results: ResultRow[] = [];
        for (const item of items) {
          if (stopped) break;
          await wait(item.kind === 'branch' ? 250 : 700, item.kind === 'branch' ? 400 : 1200);
          let message: string;
          if (item.kind === 'build') {
            const saved = (item.bytes ?? 0) * (0.38 + Math.random() * 0.1);
            compressed.add(item.id);
            free(item.path, saved);
            message = `Compressed ${item.files.toLocaleString('en-US')} files. Saved ${formatBytes(saved)}.`;
          } else if (item.kind === 'worktree') {
            removed.add(item.checkout_id!);
            free(item.path, item.bytes ?? 0);
            deps.removeCheckout(item.checkout_id!);
            message = `Removed ${formatBytes(item.bytes ?? 0)}. The branch stays.`;
          } else {
            branches.delete(item.id);
            message = 'Deleted. Its last commit is on main.';
          }
          const row = { id: item.id, ok: true, message };
          results.push(row);
          history.unshift({ id: item.id, kind: item.kind, path: item.path, branch: item.branch, oid: item.oid, at: now(), detail: message, state: 'completed' });
          onResult(row);
        }
        return results;
      })();
      return { done, cancel: async () => { stopped = true; } };
    },
    history: async (offset) => {
      await wait(120, 220);
      return history.slice(offset, offset + 50);
    },
    async restore(id) {
      await wait(400, 600);
      const receipt = history.find((item) => item.id === id);
      if (!receipt || receipt.kind !== 'branch' || !receipt.branch) throw 'Only deleted branches can be restored.';
      const repository = deps.repositories().find((item) => item.path === receipt.path);
      if (repository) branches.set(id, { repository: repository.id, branch: receipt.branch, mergedAt: receipt.at });
      receipt.state = 'restored';
    },
  };
}
