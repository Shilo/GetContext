<script lang="ts">
  // One question before one write. Rendered only while it is asked.
  import { onMount } from 'svelte';
  import type { Snippet } from 'svelte';
  import { t } from 'whisper-i18n/svelte';

  let { title, accept, children, onAccept, onClose }: {
    title: string;
    /** The button that writes, naming what it does. */
    accept: string;
    children: Snippet;
    /** Runs the write. A rejection is shown here and the dialog stays. */
    onAccept: () => Promise<void>;
    onClose: () => void;
  } = $props();

  const id = $props.id();
  let dialog: HTMLDialogElement;
  let cancel: HTMLButtonElement;
  let busy = $state(false);
  let error = $state('');

  onMount(() => {
    dialog.showModal();
    cancel.focus();
  });

  async function run() {
    busy = true;
    error = '';
    try {
      await onAccept();
      dialog.close();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby={`${id}-title`} onclose={onClose} oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <h2 id={`${id}-title`}>{title}</h2>
  {@render children()}
  {#if error}<p class="warning-text" role="alert">{error}</p>{/if}
  <footer>
    <button class="button bordered" bind:this={cancel} disabled={busy} onclick={() => dialog.close()}>{t('shell.cancel')}</button>
    <button class="button primary" disabled={busy} onclick={run}>{accept}</button>
  </footer>
</dialog>

<style>
  dialog {
    width: min(520px, 94vw); max-height: 88vh; overflow: auto; padding: 20px 24px; border: 0; border-radius: 10px;
    color: var(--label); background: var(--floating); box-shadow: var(--shadow); overflow-wrap: anywhere;
  }
  dialog::backdrop { background: rgb(5 10 17 / 47%); }
  h2 { font-size: 18px; }
  dialog :global(p) { margin-top: 10px; line-height: 1.5; }
  footer { display: flex; flex-wrap: wrap; justify-content: end; gap: 8px; margin-top: 18px; }
</style>
