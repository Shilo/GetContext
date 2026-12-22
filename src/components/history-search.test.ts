import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FoundCommit, HistorySearchPage } from '../history-client';
import { HistorySearch, marked, SEARCH_DELAY_MS } from './history-search.svelte';

const commit = (oid: string): FoundCommit => ({ oid, parents: [], author_name: 'A', author_email: 'a@example.test', authored_at: 0, subject: oid, path: null, old_path: null });
const page = (oids: string[], over: Partial<HistorySearchPage> = {}): HistorySearchPage =>
  ({ tip: 'tip', commits: oids.map(commit), next_offset: null, cut: false, searched: 10, ...over });

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

describe('searching the history', () => {
  it('asks once for a typed word, and not for spaces', async () => {
    const read = vi.fn(async () => page(['a']));
    const search = new HistorySearch(read);
    search.type(' ');
    search.type('f');
    search.type('fix');
    search.type('fix ');
    expect(search.busy).toBe(true);
    await vi.advanceTimersByTimeAsync(SEARCH_DELAY_MS);
    expect(read).toHaveBeenCalledExactlyOnceWith({ text: 'fix', path: null }, null, null);
    expect(search.found?.commits.map(({ oid }) => oid)).toEqual(['a']);
    search.type('');
    expect([search.active, search.found, search.busy]).toEqual([false, undefined, false]);
  });

  it('goes on after an empty page that was cut short, from the same tip', async () => {
    const read = vi.fn().mockResolvedValueOnce(page([], { next_offset: 500, cut: true, searched: 500 })).mockResolvedValueOnce(page(['b'], { searched: 900 }));
    const search = new HistorySearch(read);
    search.text = 'rare';
    await search.start();
    expect(search.found).toMatchObject({ commits: [], next: 500, cut: true });
    await search.more();
    expect(read).toHaveBeenLastCalledWith({ text: 'rare', path: null }, 'tip', 500);
    expect(search.found).toMatchObject({ next: null, cut: false, searched: 900 });
    await search.more();
    expect(read).toHaveBeenCalledTimes(2);
  });

  it('never shows the answer or the error of a search that a newer one replaced', async () => {
    let fail: (error: Error) => void = () => {};
    const read = vi.fn().mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; })).mockResolvedValueOnce(page(['new']));
    const search = new HistorySearch(read);
    search.text = 'old';
    const first = search.start();
    search.text = 'new';
    await search.start();
    fail(new Error('A newer search replaced this one.'));
    await first;
    expect([search.error, search.busy, search.found?.commits[0].oid]).toEqual(['', false, 'new']);
  });

  it('says why a search failed, and lists one file with or without text', async () => {
    const read = vi.fn().mockRejectedValueOnce(new Error('Git took too long.')).mockResolvedValue(page(['a']));
    const search = new HistorySearch(read);
    await search.follow([97]);
    expect(search.error).toBe('Git took too long.');
    await search.start();
    expect(read).toHaveBeenLastCalledWith({ text: null, path: [97] }, null, null);
    expect(search.error).toBe('');
    await search.follow(undefined);
    expect(search.found).toBeUndefined();
    expect(read).toHaveBeenCalledTimes(2);
  });
});

it('marks every match, in any letter case and without reading it as a pattern', () => {
  const hits = (text: string, query: string | null) => marked(text, query).map((part) => part.hit ? `[${part.text}]` : part.text).join('');
  expect(hits('Fix the fix', 'fix')).toBe('[Fix] the [fix]');
  expect(hits('Call a.b(c) and axb', 'a.b(c)')).toBe('Call [a.b(c)] and axb');
  expect(hits('src/a-b', '/a-')).toBe('src[/a-]b');
  expect(hits('Nothing here', 'zebra')).toBe('Nothing here');
  expect(hits('All of it', null)).toBe('All of it');
});
