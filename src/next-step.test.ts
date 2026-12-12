import { describe, expect, it } from 'vitest';
import type { CheckoutStatus, FileChange } from './client';
import { ENABLE_PULL_REQUESTS, isWriting, nextStep, SETTLE_MS } from './next-step';
import type { StepInput } from './next-step';
import { noticed, splitDraft, withNotice } from './next-step-client';
import type { PullRequest } from './next-step-client';

const file = (path: string, kind: FileChange['kind'] = 'ordinary'): FileChange => ({ path, index: '', worktree: 'M', kind });
const status = (change: Partial<CheckoutStatus> = {}): CheckoutStatus => ({
  branch: 't3/cart', head: 'a'.repeat(40), upstream: null, ahead: 0, behind: 0, hasRemote: true, operation: null, files: [], ...change,
});
const pullRequest: PullRequest = { number: 12, title: 'Cart', body: '', url: 'https://github.com/o/r/pull/12', state: 'OPEN', draft: false, checks: 'Checks passing' };
const input = (change: Partial<StepInput> = {}): StepInput => ({
  status: status(), branchCommits: 2, unread: 0, base: 'main', writing: false, anyway: false, tool: 'T3 Code',
  gh: { gh: 'ready', pullRequest: null }, ...change,
});

describe('the next step', () => {
  it('commits uncommitted files, counting a path once', () => {
    const files = [file('a.ts'), { ...file('a.ts'), index: 'M', worktree: '' }, file('b.ts', 'untracked')];
    expect(nextStep(input({ status: status({ files }) }))).toEqual({ kind: 'commit', files: 2 });
  });

  it('waits while an agent is still writing, until Commit anyway', () => {
    const files = [file('a.ts')];
    expect(nextStep(input({ status: status({ files }), writing: true }))).toEqual({ kind: 'writing', tool: 'T3 Code', files: 1 });
    expect(nextStep(input({ status: status({ files }), writing: true, anyway: true }))).toEqual({ kind: 'commit', files: 1 });
    // With nothing to commit, writing does not hold anything back.
    expect(nextStep(input({ writing: true })).kind).toBe('pullRequest');
  });

  it('opens a pull request for committed work on its own branch, saying what is not reviewed', () => {
    expect(nextStep(input({ unread: 3 }))).toEqual({ kind: 'pullRequest', commits: 2, unread: 3, push: true });
    // Already pushed: the pull request still opens, with nothing to push.
    expect(nextStep(input({ status: status({ upstream: 'origin/t3/cart', ahead: 0 }) })))
      .toEqual({ kind: 'pullRequest', commits: 2, unread: 0, push: false });
  });

  it('shows an open pull request with its number and checks', () => {
    expect(nextStep(input({ gh: { gh: 'ready', pullRequest } }))).toEqual({ kind: 'open', pullRequest });
    // A merged one is not a next step.
    expect(nextStep(input({ gh: { gh: 'ready', pullRequest: { ...pullRequest, state: 'MERGED' } } })).kind).toBe('pullRequest');
  });

  it('ends at Push, and says how to enable pull requests, without gh', () => {
    for (const gh of [{ gh: 'missing' }, { gh: 'signedOut' }] as const) {
      expect(nextStep(input({ gh }))).toEqual({ kind: 'push', commits: 2, enable: ENABLE_PULL_REQUESTS });
      expect(nextStep(input({ gh, status: status({ upstream: 'origin/t3/cart', ahead: 1 }) })))
        .toEqual({ kind: 'push', commits: 1, enable: ENABLE_PULL_REQUESTS });
      expect(nextStep(input({ gh, status: status({ upstream: 'origin/t3/cart', ahead: 0 }) }))).toEqual({ kind: 'none' });
    }
  });

  it('pushes the main folder’s commits', () => {
    const main = status({ branch: 'main', upstream: 'origin/main', ahead: 3 });
    expect(nextStep(input({ status: main, base: null, branchCommits: 0 }))).toEqual({ kind: 'push', commits: 3 });
    expect(nextStep(input({ status: { ...main, ahead: 0 }, base: null, branchCommits: 0 }))).toEqual({ kind: 'none' });
  });

  it('holds back during an operation, on no branch, and with conflicts', () => {
    expect(nextStep(input({ status: status({ operation: 'merge', files: [file('a')] }) })).kind).toBe('blocked');
    expect(nextStep(input({ status: status({ branch: null, files: [file('a')] }) })).kind).toBe('blocked');
    expect(nextStep(input({ status: status({ files: [file('a'), file('b', 'conflict')] }) })).kind).toBe('blocked');
    expect(nextStep(input({ status: status({ files: [file('b', 'conflict')] }) })).kind).toBe('blocked');
    expect(nextStep(input({ status: status({ hasRemote: false }) }))).toEqual({ kind: 'none' });
  });

  it('counts recent file events as writing for a while', () => {
    expect(isWriting(undefined, 1000)).toBe(false);
    expect(isWriting(1000, 1000 + SETTLE_MS - 1)).toBe(true);
    expect(isWriting(1000, 1000 + SETTLE_MS)).toBe(false);
  });

  it('splits a draft into a title and a body', () => {
    expect(splitDraft('Add login\r\n\r\nWhy:\nUsers asked.\n')).toEqual({ title: 'Add login', body: 'Why:\nUsers asked.' });
    expect(splitDraft('Only a title')).toEqual({ title: 'Only a title', body: '' });
  });
});

describe('accepted notices', () => {
  it('remember each route separately, newest last, and match keys exactly', () => {
    let list = withNotice(undefined, 'claude-subscription');
    list = withNotice(list, 'codex-chatgpt');
    list = withNotice(list, 'claude-subscription');
    expect(list).toBe('codex-chatgpt\nclaude-subscription');
    expect(noticed(list, 'codex-chatgpt')).toBe(true);
    expect(noticed(list, 'codex')).toBe(false);
    expect(noticed('Claude Code', 'claude-subscription')).toBe(false);
    for (let i = 0; i < 12; i += 1) list = withNotice(list, `api:openai:m${i}`);
    expect(list.split('\n')).toHaveLength(8);
    expect(noticed(list, 'api:openai:m11')).toBe(true);
  });
});
