import { CodeView } from '@pierre/diffs';
import type { CodeViewOptions, FileDiffMetadata, SelectedLineRange, SelectionSide, SupportedLanguages } from '@pierre/diffs';
import type { WorkerPoolManager } from '@pierre/diffs/worker';
import { highlightLanguage } from './language';
import { parseDiff } from './patch';
import type { DiffInput } from './patch';
import { rowLines, selectionText } from './selection';
import type { DiffLayout } from './selection';
import { lineKey, type ViewerLine } from './line';
export type { ViewerLine } from './line';

export interface ViewerOptions {
  theme: 'light' | 'dark' | 'system';
  layout: DiffLayout;
}

/**
 * How a line is marked for notes: it has one, one kept from Claude's review,
 * one is being written, its card is pointed at, or Claude flagged it.
 */
export type LineMark = 'note' | 'kept' | 'picked' | 'lit' | 'flag';

/** Notes on lines. Without them the viewer takes no clicks on its lines. */
export interface LineNotes {
  onLine(line: ViewerLine): void;
  marks(): ReadonlyMap<string, LineMark>;
}

export interface ViewerControls {
  openFind(query?: string): void;
  selectedText(): string | null;
  /** The line's top, in pixels below the top of the viewer's element. */
  linePosition(line: ViewerLine): number | undefined;
  /** The lines in reading order, without those folded away. */
  lines(): ViewerLine[];
  /** Selects one line, the keyboard's place in the diff, or every line from `from` to it. */
  select(line: ViewerLine | null, from?: ViewerLine): void;
  /** Marks the lines with notes again, after the notes changed. */
  refreshMarks(): void;
  setOptions(options: ViewerOptions): void;
  destroy(): void;
}

const diffThemes = {
  light: 'github-light-high-contrast',
  dark: 'github-dark-high-contrast',
} as const;

// Inside the viewer's shadow root. The colours come from the shell's
// custom properties, which cross into it, and so do the labels, in the
// language of the interface: DiffViewer sets the --getcontext-* strings.
const noteCSS = `
[data-line][data-getcontext-note], [data-column-number][data-getcontext-note] { box-shadow: inset 0 0 0 999px var(--mark); }
[data-line][data-getcontext-note="picked"], [data-column-number][data-getcontext-note="picked"] { box-shadow: inset 0 0 0 999px var(--pick); }
[data-line][data-getcontext-note="lit"], [data-column-number][data-getcontext-note="lit"] { box-shadow: inset 0 0 0 999px var(--pick); }
[data-line] { cursor: pointer; }
[data-line]::after { display: inline-block; vertical-align: top; margin-left: 14px; padding: 0 9px; border-radius: 9px; font: 12px/18px var(--ui, system-ui); }
[data-line]:hover:not([data-getcontext-note])::after { content: var(--getcontext-add-note); color: var(--ink2); }
[data-line][data-getcontext-note="note"]::after, [data-line][data-getcontext-note="lit"]::after { content: var(--getcontext-your-note); margin-top: 1px; color: var(--ink); background: var(--note); box-shadow: inset 0 0 0 1px var(--note-rule); }
[data-line][data-getcontext-note="kept"]::after { content: var(--getcontext-kept-note); margin-top: 1px; color: var(--ink); background: var(--note); box-shadow: inset 0 0 0 1px var(--note-rule); }
[data-line][data-getcontext-note="flag"], [data-column-number][data-getcontext-note="flag"] { box-shadow: inset 0 0 0 999px var(--flag); }
[data-line][data-getcontext-note="flag"]::after { content: "✦ " var(--getcontext-ai-finding); margin-top: 1px; color: var(--ink); background: var(--ground); box-shadow: inset 0 0 0 1px var(--rule); }
`;

/** The pool that colors `language`, or nothing: the code then stays plain. */
async function highlightPool(language: SupportedLanguages, signal: AbortSignal): Promise<WorkerPoolManager | undefined> {
  if (language === 'text' || typeof Worker === 'undefined') return;
  try {
    const { createHighlightPool } = await import('./worker');
    return signal.aborted ? undefined : createHighlightPool(diffThemes);
  } catch {
    // Keep showing the code when highlighting cannot start.
  }
}

/** Shows a whole file with line numbers. Returns how to change the theme and take it down. */
export async function mountFile(
  root: HTMLElement, path: string, text: string, theme: ViewerOptions['theme'], onReady: () => void, signal: AbortSignal,
): Promise<{ setTheme(theme: ViewerOptions['theme']): void; destroy(): void } | undefined> {
  const language = highlightLanguage(path, text.split('\n').length, text.length);
  const pool = await highlightPool(language, signal);
  if (signal.aborted) return;
  const codeOptions = (themeType: ViewerOptions['theme']): CodeViewOptions<undefined, undefined> => ({
    theme: diffThemes,
    themeType,
    preferredHighlighter: 'shiki-js',
    disableFileHeader: true,
    pointerEventsOnScroll: true,
    onPostRender: (container, _instance, phase) => {
      if (phase !== 'unmount' && container.shadowRoot?.querySelector('[data-line]')) onReady();
    },
  });
  const view = new CodeView<undefined, undefined>(codeOptions(theme), pool);
  function destroy() {
    try {
      view.cleanUp();
    } finally {
      pool?.terminate();
    }
  }
  try {
    view.setup(root);
    view.setItems([{ id: path, type: 'file', file: { name: path, contents: text, lang: pool ? language : 'text' } }]);
  } catch (error) {
    destroy();
    throw error;
  }
  return { setTheme: (next) => view.setOptions(codeOptions(next)), destroy };
}

