import { describe, expect, it, vi } from 'vitest';
import { SvelteMap } from 'svelte/reactivity';
import type { CheckoutStatus, FileChange } from './client';
import type { LocalBranch } from './branch-client';
import { Branches } from './branches.svelte';
import { Drafts } from './drafts.svelte';
import type { Note } from './notes';
import { Notices } from './notices.svelte';
import { discardable, forBranch, fullPath, ignoreChoices } from './working-files';
import { WorkingFiles } from './working-files.svelte';
import type { Stash } from './worktree-client';
import { WriteRunner } from './write-runner.svelte';

const file = (path: string, over: Partial<FileChange> = {}): FileChange => ({ path, index: '', worktree: 'M', kind: 'ordinary', ...over });
const stash = (over: Partial<Stash> = {}): Stash => ({ oid: '1', message: 'Set aside', branch: 'x', createdAt: 0, files: 2, app: true, ...over });
const status = (over: Partial<CheckoutStatus> = {}): CheckoutStatus => ({
  branch: 'x', head: 'h', upstream: null, ahead: 0, behind: 0, hasRemote: false, operation: null, locked: false, upstreamGone: false, publish: false, stashCount: 0,
  files: [file('a.ts'), file('b.ts')], ...over,
});

describe('file rules', () => {
  it('offers only what the app can put back, each path once', () => {
    const renamed = file('new.ts', { kind: 'rename', previousPath: 'old.ts' });
    expect(discardable(status({ files: [file('a'), file('a', { kind: 'untracked' }), renamed, file('new.ts'), file('c', { kind: 'conflict' }), file('nested/', { kind: 'untracked' })] })))
      .toEqual([file('a', { kind: 'untracked' }), renamed]);
  });

  it('names a folder and an extension only when there is one', () => {
    expect(ignoreChoices('out/logs/run.log')).toEqual({ folder: 'out/logs/', extension: '.log' });
    expect(ignoreChoices('.env')).toEqual({ folder: undefined, extension: undefined });
    expect(ignoreChoices('out/Makefile')).toEqual({ folder: 'out/', extension: undefined });
  });

  it('writes a full path the way its folder is written', () => {
    expect(fullPath('C:\\Code\\web', 'src/a b.ts')).toBe('C:\\Code\\web\\src\\a b.ts');
    expect(fullPath('/home/dev/web', 'src/a.ts')).toBe('/home/dev/web/src/a.ts');
  });

  it('shows entries of this branch that were made here', () => {
    const own = stash();
    const loose = stash({ oid: '4', branch: null });
    const all = [own, stash({ oid: '2', branch: 'y' }), stash({ oid: '3', app: false }), loose];
    expect(forBranch(all, 'x', () => false)).toEqual([own]);
    // Every folder without a branch looks alike in the shared list.
    expect(forBranch(all, null, () => false)).toEqual([]);
    expect(forBranch(all, null, (oid) => oid === '4')).toEqual([loose]);
  });
});

function setup() {
  let next = 1;
  const client = {
    discard: vi.fn(async (_id: string, _seen: unknown, files: unknown[]) => ({ discarded: files.length, recycled: files.length, undo: String(next++) })),
    undoDiscard: vi.fn(async (_id: string, _token: string) => ({ restored: 1 })),
    ignore: vi.fn(async () => {}), openInEditor: vi.fn(async () => {}), reveal: vi.fn(async () => {}),
    stashes: vi.fn(async (_id: string) => [stash()]),
    stash: vi.fn(async () => ({ oid: '1' })), applyStash: vi.fn(async () => ({ kept: false })),
    dropStash: vi.fn(async () => ({ restore: '1' })), restoreStash: vi.fn(async () => {}),
  };
  const notices = new Notices();
  const refresh = vi.fn();
  const writes = new WriteRunner({ refresh, failed: (id, error) => notices.about(id)(error), stopped: () => {} });
  const notes = new SvelteMap<string, Note[]>([['c', [{ id: 7, path: 'a.ts', side: 'additions', line: 3, text: 'Why?' }, { id: 8, path: 'b.ts', side: 'additions', line: 1, text: 'Keep' }]]]);
  const notesClient = { clear: vi.fn(async () => {}), add: vi.fn(async (_id: string, target: object, text: string) => ({ ...target, id: 20, text }) as Note) };
  const drafts = new Drafts();
  const shown = { now: status() };
  const host = { client, notices, writes, notes, notesClient, drafts, status: () => shown.now, current: () => 'c' };
  return { ...host, shown, refresh, files: new WorkingFiles(host) };
}
const settled = () => new Promise((resolve) => setTimeout(resolve));

