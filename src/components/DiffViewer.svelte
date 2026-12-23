<script lang="ts">
  import '../diff.css';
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
    patch, path, oldText, newText, metadata, compare, context, theme = 'system', colorblind = false, fit = false,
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

  /** Counts are filled in by the viewer, which knows only plural messages of this shape. */
  const unchanged = $derived(`{count, plural, one {${t('diff.unchanged', { count: 1, n: '#' })}} other {${t('diff.unchanged', { count: 2, n: '#' })}}}`);
  const options: ViewerOptions = $derived({ theme, layout: split ? 'split' : 'unified', labels: { unchanged, rest: t('diff.rest') } });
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

  /** A line's text, also of one the reader unfolded, which the patch does not have. */
  export function getLineText(line: ViewerLine): string | undefined {
    return controls?.text(line) ?? undefined;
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

    function updateSelection(range: SelectedLineRange | null, line: ViewerLine | null) {
      if (abort.signal.aborted) return;
      selection = range;
      copyStatus = '';
      if (range && anchor && cursor && range.start === anchor.line && range.end === cursor.line) return;
      anchor = undefined;
      cursor = line;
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
      : lineText(patch, next.side, next.line) ?? getLineText(next);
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
        const input = { patch, path, oldText, newText, compare, context, metadata: metadata?.previousPath ? { previousPath: metadata.previousPath } : undefined };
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
    color: var(--syn-text);
    background: var(--editor);
    --diffs-font-family: var(--font-mono, "Cascadia Code", Consolas, monospace);
    /* === and => read as the characters they are. */
    font-variant-ligatures: none;
    --diffs-font-size: 14px;
    --diffs-line-height: 21px;
    --diffs-gap-block: 0px;
    --diffs-scrollbar-gutter-override: 0px;
    --viewer-focus: light-dark(#4c50ba, #a9adff);
    /* The signs. Rows, gutters and code get their colors in diff/style.ts. */
    --diffs-addition-color-override: var(--add-text);
    --diffs-deletion-color-override: var(--remove-text);
    --diffs-bg-selection-override: var(--accent);
    --diffs-bg-selection-number-override: var(--accent);
    --diffs-bg-addition-emphasis-override: var(--add-word);
    --diffs-bg-deletion-emphasis-override: var(--remove-word);
  }

  .diff-viewer[data-theme='light'] { color-scheme: light; }
  .diff-viewer[data-theme='dark'] { color-scheme: dark; }
  /* Light text on dark looks heavier than it is. */
  .diff-viewer[data-theme='dark'] { font-weight: 350; }
  @media (prefers-color-scheme: dark) { .diff-viewer[data-theme='system'] { font-weight: 350; } }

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
