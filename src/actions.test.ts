import { describe, expect, it, vi } from 'vitest';
import { Actions, matches } from './actions.svelte';
import type { Action } from './actions.svelte';

function press(key: string, held: { ctrl?: boolean; shift?: boolean } = {}) {
  let prevented = false;
  return {
    key, ctrlKey: Boolean(held.ctrl), shiftKey: Boolean(held.shift), altKey: false, metaKey: false, isComposing: false,
    get defaultPrevented() { return prevented; },
    preventDefault() { prevented = true; },
  } as KeyboardEvent;
}
const action = (change: Partial<Action> = {}): Action => ({ id: 'a', label: 'Do it', enabled: true, run: vi.fn(), ...change });
function registry(...list: Action[]) {
  const actions = new Actions();
  actions.add(() => list);
  return actions;
}
const free = { dialogOpen: false, typing: false };

describe('shortcuts', () => {
  it('match with Caps Lock on, and tell Shift apart', () => {
    expect(matches(press('J'), 'J')).toBe(true);
    expect(matches(press('j'), 'J')).toBe(true);
    expect(matches(press('J', { shift: true }), 'J')).toBe(false);
    expect(matches(press('L', { ctrl: true, shift: true }), 'Ctrl+Shift+L')).toBe(true);
    expect(matches(press('l', { ctrl: true }), 'Ctrl+Shift+L')).toBe(false);
    expect(matches(press('\\', { ctrl: true }), 'Ctrl+\\')).toBe(true);
    expect(matches(press('?', { shift: true }), '?')).toBe(true);
    expect(matches(press('F5'), 'F5')).toBe(true);
  });

  it('never let the browser act on a known Ctrl shortcut, even behind a dialog or when it cannot run', () => {
    const open = action({ shortcuts: ['Ctrl+P'] });
    const print = press('p', { ctrl: true });
    expect(registry(open).handle(print, { dialogOpen: true, typing: false })).toBe(false);
    expect(print.defaultPrevented).toBe(true);
    expect(open.run).not.toHaveBeenCalled();
    const off = action({ shortcuts: ['Ctrl+P'], enabled: false });
    const again = press('p', { ctrl: true });
    registry(off).handle(again, free);
    expect(again.defaultPrevented).toBe(true);
    expect(off.run).not.toHaveBeenCalled();
  });

  it('leave typing alone', () => {
    const next = action({ shortcuts: ['J'] });
    const key = press('j');
    expect(registry(next).handle(key, { dialogOpen: false, typing: true })).toBe(false);
    expect(key.defaultPrevented).toBe(false);
    const palette = action({ shortcuts: ['Ctrl+K'], whileTyping: true });
    expect(registry(palette).handle(press('k', { ctrl: true }), { dialogOpen: false, typing: true })).toBe(true);
    expect(palette.run).toHaveBeenCalledOnce();
  });

  it('run a "once" action once while its key is held, and keep the key', () => {
    const mark = action({ shortcuts: ['M'], once: true });
    const step = action({ id: 'step', shortcuts: ['J'] });
    const actions = registry(mark, step);
    const held = (key: string) => Object.assign(press(key), { repeat: true });
    actions.handle(press('m'), free);
    actions.handle(held('m'), free);
    expect(mark.run).toHaveBeenCalledOnce();
    actions.handle(press('j'), free);
    actions.handle(held('j'), free);
    expect(step.run).toHaveBeenCalledTimes(2);
  });

  it('wait until they are armed, while the palette offers the action', () => {
    const refresh = action({ shortcuts: ['R'], armed: false });
    const actions = registry(refresh);
    expect(actions.handle(press('r'), free)).toBe(false);
    expect(actions.search('', 'en')).toEqual([refresh]);
  });
});

describe('the registry', () => {
  it('finds enabled actions by label or keyword', () => {
    const cleanup = action({ id: 'cleanup', label: 'Free up space', keywords: 'disk' });
    const off = action({ id: 'off', label: 'Disk off', enabled: false });
    const keyOnly = action({ id: 'key', label: 'Disk key', keyOnly: true });
    const actions = registry(cleanup, off, keyOnly);
    expect(actions.search(' DISK ', 'en')).toEqual([cleanup]);
    expect(actions.get('off')).toBe(off);
  });

  it('finds words in any order: the name first, then other names for it, then parts of words', () => {
    const main = action({ id: 'git.updateFrom', label: 'Update from main', keywords: 'rebase' });
    const review = action({ id: 'ai.review', label: 'Ask Claude to review', keywords: 'ai' });
    const either = action({ id: 'branch.switch', label: 'Switch or create branch…', keywords: 'checkout delete' });
    const create = action({ id: 'branch.create', label: 'Create branch…' });
    const search = (text: string) => registry(main, review, either, create).search(text, 'en').map(({ id }) => id);
    expect(search('create branch')).toEqual(['branch.create', 'branch.switch']);
    expect(search('branch delete')).toEqual(['branch.switch']);
    expect(search('ai')).toEqual(['ai.review', 'git.updateFrom']);
    expect(search('rebase')).toEqual(['git.updateFrom']);
  });

  it('forgets a source that was taken out', () => {
    const actions = new Actions();
    const remove = actions.add(() => [action()]);
    expect(actions.list).toHaveLength(1);
    remove();
    expect(actions.list).toHaveLength(0);
  });
});

it('the palette lists what the open work needs first and the app last', () => {
  const list = ['app.settings', 'checkout.switch', 'other', 'commit.all', 'git.fetch'].map((id) => action({ id }));
  expect(registry(...list).search('', 'en').map(({ id }) => id)).toEqual(['commit.all', 'git.fetch', 'checkout.switch', 'other', 'app.settings']);
});
