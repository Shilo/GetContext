import { javascript } from '@codemirror/lang-javascript';
import { defaultHighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { Change, getChunks, getOriginalDoc, unifiedMergeView } from '@codemirror/merge';
import { findNext, getSearchQuery, openSearchPanel, SearchQuery, search, setSearchQuery } from '@codemirror/search';
import { EditorState, Text } from '@codemirror/state';
import { EditorView, lineNumbers } from '@codemirror/view';

function gitChanges(before, after, patch) {
  const oldDoc = Text.of(before.split('\n'));
  const newDoc = Text.of(after.split('\n'));
  const range = (doc, start, count) => {
    const offset = line => line > doc.lines ? doc.length : doc.line(line).from;
    const line = Number(start) + (count === '0' ? 1 : 0);
    return [offset(line), offset(line + Number(count ?? 1))];
  };
  return Array.from(patch.matchAll(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/gm),
    ([, oldStart, oldCount, newStart, newCount]) =>
      new Change(...range(oldDoc, oldStart, oldCount), ...range(newDoc, newStart, newCount)));
}

export function mount(root, { oldText, newText, patchZeroContext }, useGit) {
  const view = new EditorView({
    parent: root,
    doc: newText,
    extensions: [
      EditorState.readOnly.of(true),
      javascript(),
      syntaxHighlighting(defaultHighlightStyle),
      lineNumbers(),
      search(),
      unifiedMergeView({
        original: oldText,
        mergeControls: false,
        allowInlineDiffs: false,
        collapseUnchanged: {},
        diffConfig: useGit ? {
          override: (before, after) => gitChanges(before, after, patchZeroContext),
        } : undefined,
      }),
    ],
  });
  return {
    scroller: view.scrollDOM,
    rows: () => root.querySelectorAll('.cm-line, .cm-deletedLine del'),
    layout: () => root.querySelectorAll('.cm-editor').length === 1 &&
      root.querySelector('.cm-deletedChunk') ? 'unified' : undefined,
    fidelity: () => {
      const { chunks } = getChunks(view.state);
      const lineCount = (doc, from, end, to) => to === from
        ? 0
        : doc.lineAt(end).number - doc.lineAt(from).number + 1;
      return {
        chunks: chunks.length,
        impreciseChunks: chunks.filter(chunk => !chunk.precise).length,
        added: chunks.reduce((sum, chunk) =>
          sum + lineCount(view.state.doc, chunk.fromB, chunk.endB, chunk.toB), 0),
        deleted: chunks.reduce((sum, chunk) =>
          sum + lineCount(getOriginalDoc(view.state), chunk.fromA, chunk.endA, chunk.toA), 0),
      };
    },
    highlighted: () => !!root.querySelector('.cm-line span[class], .cm-deletedLine span[class]'),
    scrollToLine: line => view.dispatch({
      effects: EditorView.scrollIntoView(view.state.doc.line(line).from, { y: 'center' }),
    }),
    point: (line, end) => {
      const range = view.state.doc.line(line);
      const coords = view.coordsAtPos(end ? range.to : range.from, end ? -1 : 1);
      return coords && { x: coords.left + (end ? 1 : 0), y: (coords.top + coords.bottom) / 2 };
    },
    selection: () => view.state.selection.main.toJSON(),
    find: query => {
      openSearchPanel(view);
      view.dispatch({ effects: setSearchQuery.of(new SearchQuery({ search: query })) });
    },
    next: () => findNext(view),
    search: () => ({
      matchCount: Array.from(getSearchQuery(view.state).getCursor(view.state)).length,
      searching: false,
    }),
  };
}
