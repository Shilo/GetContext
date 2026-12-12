# Worktree reader

December 12, 2026 · [Three layouts](archive/2026-12-12-workspace/alternatives.html) · [Evidence and objections](../research/15-review-layout.md) · [Visual system](../../DESIGN.md) · [Verification](../STATUS.md)

A person returning from a coding session needs to know which folder changed, where to read and whether to ask for a fix or commit something left behind. The design keeps the work list beside a continuous review. The overview opens from one place even after feedback starts. [Earlier design](RETURN-TO-REVIEW.md) at `b2c139f`.

| Earlier | Current |
| --- | --- |
| ![Dark with a fixed file column](screenshots/return-to-review/parallel-dark.png) | ![Dark with a full reader and navigation above it](screenshots/worktree-reader/parallel-dark.png) |
| ![Light before](screenshots/return-to-review/parallel-light.png) | ![Light after](screenshots/worktree-reader/parallel-light.png) |

These are Edge captures with simulated Git and provider responses at 1440 × 900. They show the same projects and patches. The code viewport in the wide fixture grows from about 824 px to 1,122 px before feedback, based on the column widths, padding and borders. Opening a note narrows it again. The new guide costs 43 px of height. The native measurements below use a smaller window.

## Decisions after challenge

| Question | Decision and cost |
| --- | --- |
| Replace the sidebar with tabs or split it between folders and files? | [Compare A, B and C](archive/2026-12-12-workspace/README.md). A hides long project names horizontally. B makes two variable lists compete for height. Build C. One work list extends from the top to Settings. Keep the rail available. |
| Can someone find a similarly named task in a busy workspace? | [73-folder fixture](screenshots/worktree-reader/busy-dark.png). Above eight folders in either scope, show compact counts and a local filter covering project, folder, path and tool. Search includes collapsed siblings. Escape clears the query. Keep changed-since-review, just-changed and feedback cues. Timestamps move to hover and accessible text. [Ctrl+P](screenshots/worktree-reader/picker.png) still searches all checkouts. |
| Should the file list always be visible? | The old wide list took a column and disappeared on the first note. [Overview](screenshots/worktree-reader/overview-dark.png) costs one extra click for arbitrary jumps. It adds search and Unread only. Keep generated paths accessible. N opens a folded current unread file or jumps to the next, skipping reviewed and generated files and wrapping without marking anything. J and K still step through the page. |
| Make every screen denser? | Reserve density for repeated metadata. The old 13/20 px code becomes 14/21 px. Distinguish the current path and change types with text and shape. Use the same iris selection in both themes. A first attempt stranded Open unread on a new line and showed 11 complete paths. The [revised scan](screenshots/worktree-reader/large-review.png) fits all 15 at 1200 × 800. At [500 px](screenshots/worktree-reader/review-500.png) give views and actions separate lines. |
| Remove more controls? | The 1440 px fixture with AI enabled has 2 header buttons, 4 sidebar buttons, 6 view and action buttons and 2 guide buttons. That is 14 expanded and 12 collapsed versus 12 and 10 before. This exceeds the expanded target of 12. File, section and folder targets are additional. A busy queue adds a search field. Keep Overview and Next unread visible for now. Test whether the latter earns the space. Remove the repeated count from active Review and retain it in History and Files. |
| Start with a dashboard, agent connection or chat? | Keep [local discovery](screenshots/worktree-reader/welcome.png) and [clone](screenshots/worktree-reader/clone-empty-light.png) separate. Describe the parent folder and linked worktrees explicitly. Keep providers opt-in. [Settings](screenshots/worktree-reader/settings.png) starts with appearance and AI. Storage groups cleanup with an explanation of its inspection role. The command palette still provides direct access. |
| Let AI choose what counts as done? | Keep [guided reading](screenshots/worktree-reader/ai-reading-order-light.png) and [findings](screenshots/worktree-reader/ai-findings-dark.png) on request. Review marks remain explicit. Keep the hint outside the section toggle. [Line notes](screenshots/worktree-reader/notes-1200-light.png) use a margin or shelf. [Pending feedback](screenshots/worktree-reader/feedback.png) stays discoverable. [Prompt preview](screenshots/worktree-reader/prompt-dark.png) lets the user verify what to paste. |
| Combine review and commit? | Keep them independent. Review can finish with feedback, a switch, a [selected commit](screenshots/worktree-reader/selected-commit.png) or no write. Keep the [recent edit warning](screenshots/worktree-reader/settle-gate-dark.png), one-click route and contextual [pull request](screenshots/worktree-reader/pull-request-light.png). [History](screenshots/worktree-reader/history.png) and [Files](screenshots/worktree-reader/files.png) remain available for context. No new Git writes or provider calls. |

