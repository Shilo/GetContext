<h1 align="center">
  <a href="https://shilo.github.io/GetContext/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="public/brand/stacked.svg">
      <img src="public/brand/stacked-light.svg" width="512" alt="GetContext() // Git client for AI-assisted development.">
    </picture>
  </a>
</h1>

**Know what your AI agents changed.** A desktop Git client for AI-assisted development: review changes across repos, turn review notes into AI prompts, commit with AI in one click, and clean up stale branches and worktrees.

**[Get started](#get-started)** · [Website](https://shilo.github.io/GetContext/) · [Live demo](https://shilo.github.io/GetContext/demo/) · [Download](https://github.com/Shilo/GetContext/releases/latest) · [Brand assets](docs/brand.md)

## Get started

Add a parent folder to discover repositories and their linked worktrees in this free, open-source Git client for Windows. Each review stays in one folder, even when several coding tools are working at once.

Choose **Clone repository** from the empty workspace or **Ctrl+K** to download a Git repository. Paste its URL, choose a parent folder, and confirm the new folder’s name. The clone appears in your workspace when it’s ready.

## Pick up where an agent left off

1. In **Recent work**, choose **To review** for folders with changes you have not reviewed from the last three days. Choose **Uncommitted** for local edits of any age, including files you already reviewed. The two counts are folders. The number beside a folder counts files in the selected filter. Hover for the last activity, tool and both counts. When either list exceeds eight folders, filter by project, path or tool. Press Enter to open a unique match or focus the first of several matches. Escape clears the filter.
2. Open a row to read local edits followed by commits. The sidebar lists the open folder's changed files, what is left and where you are. Click the active **Review ▾** tab to find a path or show only files **Not reviewed**. With the tab focused, press **Enter** or **↓**. **N** opens the next file to review without marking anything. Click "12 unchanged lines" to see the code around a change. **J** and **K** step between files. Apply the refresh cue when ready to see incoming edits.
3. Click or tap a line to write a note. With the diff focused, use the arrow keys and press **Enter**. Switch projects and return to the same file and draft while the app stays open. **Add note** saves it locally. **Notes to share** keeps feedback reachable even after the last file is reviewed. Preview the prompt, copy it and paste it into the right conversation. If the coding tool fails to open, the notes stay available.
4. **Reviewed** records the file version and folds its diff. Just reading leaves the mark alone. To mark a whole folder, point at it in **To review** and click its checkbox. **Reviewed all** does the same for the whole list, and **Undo** brings it back. **Ctrl+Shift+J** opens the next recent folder with work to review, skipping folders still changing. Click the repository and branch or press **Ctrl+P** to search all folders by repository, branch, tool or path. Choosing one opens its folder. The branch menu beside it switches branches.

With the sidebar hidden, a review of more than eight files opens as a file list. Open **Review ▾** and choose **Revisit** to jump to a file changed since you reviewed it, or **Unfold files to review** to read continuously. **Partial results** means some folders could not be checked. Use **Retry** before relying on the counts.

[See the workflow in dark and light themes](docs/design/QUIETER-SCREENS.md) · [Review and commit controls](docs/design/REVIEW-ACTIONS.md) · [Research and decisions](docs/research/17-review-actions.md)

## Commit only what you intend

- For a single stray file among several edits, open the arrow beside **Commit all** and select **Choose which files to commit**. Start with nothing checked. For more than eight paths, search by name. Filtering keeps any earlier selections. Check the folder, branch and preview, generate a message or type your own, then confirm the count.
- **Commit 1 file** or **Commit all N files** drafts and commits locally when the configured writer is available. Otherwise the message form opens. **Check versions** opens the form when a path has both staged and working edits. Staged is the default. Choosing Working file compares the version on disk directly with HEAD.
- After a recent save, **Skip wait** reveals commit options without writing. A new save, switching folders or completing a commit resets it.

**Settings → AI** controls the writer and reviewer. Open **Ask** beside the reviewer’s name to choose a review or guided reading order. The first use of a route explains what data goes where and who pays. The reviewer can read other files in the folder. No model runs just because you open a project.

## Accept, reject or send back

- **Branches:** click the branch name to switch, create, check out a remote branch, rename, delete or merge. Local changes come along. A branch that is open in another folder opens that folder.
- **Accept:** open a pull request, or merge the branch into its base here, with its commits kept or as one. The app predicts conflicts before it starts.
- **Reject:** right-click a file to discard its changes. Your version goes to the Recycle Bin and **Undo** brings it back. Undo the last commit until it is pushed, or revert any commit from **History**.
- **Later:** **Set changes aside** keeps unfinished work with its branch (Git calls this a stash).
- **Conflicts:** pick a side per file, open the file in your editor, or copy one prompt for your agent. Then continue or abort, whoever started the merge or rebase.
- **History:** search by text, author or commit ID, follow one file, copy an ID or view a commit on GitHub.
- **New project:** create a repository in a folder that has none, and publish it to GitHub with GitHub CLI.

Partial-file commits, rebasing by hand, tags and a merge editor are left out on purpose. Ask your agent or use a terminal for those.

## Free up space

Click **Cleanup** at the bottom of the sidebar or above Settings on the narrow rail. You can also use **Settings → Free up space** or press **Ctrl+K** and search for “cleanup”. The read-only scan covers your project folders, registered worktrees and common agent locations. **Scan locations** lets you add a parent folder or look for local Codex thread IDs for this visit. The app never reads chat text.

Expand a result to check the path, evidence and likely tool. Select individual items or all matches in a group, then review the entire selection before confirming. The app can compress eligible ignored build files on NTFS, permanently remove verified ordinary linked checkouts while keeping their branches, and delete unused merged local branches. **Cleanup history** can recreate a branch at its saved commit while that commit remains on the primary branch. It cannot recover the old reflog.

Check any paused sessions first. Recognized agent worktrees, unmatched folders and whole repositories stay protected from removal. [See how it works and what to check after an interruption](docs/design/CLEANUP.md).

## Other tools

- **History** shows commits and their patches. **Browse repo** shows files from a chosen revision, with text and image previews. Use arrow keys to move through a list, then Enter to open the selection. **R** applies a pending refresh in all three views.
- **Ctrl+\\** toggles the sidebar. The rail reopens Recent work with the same filter.
- **Open in** opens the selected folder in Explorer, a terminal, or a supported editor. Copy as prompt includes the folder, file, and selected lines for pasting into an agent session.

Choose **Commands** in the folder switcher or press **Ctrl+K** for Fetch and other actions. Settings has light, dark, and system themes, and a colorblind palette of teal and orange. The three window buttons share the toolbar. **Use Windows title bar** restores the system caption.

## Run on Windows

You need Windows 11 and Git for Windows 2.47 or later. Download the installer from the [latest release](https://github.com/Shilo/GetContext/releases/latest) and run it. It is not code signed yet, so if Windows says it protected your PC, choose **More info**, then **Run anyway**.

To build from source, install Node.js 24 or later, Rust with the MSVC toolchain, and the Visual Studio C++ build tools and Windows SDK.

```powershell
npm ci
npm run tauri dev
```

Build a local installer with `npm run tauri build -- --bundles nsis`. Cargo puts the bundle under `src-tauri/target/release/bundle/nsis`.

See [current design and screenshots](docs/design/PARALLEL-REVIEW.md) and [Windows verification and release gates](docs/STATUS.md).

## Verify changes

```powershell
npm run check
npm test
npm run test:e2e
cargo test --locked --manifest-path crates/getcontext-core/Cargo.toml
node tests/e2e/native.mjs --review
node tests/e2e/native.mjs --ui
```

The native acceptance test creates its own Git repositories, remotes, worktrees, and WebView2 profile. [Fixture guide](tests/fixtures/README.md) · [Windows acceptance guide](tests/e2e/README.md)

## License

[MIT](LICENSE) · [Terms & privacy](https://github.com/Shilo/Shilo/blob/main/TERMS.md) · Third-party notices for the [interface and website](site/THIRD-PARTY-NOTICES.txt) and the [Rust crates](src-tauri/THIRD-PARTY-NOTICES-RUST.txt)

GetContext is an independent project. It is not affiliated with or endorsed by the Git project, GitHub, Anthropic or OpenAI.
