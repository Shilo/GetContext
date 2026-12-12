# Reviewing parallel AI work

December 12, 2026 · [Research](../research/13-ai-workflow-audit.md) · [Verification](../STATUS.md) · [First pass](PARALLEL-REVIEW.md) · [Earlier prototype and feedback](archive/2026-12-12-one-page/README.md)

The main task is to return to several coding sessions and decide what deserves a closer look. The app can help even when the user never asks it to write a message, run a model or publish anything. Start with local evidence, show the scope of each choice, and let the reader decide when to move.

| Dark | Light |
| --- | --- |
| [![Recent work and the selected worktree in dark mode](screenshots/workflow-audit/parallel-dark.png)](screenshots/workflow-audit/parallel-dark.png) | [![The same work in light mode](screenshots/workflow-audit/parallel-light.png)](screenshots/workflow-audit/parallel-light.png) |

Captures use the real Svelte views with simulated transport in Edge. The [native acceptance test](../../tests/e2e/native-review.mjs) separately exercises real repositories through Tauri and WebView2. No previous captures were overwritten.

## Alternative layouts considered

| Alternative | Benefit | Decision |
| --- | --- | --- |
| Session dashboard with an agent card for each job | Gives concurrent jobs equal visual weight | A worktree can contain several sessions or manual edits. Use Git paths as destinations and show tool names as hints. |
| Only a repository picker | Gives the code more room | Keep the rail for readers who prefer it. Start with the open list on larger windows so work in another folder can be discovered. |
| One blended activity inbox | One fewer filter | Reviewing a local edit must not hide it from someone returning to commit it. Keep the two filters and explain their units. |
| Permanent file tree, notes and work list | All navigation is one click away | The file overview and feedback share a margin. A narrow review uses a tray. A large review can become its own file list. |
| Summarize every change automatically | Offers an instant narrative | This would move code off the machine on discovery and add cost. Read paths and local diffs immediately. Run the selected reviewer only after an explicit request. |
| Commit all clean-looking changes across projects | Fewer clicks | There is no reliable way to infer intent or completeness. Confirm a selected set in a single named checkout. |

## First run and finding work

[Welcome](screenshots/workflow-audit/welcome.png) gives separate explanations for finding local projects and [cloning from a URL](screenshots/workflow-audit/clone-empty-light.png). The empty sidebar no longer competes with these choices. After discovery, an empty list can open search. **Ctrl+P** searches repository, branch, tool and path. The saved selection still wins. Without one the app can open the first available folder. We deliberately avoid changing the open checkout as asynchronous summaries arrive.

- **To review** counts available folders active in the past three days with unread files. **Uncommitted** counts available folders with local edits of any age. A checkout may be in both. Generated files remain discoverable. A reviewer can finish every file while a local edit still awaits a commit.
- The repository heading opens its main folder. A row opens the particular checkout. A duplicate repository keeps its qualifier where space permits. A missing branch is explicit. The full folder is available in the header tooltip and commit form.
- Existing matches retain their relative order under the pointer or keyboard while membership and counts can change. A row that stops qualifying can still disappear, including during keyboard use. The selected row may be promoted above the five-row limit. **Ctrl+Shift+J** walks the full ordered list independently of promotion. It skips the current folder and folders with writes observed in the last 45 seconds. The eight-sibling regression covers the previous six-to-seven loop.
- The native reader caps each call at 500 checkouts and has a deadline. Send 100 at a time and retry missing IDs once in groups of 25. Persistent partial results offer Retry. A missing summary cannot establish a clean workspace. Unavailable and hidden repositories remain outside these counts. The test at 521 IDs simulates the bridge, not 521 real checkouts.

## Reading small and large changes

[![Fifteen unread files and a path changed after review](screenshots/workflow-audit/large-review.png)](screenshots/workflow-audit/large-review.png)

**Small reviews** open as a continuous unified diff with local edits first, then commit subjects. The overview shows progress and a separate count of generated files. Removing its second total avoids asking people to reconcile two file counts without context. Search, J and K, or a click jump to the file. An open diff exposes Mark reviewed. A collapsed unread row must be opened before it can be marked. There is no automatic mark on scroll or after AI feedback.

**More than eight unread files** starts with a list of paths on entry. The 15-file fixture made zero patch requests on opening and one when revisiting the changed file. **Expand unread diffs** restores continuous reading. **Scan file names** is also available above three files when feedback is out of the way. The choice remains stable through incoming edits during that visit. Eight is a provisional default, chosen to fit a useful list and tested for behavior. It has no claim to be an optimal cognitive threshold.

**Changed since review** appears on the work row and the affected path. Revisit jumps to a changed file and can step through multiple changed files. When Git has the reviewed blob the reader can inspect only the intervening change. If the reviewed version was never committed, the app cannot recreate it from a hash. A merge resolution or an older file outside the commit lookup may lack a known owner. Leave its state unread unless there is positive evidence that justifies a mark.