## Windows comparison

Used the same [fixture](../../tests/e2e/worktree-scale.mjs) on two unpackaged Windows debug builds with embedded production assets and isolated app data. Six real local repositories, 37 linked worktrees including one detached, 39 folders with edits, 1200 × 800. Thirty-six worktrees simulate parallel tasks on T3, Claude and Codex branches. The harness writes fixture files. No live agents participated.

| Observed measure | b2c139f | Final |
| --- | ---: | ---: |
| Fully visible checkout rows in Uncommitted | 8 | 12 |
| Native code viewport width | 912 px | 912 px |
| Median first switch to a rendered file | 708 ms | 644 ms |
| Slowest of eight switches | 785 ms | 820 ms |
| Add root through full queue count | 6,790 ms | 5,138 ms |
| Welcome gzip-equivalent document resources | 109,377 B | 110,837 B |
| Review gzip-equivalent document resources | 918,555 B | 920,007 B |

Switch samples in visit order, in milliseconds. Earlier build 785, 703, 701, 704, 702, 785, 741, 712. Final build 820, 702, 621, 692, 615, 630, 658, 625. The timer starts at Enter after a unique search match and ends two animation frames after the expected diff leaves its waiting state. Queue time includes discovery, reload, clicking Uncommitted and automation polling. An intermediate build had a 614 ms median but reduced width to 882 px. Tightening horizontal padding at this width restored the missing 30 px. Only the final build is in the table.

One sequence per build, one machine, no cache reset or randomized order. The higher maximum and the intermediate run show why a lower median is insufficient to promise a speedup. These first visits do not measure hot returns, time to understand code, accuracy, memory or performance with hundreds of large repositories. The resource probe excludes worker-internal requests.

## What happens when changes arrive

One foreground IPC resolves checkout status and builds Review from the same Git status. Other Git reads still take time and files can change during a read. Watcher events coalesce follow-ups while allowing the first usable snapshot to appear. Changes to a dirty folder wait for explicit refresh. A clean, equivalent base avoids remounting Files and History. Invalidated inactive pages reload on selection. Only the file anchor and draft survive such an eviction, subject to a matching path and a warning to recheck the line. Background summaries still cover affected folders. The cost moves to reopening a stale checkout.

After the eight switches, eight fixture saves went to previously visited folders. Both builds kept the active viewer attached until refresh, rendered the new line, excluded the staged intermediate version from the selected working-file commit, left the other file untracked and recovered a saved note after reload. Separate transport tests exercise invalidation during a first read, the inactive read count, continuity of a clean file selection, interrupted drafts, hidden siblings and next-unread behavior.

## Participant check

These are proposed tasks. Nobody has supplied participant results. Counterbalance build order and use equivalent projects with different file names. Record time, wrong selections, missed changes, assistance, unintended review marks and mistaken beliefs about whether feedback was sent.

1. Find the ninth matching sibling among similarly named checkouts, identify its repository and distinguish unread from local file counts.
2. Read the third, first and last named files in a small review. This favors the earlier visible list. Repeat in a large review with a changed-since-review file and a generated lockfile.
3. Start a note, switch folders, introduce eight saves, return and check the draft against the updated line. Finish the review and return to feedback from a clean folder. Explain what the copy action did.
4. Save only the working version of a partially staged path. Verify the destination and excluded file. Any wrong-folder write or unintended disclosure is a stop condition.
5. Repeat with keyboard, Narrator and 125–200% scaling. Compare compact row identification and the cost of the extra guide controls. Reconsider the default if participants repeatedly miss files or misunderstand marks.
