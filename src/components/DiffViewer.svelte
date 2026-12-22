<script lang="ts">
  import { untrack } from 'svelte';
  import { lineText } from '../notes';
  import { t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { Snippet } from 'svelte';
  import type { SelectedLineRange } from '@pierre/diffs';
  import type { DiffInput } from '../diff/patch';
  import type { LineMark, LineNotes, ViewerControls, ViewerLine, ViewerOptions } from '../diff/viewer';

  type State = 'text' | 'loading' | 'empty' | 'binary' | 'large' | 'long' | 'error';
  type UnavailableState = Exclude<State, 'text'>;
  interface Props extends DiffInput {
    theme?: ViewerOptions['theme'];
    colorblind?: boolean;
    split?: boolean;
    state?: State;
    placeholder?: Snippet<[UnavailableState]>;
    /** Grow to the diff's height inside a page that scrolls, instead of scrolling itself. */
    fit?: boolean;
    /** A click on a line, or Enter on the keyboard's line, starts a note there. */
    onLine?: (line: ViewerLine, keyboard?: boolean) => void;
    /** Lines with notes, by `lineKey`. */
    marks?: ReadonlyMap<string, LineMark>;
  }

  let {
    patch, path, oldText, newText, metadata, compare, theme = 'system', colorblind = false, fit = false,
    split = false, state: diffState = 'text', placeholder, onLine, marks,
  }: Props = $props();

  const messages: Record<UnavailableState, WhisperKey> = {
    loading: 'diff.state.loading',
    empty: 'diff.state.empty',
    binary: 'diff.state.binary',
    large: 'diff.state.large', long: 'diff.state.large',
    error: 'diff.state.error',
  };

  /** A CSS string literal, for the labels the viewer's shadow CSS shows beside noted lines. */
  const cssText = (text: string) => `"${text.replace(/["\\]/g, '\\$&').replace(/\n/g, ' ')}"`;
  // Custom properties cross into Pierre's shadow root, where noteCSS reads them with var().
  const markLabels = $derived([
    `--getcontext-add-note: ${cssText(t('diff.mark.add'))}`,
    `--getcontext-your-note: ${cssText(t('diff.mark.note'))}`,
    `--getcontext-kept-note: ${cssText(t('diff.mark.kept'))}`,
    `--getcontext-ai-finding: ${cssText(t('diff.mark.flag'))}`,
  ].join('; '));

  let controls = $state.raw<ViewerControls>();
  let ready = $state(false);
  let selection = $state.raw<SelectedLineRange | null>(null);
  let copyStatus = $state<WhisperKey | ''>('');
  let pendingFind: { query?: string } | undefined;
  /** The keyboard's line, shown as the selected line. */
  let cursor = $state.raw<ViewerLine | null>(null);
  /** Where a selection made with Shift and the arrows began. */
  let anchor: ViewerLine | undefined;
  let cursorText = $state('');
  let viewportElement: HTMLElement | undefined;

  // Pierre reads the marks when it renders lines; lines already on screen are marked again here.
  $effect(() => {
    void marks;
    controls?.refreshMarks();
  });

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

  /** The line's top on screen, in client pixels, once the diff has rendered it. */
  export function linePosition(line: ViewerLine): number | undefined {
    const offset = controls?.linePosition(line);
    return offset === undefined || !viewportElement ? undefined : viewportElement.getBoundingClientRect().top + offset;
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
            const notes: LineNotes | undefined = onLine ? { onLine: (line) => onLine?.(line), marks: () => marks ?? new Map() } : undefined;
            mounted = await mountViewer(node, input, () => options, reveal, updateSelection, abort.signal, notes);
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
      if (range && anchor && cursor && range.start === anchor.line && range.end === cursor.line) return;
      anchor = undefined;
      cursor = range && range.start === range.end && (range.endSide ?? range.side) === range.side
        ? { side: range.side ?? 'additions', line: range.start } : null;
    }

    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) load();
    });
    observer.observe(node);
    node.addEventListener('keydown', handleViewerKey, { signal: abort.signal });
    viewportElement = node;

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
      if (controls === source) copyStatus = 'diff.copied';
    } catch {
      if (controls === source) copyStatus = 'diff.copyFailed';
    }
  }

  function copySelection() {
    const text = getSelectedText();
    if (text !== null) void copyLines(text);
  }

  /** Arrow keys move between lines, with Shift they select them, Enter starts a note on the line, Escape lets go of it. */
  function moveCursor(event: KeyboardEvent): boolean {
    if (!onLine || !controls || event.ctrlKey || event.metaKey || event.altKey) return false;
    if (event.shiftKey && (!cursor || !event.key.startsWith('Arrow'))) return false;
    if (event.target !== viewportElement) return false;
    if (event.key === 'Escape' && cursor) {
      controls.select(null);
      cursorText = '';
      return true;
    }
    if (event.key === 'Enter' && cursor) {
      onLine(cursor, true);
      return true;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp' && event.key !== 'Enter') return false;
    const lines = controls.lines();
    if (!lines.length) return false;
    const index = cursor ? lines.findIndex((line) => line.side === cursor?.side && line.line === cursor?.line) : -1;
    const next = index < 0 ? lines[event.key === 'ArrowUp' ? lines.length - 1 : 0]
      : lines[Math.max(0, Math.min(lines.length - 1, index + (event.key === 'ArrowUp' ? -1 : 1)))];
    anchor = event.shiftKey ? anchor ?? cursor ?? undefined : undefined;
    cursor = next;
    controls.select(next, anchor);
    const code = compare
      ? (next.side === 'deletions' ? compare.oldText : compare.newText).split('\n')[next.line - 1]
      : lineText(patch, next.side, next.line);
    const spoken = { line: next.line, code: code?.trim() ?? '' };
    cursorText = next.side === 'deletions' ? t('diff.cursorRemoved', spoken) : t('diff.cursor', spoken);
    showLine(next);
    return true;
  }

  /** Keeps the keyboard's line in view in whatever scrolls the diff. */
  function showLine(line: ViewerLine) {
    const top = linePosition(line);
    let scroller = viewportElement?.parentElement;
    while (scroller && !/(auto|scroll)/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement;
    if (top === undefined || !scroller) return;
    const box = scroller.getBoundingClientRect();
    // The file's header is sticky at the top of the page.
    const above = top - (box.top + 52);
    const below = top + 24 - box.bottom;
    if (above < 0) scroller.scrollTop += above;
    else if (below > 0) scroller.scrollTop += below;
  }

  function handleViewerKey(event: KeyboardEvent) {
    if (moveCursor(event)) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.key.toLowerCase() !== 'c') return;
    if (event.target instanceof Element && event.target.closest('input, textarea, [contenteditable]')) return;
    if (window.getSelection()?.isCollapsed === false) return;
    const text = getSelectedText();
    if (text === null) return;
    event.preventDefault();
    void copyLines(text);
  }
</script>

<div class={['diff-viewer', { fit }]} data-theme={theme} data-colorblind={colorblind} style={markLabels} aria-label={t('diff.region', { path })} role="region">
  {#if diffState !== 'text'}
    {#if placeholder}
      {@render placeholder(diffState)}
    {:else}
      <p class="empty" role={diffState === 'error' ? 'alert' : 'status'}>{t(messages[diffState])}</p>
    {/if}
  {:else if patch || compare}
    {#if !ready && patch}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll the patch.) -->
      <pre tabindex="0" class="plain" aria-label={t('diff.patch')}>{patch}</pre>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll and search the diff.) -->
    <div
      class={['viewport', { waiting: !ready }]}
      inert={!ready}
      tabindex="0"
      role="group"
      aria-label={onLine ? t('diff.linesWithNotes') : t('diff.lines')}
      {@attach (node) => {
        const input = { patch, path, oldText, newText, compare, metadata: metadata?.previousPath ? { previousPath: metadata.previousPath } : undefined };
        return untrack(() => attachViewer(node, input));
      }}
    ></div>
    {#if onLine}<span class="visually-hidden" role="status">{cursorText}</span>{/if}
    {#if selection}
      <div class="selection-actions">
        <span role="status">{copyStatus ? t(copyStatus) : ''}</span>
        <button type="button" onclick={copySelection}>{t('diff.copyLines')}</button>
      </div>
    {/if}
  {:else}
    {#if placeholder}
      {@render placeholder('empty')}
    {:else}
      <p class="empty">{t(messages.empty)}</p>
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
    --diffs-bg-override: var(--editor);
    --diffs-font-family: var(--font-mono, "Cascadia Code", Consolas, monospace);
    /* === and => read as the characters they are. */
    font-variant-ligatures: none;
    --diffs-font-size: 14px;
    --diffs-line-height: 21px;
    /* A scrollbar only under code with a line too long to fit, not an empty strip under every file. */
    --diffs-overflow-override: auto;
    /* No empty strip between a file’s header and its first line. */
    --diffs-gap-block: 0px;
    --diffs-scrollbar-gutter-override: 0px;
    --viewer-focus: light-dark(#4c50ba, #a9adff);
    --viewer-add-hue: 155;
    --viewer-del-hue: 22;
    /* Pierre mixes these targets into the background at 9–20%. */
    --diffs-bg-addition-number-override: light-dark(oklch(0.44 0.17 var(--viewer-add-hue)), oklch(0.77 0.17 var(--viewer-add-hue)));
    --diffs-bg-deletion-number-override: light-dark(oklch(0.47 0.19 var(--viewer-del-hue)), oklch(0.76 0.19 var(--viewer-del-hue)));
    --diffs-fg-number-addition-override: var(--diffs-addition-color-override);
    --diffs-fg-number-deletion-override: var(--diffs-deletion-color-override);
    --diffs-addition-color-override: light-dark(
      oklch(0.43 0.11 var(--viewer-add-hue)), oklch(0.78 0.12 var(--viewer-add-hue))
    );
    --diffs-deletion-color-override: light-dark(
      oklch(0.45 0.13 var(--viewer-del-hue)), oklch(0.76 0.12 var(--viewer-del-hue))
    );
    --diffs-bg-addition-override: light-dark(
      oklch(0.64 0.17 var(--viewer-add-hue)), oklch(0.69 0.17 var(--viewer-add-hue))
    );
    --diffs-bg-deletion-override: light-dark(
      oklch(0.61 0.17 var(--viewer-del-hue)), oklch(0.67 0.18 var(--viewer-del-hue))
    );
    --diffs-bg-addition-emphasis-override: light-dark(
      oklch(0.83 0.084 var(--viewer-add-hue)), oklch(0.37 0.08 var(--viewer-add-hue))
    );
    --diffs-bg-deletion-emphasis-override: light-dark(
      oklch(0.837 0.074 var(--viewer-del-hue)), oklch(0.37 0.09 var(--viewer-del-hue))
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

  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }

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