describe('discarding', () => {
  it('takes the file’s notes and draft along, and Undo brings all of it back', async () => {
    const { files, notes, notesClient, notices, drafts, client, refresh } = setup();
    const draft = { target: { path: 'a.ts', side: 'additions' as const, line: 3 }, text: 'Why not?', revision: 1, replaces: { id: 7, text: 'Why?' } };
    drafts.notes.set('c', draft);
    await files.discard('c', [file('a.ts')]);
    expect(client.discard).toHaveBeenCalledWith('c', { head: 'h', branch: 'x' }, [{ path: 'a.ts', previousPath: null }]);
    expect(notesClient.clear).toHaveBeenCalledWith('c', [7]);
    expect(notes.get('c')?.map(({ id }) => id)).toEqual([8]);
    expect(drafts.notes.has('c')).toBe(false);
    expect(notices.list.map(({ text }) => text)).toEqual(['Discarded a.ts. Your version is in the Recycle Bin. 1 note was removed too.']);
    notices.list[0].action?.run();
    await settled();
    expect(client.undoDiscard).toHaveBeenCalledWith('c', '1');
    expect(notes.get('c')?.map(({ id }) => id)).toEqual([8, 20]);
    expect(drafts.notes.get('c')).toEqual({ ...draft, replaces: { id: 20, text: 'Why?' } });
    expect(refresh).toHaveBeenCalledTimes(2);
  });

  it('keeps one message for file after file, whose Undo brings back all of them', async () => {
    const { files, notices, client } = setup();
    await files.discard('c', [file('b.ts')]);
    await files.discard('c', [file('x.ts'), file('y.ts')]);
    expect(notices.list.map(({ text }) => text)).toEqual(['Discarded 3 files. Your versions are in the Recycle Bin. 1 note was removed too.']);
    // One that changed since stays discarded and says so. The other still comes back.
    client.undoDiscard.mockImplementationOnce(async () => { throw 'y.ts changed since it was discarded.'; });
    const undo = notices.list[0].action;
    notices.dismiss(notices.list[0].id);
    undo?.run();
    await settled();
    expect(client.undoDiscard.mock.calls.map(([, token]) => token)).toEqual(['2', '1']);
    expect(notices.list.map(({ text }) => text)).toEqual(['1 file is back.', 'y.ts changed since it was discarded.']);
  });

  it('keeps offering Undo for what did not come back', async () => {
    const { files, notices, client } = setup();
    await files.discard('c', [file('x.ts')]);
    client.undoDiscard.mockImplementationOnce(async () => { throw 'x.ts is open in another program.'; });
    notices.list[0].action?.run();
    await settled();
    expect(notices.list.at(-1)?.text).toBe('x.ts is open in another program.');
    notices.list.at(-1)?.action?.run();
    await settled();
    expect(client.undoDiscard.mock.calls.map(([, token]) => token)).toEqual(['1', '1']);
    expect(notices.list.at(-1)?.text).toBe('1 file is back.');
  });

  it('discards only in the state the question listed', async () => {
    const { files, shown, client } = setup();
    files.askDiscard('c');
    // The read after an earlier write lands under the open question.
    shown.now = status({ head: 'newer' });
    await files.discard('c', [file('a.ts')]);
    expect(client.discard).toHaveBeenCalledWith('c', { head: 'h', branch: 'x' }, expect.anything());
  });

  it('starts a new message once the last one was dismissed', async () => {
    const { files, notices } = setup();
    await files.discard('c', [file('x.ts')]);
    notices.dismiss(notices.list[0].id);
    await files.discard('c', [file('y.ts')]);
    expect(notices.list.map(({ text }) => text)).toEqual(['Discarded y.ts. Your version is in the Recycle Bin.']);
  });

  it('changes nothing else when Git refuses', async () => {
    const { files, notes, notices, client } = setup();
    client.discard.mockRejectedValueOnce('a.ts changed.');
    await files.discard('c', [file('a.ts')]);
    expect(notes.get('c')).toHaveLength(2);
    expect(notices.list.map(({ text, action }) => [text, action])).toEqual([['a.ts changed.', undefined]]);
  });
});

