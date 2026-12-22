<script lang="ts">
  // What to do with one file, for its ⋯ button and a right-click. Most used first, discarding last.
  import { t } from 'whisper-i18n/svelte';
  import type { FileChange } from '../client';
  import { canDiscard, ignoreChoices } from '../working-files';
  import type { WorkingFiles } from '../working-files.svelte';
  import type { IgnoreScope } from '../worktree-client';

  let { checkoutId, folder, path, line, deleted = false, change, files, busy, close }: {
    checkoutId: string;
    /** The checkout's folder, for the full path. */
    folder: string;
    path: string;
    line?: number;
    /** Nothing is on disk to open. */
    deleted?: boolean;
    /** The file's uncommitted change, if it has one. */
    change?: FileChange;
    files: WorkingFiles;
    /** A write runs in this checkout. */
    busy: boolean;
    close: () => void;
  } = $props();

  const ignore = $derived(change?.kind === 'untracked' ? ignoreChoices(path) : undefined);
  const wait = $derived(busy ? t('app.writeBusy') : undefined);

  function run(action: () => Promise<void>) {
    close();
    void action();
  }
</script>

{#snippet ignoreItem(scope: IgnoreScope, label: string, title: string)}
  <button class="menu-item" disabled={busy} title={wait ?? title} onclick={() => run(() => files.ignore(checkoutId, path, scope))}><span>{label}</span></button>
{/snippet}

{#if !deleted}
  <button class="menu-item" onclick={() => run(() => files.open(checkoutId, path, line))}><span>{line ? t('working.openAtLine', { line }) : t('working.open')}</span></button>
  <button class="menu-item" onclick={() => run(() => files.reveal(checkoutId, path))}><span>{t('working.reveal')}</span></button>
{/if}
<button class="menu-item" onclick={() => run(() => files.copyPath(checkoutId, path, folder))}><span>{t('working.copyPath')}</span></button>
<button class="menu-item" onclick={() => run(() => files.copyPath(checkoutId, path))}><span>{t('working.copyRelativePath')}</span></button>
{#if ignore}
  <hr class="menu-rule" />
  {@render ignoreItem('file', t('working.ignoreFile'), t('working.ignoreHint', { what: path }))}
  {#if ignore.extension}{@render ignoreItem('extension', t('working.ignoreExtension', { pattern: `*${ignore.extension}` }), t('working.ignoreHint', { what: `*${ignore.extension}` }))}{/if}
  {#if ignore.folder}{@render ignoreItem('folder', t('working.ignoreFolder'), t('working.ignoreHint', { what: ignore.folder }))}{/if}
{/if}
{#if change && canDiscard(change)}
  <hr class="menu-rule" />
  <button class="menu-item" disabled={busy} title={wait ?? t('working.discardHint')} onclick={() => run(() => files.discard(checkoutId, [change]))}><span>{t('working.discardChanges')}</span></button>
{/if}
