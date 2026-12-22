import { describe, expect, it, vi } from 'vitest';
import { OWN_EVENTS_MS, WriteRunner } from './write-runner.svelte';

function runner() {
  const host = { refresh: vi.fn(), failed: vi.fn(), stopped: vi.fn() };
  return { host, writes: new WriteRunner(host) };
}

describe('the write runner', () => {
  it('holds back a second write in the same checkout only', async () => {
    const { writes } = runner();
    let finish = () => {};
    const first = writes.run('a', 'push', () => new Promise<void>((resolve) => { finish = resolve; }));
    expect(writes.busy('a')).toEqual({ kind: 'push' });
    expect(writes.busy('b')).toBeUndefined();
    expect(await writes.run('a', 'fetch', async () => 1)).toEqual({ ok: false, error: '', busy: true });
    expect(await writes.run('b', 'fetch', async () => 1)).toEqual({ ok: true, value: 1 });
    finish();
    expect(await first).toEqual({ ok: true, value: undefined });
    expect(writes.busy('a')).toBeUndefined();
  });

  it('reports a failure to the checkout it started in, and reads that one again', async () => {
    const { host, writes } = runner();
    const result = await writes.run('a', 'push', async () => { throw new Error('The remote has changed.'); });
    expect(result).toEqual({ ok: false, error: 'The remote has changed.' });
    expect(host.failed.mock.calls).toEqual([['a', 'The remote has changed.']]);
    expect(host.refresh.mock.calls).toEqual([['a']]);
    // Tauri rejects with a plain string.
    expect(await writes.run('a', 'push', () => Promise.reject('No network.'), { quiet: true })).toEqual({ ok: false, error: 'No network.' });
    expect(host.failed).toHaveBeenCalledTimes(1);
  });

  it('calls a write the user stopped stopped, not failed', async () => {
    const { host, writes } = runner();
    let fail = (_: Error) => {};
    const running = writes.run('a', 'fetch', () => new Promise<void>((_, reject) => { fail = reject; }));
    await writes.stop('a', async () => {});
    expect(writes.busy('a')).toEqual({ kind: 'fetch', stopping: true });
    const twice = vi.fn(async () => {});
    await writes.stop('a', twice);
    expect(twice).not.toHaveBeenCalled();
    fail(new Error('Git was stopped.'));
    expect(await running).toEqual({ ok: false, error: 'Git was stopped.', stopped: true });
    expect(host.stopped.mock.calls).toEqual([['a']]);
    expect(host.failed).not.toHaveBeenCalled();
    expect(host.refresh.mock.calls).toEqual([['a']]);
  });

  it('offers Stop again when stopping did not get through, and does nothing with no write running', async () => {
    const { writes } = runner();
    let finish = () => {};
    const running = writes.run('a', 'fetch', () => new Promise<void>((resolve) => { finish = resolve; }));
    await writes.stop('a', async () => { throw new Error(); });
    expect(writes.busy('a')).toEqual({ kind: 'fetch', stopping: false });
    finish();
    expect(await running).toEqual({ ok: true, value: undefined });
    const cancel = vi.fn(async () => {});
    await writes.stop('a', cancel);
    expect(cancel).not.toHaveBeenCalled();
  });

  it('knows its own file changes from an agent’s', async () => {
    vi.useFakeTimers();
    try {
      const { writes } = runner();
      let finish = () => {};
      const pull = writes.run('a', 'pull', () => new Promise<void>((resolve) => { finish = resolve; }));
      expect(writes.changesFiles('a')).toBe(true);
      expect(writes.changesFiles('b')).toBe(false);
      finish();
      await pull;
      expect(writes.changesFiles('a')).toBe(true);
      vi.advanceTimersByTime(OWN_EVENTS_MS);
      expect(writes.changesFiles('a')).toBe(false);
      // A push changes no files, however long it takes.
      const push = writes.run('a', 'push', () => new Promise<void>((resolve) => { finish = resolve; }));
      expect(writes.changesFiles('a')).toBe(false);
      finish();
      await push;
      expect(writes.changesFiles('a')).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it('shows progress while it runs', async () => {
    const { writes } = runner();
    const seen: unknown[] = [];
    await writes.run('a', 'fetch', async (progress) => {
      progress(40);
      seen.push(writes.busy('a'));
      progress(null);
      seen.push(writes.busy('a'));
    });
    expect(seen).toEqual([{ kind: 'fetch', percent: 40 }, { kind: 'fetch', percent: undefined }]);
  });
});
