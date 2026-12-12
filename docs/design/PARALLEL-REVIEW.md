# Reviewing work across coding tools

> The [follow-up audit](WORKFLOW-AUDIT.md) supersedes the large-review defaults, notes breakpoint, counts, preview behavior and captures below. This page preserves the first pass.

December 12, 2026 · [Research and sources](../research/12-parallel-review.md) · [Previous design](archive/2026-12-12-one-page/README.md) · [Verification](../STATUS.md)

Imagine coming back to three coding sessions. One tool committed its changes, another left two files on disk, and a third is still writing. The first thing to find is where to spend a few minutes reading. The next decision might be a note for the agent, another review, a small commit, or no action.

Keep the [One page layout](REDESIGN.md) and give the left and right edges distinct jobs. The left answers **which folder needs me?** The right answers **what changed here?** The center keeps the actual code in view. Everything needed for the first pass comes from local Git data, even with AI disabled.

| Dark | Light |
| --- | --- |
| [![Dark workspace with three checkouts and four changed files](screenshots/parallel-review/parallel-dark.png)](screenshots/parallel-review/parallel-dark.png) | [![Light workspace with the same work and comparison](screenshots/parallel-review/parallel-light.png)](screenshots/parallel-review/parallel-light.png) |

These captures show the Svelte application in Edge with simulated repositories, tool responses and window services. The two counts happen to match in this example. They cover different folders.

## Finding the right work

The previous list could lose a checkout as soon as the last readable file was marked. Its changes were too recent for the older-edits disclosure. This also affected folders with only generated edits. Marking a file should never imply that it has been committed.

| Example folder | To review | Uncommitted |
| --- | --- | --- |
| Yesterday’s commit, unread, with a clean working tree | Yes | No |
| New local edit, unread | Yes | Yes |
| All local edits reviewed, or only a lockfile changed | No | Yes |
| Ten-day-old local edit, no recent activity | No | Yes |
| Clean and reviewed | No | No |

- **To review** keeps the existing three-day window for activity and requires unread files. **Uncommitted** has no age or review cutoff. Both count available folders in the summaries received. The text in each row counts files. Counts overlap and must never be summed.
- Each group starts with five matches at most, plus the selected match if it would be hidden. The heading opens the main checkout. The row opens its specific folder. Keep duplicate-name qualifiers, path tooltips, the tool name beside its letter, and an explicit “no branch” label. Tool attribution is a hint.
- Keep the order steady under the pointer. The repository menu offers both filters when the sidebar is collapsed. **Ctrl+P** searches all checkouts, including quiet ones. A filter only changes the list. It never redirects the open review.
- Use **Next review** after an empty or completed review, or **Ctrl+Shift+J** to move on sooner. The command wraps in review order, skips the current folder and excludes folders with watcher events in the last 45 seconds. It never marks a file or switches a Git branch. A user can open a changing folder directly.

