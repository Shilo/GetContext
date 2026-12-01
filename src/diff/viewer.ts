import { CodeView } from '@pierre/diffs';
import type { CodeViewOptions, FileDiffMetadata, SelectedLineRange, SupportedLanguages } from '@pierre/diffs';
import type { WorkerPoolManager } from '@pierre/diffs/worker';
import { parseDiff } from './patch';
import type { DiffInput } from './patch';
import { selectionText } from './selection';
import type { DiffLayout } from './selection';

export interface ViewerOptions {
  theme: 'light' | 'dark' | 'system';
  layout: DiffLayout;
}

export interface ViewerControls {
  openFind(query?: string): void;
  selectedText(): string | null;
  setOptions(options: ViewerOptions): void;
  destroy(): void;
}

const languages: Readonly<Record<string, SupportedLanguages>> = {
  js: 'javascript', mjs: 'javascript', cjs: 'javascript',
  ts: 'typescript', mts: 'typescript', cts: 'typescript',
  rs: 'rust', py: 'python', json: 'json',
};

const diffThemes = {
  light: 'github-light-high-contrast',
  dark: 'github-dark-high-contrast',
} as const;

function highlightLanguage(diff: FileDiffMetadata): SupportedLanguages {
  const lineCount = diff.deletionLines.length + diff.additionLines.length;
  const charCount = diff.deletionCharacterCount + diff.additionCharacterCount;
  if (lineCount > 2_000 || charCount > 160_000) return 'text';
  const extension = /\.([a-z]+)$/i.exec(diff.name)?.[1].toLowerCase() ?? '';
  return Object.hasOwn(languages, extension) ? languages[extension] : 'text';
}

export async function mountViewer(
  root: HTMLElement,
  input: DiffInput,
  getOptions: () => ViewerOptions,
  onReady: () => void,
  onSelection: (range: SelectedLineRange | null) => void,
  signal: AbortSignal,
): Promise<ViewerControls | undefined> {
  const fileDiff = parseDiff(input);
  if (!fileDiff || signal.aborted) return;

  let pool: WorkerPoolManager | undefined;
  const language = highlightLanguage(fileDiff);
  if (language !== 'text' && typeof Worker !== 'undefined') {
    try {
      const { createHighlightPool } = await import('./worker');
      if (signal.aborted) return;
      pool = createHighlightPool(diffThemes);
    } catch {
      // Keep rendering the patch when highlighting cannot start.
    }
  }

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
    onPostRender: (container, _instance, phase) => {
      if (phase !== 'unmount' && container.shadowRoot?.querySelector('[data-line]')) onReady();
    },
  });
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

  return {
    openFind: (query) => view.openSearch({ mode: 'find', scope: 'all', query }),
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
