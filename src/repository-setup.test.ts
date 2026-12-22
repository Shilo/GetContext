import { describe, expect, it } from 'vitest';
import { createdWithoutPush, destinationOf, isUsualDefault, repositoryNameProblem } from './repository-setup';

describe('publishing a repository', () => {
  it('refuses names GitHub would refuse or change', () => {
    for (const name of ['web', 'my.site', 'a_b-2', 'x'.repeat(100)]) expect(repositoryNameProblem(name), name).toBeUndefined();
    expect(repositoryNameProblem('')).toBe('setup.publish.nameMissing');
    expect(repositoryNameProblem('x'.repeat(101))).toBe('setup.publish.nameLong');
    for (const name of ['my site', 'café', 'a/b']) expect(repositoryNameProblem(name), name).toBe('setup.publish.nameCharacters');
    for (const name of ['.', '..', 'web.git', 'web.WIKI']) expect(repositoryNameProblem(name), name).toBe('setup.publish.nameReserved');
  });

  it('knows a repository that only misses its branch', () => {
    expect(createdWithoutPush('https://github.com/a/web was created, but the branch was not pushed. Try again to push it.\n\nTimed out.'))
      .toBe('https://github.com/a/web');
    expect(createdWithoutPush('a already has a repository named web. Choose another name.')).toBeUndefined();
  });

  it('knows which branches make a good default', () => {
    expect(['main', 'master', 't3/nav', 'Main'].map(isUsualDefault)).toEqual([true, true, false, false]);
  });
});

it('creates a repository in the folder, or in a new one inside it', () => {
  expect(destinationOf(' C:\\Code\\web ', '')).toBe('C:\\Code\\web');
  expect(destinationOf('C:\\Code\\', ' web ')).toBe('C:\\Code\\web');
});
