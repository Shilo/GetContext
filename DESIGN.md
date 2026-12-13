# GetContext

## Brand

Use the [Inverse Spark A artwork](docs/brand.md) in solid Orchid `#D05AAD` on both themes. Reserve Orchid for the brand. Keep purple for controls and selection. Use the optical variant at 16 px. The symbol follows the custom GetContext lettering like function parentheses.

Use neutral lettering (light `#222233`, dark `#F1F0FA`) and a monospace comment (light `#5B5D74`, dark `#B7B7CC`).

```text
// Returns the Git context for AI-generated code changes
```

## Reading environment

Windows desktop, keyboard and pointer. Keep one checkout in view. Project switching stays visible alongside a continuous, unified diff. The left column answers where to look. The Review tab shows how many files remain. Leave space for the code and introduce feedback beside its lines as needed.

## Color and type

| Role | Light | Dark |
| --- | --- | --- |
| Work list | #f0f0f7 | #14141c |
| Page | #f8f8fc | #22222d |
| Editor | #ffffff | #1b1b24 |
| Text | #222233 | #f1f0fa |
| Supporting text | #5b5d74 | #b7b7cc |
| Focus and active actions | #5341bc | #beb1ff |
| Selected row | #e3defd | #373154 |

Use the shared [shell tokens](src/shell.css) and [workspace aliases](src/work.css). System follows the OS. Use a tinted row for the selected folder and an underline for the current view. Pair changed lines with signs and review states with text. Respect the alternate diff palette. Keep shadows for floating content.

Segoe UI Variable at 14 px for the interface, 17 px semibold for section subjects and 12–13 px for counts and timestamps. Cascadia Code or Consolas at 14 px with 21 px lines for patches. Keep headings sentence case. Use tabular counts. Tool letters give a hint about origin, never a claim about activity.

## Structure and behavior

- A 48 px identity bar precedes the views and actions. A 276 px sidebar collapses to a 64 px rail, 52 px at the smallest widths. Keep folder qualifiers visible when names repeat.
- Use compact 34 px work rows when either queue exceeds eight. Keep notes, draft and changed-since-review warnings visible. Search includes hidden siblings. Keep the full checkout picker independent.
- The active Review tab and arrow are one target for changed paths, progress and navigation. Browse repo opens the full tree. Keep current unread and changed counts on the tab. On wide windows the diff uses the free space. Only notes and findings need a margin. Put them below the reader when its available width is 815 px or less.
- Separate patches with whitespace, a tinted sticky header and a distinct active mark. Fold large scans into a continuous path list. Keep generated paths reachable. Never acknowledge code on scroll.
- Preserve focus, current file and unfinished feedback through interruptions. Use explicit verbs for copying, opening, reviewing and committing. Keep destructive and provider actions out of navigation.
- Use arrows alone to disclose familiar menus. Keep the scope of a write on its button. Give the adjacent arrow a 36 px target, a tooltip and an accessible name. Keep the commit dialog footer visible at short heights. Put search in the file choices only above eight paths. Display a hidden selection count while filtering and a draft exclusion warning when copying saved feedback.
- Keep Cleanup beside Settings in the sidebar footer and above it on the rail. One workspace action covers all projects. Leave the review toolbar, checkout rows and first-run choices unchanged.
- Explain a familiar action once. Pair Back with the page title. Show the current checkout with a check and reserve the highlight for keyboard navigation. Keep hover cues beside the code and provide touch and keyboard equivalents. Give icon buttons a tooltip and accessible name.

[Workspace comparisons](docs/design/QUIETER-SCREENS.md) · [Comparison, caveats and captures](docs/design/REVIEW-ACTIONS.md) · [Product](PRODUCT.md)
