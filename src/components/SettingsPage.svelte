<script lang="ts">
  import { ArrowLeft, FolderPlus } from '../icons';
  import { tick } from 'svelte';
  import type { Snippet } from 'svelte';
  import { getChoice, getLocales, localeName, resetLocale, setLocale, t } from 'whisper-i18n/svelte';
  import type { Catalog } from '../catalog.svelte';
  import type { RootFolder } from '../client';

  type Theme = 'system' | 'dark' | 'light';

  let { catalog, desktop, theme, colorblind, titleBar, ai, folders, about, onTheme, onColorblind, onCleanup, onClose }: {
    catalog: Catalog;
    desktop: boolean;
    theme: Theme;
    colorblind: boolean;
    /** Windows' own title bar, in the native window only. */
    titleBar: { native: boolean; changing: boolean; change: (native: boolean) => void } | undefined;
    /** The AI section. */
    ai?: Snippet;
    /** Folders and repositories that need the user, above the folder list. */
    folders?: Snippet;
    about?: Snippet;
    onTheme: (theme: Theme) => void;
    onColorblind: (on: boolean) => void;
    onCleanup: () => void;
    onClose: () => void;
  } = $props();

  const hidden = $derived(catalog.repositories.filter((repository) => repository.hidden));

  let addButton: HTMLButtonElement | undefined = $state();

  /** The row goes with its button, so the keyboard goes on from the section's own. */
  async function removeFolder(root: RootFolder) {
    await catalog.removeFolder(root);
    await tick();
    if (document.activeElement === document.body) addButton?.focus();
  }

  async function chooseLanguage(select: HTMLSelectElement) {
    const id = select.value;
    if (!id) {
      await resetLocale();
      return;
    }
    // Not true: the language did not load, or a newer choice overtook it. Show what is active.
    if (!(await setLocale(id))) select.value = getChoice() ?? '';
  }
</script>

<div class="settings-page">
  <header class="settings-title">
    <button class="button" aria-label={t('app.back')} title={t('app.back')} onclick={onClose}><ArrowLeft /></button>
    <h1 tabindex="-1" {@attach (node) => { node.focus(); }}>{t('app.settings')}</h1>
  </header>

  {#if desktop}
    {@render folders?.()}
    <section class="settings-section" aria-labelledby="folder-heading">
      <div class="section-heading">
        <h2 id="folder-heading">{t('settings.repositoryFolders')}</h2>
        <button class="button bordered" bind:this={addButton} onclick={() => catalog.chooseFolder()} disabled={catalog.choosing}><FolderPlus /> {t('settings.addFolder')}</button>
      </div>
      {#each catalog.roots as root (root.id)}
        {@const state = catalog.scans.get(root.id)}
        <div class="root-row">
          <div>
            <div class="path" title={root.path}>{root.path}</div>
            {#if root.checkoutOnly}<p class="muted">{t('settings.clonedRepository')}</p>{/if}
            {#if state?.running}<p class="muted">{t('settings.scanning')}</p>{/if}
            {#if state?.warning}<p class="warning-text">{state.warning}</p>{/if}
          </div>
          {#if state?.warning && !state.running}
            <button class="button" onclick={() => catalog.scan(root.id)}>{t('settings.retryScan')}</button>
          {/if}
          <button class="button" disabled={state?.running || catalog.removing !== undefined} aria-label={t('settings.removeFolderLabel', { path: root.path })} onclick={() => removeFolder(root)}>{t('settings.removeFolder')}</button>
        </div>
      {:else}
        <p class="muted">{t('settings.noFolders')}</p>
      {/each}
    </section>
  {/if}

  {#if hidden.length}
    <section class="settings-section" aria-labelledby="hidden-heading">
      <h2 id="hidden-heading">{t('settings.hiddenRepositories')}</h2>
      {#each hidden as repository (repository.id)}
        <div class="setting-row">
          <span title={repository.path}>{repository.name}</span>
          <button class="button bordered" onclick={() => catalog.setHidden(repository, false)}>{t('settings.showRepository')}</button>
        </div>
      {/each}
    </section>
  {/if}

  <section class="settings-section" aria-labelledby="appearance-heading">
    <h2 id="appearance-heading">{t('settings.appearance')}</h2>
    <label class="setting-row">
      {t('settings.language')}
      <select value={getChoice() ?? ''} onchange={(event) => chooseLanguage(event.currentTarget)}>
        <option value="">{t('settings.languageAutomatic')}</option>
        {#each getLocales() as id (id)}
          <option value={id}>{localeName(id)}</option>
        {/each}
      </select>
    </label>
    <label class="setting-row">
      {t('settings.theme')}
      <select value={theme} onchange={(event) => onTheme(event.currentTarget.value as Theme)}>
        <option value="system">{t('settings.themeSystem')}</option>
        <option value="light">{t('settings.themeLight')}</option>
        <option value="dark">{t('settings.themeDark')}</option>
      </select>
    </label>
    <label class="setting-row">
      {t('settings.colorblind')}
      <input type="checkbox" checked={colorblind} onchange={(event) => onColorblind(event.currentTarget.checked)} />
    </label>
    {#if titleBar}
      <label class="setting-row">
        {t('settings.windowsTitleBar')}
        <input type="checkbox" checked={titleBar.native} disabled={titleBar.changing} onchange={(event) => titleBar.change(event.currentTarget.checked)} />
      </label>
    {/if}
  </section>

  {@render ai?.()}

  {#if desktop}
    <section class="settings-section" aria-labelledby="storage-heading">
      <h2 id="storage-heading">{t('settings.storage')}</h2>
      <div class="setting-row">
        <span>{t('settings.storageHint')}</span>
        <button id="storage-cleanup" class="button bordered" onclick={onCleanup}>{t('settings.freeUpSpace')}</button>
      </div>
    </section>
    {@render about?.()}
  {/if}
</div>