describe('setting aside', () => {
  it('reads the list only when the status counts another number', async () => {
    const { files, client } = setup();
    files.ensure('c', 0);
    expect(client.stashes).not.toHaveBeenCalled();
    files.ensure('c', 3);
    files.ensure('c', 3);
    await settled();
    files.ensure('c', 3);
    expect(client.stashes).toHaveBeenCalledTimes(1);
    files.ensure('c', 0);
    expect(client.stashes).toHaveBeenCalledTimes(1);
    expect(files.stashes('c')).toEqual([]);
  });

  it('offers the entry at once, and a deleted one can come back under its name', async () => {
    const { files, notices, client } = setup();
    files.askSetAside('c');
    await files.setAside('  ');
    expect(client.stash).toHaveBeenCalledWith('c', { head: 'h', branch: 'x' }, null);
    expect(files.offered('c', 'x')).toEqual([stash()]);
    await files.drop('c', stash({ message: 'Half done' }));
    notices.list.at(-1)?.action?.run();
    await settled();
    expect(client.restoreStash).toHaveBeenCalledWith('c', '1', 'Half done');
  });

  it('keeps offering a deleted entry back until it is back', async () => {
    const { files, notices, writes, client } = setup();
    await files.drop('c', stash({ message: 'Half done' }));
    let finish = () => {};
    const push = writes.run('c', 'push', () => new Promise<void>((resolve) => { finish = resolve; }));
    const press = async () => { const last = notices.list.at(-1)!; notices.dismiss(last.id); last.action?.run(); await settled(); };
    await press();
    expect(notices.list.at(-1)?.text).toMatch(/still running/);
    finish();
    await push;
    client.restoreStash.mockRejectedValueOnce('Git is busy.');
    await press();
    expect(notices.list.at(-1)?.text).toBe('Git is busy.');
    await press();
    expect(client.restoreStash).toHaveBeenCalledTimes(2);
    expect(notices.list.at(-1)?.action).toBeUndefined();
  });

  it('keeps a name for the next try when setting aside fails', async () => {
    const { files, client } = setup();
    client.stash.mockRejectedValueOnce('Git is busy.');
    files.askSetAside('c');
    await files.setAside('Half a menu');
    files.askSetAside('c');
    expect(files.question).toMatchObject({ name: 'Half a menu' });
    await files.setAside('Half a menu');
    files.askSetAside('c');
    expect(files.question).toMatchObject({ name: '' });
  });

  it('sets aside only in the state the question counted', async () => {
    const { files, shown, client } = setup();
    files.askSetAside('c');
    shown.now = status({ head: 'newer' });
    await files.setAside('');
    expect(client.stash).toHaveBeenCalledWith('c', { head: 'h', branch: 'x' }, null);
  });

  it('says so when another write is running', async () => {
    const { files, notices, writes, client } = setup();
    let finish = () => {};
    const push = writes.run('c', 'push', () => new Promise<void>((resolve) => { finish = resolve; }));
    await files.restore('c', stash());
    expect(client.applyStash).not.toHaveBeenCalled();
    expect(notices.list[0].text).toMatch(/still running/);
    finish();
    await push;
  });
});

