# Review actions

December 12, 2026 · [Expert critiques and sources](../research/17-review-actions.md) · [Checks](../STATUS.md) · [Previous layout](QUIET-REVIEW.md) · [Exercise](first-click.html)

[Later workspace changes and current captures](QUIETER-SCREENS.md) apply the same principle across the app.

## Current toolbar

The owner found the extra labels distracting. The [two expert reviews](../research/17-review-actions.md) identified possible wrong turns without showing that users would make them. The arrow already signals more choices. Review keeps the unread count and opens the changed-file list. The separate arrow beside Commit opens file selection and other options. Both controls retain hover hints and keyboard access. Commit all still describes the scope of an immediate write.

| With labels · a795a0f | Current |
| --- | --- |
| ![Dark with labels](screenshots/review-actions/parallel-dark.png) | ![Dark with arrows](screenshots/compact-menus/parallel-dark.png) |
| ![Light with labels](screenshots/review-actions/parallel-light.png) | ![Light with arrows](screenshots/compact-menus/parallel-light.png) |

At 1440 × 900 the two controls together use 177 fewer horizontal pixels. The commit arrow has a 36 × 32 px target. [Compact window](screenshots/compact-menus/review-500.png) · [Current comparison](first-click.html) · [Previous comparison](first-click.html?labels)

## Earlier labelled design

The changes address three decisions that the user needs to make while several agents are editing different projects. Where did work change again? What did this agent touch? Which files will I commit?

| Before · 1cb26e8 | With labels · a795a0f |
| --- | --- |
| ![Dark before](screenshots/quiet-review/parallel-dark.png) | ![Dark after](screenshots/review-actions/parallel-dark.png) |
| ![Light before](screenshots/quiet-review/parallel-light.png) | ![Light after](screenshots/review-actions/parallel-light.png) |

## Find work

Both folder filters remain visible. The heading identifies the time window and which file count appears on each row. Empty counts show an ellipsis during checks. Detached status stays visible when the task name truncates. Keyboard focus reveals long names and distinguishing folder suffixes.

The [busy example](screenshots/review-actions/busy-dark.png) has 73 folders with recent unread changes and 55 with local edits. The first project with collapsed siblings flags one revised folder among seven hidden ones. This fixture now includes a revision beyond the fifth row. It is a stress case, separate from the paired default images. With multiple search results, Enter focuses the first candidate. Enter on a single match opens it.

## Read and respond

In this earlier version the active tab says Changed files. Click anywhere on it for the [searchable list](screenshots/review-actions/overview-dark.png). Browse repo opens the whole tree. Navigation shortcuts, generated-file access and [large review folding](screenshots/review-actions/large-review.png) are unchanged. The sidebar, file header and list use the same “changed since review” wording.

Saved notes use the file and line as their heading. [AI findings](screenshots/review-actions/ai-findings-dark.png) retain their source in the margin. The [copy action](screenshots/review-actions/notes-light.png) warns when a draft will be excluded. Copying leaves the draft intact. [Preview prompt](screenshots/review-actions/prompt-dark.png) shows the text to paste. A successful copy reminds the reader to paste it in the destination chat. [Notes at 1200 px](screenshots/review-actions/notes-1200-light.png) now shows the rendered margin with a saved comment.

## Commit a stray file

The [recent save warning](screenshots/review-actions/settle-gate-dark.png) offers Skip wait. It reveals controls only. Another save in that checkout, a checkout switch or completing the commit restores normal behavior. A save that reinstates the wait during the first writer disclosure prevents that automatic commit.

In the labelled version the multi-file menu says Choose files. Its first command opens the [selection form](screenshots/review-actions/selected-commit.png) with nothing checked. The capture shows one file after selection and drafting. Above eight paths, [search](screenshots/review-actions/filter-commit.png) filters the list. Hidden selections are counted, and bulk selection is unavailable until the filter clears. The preview includes every selected path. The dialog keeps its confirmation row visible when scrolling. Only a separate confirmation commits the prepared changes.

Commit all N files keeps the fast path for ordinary changes. If any path has staged and working versions, [Check versions](screenshots/review-actions/versions.png) opens the form for inspection. This applies even to Commit and push. The app defaults to the staged version and requires an explicit action to draft. The manual message path still starts with all paths selected. Both all-file and subset forms identify the repository, branch, folder and actual file count.

## Earlier measurements for the labelled version

At 1440 × 900 the visible selection target grew from about 34 to 114 px wide. The active tab grew from about 143 to 242 px. Height stayed at 32 and 40 px respectively. The same 12 persistent buttons remain with the sidebar and 10 with the rail. The scrolling area still starts at y = 92 px, and the first diff is 1124 px wide. [At 500 px](screenshots/review-actions/review-500.png) labels remain visible across two lines of controls. The extra words can make the bar wrap sooner at intermediate sizes. The available reading area and click targets are measurable. Faster discovery by people remains unproven.
