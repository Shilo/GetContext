<script lang="ts">
  import { untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { SelectedLineRange } from '@pierre/diffs';
  import type { DiffInput } from '../diff/patch';
  import type { ViewerControls, ViewerOptions } from '../diff/viewer';

  type State = 'text' | 'loading' | 'empty' | 'binary' | 'large' | 'error';
  type UnavailableState = Exclude<State, 'text'>;
  interface Props extends DiffInput {
    theme?: ViewerOptions['theme'];
    colorblind?: boolean;
    split?: boolean;
    state?: State;
    placeholder?: Snippet<[UnavailableState]>;
    /** Grow to the diff's height inside a page that scrolls, instead of scrolling itself. */
    fit?: boolean;
  }

  let {
    patch, path, oldText, newText, metadata, compare, theme = 'system', colorblind = false, fit = false,
    split = false, state: diffState = 'text', placeholder,
  }: Props = $props();

  const messages = {
    loading: 'Loading diff…',
    empty: 'No text changes.',
    binary: 'This file contains binary data.',
    large: 'This diff is too large to display.',
    error: 'Could not load the diff.',
  };

  let controls = $state.raw<ViewerControls>();
  let ready = $state(false);
  let selection = $state.raw<SelectedLineRange | null>(null);
  let copyStatus = $state('');
  let pendingFind: { query?: string } | undefined;

  const options: ViewerOptions = $derived({ theme, layout: split ? 'split' : 'unified' });
  $effect(() => controls?.setOptions(options));

  /** Open the focused file's find panel from the parent menu or command palette. */
  export function openFind(query?: string) {
    if (ready && controls) controls.openFind(query);
    else if (diffState === 'text' && patch) pendingFind = { query };
  }

  /** Read the current gutter selection for copy and hand-off actions. */
  export function getSelectedText() {
    return controls?.selectedText() ?? null;
  }

  /** Read the gutter selection's source line numbers and sides. */
  export function getSelectedRange() {
    return selection ? { ...selection } : null;
  }

  function attachViewer(node: HTMLElement, input: DiffInput) {
    const abort = new AbortController();
    let mounted: ViewerControls | undefined;
    let frame = 0;

    function load() {
      observer.disconnect();
      // Give the selectable text a paint before importing the enhanced viewer.
      frame = requestAnimationFrame(() => {
        frame = requestAnimationFrame(async () => {
          try {
            const { mountViewer } = await import('../diff/viewer');
            if (abort.signal.aborted) return;
            mounted = await mountViewer(node, input, () => options, reveal, updateSelection, abort.signal);
            if (abort.signal.aborted) mounted?.destroy();
            else controls = mounted;
          } catch {
            // The original patch stays available when enhancement fails.
          }
        });
      });
    }

    function reveal() {
      if (abort.signal.aborted || ready) return;
      const restoreFocus = document.activeElement === node.previousElementSibling;
      ready = true;
      requestAnimationFrame(() => {
        if (abort.signal.aborted) return;
        if (pendingFind && mounted) {
          mounted.openFind(pendingFind.query);
          pendingFind = undefined;
        } else if (restoreFocus && document.activeElement === document.body) node.focus();
      });
    }

    function updateSelection(range: SelectedLineRange | null) {
      if (abort.signal.aborted) return;
      selection = range;
      copyStatus = '';
    }

    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) load();
    });
    observer.observe(node);
    node.addEventListener('keydown', handleViewerKey, { signal: abort.signal });

    return () => {
      abort.abort();
      observer.disconnect();
      cancelAnimationFrame(frame);
      try {
        mounted?.destroy();
      } finally {
        ready = false;
        controls = undefined;
        pendingFind = undefined;
        selection = null;
        copyStatus = '';
      }
    };
  }

  async function copyLines(text: string) {
    const source = controls;
    try {
      await navigator.clipboard.writeText(text);
      if (controls === source) copyStatus = 'Copied lines';
    } catch {
      if (controls === source) copyStatus = 'Could not copy lines';
    }
  }

  function copySelection() {
    const text = getSelectedText();
    if (text !== null) void copyLines(text);
  }

  function handleViewerKey(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.key.toLowerCase() !== 'c') return;
    if (event.target instanceof Element && event.target.closest('input, textarea, [contenteditable]')) return;
    if (window.getSelection()?.isCollapsed === false) return;
    const text = getSelectedText();
    if (text === null) return;
    event.preventDefault();
    void copyLines(text);
  }
</script>

