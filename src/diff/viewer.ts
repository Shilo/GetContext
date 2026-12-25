import { CodeView, i18n } from '@pierre/diffs';
import type { CodeViewOptions, FileDiffMetadata, SelectedLineRange, SelectionSide, SupportedLanguages } from '@pierre/diffs';
import type { WorkerPoolManager } from '@pierre/diffs/worker';
import { getLocale } from 'whisper-i18n/svelte';
import { highlightLanguage } from './language';
import { completes, endsFile, parseDiff } from './patch';
import type { DiffInput } from './patch';
import { currentLine, rowLines, selectionText } from './selection';
import type { DiffLayout } from './selection';
import { diffCSS, fileCSS, GAP_HEIGHT } from './style';
import { codeThemes } from './theme';
import { LONG_DIFF, lineKey, type ViewerLine } from './line';
export type { ViewerLine } from './line';

export interface ViewerOptions {
  theme: 'light' | 'dark' | 'system';
  layout: DiffLayout;
  labels: ViewerLabels;
}

/** The viewer's own words, in the language of the interface. */
export interface ViewerLabels {
  /** How many lines are not shown, as an ICU message with `count`. */
  unchanged: string;
  /** What is below the last change, before the file was read. */
  rest: string;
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
  /** A line's text, if the diff has it: unfolding adds lines the patch does not. */
  text(line: ViewerLine): string | null;
  /** The lines in reading order, without those folded away. */
  lines(): ViewerLine[];
  /** Selects one line, the keyboard's place in the diff, or every line from `from` to it. */
  select(line: ViewerLine | null, from?: ViewerLine): void;
  /** Marks the lines with notes again, after the notes changed. */
  refreshMarks(): void;
  setOptions(options: ViewerOptions): void;
  destroy(): void;
}

/** The pool that colors `language`, or nothing: the code then stays plain. */
async function highlightPool(language: SupportedLanguages, signal: AbortSignal): Promise<WorkerPoolManager | undefined> {
  if (language === 'text' || typeof Worker === 'undefined') return;
  try {
    const { createHighlightPool } = await import('./worker');
    return signal.aborted ? undefined : createHighlightPool(codeThemes);
  } catch {
    // Keep showing the code when highlighting cannot start.
  }
}

/** Sizes the viewer works with before it has measured anything, and no space of its own around the code. */
const metrics: Pick<CodeViewOptions<undefined, undefined>, 'itemMetrics' | 'layout'> = { itemMetrics: { lineHeight: 21, hunkSeparatorHeight: GAP_HEIGHT, spacing: 0, paddingTop: 0, paddingBottom: 0 }, layout: { paddingTop: 0, paddingBottom: 0, gap: 0 } };

/** Until a language is set, the interface is in English. */
function say({ unchanged, rest }: ViewerLabels) {
  i18n.set({ locale: getLocale() || 'en', messages: { unmodifiedLines: unchanged, unknownUnmodifiedLines: rest } });
}

/** Lines shorter than this do not wrap, not even side by side, so their indentation is not worth reading. */
const MAY_WRAP = 24;

/** A wrapped line continues past its own indentation, which CSS cannot know. */
function hangWrapped(shadow: ShadowRoot) {
  for (const line of shadow.querySelectorAll<HTMLElement>('[data-line]')) {
    const text = line.textContent ?? '';
    if (text.length < MAY_WRAP) continue;
    const indent = /^[ \t]*/.exec(text)![0].replaceAll('\t', '  ').length;
    // Deeper code would leave a wrapped line no room.
    if (indent) line.style.setProperty('--getcontext-indent', `${Math.min(indent, 24)}ch`);
  }
}

/** A change that rewrites more of both its lines than this is two lines, not one edited line. */
const REWRITTEN = 0.6;

/** Takes the word marks off pairs that only share their place in the patch. Marking all of a line marks nothing. */
function markRewritten(shadow: ShadowRoot) {
  const marked = (line: Element) => {
    const total = line.textContent?.trim().length ?? 0;
    const spans = [...line.querySelectorAll('[data-diff-span]')].filter((span) => !span.parentElement?.closest('[data-diff-span]'));
    return total && spans.reduce((sum, span) => sum + (span.textContent?.trim().length ?? 0), 0) / total;
  };
  /** Paired lines share their row in the side-by-side layout, the second number of `data-line-index`. */
  const row = (line: HTMLElement) => line.dataset.lineIndex?.split(',')[1];
  const changed = (type: string) => [...shadow.querySelectorAll<HTMLElement>(`[data-line][data-line-type=change-${type}]`)]
    .map((line) => ({ line, row: row(line), much: marked(line) > REWRITTEN }));
  const [removed, added] = [changed('deletion'), changed('addition')];
  for (const [side, other] of [[removed, added], [added, removed]]) {
    const partners = new Map(other.map((item) => [item.row, item]));
    // In a long block the partner may not be drawn. Then the line speaks for both.
    for (const { line, row, much } of side) line.toggleAttribute('data-getcontext-rewritten', much && (partners.get(row)?.much ?? true));
  }
}

