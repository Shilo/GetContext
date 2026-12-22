import { describe, expect, it } from 'vitest';
import type { GhState } from './next-step-client';
import { PullRequests } from './pull-requests.svelte';

const none: GhState = { gh: 'ready', pullRequest: null };
const open = (number: number): GhState => ({ gh: 'ready', pullRequest: {
  number, title: '', body: '', url: '', state: 'OPEN', draft: false, checks: 'No checks',
} });

function held() {
  const calls: { branch: string | null; answer: (state: GhState) => void; fail: (error: unknown) => void }[] = [];
  const requests = new PullRequests((_id, branch) => new Promise((answer, fail) => { calls.push({ branch, answer, fail }); }));
  return { calls, requests };
}
const settled = () => new Promise((resolve) => { setTimeout(resolve); });

describe('pull request states', () => {
  it('never shows one branch the pull request of another', async () => {
    const { calls, requests } = held();
    requests.ensure('a', 'feat');
    calls[0].answer(open(12));
    await settled();
    expect(requests.get('a', 'feat')).toEqual(open(12));
    expect(requests.get('a', 'feat2')).toBeUndefined();
    requests.ensure('a', 'feat2');
    requests.ensure('a', 'feat2');
    expect(calls.map((call) => call.branch)).toEqual(['feat', 'feat2']);
  });

  it('ignores a slow older reply', async () => {
    const { calls, requests } = held();
    void requests.read('a', 'feat');
    void requests.read('a', 'feat');
    calls[1].answer(open(12));
    await settled();
    calls[0].answer(none);
    await settled();
    expect(requests.get('a', 'feat')).toEqual(open(12));
  });

  it('asks again once expired, and says when gh could not be read', async () => {
    const { calls, requests } = held();
    requests.ensure('a', null);
    calls[0].fail(new Error('gh timed out'));
    await settled();
    expect(requests.get('a', null)).toEqual({ gh: 'unavailable', reason: 'gh timed out' });
    requests.ensure('a', null);
    expect(calls).toHaveLength(1);
    requests.expire('a');
    expect(requests.get('a', null)).toBeDefined();
    requests.ensure('a', null);
    expect(calls).toHaveLength(2);
  });
});
