# Free up space

**Settings → Free up space** and the **Ctrl+K** palette open the same page. This keeps the everyday review window unchanged. The page loads separately. In a busy workspace the first question is usually “What takes up space, and what can I safely do about it?”

[Dark](screenshots/cleanup/cleanup-dark.png) · [Light](screenshots/cleanup/cleanup-light.png) · [Confirmation](screenshots/cleanup/cleanup-confirm.png) · [Narrow window](screenshots/cleanup/cleanup-narrow.png)

These captures use invented projects and sizes. The [previous native view](redesign/screenshots/step3/native/) and [earlier prototype](archive/2026-11-30-v0.2-cleanup-baseline/README.md) remain available.

## Scan

Opening this page starts a local read after discovery. **Scan locations** lists the project folders. **Add folder** adds a parent to the normal persistent catalog. **Scan again** refreshes discovery and checks the current Git registrations. Registered worktrees can live on other drives. On Windows, cleanup skips projects with registrations on mapped, removable or unavailable drives. A bounded walk of [known agent locations](../research/14-agent-cleanup.md#storage-roots-worth-recognizing) finds folders without a matching registration. An unregistered folder might simply belong to a project outside the scan. No general search of system files, downloads, chat logs or running processes.

The [earlier disk survey](../research/08-cleanup-disk-spike-results.md) found 70 unmatched folders and 22 seemingly clean worktrees with ignored data that could be unique. Git branches typically cost little space. The page therefore separates [available capacity](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw) on each represented drive from logical file lengths. A build folder contributes to the enclosing worktree once. Hard links, compressed files, multiple volumes and overlapping roots can make file lengths differ from disk allocation. A partial size is a lower bound for that folder.

Progress distinguishes registration checks, folders and local branches. Stop keeps partial findings visible with actions disabled. Skipped checks have their own paths and reasons. The scan has limits on elapsed time, file count, depth, branch count and individual Git operations. Cancellation waits for the current bounded operation. A missed registration cannot authorize folder cleanup. A failed branch check for one repository can leave other independently verified projects actionable.

## Choose

Results put the largest folders first within each group. Nothing starts selected. Type a repository, path, branch, tool, commit or known Codex thread ID to filter both actions and protected results. Expand a row to see the path, evidence and source of a tool hint. Use **Copy path** or, for available checkouts, **Review checkout**. Tool hints are never proof that a session ended.

| Action | What changes | What stays |
| --- | --- | --- |
| Compress build files | Windows compresses the eligible existing files counted in each selected folder. Savings vary and builds may take longer. | Contents, file paths, directory defaults and future files. No ignored files are deleted. |
| Remove worktrees | Permanent removal of the inspected files and registration of a verified ordinary linked checkout. No Recycle Bin. | Local branch, primary checkout and other worktrees. |
| Delete local branches | Removes unused local branch names and their reflogs after verifying ancestry. | Primary history, working files, index, remote branches and Git configuration. |

**Select all** applies to every matching result in that group, including rows behind **Show more**. The selection bar counts results hidden by search. Choose multiple groups to review one combined batch. Sorting and membership stay fixed until a rescan. A worktree and its contained files cannot be selected twice. There is no global switch that turns a compression choice into permission to delete branches.

**Kept out of cleanup** groups the reasons to leave items alone. These include main projects, possible copies, hidden repositories, unmatched folders, managed sessions, recent changes, ignored or untracked data, unavailable storage, active checkouts and uncertain Git history. Recognized managed worktrees remain eligible only for separately proven, in-place build compression. A local origin match is a clue to another copy. URL comparison uses a temporary per-scan hash of a single supported origin, without contacting the server or sending the URL to the page. Protocol aliases and custom URL formats can miss a match. Whole repositories cannot be deleted here.

## Check the session

Claude Code and Desktop can share a folder layout. T3 threads can share a checkout. Codex can retain a snapshot through its own cleanup. Check the owning tool before closing a session, especially when ignored files are present. The client never sends a command to an agent during cleanup.

The optional checkbox in **Scan locations** enables a fresh scan of Codex ownership records for this visit only. It checks a dedicated record, the registered private Git directory, the checkout pointer in both directions and the expected layout. An exact-looking branch prefix alone produces a likely tool label. A valid record associates a thread with that checkout, without asserting who authored the branch or whether the session is live. No chat contents, titles, credentials or general agent databases are read for attribution. No thread ID is added to cleanup history. [Agent research and primary sources](../research/14-agent-cleanup.md)

## Confirm and recover

The confirmation gives **Cancel** initial focus. Escape backs out of a pending choice. Each group states the consequences and lists the paths, counts or commits. The native side issues opaque selection identifiers and accepts a one-use confirmation for the reviewed order. Scans expire after 30 minutes and confirmations after 10 minutes. A changed active checkout, replaced plan or dismissed confirmation invalidates the choice. No arbitrary paths, shell commands or flags are accepted from the page.

Each action is checked again under the repository write guard. Compression runs first, branch transactions next and worktree removals last because removing a worktree changes branch safety evidence. The app releases only its own file watcher handles for the target checkout and private Git directory during removal. The watcher resumes and reconciles on return. **Stop after current item** leaves later entries alone. An error stops the batch. Completed entries stay changed.

An attempt is recorded in local SQLite before mutation. **Cleanup history** includes paths, branch names, commit IDs, time, outcome, metadata for branch recovery, measured compression results and available partial-removal details. It stores no backup of the files. A crash can leave an unknown outcome.

- **Compression stopped.** Already compressed files stay usable. The summary counts verified results. Rescan to see what still qualifies.
- **Worktree removal stopped.** Preserve any remaining files. Inspect the listed folder and registration from the primary checkout with `git worktree list --porcelain`. Check the retained branch and any private metadata before trying to repair or recreate the checkout. A late writer can leave a partially removed checkout. The app never forces completion or overwrites survivors.
- **Branch removal completed or unconfirmed.** Check whether the name still exists. **Restore branch** requires an additional confirmation. It creates an absent local branch at the recorded tip only while that commit remains reachable from the same primary branch. It cannot replace an existing name or restore the original reflog.

See the [Windows tree experiment](../spikes/cleanup/TREES.md), [compression measurements](../spikes/cleanup/COMPRESSION.md), [branch transaction tests](../spikes/cleanup/BRANCHES.md) and [remaining safety limits](../CONCERNS.md#4b-free-up-space). Cooperative local tools and trusted repositories are assumed. No age criterion can detect every paused custom session.

## Design checks

The old page required opening disclosures before seeing useful results. The early prototype predicted recoverable space from file lengths. The new view shows the next available actions immediately, reserves details for evidence, counts hidden selections and keeps consequences beside confirmation. [Bulk selection guidance](https://www.patternfly.org/patterns/bulk-selection/) and [Windows confirmation guidance](https://learn.microsoft.com/en-us/windows/win32/uxguide/mess-confirm) informed these decisions.

For first-time testing, ask someone to find the largest protected folder, distinguish the drive reading from measured file lengths, select just one build directory, find a selected item hidden by a search, explain what a mixed confirmation would remove, cancel it, then find a previously removed branch. Repeat with keyboard-only input, Narrator and a narrow high-DPI window. Automated checks cannot establish first-time comprehension.