<div class={['diff-viewer', { fit }]} data-theme={theme} data-colorblind={colorblind} aria-label={`Diff for ${path}`} role="region">
  {#if diffState !== 'text'}
    {#if placeholder}
      {@render placeholder(diffState)}
    {:else}
      <p class="empty" role={diffState === 'error' ? 'alert' : 'status'}>{messages[diffState]}</p>
    {/if}
  {:else if patch || compare}
    {#if !ready && patch}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll the patch.) -->
      <pre tabindex="0" class="plain" aria-label="Git patch">{patch}</pre>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll and search the diff.) -->
    <div
      class={['viewport', { waiting: !ready }]}
      inert={!ready}
      tabindex="0"
      role="group"
      aria-label="Diff lines. Press Control or Command F to find."
      {@attach (node) => {
        const input = { patch, path, oldText, newText, compare, metadata: metadata?.previousPath ? { previousPath: metadata.previousPath } : undefined };
        return untrack(() => attachViewer(node, input));
      }}
    ></div>
    {#if selection}
      <div class="selection-actions">
        <span role="status">{copyStatus}</span>
        <button type="button" onclick={copySelection}>Copy lines</button>
      </div>
    {/if}
  {:else}
    {#if placeholder}
      {@render placeholder('empty')}
    {:else}
      <p class="empty">{messages.empty}</p>
    {/if}
  {/if}
</div>

<style>
  .diff-viewer {
    position: relative;
    display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    height: 100%;
    color-scheme: light dark;
    color: var(--text, light-dark(#20232d, #e0e3ed));
    background: var(--surface-1, light-dark(#fbfbfe, #1a1c25));
    --diffs-font-family: var(--font-mono, "Cascadia Code", Consolas, monospace);
    --diffs-font-size: 12px;
    --diffs-line-height: 20px;
    /* A scrollbar only under code with a line too long to fit, not an empty strip under every file. */
    --diffs-overflow-override: auto;
    --diffs-scrollbar-gutter-override: 0px;
    --viewer-focus: light-dark(#4c50ba, #a9adff);
    --viewer-add-hue: 155;
    --viewer-del-hue: 22;
    --diffs-addition-color-override: light-dark(
      oklch(0.43 0.11 var(--viewer-add-hue)), oklch(0.78 0.12 var(--viewer-add-hue))
    );
    --diffs-deletion-color-override: light-dark(
      oklch(0.45 0.13 var(--viewer-del-hue)), oklch(0.76 0.12 var(--viewer-del-hue))
    );
    --diffs-bg-addition-override: light-dark(
      oklch(0.97 0.03 var(--viewer-add-hue)), oklch(0.265 0.045 var(--viewer-add-hue))
    );
    --diffs-bg-deletion-override: light-dark(
      oklch(0.965 0.025 var(--viewer-del-hue)), oklch(0.265 0.05 var(--viewer-del-hue))
    );
    --diffs-bg-addition-emphasis-override: light-dark(
      oklch(0.89 0.07 var(--viewer-add-hue)), oklch(0.37 0.08 var(--viewer-add-hue))
    );
    --diffs-bg-deletion-emphasis-override: light-dark(
      oklch(0.89 0.06 var(--viewer-del-hue)), oklch(0.37 0.09 var(--viewer-del-hue))
    );
  }

  .diff-viewer[data-theme='light'] { color-scheme: light; }
  .diff-viewer[data-theme='dark'] { color-scheme: dark; }
  .diff-viewer[data-colorblind='true'] {
    --viewer-add-hue: 200;
    --viewer-del-hue: 62;
  }

  .plain, .viewport {
    grid-area: 1 / 1;
    overflow: auto;
    min-height: 0;
    min-width: 0;
  }

  .viewport.waiting { opacity: 0; pointer-events: none; }

  .fit { height: auto; grid-template: auto / minmax(0, 1fr); }
  .fit .viewport { overflow: visible; }
  .fit .plain { overflow: auto hidden; }

  .plain {
    margin: 0;
    padding: 8px 12px;
    font: var(--diffs-font-size)/var(--diffs-line-height) var(--diffs-font-family);
    tab-size: 4;
  }

  .empty { margin: 16px; }

  .selection-actions {
    position: absolute;
    z-index: 3;
    inset-block-end: 16px;
    inset-inline-end: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
    font: 12px system-ui, sans-serif;
  }

  .selection-actions button, .selection-actions span:not(:empty) {
    padding: 6px 10px;
    color: inherit;
    background: light-dark(#fff, #272b37);
    border: 1px solid light-dark(#a6aab8, #606579);
    border-radius: 5px;
    font: inherit;
  }

  .selection-actions button:hover { background: light-dark(#e9eaf2, #34394a); }

  .plain:focus-visible, .viewport:focus-visible, button:focus-visible {
    outline: 2px solid var(--viewer-focus);
    outline-offset: -2px;
  }
</style>
