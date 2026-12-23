<script lang="ts">
  // A whole file with line numbers and colors. The plain text shows first and
  // stays when the viewer cannot start.
  import '../diff.css';
  import { untrack } from 'svelte';
  import type { ViewerOptions } from '../diff/viewer';
  import { t } from 'whisper-i18n/svelte';

  let { path, text, theme }: { path: string; text: string; theme: ViewerOptions['theme'] } = $props();

  let ready = $state(false);
  let viewer = $state.raw<{ setTheme(theme: ViewerOptions['theme']): void }>();
  $effect(() => viewer?.setTheme(theme));

  function attach(node: HTMLElement, name: string, contents: string) {
    const abort = new AbortController();
    let mounted: { setTheme(theme: ViewerOptions['theme']): void; destroy(): void } | undefined;
    void import('../diff/viewer').then(async ({ mountFile }) => {
      mounted = await mountFile(node, name, contents, theme, () => { ready = !abort.signal.aborted; }, abort.signal);
      if (abort.signal.aborted) mounted?.destroy();
      else viewer = mounted;
    }).catch(() => { /* The plain text stays. */ });
    return () => {
      abort.abort();
      mounted?.destroy();
      ready = false;
      viewer = undefined;
    };
  }
</script>

<div class="code-file" data-theme={theme}>
  {#if !ready}<pre class="review-pane-code">{text}</pre>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll the file.) -->
  <div class={['view', { waiting: !ready }]} inert={!ready} tabindex="0" role="group" aria-label={t('files.preview')}
    {@attach (node) => { const name = path, contents = text; return untrack(() => attach(node, name, contents)); }}></div>
</div>

<style>
  .code-file {
    display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    height: 100%;
    background: var(--editor);
    font-variant-ligatures: none;
    color-scheme: light dark;
    --diffs-font-family: var(--font-mono, "Cascadia Code", Consolas, monospace);
    --diffs-font-size: 14px;
    --diffs-line-height: 21px;
  }
  .code-file[data-theme='light'] { color-scheme: light; }
  .code-file[data-theme='dark'] { color-scheme: dark; font-weight: 350; }
  @media (prefers-color-scheme: dark) { .code-file[data-theme='system'] { font-weight: 350; } }
  .code-file > * { grid-area: 1 / 1; min-width: 0; min-height: 0; overflow: auto; }
  .waiting { opacity: 0; pointer-events: none; }
  .view:focus-visible { outline: 2px solid var(--focus, currentColor); outline-offset: -2px; }
</style>