**Reading space** uses Segoe UI Variable for the shell and Cascadia Code with fallbacks at 13 px on 20 px lines. Pierre blends line tints into its background, so the input colors account for the blend. Signs, labels and a separate colorblind palette supplement the colors. Keyboard line movement announces the line number, removed state and code. This is tested through the live region, pending a screen reader session.

- At 1340 px and up, the overview uses the free margin during continuous reading. Feedback or a walkthrough takes priority. Otherwise the file button opens a searchable dialog. [Minimum window](screenshots/workflow-audit/review-500.png)
- At 815 px or less of **available review width**, comments move below the code. This fixes the loss of reading space when the sidebar returns at 901 px. [Notes with room beside the diff](screenshots/workflow-audit/notes-1200-light.png)
- The 1440 × 900 single-checkout fixture has four toolbar, four sidebar and seven review-bar controls. Collapsing leaves two sidebar controls. This measures 15 or 13 persistent controls, still above the goal of 12. It excludes window buttons and content navigation. In the open fixture there are also two work targets, four overview jumps, four visible file controls and three section controls. A compact file button, upstream action or scan toggle can add targets in other states. Keep the filters visible pending evidence about wrong-folder choices.

## Feedback and saving changes

| Moment | Design and protection |
| --- | --- |
| [Ask for findings](screenshots/workflow-audit/ai-findings-dark.png) or a [reading order](screenshots/workflow-audit/ai-reading-order-light.png) | Label results by the reviewer that produced them. A guide preserves unnamed files. Read patches in batches of at most four, stop when the next full patch cannot fit and keep the manifest within 64 KiB. Refuse an oversized manifest before invoking a tool. A reviewer can still read other files. |
| A file changes during review | Keep the displayed diff until the reader accepts refresh. Drop the checkout's transient AI results on a new page, including findings for unchanged files. This conservative choice avoids carrying line advice over an unknown working-file revision. A late request cannot replace a newer answer. |
| A note or mark finishes after a switch | Address the originating checkout. Check the page revision before applying the mark. Apply note changes to the latest list for that folder. A delayed response previously put the old page into a different checkout. |
| [Preview and hand off](screenshots/workflow-audit/prompt-dark.png) | Confirmation copies the text already previewed and clears only those note IDs after success. The app can open the folder for supported tools. It never submits the prompt to the session. |
| [Agent still writing](screenshots/workflow-audit/settle-gate-dark.png) | Continue to wait by default. The explicit override remains. Recent filesystem events cannot prove an agent is running. |
| [Commit a leftover file](screenshots/workflow-audit/selected-commit.png) | Show repository, branch and path inside the dialog. Choose staged or working content. Compare the chosen version to HEAD for both preview and draft. Exclude intermediate index content from the working selection. Recheck the prepared snapshot. The confirmation names the number of files. The main all-files action retains its approved one-click behavior. |
| [Settings](screenshots/workflow-audit/settings.png) | Show writer and reviewer scope before opening the separate API keys disclosure. Retain explicit route consent, cancellation and no fallback. |

History and Files remain adjacent for investigating the selected revision. The native check opens both after the selected commit. The [pull request flow](screenshots/workflow-audit/pull-request-light.png), upstream consent, Open in, cleanup inventory, palette and tray stay secondary. Publication and deletion have independent consequences. This pass adds no bulk write, remote environment support, session scraping, automatic cleanup or new AI provider. Existing live integration and cleanup safety gates remain in [status](../STATUS.md).

## What still needs people

These are proposed checks, with no participant results yet. Recruit first-time users who work in several repositories. Counterbalance the previous layout and the new build using equivalent disposable tasks. Record first target, time, wrong-folder attempts, skipped files, backtracks, confidence and what participants believe left their computer. Ask for predictions before confirmation.

1. Add a folder containing two projects with the same name. Find a detached checkout and identify its path without using the tool logo as proof.
2. Find a ten-day-old local edit after finishing review elsewhere. Explain the two counts and where a generated-only change went.
3. Start with four, eight, nine and thirty files. Find a deliberately small behavior change beside generated noise. Return after a simulated agent edits a reviewed file. Check whether the list helps accuracy as well as speed.
4. Leave two notes. Change the checkout during a delayed operation. Verify which folder owns the notes, then predict the prompt and its destination.
5. Compare staged and working versions of a file beside an unrelated edit. Explain exactly what a message writer will see and which file will be committed. Any wrong destination or unintended disclosure blocks rollout.
6. Repeat with keyboard, Narrator, light and dark themes, the alternative color palette, and 125–200% display scaling. Record lost focus, obscured code, unreadable highlights and accidental activations.

Keep the earlier [participant criteria](PARALLEL-REVIEW.md#participant-check) and [open risks](../CONCERNS.md) visible. Browser assertions and expert review cannot substitute for these tasks.
