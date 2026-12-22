<script lang="ts">
  // "?": every keyboard shortcut, read from the registry.
  import { X } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import type { Actions } from '../actions.svelte';

  let { actions }: { actions: Actions } = $props();

  let dialog: HTMLDialogElement;
  const all = $derived(actions.list.filter((action) => action.shortcuts?.length).map(({ id, label, shortcuts = [] }) => ({ id, label, shortcuts })));
  // Reviewing first: those are the keys used all day.
  const rows = $derived([
    ...all.filter(({ id }) => id.startsWith('file.')),
    // The diff, the history and the commit form own these.
    { id: 'diff.note', label: t('diff.mark.add'), shortcuts: ['↑', '↓', 'Enter'] },
    { id: 'diff.find', label: t('diff.find'), shortcuts: ['Ctrl+F'] },
    { id: 'history.find', label: t('history.search'), shortcuts: ['Ctrl+F'] },
    ...all.filter(({ id }) => !id.startsWith('file.')),
  ]);

  export function show() {
    if (!dialog.open) dialog.showModal();
  }
</script>

<dialog class="popover step-dialog shortcut-sheet" aria-labelledby="shortcuts-heading" bind:this={dialog}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}>
  <header>
    <h2 id="shortcuts-heading">{t('commands.shortcuts')}</h2>
    <button class="icon-button" aria-label={t('commands.closeShortcuts')} onclick={() => dialog.close()}><X /></button>
  </header>
  <dl>
    {#each rows as row (row.id)}
      <div><dt>{row.label}</dt><dd>{#each row.shortcuts as shortcut (shortcut)}<kbd>{shortcut}</kbd>{/each}</dd></div>
    {/each}
  </dl>
</dialog>

<style>
  header, dl > div { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  h2, dl, dd { margin: 0; }
  h2 { font-size: 16px; }
  dl { margin-top: 10px; }
  dl > div { min-height: 32px; border-top: 1px solid var(--rule); }
  dd { display: flex; gap: 6px; }
</style>
