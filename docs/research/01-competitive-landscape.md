# 01 - Competitive Landscape: Git clients in the AI-agent era

*Research date: 2026-11-30. Researcher 1 of 5 (competitive landscape).*

**How this was checked.** Live web search and page fetches, plus GitHub API queries (`gh api`) on 2026-11-30 for stars, licenses, latest releases and installer sizes. Each claim carries a source tag ([S#], listed at the end). Claims marked **(unverified)** come from memory or a single weak source. Idle-RAM figures were **not measured**: no trustworthy 2026 benchmarks turned up, so footprint is given as installer size (measured from release assets where possible) plus the runtime class (Electron, JVM, .NET, native, Tauri).

---

## 1. TL;DR

1. **Repo auto-discovery from folders is not new.** Fork (Repository Manager with rescan of several "source code directories", with an option to keep folder structure), Tower ("Search Local Hard Drive", batch add), Sourcetree for Mac ("Scan Directory"), SourceGit (scan default or custom clone dir, per workspace) and GitKraken (Local Workspace with "Sync with local directory") all have a version of it. VS Code and Zed auto-detect nested repos inside an opened folder. **What nobody ships** is *continuous, progressive* discovery: watch several roots, stream repos in as they're found, keep the list live as repos appear or vanish, and show a cross-repo "what changed" dashboard. GitHub Desktop still can't scan a folder (issue #1574 is open) [S5][S6][S7][S8][S9][S10][S11].
2. **The agent-era space is crowded, but by orchestrators, not reviewers.** GitKraken 12.x (Agents view: worktree cards, live agent status, inline permission approvals), GitHub Desktop 3.6 and 3.7 (worktrees, Copilot SDK, "open in Copilot app"), the GitHub Copilot app (GA June 2026), Claude Code desktop (redesigned April 2026 for parallel sessions with inline diff comments), Codex app, Conductor, Emdash, Superset/Paradev, Vibe Kanban and VS Code's Agents window **all launch and run agents**. Each has a diff review pane, but it is scoped to *its own* sessions [S1][S2][S3][S12][S13][S14][S15][S16][S17].
3. **GitButler is the closest "philosophical" competitor, but it isn't this product.** It is Tauri + Svelte + Rust (the proposed stack), ships fast (0.23.5 on 2026-11-20), and has deep agent hooks (Claude Code hooks giving one branch per session and one commit per chat round, `but` CLI skills, `but agent setup`, worktree management). But it's **single-project-centric**, built around a novel branching model that users find "unsettling", Fair Source licensed, and now *also* moving toward running agents (terminals per checkout, "New terminal with claude/codex") [S18][S19][S20][S21][S22].
4. **The wedge: "the reviewer's inbox across all my repos."** It's lightweight, read-mostly, and agent-agnostic (it doesn't launch agents). It answers "what did the agents change, across every repo and worktree under these folders, since I last looked?" and makes reading per-commit diffs fast. Nobody owns that: orchestrators are per-session, and classic GUIs are per-repo.

---

## 2. Product-by-product notes

### 2.1 Classic and commercial GUIs

**GitKraken Desktop** (Win/Mac/Linux; Electron; proprietary freemium)
- *Price:* Community is free (local repos and public remotes only). Pro, Advanced, Business and Enterprise are per-seat subscriptions. Agent Sessions View and Worktrees are "Public Repos Only" on the free tier, so private repos need Pro [S23].
- *Agents (2026):* 12.0 (2026-04-14) added the Agent Sessions view. Each agent session runs in its own worktree and branch, shown as cards with change counts, ahead/behind and live status (Running/Thinking/Waiting). It integrates Claude Code, Codex CLI, Copilot CLI, Cursor CLI, Gemini CLI and OpenCode, and approves permission requests ("Allow once / Deny") on the card. 12.4 added a single graph across worktrees and agent sessions, plus cleanup of worktree, branch and upstream after the PR merges [S1][S2][S24][S25]. Kepler is a separate multi-repo agent-coordination product [S24].
- *Multi-repo / discovery:* Tabs plus Workspaces. A Local Workspace can take "a directory of repositories", and **"Sync with local directory" automatically adds all repositories in a selected folder** (recursion and live pickup are not documented) [S10].
- *Diff/history:* Best-known commit graph in the category. Diff viewer is decent but secondary.
- *Love/hate:* People love the graph and polish. They dislike the weight, the account/login requirement, and the subscription gate for private repos (long-running community sentiment; **unverified for 2026 specifics**).

**GitHub Desktop** (Win/Mac; Electron; MIT; free)
- *Footprint:* The 3.7.1 Windows installer is **275 MB** (`GitHubDesktopSetup-x64.exe`, measured via GitHub API) [S26]. That's a strong signal of how heavy Electron plus the bundled Copilot pieces have become.
- *2026:* 3.5.5 added a hook-bypass option. 3.6 (2026-06-26) added a Current Worktree menu, Copilot SDK, model picker, BYOK, AGENTS.md-aware commit messages, and AI merge-conflict resolution. 3.7 (Nov 2026) added multiple accounts per host, "Open in GitHub Copilot app", and auto-push after commit [S12][S26][S27].
- *Multi-repo / discovery:* A flat repository list with an uncommitted-changes indicator. There's **no folder scan** (issue #1574 is open; the workaround is to drag many folders in) and no user-defined groups (#6460). The fork "GitHub Desktop Plus" adds groups [S11].
- *Diff/history:* Very approachable changes list and diff, and a simple history list. **There's no commit graph and no file browser at a revision**, and stacked PRs aren't supported [S28].
- *Love/hate:* People love its simplicity. They hate the missing graph, weak multi-repo handling and GitHub-centrism.

**Fork** (Win/Mac; native WPF on Windows, AppKit on Mac; $59.99 per platform, free evaluation) [S29]
- *Very active:* Windows 2.19 to 2.24 shipped in 2026. 2.22 added vertical tabs; 2.21 to 2.24 brought per-worktree settings, checkout-as-worktree and faster worktree removal [S7].
- *Multi-repo / discovery:* **Repository Manager** (since 2018), which rescans configured source-code directories. Since 2.15 (Dec 2025) it supports *multiple* source code directories, with an option to keep folder structure on rescan [S7].
- *AI:* 2.14 and 2.15 added **Claude Code integration for branch reviews** and commit messages [S7].
- *Diff/history:* Fast graph, a browsable file tree at any commit, file and line history, image diff, and token-level inline highlighting (2.20) [S7][S29].
- *Love/hate:* Users consistently call it "fast" and "the best value". Fork has no Linux build.

**Sublime Merge** (Win/Mac/Linux; custom native C++ UI; ~US$99 licence with unlimited evaluation; **price unverified**, since the buy page 404'd)
- Shares Sublime Text's engine, so it's extremely fast. It has a superb side-by-side diff with word-level highlights, plus search over history. It's single repo per tab, with no folder discovery and no AI features found. Its 2026 builds were mostly maintenance [S30].

**Tower** (Mac/Win; native AppKit on Mac, .NET on Windows; Basic $69/yr, Pro $129/yr, Enterprise $149/yr) [S31]
- *Discovery:* Repositories manager with **"Search Local Hard Drive…" / batch add**, which scans disk and lets you tick repos to add [S8].
- *AI:* Tower 16 for Mac (stable May 2026) adds AI commits, using **Claude Code or Codex as the provider**. Version numbering across Mac and Windows is confusing (Mac 17.x/18 vs Windows 13 to 15 in 2026 reports) [S32].
- *Strengths:* Polish, undo, Graphite/stacked-branch support (Tower 13).

**Sourcetree** (Win/Mac; free; Atlassian)
- Effectively in maintenance. The 3.4.x Windows line got a 2026-03 release, and there's version confusion with 4.2.x [S33]. **Mac has "Scan Directory"**, which flattens folder structure. Windows users report it's missing [S9]. It's heavy and slow by reputation, and has no AI features.

**SmartGit** (Win/Mac/Linux; JVM/SWT; from $5/user/month or perpetual; free Hobby, Education and OSS licences) [S34]
- Has a Repositories view with nested groups and multi-open. **No folder scan was found in the docs** [S35]. It's powerful but dense.

**Git Extensions** (Windows; .NET WinForms; GPL)
- Actively maintained: v7.2.1, Aug 2026. The MSI is ~25 MB [S26]. It's power-user oriented and dated-looking, with no AI features.

### 2.2 Open-source and lightweight GUIs

**GitButler** (Win/Mac/Linux; **Tauri + Svelte/TypeScript + Rust**; Fair Source licence that converts to MIT after 2 years; ~22k stars) [S18][S26]
- *Architecture:* A Rust core in `crates/`, using gitoxide (gix) with git2/libgit2 as complementary layers (gix is the strategic direction; **secondary source**). Around that core sit a Tauri shell, a Svelte UI, the `but` CLI (the same engine, Clap-based), `but-server` (Axum HTTP/WebSocket), and a napi-rs Node SDK [S36]. An experimental Electron/React "lite" app has been seen on a branch [S37]. 0.23.1 (Oct 2026) says "A new native version of the app is now available under 'experimental'"; **what "native" means here is unverified**.
- *Model:* "Virtual/parallel branches": several branches applied at once in **one working directory**, with hunks assigned to lanes. Stacked branches that restack automatically. An undo timeline (oplog). First-class conflicts. Forge integration for stacked PRs (0.22) [S18][S19].
- *2026 trajectory:* 0.19 (Feb) shipped the `but` CLI plus `but skill install` for coding agents. **0.23.0 (2026-10-27) is a big pivot toward normality.** It works in any Git repo without the special `gitbutler/workspace` ref, supports *linked git worktrees* (including other apps' worktrees) with `but worktree` new/archive/restore/recycle, and supports local target branches. 0.23.2 to 0.23.5 added `but agent setup` (incl. Amp), integrated terminals per checkout with agent status indicators, "New terminal with…" (`claude`/`codex`), a Graph tab with commit diff, split panes, and Flathub [S20].
- *Agent integration:* Claude Code **hooks**. A pre-edit hook reports the session ID, and GitButler assigns that session's edits to its own branch. At chat end it auto-commits with the prompt stored, then an optional AI rewrite of the message. The result is **one branch per session and one commit per chat round, in one working directory** [S19][S21]. There's also an Agents tab (0.16, Sept 2025) wrapping the Claude Code SDK [S22]. Butler Review (patch-based, per-commit review with interdiffs) was **paused** to focus on the client [S38].
- *Multi-repo / discovery:* One project per window. **No folder discovery or cross-repo dashboard is documented**. 0.23.3 fixed "repositories beneath a previously registered project" [S20].
- *Love/hate:* People love drag-and-drop hunk-to-branch, the undo timeline, and commit composition. They dislike that virtual branches feel "weird/unsettling" (Chris Coyier bailed), that it gets complex with long PR cycles (Thoughtworks Radar), and HN concerns about hooks being installed and auto-commits capturing secrets (**weak source**) [S39][S40][S41].

**SourceGit** (Win/Mac/Linux; **.NET + Avalonia**; MIT; ~6.6k stars; v2026.25 released 2026-11-30) [S26][S42]
- *Footprint:* Release archives are **~22-28 MB** (measured: deb 25 MB, AppImage 23.4 MB, macOS zip 26-28 MB). It is not Electron [S26][S43].
- *Multi-repo:* The welcome page is a repository tree with groups. **Workspaces** are named sets of open repo tabs you switch between. The toolbar has **"scan repositories" under the default clone dir**, per-workspace clone dirs (2025.24), and custom-directory scan (2025.33) [S6][S44].
- *Other:* AI commit messages via OpenAI-compatible APIs, worktrees, LFS, a good graph, blame and file history. It's the closest thing to "lightweight multi-repo GUI" today.

**Gitnuro** (Win/Mac/Linux; Kotlin + Compose Desktop; GPL-3.0) is active (2.1.0, Nov 2026). Its installer is **133 MB** because it bundles a JVM [S26]. It's clean and single-repo.

**Gittyup** (Win/Mac/Linux; C++/Qt; MIT). Its latest release is v2.0.0 (Nov 2025), with commits through Nov 2026. It's small (Flatpak 17.8 MB) [S26]. It's the GitAhead successor, with a good diff UX.

**Ungit** (Node web UI; MIT). Its latest release is v1.5.30 (Mar 2026) [S26]. It's a browser-based graph UI that's low-maintenance but alive.

**Lazygit** (TUI; Go; MIT; ~84k stars; v0.66.3, Nov 2026) and **gitui** (TUI; Rust; MIT; v0.28.1, Mar 2026) [S26][S45]. Lazygit is the most-loved Git UI by star count, and its 2026 work centred on worktrees. Both are single-repo. Their keyboard-first staging and commit UX is the benchmark.

### 2.3 Editors

**VS Code SCM + GitLens.** VS Code **auto-detects repos in subfolders** (`git.autoRepositoryDetection`, `git.repositoryScanMaxDepth`, default depth 1) and shows them all in Source Control [S46]. The 2026 **Agents window** runs agent sessions across several repos, each optionally in a worktree. Its Changes panel has scopes (Branch, Uncommitted, Session, Last Turn), a multi-file diff, and inline comments that go back to the agent [S16]. GitLens adds Commit Graph, Launchpad, and workspaces where picking a parent folder detects the repos in it [S10]. The user says the whole thing feels heavy.

**Zed git panel.** Native Rust (GPUI). It has a Git Panel, a Project Diff multibuffer, a Git Graph (stable 0.231), and multi-root projects with all repos active [S47]. Its agent panel's "review changes" multibuffer is the best-feeling inline agent-diff review in an editor (**memory, not re-verified for 2026**).

**JetBrains.** Mature multi-VCS-root support. IntelliJ 2026.1 added first-class worktrees for parallel AI-agent tasks. JetBrains Air supervises multiple agents, and Junie links edited files to the diff viewer [S48]. It's heavy (JVM IDE).

### 2.4 Jujutsu (jj) and its GUIs

- **jj** (Rust; Apache-2.0; ~32.7k stars; v0.47.1, Nov 2026) [S26]. Its working-copy-as-commit and operation log ideas fit agent workflows well (every agent edit is automatically a commit and is undoable).
- **GG** (`gulbanana/gg`; **Tauri**; Apache-2.0; v0.46.0, Oct 2026). Its **Windows installer is 8.2 MB** (measured), a strong data point for Tauri footprint [S26][S49].
- **JayJay** (Rust jj-lib + SwiftUI; macOS-only; created Mar 2026) has interdiff and conflict resolution [S49]. **jjui** (TUI; Go) is very active [S26].

### 2.5 AI-era tools: agent managers, review tools, platform features

| Tool | What it is | Review UX | Multi-repo | Notes |
|---|---|---|---|---|
| **GitHub Copilot app** | Desktop "agent-native" app; each session in its own worktree; local and cloud sandboxes; "canvases" | PR lifecycle, canvases | "My work" view across all connected repos | Shown at Build 2026; GA 2026-06-17 (Win/Mac/Linux); docs still say preview, so status is conflicting [S13] |
| **GitHub Agent HQ / Mission Control** | Web/VS Code/CLI dashboard to assign and steer agents (Copilot plus 3rd-party: Anthropic, OpenAI, Google, xAI) | Jump to agent PRs; code-review agent pre-screens | Cross-repo | Announced Universe 2025 [S50] |
| **GitHub stacked PRs (`gh stack`)** | Native stacked PRs; public/private preview 2026 | GitHub UI | Same repo only | Not supported in GitHub Desktop [S28] |
| **Claude Code desktop** | Redesigned 2026-04-14 for parallel sessions; auto-worktree per session | **+N −M indicator, file-by-file diff, line comments the agent acts on**, `/code-review` | Sessions across projects | [S14] |
| **OpenAI Codex app** | Desktop threads, local or worktree, automations in background worktrees | Review pane: uncommitted / all branch changes / **last turn**; inline comments; stage or revert hunks | Per project | [S15] |
| **Conductor** | Mac (Apple Silicon) app running Claude Code/Codex in parallel worktrees | Per-workspace diff, checks, PR, archive | Per repo | Proprietary; Windows waitlist [S3] |
| **Emdash** (YC W26) | OSS (Apache-2.0) Electron, 25+ agents, worktree per task | Review state per task | Yes | 183 MB Windows installer (measured) [S17][S26] |
| **Superset → Paradev**, **Vibe Kanban**, **Crystal/Nimbalyst**, **Orca**, **Pane**, **cmux** | Orchestrators and kanbans over worktrees | Basic diff | Varies | Vibe Kanban ~28.9k stars, very active [S17][S26] |
| **Fork / Tower / GitHub Desktop / SourceGit AI** | AI commit messages; Fork does Claude Code branch review | n/a | n/a | Commodity feature now [S7][S12][S32] |
| **Local diff-review tools**: Differ, diffui, difit, DiffHub, Plannotator, Codiff, revdiff, hunk | Read agent diffs locally, annotate lines, **pipe comments back to the agent** (MCP or clipboard) | Strong, GitHub-PR-like | Mostly single repo | Many are small, new projects [S51] |
| **Graphite (acquired by Cursor, Dec 2025)** | Stacked PRs plus AI review on the web | PR inbox | Cross-repo (web) | [S52] |

---

## 3. Comparison matrix

Legend: Y = yes, P = partial, N = no, ? = not verified. "Discovery" = can find repos under a parent folder.

| Product | Platforms | Stack / runtime | Installer size (Win unless noted) | License / price | Multi-repo | Folder discovery | Diff/review UX | File browse at rev | Graph/history | AI / agent |
|---|---|---|---|---|---|---|---|---|---|---|
| GitKraken Desktop | W M L | Electron | ? (large) | Freemium; private repos paid | Tabs + Workspaces | **Y**: Local Workspace "Sync with local directory" | Good | Y | **Best-in-class graph** | **Agents view**, worktree cards, approvals, AI commits/conflicts |
| GitHub Desktop 3.7 | W M | Electron | **275 MB** | MIT, free | List only | **N** (#1574) | Simple, good | N | List only, no graph | Copilot commits, conflict AI, worktrees, BYOK |
| Fork 2.24 | W M | Native (WPF/AppKit) | ? (small) | $59.99 | Tabs (vertical) | **Y**: Repo Manager rescan of multiple dirs | Very good | Y | Very good | Claude Code branch review, AI commits |
| Sublime Merge | W M L | Native C++ | ? (small) | ~$99 (unverified) | Tabs | N | **Excellent** | Y | Good + search | None |
| Tower | M W | Native/.NET | ? | $69-149/yr | Repo manager | **Y**: "Search Local Hard Drive" batch add | Very good | Y | Good | AI commits via Claude Code/Codex |
| Sourcetree | W M | Native/.NET | ? | Free | Bookmarks | P: Mac only "Scan Directory" | OK | Y | OK | None |
| SmartGit | W M L | JVM | ? | From $5/mo; free hobby | Repo view + groups | N (not found) | Good | Y | Good | Some AI (unverified) |
| GitButler 0.23 | W M L | **Tauri + Svelte + Rust** | ? | Fair Source → MIT | 1 project/window | N | Good, hunk-centric | P | Graph tab (new) | **Deepest**: CC hooks, `but` CLI skills, agent terminals |
| SourceGit 2026.25 | W M L | .NET + Avalonia | **~23-28 MB** | MIT, free | Tree + groups + **Workspaces** | **Y**: scan clone dir / custom dir | Good | Y | Good | AI commit msgs (OpenAI-compatible) |
| Lazygit / gitui | TUI | Go / Rust | tiny | MIT | N | N | Good (keyboard) | P | Good | None native |
| VS Code + GitLens | W M L | Electron | ~100 MB+ (unverified) | Free / GitLens freemium | **Y** | **Y**: auto-detect subfolders (depth setting) | Good; **Agents window** scopes | Y | GitLens graph | Agents window, Copilot |
| Zed | M L W | Native Rust (GPUI) | small (unverified) | GPL/AGPL, free + paid AI | Y (multi-root) | Y (repos inside project) | Good multibuffer | Y | Git Graph | Agent panel review (unverified 2026) |
| JetBrains | W M L | JVM | large | Paid | Y (VCS roots) | Y (root detection) | Excellent | Y | Good | Junie, Air, worktrees |
| Git Extensions | W | .NET | 25 MB | GPL | P | N | OK | Y | Good | None |
| Gitnuro | W M L | Kotlin/JVM | 133 MB | GPL-3 | N | N | Good | Y | Good | None |
| Gittyup | W M L | C++/Qt | ~18-44 MB | MIT | P | N | Good | Y | Good | None |
| Ungit | Browser | Node | n/a | MIT | P | N | Basic | P | Visual | None |
| GG (jj) | W M L | **Tauri** | **8.2 MB** | Apache-2.0 | N | N | Good | P | jj DAG | None |
| Conductor / Emdash / Copilot app / Codex app / Claude desktop | Mostly M (some W L) | Electron mostly | Emdash 183 MB | Mixed | Sessions | N (you pick repos) | Per-session diff + comments to agent | P | N/weak | **Core purpose** |

---

## 4. Core features vs bloat for the AI-era reviewer

**Core (keep, and make excellent):**
1. **Cross-repo "changed since I last looked" inbox.** Repos, worktrees and branches with new commits or a dirty working tree, grouped by root folder, with unread state.
2. **Per-commit diff reading.** Fast side-by-side and unified views, word-level highlights, file list with +/- counts, keyboard j/k through files and commits, and "mark file viewed" (GitHub PR style).
3. **Range and scope diffs:** single commit, "since last review", branch vs base, uncommitted, and the agent's last turn (see the Codex and VS Code scopes).
4. **Worktree awareness.** Agents now create worktrees everywhere (Claude desktop, Codex, Copilot app, GitKraken, Conductor). A reviewer must see every worktree of a repo as first-class.
5. **History list plus a lightweight graph,** file history, blame, and a **file browser at any revision**.
6. **The basic write path:** stage hunk or line, commit, amend, push, pull/fetch, branch switch, discard. That's it.
7. **Progressive folder discovery** with watch roots, exclusions and depth.
8. **Quick-open to editor/terminal/agent:** "open in VS Code", "open terminal here", "copy diff with my comments to clipboard for the agent".

**Bloat (drop or defer):** launching and orchestrating agents (orchestrators already own this), in-app terminals, issue trackers/Launchpad, cloud workspaces, team insights, built-in merge-conflict editors beyond a basic one, git-flow, LFS management UI, submodule management UI, interactive rebase GUIs (defer), forge PR creation beyond "open in browser", AI commit-message generation (commodity; agents write their own commits), virtual branches.

---

## 5. Gaps and the wedge

**Gaps observed:**
- **No cross-repo review surface.** Classic GUIs are one-repo-per-tab. Orchestrators show only *their own* sessions; they can't see what Claude Code CLI did in repo A while Codex app worked in repo B. GitKraken's Agents view status icon "reflects only the open repository and its worktrees" [S2].
- **Discovery is a one-shot import, not a live index.** Every implementation found is a scan or rescan button or a manual sync (Fork, Tower, Sourcetree, SourceGit, GitKraken).
- **"What's new since I last reviewed?" doesn't exist locally.** GitHub has "viewed" checkboxes on PRs, but no local client tracks review state per commit.
- **Lightweight plus multi-repo plus good diff is rare.** SourceGit is the nearest at ~25 MB. Fork is fast but paid and has no Linux. GitHub Desktop is 275 MB with no graph.
- **Agent-agnostic review.** Every agent vendor's review pane is tied to its own agent.

**The wedge:** *"A fast, read-first review inbox for every repo under your project folders, whoever (human or agent) made the commits."* It's agent-agnostic, uses zero config (point at folders), runs live (it watches), and keeps review state (seen/unseen commits), with just enough write ops to stage, commit and push.

---

## 6. UX patterns worth stealing

| Pattern | Source | Why it fits |
|---|---|---|
| Repo/worktree **cards with change count, ahead/behind, status** | GitKraken Agents view [S2] | Glanceable cross-repo dashboard |
| **Diff scope switcher**: Uncommitted / Branch / Session / **Last turn** | Codex app review pane, VS Code Agents window [S15][S16] | Exactly the reviewer's questions |
| **Line comments that get sent back to the agent** (clipboard or MCP) | Claude Code desktop, Differ, diffui, DiffHub, Plannotator [S14][S51] | Closes the review → fix loop without launching agents |
| "+12 −1" **change indicator** that opens a file-by-file diff | Claude Code desktop [S14] | Minimal, scannable |
| **Repository Manager with multiple root dirs + "keep folder structure"** | Fork [S7] | Proven discovery UX; copy, then make it live |
| **Repo tree with groups + Workspaces** (named sets of repos) | SourceGit [S44] | Many projects at once |
| **Uncommitted-changes dot in the repo list** | GitHub Desktop 3.7 [S26] | Cheapest multi-repo signal |
| **Undo timeline / oplog** | GitButler, jj [S18] | Safety for hand-made commits |
| **Commit = one prompt round, prompt stored in commit** | GitButler CC hooks [S19] | Show the prompt next to the diff when the metadata exists |
| **Per-commit patch review with interdiff** | GitButler Butler Review (paused), JayJay [S38][S49] | Reviewing agent rewrites of the same commit |
| **Vertical tabs** for many open repos | Fork 2.22 [S7] | Scales past ~8 repos |
| **Token-level inline diff highlighting**, chunk navigation keys | Fork 2.20, Sublime Merge [S7] | Diff reading quality |
| **Keyboard-first panels** | Lazygit [S45] | Speed for power reviewers |
| Auto-cleanup prompt for merged worktrees | GitKraken 12.4, Claude desktop [S25][S14] | Agents leave worktree litter |

---

## 7. Challenging the vision

1. **"Repo auto-discovery is novel."** It isn't, as a feature: Fork, Tower, Sourcetree (Mac), SourceGit and GitKraken have it, and VS Code/Zed/JetBrains auto-detect inside a folder. What's still unclaimed is **progressive, continuous discovery** plus a **cross-repo change inbox**. Pitch it as "live index of everything under my folders", not "scan folder".
2. **"Is GitButler already this product?"** Mostly no. It shares the stack and the AI-native ambition, but it's single-project, built on an unusual branching model (users bounce off it), Fair Source, and is itself drifting toward orchestration (agent terminals, `but agent setup`). Its 0.23 move to "works in any repo" and worktree support narrows the gap, though. Expect GitButler to add multi-project views. **Risk:** If the wedge is only "Tauri+Svelte GitButler-lite", GitButler can absorb it. The defensible part is cross-repo review state.
3. **"The human mostly reviews diffs per commit."** Evidence from Claude desktop, Codex and VS Code shows review is increasingly **per session/turn, before commit** (uncommitted worktree changes), not per commit. GitButler even makes *commit = chat round*. The client must review uncommitted worktree state as well as commits, or it misses the moment of review.
4. **"Agents are external, so don't run them."** Agree: every vendor now ships its own orchestrator. But the "send comments back to the agent" loop is the most-loved review feature in 2026 tools. Support it cheaply (copy as prompt, or an optional MCP endpoint) without launching agents.
5. **Stack: Svelte + Vite + Tauri.** The evidence supports it. GG (Tauri) installs in 8.2 MB vs GitHub Desktop's 275 MB and Emdash's 183 MB (Electron), and GitButler proves Tauri+Svelte works for a serious Git client. Caveats: GitButler is experimenting with Electron "lite" and a "native" variant, possibly hinting at WebView inconsistency pains (unverified). SourceGit shows .NET/Avalonia reaching ~25 MB too. Diff rendering of huge files in a WebView needs virtualization. Reuse gitoxide/git2 in Rust rather than shelling out for hot paths (GitButler's approach).
6. **"Lightweight" vs feature parity.** GitHub Desktop is loved because of what it omits. Don't add the graph-heavy power features that turn it into GitKraken.

---

## Recommendations

1. **Position as "the review inbox for multi-repo, multi-agent work"**: agent-agnostic, local, live, free/OSS-friendly. Don't build agent launching.
2. **Make live discovery the onboarding moment.** Pick 1-N roots, stream repos into a grouped sidebar within seconds, watch for new or removed repos, and respect depth, `.gitignore`-like excludes and `node_modules`. This beats Fork's and Tower's one-shot scan.
3. **Ship review state** (seen/unseen per commit and per file, "since last review" diff) as the signature feature. No competitor has it locally.
4. **Treat worktrees as first-class children of repos.** Agents create them constantly; show them, diff them, and offer cleanup.
5. **Diff quality bar = Sublime Merge / Fork.** Side-by-side and unified, word-level highlights, a virtualized renderer, keyboard navigation, scope switcher (commit / range / branch-vs-base / uncommitted).
6. **Minimal write path** (hunk staging, commit, amend, push/pull) in GitHub Desktop's style.
7. **Cheap agent loop:** "Copy review comments as prompt", plus an optional MCP server later. Show the commit-trailer and prompt metadata when present (GitButler stores prompts).
8. **Keep Tauri + Svelte + Rust (gix/git2).** Benchmark installer and idle RAM against SourceGit (~25 MB) and GG (8 MB) as targets.

## Open questions / risks

- **GitButler convergence.** If GitButler adds multi-project/workspace views (0.23 already handles nested projects and worktrees), the overlap grows. Monitor its releases.
- **Platform absorption.** The GitHub Copilot app and VS Code Agents window already show cross-repo sessions. If they add "all local repos" review, the wedge narrows for GitHub-centric users.
- **Does per-commit review even happen?** Validate with the user whether they review before commit (worktree state) or after (commit history). Evidence suggests both.
- **Unverified items:** idle RAM for all products; Sublime Merge price; GitKraken "Sync with local directory" recursion and live behaviour; what GitButler's "native" experimental app is built on; Zed agent-review details for 2026; Tower version numbering; Sourcetree current version; HN criticisms of GitButler (weak source).
- **File watching at scale** (hundreds of repos, Windows path and AV quirks) is a known pain point. Expect performance risk in discovery and status polling.
- **Licensing.** GitButler is Fair Source, so you can't fork it to compete. Copy ideas only, not code.

---

## Sources

- [S1] GitKraken blog, 12.4 "See every agent, approve every change": https://www.gitkraken.com/blog/gitkraken-desktop-12-4-see-every-agent-approve-every-change
- [S2] GitKraken Desktop Agents docs: https://help.gitkraken.com/gitkraken-desktop/agents/
- [S3] Conductor workflows: https://www.conductor.build/workflows/run-parallel-claude-codes ; review: https://thenewstack.io/a-hands-on-review-of-conductor-an-ai-parallel-runner-app/ ; https://www.morphllm.com/conductor-ai-coding
- [S5] Sourcetree "Scan Directory" Q&A: https://community.atlassian.com/t5/Sourcetree-questions/Is-there-a-New-Repository-gt-quot-Scan-Directory-quot-feature-in/qaq-p/169369
- [S6] SourceGit release v2025.24: https://newreleases.io/project/github/sourcegit-scm/sourcegit/release/v2025.24 ; v2026.08: https://newreleases.io/project/github/sourcegit-scm/sourcegit/release/v2026.08
- [S7] Fork Windows release notes: https://fork.dev/releasenoteswin
- [S8] Tower, Adding an existing repository (Windows/Mac): https://www.git-tower.com/help/guides/manage-repositories/add-existing-repository/windows ; https://git-tower.com/help/guides/manage-repositories/add-existing-repository/mac
- [S9] Sourcetree Mac scan folder structure / Windows missing: https://community.atlassian.com/forums/Sourcetree-questions/MacOs-Scan-Directory-maintaining-folder-structure/qaq-p/1391776 ; https://jira.atlassian.com/browse/SRCTREE-3001
- [S10] GitKraken Workspaces docs: https://help.gitkraken.com/gitkraken-client/workspaces/ ; GitLens workspaces: https://help.gitkraken.com/gitlens/gl-workspaces/
- [S11] GitHub Desktop folder-scan discussion (#1574, #6460): https://github.community/t/no-folder-structure-in-github-desktop-repository-list/2575 ; GitHub Desktop Plus: https://github.com/ignatremizov/github-desktop-plus
- [S12] GitHub Desktop 3.6 changelog: https://github.blog/changelog/2026-06-26-github-desktop-3-6-worktrees-and-deeper-copilot-integration/
- [S13] GitHub Copilot app: https://github.blog/news-insights/product-news/github-copilot-app-the-agent-native-desktop-experience/ ; GA: https://github.blog/changelog/2026-06-17-github-copilot-app-generally-available ; https://github.blog/changelog/2026-07-06-github-copilot-app-available-to-all ; https://www.techtarget.com/searchapparchitecture/news/366644857/GitHub-Copilot-desktop-released-amid-reliability-and-pricing-concerns
- [S14] Claude Code desktop redesign: https://claude.com/blog/claude-code-desktop-redesign ; docs: https://code.claude.com/docs/en/desktop
- [S15] Codex app review/features: https://developers.openai.com/codex/app/review ; https://developers.openai.com/codex/app/features
- [S16] VS Code Agents window / review edits: https://code.visualstudio.com/docs/agents/agents-window ; https://code.visualstudio.com/docs/agents/run/review-code-edits ; https://visualstudiomagazine.com/articles/2026/05/13/hands-on-with-the-new-agents-window-in-vs-code-1.120.aspx
- [S17] Conductor alternatives roundup: https://www.autonomous.ai/ourblog/conductor-alternatives ; Superset/Paradev: https://superset.sh/compare/conductor-alternative ; https://www.augmentcode.com/tools/open-source-agent-orchestrators
- [S18] GitButler repo: https://github.com/gitbutlerapp/gitbutler ; review: https://recca0120.github.io/en/2026/04/17/gitbutler-modern-git-client/
- [S19] GitButler, parallel Claude Code: https://blog.gitbutler.com/parallel-claude-code ; hooks docs: https://docs.gitbutler.com/features/ai-integration/claude-code-hooks
- [S20] GitButler downloads/release notes (0.23.0-0.23.5): https://gitbutler.com/downloads
- [S21] Trigger.dev, "We ditched worktrees for Claude Code": https://trigger.dev/blog/parallel-agents-gitbutler
- [S22] GitButler Agents tab: https://docs.gitbutler.com/features/agents-tab ; https://blog.gitbutler.com/agents-tab ; AI agents overview: https://docs.gitbutler.com/ai-agents/overview
- [S23] GitKraken pricing: https://www.gitkraken.com/pricing
- [S24] GitKraken "go deep on one repo" / Kepler: https://www.gitkraken.com/blog/gitkraken-desktop-go-deep-on-one-repo-with-an-agent-riding-along
- [S25] GitKraken cleanup post / 12.0 release: https://www.gitkraken.com/blog/every-ai-agent-you-add-leaves-something-behind-to-clean-up ; https://www.componentsource.com/product/gitkraken/releases/2959401
- [S26] GitHub API queries run 2026-11-30 (`gh api repos/<owner>/<repo>` and `/releases/latest`) for desktop/desktop, sourcegit-scm/sourcegit, gitbutlerapp/gitbutler, jesseduffield/lazygit, gitui-org/gitui, JetpackDuba/Gitnuro, Murmele/Gittyup, FredrikNoren/ungit, gitextensions/gitextensions, gulbanana/gg, idursun/jjui, jj-vcs/jj, generalaction/emdash, BloopAI/vibe-kanban, stravu/crystal. GitHub Desktop 3.7.0/3.7.1 notes: https://github.com/desktop/desktop/releases
- [S27] GitHub Desktop 3.5.5: https://github.blog/changelog/2026-02-18-github-desktop-3-5-5-adds-git-hooks-support
- [S28] GitHub stacked PRs: https://docs.github.com/en/pull-requests/reference/stacked-pull-requests ; https://github.github.com/gh-stack/ ; https://www.infoq.com/news/2026/04/github-stacked-prs/
- [S29] Fork homepage: https://fork.dev/
- [S30] Sublime Merge download/dev: https://www.sublimemerge.com/download ; https://www.sublimemerge.com/dev
- [S31] Tower pricing: https://www.git-tower.com/pricing
- [S32] Tower 16 AI commits: https://www.git-tower.com/blog/tower-mac-16 ; https://alternativeto.net/news/2026/5/tower-16-for-mac-launches-with-ai-commit-messages-redesigned-working-copy-view-and-more/ ; https://www.git-tower.com/docs/ai/product-overview/
- [S33] Sourcetree release notes 3.4.30: https://product-downloads.atlassian.com/software/sourcetree/windows/ga/ReleaseNotes_3.4.30.html
- [S34] SmartGit purchase: https://www.smartgit.dev/purchase/
- [S35] SmartGit Repositories view: https://docs.smartgit.dev/Latest/Manual/GUI/Repositories-View
- [S36] GitButler architecture (secondary): https://deepwiki.com/gitbutlerapp/gitbutler ; https://best-of-web.builder.io/library/gitbutlerapp/gitbutler
- [S37] GitButler "lite" Electron experiment (mirror, unverified): https://upd.dev/gitbutlerapp/gitbutler/src/branch/commit-graph-experiment/apps/lite
- [S38] Butler Review (paused): https://docs.gitbutler.com/review/overview ; https://blog.gitbutler.com/gitbutlers-new-patch-based-code-review
- [S39] Chris Coyier on GitButler: https://chriscoyier.net/2024/04/05/11263/
- [S40] Thoughtworks Radar, GitButler: https://www.thoughtworks.com/en-ca/radar/tools/gitbutler
- [S41] GitButler criticism aggregator (low quality): https://doolpa.com/article/gitbutler ; Korean HN commentary: https://wikidocs.net/blog/@jaehong/11291/
- [S42] SourceGit repo: https://github.com/sourcegit-scm/sourcegit
- [S43] SourceGit on Softpedia / AlternativeTo: https://www.softpedia.com/get/Programming/Other-Programming-Files/SourceGit.shtml ; https://alternativeto.net/software/sourcegit/about/
- [S44] SourceGit workspace clone dir PR: https://github.com/sourcegit-scm/sourcegit/pull/1183
- [S45] Lazygit releases (aggregator): https://releasebot.io/updates/jesseduffield/lazygit
- [S46] VS Code repo detection settings (forum + issue): https://forum.cursor.com/t/scanning-folder-for-git-repositories/159767 ; https://lightrun.com/answers/microsoft-vscode-gitautorepositorydetection-setting-seems-to-have-no-effect
- [S47] Zed Git docs: https://zed.dev/docs/git
- [S48] IntelliJ IDEA 2026.1: https://www.jetbrains.com/idea/whatsnew/2026-1/ ; JetBrains Air: https://www.jetbrains.com/air/ides/ ; Junie: https://www.jetbrains.com/help/ai-assistant/junie-agent.html
- [S49] GG: https://github.com/gulbanana/gg ; JayJay: https://awesome.ecosyste.ms/projects/github.com%2Fhewigovens%2Fjayjay ; jjui: https://github.com/idursun/jjui
- [S50] GitHub Agent HQ / Mission Control: https://github.blog/news-insights/company-news/welcome-home-agents/ ; https://github.blog/ai-and-ml/github-copilot/how-to-orchestrate-agents-using-mission-control/
- [S51] Local agent-diff review tools: https://github.com/mruwnik/differ ; https://github.com/dgsienko/diffui ; https://blode.co/diffhub/agent-diff ; https://plannotator.ai/code-review/ ; https://www.everydev.ai/tools/codiff
- [S52] Cursor acquires Graphite: https://techcrunch.com/2025/12/19/cursor-continues-acquisition-spree-with-graphite-deal ; https://cursor.com/blog/graphite
