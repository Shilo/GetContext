# GetContext

## Brand

Use the [Inverse Spark A artwork](docs/brand.md) in solid Orchid `#D05AAD` on both themes. Reserve Orchid for the brand. Keep purple for controls and selection. Use the optical variant at 16 px. The symbol follows the custom GetContext lettering like function parentheses.

Use neutral lettering (light `#222233`, dark `#F1F0FA`) and a monospace comment (light `#5B5D74`, dark `#B7B7CC`).

```text
// Git client for AI-assisted development.
```

## Reading environment

Windows desktop, keyboard and pointer. Keep one checkout in view. Project switching stays visible alongside a continuous, unified diff. The left column answers where to look: which folder, and which of its files. The Review tab shows how many files remain. Leave space for the code and introduce feedback beside its lines as needed.

## Color and type

| Role | Light | Dark |
| --- | --- | --- |
| Work list | #f5f5f7 | #111215 |
| File headers | #f5f5f8 | #202127 |
| Page and code | #ffffff | #17181c |
| Text | #24262d | #dcdfe6 |
| Supporting text | #5d626e | #a0a5b1 |
| Focus and active actions | #5341bc | #b9adff |
| Selected row | #e6e4f5 | #2e2c40 |

Use the shared [shell tokens](src/shell.css), [workspace aliases](src/work.css) and [diff tokens](src/diff.css). System follows the OS. The purple fill, with a bar at its edge, marks what is being read: a file, a commit. The open folder is a bordered card on every tab. The current view, and the sidebar's current filter, have an underline. Keep shadows for floating content.

**Never by color alone.** Red-green color blindness is the common kind. Every state has a sign, a word or a shape as well. Added lines have `+` and a solid bar, removed lines `−` and a broken bar. Removed is also darker than added, because lightness survives when hue does not. [contrast.test.ts](src/contrast.test.ts) measures each pair of change colors as people without red, green or blue cones see it. Settings has a second palette, teal and orange, for anyone who wants more.

In a diff the changed words are the loudest thing, then the gutter, then the row, which is faint. Green and red mean added and removed and nothing else, so no syntax color uses them. A new or deleted file is plain code with a colored gutter and a label, because a tint on every line marks nothing. [Why, with measurements](docs/design/READABLE-REVIEW.md)

Segoe UI Variable at 14 px for the interface, 17 px semibold for section subjects and 12–13 px for counts and timestamps. Cascadia Code or Consolas at 14 px with 21 px lines for patches. Keep headings sentence case. Use tabular counts. Tool letters give a hint about origin, never a claim about activity.

## Structure and behavior

- A 48 px identity bar precedes the views and actions. A 276 px sidebar collapses to a 64 px rail, 52 px at the smallest widths. Keep folder qualifiers visible when names repeat.
- Use compact 34 px work rows when either queue exceeds eight. Keep notes, draft and changed-since-review warnings visible. Search includes hidden siblings. Keep the full checkout picker independent.
- The active Review tab and arrow are one target for changed paths, progress and navigation. Browse repo opens the full tree. Keep how many files are left, and how many changed again, on the tab. The sidebar lists the same files under the open folder, as one Tab stop with arrow keys inside, and follows the page. On wide windows the diff uses the free space. Only notes and findings need a margin. Put them below the reader when its available width is 815 px or less.
- Each file is a card with a sticky header: the name, then its folder, and a **Reviewed** checkbox that is state and action in one. A folder in To review has the same checkbox, in place of its letter under the pointer or the focus. Lines left out are a quiet row in words, with the function below them, and unfold in place. Fold large scans into a continuous path list when the sidebar is hidden. Keep generated paths reachable. Never acknowledge code on scroll.
- Preserve focus, current file and unfinished feedback through interruptions. Use explicit verbs for copying, opening, reviewing and committing. Keep destructive and provider actions out of navigation.
- Use arrows alone to disclose familiar menus. Keep the scope of a write on its button. Give the adjacent arrow a 36 px target, a tooltip and an accessible name. Keep the commit dialog footer visible at short heights. Put search in the file choices only above eight paths. Display a hidden selection count while filtering and a draft exclusion warning when copying saved feedback.
- Keep Cleanup beside Settings in the sidebar footer and above it on the rail. One workspace action covers all projects. Leave the review toolbar, checkout rows and first-run choices unchanged.
- Explain a familiar action once. Pair Back with the page title. Show the current checkout with a check and reserve the highlight for keyboard navigation. Keep hover cues beside the code and provide touch and keyboard equivalents. Give icon buttons a tooltip and accessible name.

[Workspace comparisons](docs/design/QUIETER-SCREENS.md) · [Comparison, caveats and captures](docs/design/REVIEW-ACTIONS.md) · [Product](PRODUCT.md)
