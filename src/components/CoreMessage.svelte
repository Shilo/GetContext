<script lang="ts">
  // A message from the core, with what Git or a hook printed kept apart and easy to select.
  import { splitOutput } from '../operation';

  let { message, alert = false }: { message: string; alert?: boolean } = $props();
  const parts = $derived(splitOutput(message));
</script>

<div class="core-message" role={alert ? 'alert' : undefined}>
  <p class="warning-text">{parts.text}</p>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex: long output scrolls, which needs the keyboard too -->
  {#if parts.output}<pre tabindex="0">{parts.output}</pre>{/if}
</div>