describe('switching with changes in the way', () => {
  const blocked = `blocked:${JSON.stringify({ message: 'a.ts would be overwritten.', files: ['a.ts'] })}`;
  function branches() {
    const base = setup();
    const client = { branches: vi.fn(), switchTo: vi.fn(async () => {}), create: vi.fn(async () => {}), checkOutRemote: vi.fn(), rename: vi.fn(), remove: vi.fn(), restore: vi.fn(), checkName: vi.fn() };
    let current = 'c';
    const renamed = vi.fn();
    const it = new Branches({ client, writes: base.writes, notify: (id) => base.notices.about(id), status: base.status, current: () => current,
      setAside: (id, seen) => base.files.putAside(id, seen), renamed });
    return { ...base, renamed, branches: it, branchClient: client, leave: () => { current = 'other'; } };
  }

  it('sets everything aside in the same write, then switches', async () => {
    const { branches: menu, branchClient, client, notices, refresh } = branches();
    branchClient.switchTo.mockRejectedValueOnce(blocked);
    await menu.switchTo('c', 'y');
    expect(menu.question).toMatchObject({ kind: 'blocked', name: 'y', from: 'x', files: ['a.ts'], count: 2 });
    expect(notices.list).toEqual([]);
    await menu.setAsideAndSwitch();
    expect(client.stash).toHaveBeenCalledTimes(1);
    expect(branchClient.switchTo).toHaveBeenCalledTimes(2);
    expect(notices.list.map(({ text }) => text)).toEqual(['Switched to y. Your changes on x are set aside.']);
    expect(refresh).toHaveBeenCalledTimes(2);
  });

  it('says where the changes are when the switch still fails', async () => {
    const { branches: menu, branchClient, notices } = branches();
    branchClient.switchTo.mockRejectedValueOnce(blocked).mockRejectedValueOnce('Another tool is using Git here.');
    await menu.switchTo('c', 'y');
    await menu.setAsideAndSwitch();
    expect(notices.list.map(({ text, tone }) => [text, tone])).toEqual([['Another tool is using Git here.\n\nYour changes on x are set aside.', 'error']]);
  });

  it('asks nothing about a checkout that is no longer on screen', async () => {
    const { branches: menu, branchClient, notices, leave } = branches();
    branchClient.switchTo.mockImplementationOnce(async () => { leave(); throw blocked; });
    await menu.switchTo('c', 'y');
    expect(menu.question).toBeUndefined();
    expect(notices.list.map(({ text }) => text)).toEqual(['a.ts would be overwritten.']);
  });

  it('keeps a refused name in the form', async () => {
    const { branches: menu, branchClient } = branches();
    branchClient.create.mockRejectedValueOnce('A branch named y already exists.').mockRejectedValueOnce('Still taken.');
    await menu.create('c', 'y');
    expect(menu.question).toMatchObject({ kind: 'create', name: 'y', error: 'A branch named y already exists.' });
    await menu.submit('y');
    expect(menu.question).toMatchObject({ kind: 'create', error: 'Still taken.' });
    await menu.submit('z');
    expect(menu.question).toBeUndefined();
  });

  it('keeps offering a deleted branch back until it is back', async () => {
    const { branches: menu, branchClient, notices } = branches();
    const gone = { name: 'y', oid: '1' } as LocalBranch;
    branchClient.remove.mockResolvedValueOnce({ restore: gone });
    await menu.remove('c', gone);
    const press = async () => { const last = notices.list.at(-1)!; notices.dismiss(last.id); last.action?.run(); await settled(); };
    branchClient.restore.mockRejectedValueOnce('Another tool is using Git here.');
    await press();
    expect(notices.list.at(-1)?.text).toBe('Another tool is using Git here.');
    await press();
    expect(branchClient.restore).toHaveBeenCalledTimes(2);
    expect(notices.list.at(-1)?.action).toBeUndefined();
  });

  it('tells what is kept by branch about its new name', async () => {
    const { branches: menu, branchClient, renamed } = branches();
    branchClient.rename.mockRejectedValueOnce('Taken.');
    menu.askRename('c', { name: 'x' } as LocalBranch);
    await menu.submit('z');
    expect(renamed).not.toHaveBeenCalled();
    await menu.submit('z');
    expect(renamed).toHaveBeenCalledWith('c', 'x', 'z');
  });
});
