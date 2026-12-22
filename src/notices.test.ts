import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Notices, SUCCESS_MS } from './notices.svelte';

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

const texts = (notices: Notices) => notices.list.map((notice) => notice.text);

describe('notices', () => {
  it('lets a success go after a while and keeps errors and anything with an action', () => {
    const notices = new Notices();
    notices.add({ text: 'Pushed.', tone: 'success' });
    notices.add({ text: 'Copied.', tone: 'success', action: { label: 'Restore', run: () => {} } });
    notices.add({ text: 'The remote has changed.' });
    vi.advanceTimersByTime(SUCCESS_MS - 1);
    expect(texts(notices)).toHaveLength(3);
    vi.advanceTimersByTime(1);
    expect(texts(notices)).toEqual(['Copied.', 'The remote has changed.']);
    notices.dismiss(notices.list[1].id);
    expect(texts(notices)).toEqual(['Copied.']);
  });

  it('keeps one message from replacing another, and repeats none', () => {
    const notices = new Notices();
    notices.about('a')('Failed.');
    notices.about('b')('Failed.');
    notices.about('a')('Failed.');
    expect(notices.list.map((notice) => notice.checkoutId)).toEqual(['b', 'a']);
  });

  it('never takes away an Undo because another message reads the same', () => {
    const notices = new Notices();
    const undo = { label: 'Undo', run: () => {} };
    notices.about('a')('Deleted 2 files.', { tone: 'success', action: undo });
    notices.about('a')('Deleted 2 files.', { tone: 'success', action: { ...undo } });
    expect(notices.list).toHaveLength(2);
    notices.about('b')('Busy.', { action: undo });
    notices.about('b')('Busy.');
    expect(notices.list.filter(({ checkoutId, action }) => checkoutId === 'b' && action)).toHaveLength(1);
  });

  it('keeps a success that still offers something to do', () => {
    const notices = new Notices();
    notices.add({ text: 'Merged.', tone: 'success', second: { label: 'Clean up', run: () => {} } });
    vi.advanceTimersByTime(SUCCESS_MS * 2);
    notices.leave();
    expect(texts(notices)).toEqual(['Merged.']);
  });

  it('keeps an Undo in the checkout it is about, and a failure in sight everywhere', () => {
    const notices = new Notices();
    notices.about('a')('Merged.', { tone: 'success', action: { label: 'Undo', run: () => {} } });
    notices.about('a')('Push failed.');
    notices.leave();
    expect(notices.shown('b').map(({ text }) => text)).toEqual(['Push failed.']);
    expect(notices.shown('a').map(({ text }) => text)).toEqual(['Merged.', 'Push failed.']);
  });

  it('shows only the last good news about a folder', () => {
    const notices = new Notices();
    notices.about('a')('Set 4 files aside.', { tone: 'success' });
    notices.about('b')('Fetched.', { tone: 'success' });
    notices.about('a')('Restored 4 files.', { tone: 'success' });
    expect(texts(notices)).toEqual(['Fetched.', 'Restored 4 files.']);
  });

  it('drops only successes when another checkout opens', () => {
    const notices = new Notices();
    notices.about('a')('Fetched.', { tone: 'success' });
    notices.about('a')('Push failed.');
    notices.leave();
    expect(texts(notices)).toEqual(['Push failed.']);
  });

  it('waits while a message is being read', () => {
    const notices = new Notices();
    notices.add({ text: 'Fetched.', tone: 'success' });
    notices.hold(true);
    notices.add({ text: 'Copied.', tone: 'success' });
    vi.advanceTimersByTime(SUCCESS_MS * 2);
    expect(texts(notices)).toHaveLength(2);
    notices.hold(false);
    vi.advanceTimersByTime(SUCCESS_MS);
    expect(texts(notices)).toEqual([]);
  });
});
