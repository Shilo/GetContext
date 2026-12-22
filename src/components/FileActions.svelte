<script lang="ts">
  // What to do with one file, for its ⋯ button and a right-click. Most used first, discarding last.
  import { t } from 'whisper-i18n/svelte';
  import type { FileChange } from '../client';
  import { bytesOf } from '../review-client';
  import { canDiscard, ignoreChoices } from '../working-files';
  import type { WorkingFiles } from '../working-files.svelte';
  import type { IgnoreScope } from '../worktree-client';
  import FileHistoryEntry from './FileHistoryEntry.svelte';

  let { checkoutId, folder, path, line, deleted = false, change, files, busy, onFileHistory, web, close }: {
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
    /** Lists the file's commits. Not offered for an untracked file. */
    onFileHistory?: (path: number[]) => void;
    /** The file's page on the remote's website. */
    web?: { label: string; open: () => void };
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
{#if web || (onFileHistory && change?.kind !== 'untracked')}
  <hr class="menu-rule" />
  {#if onFileHistory && change?.kind !== 'untracked'}<FileHistoryEntry path={bytesOf(path)} {close} {onFileHistory} />{/if}
  {#if web}<button class="menu-item" onclick={() => { close(); web.open(); }}><span>{web.label}</span></button>{/if}
{/if}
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