The time window favors active sessions. Older clean checkouts with unread commits still require search or direct navigation. Hidden or missing folders, scan failures and the native batch limits described in the [research](../research/12-parallel-review.md#limits) can leave gaps.

## Reading one checkout

1. **Scan.** See the comparison base when available, the local edits and commit subjects, paths, file states and progress. Generated files count toward the total and stay outside the review denominator. Four paths can mean three files to read and one generated file. The list describes the current review snapshot. Incoming edits wait behind the refresh cue.
2. **Jump.** Selecting a path opens its section and diff, including a folded generated file. Search matches the whole path. Enter opens the first match and focuses its header. J and K move among files. Only an explicit review action changes the mark. A new version can return as revised.
3. **Decide.** Leave a note on a line, ask the configured reviewer for findings or a guided reading order, mark a file, or move on. An AI finding requires a separate choice to keep it. A guided order retains omitted files. The hand-off previews the prompt before copying. T3 Code and Codex can open the folder. Claude stays clipboard-only because a linked checkout can otherwise open at the main folder.

### Visual hierarchy and density

The 48 px toolbar identifies the target and provides access to other tools. The 288 px sidebar groups work with compact rows and quiet timestamps. The UI uses Segoe UI Variable with system fallbacks, and the code uses Cascadia. Selection and the primary action use blue. Text labels and signs supplement color. Both themes keep a unified diff by default.

| Context | Behavior |
| --- | --- |
| At least 1340 px, no notes, findings or walkthrough | Use the free 328 px margin for the sticky overview. Show search above eight paths. |
| [Less space](screenshots/parallel-review/review-dark.png), or the margin is occupied | The file button opens the searchable overview. At 1120 px and below its label is Overview. With no notes the code gets the free width. |
| [Notes or findings](screenshots/parallel-review/ai-findings-dark.png) | Give feedback priority in the margin. At 810 px and below use a tray so the note editor remains reachable. |
| [500 × 460 window](screenshots/parallel-review/review-500.png) | Keep tabs and the overview on one row and review and commit actions on another. The rail retains Work and Settings. |

**Density tradeoff.** On the 1440 × 900 fixture with one checkout row, three readable files, one generated file and no upstream action, there are four toolbar controls, four sidebar controls (two collapsed) and seven controls in the review bar. This gives **15 open and 13 collapsed**, compared with [15 and 14 previously](redesign/CLUTTER.md). Count split buttons twice and exclude Windows caption buttons. An upstream action or a compact file button can each add one.

Three folds and one visible Mark reviewed replace six repeated file controls at rest. Hover and keyboard focus reveal the other marks, and touch users retain access. The three section toggles remain. The overview adds four file jumps, and the open sidebar has two work navigation targets in that fixture. The wide screen therefore has **28 visible targets open and 24 collapsed** by this measure. The old totals were 26 and 23. The extra navigation buys direct access to files. The 12 persistent control target is still open. Measure scan time and wrong-folder choices before hiding more actions.

## Completing a small change

Use the Commit menu’s **Choose which files to commit** for edits an agent left behind. Check the branch, select the paths and choose staged or working versions where both exist. For more than two files the form offers Clear selection and Select all. The prepared patches show what will go in.

**Generate message** uses the configured writer and the current prepared selection. It appears for an empty message, respects the route notice, locks the selection while drafting and allows Stop. A late response after cancellation is ignored. Changing a path or version clears an untouched result. Edited text is retained with a warning. The [selected-file form](screenshots/parallel-review/selected-commit.png) waits for confirmation against the prepared selection. There is no bulk action across repositories.

The main **Commit N files** still covers all eligible paths and can draft and commit in one click. A conflict now blocks the next step even when there are zero committable paths. Detached work remains readable. The existing write delay, manual alternative, first-push upstream consent and separate publication actions remain in force.

## Review of the surrounding workflow

| Surface | Decision and remaining risk |
| --- | --- |
| First run and discovery | Keep Add folder for projects already on disk and Clone repository for a URL. Reuse parent-folder discovery and linked checkout detection. Verify the distinction with first-time users. |
| History, Files and branch menu | Keep these available for investigating a revision or finding a sibling checkout. They are secondary to the continuous review. Branch creation and switching are still pending. |
| Live changes | Keep the review stable as summaries change. A file event could come from a formatter. Never infer task completion or automatically advance to another folder. |
| AI settings | Keep writer and reviewer choices separate. A writer can receive selected code, and a reviewer can read other files. Preserve the first-use notice, no fallback and local credential handling. No automatic model summary, transcript access or new AI route. |
| Push and pull requests | Retain explicit publication through the existing controls. A decision on a final PR preview remains open. Avoid another always-visible status dashboard. |
| Free up space | Keep the read-only inventory outside the review flow. Review state says nothing about whether a folder can be deleted. Existing cleanup safety gates still apply. |
| Performance | Reuse work summaries and the review snapshot. A small line identity helper lets the app index notes without loading the diff renderer until needed. [Build measurements](../STATUS.md) exclude native launch and memory claims. |

## Participant check

Run with first-time users who regularly supervise coding tools and a separate group accustomed to traditional Git clients. Alternate the old and current starting screens, themes and compact versus wide windows. Use disposable data. Give no product vocabulary in the prompts.

1. After five seconds, hide the screen. Ask which project and folder were open, how many files needed reading and which changes were still local.
2. With the pointer alone, find a ten-day-old edit and a reviewed edit in different projects. Open a branchless folder and explain where the code lives. Have the participant predict the result of clicking the repository heading.
3. Open a generated file, mark a different file, then find a file edited again. Return one note to the right tool without committing. Repeat the search and note path by keyboard at minimum width.
4. Select a single leftover file, request a draft, change the selection and explain what would be committed. Stop before any real write. Move to another review while a different checkout is changing.

Record first-click accuracy, time to the intended diff, wrong-folder opens, mistaken file counts, hidden-action discovery and any unintended write or disclosure. Treat a wrong target or misunderstood commitment as a blocker. Compare against [the existing success criteria](../CONCERNS.md#success-criteria-for-the-review). Automated layout checks cannot answer these questions.
