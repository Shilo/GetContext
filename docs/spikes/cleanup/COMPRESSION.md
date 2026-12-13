# Lossless NTFS compression on Windows

An ignore rule does not establish that a build can be reproduced. A file may contain a local fix, a private configuration or the only available copy of a dependency. Compression leaves that file in place with its original contents. It may save no space and can increase CPU time on later reads and writes.

## Scope of a confirmation

The native caller offers one folder in a complete, quiet, registered linked worktree. It retains the plan and shows the file count and logical bytes selected. The count excludes files up to 4 KiB, files over 512 MiB, read-only files and files already compressed. Only the top-level names `node_modules`, `target`, `.svelte-kit` and `dist` qualify. Approval applies to the inspected version of that one folder. The caller holds the app's repository write guard while applying it.

Windows supports changing the compression state on an individual open file. Changing a directory's state would also affect future files. The implementation sends [FSCTL_SET_COMPRESSION](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_set_compression) with the default NTFS format to regular file handles only. It never runs a compression command, copies content, removes entries, sets directory compression or requires a build command.

## What gets checked

- Open one component at a time relative to an open parent using [NtCreateFile](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntcreatefile). Require a local NTFS volume GUID, compression support and exact names. Refuse reparse points, offline or recall entries, encrypted or sparse data, nested repositories, unexpected paths and incomplete reads. Directory handles deny delete sharing while allowing writes, so Git can publish a changed index.
- Check the regular `.git` pointer and its backlink, the common directory relationship, Git's top-level path, unique unlocked registration and HEAD. Only standard absolute linked-worktree pointers are supported. Reject in-progress operations and dirty status. Require the exact ignored folder from [git status --ignored=matching](https://git-scm.com/docs/git-status) and a positive rule from the tracked, pinned root `.gitignore` via [git check-ignore](https://git-scm.com/docs/git-check-ignore). The full [git ls-files --stage -v](https://git-scm.com/docs/git-ls-files) listing rejects hidden index entries, links, submodules and any tracked entry under the candidate, including case variants.
- Check 24 hours of quiet across the checkout and the selected Git metadata. Include NTFS change time on selected files. A candidate must be single-link, with a single unnamed data stream and no reported extended attributes. Inspection stores a SHA-256 digest of names, identities, timestamps, sizes, attributes and Git evidence. File contents are never read into the application for compression.
- Repeat the checks on approval. The metadata walk stops beyond 100,000 entries, 64 levels or five seconds. The target list is built only on the confirmation pass, capped at 16,384 files and 4 MiB of path bytes. Git reads have their own limits. No file handles survive the wait for approval.
- Open each selected file exclusively under its verified ancestry. Recheck the full directory binding, normalized volume path, identity, stream, link count, timestamps and size. Check Git locks and reopen the same index without delete or write sharing across the control call. Stop on the first failure. A successful earlier file stays compressed. Report the verified count and the difference between initial [allocation size](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_standard_info) and NTFS [compressed size](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_compression_info) on the same handles. This measures file allocation, independent of unrelated drive activity.

## Windows spike

Tested on Windows build 26300, local NTFS with 4 KiB clusters, Git 2.56.0.windows.4 and Rust 1.100.1. The tests create disposable local repositories and registered linked checkouts with synthetic contents, no remotes and empty templates. They use an injected clock 25 hours ahead for eligibility. The ordinary clock rejected the new checkout.

| Case | Observation |
| --- | --- |
| Cached Git owner, private metadata or registration differs | Planning and execution reject the mismatch. The proof binds the pinned administrative directory to the exact catalog checkout and common repository. |
| 262,144 repeated bytes plus a tiny peer | 245,760 bytes saved. The file read back byte for byte. The peer and directory retained their original attributes. |
| 257 files across multiple directory-query buffers | 1,294,336 bytes saved. Debug runs measured 141–388 ms for inspection and 258–396 ms for application, including another scan. This synthetic timing is not a throughput guarantee. |
| Confirm `dist` and `target` from the same scan | Each action compressed only its own folder. A sibling's changed compression attribute did not invalidate the second plan. |
| Locked checkout, hidden index flag, missing ignore rule, clean committed output, nested repository marker or equal-content replacement of the Git pointer | No compression. |
| Stage the selected file after revalidation | Git published its index. Compression detected the change and stopped. |
| Open writer, late reader, alternate stream, hard link, late hard link or same-content replacement | Refused. The peer and alternate data were preserved. |
| Replace a later parent with a directory symlink after the first file | One compressed file reported. The outside sentinel stayed uncompressed with its contents intact. |

Two implementation details came from failed trials. A parent listing returned an older directory timestamp than the directory handle, so the proof takes directory timestamps directly from handles. Denying directory write sharing blocked Git's index publication, so directory opens allow write sharing and each mutation checks the index again.

These checks cannot prove that a session has ended. They cover the inspected state, the file being compressed and the observed Git index. Windows and Git provide no transaction combining worktree registration, all external writers and a file compression operation. An unrelated file, branch ref or lock can change after the last check. A process racing a protected handle can encounter a sharing violation. A failed or interrupted control call may leave the last file's compression state uncertain. No fallback deletes anything. No rebuildability, guaranteed savings, remote volume support or safe deletion follows from this experiment.

## Reproduce

In PowerShell, set `TEMP` and `TMP` to the same fresh disposable directory on local NTFS. Directory symlink tests need Developer Mode or the equivalent privilege. From the checkout root, run the following command.

```powershell
cargo test --locked --manifest-path crates/getcontext-core/Cargo.toml --lib cleanup::compress -- --test-threads=2 --nocapture
```
