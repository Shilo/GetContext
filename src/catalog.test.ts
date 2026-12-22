import { describe, expect, it, vi } from 'vitest';
import { Catalog } from './catalog.svelte';
import type { Repository, RootFolder } from './client';

const root = (id: number): RootFolder => ({ id, path: `C:/code${id}`, checkoutOnly: false });
const repo = (id: string, rootIds: number[]): Repository => ({
  id, name: id, path: `C:/code/${id}`, available: true, hidden: false, rootIds, checkouts: [],
});

function catalog(overrides: Partial<ConstructorParameters<typeof Catalog>[0]> = {}) {
  const host = { changed: vi.fn(), report: vi.fn(), paused: () => false };
  const client = {
    listRepositories: async () => [], scanRoot: async () => ({ count: 0, complete: true }), chooseFolder: async () => null,
    addRoot: async () => root(1), removeRoot: async () => true, setRepositoryHidden: async () => {}, ...overrides,
  };
  return { host, list: new Catalog(client, host) };
}

describe('the catalog', () => {
  it('shows repositories as a scan finds them, and drops the ones that are gone after it', async () => {
    const { list } = catalog({
      scanRoot: async (id, update) => {
        update({ kind: 'repository', repository: repo('new', [id]) });
        return { count: 1, complete: true };
      },
      listRepositories: async () => [repo('new', [1])],
    });
    list.roots = [root(1)];
    list.repositories = [repo('gone', [1])];
    const scan = list.scan(1);
    expect(list.scanning).toBe(true);
    await scan;
    expect(list.scanning).toBe(false);
    await vi.waitFor(() => expect(list.repositories.map(({ id }) => id)).toEqual(['new']));
  });

  it('runs a scan asked for during another one after it', async () => {
    const scanRoot = vi.fn(async () => ({ count: 0, complete: true }));
    const { list } = catalog({ scanRoot });
    list.roots = [root(1)];
    const first = list.scan(1);
    void list.scan(1);
    void list.scan(1);
    await first;
    await vi.waitFor(() => expect(list.scanning).toBe(false));
    expect(scanRoot).toHaveBeenCalledTimes(2);
  });

  it('keeps a repository that another folder also holds', async () => {
    const { list } = catalog({ listRepositories: async () => [repo('both', [2])] });
    list.roots = [root(1), root(2)];
    list.repositories = [repo('both', [1, 2]), repo('one', [1])];
    await list.removeFolder(root(1));
    expect(list.repositories).toEqual([repo('both', [2])]);
  });

  it('tells when an added folder holds no repository, unless the scan had trouble', async () => {
    const empty = vi.fn();
    const add = async (scanRoot: ConstructorParameters<typeof Catalog>[0]['scanRoot'], known: Repository[] = []) => {
      const { host, list } = catalog({ chooseFolder: async () => 'C:/code1', scanRoot, listRepositories: async () => known });
      Object.assign(host, { empty });
      await list.chooseFolder();
    };
    await add(async (id, update) => { update({ kind: 'repository', repository: repo('new', [id]) }); return { count: 1, complete: true }; }, [repo('new', [1])]);
    await add(async () => { throw new Error('Access denied.'); });
    expect(empty).not.toHaveBeenCalled();
    await add(async () => ({ count: 0, complete: true }));
    expect(empty).toHaveBeenCalledExactlyOnceWith(root(1));
  });

  it('says why a folder could not be added, and which scans had trouble', async () => {
    const { host, list } = catalog({
      chooseFolder: async () => 'C:/x', addRoot: async () => { throw new Error('Not a folder.'); },
      scanRoot: async () => { throw new Error('Access denied.'); },
    });
    await list.chooseFolder();
    expect(host.report).toHaveBeenCalledWith('Couldn’t add the folder. Not a folder.');
    expect(list.choosing).toBe(false);
    list.roots = [root(1)];
    await list.scan(1);
    expect(list.issues).toEqual([{ path: 'C:/code1', message: 'Access denied.' }]);
  });
});
