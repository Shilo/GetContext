import { CodeView, processFile } from '@pierre/diffs';
import { WorkerPoolManager } from '@pierre/diffs/worker';
import HighlightWorker from '@pierre/diffs/worker/worker.js?worker';

export function mount(root, { name, patch, oldText, newText }) {
  const worker = new WorkerPoolManager({
    poolSize: 1,
    workerFactory: () => new HighlightWorker(),
  }, { preferredHighlighter: 'shiki-js', langs: ['javascript'] });
  worker.initialize().catch(error => console.error(error));
  let search;
  const view = new CodeView({
    diffStyle: 'unified',
    enableLineSelection: true,
    pointerEventsOnScroll: true,
    onSearchStateChange: state => { search = state; },
  }, worker);
  const fileDiff = processFile(patch, {
    oldFile: { name, contents: oldText },
    newFile: { name, contents: newText },
    throwOnError: true,
  });
  view.setup(root);
  view.setItems([{ id: name, type: 'diff', fileDiff }]);
  const shadow = () => root.querySelector('diffs-container')?.shadowRoot;
  const rows = () => shadow()?.querySelectorAll('[data-line]') ?? [];

  // The read-only viewer exposes line selections. Use the source model so
  // copy survives DOM virtualization. Mixed-side selections need a Git-row
  // serializer, outside the scope of this same-side comparison.
  root.addEventListener('keydown', event => {
    if (!event.ctrlKey || event.key.toLowerCase() !== 'c') return;
    const selection = view.getSelectedLines()?.range;
    if (!selection?.side || (selection.endSide && selection.endSide !== selection.side)) return;
    const start = Math.min(selection.start, selection.end);
    const end = Math.max(selection.start, selection.end);
    const lines = selection.side === 'deletions' ? fileDiff.deletionLines : fileDiff.additionLines;
    event.preventDefault();
    void navigator.clipboard.writeText(lines.slice(start - 1, end).join('').replace(/\n$/, ''));
  });

  return {
    scroller: root,
    rows,
    layout: () => shadow()?.querySelector('pre[data-diff-type="single"]') ? 'unified' : undefined,
    fidelity: () => ({ hunks: fileDiff.hunks.length, unifiedLines: fileDiff.unifiedLineCount }),
    highlighted: () => !!shadow()?.querySelector('[data-line] span[style*="--diffs-token"]'),
    scrollToLine: lineNumber => view.scrollTo({
      type: 'line', id: name, lineNumber, side: 'additions', align: 'center', behavior: 'instant',
    }),
    point: line => {
      const gutter = shadow()?.querySelector(`[data-column-number="${line}"][data-line-type="change-addition"]`);
      if (!gutter) return null;
      const { x, y, width, height } = gutter.getBoundingClientRect();
      return { x: x + width / 2, y: y + height / 2 };
    },
    selection: () => view.getSelectedLines(),
    find: query => view.openSearch({ scope: 'all', query }),
    next: () => view.navigateSearch('next'),
    search: () => search && { matchCount: search.matchCount, searching: search.searching },
  };
}
