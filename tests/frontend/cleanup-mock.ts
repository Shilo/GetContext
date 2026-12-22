import type { Page } from '@playwright/test';
import type { Item, Receipt, ResultRow } from '../../src/cleanup-client';

// This transport never touches disk or Git. The native suite exercises the real boundary.
export async function cleanupTransport(page: Page, hold: boolean | 'branches' | 'many' | 'locked' = false) {
  await page.addInitScript((hold) => {
    const project = 'C:\\Projects\\web-app';
    const item: Item = {
      id: 'a', repository: project, path: 'D:\\Work\\navigation', kind: 'worktree', branch: 'feature/navigation',
      oid: '12'.repeat(20), base: 'main', eligible: true, files: 85, bytes: 18231089, partial: false, quiet_secs: 280000,
      updated_secs: null, origin: null, checkout_id: 'agent', related: [], reason: 'Clean, merged and quiet for 24 hours. The branch stays.',
    };
    const managed: Item = { ...item, id: 'b', path: 'C:\\Users\\dev\\.codex\\worktrees\\abcd\\web-app',
      branch: null, base: null, eligible: false, reason: 'Review this folder in the original tool. A session may still use it.',
      origin: { tool: 'Codex', evidence: 'Folder layout suggests this tool', session: null },
      bytes: 1882505216 };
    const build: Item = { ...managed, id: 'c', path: managed.path + '\\node_modules', kind: 'build', eligible: true,
      files: 421, bytes: 1810100224, reason: 'Ignored build files. Windows can compress them in place.' };
    const branches: Item[] = ['t3/remove-alert', 'claude/update-colors'].map((branch, index) => ({
      ...item, id: 'branch' + index, path: project, kind: 'branch', files: 0, bytes: null, branch, checkout_id: null,
      origin: { tool: index ? 'Claude' : 'T3 Code', evidence: 'Branch prefix suggests this tool', session: null },
      updated_secs: 1794016800, reason: 'Merged into main. No folder uses this branch.',
    }));
    if (hold === 'many') {
      for (let i = 0; i < 10; i++) branches.push({ ...branches[0], id: 'last' + i, branch: 'topic/last-' + i });
    }
    const leftover: Item = { ...managed, id: 'd', kind: 'leftover', path: 'D:\\Projects\\old-worktree', repository: '',
      origin: null, oid: null, bytes: 623111, reason: 'No matching Git registration in this scan.' };
    const history: Receipt[] = [];
    let approved: Item[] = [];
    // Native preparation applies builds first, then branches, then worktrees.
    const all = [build, ...branches, item, managed, leftover];
    window.__GETCONTEXT_TEST_CLEANUP__ = {
      scan(send, _selected, metadata, draftCheckouts) {
        const done = Promise.resolve().then(() => {
          send({ event: 'scope', repositories: 2, drives: [
            { drive: 'C:', total: 1e12, available: 40000000000 },
            { drive: 'D:', total: 5e11, available: 234000000000 },
          ] });
          const drafted = draftCheckouts?.includes(item.checkout_id!);
          send({ event: 'checkout', item: drafted
            ? { ...item, eligible: false, reason: 'This worktree has pending feedback.' }
            : item, builds: [] });
          if (hold === true) return;
          if (metadata) {
            managed.origin!.session = 'abcd-1234';
            managed.origin!.evidence = 'This worktree’s Git metadata lists a Codex thread';
          }
          send({ event: 'checkout', item: managed, builds: [build] });
          send({ event: 'checkout', item: leftover, builds: [] });
          if (hold === 'branches') {
            send({ event: 'progress', phase: 'branches', count: 1 });
            return;
          }
          send({ event: 'branches', items: branches });
          send({ event: 'finished', outcome: 'complete' });
        });
        return { done, cancel: async () => send({ event: 'finished', outcome: 'cancelled' }),
          skipBranches: async () => {
            send({ event: 'issue', path: 'Local branches', message: 'Remaining branch checks were skipped.' });
            send({ event: 'finished', outcome: 'complete' });
          },
        };
      },
      prepare: async (ids) => {
        approved = all.filter((item) => item.eligible && ids.includes(item.id));
        window.mock.calls.push(['prepare', ...approved.map((item) => item.id)]);
        return { token: 'reviewed', items: approved };
      },
      dismiss: async (token) => { window.mock.calls.push(['dismiss', token]); },
      apply(token, emit) {
        window.mock.calls.push(['apply', token]);
        const results: ResultRow[] = hold === 'locked'
          ? [{ id: approved[0].id, ok: false, message: 'A build file is in use.' }]
          : approved.slice(0, 2).map((row, i) => ({ id: row.id, ok: i === 0, message: i === 0 ? 'Completed' : 'This folder changed.' }));
        if (results[0]?.ok) history.push({ ...approved[0], at: 1770205000, state: 'completed' });
        for (const result of results) emit(result);
        return { done: Promise.resolve(results), cancel: async () => {} };
      },
      history: async () => history,
      restore: async (id) => { window.mock.calls.push(['restore', id]); },
    };
  }, hold);
}
