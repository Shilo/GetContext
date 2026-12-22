import { describe, expect, it } from 'vitest';
import type { CheckoutStatus, FileChange } from './client';
import { ENABLE_PULL_REQUESTS, headerSync, isWriting, nextStep, SETTLE_MS } from './next-step';
import type { StepInput } from './next-step';
import { noticed, sameText, splitDraft, withNotice, withTemplate } from './next-step-client';
import type { PullRequest } from './next-step-client';

const file = (path: string, kind: FileChange['kind'] = 'ordinary'): FileChange => ({ path, index: '', worktree: 'M', kind });
const status = (change: Partial<CheckoutStatus> = {}): CheckoutStatus => {
  const merged = {
    branch: 't3/cart', head: 'a'.repeat(40), upstream: null, upstreamGone: false, ahead: 0, behind: 0, hasRemote: true,
    operation: null, locked: false, stashCount: 0, files: [], ...change,
  };
  // As the core works it out: no upstream, a gone one, or one with another name.
  const publish = merged.hasRemote && merged.branch !== null
    && (merged.upstreamGone || merged.upstream !== `origin/${merged.branch}`);
  return { ...merged, publish, ...change };
};
const pullRequest: PullRequest = { number: 12, title: 'Cart', body: '', url: 'https://github.com/o/r/pull/12', state: 'OPEN', draft: false, checkState: 'passing' };
const input = (change: Partial<StepInput> = {}): StepInput => ({
  status: status(), branchCommits: 2, unread: 0, base: 'main', writing: false, anyway: false,
  gh: { gh: 'ready', pullRequest: null }, ...change,
});

