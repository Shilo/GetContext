<script lang="ts">
  import { FolderGit2, FolderPlus, GitFork } from '@lucide/svelte';
  import { t } from 'whisper-i18n/svelte';
  import type { Catalog } from '../catalog.svelte';

  let { catalog, desktop, initializing, startupError, onRetry, onClone }: {
    catalog: Catalog;
    desktop: boolean;
    initializing: boolean;
    startupError: string;
    onRetry: () => void;
    onClone: () => void;
  } = $props();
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
      {#if catalog.roots.length}<p>{t('app.empty.noneText')}</p>{/if}
      <div class="empty-actions">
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
