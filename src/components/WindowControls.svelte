<script lang="ts">
  import { Minus, Square, X } from '@lucide/svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import { t } from 'whisper-i18n/svelte';

  let { onError }: { onError: (message: string) => void } = $props();
  const window = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let queried = 0;
    async function update() {
      const revision = ++queried;
      try {
        const next = await window.isMaximized();
        if (!disposed && queried === revision) maximized = next;
      } catch {
        // Resize and caption actions remain available if the state query fails.
      }
    }
    void window.onResized(update).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch(() => {});
    void update();
    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  async function act(action: 'minimize' | 'toggleMaximize' | 'close') {
    try {
      await window[action]();
      if (action === 'toggleMaximize') maximized = await window.isMaximized();
    } catch {
      onError(t('window.stateFailed'));
    }
  }
</script>

<div class="window-controls" role="group" aria-label={t('window.controls')}>
  <button aria-label={t('window.minimize')} title={t('window.minimize')} onclick={() => act('minimize')}><Minus /></button>
  <button aria-label={maximized ? t('window.restore') : t('window.maximize')} title={maximized ? t('window.restore') : t('window.maximize')} onclick={() => act('toggleMaximize')}>
    {#if maximized}
      <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" aria-hidden="true"><path d="M4.5 3.5v-2h6v6h-2m-7-4h7v7h-7z" /></svg>
    {:else}
      <Square />
    {/if}
  </button>
  <button class="close-window" aria-label={t('window.close')} title={t('window.close')} onclick={() => act('close')}><X /></button>
</div>

<style>
  .window-controls { display: flex; align-self: stretch; flex: none; }
  button {
    display: grid;
    place-items: center;
    width: 42px;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--label);
  }
  button:hover, button:active { background: var(--hover); }
  button.close-window:hover, button.close-window:active { background: #c42b1c; color: white; }
  button :global(svg) { width: 14px; height: 14px; stroke-width: 1.4; }
  @media (forced-colors: active) {
    button:hover, button:active { background: Highlight; color: HighlightText; }
  }
</style>
