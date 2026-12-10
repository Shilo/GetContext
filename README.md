# Intuitive Git Client

A Windows desktop client for reviewing Git changes across repositories and agent worktrees. Add a parent folder to discover repositories and linked checkouts. **Recent work** lists every folder with files to review, grouped by repository. The repository name in the header opens the same list, with a search of every checkout by repository, branch, or path.

Choose **Clone repository** from the empty workspace or **Ctrl+K** to download a Git repository. Paste its URL, choose a parent folder, and confirm the new checkout’s name. The clone appears in your workspace when it’s ready.

## Review changes

- **Changes** shows live local edits in a unified diff. Apply the refresh cue when you’re ready to see incoming changes.
- **History** shows commits and their patches. **Files** browses a chosen revision, with text and image previews.
- **Recent work** lists the checkouts with unreviewed files that changed in the last 3 days. A row shows the agent tool’s letter, the branch, when it last changed, and the files to review and uncommitted. Older uncommitted work and the other repositories wait in two folded lines. Hide the sidebar with **Ctrl+\\**; it opens as you left it.
- **Open in** opens the selected checkout in Explorer, a terminal, or a supported editor. Copy as prompt includes the checkout, file, and selected lines for pasting into an agent session.
- **Free up space** inventories known worktrees and build folders. It reports measured file lengths and reasons a folder needs review.

Use **Ctrl+K** to find commands. Settings has light, dark, and system themes, a colorblind diff palette, and control over automatic viewed marks. The three window buttons share the checkout toolbar. **Use Windows title bar** restores the system caption.

## Run on Windows

Use Windows 11 with WebView2 and Git for Windows 2.37 or later. To build from source, install Node.js 24 or later, Rust with the MSVC toolchain, and the Visual Studio C++ build tools and Windows SDK.

```powershell
npm ci
npm run tauri dev
```

Build a local NSIS installer with `npm run tauri build -- --bundles nsis`. Cargo puts the bundle under `src-tauri/target/release/bundle/nsis`.

This build uses manual commit messages and copy-path handoff for agent apps. Cleanup is an inventory. The project status lists the remaining Windows verification and release gates. [Project status](docs/STATUS.md)

## Verify changes

```powershell
npm run check
npm test
npm run test:e2e
cargo test --locked --manifest-path crates/igc-core/Cargo.toml
node tests/e2e/native.mjs --ui
```

The native acceptance test creates its own Git repositories, remotes, worktrees, and WebView2 profile. [Fixture guide](tests/fixtures/README.md) · [Windows acceptance guide](tests/e2e/README.md)
