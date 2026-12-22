<script lang="ts">
  // A revert that cannot simply run: its files, and for conflicts the choice to go on.
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { Refusal } from '../history-client';

  const LISTED = 50;
  let dialog: HTMLDialogElement;
  let refusal = $state.raw<Refusal>();
  let subject = $state('');

  export async function ask(why: Refusal, commit: string): Promise<boolean> {
    if (dialog.open) return false;
    refusal = why;
    subject = commit;
    dialog.returnValue = '';
    dialog.showModal();
    return new Promise((resolve) => {
      dialog.addEventListener('close', () => resolve(dialog.returnValue === 'revert'), { once: true });
    });
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="revert-heading">
  {#if refusal}
    <form class="step-form" method="dialog">
      <h2 id="revert-heading">{t('history.revertHeading', { subject })}</h2>
      <p>{refusal.kind === 'conflicts' ? t('history.revertWillConflict') : refusal.message}</p>
      <ul>
        {#each refusal.files.slice(0, LISTED) as file (file)}<li class="path">{file}</li>{/each}
        {#if refusal.files.length > LISTED}
          <li class="muted">{t('history.moreFiles', { count: refusal.files.length - LISTED, n: formatNumber(refusal.files.length - LISTED) })}</li>
        {/if}
      </ul>
      <footer>
        {#if refusal.kind === 'conflicts'}
          <button class="button" value="cancel">{t('next.cancel')}</button>
          <button class="button primary" value="revert">{t('history.revertAnyway')}</button>
        {:else}
          <button class="button bordered" value="cancel">{t('history.close')}</button>
        {/if}
      </footer>
    </form>
  {/if}
</dialog>

<style>
  ul { display: grid; gap: 4px; max-height: 30vh; margin: 0; padding: 10px 12px; overflow: auto; list-style: none; border: 1px solid var(--rule); border-radius: 8px; }
  li { overflow-wrap: anywhere; }
  h2 { overflow-wrap: anywhere; }
</style>
