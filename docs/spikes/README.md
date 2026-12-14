# Spikes

These are the throwaway scripts behind the measured numbers in the research docs. They were run once on 2026-11-30 (Windows 11, Git 2.56, Node 25) and kept here so the numbers can be reproduced. Raw outputs that list private repo names were left out on purpose. The aggregate results are in the docs listed below.

| Folder | What it measures | Results in |
|---|---|---|
| `git-engine/` | Repo discovery under a root folder (`discover.mjs`, `nested.mjs`), git process spawn cost (`spawn.mjs`), and `status` / `log` timing across all repos (`spike.mjs`) | [research/04 §6](../research/04-git-engine-and-architecture.md) |
| `ai-workflow/` | `scan.sh`: AI-trailer share, worktree inventory, branch naming, dirty counts | [research/02 §2](../research/02-ai-workflow.md) |
| `bundle-size/` | Production bundle sizes for Svelte 5 plus diff and highlighting candidates (CodeMirror 6, Shiki, Monaco, @pierre/diffs…). Run `npm install`, then `node build.mjs`. `results.json` holds the measured output. | [research/03 §5](../research/03-app-shell-and-frontend.md) |
| `cleanup/` | Disk held by agent worktrees, safety tiers, stale branches and scan timing (`scan.mjs`, `summarize.mjs`, `homes.mjs`). Has its own [README](cleanup/README.md). | [research/08](../research/08-cleanup-disk-spike-results.md) |
| `tauri/` | Windows private working set, WebView2 startup and NSIS size | [Shell baseline](tauri/README.md) |
| `live-git/` | Streaming, 230-checkout watcher load, concurrent status and commits, and Git-normalized blob identity | [Live Git spikes](live-git/README.md) |
| `diff-viewer/` | Unified diff fidelity, search, selection, scroll and asset sizes | [Viewer bake-off](diff-viewer/README.md) |
| `ai-commit/` | Synthetic commit-message generation, tool isolation and timing | [CLI spike](ai-commit/README.md) |
| `redesign/` | Checkout inventory and recency, session-title coverage, the Git mechanics behind continuous review, and the CLIs for AI-written pull requests and review. Has its own [README](redesign/README.md). | [research/10 §6](../research/10-redesign-research.md) |
| `web-snapshot/` | Whether the real interface can show a real review in a browser from a snapshot the user's own Git writes. Has its own [README](web-snapshot/README.md). Snapshots stay in an ignored `out/` folder. | [research/18 §12.3](../research/18-web-version.md#123-the-route-that-gets-closest-git-is-the-helper) |
| `cleanup/fixture.ps1` | Junction, held file, ignored data, partial removal, squash and sizing on NTFS | [Windows safety spike](cleanup/WINDOWS-SAFETY.md) |

**Safety:** the original research scripts perform read-only Git queries. New Phase 0 scripts that exercise writes or deletion create fresh temporary fixture repositories and keep their experiments inside those fixtures. The individual docs describe paths and behavior.
