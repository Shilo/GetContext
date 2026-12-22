import type { WhisperKey } from 'whisper-i18n';

/** Why GitHub would refuse or change this name, as the core checks it again (setup.rs). */
export function repositoryNameProblem(name: string): WhisperKey | undefined {
  if (!name) return 'setup.publish.nameMissing';
  if (name.length > 100) return 'setup.publish.nameLong';
  if (!/^[\w.-]+$/.test(name)) return 'setup.publish.nameCharacters';
  if (/^\.{1,2}$|\.(git|wiki)$/i.test(name)) return 'setup.publish.nameReserved';
  return undefined;
}

/**
 * The address of a repository that was created although its branch could not
 * be pushed. Trying again then only pushes. A test in setup.rs holds the core
 * to these words.
 */
export const createdWithoutPush = (error: string): string | undefined =>
  /^(https:\/\/\S+) was created, but the branch/.exec(error)?.[1];

/** GitHub makes the first branch it gets the default one, which should not be a task's branch. */
export const isUsualDefault = (branch: string): boolean => branch === 'main' || branch === 'master';

/** Where a repository is created: the folder, or a new one inside it. */
export const destinationOf = (folder: string, name: string): string =>
  name.trim() ? `${folder.trim().replace(/[\\/]+$/, '')}\\${name.trim()}` : folder.trim();
