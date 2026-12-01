import { WorkerPoolManager } from '@pierre/diffs/worker';
import type { ThemesType } from '@pierre/diffs';
import HighlightWorker from '@pierre/diffs/worker/worker-portable.js?worker';

export function createHighlightPool(theme: ThemesType) {
  return new WorkerPoolManager({
    poolSize: 1,
    workerFactory: () => new HighlightWorker(),
    totalASTLRUCacheSize: 4,
  }, { preferredHighlighter: 'shiki-js', theme });
}
