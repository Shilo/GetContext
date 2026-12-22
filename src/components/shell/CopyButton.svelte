<script lang="ts">
  import { Check, Clipboard } from '@lucide/svelte';
  import { t } from 'whisper-i18n/svelte';

  let { text, label }: {
    /** The text, or a way to read it when the button is pressed. */
    text: string | (() => Promise<string>);
    label: string;
  } = $props();

  let state = $state<'idle' | 'copied' | 'failed'>('idle');
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(timer));

  async function copy() {
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(typeof text === 'string' ? text : await text());
      state = 'copied';
    } catch {
      state = 'failed';
    }
    timer = setTimeout(() => { state = 'idle'; }, 4000);
  }
</script>

<button class="button bordered" onclick={copy}>{#if state === 'copied'}<Check />{:else}<Clipboard />{/if} {label}</button>
<span class={['copy-result', { 'warning-text': state === 'failed' }]} role="status">{state === 'copied' ? t('shell.copied') : state === 'failed' ? t('shell.copyFailed') : ''}</span>

<style>
  .copy-result { font-size: 13px; }
  .copy-result:empty { display: none; }
</style>
