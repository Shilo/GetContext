# Phase 0 cleanup safety on Windows

The installed Git for Windows build returned success after a worktree removal that left a junction and its parent folder on disk. A second removal failed on an open file after Git had deleted tracked checkout data and dropped the registration. The app needs to verify disk and registration state independently after every removal attempt.

## Reproduce

From the project root, use PowerShell 7 and Git for Windows on an NTFS temp volume.

```powershell
pwsh -NoProfile -File docs/spikes/cleanup/fixture.ps1
pwsh -NoProfile -File docs/spikes/cleanup/fixture.ps1 -SizeFiles 65536
```

[fixture.ps1](fixture.ps1) creates a new `getcontext-cleanup-<GUID>` directory under the resolved temp path. It rejects reparse points in the temp directory or its ancestors and accepts only a sizing file count as input. The repo, fake tool homes, junction targets, hard-link peers and alternate object store all live inside that directory. Git subprocesses use a fixed executable and individual arguments, strip inherited `GIT_*` variables, disable system and user Git configuration, and use an empty template and hooks directory. Git has no remotes. All removal commands omit `--force`. The script closes open handles and tears down the fixture in `finally`, checks containment and ancestors, and unlinks any reparse-point directory as a leaf. An interrupted process can leave a fixture directory behind.

## Observations

Windows 11 build 26200, NTFS, PowerShell 7.6.10 and Git 2.56.0.windows.4.

| Fixture | Result |
| --- | --- |
| Raw Git removal with an ignored `node_modules` junction to a sibling sentinel directory | Exit **0**, no stderr and registration gone. Both the junction and the worktree folder remained. The sentinel and its contents survived. |
| Same setup, unlink the junction first with `Directory.Delete(path, false)` | The sentinel survived the unlink and Git removal. Git exited **0**, the folder disappeared and its registration was gone. |
| Ignored file held open for reading with `FileShare.ReadWrite`, which excludes delete sharing | Git exited **255** with `failed to delete … Invalid argument`. The worktree folder, held file and one tracked peer remained, while the tracked `.gitignore`, `.git` pointer and registration disappeared. File deletion order can vary. |
| Tracked edit plus untracked and ignored files, then untracked only | Git refused both removals with exit **128**. |
| Ignored-only `.env` | Git exited **0** and removed the unique fixture content. A clean ordinary status is insufficient. |
| Registered, clean, locked checkout | Git refused removal with exit **128** and the lock reason appeared in porcelain output. |
| Checkout folder removed independently | A prunable registration remained after the checkout disappeared. |
| Same path and HEAD restored as a detached worktree | Path and commit matched the original. The registration identified a different checkout. Committed content returned, while the ignored `.env` stayed gone. |

### Squash proof and cost

- Two commits on a topic branch were squash-merged into `main`. Ancestry returned false and `git cherry` marked both commits `+`. The branch's aggregate stable patch ID matched the squash commit and replay with `git merge-tree --write-tree` produced the existing `main` tree.
- Reverting the squash left the historical patch match intact. The current net patch was empty, and replay changed the resulting tree. A historical match cannot establish that the current base still contains the changes.
- A second replay with independent changes on both sides produced a new tree. Git resolved the tree with the fixture's `GIT_OBJECT_DIRECTORY` and `GIT_ALTERNATE_OBJECT_DIRECTORIES` settings, while the fixture repo's normal object store could not resolve it and its object counts stayed the same. Treat `merge-tree --write-tree` as an object-writing operation and redirect it to an isolated object store for experiments.
- In the 65,536-file run, the small Git fixtures took 31 ms for ancestry, 33 ms for `cherry`, 153 ms for two complete diff-to-patch-ID comparisons (four subprocesses), and 51 ms for replay. This includes process startup. It measures one small history and does not establish accuracy or worst-case cost for real squash workflows.

This supports ancestry-only eligibility for the Finished tier. Patch matches can suggest that changes may be present in the base. Replay still needs coverage for conflicts, binary changes, renames and adjusted squash commits before it can support classification.

### Sizing

[FixtureSizing.cs](FixtureSizing.cs) enumerates metadata in a single thread. It skips any entry with the reparse-point attribute before deciding whether it is a directory. The detailed pass opens regular files with `FILE_READ_ATTRIBUTES`, read/write/delete sharing and `FILE_FLAG_OPEN_REPARSE_POINT`, then reads logical size, allocation size and link count via `FileStandardInfo`. The fixture uses empty files to scale enumeration, a 64 MiB logical sparse file with a written block, and a file linked to a sibling outside the sizing root. [Microsoft FILE_STANDARD_INFO reference](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_standard_info)

