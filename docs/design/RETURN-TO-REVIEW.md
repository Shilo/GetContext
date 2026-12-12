# Return to review

December 12, 2026 · [Prior design](WORKFLOW-AUDIT.md) · [Research](../research/14-interrupted-review.md) · [Verification](../STATUS.md) · [All 19 captures](screenshots/return-to-review/)

**The job is to decide what to do with work across several coding sessions.** A reviewer might accept a change, ask for a correction, save one overlooked file or move on. The design needs to make each of those endings possible without implying that a commit is due.

## A test that changed the design

On the previous build, leave a note on the only unread file in a clean checkout. Mark it reviewed. Switch projects. The folder could disappear from both filters. The note survived in SQLite, but finding it required remembering the project. The bright Commit action elsewhere remained the strongest cue, even with unresolved findings.

The new design keeps the two filters precise. A visible work row carries its feedback. A folder outside the displayed list appears under **Notes to share**, including when both counters read zero. Unfinished text is labeled **Draft note**. See the [completed review with feedback](screenshots/return-to-review/feedback.png). The collapsed rail counts saved notes. The app reads counts during background summaries and retrieves the actual notes when opening a checkout. It does not copy patches into review state.

## The main screen

Compare the [previous dark](screenshots/workflow-audit/parallel-dark.png) and [previous light](screenshots/workflow-audit/parallel-light.png) views with the current screens. These are the app running in Edge with fixture data. They are separate from the [native Windows checks](../STATUS.md).

| Dark | Light |
| --- | --- |
| [![Review in dark mode](screenshots/return-to-review/parallel-dark.png)](screenshots/return-to-review/parallel-dark.png) | [![Review in light mode](screenshots/return-to-review/parallel-light.png)](screenshots/return-to-review/parallel-light.png) |

- **Header.** One [searchable switcher](screenshots/return-to-review/picker.png) shows repository, branch or detached state, path, pending work and tool. Search across projects immediately or browse folders. Ctrl+P opens it. Choosing a checkout changes only what the app displays. A separate branch menu suggested an operation the app does not implement. Commands and Fetch move into the switcher via Commands. Ctrl+K stays direct. Pull and Push appear when relevant.
- **Sidebar.** A repository name groups related work. The small branch button opens the main folder only when its own work row is absent. Keep the selected worktree visible within a long group. Hold relative order during pointer and keyboard interaction while allowing new matches and updated counts. Carry the active filter into the rail menu. Explain the three-day window and offer search when the list is empty.
- **Center.** The changed file gets the accent for Mark reviewed. Keep the unified diff, the existing syntax colors, line highlights and colorblind option. The dark panel separates files without heavyweight cards. The light theme retains strong line signs and changed backgrounds. Both themes use the same blue selection treatment. Adding a palette for each tool would conflict with added, removed and changed-since-review indicators. Tool initials remain in the work list, with the full name in context.
- **Right.** The overview gives way to [notes](screenshots/return-to-review/notes-dark.png) or [findings](screenshots/return-to-review/ai-findings-dark.png). A file menu and in-page progress maintain navigation. A separate permanent fourth column would reduce code width. At [1200 px](screenshots/return-to-review/notes-1200-light.png) the margin narrows. At 815 px of available review space or less, feedback moves below code. The [500 px capture](screenshots/return-to-review/review-500.png) keeps the identity, tabs, overview and actions across two rows.
- **Priority.** While anything is unread or feedback is open, Commit, Push and pull request actions have a quiet outline. A filled action emphasizes copying saved notes. The Git action regains emphasis when the review is complete. Nothing requires marking every file before committing.

In the same 1440 × 900 fixture with AI available, the toolbar went from four controls to two and the Review bar from seven to six. Sidebar controls stayed at four expanded or two collapsed. That gives **12 expanded and 10 collapsed**, previously 15 and 13. The [test](../../tests/frontend/shell.spec.ts) excludes window controls and content navigation. There are also two work targets, four visible file-header buttons and three section actions in the expanded fixture. Counts increase for conditions such as incoming changes, a remote action, the compact overview or previous findings. These totals cannot establish that a person finds the interface simpler.

