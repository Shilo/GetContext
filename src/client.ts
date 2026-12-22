import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface RootFolder {
  id: number;
  path: string;
  checkoutOnly?: boolean;
}

export type AgentTool = 'claude' | 'codex' | 't3' | 'cursor' | 'copilot';

export interface Checkout {
  id: string;
  path: string;
  branch: string | null;
  head: string | null;
  main: boolean;
  locked: boolean;
  available: boolean;
  tool: AgentTool | null;
}

export interface Repository {
  id: string;
  name: string;
  path: string;
  rootIds: number[];
  available: boolean;
  hidden: boolean;
  /** On a network share or in WSL: read at intervals and slower. */
  network?: boolean;
  checkouts: Checkout[];
}

export type ScanUpdate =
  | { kind: 'candidate'; path: string }
  | { kind: 'repository'; repository: Repository }
  /** ownership: Git waits for trust (see ShellClient.untrustedFolders). limit: the folder is too large to scan to the end. */
  | { kind: 'warning'; path: string; message: string; code?: 'ownership' | 'limit' };

export interface ScanResult {
  complete: boolean;
  count: number;
}

export type Preference = 'theme' | 'colorblindDiff' | 'nativeTitleBar' | 'sidebar' | 'selectedCheckout' | 'cloneParent' | 'aiNotice' | 'aiDrafts' | 'aiReviewNotice' | 'aiDraftRoute' | 'aiReviewRoute';

export type CloneProblem = 'remote' | 'parent' | 'name' | 'destination_exists' | 'destination_unavailable'
  | 'authentication' | 'host_key' | 'connection' | 'timed_out' | 'git_failed' | 'move_failed' | 'path_too_long';

export type CloneResult =
  | { kind: 'complete'; root: RootFolder; repository: Repository }
  | { kind: 'failed'; problem: CloneProblem; path: string | null; remaining: string | null; downloaded: boolean }
  | { kind: 'unlisted'; path: string };

export interface FileChange {
  path: string;
  previousPath?: string;
  index: string;
  worktree: string;
  kind: 'ordinary' | 'rename' | 'conflict' | 'untracked';
}

/** What Git is in the middle of here, as a code. The UI has the words for it. */
export type GitOperation = 'merge' | 'rebase' | 'patch' | 'cherryPick' | 'revert' | 'bisect' | 'other';

export interface CheckoutStatus {
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  hasRemote: boolean;
  operation: GitOperation | null;
  /** Another Git process held the index just now. The page reads again by itself. */
  locked: boolean;
  /** An upstream is configured, but its remote-tracking branch no longer exists. */
  upstreamGone: boolean;
  /** A push must create or set a remote branch of the same name: no upstream, a gone one, or one with another name. */
  publish: boolean;
  /** Entries on the repository's stash. */
  stashCount: number;
  files: FileChange[];
}

/** writingIds: checkouts whose own files changed, not only their Git metadata. */
export type Invalidation = { checkoutIds: string[]; rootIds: number[]; writingIds?: string[] };

export interface GitClient {
  getRoots(): Promise<RootFolder[]>;
  chooseFolder(forClone?: boolean): Promise<string | null>;
  cloneRepository(remote: string, parent: string, name: string, onFinishing: () => void): Promise<CloneResult>;
  addRoot(path: string): Promise<RootFolder>;
  removeRoot(id: number): Promise<boolean>;
  getPreferences(): Promise<Partial<Record<Preference, string>>>;
  setPreference(preference: Preference, value: string): Promise<void>;
  listRepositories(): Promise<Repository[]>;
  setRepositoryHidden(repositoryId: string, hidden: boolean): Promise<void>;
  scanRoot(rootId: number, onUpdate: (message: ScanUpdate) => void, cleanup?: boolean): Promise<ScanResult>;
  checkoutStatus(checkoutId: string): Promise<CheckoutStatus>;
  watch(callback: (event: Invalidation) => void): Promise<() => void>;
}

/** What a folder the user picked is. */
export interface FolderKind {
  /** The folder is the top folder of a repository or worktree. */
  repository: boolean;
  empty: boolean;
  /** The repository that has this folder somewhere below its top folder. */
  inside: string | null;
  /** Why no repository can be created here, as a finished sentence. */
  problem: string | null;
}

export interface CreatedRepository { root: RootFolder; repository: Repository }

/** The account a repository would be published to. */
export interface PublishTarget { account: string; host: string; suggestedName: string }
export type RepositoryVisibility = 'private' | 'public';

/** Creates repositories, here and on GitHub. */
export interface SetupClient {
  folderKind(path: string): Promise<FolderKind>;
  /** With a name, in a new folder inside `path`. */
  createRepository(path: string, name: string | null): Promise<CreatedRepository>;
  /** Rejects with what to do when gh is missing or signed out. */
  publishTarget(checkoutId: string): Promise<PublishTarget>;
  /** Can fail after the repository was created. Calling it again then only pushes. */
  publishRepository(checkoutId: string, seen: { head: string | null; branch: string | null }, name: string,
    visibility: RepositoryVisibility, description: string): Promise<{ url: string }>;
}

declare global {
  interface Window {
    __GETCONTEXT_TEST_TRANSPORT__?: GitClient;
    __GETCONTEXT_TEST_SETUP__?: SetupClient;
  }
}

export function createSetupClient(): SetupClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_SETUP__) return window.__GETCONTEXT_TEST_SETUP__;
  return {
    folderKind: (path) => invoke('folder_kind', { path }),
    createRepository: (path, name) => invoke('create_repository', { path, name }),
    publishTarget: (checkoutId) => invoke('publish_target', { checkoutId }),
    publishRepository: (checkoutId, seen, name, visibility, description) =>
      invoke('publish_repository', { checkoutId, seen, name, visibility, description }),
  };
}

export function createClient(): GitClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_TRANSPORT__) {
    return window.__GETCONTEXT_TEST_TRANSPORT__;
  }
  return {
    getRoots: () => invoke('get_roots'),
    chooseFolder: (forClone = false) => invoke('choose_folder', { forClone }),
    cloneRepository(remote, parent, name, onFinishing) {
      const progress = new Channel<'finishing'>(onFinishing);
      return invoke('clone_repository', { remote, parent, name, progress });
    },
    addRoot: (path) => invoke('add_root', { path }),
    removeRoot: (id) => invoke('remove_root', { id }),
    getPreferences: () => invoke('get_preferences'),
    setPreference: (preference, value) => invoke('set_preference', { preference, value }),
    listRepositories: () => invoke('list_repositories'),
    setRepositoryHidden: (repositoryId, hidden) => invoke('set_repository_hidden', { repositoryId, hidden }),
    scanRoot(rootId, onUpdate, cleanup = false) {
      const updates = new Channel<ScanUpdate>(onUpdate);
      return invoke('scan_root', { rootId, updates, cleanup });
    },
    checkoutStatus: (checkoutId) => invoke('checkout_status', { checkoutId }),
    watch: (callback) => listen<Invalidation>('git-invalidated', (event) => callback(event.payload)),
  };
}

export function hasDesktopTransport(): boolean {
  return isTauri() || Boolean(import.meta.env.DEV && window.__GETCONTEXT_TEST_TRANSPORT__);
}
