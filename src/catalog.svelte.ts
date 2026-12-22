import { SvelteMap } from 'svelte/reactivity';
import { t } from 'whisper-i18n/svelte';
import type { GitClient, Repository, RootFolder } from './client';
import { errorText } from './write-runner.svelte';

export interface ScanState {
  running: boolean;
  warning?: string;
}

export interface CatalogHost {
  /** Repositories came, changed or went. */
  changed(): void;
  report(text: string): void;
  /** The folder the user just added holds no repository. */
  empty?(root: RootFolder): void;
  /** Free up space is open: scans run gently. */
  paused(): boolean;
}

type CatalogClient = Pick<GitClient, 'listRepositories' | 'scanRoot' | 'chooseFolder' | 'addRoot' | 'removeRoot' | 'setRepositoryHidden'>;

/** The folders the user added and the repositories found in them. */
export class Catalog {
  roots = $state.raw<RootFolder[]>([]);
  repositories = $state.raw<Repository[]>([]);
  readonly scans = new SvelteMap<number, ScanState>();
  choosing = $state(false);
  removing = $state<number>();
  readonly scanning = $derived([...this.scans.values()].some((scan) => scan.running));
  readonly issues = $derived(this.roots.flatMap((root) => {
    const warning = this.scans.get(root.id)?.warning;
    return warning ? [{ path: root.path, message: warning }] : [];
  }));
  readonly #queued = new Set<number>();
  /** Changes with everything that makes a list read earlier out of date. */
  #revision = 0;
  #disposed = false;

  constructor(private readonly client: CatalogClient, private readonly host: CatalogHost) {}

  dispose() {
    this.#disposed = true;
  }

  scanAll(): Promise<void> {
    return Promise.all(this.roots.map((root) => this.scan(root.id))).then(() => {});
  }

  /** One scan at a time for each folder. A request during one runs after it. */
  async scan(id: number) {
    if (this.scans.get(id)?.running) {
      this.#queued.add(id);
      return;
    }
    this.#revision += 1;
    this.scans.set(id, { running: true });
    let warning: string | undefined;
    let code: 'ownership' | 'limit' | undefined;
    try {
      const result = await this.client.scanRoot(id, (update) => {
        if (this.#gone(id)) return;
        if (update.kind === 'repository') this.merge(update.repository);
        // One line for each folder. A limit matters most: repositories are missing because of it.
        if (update.kind === 'warning' && (!warning || (update.code === 'limit' && code !== 'limit'))) {
          warning = `${update.path} · ${update.message}`;
          code = update.code;
        }
      }, this.host.paused());
      if (!result.complete) warning ??= t('app.scanIncomplete');
    } catch (error) {
      warning = errorText(error);
    }
    if (this.#gone(id)) return;
    this.scans.set(id, { running: false, warning });
    if (this.#queued.delete(id)) void this.scan(id);
    else if (!this.scanning) void this.#reconcile();
  }

  merge(repository: Repository) {
    const previous = this.repositories.find((repo) => repo.id === repository.id);
    if (previous) {
      const rootIds = [...new Set([...previous.rootIds, ...repository.rootIds])];
      this.repositories = this.repositories.map((repo) => repo.id === repository.id ? { ...repository, rootIds } : repo);
    } else {
      this.repositories = [...this.repositories, repository];
    }
    this.host.changed();
  }

  holdsAny(rootId: number): boolean {
    return this.repositories.some((repository) => repository.rootIds.includes(rootId));
  }

  /** A finished clone or a new repository brings its own folder. */
  addCloned(root: RootFolder, repository: Repository) {
    this.#revision += 1;
    if (!this.roots.some(({ id }) => id === root.id)) this.roots = [...this.roots, root];
    this.merge(repository);
    void this.scan(root.id);
  }

  async chooseFolder() {
    if (this.choosing) return;
    this.choosing = true;
    try {
      const path = await this.client.chooseFolder();
      if (!path) return;
      const root = await this.client.addRoot(path);
      if (!this.roots.some(({ id }) => id === root.id)) this.roots = [...this.roots, root];
      await this.scan(root.id);
      const scan = this.scans.get(root.id);
      if (scan && !scan.running && !scan.warning && !this.holdsAny(root.id)) this.host.empty?.(root);
    } catch (error) {
      this.host.report(t('app.addFolderFailed', { error: errorText(error) }));
    } finally {
      this.choosing = false;
    }
  }

  async removeFolder(root: RootFolder) {
    if (this.removing !== undefined || this.scans.get(root.id)?.running) return;
    this.removing = root.id;
    try {
      await this.client.removeRoot(root.id);
      this.#revision += 1;
      this.roots = this.roots.filter(({ id }) => id !== root.id);
      this.scans.delete(root.id);
      this.repositories = this.repositories.flatMap((repo) => {
        const rootIds = repo.rootIds.filter((id) => id !== root.id);
        return rootIds.length ? [{ ...repo, rootIds }] : [];
      });
      this.host.changed();
      if (!this.scanning) await this.#reconcile();
    } catch (error) {
      this.host.report(t('app.removeFolderFailed', { error: errorText(error) }));
    } finally {
      this.removing = undefined;
    }
  }

  /** The backend dropped a missing repository, and the folder entries that held only it. */
  forget(repositoryId: string, rootIds: number[]) {
    this.#revision += 1;
    this.roots = this.roots.filter(({ id }) => !rootIds.includes(id));
    rootIds.forEach((id) => this.scans.delete(id));
    this.repositories = this.repositories.filter(({ id }) => id !== repositoryId);
    this.host.changed();
  }

  async setHidden(repository: Repository, hidden: boolean) {
    try {
      await this.client.setRepositoryHidden(repository.id, hidden);
      this.repositories = this.repositories.map((item) => item.id === repository.id ? { ...item, hidden } : item);
      this.host.changed();
    } catch (error) {
      this.host.report(t('app.visibilityFailed', { error: errorText(error) }));
    }
  }

  #gone(id: number) {
    return this.#disposed || !this.roots.some((root) => root.id === id);
  }

  /** Scans only add. Reading the whole list drops what is no longer there, in the order already shown. */
  async #reconcile() {
    const revision = this.#revision;
    try {
      const next = await this.client.listRepositories();
      if (this.#disposed || revision !== this.#revision || this.scanning) return;
      const byId = new Map(next.map((repo) => [repo.id, repo]));
      const stable = this.repositories.flatMap((repo) => {
        const updated = byId.get(repo.id);
        byId.delete(repo.id);
        return updated ? [updated] : [];
      });
      this.repositories = [...stable, ...byId.values()];
      this.host.changed();
    } catch (error) {
      if (!this.#disposed && revision === this.#revision) this.host.report(t('app.repositoryListFailed', { error: errorText(error) }));
    }
  }
}
