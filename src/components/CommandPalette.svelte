<script lang="ts">
  import { Search } from '../icons';
  import { getLocale, t } from 'whisper-i18n/svelte';
  import type { Actions } from '../actions.svelte';
  import { menuKeys } from './menu';

  let { actions }: { actions: Actions } = $props();

  let dialog: HTMLDialogElement;
  let query = $state('');
  const found = $derived(actions.search(query, getLocale()));

  export function show() {
    query = '';
    if (!dialog.open) dialog.showModal();
  }

  function keys(event: KeyboardEvent) {
    menuKeys(event, dialog);
    // A search field takes the first Escape to empty itself. The palette just closes.
    if (event.key === 'Escape' && !event.isComposing) {
      event.preventDefault();
      dialog.close();
      return;
    }
    if (event.isComposing || event.key !== 'Enter' || !(event.target instanceof HTMLInputElement)) return;
    event.preventDefault();
    dialog.querySelector('button')?.click();
  }
</script>

<dialog class="popover commands-popover" aria-label={t('commands.label')} bind:this={dialog} onkeydown={keys}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}>
  <div class="popover-content">
    <label class="search-field"><Search /> <input type="search" aria-label={t('commands.search')} placeholder={t('commands.search')} bind:value={query} /></label>
    <div class="command-list">
      {#each found as action (action.id)}
        <button class="picker-row" onclick={() => { dialog.close(); void action.run(); }}>
          {action.label}{#if action.shortcuts?.length}<kbd>{action.shortcuts[0]}</kbd>{/if}
        </button>
      {:else}
        <p class="picker-empty">{t('commands.noMatch')}</p>
      {/each}
    </div>
  </div>
</dialog>
