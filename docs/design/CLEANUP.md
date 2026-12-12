# Free up space

Choose **Cleanup** at the bottom of the sidebar or above Settings on the narrow rail. **Settings → Free up space** and the **Ctrl+K** palette open the same page.

## Workspace shortcut

The owner flagged how hard cleanup was to find behind Settings. The [storage research](../research/14-agent-cleanup.md) and [safety review](../research/15-cleanup-review.md) describe why the scan covers multiple repositories and linked checkouts. A button on an individual branch would suggest a narrower scope. Putting it next to Commit would mix storage management with code review. A drive icon with one label in the existing footer leaves the reading area and first-run choices alone.

| [Workspace](screenshots/cleanup-entry/workspace-cleanup.png) | [Cleanup](screenshots/cleanup-entry/cleanup-dark.png) | [Narrow rail](screenshots/cleanup-entry/cleanup-narrow.png) |
| --- | --- | --- |
| ![Shortcut beside Settings](screenshots/cleanup-entry/workspace-cleanup.png) | ![Selected shortcut alongside scan results](screenshots/cleanup-entry/cleanup-dark.png) | ![Cleanup above Settings](screenshots/cleanup-entry/cleanup-narrow.png) |

This costs one persistent button. The standard desktop review now has 13 with the sidebar or 11 with the rail. The page still loads on demand. The palette accepts “cleanup”, “clean up”, “disk” and “storage”. Opening the page starts a read-only scan. Clicking the active shortcut keeps the current selection. Back returns to the previous view and focuses the shortcut or the original Settings action. Opening a fresh scan starts with an empty selection.

## Earlier captures

[Dark](screenshots/cleanup-main/cleanup-dark.png) · [Light](screenshots/cleanup-main/cleanup-light.png) · [All folders](screenshots/cleanup-main/cleanup-all.png) · [Branch confirmation](screenshots/cleanup-main/cleanup-confirm.png) · [Narrow window](screenshots/cleanup-main/cleanup-narrow.png)

These captures use invented projects and sizes. The [previous cleanup review](screenshots/cleanup-review/), [first version of this page](screenshots/cleanup/), [previous native view](redesign/screenshots/step3/native/) and [earlier prototype](archive/2026-11-30-v0.2-cleanup-baseline/README.md) remain available.

## Scan