/** Says which function or section the code below folded lines is in, as Git's hunk headers do. */
function nameSections(shadow: ShadowRoot, { hunks }: FileDiffMetadata) {
  for (const gap of shadow.querySelectorAll<HTMLElement>('[data-separator][data-expand-index]')) {
    const name = hunks[Number(gap.dataset.expandIndex)]?.hunkContext?.replace(/\s*\{?\s*$/, '');
    const words = gap.querySelector<HTMLElement>('[data-unmodified-lines]');
    if (name && words) words.dataset.getcontextSection = name;
  }
}

/** Lets the keyboard unfold lines, which the viewer offers to the pointer only. Only one copy of the row is drawn, from the gutter across the code, and side by side that is the old file's gutter. */
function reachGaps(shadow: ShadowRoot, root: HTMLElement) {
  for (const words of shadow.querySelectorAll<HTMLElement>('[data-code]:not([data-additions]) [data-gutter] [data-expand-index] [data-unmodified-lines]:not([tabindex])')) {
    words.tabIndex = 0;
    words.role = 'button';
    words.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      event.preventDefault();
      event.stopPropagation();
      // Drawing the lines takes this row away. The code keeps the focus.
      root.focus({ preventScroll: true });
      words.click();
    });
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
    theme: codeThemes,
    themeType,
    preferredHighlighter: 'shiki-js',
    ...metrics,
    disableFileHeader: true,
    overflow: 'wrap',
    unsafeCSS: fileCSS,
    pointerEventsOnScroll: true,
    onPostRender: (container, _instance, phase) => {
      if (phase === 'unmount' || !container.shadowRoot) return;
      hangWrapped(container.shadowRoot);
      if (container.shadowRoot.querySelector('[data-line]')) onReady();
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
  /** `line` is the one line that is selected, where the keyboard goes on from. */
  onSelection: (range: SelectedLineRange | null, line: ViewerLine | null) => void,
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
  say(options.labels);
  const whole = fileDiff.type === 'new' || fileDiff.type === 'deleted' ? fileDiff.type : undefined;
  // To wrap, the viewer measures every line, which doubles the wait for a very long diff.
  const wraps = fileDiff.deletionLines.length + fileDiff.additionLines.length <= LONG_DIFF;
  const style = diffCSS({ whole, notes: Boolean(notes), endsFile: endsFile(fileDiff) });
  // The viewer ends every patch it can complete with a row to unfold, unless there is nothing to complete.
  const context = endsFile(fileDiff) && fileDiff.hunks.every((hunk) => !hunk.collapsedBefore) ? undefined : input.context;
  const codeOptions = (): CodeViewOptions<undefined, undefined> => ({
    ...metrics,
    theme: codeThemes,
    themeType: options.theme,
    diffStyle: options.layout,
    preferredHighlighter: 'shiki-js',
    diffIndicators: whole ? 'bars' : 'classic',
    disableBackground: Boolean(whole),
    lineDiffType: 'word-line',
    overflow: wraps ? 'wrap' : 'scroll',
    disableFileHeader: true,
    hunkSeparators: 'line-info-basic',
    expansionLineCount: 20,
    unsafeCSS: style,
    ...context ? {
      loadDiffFiles: async () => {
        try {
          const files = completes(input, fileDiff, await context.read());
          if (!files) throw new Error('The file changed since this diff was read.');
          return files;
        } catch (error) {
          // The viewer only logs it. A review the reader has left has nothing to say.
          if (!signal.aborted) context.failed();
          throw error;
        }
      },
    } : {},
    enableLineSelection: true,
    pointerEventsOnScroll: true,
    onSelectedLinesChange: (selection) => {
      const range = selection?.range;
      const one = range && range.start === range.end && (range.endSide ?? range.side) === range.side;
      onSelection(range ?? null, one ? currentLine(fileDiff, { side: range.side ?? 'additions', line: range.start }) : null);
    },
    ...notes ? {
      onLineClick: (props: { lineNumber: number; annotationSide?: SelectionSide }) => {
        // Selecting code to copy is not asking for a note.
        if (String(root.ownerDocument.getSelection() ?? '')) return;
        notes.onLine(currentLine(fileDiff, { side: props.annotationSide ?? 'additions', line: props.lineNumber }));
      },
    } : {},
    onPostRender: (container, _instance, phase) => {
      if (phase === 'unmount') return;
      if (container.shadowRoot) {
        if (wraps) hangWrapped(container.shadowRoot);
        // A new or deleted file has no pairs of lines.
        if (!whole) markRewritten(container.shadowRoot);
        nameSections(container.shadowRoot, fileDiff);
        reachGaps(container.shadowRoot, root);
      }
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
    { getLinePosition(line: number, side?: SelectionSide): { top: number } | undefined; isLineInCollapsedContext(line: number): boolean } | undefined;

  return {
    openFind: (query) => view.openSearch({ mode: 'find', scope: 'all', query }),
    linePosition: ({ side, line }) => {
      const item = view.items[0];
      const position = instance()?.getLinePosition(line, side);
      const container = root.firstElementChild;
      if (!item || !position || !container) return undefined;
      return container.getBoundingClientRect().top - root.getBoundingClientRect().top + (item.top ?? 0) + position.top;
    },
    text: ({ side, line }) => selectionText(fileDiff, { start: line, end: line, side }, options.layout),
    lines: () => {
      const owner = instance();
      return rowLines(fileDiff, options.layout, (line) => owner?.isLineInCollapsedContext(line) ?? false);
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
      const { theme, layout } = options;
      options = next;
      say(next.labels);
      if (next.theme === theme && next.layout === layout) return;
      view.setOptions(codeOptions());
    },
    destroy,
  };
}
