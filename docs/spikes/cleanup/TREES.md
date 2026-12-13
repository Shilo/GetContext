# Removing a registered linked checkout on Windows

The user confirms one ordinary linked checkout and commit. The local branch stays. Only the native caller keeps the proof in memory. The renderer gets eligibility, a reason and the short base name. The caller must exclude the open checkout and known custom agent roots, revalidate catalog identity and hold the repository write guard.

## Why the removal runs in place

[Git's implementation](https://github.com/git/git/blob/master/builtin/worktree.c) checks status and recursively removes the named checkout. It can also discard the administrative directory after a failure. The [earlier Windows fixture](WINDOWS-SAFETY.md) lost ignored data and observed partial removal. A trial with `git worktree move` rewrote both path pointers and exposed the new path through the registration. A writer could still insert a file or replace an entry in either directory during recursive removal. A stopped move also left the checkout at an unexpected path.

Cleanup now leaves the checkout at its original path. Only the entries in the confirmed inventories can receive a deletion request. Git runs read-only checks. There is no move, recursive delete, automatic unlock, prune, forced retry or fallback to a Git removal command in the application.

## Eligibility

* Require a standard primary checkout with a local `.git` directory, one registered non-overlapping linked checkout, absolute reciprocal pointers and at least 24 hours of quiet in both the checkout and its metadata. Recognized Claude, Codex, T3 Code, Cursor, Copilot, Grok and OpenCode layouts and branch hints stay protected, including Claude's `worktree-` branches. A path or branch alone cannot identify every custom session.
* Require a direct local topic branch outside permanent namespaces and exactly one local base named `main`, `master` or `trunk`. Case variants and ambiguous bases fail closed. Cached remote defaults reported by Git must agree. Both refs must be loose and pinnable. The topic must be an ancestor of the base. Reflog tips and ORIG_HEAD must remain reachable from the retained branch.
* Reject extra administrative entries, drafts differing from the commit, locks, unfinished operations, detached HEAD, shallow history, grafts and alternates. Check the complete tagged index against HEAD, compare raw committed blobs byte for byte allowing uniform LF to CRLF checkout conversion, and require clean guarded status including ignored paths.
* Inventory every entry, including directories. Reject unexpected files or folders, nested Git markers, submodules, links, junctions, named streams and extended attributes. The retained evidence includes NTFS identities, types, timestamps, lengths and SHA-256 digests. Limits include 8,192 tracked files, 64 MiB per inventory or batch and the Git runner deadline. Oversized, busy, unreadable or unsupported cases stay protected.

## Mutation boundary

1. Pin the ancestors, common directory and both loose refs against ordinary replacement and writes. Repeat the complete inspection and require equality with the approved evidence.
2. Open every approved entry in both trees with DELETE access and zero sharing. Resolve one component at a time relative to the held parent with `FILE_OPEN_REPARSE_POINT`. Require the same identities and metadata across the transition from inspection to exclusive handles. Rehash the actual file handles and compare every directory listing against the inventory before the first deletion.
3. Work bottom up. Recheck each file's contents, link count, streams and metadata. Enumerate directories through their held handles and require them to be empty before requesting `FileDispositionInfo`. NTFS also refuses a directory that acquired a child after that listing. Close each disposed handle and stop if its name is still present. A new entry never joins the deletion set.
4. Keep the checkout's `.git` pointer until the tracked entries are gone and metadata has been rechecked. Remove the checkout root before touching the administrative entries. Keep `commondir`, `gitdir` and `HEAD` until the other approved metadata is gone. Verify both directories are absent and the worktree list no longer includes the path.

**Partial removal.** The operation stops on the first error. After any accepted disposition the error reports the count, both paths and whether the checkout, metadata and registration could be confirmed absent. The sequence is not atomic. A late arrival or interruption can leave tracked files missing, an incomplete registration or an unregistered directory. Inspect both paths and `git worktree list --porcelain` from the primary checkout. Preserve unexpected data and check the retained branch before deciding on recovery. The app never overwrites survivors to roll back.

**Limits.** This assumes trusted Git configuration and cooperative local tools. Quiet time cannot establish that a paused session is closed. Exclusive handles prevent ordinary edits and renames of opened files. The checks and disposition are separate system calls. [NTFS sharing is per stream](https://learn.microsoft.com/en-us/windows/win32/fileio/file-streams). A writer adding a stream or extended attribute after the last query, privileged interference or concurrent changes outside the pinned entries are outside this guarantee. Locks are checked repeatedly and are never deletion targets. No live project or agent lifecycle was tested.

## Windows verification

Git 2.56.0.windows.4 on local NTFS, with TEMP, TMP and the Cargo target directory under a dedicated disposable root. The test clock advances by 25 hours. Production uses system time.

```powershell
cargo test --locked --manifest-path crates/getcontext-core/Cargo.toml --lib git::cleanup_trees -- --test-threads=2
```

All 19 focused tests passed. A real fast-forward merge followed by removal retained the topic tip. Git recreated the same linked checkout from that branch with its tracked contents intact. Synthetic fixtures also covered ambiguous bases, conflicting cached defaults, managed locations, permanent branches, staging, hidden index state, busy files, hard links, streams, nested markers, locked or detached registrations and unmerged history. A unique blob in the checkout’s private `ORIG_HEAD` established why historical IDs need a positive commit-type check before traversal.

A checkout with a real split index was skipped before dependent Git reads. Its shared index timestamp stayed unchanged. [Read boundaries](../../research/15-cleanup-review.md#five-findings-checked)

An apparently clean checkout retained [resolve-undo entries](https://git-scm.com/docs/git-ls-files) for an already resolved conflict. Cleanup rejects that index even when the ordinary stage-zero listing and working files exactly match HEAD.

The first mixed WebView2 trial exposed a handle held by the app’s own directory watcher. The native command now temporarily relinquishes watches for the target and its private metadata, then reconciles on every exit. External handles still block removal. A later trial inserted an ignored file during confirmation. Cleanup left that file, the checkout and registration intact. After the fixture removed its late file and rescanned, one confirmation deleted two other merged branch names and the selected linked checkout. The selected checkout’s own branch survived.

Deterministic callbacks exercised the mutation boundary. Swapping a tracked file or index during handle acquisition and changing bytes while restoring the timestamp stopped cleanup. Exclusive handles blocked ordinary writes and renames. Late locks survived both before deletion and after checkout removal. An ignored file, a junction and an extra administrative file inserted after the last empty-directory checks survived. The junction target was unchanged. A replacement created immediately after its predecessor was deleted survived without a retry. The stream test requires either a blocked write or preservation of the newly written stream.
