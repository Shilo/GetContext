<script lang="ts">
  // Every message at the foot of the window. The region is always there, so a
  // screen reader hears what is added to it.
  import { X } from '../icons';
  import type { Snippet } from 'svelte';
  import { t } from 'whisper-i18n/svelte';
  import { STACK_ID } from '../message-stack';
  import type { Notices } from '../notices.svelte';

  let { notices, current, nameOf, children }: {
    notices: Notices;
    /** The checkout on screen. A message about another one names it. */
    current: string | undefined;
    nameOf: (checkoutId: string) => string;
    /** Messages that keep their own state, such as a running clone. */
    children?: Snippet;
  } = $props();

  /** The message goes from under the pointer, which then never leaves it. */
  function dismiss(id: number) {
    notices.dismiss(id);
    notices.hold(false);
  }
</script>

<div class="notice-stack" id={STACK_ID}>
  <!-- svelte-ignore a11y_no_static_element_interactions: only keeps messages from leaving while they are read -->
  <div class="notices" aria-live="polite" aria-atomic="false"
    onpointerenter={() => notices.hold(true)} onpointerleave={() => notices.hold(false)}
    onfocusin={() => notices.hold(true)} onfocusout={() => notices.hold(false)}>
    {#each notices.shown(current) as notice (notice.id)}
      <div class="notice" data-tone={notice.tone}>
        <span>{notice.checkoutId && notice.checkoutId !== current
          ? t('app.elsewhere', { destination: nameOf(notice.checkoutId), message: notice.text }) : notice.text}</span>
        {#each [notice.action, notice.second] as action, index (index)}
          {#if action}<button class="text-action" onclick={() => { dismiss(notice.id); action.run(); }}>{action.label}</button>{/if}
        {/each}
        <button class="icon-button" aria-label={t('app.dismiss')} onclick={() => dismiss(notice.id)}><X /></button>
      </div>
    {/each}
  </div>
  {@render children?.()}
</div>
