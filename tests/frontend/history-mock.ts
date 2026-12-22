import type { Page } from '@playwright/test';
import type { FoundCommit, HistorySearchPage } from '../../src/history-client';
import type { PublishTarget } from '../../src/client';

/** The ID the flow's fakes give a commit with this subject. */
export const oidOf = (subject: string) => Array.from(subject, (letter) => (letter.charCodeAt(0) % 16).toString(16)).join('').padEnd(40, '0').slice(0, 40);

export interface HistoryOptions {
  /** Answers to searches, by the text or the file asked for, in order. The last one repeats. */
  pages?: Record<string, (Partial<Omit<HistorySearchPage, 'commits'>> & { subjects: string[]; path?: string })[]>;
  /** Subjects of commits a remote has. */
  published?: string[];
  /** Null for a repository without a website. */
  site?: string | null;
  /** The files a revert would conflict in. */
  conflicts?: string[];
  target?: PublishTarget;
}

/** Fakes for history, links and setup, over openFlow's. Call it before openFlow. */
export async function mockHistory(page: Page, options: HistoryOptions = {}) {
  await page.addInitScript((options) => {
    const encode = (text: string) => Array.from(new TextEncoder().encode(text));
    const oidOf = (subject: string) => Array.from(subject, (letter) => (letter.charCodeAt(0) % 16).toString(16)).join('').padEnd(40, '0').slice(0, 40);
    const now = Math.floor(Date.now() / 1000);
    const asked = new Map<string, number>();
    const flow = () => window.flow;
    const act = async (name: string, ...args: unknown[]) => {
      flow().calls.push([name, ...args]);
      const failure = flow().fail[name];
      delete flow().fail[name];
      if (failure !== undefined) throw failure;
    };
    const site = options.site === undefined ? 'https://github.com/fixture/web' : options.site;
    window.__GETCONTEXT_TEST_HISTORY__ = {
      search: async (id, { text, path }, tip, offset) => {
        const file = path && new TextDecoder().decode(Uint8Array.from(path));
        await act('search', id, text, file, tip, offset);
        const key = text ?? file ?? '';
        const pages = options.pages?.[key] ?? [{ subjects: [] }];
        const turn = asked.get(key) ?? 0;
        asked.set(key, turn + 1);
        const { subjects, path: name, ...page } = pages[Math.min(turn, pages.length - 1)];
        const commits: FoundCommit[] = subjects.map((subject, index) => ({
          oid: oidOf(subject), parents: ['5'.repeat(40)], author_name: 'Robin', author_email: '', authored_at: now - (index + 1) * 7200, subject,
          path: name ? encode(name) : path, old_path: null,
        }));
        return { tip: 'a'.repeat(40), commits, next_offset: null, cut: false, searched: 100, ...page };
      },
      details: async (id, oid) => {
        const published = (options.published ?? []).some((subject) => oidOf(subject) === oid);
        return { body: 'Why it was made.', committerName: 'Sam', committedAt: now, parents: ['5'.repeat(40)], refs: [], published,
          isHead: flow().checkouts[id].status.head === oid, webUrl: published && site ? `${site}/commit/${oid}` : null };
      },
      revert: async (id, seen, oid, allowConflicts = false) => {
        await act('revert', id, seen, oid, allowConflicts);
        if (options.conflicts && !allowConflicts) {
          throw `conflicts:${JSON.stringify({ message: 'This revert would conflict.', files: options.conflicts })}`;
        }
        if (options.conflicts) return { state: 'conflicts', head: seen.head ?? '' };
        const { status, commits } = flow().checkouts[id];
        const head = oidOf('Revert');
        flow().change(id, { head, ahead: status.ahead + 1 }, { commits: ['Revert', ...commits] });
        return { state: 'done', head };
      },
      links: async (id) => {
        const { upstream } = flow().checkouts[id].status;
        return { repository: site, branch: site && upstream ? `${site}/tree/${upstream.replace('origin/', '')}` : null };
      },
      openWeb: async (id, target) => { await act('openWeb', id, target); },
    };

    window.__GETCONTEXT_TEST_SETUP__ = {
      folderKind: async (path) => {
        await act('folderKind', path);
        return { repository: false, empty: false, inside: null, problem: path === 'C:\\' ? 'This is a whole drive. Choose or create a folder for the project.' : null };
      },
      createRepository: async (path, name) => {
        await act('createRepository', path, name);
        const at = name ? `${path}\\${name}` : path;
        const checkout = { id: 'new', path: at, branch: 'main', head: null, main: true, locked: false, available: true, tool: null };
        const root = { id: 2, path: at };
        const repository = { id: 'new', name: at.slice(at.lastIndexOf('\\') + 1), path: at, rootIds: [2], available: true, hidden: false, checkouts: [checkout] };
        flow().checkouts.new = { base: null, commits: [], status: { branch: 'main', head: null, upstream: null, ahead: 0, behind: 0, hasRemote: false,
          operation: null, locked: false, upstreamGone: false, publish: false, stashCount: 0, files: [{ path: 'index.html', index: '?', worktree: '?', kind: 'untracked' }] } };
        flow().repositories = [...flow().repositories, repository];
        return { root, repository };
      },
      publishTarget: async (id) => {
        await act('publishTarget', id);
        return options.target ?? { account: 'fixture', host: 'github.com', suggestedName: 'web' };
      },
      publishRepository: async (id, seen, name, visibility, description) => {
        await act('publishRepository', id, seen.branch, name, visibility, description);
        flow().change(id, { hasRemote: true, upstream: `origin/${seen.branch}`, ahead: 0 });
        return { url: `https://github.com/fixture/${name}` };
      },
    };
  }, options);
}

/** Runs a command from the palette. */
export async function command(page: Page, name: string) {
  await page.keyboard.press('Control+k');
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
}
