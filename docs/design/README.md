# Design

Start with [Readable review](READABLE-REVIEW.md), the current look of the diff, the file cards and the sidebar's file list, and [its captures](screenshots/readable-review/). Then see [the workspace Cleanup shortcut](CLEANUP.md#workspace-shortcut), [current captures](screenshots/cleanup-entry/), [Less text across the workspace](QUIETER-SCREENS.md), [review captures](screenshots/quiet-screens/after/), [Review actions](REVIEW-ACTIONS.md), [compact menus](screenshots/compact-menus/), [first-click comparison](first-click.html) and [expert review](../research/17-review-actions.md). Previous iterations include [Simpler review](QUIET-REVIEW.md), [its captures](screenshots/quiet-review/), [usability research](../research/16-review-clutter.md), [Worktree reader](WORKTREE-READER.md), [its captures](screenshots/worktree-reader/), [design system](../../DESIGN.md) and [research](../research/15-review-layout.md). Earlier decisions include [Return to review](RETURN-TO-REVIEW.md), [its captures](screenshots/return-to-review/) and [interruption research](../research/14-interrupted-review.md). See also [the workflow audit](WORKFLOW-AUDIT.md), [screenshots](screenshots/workflow-audit/) and [research](../research/13-ai-workflow-audit.md). The [first pass](PARALLEL-REVIEW.md) preserves its own captures. The interactive prototype below preserves the earlier December 10 decisions.

| Path | What it is |
|---|---|
| [READABLE-REVIEW.md](READABLE-REVIEW.md) | **Approved 2026-12-25:** how code and changes look, what other diff readers do better, measurements, costs and what is not known. |
| [CLEANUP.md](CLEANUP.md) | Free up space, scope, confirmation, recovery and both themes. |
| [redesign/ui/](redesign/ui/index.html) | The **working** prototype: the work-first redesign in the layout the owner chose, dark and light. [How to open each state](redesign/README.md#the-chosen-ui). |
| [mockup.html](mockup.html) | **Superseded 2026-12-10.** The checkout-picker mockup from the simplicity review. Older documents link to it, so it stays. Its frozen copy is in the [archive](archive/2026-12-10-checkout-picker/README.md). |
| [SIMPLICITY.md](SIMPLICITY.md) | Online comparison, control inventory, reviewer debate, decision and participant test plan. |
| [CLONE-HANDOFF.md](CLONE-HANDOFF.md) | User journey, interaction states, and acceptance checks for cloning a remote repository. |
| [REDESIGN-HANDOFF.md](REDESIGN-HANDOFF.md) | Research and design mandate for rethinking the AI-native workflow. |
| [REDESIGN.md](REDESIGN.md) | **Approved 2026-12-10:** work-first layout, one continuous Review, AI-first commit, pull request and review. Evidence, tradeoffs, the owner's decisions and the chosen UI. |
| [redesign/](redesign/README.md) | The chosen UI, the four layouts compared before it on one fixture, the first-use task sheets, a command-line driver and screenshots. |
| [CLONE.md](CLONE.md) | URL-first clone interaction, destination handling and recovery. |
| [simplicity/](simplicity/) | Three interactive layout comparisons with matching fixtures and screenshots. |
| [archive/](archive/) | **Frozen** past attempts, each with its HTML, screenshots, and the user's feedback on it. Never edit an archived attempt. |

## Screenshots of the superseded mockup

| Folder | What |
|---|---|
| [screenshots/simplicity-review/](screenshots/simplicity-review/README.md) | Desktop, narrow, light, dark and colorblind Changes, checkout browsing, commit, hand-off and simplified cleanup. |

## Archive

| Attempt | Summary | User verdict |
|---|---|---|
| [2026-11-30-v0.2-three-pane](archive/2026-11-30-v0.2-three-pane/README.md) | Three panes (sidebar · list · diff), tabs, visible commit box, cross-repo "What's new" | Function is right, but too much on screen. The **collapsed icon-rail sidebar is the preferred default**. The sidebar categories are confusing |
| [2026-11-30-v0.2-cleanup-baseline](archive/2026-11-30-v0.2-cleanup-baseline/README.md) | Handoff baseline with unified diff, Settings in the rail, and Free up space | The simplicity review carries forward the feedback on the three-pane attempt. The cleanup screen awaits evaluation |
| [2026-12-10-checkout-picker](archive/2026-12-10-checkout-picker/README.md) | One `repo · branch` picker, collapsed rail, visible Open in, AI-first commit, 12 controls | Calm, but branches and worktrees took extra switching to find. Replaced by the work-first redesign |
| [2026-12-12-workspace](archive/2026-12-12-workspace/README.md) | Three arrangements in light and dark | Keep the workspace list tall and move path navigation above the reader |
| [2026-12-12-one-page](archive/2026-12-12-one-page/README.md) | One page prototype and application captures before the review changes | The owner requested faster overviews across projects and a way to handle leftover edits. Participant evaluation is open. |
| [2026-12-23-readable-review](archive/2026-12-23-readable-review/README.md) | Three prototypes of a more readable review and the app at 0.1.1 | None as drawn. [The result](READABLE-REVIEW.md), built from parts of all three, was approved on December 25, 2026 |

## Rule for new design directions
The same rule applies to the working prototype in `redesign/ui/`: archive it before a new direction replaces it.

Before changing `mockup.html` substantially:
1. Copy it to `archive/<date>-<short-name>/mockup.html`.
2. Capture screenshots with [tools/capture-screenshots.mjs](tools/capture-screenshots.mjs). It uses headless Edge through `playwright-core` and needs no browser download. Run `npm i playwright-core` in a scratch folder, then `node capture-screenshots.mjs <abs-path-to-mockup.html> <out-dir>`. It drives the mockup's global `S` state and `render()`, so adjust the shot list for new mockups.
3. Write a short README with what the attempt was and the user's feedback on it.
4. Add a row to the table above.
