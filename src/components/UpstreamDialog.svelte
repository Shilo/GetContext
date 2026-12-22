<script lang="ts">
  // The question before a branch is published and linked to its remote branch.
  import { t } from 'whisper-i18n/svelte';
  import type { CheckoutStatus } from '../client';

  let dialog: HTMLDialogElement;
  let status = $state.raw<CheckoutStatus>();
  /** An upstream under another name, which publishing replaces. */
  const other = $derived(status?.publish && !status.upstreamGone ? status.upstream : null);

  export async function approve(asked: CheckoutStatus): Promise<boolean> {
    if (dialog.open) return false;
    status = asked;
    dialog.returnValue = '';
    dialog.showModal();
    return new Promise((resolve) => {
      dialog.addEventListener('close', () => resolve(dialog.returnValue === 'publish'), { once: true });
    });
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="upstream-heading">
  <form class="step-form" method="dialog">
    <h2 id="upstream-heading">{t('next.publishHeading', { branch: status?.branch ?? '' })}</h2>
    <p>{t('next.publishBody')}</p>
    {#if other}<p>{t('next.publishRelink', { upstream: other })}</p>{/if}
    <footer>
      <button class="button" value="cancel">{t('next.cancel')}</button>
      <button class="button primary" value="publish">{t('next.publish')}</button>
    </footer>
  </form>
</dialog>
