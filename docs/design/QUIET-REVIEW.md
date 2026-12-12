# Simpler review

December 12, 2026 · [Evidence](../research/16-review-clutter.md) · [Previous design](WORKTREE-READER.md) · [Current captures](screenshots/quiet-review/) · [First-click exercise](first-click.html?previous)

The previous version kept the file index above the diff but devoted a full row to navigation. It repeated the current file, progress, comparison base and a next-file action. Small workspaces also repeated each tool’s name and both counts. The owner asked to reduce clutter while keeping parallel work easy to review.

| Before · f079978 | Current |
| --- | --- |
| ![Dark before](screenshots/worktree-reader/parallel-dark.png) | ![Dark after](screenshots/quiet-review/parallel-dark.png) |
| ![Light before](screenshots/worktree-reader/parallel-light.png) | ![Light after](screenshots/quiet-review/parallel-light.png) |

## What remains visible

- Pick a checkout. Both filters stay one click away. The top counts are folders. Each folder now has one right-aligned file count for the chosen filter. Tool initials are quieter. The tooltip and accessible name carry time, tool and detail. Warnings, notes, detached state and duplicate-folder qualifiers retain their own space. [Large workspace](screenshots/quiet-review/busy-dark.png)
- Read changes. The active Review tab shows the unread count, with an extra warning for changed files. The code starts higher. File headers use a tinted strip. Space replaces box outlines. One review mark stays visible on the current file. The first section keeps a short hint about adding notes. [Minimum width](screenshots/quiet-review/review-500.png)
- Choose an action. The named reviewer, Open in and the split commit control stay visible. The commit button no longer repeats the AI sparkle. Its description names the writer, first use explains the route and the receipt names the writer again. The adjacent arrow still offers a [selected commit](screenshots/quiet-review/selected-commit.png). The [recent change warning](screenshots/quiet-review/settle-gate-dark.png) and click requirements remain.
- Return feedback. The exact handoff target stays in the button text. A duplicate letter badge was difficult to read on this button in dark mode and has been removed. [Dark notes](screenshots/quiet-review/notes-dark.png) · [Light notes](screenshots/quiet-review/notes-light.png) · [Findings](screenshots/quiet-review/ai-findings-dark.png) · [Prompt](screenshots/quiet-review/prompt-dark.png)

## Where the rest went

Click the active **Review ▾** tab to [browse changed paths](screenshots/quiet-review/overview-dark.png), search, see the base and full progress, filter to unread, jump to the next file, revisit a changed file or toggle [scan mode](screenshots/quiet-review/large-review.png). From History or Files the first click returns to Review. When focused, Enter, Down or Shift+F10 opens the list. Escape returns focus. A file selection focuses that file. N remains direct, J and K step through files. None of these actions marks code or runs a model.

This favors reading over repeatedly jumping with the mouse. Next unread, Revisit and Expand each cost a second click. The first-click exercise tests whether someone can find the disclosure. If this fails, reconsider a separate file-list button before hiding a primary action. A single filter menu or a combined AI and Git menu would have lowered the count too, at the cost of hiding the distinction between unread and uncommitted work or concealing which control writes.

## Measurement

The same Edge fixture at 1440 × 900 supplies both sets of screenshots. The earlier [inventory](WORKTREE-READER.md#decisions-after-challenge) used a small workspace, an available reviewer and a pending commit. Each side of a split button counts independently. Previous dimensions follow the original captures and column widths. New dimensions come from the running app.

| Measure | Earlier | Current |
| --- | ---: | ---: |
| Rows above the diff area | 3 | 2 |
| Persistent buttons with sidebar | 14 | 12 |
| Persistent buttons with rail | 12 | 10 |
| Height available for scrolling | 765 px | 808 px |
| Width of the first patch | 1,122 px | 1,124 px |

The application still presents additional choices in content. In the standard one-folder test, two work targets, four file-header targets and three section toggles give 21 visible choices overall with the sidebar open. The test independently checks the total outside content so adding a new toolbar cannot evade the budget. The busy workspace adds a search box. Sync, loading, warnings and active reviews can add conditional controls. A narrow window can wrap the view bar. Windows caption buttons are excluded. This is a budget for the default application controls, never a claim that every state fits twelve.

In the native test, six repositories and 37 linked worktrees produced 39 folders with edits. Twelve complete work rows fit at 1200 × 800. Eight first switches took 627, 585, 589, 604, 602, 593, 591 and 603 ms. Median 597.5 ms. The previous observation was 644 ms. One run per version cannot establish a speedup. The first diff measured 914 px across. Eight incoming edits, an explicit refresh, a selective commit excluding intermediate staged text and another untracked file, History, Files and note recovery passed. [Full verification and limits](../STATUS.md)

## Remaining question

A compact interface can hide a useful action. No independent participant results were available for this pass. The [offline exercise](first-click.html?previous) compares the old and new captures locally, without telemetry. Automated clicks validate the exercise itself. [Protocol and limitations](../research/16-review-clutter.md#protocol-for-people) cover the five-second task and subsequent live checks.
