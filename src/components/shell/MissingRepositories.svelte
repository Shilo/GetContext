<script lang="ts">
  // Repositories that are in the list but no longer on disk. Draws nothing
  // when there are none.
  import { t } from 'whisper-i18n/svelte';
  import type { Repository } from '../../client';
  import type { ShellClient } from '../../shell-client';
  import ConfirmDialog from './ConfirmDialog.svelte';

  let { client, repositories, onForgotten }: {
    client: ShellClient;
    repositories: Repository[];
    /** Drop the repository, and the folder entries that went with it. */
    onForgotten: (repositoryId: string, rootIds: number[]) => void;
  } = $props();

  const id = $props.id();
  const missing = $derived(repositories.filter((repository) => !repository.available));
  let asking = $state.raw<Repository>();

  async function forget(repository: Repository) {
    onForgotten(repository.id, await client.forgetRepository(repository.id));
  }
</script>

{#if missing.length}
  <section class="settings-section" aria-labelledby={id}>
    <h2 {id}>{t('shell.missing.heading')}</h2>
    <p class="muted">{t('shell.missing.text')}</p>
    {#each missing as repository (repository.id)}
      <div class="root-row">
        <div>
          <div>{repository.name}</div>
          <div class="path" title={repository.path}>{repository.path}</div>
        </div>
        <button class="button bordered" aria-label={t('shell.missing.actionLabel', { path: repository.path })} onclick={() => { asking = repository; }}>{t('shell.missing.action')}</button>
      </div>
    {/each}
  </section>
{/if}

{#if asking}
  {@const repository = asking}
  <ConfirmDialog title={t('shell.missing.confirmTitle', { name: repository.name })} accept={t('shell.missing.confirm')}
    onAccept={() => forget(repository)} onClose={() => { asking = undefined; }}>
    <p class="path-full">{repository.path}</p>
    <p>{t('shell.missing.confirmText')}</p>
  </ConfirmDialog>
{/if}

<style>
  .path-full { font: 13px/1.5 var(--code); }
</style>
