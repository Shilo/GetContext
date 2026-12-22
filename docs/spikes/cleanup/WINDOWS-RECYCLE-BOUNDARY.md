# Windows Recycle Bin discard

Defer in-app Discard. A queued Windows Shell recycle operation can recycle a different file if an agent replaces the source name. It can also follow a substituted directory reparse point to a file outside the selected checkout. The source file handle cannot be passed to `IFileOperation::DeleteItem`.

## Reproduce

From an x64 Visual Studio Developer PowerShell in the project root, run the [fixture](recycle-fixture.cpp). This needs the C++ toolchain, a local NTFS temp volume with recycling enabled, and Developer Mode or symlink creation privilege.

```powershell
$source = (Resolve-Path docs/spikes/cleanup/recycle-fixture.cpp).Path
$build = New-Item -ItemType Directory -Path (
    Join-Path ([IO.Path]::GetTempPath()) ('getcontext-recycle-build-' + [guid]::NewGuid()))
Push-Location $build.FullName
try {
    cl.exe /nologo /W4 /WX /EHsc /std:c++17 $source ole32.lib shell32.lib uuid.lib
    if ($LASTEXITCODE -ne 0) { throw 'Fixture build failed' }
    .\recycle-fixture.exe
    if ($LASTEXITCODE -ne 0) { throw 'Fixture run failed' }
} finally {
    Pop-Location
}
```

The executable accepts no target paths. It checks the temp directory and its ancestors for reparse points, creates a fresh GUID-named directory, and uses only synthetic files. The outside sentinel is outside the simulated checkout parent and inside the same fixture; there is no Git repository. The fixture retains its directories and the Recycle Bin entries for inspection. It uses `FOFX_RECYCLEONDELETE`, requests a warning if recycling is unavailable, and cancels from the pre-delete callback if the recycle flag is absent. It issues no permanent-delete command.

## Observations

Windows 11 build 26200, local NTFS, Shell32 10.0.26100.9549, MSVC 14.51.36231 and Windows SDK 10.0.26100.0. Each test parses the original file into an `IShellItem`, queues it for deletion, then calls `PerformOperations`. In the two replacement cases, the fixture makes the substitution inside `PreDeleteItem` immediately before returning success. This provides deterministic ordering at the last documented caller veto, with no timed race loop.

| Case | Observed source state | Shell result |
| --- | --- | --- |
| Baseline | Reviewed file gone from requested path | Recycle item contained reviewed text |
| File held open without delete sharing | Reviewed file still at requested path | `0x80270027` (`COPYENGINE_E_SHARING_VIOLATION_SRC`) |
| Rename original aside and install another regular file at the same name | Reviewed file remained at its moved path | Recycle item contained the replacement text |
| Rename original parent aside and install a directory symlink to a sibling directory | Reviewed file remained in the moved parent. The sibling sentinel disappeared from its original location. | Recycle item contained the sibling sentinel text |

All three recycle operations returned `S_OK` from `PerformOperations` and `0x00270008` (`COPYENGINE_S_DONT_PROCESS_CHILDREN`) in `PostDeleteItem`. The post-delete callback returned a Recycle Bin item, and reading that item's filesystem path confirmed the contents shown above. The sharing violation and all three successful operations reported `GetAnyOperationsAborted == FALSE`. That flag alone cannot report the result for an individual file. This experiment covers one Windows build and one reparse tag. It does not exercise a disabled bin, a quota failure, or other filesystem providers. [Microsoft PostDeleteItem reference](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-postdeleteitem)

## What the result rules out

- `SHCreateItemFromParsingName` and `DeleteItem` queue a Shell namespace item. The fixture shows that retaining it through execution does not pin the opened NTFS file. Checks of path containment, file ID, attributes, or Git status can reject an earlier substitution. Even a successful check in `PreDeleteItem` leaves the Shell operation to run after the callback returns. [Shell item creation](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-shcreateitemfromparsingname) [DeleteItem](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-deleteitem) [PreDeleteItem](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperationprogresssink-predeleteitem)
- Holding a source handle that denies delete sharing stops the Shell from recycling the file. Closing that handle before the Shell can act reopens the replacement window. Sharing delete access permits a concurrent rename or delete. Pinning ancestors alone still leaves the same-name file replacement. [CreateFileW sharing rules](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew)
- Recycle flags control the type of operation requested. They carry no expected file identity, and a successful post-delete callback arrives after the mutation. Avoid retrying with permanent deletion or generating undocumented Recycle Bin entries. [SetOperationFlags](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags)

## Practical alternative

Use the Explorer hand-off for now. Present it as opening the file location so the user can inspect the current selection and decide what to do in Explorer. Keep in-app Discard unavailable until the mutation boundary is proven.

If the product chooses an in-app recoverable move, prototype a same-volume recovery directory. Open the source relative to verified directory handles without following reparse points. Match the confirmed volume and file ID, require a single-link regular file, deny concurrent writes and deletes on the source, and keep the approved directory chain stable through the operation. Rename the opened source handle with `SetFileInformationByHandle(FileRenameInfo)` using a verified destination directory handle and no replacement. Handle an occupied destination or a nonlocal, cross-volume, or untrusted path by failing closed. A same-user process can access a directory protected only by a user ACL, so a GUID or ACL alone is insufficient to make a later path-based Shell call safe. Keep the recovery action handle-based as well. [Relative opens and sharing](https://learn.microsoft.com/en-us/windows/win32/api/winternl/nf-winternl-ntcreatefile) [Handle-based rename](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info)

This would need an explicit product decision to retain user files outside the worktree, recovery metadata that survives interruption, and Restore that never overwrites a file. It would also need to define how Git eligibility stays valid through the move. An agent can stage the selected path without changing the selected file's identity, and a second Git status read leaves a separate race. Prove that boundary before promising untracked-only behavior. Use fresh fixtures for source and parent replacement, concurrent staging, recovery after interruption, and restore collisions.
