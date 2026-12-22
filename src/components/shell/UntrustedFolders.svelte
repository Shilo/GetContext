<script lang="ts">
  // Folders that Git refuses to read because another Windows user owns them.
  // Draws nothing when there are none.
  import { t } from 'whisper-i18n/svelte';
  import { trustCommand } from '../../shell-client';
  import type { ShellClient, UntrustedFolder } from '../../shell-client';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import CopyButton from './CopyButton.svelte';

  let { client, scanning, onTrusted }: {
    client: ShellClient;
    /** The list is read again when a scan ends. */
    scanning: boolean;
    /** Scan again, so the repository appears. */
    onTrusted: () => void;
  } = $props();

  const id = $props.id();
  let folders = $state.raw<UntrustedFolder[]>([]);
  let asking = $state.raw<UntrustedFolder>();
  let error = $state('');

  $effect(() => {
    if (!scanning) void load();
  });

  async function load() {
    try {
      folders = await client.untrustedFolders();
      error = '';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    }
  }

  async function trust(folder: UntrustedFolder) {
    await client.trustFolder(folder.directory);
    folders = folders.filter((item) => item.directory !== folder.directory);
    onTrusted();
  }
</script>

{#if folders.length || error}
  <section class="settings-section" aria-labelledby={id}>
    <h2 {id}>{t('shell.trust.heading')}</h2>
    {#if folders.length}<p class="muted">{t('shell.trust.text')}</p>{/if}
    <ul>
      {#each folders as folder (`${folder.path}\0${folder.directory}`)}
        <li>
          <strong class="path" title={folder.path}>{folder.path}</strong>
          <code>{trustCommand(folder.directory)}</code>
          <div class="actions">
            <button class="button bordered" aria-label={t('shell.trust.actionLabel', { path: folder.path })} onclick={() => { asking = folder; }}>{t('shell.trust.action')}</button>
            <CopyButton text={trustCommand(folder.directory)} label={t('shell.copyCommand')} />
          </div>
        </li>
      {/each}
    </ul>
    {#if error}<p class="warning-text" role="alert">{error}</p>{/if}
  </section>
{/if}

{#if asking}
  {@const folder = asking}
  <ConfirmDialog title={t('shell.trust.confirmTitle')} accept={t('shell.trust.confirm')}
    onAccept={() => trust(folder)} onClose={() => { asking = undefined; }}>
    <p class="path-full">{folder.path}</p>
    <p>{t('shell.trust.confirmText')}</p>
    <p><code>{trustCommand(folder.directory)}</code></p>
  </ConfirmDialog>
{/if}

<style>
  ul { margin: 0; padding: 0; list-style: none; }
  li { padding-block: 10px; border-block-end: 1px solid var(--line); }
  .path { display: block; }
  .path-full, code { font: 13px/1.5 var(--code); overflow-wrap: anywhere; user-select: text; }
  li code { display: block; margin-top: 4px; }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 8px; }
</style>
