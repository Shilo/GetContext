import { invoke, isTauri } from '@tauri-apps/api/core';
import { t } from 'whisper-i18n/svelte';
import type { Repository } from './client';

export interface GitReport {
  version: string | null;
  path: string | null;
  problem: 'missing' | 'tooOld' | 'broken' | null;
  /** What went wrong, for a Git that does not run. */
  detail: string | null;
  minimum: string;
}

/** A folder Git won't read because another Windows user owns it. */
export interface UntrustedFolder {
  path: string;
  /** The value for safe.directory, spelled the way Git asked for it. */
  directory: string;
}

export interface IndexLock {
  path: string;
  /** Seconds since it was written. */
  age: number;
}

export interface AppInfo {
  version: string;
  commit: string | null;
}

export type AppLink = 'repository' | 'releases' | 'gitDownload' | 'license' | 'notices' | 'rustNotices' | 'logs';

/** Commands about the app and this PC, not about one checkout's work. */
export interface ShellClient {
  /** Looks for Git again after a failure, so installing it needs no restart. */
  gitStatus(): Promise<GitReport>;
  untrustedFolders(): Promise<UntrustedFolder[]>;
  /** Adds this one value to safe.directory in the user's global Git settings. */
  trustFolder(directory: string): Promise<void>;
  /** Drops a missing repository with its marks and notes. Returns the folder entries that went with it. */
  forgetRepository(repositoryId: string): Promise<number[]>;
  /** The lock that keeps Git from writing in a checkout, if there is one. */
  indexLock(checkoutId: string): Promise<IndexLock | null>;
  appInfo(): Promise<AppInfo>;
  diagnostics(): Promise<string>;
  reportError(kind: string, place: string): Promise<void>;
  openLink(link: AppLink): Promise<void>;
}

declare global {
  interface Window { __IGC_TEST_SHELL__?: ShellClient; }
}

export function createShellClient(): ShellClient {
  if (import.meta.env.DEV && window.__IGC_TEST_SHELL__) return window.__IGC_TEST_SHELL__;
  if (!isTauri()) return browserShell;
  return {
    gitStatus: () => invoke('git_status'),
    untrustedFolders: () => invoke('untrusted_folders'),
    trustFolder: (directory) => invoke('trust_folder', { directory }),
    forgetRepository: (repositoryId) => invoke('forget_repository', { repositoryId }),
    indexLock: (checkoutId) => invoke('index_lock', { checkoutId }),
    appInfo: () => invoke('app_info'),
    diagnostics: () => invoke('diagnostics_text'),
    reportError: (kind, place) => invoke('report_ui_error', { kind, place }),
    openLink: (link) => invoke('open_app_link', { link }),
  };
}

/** Outside the desktop app there is no PC to ask, so nothing has a problem. */
const browserShell: ShellClient = {
  gitStatus: async () => ({ version: null, path: null, problem: null, detail: null, minimum: '' }),
  untrustedFolders: async () => [],
  trustFolder: async () => {},
  forgetRepository: async () => [],
  indexLock: async () => null,
  appInfo: async () => ({ version: '', commit: null }),
  diagnostics: async () => '',
  reportError: async () => {},
  openLink: async () => {},
};

export const WINGET = 'winget install --id Git.Git -e';

/** The line that trusts one folder, ready to paste into a terminal. */
export function trustCommand(directory: string): string {
  return `git config --global --add safe.directory ${/[^\w./:\\-]/.test(directory) ? `"${directory}"` : directory}`;
}

/** Says why a repository's changes arrive late. Empty for local folders. */
export function networkNote(repository: Pick<Repository, 'network'>): string {
  return repository.network ? t('shell.network') : '';
}

/** An error's kind and its place in the shipped code. The message is left out, since it can quote a file. */
export function errorPlace(error: unknown): { kind: string; place: string } {
  if (!(error instanceof Error)) return { kind: typeof error, place: 'unknown' };
  const place = /([\w.-]+\.(?:js|ts|svelte)(?:\?[^:\s]*)?:\d+:\d+)/.exec(error.stack ?? '')?.[1].replace(/\?[^:]*/, '');
  return { kind: error.name, place: place ?? 'unknown' };
}

/** Records unexpected interface errors in the local log. Each place once, so a loop can't fill it. */
export function watchErrors(client: ShellClient): () => void {
  const seen = new Set<string>();
  const report = (error: unknown) => {
    const { kind, place } = errorPlace(error);
    const key = `${kind} ${place}`;
    if (seen.has(key) || seen.size >= 50) return;
    seen.add(key);
    void client.reportError(kind, place).catch(() => {});
  };
  const onError = (event: ErrorEvent) => report(event.error);
  const onRejection = (event: PromiseRejectionEvent) => report(event.reason);
  window.addEventListener('error', onError);
  window.addEventListener('unhandledrejection', onRejection);
  return () => {
    window.removeEventListener('error', onError);
    window.removeEventListener('unhandledrejection', onRejection);
  };
}
