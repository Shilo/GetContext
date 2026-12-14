<h1 align="center">
  <a href="https://shilo.github.io/GetContext/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="public/brand/stacked.svg">
      <img src="public/brand/stacked-light.svg" width="512" alt="GetContext() // Git client for AI-assisted development.">
    </picture>
  </a>
</h1>

**[Get started](#get-started)** · [Website](https://shilo.github.io/GetContext/) · [Live demo](https://shilo.github.io/GetContext/demo/) · [Install](#install) · [Brand assets](docs/brand.md)

Git client for AI-assisted development. Review changes across repos, convert review notes into AI prompts, commit with AI in one click, and clean up stale branches and worktrees.

## Get started

Add a parent folder to discover repositories and their linked worktrees in this free, open-source Git client for Windows, macOS and Linux. Each review stays in one checkout, even when several coding tools are working at once.

On macOS, press **⌘** wherever this page says **Ctrl**.

Choose **Clone repository** from the empty workspace or **Ctrl+K** to download a Git repository. Paste its URL, choose a parent folder, and confirm the new checkout’s name. The clone appears in your workspace when it’s ready.

## Pick up where an agent left off

1. In **Recent work**, choose **To review** for folders with unread changes from the last three days. Choose **Uncommitted** for local edits of any age, including files you already reviewed. The two counts are folders. The number beside a folder counts files in the selected filter. Hover for the last activity, tool and both counts. When either list exceeds eight folders, filter by project, path or tool. Press Enter to open a unique match or focus the first of several matches. Escape clears the filter.
2. Open a row to read local edits followed by commits. Click the active **Review ▾** tab to find a path, see progress or show **Unread only**. With the tab focused, press **Enter** or **↓**. **N** opens the next unread file without marking anything. **J** and **K** step between files. Apply the refresh cue when ready to see incoming edits.
3. Click or tap a line to write a note. With the diff focused, use the arrow keys and press **Enter**. Switch projects and return to the same file and draft while the app stays open. **Add note** saves it locally. **Notes to share** keeps feedback reachable even after the last file is reviewed. Preview the prompt, copy it and paste it into the right conversation. If the coding tool fails to open, the notes stay available.
4. **Mark reviewed** records the file version and folds its diff. Just reading leaves the mark alone. **Ctrl+Shift+J** opens the next recent folder with unread work, skipping folders still changing. Click the repository and branch or press **Ctrl+P** to search all checkouts by repository, branch, tool or path. Choosing one opens its existing folder and leaves Git branches alone.

A large review opens as a file list when more than eight files are unread. Open **Review ▾** and choose **Revisit** to jump to a file changed since you read it, or **Expand unread diffs** to read continuously. **Partial results** means some folders could not be checked. Use **Retry** before relying on the counts.

[See the workflow in dark and light themes](docs/design/QUIETER-SCREENS.md) · [Review and commit controls](docs/design/REVIEW-ACTIONS.md) · [Research and decisions](docs/research/17-review-actions.md)

## Commit only what you intend

- For a single stray file among several edits, open the arrow beside **Commit all** and select **Choose which files to commit**. Start with nothing checked. For more than eight paths, search by name. Filtering keeps any earlier selections. Check the folder, branch and preview, generate a message or type your own, then confirm the count.
- **Commit 1 file** or **Commit all N files** drafts and commits locally when the configured writer is available. Otherwise the message form opens. **Check versions** opens the form when a path has both staged and working edits. Staged is the default. Choosing Working file compares the version on disk directly with HEAD.
- After a recent save, **Skip wait** reveals commit options without writing. A new save, switching checkouts or completing a commit resets it.

**Settings → AI** controls the writer and reviewer. Open **Ask** beside the reviewer’s name to choose a review or guided reading order. The first use of a route explains what data goes where and who pays. The reviewer can read other files in the checkout. No model runs just because you open a project.

## Free up space

Click **Cleanup** at the bottom of the sidebar or above Settings on the narrow rail. You can also use **Settings → Free up space** or press **Ctrl+K** and search for “cleanup”. The read-only scan covers your project folders, registered worktrees and common agent locations. **Scan locations** lets you add a parent folder or look for local Codex thread IDs for this visit. The app never reads chat text.

Expand a result to check the path, evidence and likely tool. Select individual items or all matches in a group, then review the entire selection before confirming. The app can delete unused merged local branches. On Windows it can also compress eligible ignored build files on NTFS and permanently remove verified ordinary linked checkouts while keeping their branches; macOS and Linux show these as not available yet. **Cleanup history** can recreate a branch at its saved commit while that commit remains on the primary branch. It cannot recover the old reflog.

Check any paused sessions first. Recognized agent worktrees, unmatched folders and whole repositories stay protected from removal. [See how it works and what to check after an interruption](docs/design/CLEANUP.md).

## Other tools

- **History** shows commits and their patches. **Browse repo** shows files from a chosen revision, with text and image previews. Use arrow keys to move through a list, then Enter to open the selection. **R** applies a pending refresh in all three views.
- **Ctrl+\\** toggles the sidebar. The rail reopens Recent work with the same filter.
- **Open in** opens the selected checkout in File Explorer, Finder or your file manager, a terminal, or a supported editor. Copy as prompt includes the checkout, file, and selected lines for pasting into an agent session.

Choose **Commands** in the checkout switcher or press **Ctrl+K** for Fetch and other actions. Settings has light, dark, and system themes, and a colorblind diff palette. On Windows the three window buttons share the checkout toolbar, and **Use Windows title bar** restores the system caption. macOS keeps its own window buttons above the sidebar. Linux starts with the system title bar; turn off **Use system title bar** to use the integrated one.

## Install

Download the file for your system from [Releases](https://github.com/Shilo/GetContext/releases). Every system needs Git 2.37 or later.

- **Windows 11**: run `GetContext_<version>_x64-setup.exe`. It installs for your user and uses WebView2. Install [Git for Windows](https://git-scm.com/download/win).
- **macOS 13 or later**, Apple silicon or Intel: open `GetContext_<version>_universal.dmg` and drag GetContext to Applications. The app is not notarized yet, so the first time macOS blocks it: open it once, then choose **Open Anyway** in System Settings › Privacy & Security. Git comes with Apple's command line tools (`xcode-select --install`); a newer Homebrew `git` is used when present.
- **Linux** with WebKitGTK 4.1 (Ubuntu 22.04, Debian 12, Fedora 37 or later), x64 or arm64: install the `.deb` or `.rpm`, or run the `.AppImage`. Ubuntu 22.04 ships Git 2.34, so add the [Git PPA](https://launchpad.net/~git-core/+archive/ubuntu/ppa) first. API keys are kept in a Secret Service keyring such as GNOME Keyring or KWallet.

## Build from source

Install Node.js 24 or later and Rust, plus:

- **Windows**: the MSVC toolchain, and the Visual Studio C++ build tools and Windows SDK.
- **macOS**: Apple's command line tools.
- **Linux** (Debian or Ubuntu): `sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev libssl-dev libxdo-dev`.

```powershell
npm ci
npm run tauri dev
```

`npm run tauri build` makes this system's installers under `src-tauri/target/release/bundle`: NSIS on Windows, an app and disk image on macOS, and deb, rpm and AppImage on Linux.

Releases are built by hand. On GitHub, run **Actions › Release › Run workflow**: each system builds its own installers, and they are gathered with their checksums into a draft release for the version in `src-tauri/tauri.conf.json`. Review the draft, then publish it. Every push and pull request runs CI on Windows, macOS and Linux.

See [current design and screenshots](docs/design/PARALLEL-REVIEW.md) and [verification and release gates](docs/STATUS.md).

## Verify changes

```powershell
npm run check
npm test
npm run test:e2e
cargo test --locked --manifest-path crates/getcontext-core/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml
node tests/e2e/native.mjs --review
node tests/e2e/native.mjs --ui
```

`npm run test:e2e` runs the interface in Edge, as the Windows app, and in WebKit, as the macOS and Linux apps. The native acceptance test creates its own Git repositories, remotes, worktrees, and WebView2 profile. [Fixture guide](tests/fixtures/README.md) · [Windows acceptance guide](tests/e2e/README.md)
