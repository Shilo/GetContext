import { WorkerPoolManager } from '@pierre/diffs/worker';
import type { ThemesType } from '@pierre/diffs';
import HighlightWorker from '@pierre/diffs/worker/worker-portable.js?worker';

/** The pool also marks the changed words, whatever the viewer asks for: one mark per line, not one per word. */
export function createHighlightPool(theme: ThemesType) {
  return new WorkerPoolManager({
    poolSize: 1,
    workerFactory: () => new HighlightWorker(),
    totalASTLRUCacheSize: 4,
  }, { preferredHighlighter: 'shiki-js', theme, lineDiffType: 'word-line' });
}
