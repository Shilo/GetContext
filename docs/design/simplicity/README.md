# Simplicity alternatives

Open [index.html](index.html) in Edge, Chrome, or another browser with native dialogs. Choose a layout with the URL query string (`?layout=switcher`, `?layout=rail`, or `?layout=reader`). Add `&theme=light` or `&theme=dark` to set the starting theme, or switch themes in Settings. The HTML and fixture run locally without a server.

| Layout | Same Changes view at 1440 × 860 | At 640 × 700, dark |
|---|---|---|
| Switcher-first with rail | [Dark](screenshots/switcher-1440-dark.png) · [Light](screenshots/switcher-1440-light.png) | [List](screenshots/switcher-640-dark.png) · [Diff](screenshots/switcher-640-dark-diff.png) |
| Rail-first | [Dark](screenshots/rail-1440-dark.png) · [Light](screenshots/rail-1440-light.png) | [List](screenshots/rail-640-dark.png) · [Diff](screenshots/rail-640-dark-diff.png) |
| Reader | [Dark](screenshots/reader-1440-dark.png) · [Light](screenshots/reader-1440-light.png) | [Diff](screenshots/reader-640-dark.png) |

## Comparison

All three start in `api-server · claude/fix-auth-a3f2` with five changes and the same session middleware diff. The fixture borrows the repository names, worktrees and file paths from the prior prototype. It uses short, deterministic diffs and three repositories so that the layouts can be compared directly.

| Layout | Initial review controls | Cleanup controls | Tradeoff |
|---|---:|---:|---|
| Switcher-first | 12 | 10 | Separate repository and worktree switchers put filters where a GitHub Desktop user is likely to look for them. Two repository shortcuts in the rail give quick access at the cost of duplicating navigation. The activity count needs comprehension testing. |
| Rail-first | 12 | 11 | One click changes to a neighboring repository in this fixture. The header uses the released space to show the current repo as plain text. Initials get harder to distinguish and the rail runs out of room as projects accumulate. The full list remains available via What’s new and Ctrl+O. |
| Reader | 10 | 8 | The full-width unified diff gets the most attention, and the merged picker reaches any repository and worktree. Seeing changed file names or opening T3 Code requires one more step. Changes, History, and Files move to the bottom to keep the diff header focused on the active file. |

Counts are from browser-visible controls marked `data-chrome` in the default Changes view or initial cleanup view, with all disclosures closed. Initial review counts were identical in both themes at 1440, 960, 640, and 360 pixels. The action inventory is:

- Switcher-first has four rail controls, two switchers, Push, Open in, three tabs, and Commit.
- Rail-first has five rail controls, one switcher, Push, Open in, three tabs, and Commit. The static repository title adds one orientation label.
- Reader has two rail controls, a combined switcher, Push, More actions, a file picker, three tabs, and Commit.
- Cleanup adds Back to review, four disclosures, and one primary review action to each rail. Its page title and reclaimable size add two text elements if counted separately.

File and commit rows, code and path headings are review content. Tab counts, branch metadata, activity dots, and inline diff totals contribute visual weight. They are grouped with their parent controls or content when counted, so the table measures control load. Treat the 12-control designs as at the budget already. At 760 pixels and below, switcher-first and rail-first open on the file list and show a back button in the diff. Reader keeps the file picker and diff at every tested width. Long code lines scroll inside the diff.

Switcher-first is the candidate I would carry into a first-impression test. It keeps the file list and explicit worktree picker visible, preserves the collapsed rail, and gives the best path to finding a repository beyond the visible rail tiles. Test whether direct rail switching is faster once users recognize a handful of projects, and whether Reader earns its extra file-picker click during sustained review. The three-project fixture cannot establish behavior at the project counts in the original brief.

## Interaction walkthrough

- **Switch and review.** Try Ctrl+O, type `nav-polish`, then use the arrow keys and Enter to select the T3 worktree. Alt+Left returns to the previous worktree. Use J / K to select neighboring files and V to mark the active diff viewed. The file list and What’s new use the same fixture across the layouts.
- **T3 handoff.** In `web-app · t3/nav-polish`, open **Open in**. In Reader, reach it from **More actions** or Ctrl+K. T3 Code is first for the T3 worktree. Selecting it shows the intended destination. [Switcher-first](screenshots/switcher-open-in.png) · [Rail-first](screenshots/rail-open-in.png) · [Reader](screenshots/reader-open-in.png)
- **AI-first commit.** Click the single Commit button. It briefly shows message progress, then the Changes list clears and the receipt displays the generated subject, Edit and Undo. Edit changes the subject, and Undo returns the files to Changes. Ctrl+K also exposes manual entry. [Switcher-first](screenshots/switcher-commit.png) · [Rail-first](screenshots/rail-commit.png) · [Reader](screenshots/reader-commit.png)
- **Free up space.** Reach it through Settings or Ctrl+K. One reclaimable total and one primary rebuildable-files action lead the page. Expand Finished worktrees to inspect the item and review removal. The confirmations show the exact items, the permanent-delete copy for rebuildable files, and the proof required for a finished worktree. Needs review and Kept remain inspectable. [Switcher-first](screenshots/switcher-cleanup.png) · [Rail-first](screenshots/rail-cleanup.png) · [Reader](screenshots/reader-cleanup.png)
- **Expand the rail.** At 1080 pixels or wider, open What’s new and choose **Show repository sidebar**. The optional list uses one order and no folder, pin, or dormant sections. The rail stays collapsed on load.

## Verification and remaining questions

[The headless Edge capture script](capture.mjs) checks both themes at 360, 640, 960 and 1440 pixels, verifies viewport containment and unified diffs, checks sampled foreground and background contrast, and exercises keyboard switching and filtering, Escape focus restoration, the expandable sidebar, T3 handoff, commit/edit/undo, and both cleanup confirmations. To regenerate screenshots, use a scratch installation of `playwright-core` and point `PLAYWRIGHT_CORE` at its module directory, then run `node docs/design/simplicity/capture.mjs`. The script uses installed Edge.

The visual review was an expert walkthrough. A five-second test still needs first-time GitHub Desktop users. Show each initial screen for five seconds in varied order, hide it, then ask which worktree changed, what changed, and what they would do next. Follow with timed tasks that include a repo absent from the rail, handoff from a T3 worktree, and review of one finished-worktree removal. Capture wrong turns as well as elapsed time.

This is a local fixture. Git writes, agent CLI work, desktop handoff, and cleanup are simulated. History and Files provide enough navigation to compare the layouts, with sample content. Live discovery, standalone accessibility testing with assistive technology, and real cleanup safety verification belong to later phases.