Both sizing passes counted exactly one skipped reparse point and excluded the sentinel. The detailed pass identified the linked file and counted its bytes separately. Link count greater than one provides a conservative exclusion from reclaimable bytes for a single candidate, including cases where every link may actually be inside that candidate. Per-file allocation does not account for all volume effects, such as block cloning or deduplication.

| Run | Files measured | First metadata pass | Repeat metadata pass | Per-file handle pass |
| --- | ---: | ---: | ---: | ---: |
| `-SizeFiles 65536` | 65,538 | 100 ms | 75 ms | 5,894 ms |

The run measured 67,108,895 logical bytes, of which 31 were shared by the hard link. The sparse file reported 65,536 allocated bytes. The large timing difference supports listing logical estimates first and requesting link and allocation details where needed.

Sizing starts immediately after creating the files, so the first pass benefits from fixture creation and is not a cold-cache measurement. The script accepts up to 1.5 million empty files. A cold test at that scale with the production Rust walker remains open.

### Tool lifecycle

The fixture models stale references in disposable T3, Claude and Codex worktree layouts. In the T3 case, the original path pointed to a replacement at the same commit. In the Claude and Codex cases, Git returned **128** when a simulated session tried to resolve its now-missing checkout. These tests exercise stale Git paths. Actual session recovery, UI messages and snapshot persistence remain unverified.

- T3 Code's issue describes deleting a worktree when deleting its thread. This gives no evidence for how a thread responds to external removal. Keep T3 checkout removal out of the Finished batch until isolated lifecycle testing establishes what happens to the thread. [T3 Code issue #684](https://github.com/pingdotgg/t3code/issues/684)
- Claude Code documents an interactive fallback to the launch directory and a cleared worktree binding when a worktree has disappeared. Claude Desktop documents its own worktree and archive behavior. Test the Windows Desktop flow separately. [Claude Code worktrees](https://code.claude.com/docs/en/worktrees#resume-a-session) [Claude Desktop](https://code.claude.com/docs/en/desktop#archive-a-session)
- Codex documents snapshots taken before its own managed deletion and a restore option when reopening the chat. Defer registered Codex worktree removal to Codex. External Git removal has no observed snapshot or restore guarantee. [Codex worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees)

## Windows safeguards for implementation

1. Validate the exact absolute checkout and common Git directory against the selected registration and approved roots. Confirm identity of both with volume and file IDs, and account for Windows path aliases. Inspect every path component from the approved root. Treat reparse points and unreadable or unexpected entries as review cases. If support for unlinking junctions is added, validate the tag and entry through a no-follow handle and remove the entry itself. A path prefix check and a `Directory.Delete` control on an uncontended fixture do not close a path replacement race. [Microsoft reparse point operations](https://learn.microsoft.com/en-us/windows/win32/fileio/reparse-point-operations)
2. Re-read registration, branch, HEAD, base ref, lock and in-progress operation state just before mutation. Re-run the ancestry and clean checks, enumerating untracked **and ignored** content. The fixture caught changes in dirty/untracked/ignored status at the same HEAD, changes in HEAD with a clean status, movement of the comparison ref, a changed registration at the original path and a newly locked checkout. A previous confirmation expires on changes to what is in scope or when a check cannot complete. Status entries alone cannot detect replacement of a path with a different file of the same status.
3. Block whole-checkout cleanup on unclassified ignored data. For rebuildable folders, confirm ignore rules and verify there are no tracked files, nested repos or unique files inside the candidate. Quiet time and open-file probes are advisory because writers can arrive after the check. Require a race-focused test that swaps or changes a candidate between revalidation and mutation before allowing live removal.
4. After the command, observe both registration and on-disk state regardless of exit status. Report partial removal when the folder survives without its registration. Stop processing that checkout, log the branch, SHA and observed state, and preserve all remaining contents for review. A missing folder with a surviving registration is a separate stale-registration state. Avoid blanket pruning, unlocks, forced retry and automatic deletion of the leftover.
5. Keep removal of the checkout separate from branch deletion. Recreating from a saved SHA recovered committed data in the fixture. It never recovered the unique ignored file. Restore also depends on the object still being available.

The observed junction behavior covers one ignored directory junction on one Git build, with a target on the same NTFS volume. Other reparse tags, mount points, nested repos, submodules, path swaps under concurrent writes, application-level partial-removal recovery and live tool behavior on an isolated Windows profile remain open.
