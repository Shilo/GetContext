<script lang="ts">
  import { FolderGit2, FolderPlus, GitFork } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import type { Catalog } from '../catalog.svelte';
  import type { FolderKind, RootFolder } from '../client';

  let { catalog, desktop, initializing, startupError, empty, onRetry, onClone, onCreate }: {
    catalog: Catalog;
    desktop: boolean;
    initializing: boolean;
    startupError: string;
    onRetry: () => void;
    onClone: () => void;
    /** A folder the user just added that holds no repository. */
    empty?: { root: RootFolder; kind: FolderKind | undefined };
    /** Opens "Create repository…" for a folder. */
    onCreate: (path: string) => void;
  } = $props();

  const none = $derived(empty && catalog.roots.some(({ id }) => id === empty.root.id) && !catalog.holdsAny(empty.root.id) ? empty : undefined);
</script>

<section class="empty-workspace">
  <div class="empty-content">
    <div class="empty-icon"><FolderGit2 /></div>
    {#if !desktop}
      <h1>{t('app.empty.desktopTitle')}</h1>
      <p>{t('app.empty.desktopText')}</p>
    {:else if initializing}
      <h1>{t('app.empty.openingTitle')}</h1>
      <p role="status">{t('app.empty.openingText')}</p>
    {:else if startupError}
      <h1>{t('app.empty.failedTitle')}</h1>
      <p>{startupError}</p>
      <button class="button primary" onclick={onRetry}>{t('app.tryAgain')}</button>
    {:else if catalog.scanning}
      <h1>{t('app.empty.findingTitle')}</h1>
      <p role="status">{t('app.empty.findingText')}</p>
    {:else}
      <h1>{catalog.roots.length ? t('app.empty.noneTitle') : t('app.empty.startTitle')}</h1>
      {#if none}
        <p class="empty-folder">{none.kind?.inside ? t('setup.create.insideOther', { path: none.root.path, inside: none.kind.inside }) : t('setup.create.noneFound', { path: none.root.path })}</p>
      {:else if catalog.roots.length}<p>{t('app.empty.noneText')}</p>{/if}
      <div class="empty-actions">
        {#if none?.kind && !none.kind.problem}
          <button class="start-option" aria-haspopup="dialog" onclick={() => onCreate(none.root.path)} aria-label={t('setup.create.here')} aria-describedby="create-help">
            <FolderGit2 /><span><strong>{t('setup.create.here')}</strong>
            <small id="create-help">{t('setup.create.hereHelp')}</small></span>
          </button>
        {/if}
        <button class="start-option" onclick={() => catalog.chooseFolder()} disabled={catalog.choosing} aria-label={catalog.choosing ? t('app.empty.openingPicker') : t('app.empty.addFolder')} aria-describedby="local-help">
          <FolderPlus /><span><strong>{catalog.choosing ? t('app.empty.openingPicker') : t('app.empty.addFolder')}</strong>
          <small id="local-help">{t('app.empty.addFolderHelp')}</small></span>
        </button>
        <button class="start-option" aria-haspopup="dialog" aria-controls="clone-dialog" onclick={onClone} aria-label={t('app.empty.clone')} aria-describedby="clone-help">
          <GitFork /><span><strong>{t('app.empty.clone')}</strong>
          <small id="clone-help">{t('app.empty.cloneHelp')}</small></span>
        </button>
      </div>
    {/if}
  </div>
</section>

<style>
  .empty-folder { overflow-wrap: anywhere; }
</style>
