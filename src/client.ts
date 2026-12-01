import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export interface RootFolder {
  id: number;
  path: string;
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
  checkouts: Checkout[];
}

export type ScanUpdate =
  | { kind: 'candidate'; path: string }
  | { kind: 'repository'; repository: Repository }
  | { kind: 'warning'; path: string; message: string };

export interface ScanResult {
  complete: boolean;
  count: number;
}

export type Preference = 'theme' | 'colorblindDiff' | 'autoViewed' | 'nativeTitleBar' | 'railExpanded' | 'selectedCheckout';

export interface FileChange {
  path: string;
  previousPath?: string;
  index: string;
  worktree: string;
  kind: 'ordinary' | 'rename' | 'conflict' | 'untracked';
}

export function fileChangeKey(file: FileChange): string {
  return `${file.kind === 'untracked' ? 'untracked' : 'tracked'}\0${file.path}`;
}

export interface CheckoutStatus {
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  hasRemote: boolean;
  operation: string | null;
  files: FileChange[];
}

export type Invalidation = { checkoutIds: string[]; rootIds: number[] };

export interface GitClient {
  getRoots(): Promise<RootFolder[]>;
  chooseFolder(): Promise<string | null>;
  addRoot(path: string): Promise<RootFolder>;
  removeRoot(id: number): Promise<boolean>;
  getPreferences(): Promise<Partial<Record<Preference, string>>>;
  setPreference(preference: Preference, value: string): Promise<void>;
  listRepositories(): Promise<Repository[]>;
  setRepositoryHidden(repositoryId: string, hidden: boolean): Promise<void>;
  scanRoot(rootId: number, onUpdate: (message: ScanUpdate) => void): Promise<ScanResult>;
  checkoutStatus(checkoutId: string): Promise<CheckoutStatus>;
  watch(callback: (event: Invalidation) => void): Promise<() => void>;
}

declare global {
  interface Window {
    __IGC_TEST_TRANSPORT__?: GitClient;
  }
}

export function createClient(): GitClient {
  if (import.meta.env.DEV && window.__IGC_TEST_TRANSPORT__) {
    return window.__IGC_TEST_TRANSPORT__;
  }
  return {
    getRoots: () => invoke('get_roots'),
    chooseFolder: () => invoke('choose_folder'),
    addRoot: (path) => invoke('add_root', { path }),
    removeRoot: (id) => invoke('remove_root', { id }),
    getPreferences: () => invoke('get_preferences'),
    setPreference: (preference, value) => invoke('set_preference', { preference, value }),
    listRepositories: () => invoke('list_repositories'),
    setRepositoryHidden: (repositoryId, hidden) => invoke('set_repository_hidden', { repositoryId, hidden }),
    scanRoot(rootId, onUpdate) {
      const updates = new Channel<ScanUpdate>(onUpdate);
      return invoke('scan_root', { rootId, updates });
    },
    checkoutStatus: (checkoutId) => invoke('checkout_status', { checkoutId }),
    watch: (callback) => listen<Invalidation>('git-invalidated', (event) => callback(event.payload)),
  };
}

export function hasDesktopTransport(): boolean {
  return isTauri() || Boolean(import.meta.env.DEV && window.__IGC_TEST_TRANSPORT__);
}