Opening this page waits for discovery and any running status or Recent work checks before scanning locally. The sidebar pauses its checks during cleanup. When you leave, it resumes unfinished checks and processes changes reported by the watcher. **Scan locations** lists the project folders. **Add folder** adds a parent to the normal persistent catalog. **Scan again** refreshes discovery and checks the current Git registrations. Registered worktrees can live on other drives. On Windows, cleanup skips projects with registrations on mapped, removable or unavailable drives. A bounded walk of [known agent locations](../research/14-agent-cleanup.md#storage-roots-worth-recognizing) finds folders without a matching registration. An unregistered folder might simply belong to a project outside the scan. No general search of system files, downloads, chat logs or running processes.

The [earlier disk survey](../research/08-cleanup-disk-spike-results.md) found 70 unmatched folders and 22 seemingly clean worktrees with ignored data that could be unique. Git branches typically cost little space. The page therefore separates [available capacity](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw) on each represented drive from logical file lengths. A build folder contributes to the enclosing worktree once. Hard links, compressed files, multiple volumes and overlapping roots can make file lengths differ from disk allocation. A partial size is a lower bound for that folder.

Progress distinguishes registration checks, folders and local branches. **Stop scan** keeps partial findings visible with actions disabled. **Skip remaining branches** finishes with the checked folders and fully verified branch groups available. A branch timeout has the same effect. Skipped discovery and Git checks include paths and reasons. The scan limits elapsed time, file count, depth, branch count and individual Git operations. Cancellation waits for the current bounded operation. The [follow-up review](../research/15-cleanup-review.md) explains which registration and index layouts are skipped.

## Choose

Results put the largest folders first within each group. Nothing starts selected. Type a repository, path, branch, tool, commit or known Codex thread ID to filter both actions and protected results. Expand a row to see the path, evidence and source of a tool hint. Use **Copy path** or, for available checkouts, **Review checkout**. Tool hints are never proof that a session ended.

| Action | What changes | What stays |
| --- | --- | --- |
| Compress build files | Windows compresses the eligible existing files counted in each selected folder. Savings vary and builds may take longer. | Contents, file paths, directory defaults and future files. No ignored files are deleted. |
| Remove worktrees | Permanent removal of the inspected files and registration of a verified ordinary linked checkout. No Recycle Bin. | Local branch, primary checkout and other worktrees. |
| Delete local branches | Removes unused local branch names and their reflogs after verifying ancestry. | Primary history, working files, index, remote branches and Git configuration. |

On multiple drives, choose where the **target folder** lives. A project on C can have a worktree on D. Changing drives clears the selection. Searching for a drive path also checks the target. The summary separates all measured files on the chosen drive, including protected items, from eligible file lengths in the current results. Neither predicts free space.

**Review by type** offers a direct button for each available action. **Review all folders** combines build compression and worktree removal when both are available. It leaves out branches. If there is only one type, a single button names it. Every shortcut respects the drive and search and opens a review. **Edit selection** turns a proposed batch into editable checkmarks.

Each group with at least one eligible match shows **Select all**, even when filtering leaves a single item. It applies to every matching result in that group, including rows behind **Show more**. Selecting individual rows replaces the shortcuts with a selection bar. Text search keeps selections. **Show selected** reveals all of them, including items hidden by search or pagination. In this view, unchecking a group clears only that group. Select across groups to include local branches deliberately. Sorting and membership stay fixed until a rescan. A worktree and its contained files cannot be selected twice.

**Kept out of cleanup** groups the reasons to leave items alone. These include main projects, possible copies, hidden repositories, unmatched folders, managed sessions, recent changes, ignored or untracked data, unavailable storage, active checkouts, unsent notes, drafts and uncertain Git history. Only checkout IDs are needed to protect feedback. Confirmation checks saved notes again. Recognized managed worktrees remain eligible only for separately proven, in-place build compression. A local origin match is a clue to another copy. URL comparison uses a temporary per-scan hash of a single supported origin, without contacting the server or sending the URL to the page. Protocol aliases and custom URL formats can miss a match. Whole repositories cannot be deleted here.

## Check the session

Claude Code and Desktop can share a folder layout. T3 threads can share a checkout. Codex can retain a snapshot through its own cleanup. Check the owning tool before closing a session, especially when ignored files are present. The client never sends a command to an agent during cleanup.

The optional checkbox in **Scan locations** enables a fresh scan of Codex ownership records for this visit only. It checks a dedicated record, the registered private Git directory, the checkout pointer in both directions and the expected layout. An exact-looking branch prefix alone produces a likely tool label. A valid record associates a thread with that checkout, without asserting who authored the branch or whether the session is live. No chat contents, titles, credentials or general agent databases are read for attribution. No thread ID is added to cleanup history. [Agent research and primary sources](../research/14-agent-cleanup.md)

## Confirm and recover

The confirmation gives **Cancel** initial focus. Escape cancels the review and returns focus to the button that opened it. The action counts, irreversible effects and interruption warning stay above the scrolling list. The final button names the operations. Each group states the consequences and lists the paths, counts or commits. The native side issues opaque selection identifiers and accepts a one-use confirmation for the reviewed order. Scans expire after 30 minutes and confirmations after 10 minutes. A changed active checkout, replaced plan or dismissed confirmation invalidates the choice. No arbitrary paths, shell commands or flags are accepted from the page.

Each action is checked again under the repository write guard. Compression runs first, branch transactions next and worktree removals last because removing a worktree changes branch safety evidence. The app releases only its own file watcher handles for the target checkout and private Git directory during removal. The watcher resumes and reconciles on return. **Stop after current item** leaves later entries alone. An error stops the batch. Completed entries stay changed.

An attempt is recorded in local SQLite before mutation. **Cleanup history** includes paths, branch names, commit IDs, time, outcome, metadata for branch recovery, measured compression results and available partial-removal details. It stores no backup of the files. A crash can leave an unknown outcome.

- **Compression stopped.** Already compressed files stay usable. The summary counts verified results. Rescan to see what still qualifies.
- **Worktree removal stopped.** Preserve any remaining files. Inspect the listed folder and registration from the primary checkout with `git worktree list --porcelain`. Check the retained branch and any private metadata before trying to repair or recreate the checkout. A late writer can leave a partially removed checkout. The app never forces completion or overwrites survivors.
- **Branch removal partly completed.** A branch and its reflog can have different outcomes. Keep any surviving log or branch and check the project. The app stops the batch and offers no automatic retry or restore for a partial change.
- **Branch removal completed or unconfirmed.** Check whether the name still exists. **Restore branch** requires an additional confirmation. It creates an absent local branch at the recorded tip only while that commit remains reachable from the same primary branch. It cannot replace an existing name or restore the original reflog.

See the [Windows tree experiment](../spikes/cleanup/TREES.md), [compression measurements](../spikes/cleanup/COMPRESSION.md), [branch transaction tests](../spikes/cleanup/BRANCHES.md) and [remaining safety limits](../CONCERNS.md#4b-free-up-space). Cooperative local tools and trusted repositories are assumed. No age criterion can detect every paused custom session.

## Design checks

The old page required opening disclosures before seeing useful results. The early prototype predicted recoverable space from file lengths. The new view shows the next available actions immediately, reserves details for evidence, counts hidden selections and keeps consequences beside confirmation. [Bulk selection guidance](https://www.patternfly.org/patterns/bulk-selection/) and [Windows confirmation guidance](https://learn.microsoft.com/en-us/windows/win32/uxguide/mess-confirm) informed these decisions.

For first-time testing, ask someone to find the largest protected folder, distinguish the drive reading from measured file lengths, select just one build directory, find a selected item hidden by a search, explain what a mixed confirmation would remove, cancel it, then find a previously removed branch. Repeat with keyboard-only input, Narrator and a narrow high-DPI window. Automated checks cannot establish first-time comprehension.