export async function mountViewer(
  root: HTMLElement,
  input: DiffInput,
  getOptions: () => ViewerOptions,
  onReady: () => void,
  onSelection: (range: SelectedLineRange | null) => void,
  signal: AbortSignal,
  notes?: LineNotes,
): Promise<ViewerControls | undefined> {
  const fileDiff = parseDiff(input);
  if (!fileDiff || signal.aborted) return;

  const language = highlightLanguage(
    fileDiff.name,
    fileDiff.deletionLines.length + fileDiff.additionLines.length,
    fileDiff.deletionCharacterCount + fileDiff.additionCharacterCount,
  );
  const pool = await highlightPool(language, signal);
  if (signal.aborted) return;

  fileDiff.lang = pool ? language : 'text';
  let options = getOptions();
  const codeOptions = (): CodeViewOptions<undefined, undefined> => ({
    theme: diffThemes,
    themeType: options.theme,
    diffStyle: options.layout,
    preferredHighlighter: 'shiki-js',
    diffIndicators: 'classic',
    disableFileHeader: true,
    hunkSeparators: fileDiff.isPartial ? 'metadata' : 'line-info',
    enableLineSelection: true,
    pointerEventsOnScroll: true,
    onSelectedLinesChange: (selection) => onSelection(selection?.range ?? null),
    ...notes ? {
      unsafeCSS: noteCSS,
      onLineClick: (props: { lineNumber: number; annotationSide?: SelectionSide }) => {
        // Selecting code to copy is not asking for a note.
        if (String(root.ownerDocument.getSelection() ?? '')) return;
        notes.onLine({ side: props.annotationSide ?? 'additions', line: props.lineNumber });
      },
    } : {},
    onPostRender: (container, _instance, phase) => {
      if (phase === 'unmount') return;
      if (notes && container.shadowRoot) mark(container.shadowRoot);
      if (container.shadowRoot?.querySelector('[data-line]')) onReady();
      root.dispatchEvent(new CustomEvent('getcontext-layout', { bubbles: true }));
    },
  });

  /** Puts the note marks on the lines Pierre has rendered now. */
  function mark(shadow: ShadowRoot) {
    const marks = notes?.marks() ?? new Map<string, LineMark>();
    for (const element of shadow.querySelectorAll<HTMLElement>('[data-line], [data-column-number]')) {
      const number = Number(element.dataset.line ?? element.dataset.columnNumber);
      const deletion = element.dataset.lineType === 'change-deletion'
        || (element.dataset.lineType?.startsWith('context') && Boolean(element.closest('[data-deletions]')));
      const state = marks.get(lineKey({ side: deletion ? 'deletions' : 'additions', line: number }));
      if (state) element.dataset.getcontextNote = state;
      else delete element.dataset.getcontextNote;
    }
  }
  const view = new CodeView<undefined, undefined>(codeOptions(), pool);

  function destroy() {
    try {
      view.cleanUp();
    } finally {
      pool?.terminate();
    }
  }

  try {
    view.setup(root);
    view.setItems([{ id: fileDiff.name, type: 'diff', fileDiff }]);
  } catch (error) {
    destroy();
    throw error;
  }

  const instance = () => view.items[0]?.instance as
    { getLinePosition(line: number, side?: SelectionSide): { top: number } | undefined; isLineInCollapsedContext(line: number, side?: SelectionSide): boolean } | undefined;

  return {
    openFind: (query) => view.openSearch({ mode: 'find', scope: 'all', query }),
    linePosition: ({ side, line }) => {
      const item = view.items[0];
      const position = instance()?.getLinePosition(line, side);
      const container = root.firstElementChild;
      if (!item || !position || !container) return undefined;
      return container.getBoundingClientRect().top - root.getBoundingClientRect().top + (item.top ?? 0) + position.top;
    },
    lines: () => {
      const owner = instance();
      return rowLines(fileDiff, options.layout).filter(({ side, line }) => !owner?.isLineInCollapsedContext(line, side));
    },
    select: (line, from = line ?? undefined) => {
      if (!line || !from) view.clearSelectedLines();
      else view.setSelectedLines({ id: fileDiff.name, range: { start: from.line, side: from.side, end: line.line, endSide: line.side } });
    },
    refreshMarks: () => {
      for (const host of root.querySelectorAll('diffs-container')) if (host.shadowRoot) mark(host.shadowRoot);
    },
    selectedText: () => {
      const range = view.getSelectedLines()?.range;
      return range ? selectionText(fileDiff, range, options.layout) : null;
    },
    setOptions: (next) => {
      if (next.theme === options.theme && next.layout === options.layout) return;
      options = next;
      view.setOptions(codeOptions());
    },
    destroy,
  };
}
