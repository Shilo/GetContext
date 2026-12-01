# Phase B prototype checks

These captures come from an automated Edge walkthrough of the standalone HTML using fixture data. The five-second comprehension study still needs participants.

| Viewport | Appearance | Controls | Standalone badges | Diff width |
|---|---|---:|---:|---:|
| 1440 × 860 | Dark | 12 | 0 | 1048 px |
| 900 × 720 | Light | 12 | 0 | 602 px |
| 720 × 720 | Dark with colorblind diff | 12 | 0 | 456 px |

The default dirty Changes screen shows What's new, the project shortcut, Expand sidebar, Settings, the checkout picker, Push, Open in, Commands, Changes, History, Files, and Commit 3 files. The Changes file count and Commands shortcut are inline parts of their controls. File rows and inline diff actions are repeated content. Viewed appears on hover or keyboard focus.

The walkthrough covers exact checkout selection by mouse, keyboard focus and Escape, global search for duplicate checkout labels and detached SHA, unavailable checkout recovery, the saved project shortcut, and the T3 Code copy-path fallback. It also checks cancel, edit, undo and manual commit, file selection, read-only branch comparison, the file viewer, What's new, and the cleanup confirmation and skipped-item result. Git, agent CLI, and cleanup behavior use fixtures. The fallback writes the selected fixture path to the browser clipboard.

Run with Node and Edge. Install `playwright-core` in a scratch directory and set `PLAYWRIGHT_CORE` to its package directory, or run with the package already resolvable by Node.

```powershell
node docs/design/tools/capture-simplicity-review.mjs
```
