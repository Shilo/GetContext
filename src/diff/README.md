# Diff viewer

Import `DiffViewer` from `src/components/DiffViewer.svelte` and give its containing pane a bounded height. A grid or flex pane should allow it to shrink with `min-height: 0` and `min-width: 0`. The viewer owns its scrollbar. The parent owns file headings and actions.

| Prop | Type | Behavior |
| --- | --- | --- |
| `patch` | `string` | Git unified text patch for one file. Standard Git headers or a bare `@@ …` hunk sequence work. Pass an empty string when there is no patch. |
| `path` | `string` | Current repository-relative file path. Used for the region label and language selection. |
| `oldText`, `newText` | `string \| undefined` | Optionally pass both complete file versions. Use `''` for a missing side on an addition or deletion. Matching snapshots let the viewer expand omitted context and copy through it. A missing or stale snapshot leaves the patch as the source of truth. |
| `context` | `WholeVersions \| undefined` | Reads both whole versions when the reader unfolds lines the patch leaves out, and hears when that failed. The viewer refuses versions the patch was not made from, such as a file edited since. Without it folded lines stay folded. |
| `metadata` | `{ previousPath?: string }` | Optional pathname override for a rename or move. |
| `theme` | `'system' \| 'light' \| 'dark'` | Defaults to `'system'`. |
| `colorblind` | `boolean` | Defaults to `false`. `true` selects teal and orange change colors. In both palettes added lines have a solid bar and removed lines a broken one. |
| `split` | `boolean` | Defaults to `false` (unified) at every width. |
| `state` | `'text' \| 'loading' \| 'empty' \| 'binary' \| 'large' \| 'long' \| 'error'` | Defaults to `'text'`. The parent classifies the response and supplies the other states. An empty patch in text mode renders the empty state. |
| `placeholder` | `Snippet<['loading' \| 'empty' \| 'binary' \| 'large' \| 'long' \| 'error']>` | Optional parent-supplied content for the selected state, such as a retry, external open action, or image preview. |

```svelte
<DiffViewer {patch} {path} {theme} bind:this={viewer}>
  {#snippet placeholder(state)}
    {#if state === 'error'}
      <button onclick={retry}>Retry diff</button>
    {:else}
      <p>{diffMessage[state]}</p>
    {/if}
  {/snippet}
</DiffViewer>
```

The component instance exposes `openFind(query?: string): void`, `getSelectedText(): string | null` and `getSelectedRange(): SelectedLineRange | null`. Use `openFind()` for the parent file menu or command palette. Ctrl+F or Cmd+F opens the same scoped panel while the diff is focused. Search includes additions and deletions.

Click a gutter line and Shift-click to extend the selection. Ctrl+C, Cmd+C, and the contextual **Copy lines** button all serialize from the source model. A same-side range copies that file side. Mixed-side unified copy follows reading order. Mixed-side split copy walks selected rows from top to bottom, emitting the old cell before the new cell. Shared context appears once. Partial patches omit unavailable lines. The model preserves whitespace and interior line endings and excludes patch markers, hunk headers, and the final selected line terminator. Windows may normalize line endings on the system clipboard. `getSelectedRange()` returns one-based `start` and `end` and optional `side` and `endSide` values of `'deletions'` or `'additions'`. Missing `side` means additions. Missing `endSide` means the starting side.

The selectable Git patch paints before Pierre loads. It stays available if enhancement fails or there are only header changes. Highlighting loads for visible files of every type Pierre and [language.ts](language.ts) know, with at most 2,000 total source lines and 160,000 total source characters across both sides. Pierre uses a Shiki JavaScript worker for eligible files. Its distribution can still emit optional grammars and themes as lazy Vite assets.

Colors come from [diff.css](../diff.css), through [theme.ts](theme.ts) for syntax and [style.ts](style.ts) for rows, gutters, word marks and folded lines. `style.ts` goes into Pierre's shadow root as its last cascade layer. The words on a folded row come from the interface's language. Long lines wrap, except in a diff of more than `LONG_DIFF` lines ([line.ts](line.ts)): to wrap, Pierre measures every line, which doubles the wait there. Word marks need `lineDiffType` in [worker.ts](worker.ts) too, because the pool ignores the view's own value.

Run `npm test` for the patch model and `node --test src/diff/browser/viewer.browser.mjs` for the standalone Vite production build in headless Edge. Set `DIFF_BROWSER_PATH` to use another Chromium executable. The browser test prints gzip totals for the fixture's initial graph, the viewer's static graph, and all emitted assets.