## Decisions across the workflow

| Task | What changed or stayed, and why |
| --- | --- |
| [First launch](screenshots/return-to-review/welcome.png) and [clone](screenshots/return-to-review/clone-empty-light.png) | Keep Add folder and Clone repository separate. One discovers local projects and linked folders. The other downloads a repository. Avoid a setup questionnaire or mandatory agent authentication. Restore the saved checkout when available. Automatically jumping as each scan result arrives could interrupt reading. |
| [Scan a large review](screenshots/return-to-review/large-review.png) | Keep the initial threshold of more than eight unread paths as a hypothesis. Opening a folded path brings that file to the reading position. Save file, folds and scan mode in memory per checkout and displayed revision. A pending draft takes priority on return. Refresh invalidates the old reading position and flags a draft for line verification. No automatic mark on scroll. |
| [Ask for a reading order](screenshots/return-to-review/ai-reading-order-light.png) | One Ask menu names the reviewer. Choosing a task costs an extra click, but simply opening the menu cannot disclose code. Findings remain suggestions that can be dismissed or kept. The reviewer, writer and feedback destination can differ. |
| [Copy feedback](screenshots/return-to-review/prompt-dark.png) | The preview says what will be copied. The human chooses where to paste. A clipboard failure or a failed folder launch preserves the notes. After success, only the copied IDs are cleared. Opening a folder cannot establish delivery. T3 Code and Codex appear first in Open in when associated with that checkout. |
| [Recent edits](screenshots/return-to-review/settle-gate-dark.png) | Describe a filesystem event with “Files changed just now”. A formatter can trigger it. A quiet agent can still be working. Keep the pause and explicit override. |
| [Commit one leftover file](screenshots/return-to-review/selected-commit.png) | Move file selection ahead of manual writing and publishing. Preserve the separate confirmation of repo, path, branch, version and file count. The normal one-click action still includes all eligible paths. A selected draft still uses the prepared patch. |
| [Publish](screenshots/return-to-review/pull-request-light.png) | Keep explicit publication and upstream decisions. Cross-checkout sync feedback identifies its destination when the reader has moved on. Keep the pull request reachable without adding another permanent navigation tab. |
| [History](screenshots/return-to-review/history.png) and [Files](screenshots/return-to-review/files.png) | One Tab stop per long list, arrows and Home/End to move, Enter to open. Moving focus never reads a new patch. A History mark asks for the aggregate comparison again before updating committed paths. Accepting pending changes refreshes the other tabs too. Clearing a comparison base removes its old diff. |
| [Settings](screenshots/return-to-review/settings.png) and disk usage | Focus the Settings title on entry and return focus on Back when possible. Keep AI routes and billing details there. Incomplete disk scans lead with missing coverage. The inventory says it cannot remove files or worktrees. |

## What still needs people

Run the [earlier tasks](WORKFLOW-AUDIT.md#what-still-needs-people) plus the clean-folder scenario above. Include an unsubmitted draft, two identically named repositories, a failed tool launch, and a late refresh. Ask users to find Fetch without a shortcut, distinguish the reviewer from the destination and predict exactly what gets copied. Check both themes at Windows display scaling with keyboard and Narrator. Watch for lost focus when the last matching row disappears.

The file anchor is approximate within a long patch. Drafts last for this app session only. Saved notes retain line references that can age as code changes. History and Files reset their internal selections when closed or refreshed. A future change could restore their positions if testing shows people frequently return there. The current design prioritizes the continuous review and avoids caching additional file bodies. The sidebar can only surface feedback from available, discovered folders. The [remaining work](../../TODO.md) includes resource measurements, accessibility and first-time participant checks.
