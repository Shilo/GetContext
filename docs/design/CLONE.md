# Clone repository

The empty workspace offers **Add folder** for checkouts already on disk and **Clone repository** for someone arriving with a URL. The command palette offers both actions in a populated workspace.

| Surface considered | Interaction |
|---|---|
| Small dialog | The URL, parent folder, editable folder name and full destination fit together. Closing the setup dialog on submission gives focus back to the workspace. |
| Repository picker | The picker is useful for choosing an existing checkout. Adding three editable fields would put setup behind a browsing step and require another entry point before any checkout exists. |

The dialog uses the app’s existing surface, field and button styles. The empty-state entry and palette command keep the review toolbar focused on the active checkout. The Playwright walkthrough captures both entry paths at 640 × 480, in light and dark themes.

## Destination and credentials

- Suggest a folder name from a clear URL segment, with a trailing `.git` removed. Keep an edited name when the URL changes. The parent folder starts blank on first use and defaults to the last successful choice thereafter.
- Allow HTTPS, SSH (including Git’s `user@host:path` syntax), and local `file:///` URLs. Git uses its configured credential helper or SSH setup with terminal prompts disabled. The form rejects URLs with embedded passwords, HTTPS user information, or query strings. The app saves the last parent folder and reports classified errors. [Git clone documentation](https://git-scm.com/docs/git-clone)
- The full destination must fit Git for Windows’ process working directory limit. The fresh checkout enables Git’s long-path support in its local configuration so Git can read files and objects beneath that directory. If Git hits a path length limit, the form points back to the parent folder and editable name.

## Progress and recovery

- **Clone** starts Git. The workspace remains available while the notice reports the destination and the current phase. The 15-minute operation limit uses the existing Windows Git job runner to stop the process tree.
- Git downloads into a temporary sibling folder and Windows moves the finished checkout into place only if the final name is still free. Automatic discovery skips temporary clone folders. An unsuccessful attempt can leave files under `.getcontext-clone-…` in the chosen parent. The notice gives the exact location and distinguishes an incomplete result from a fully downloaded checkout that could not be moved. If the app is closed during the operation, check the chosen parent for that folder before retrying. The setup form offers Cancel before submission. [Windows MoveFileW documentation](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefilew)
- The finished checkout gets its own catalog entry and live watch. Registration covers the checkout itself. A containing discovery root can report the same repository, which is merged by its canonical Git directory.
- The checkout opens automatically when review is still where the operation began. If the user has switched, **Open repository** lets them decide when to leave their current review. **Edit and retry** restores the form with the inputs and any field error.