describe('the next step', () => {
  it('commits uncommitted files, counting a path once', () => {
    const files = [file('a.ts'), { ...file('a.ts'), index: 'M', worktree: '' }, file('b.ts', 'untracked')];
    expect(nextStep(input({ status: status({ files }) }))).toEqual({ kind: 'commit', files: 2 });
  });

  it('waits after a save until the user skips the wait', () => {
    const files = [file('a.ts')];
    expect(nextStep(input({ status: status({ files }), writing: true }))).toEqual({ kind: 'writing', files: 1 });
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

  it('pulls before it opens a pull request, because the push would be refused', () => {
    const behind = input({ status: status({ upstream: 'origin/t3/cart', behind: 2 }) });
    expect(nextStep(behind)).toEqual({ kind: 'none' });
    expect(headerSync(behind.status, nextStep(behind), behind.gh)).toBe('pull');
  });

  it('shows an open pull request with its number and checks', () => {
    expect(nextStep(input({ gh: { gh: 'ready', pullRequest } }))).toEqual({ kind: 'open', pullRequest });
  });

  it('says a pull request was merged, and offers a new one only for newer commits', () => {
    const merged = (head?: string): StepInput['gh'] => ({ gh: 'ready', pullRequest: { ...pullRequest, state: 'MERGED', head } });
    const head = 'a'.repeat(40);
    expect(nextStep(input({ gh: merged(head), status: status({ upstream: 'origin/t3/cart', upstreamGone: true }) })).kind).toBe('merged');
    expect(nextStep(input({ gh: merged('b'.repeat(40)) })).kind).toBe('pullRequest');
    // Without the pull request's last commit, only a branch in step with its remote counts.
    expect(nextStep(input({ gh: merged(), status: status({ upstream: 'origin/t3/cart' }) })).kind).toBe('merged');
    expect(nextStep(input({ gh: merged(), status: status({ upstream: 'origin/t3/cart', ahead: 1 }) })).kind).toBe('pullRequest');
    expect(nextStep(input({ gh: { gh: 'ready', pullRequest: { ...pullRequest, state: 'CLOSED', head } } })).kind).toBe('pullRequest');
  });

  it('offers nothing about pull requests until gh has answered', () => {
    expect(nextStep(input({ gh: undefined }))).toEqual({ kind: 'none' });
    // Work that needs no answer does not wait for one.
    expect(nextStep(input({ gh: undefined, status: status({ files: [file('a.ts')] }) })).kind).toBe('commit');
    expect(nextStep(input({ gh: undefined, base: null, status: status({ branch: 'main', upstream: 'origin/main', ahead: 1 }) })).kind).toBe('push');
  });

  it('offers only the push, and no word on pull requests, without a GitHub remote', () => {
    const gh = { gh: 'noGitHub' } as const;
    expect(nextStep(input({ gh }))).toEqual({ kind: 'publish', branch: 't3/cart' });
    expect(nextStep(input({ gh, status: status({ upstream: 'origin/t3/cart', ahead: 1 }) }))).toEqual({ kind: 'push', commits: 1 });
    expect(nextStep(input({ gh, status: status({ upstream: 'origin/t3/cart' }) }))).toEqual({ kind: 'none' });
  });

  it('shows why gh failed instead of offering a second pull request, and leaves the push to the header', () => {
    const gh = { gh: 'unavailable', reason: 'No network.' } as const;
    const all = input({ gh });
    expect(nextStep(all)).toEqual({ kind: 'unavailable', reason: 'No network.' });
    expect(headerSync(all.status, nextStep(all), gh)).toBe('publish');
    const tracked = input({ gh, status: status({ upstream: 'origin/t3/cart', ahead: 1 }) });
    expect(headerSync(tracked.status, nextStep(tracked), gh)).toBe('push');
    expect(nextStep(input({ gh, branchCommits: 0 }))).toEqual({ kind: 'none' });
  });

  it('ends at Push, and says how to enable pull requests, without gh', () => {
    for (const gh of [{ gh: 'missing' }, { gh: 'signedOut' }] as const) {
      expect(nextStep(input({ gh }))).toEqual({ kind: 'publish', branch: 't3/cart', enable: ENABLE_PULL_REQUESTS });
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

  it('publishes a branch without a remote branch of its own name, also the base branch', () => {
    const onMain = (change: Partial<CheckoutStatus>) => nextStep(input({ base: null, branchCommits: 0, gh: undefined, status: status({ branch: 'main', ...change }) }));
    expect(onMain({})).toEqual({ kind: 'publish', branch: 'main' });
    expect(onMain({ upstream: 'origin/main', upstreamGone: true })).toEqual({ kind: 'publish', branch: 'main' });
    expect(onMain({ hasRemote: false })).toEqual({ kind: 'publishRepository' });
    const other = status({ upstream: 'origin/main', ahead: 2 });
    expect(nextStep(input({ status: other, gh: { gh: 'missing' } })).kind).toBe('publish');
    // Opening the pull request publishes the branch on the way.
    expect(nextStep(input({ status: other }))).toMatchObject({ kind: 'pullRequest', push: true });
    expect(nextStep(input({ branchCommits: 0 }))).toEqual({ kind: 'none' });
  });

  it('stops at a choice when both sides have commits, on any branch', () => {
    const step = { kind: 'diverged', ahead: 2, behind: 3 };
    expect(nextStep(input({ status: status({ upstream: 'origin/t3/cart', ahead: 2, behind: 3 }), gh: { gh: 'ready', pullRequest } }))).toEqual(step);
    expect(nextStep(input({ base: null, status: status({ branch: 'main', upstream: 'origin/main', ahead: 2, behind: 3 }) }))).toEqual(step);
    // Commits against another branch say nothing about this one's remote.
    expect(nextStep(input({ status: status({ upstream: 'origin/main', ahead: 2, behind: 3 }) })).kind).toBe('pullRequest');
  });

  it('asks for a branch where there is none, and shows an operation or conflicts first', () => {
    expect(nextStep(input({ status: status({ branch: null, files: [file('a')] }) }))).toEqual({ kind: 'createBranch', files: 1, commits: 2 });
    expect(nextStep(input({ status: status({ branch: null }), branchCommits: 1 }))).toEqual({ kind: 'createBranch', files: 0, commits: 1 });
    expect(nextStep(input({ status: status({ branch: null }), branchCommits: 0 }))).toEqual({ kind: 'none' });
    expect(nextStep(input({ status: status({ branch: null, operation: 'rebase' }) }))).toEqual({ kind: 'operation', operation: 'rebase', conflicts: 0 });
    expect(nextStep(input({ status: status({ operation: 'merge', files: [file('a'), file('b', 'conflict')] }) }))).toEqual({ kind: 'operation', operation: 'merge', conflicts: 1 });
    expect(nextStep(input({ status: status({ files: [file('b', 'conflict')] }) }))).toEqual({ kind: 'operation', operation: null, conflicts: 1 });
  });

  it('offers to publish the repository when it has no remote and everything is committed', () => {
    const local = (change: Partial<StepInput>, over: Partial<CheckoutStatus> = {}) =>
      nextStep(input({ gh: undefined, status: status({ hasRemote: false, ...over }), ...change }));
    expect(local({})).toEqual({ kind: 'publishRepository' });
    expect(local({}, { files: [file('a')] }).kind).toBe('commit');
    expect(local({}, { head: null })).toEqual({ kind: 'none' });
    expect(local({ branchCommits: 0 })).toEqual({ kind: 'none' });
    // A branch that follows a local one has nowhere to pull from or push to.
    const following = status({ hasRemote: false, upstream: 'main', ahead: 2 });
    expect(headerSync(following, nextStep(input({ status: following, gh: undefined })), undefined)).toBeUndefined();
  });

  it('is not held up by a lock', () => {
    expect(nextStep(input({ status: status({ locked: true, files: [file('a')] }) })).kind).toBe('commit');
  });

  it('puts what the step does not cover in the header', () => {
    const sync = (change: Partial<StepInput>) => {
      const all = input(change);
      return headerSync(all.status, nextStep(all), all.gh);
    };
    const tracked = { upstream: 'origin/t3/cart' };
    expect(sync({ status: status({ ...tracked, behind: 2 }) })).toBe('pull');
    expect(sync({ status: status({ ...tracked, ahead: 2 }) })).toBe('push');
    expect(sync({ status: status({ ...tracked, ahead: 2 }), gh: undefined })).toBeUndefined();
    expect(sync({ status: status({ ...tracked, ahead: 2 }), gh: { gh: 'missing' } })).toBeUndefined();
    expect(sync({ status: status({ ...tracked, ahead: 1, behind: 2 }) })).toBeUndefined();
    // The step is about the files, so the choice moves to the header.
    expect(sync({ status: status({ ...tracked, ahead: 1, behind: 2, files: [file('a')] }) })).toBe('diverged');
    expect(sync({ status: status({ ...tracked, behind: 2, operation: 'merge' }) })).toBeUndefined();
    expect(sync({})).toBeUndefined();
    expect(sync({ gh: { gh: 'ready', pullRequest: { ...pullRequest, head: 'b' } } })).toBe('publish');
    expect(sync({ gh: { gh: 'ready', pullRequest: { ...pullRequest, head: 'a'.repeat(40) } } })).toBeUndefined();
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
