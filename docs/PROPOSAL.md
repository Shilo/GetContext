# Proposal: a lightweight, multi-repo Git client for the AI-agent era

*Status: design spike **v0.2**, 2026-11-30. Synthesized from the five research docs in [`research/`](research/) and revised after the adversarial review in [`research/06-challenge-review.md`](research/06-challenge-review.md) (see §10, decision log).*

> **Pitch:** *Every repo under your folders, and every worktree your agents spin up, in one calm, fast window. See what changed, read it, commit it, push it. No VS Code required.*

> **Confirmed direction (user feedback, 2026-11-30):** the agent-worktree focus and the hand-off model are exactly what's wanted. The app must stay **part of the AI development experience, not become its own workflow**: it shows what agents did and hands control back to them, and never orchestrates them. The full feature list, the AI-native features and the "is this feature in scope?" test are in [FEATURES.md](FEATURES.md).

---

## 1. The reframe (what the research changed)

| Original assumption | What the evidence says | Consequence |
|---|---|---|
| "Auto-discovering repos from a parent folder is the novel idea." | Fork, Tower, SourceGit, GitKraken and Sourcetree (Mac) already offer a **one-shot scan**. Nobody keeps discovery **live** or shows changes **across** repos. ([01 §1, §7](research/01-competitive-landscape.md)) | Discovery is table stakes, but make it live and instant (177 repos in **0.2 s** here). The wedge is what sits on top of it. |
| "The human reviews diffs per commit." | Agent tools moved review to **uncommitted worktree changes**. Here, **45 of 142 checkouts** and **39 of 91 agent worktrees** are dirty. ([02 §2](research/02-ai-workflow.md)) | Uncommitted changes are as important as history, so the **commit path belongs in v1**. |
| "Organize by repo and branch." | There are **91 linked worktrees across 10 repos**: 74% T3 Code, then Claude and Codex. Codex keeps worktrees in `~/.codex/worktrees`, **outside any parent folder**. | Model it as **Root folder → Repo → Worktree**. List worktrees by reading `.git/worktrees`, not by walking the disk. Show them as "repo · branch" rows. |
| "Integrate with AI tools." | Every vendor ships its own orchestrator, and each review pane sees only **its own** sessions. Agents almost never appear as the git *author*. Trailers are inconsistent: about 26% of commits per repo carry an AI marker (median), 66% by commit count. | **Agent-agnostic.** Detect agents, never launch or host them. Integrate through clipboard prompts and "Open in…" launchers. **No built-in LLM.** |
| "Is GitButler or GitKraken already this?" | GitButler uses the same stack but is single-project, built on virtual branches, and Fair Source. GitKraken is per-repo and heavy. | The open space: **multi-repo + worktree-aware + lightweight + "what's new" state**. |
| "Tauri is far lighter than Electron." | On Windows, WebView2 *is* Chromium, so idle RAM is about the same as Electron. Tauri's real wins are a **~4–10 MB installer** and a **Rust core**. VS Code here used **945 MB working set / 2.18 GB private**. | Keep Tauri. Make it light through **architecture**, and **measure** before setting a budget. |

**Positioning:** *GitHub Desktop's simplicity, made multi-repo and worktree-aware, with an "unread" layer that shows what your agents changed.* Not an IDE, not an orchestrator, not GitKraken.

---

## 2. Product principles

1. **Familiar first.** The default is a GitHub-Desktop-shaped repo view: Changes · History · Files. Power features (palette, J/K keys, a cross-repo "What's new" list) are there but never required.
2. **Read first, write close by.** Reading diffs is the main activity. Commit, push and pull stay visible and one click away.
3. **"Unread" works like email.** Opening a commit or file marks it seen. An optional "Viewed" checkbox serves people who want GitHub-PR-style progress.
4. **Zero config.** Add a folder and repos stream in. No import, account or tour.
5. **Agent-agnostic, hands-off.** Detect and label agents, hand context off, never control them. Without agent tools, it's simply a nice multi-repo Git client.
6. **Never fight the agents.** Background reads take no git locks. Writes happen only on a click and check for locks first. Nothing is written into user repos or global config.
7. **Fast is a feature.** Cached sidebar on launch, everything virtualized, skeletons instead of spinners.
8. **Calm UI.** Near-monochrome chrome; color only for diffs, state and focus; no perpetual animation.

---

## 3. Feature scope

### v1: "multi-repo GitHub Desktop, made for reviewing agent work"

| # | Feature | Notes |
|---|---|---|
| 1 | **Root folders + live discovery** | Add 1..n folders. Pass 1 stops at each repo root and streams results. Worktrees are read from `.git/worktrees`, submodules from `.gitmodules`. Root folders are watched for new or removed repos. Ignored nested repos are hidden; "Scan inside repos" is a manual action. |
| 2 | **Sidebar that scales to 177 repos** | **What's new (n)** sits first, then **Pinned**, then per root folder an **Active** section (activity in the last 14 days, or dirty) and a collapsed **Dormant (n)** section. Worktrees appear as "repo · branch" rows with a tool icon, never hex folder names; more than 3 collapse to "+N". Each row shows at most **two badges**. Hide repo, remove folder, and a greyed "missing" state with Locate… or Forget. |
| 3 | **Repo view** (default) | Tabs **Changes · History · Files**, each a list plus a diff or viewer. A Branches/worktrees table is reachable from the branch picker and the palette. |
| 4 | **Changes** | Live, lock-free refresh. The diff never reflows under the reader; a "3 files updated · R" pill appears instead. Scopes: `Uncommitted · Branch vs base`. Files changed again after viewing get a "changed since you looked" tag. |
| 5 | **✦ AI-first commit** (updated after the v0.2 review, at the user's request) | One button, "✦ Commit N files": the user's agent CLI writes the message and the app commits. **Edit** (amend, while unpushed) and **Undo commit** follow. Manual summary and description fields are progressive disclosure ("Write message myself", `C`), and the default only if no agent CLI is installed. All files included by default, with per-file checkboxes. Lock-aware; hook output shown. See [FEATURES §1.5](FEATURES.md) and [CONCERNS §2](CONCERNS.md). |
| 6 | **Push / Pull / Fetch** | Visible buttons in the repo header: "Push ↑2" only when ahead, "Pull ↓1" when behind. Pull is `--ff-only`, with guided "Pull with rebase" on divergence. Credentials come from Git Credential Manager, plus an askpass helper for SSH passphrases. Background fetch is optional and off by default. |
| 7 | **Discard / undo** | Discarded files go to the **Recycle Bin**. "Undo last commit" (`reset --soft`) is offered only while the commit is unpushed. |
| 8 | **History** | Virtualized commit list. Selecting a commit shows a multi-file diff in one scroll. Unread commits are bold. Agent commits carry a ✦ tool badge, with a tooltip saying which signal it came from. |
| 9 | **Diff viewer (bought, not built)** | Chosen in a Phase 0 bake-off: **@pierre/diffs** (Apache-2.0) vs **CodeMirror 6 MergeView**. **Unified by default at every width** (user decision, simplicity: one view to learn); split is opt-in and remembered. Word-level changes, syntax highlighting, find, copy. Placeholders for binary files, image previews, a big-file guardrail, and a "line endings only" notice. |
| 10 | **Files** (read-only) | Lazy tree plus viewer at any ref, with changed files marked. Ctrl+P fuzzy-finds a file. |
| 11 | **Unread layer + What's new** | Per-file seen-state keyed by **git blob ID** (see §5). Commit seen-state is derived from its files, so reviewing uncommitted work **carries over** when the agent commits it. First run: commits older than 24 h count as seen; uncommitted work shows as "Current changes". |
| 12 | **Hand-off** | "Open in editor / terminal / Claude / Codex / **T3 Code** / Explorer" via editable command templates (the T3 launch mechanism is still to be verified). Copy `@path:line` or the current selection as a ready-to-paste prompt. |
| 13 | **"Changing" indicator** | A static dot on worktrees whose files changed recently, driven by real file events (recursive watcher per worktree, pending the Phase 0 spike). It pulses once on change. It is labelled "Agent" only when a strong signal confirms it (v1.2). |
| 14 | **Shell basics** | Command palette (Ctrl+K, with Ctrl+Shift+P as an alias), dark/light/system themes, colorblind diffs, a Settings view, a "Git not installed" onboarding screen, and an error-state table (§5). |
| 15 | **Free up space, Step 1** (proposed for v1; user to confirm) | A "Free up space" page that finds agent worktrees and leftover folders and sizes them. Its primary action is **removing rebuildable dependencies and build output** (64% of worktree bytes here). Its second action removes the **Finished** tier (provably lossless, not in use) in one click. It includes a cleanup log, palette entry and Settings entry. Never `--force`; junction-safe. Step 2 (Idle tier, squash detection, branch tidying, Restore) is v1.1. See [FEATURES §1.8](FEATURES.md) and research [07](research/07-stale-worktrees-and-branches-cleanup.md) and [08](research/08-cleanup-disk-spike-results.md). |
| 16 | **Clone repository** | Clone from a URL into an explicit Windows destination. Save the checkout directly into the catalog. [Clone design](design/CLONE.md) |

### v1.1
Line comments that turn into a prompt (`A`, then "Copy as prompt" or "Open in Claude/Codex"). Branch switch and create. Free up space Step 2 (dependencies-only removal, Idle tier, squash-merge detection, branch tidying, Restore). Overlap warning when two active worktrees touch the same file. Cross-repo search (commit subjects, file names). Opt-in OS toast: "repo-x: 12 files changed, settled". "Draft commit message" via a user-configured command (`claude -p …`).

### v1.2
`igc` CLI and `igc://` deep link (`open`, then `notify` for agent hooks). Opt-in reads of `~/.claude/sessions` and Codex threads to show "Agent working" and session titles. Read-only PR status via `gh`. A "since you looked" interdiff, only through an opt-in, size-capped, tracked-files-only cache.

### Explicitly out (or much later)
Launching or orchestrating agents · embedded terminal · built-in LLM / API keys · MCP server (revisit for "agent pulls my review notes") · full commit graph (maybe a single-lane gutter later) · interactive rebase, cherry-pick or stash UI · hunk/line staging (later, palette) · conflict editor · LFS, submodule and remote management UI · PR creation, issues, team features · plugins · general operation log (until more write verbs exist).

---

## 4. Technical stack

| Layer | Decision | Why | Rejected |
|---|---|---|---|
| Shell | **Tauri 2.13**, selected after the [Windows baseline](spikes/tauri/README.md) | Rust core, binary IPC and a 1.09 MiB baseline installer. | Electron, Avalonia, browser, terminal ([03](research/03-app-shell-and-frontend.md), [06 §6](research/06-challenge-review.md)) |
| Rust/TS split | **Thin Rust core**: spawn git, discovery, watchers, SQLite, IPC channels (~2–4k lines). Parsing, the seen model and grouping may live in TypeScript. | Solo developer, new to Rust, AI-assisted | A fat Rust core |
| Frontend | **Svelte 5 (runes) + plain Vite + TypeScript**, no SvelteKit | 13 KB runtime and fine-grained updates; a single window needs no router | React, Solid |
| UI kit | **bits-ui** primitives plus our CSS tokens; **Lucide** icons | Accessible and headless | Full component suites |
| Lists | **@tanstack/svelte-virtual** | Virtualizes history, file lists and the sidebar | — |
| Diff viewer | **@pierre/diffs 1.7.2** as the integration candidate, lazy-loaded through an app adapter | Preserved Git hunks, found deleted and added text, and reached 60 FPS in the [headless Edge bake-off](spikes/diff-viewer/README.md). Measure plain-text-first launch, mixed-side copy and reduced syntax assets on WebView2. | CodeMirror with Git ranges remains the fallback, with deleted-line find to be addressed. |
| Highlighting | Shiki core + JS regex engine in a worker, lazy languages (~53 KB gz), via whichever viewer wins | VS Code-quality grammars, light on weight | Shiki WASM, highlight.js |
| Git engine | **git CLI only in v1**, behind a `GitRead`/`GitWrite` trait. One persistent `git cat-file --batch` per open repo for blobs. HEAD, branch and in-progress state come from plain file reads. **gix becomes a later optimization**, used only if measured latency misses budget. | Log is 28 ms p50 and status 31 ms p50. The real cost is the **23–30 ms Windows process spawn**, which the persistent process and file reads avoid. gix ships breaking releases monthly and risks diff and CRLF parity. ([04](research/04-git-engine-and-architecture.md)) | libgit2/git2 |
| Git install | **System Git for Windows ≥ 2.37**, detected at first run with a winget one-liner if missing. Not bundled. | Saves ~40–50 MB and uses the user's credential, SSH and LFS config | Bundled MinGit (revisit if support load demands it) |
| Persistence | **SQLite** (rusqlite, WAL) in app data for repos, worktrees, settings, seen-marks and scan state. Persist Git identities and metadata. | One local store with indexed review state and schema versioning | Snapshot cache (cut, see §10) |
| Watching | **Recursive watcher per worktree root** (on Windows, one handle per root; ~230 here). Events are filtered through the ignore matcher, with a 300 ms trailing debounce, 2 s max wait, and storm or overflow fallback to polling. Fallback if the spike fails: watch the hot repo, plus `.git` fingerprints for the rest. | Live "Changing" state everywhere is the feature | Setting `core.fsmonitor` on user repos |
| Fonts | **Segoe UI Variable / system-ui** for the UI (0 bytes); bundled **JetBrains Mono** for code. Inter is optional. | Lightness and native rendering on Windows | Bundling two variable UI fonts |
| Packaging | NSIS per-user installer, Azure Artifact Signing, tauri-plugin-updater on GitHub Releases, winget via CI | Windows-first | — |

**Budgets:** installer ≤ 10 MB; initial frontend ≤ 150 KB gzip; warm launch ≤ 1 s to cached projects; hot-repo refresh ≤ 100 ms p50. The idle target remains baseline + 60 MiB and ≤ 25% of like-for-like VS Code private working set. The [first shell run](spikes/tauri/README.md) measured 69.88 MiB and a 380.13 MiB VS Code snapshot, making roughly 95 MiB the stricter comparison on that session. Record the workload with the final app measurements. Measure post-reboot launch separately.

---

## 5. Architecture

```
┌──────────────────────── Tauri process (thin Rust core) ─────────────────────┐
│ discovery (ignore::WalkBuilder, stop at roots; .git/worktrees; .gitmodules) │
│      │                                                                       │
│      ▼                                                                       │
│ registry (SQLite) ◄── watch (recursive per worktree → ignore filter →        │
│      │                        debounce → storm fallback)                     │
│      ▼                                                                       │
│ scheduler (priority: visible > user action > background; ~8 git slots;       │
│            coalesce per repo; cancel stale)                                  │
│      │                                                                       │
│ git runner (real git.exe; lock-free env; -z porcelain; persistent            │
│             cat-file --batch per open repo; askpass for user network ops)    │
│      │                                                                       │
│ ipc: commands (queries) · channels (scan stream, status, progress) ·         │
│      raw bytes (blobs)                                                       │
└──────────────────────────────┬──────────────────────────────────────────────┘
                               │ WebView2
┌──────────────────────────────▼──────────────────────────────────────────────┐
│ Svelte 5 UI: stores (Repos, Selection, Seen, Settings) · porcelain parsing  │
│ · virtual lists · bought diff viewer + Shiki worker · palette               │
│ · `GitClient` TS interface (transport-agnostic)                             │
└──────────────────────────────────────────────────────────────────────────────┘
```

**Domain model:** `RootFolder → Repo (common_dir) → Worktree (path, branch, head_oid, locked, tool_hint)`. Status, branches and commits are derived and cached in memory. Repos, worktrees, seen-marks and scan state are persisted.

**Seen model (the core of the "unread" layer):**

- A `SeenMark` is keyed `(repo, path, blob_oid)`.
- Uncommitted files are hashed with `git hash-object --stdin-paths`. There is **no `-w`**, so git's clean and CRLF filters apply and nothing is written. Hashing is **lazy**: it happens on open or mark, never in bulk.
- A commit is seen when every `(path, new blob_oid)` it introduces is seen. Review carries over when an agent commits your reviewed work, and survives amend and rebase.
- First run: commits older than 24 h are bulk-marked through a cheap commit-level baseline record, not per file. Uncommitted work is shown as "Current changes".
- All views pin to **OIDs**, never branch names.

**Concurrency rules (non-negotiable):**

- **Background reads:**
  - run with `GIT_OPTIONAL_LOCKS=0`, `--no-optional-locks`, `-c gc.auto=0`, `-c maintenance.auto=false`, `-c core.fsmonitor=false` (unless the user enabled it), `-c core.quotepath=off`, `GIT_TERMINAL_PROMPT=0`;
  - spawn the **real** `git.exe` resolved via `--exec-path`, which saves ~6.6 ms per spawn.
- **Writes:**
  - happen only on a click;
  - pre-check `*.lock`, then retry with jittered backoff;
  - **never auto-delete lock files**.
- **Repo state:**
  - an in-progress rebase or merge puts the repo in a read-only banner state;
  - locked worktrees (Claude locks running agents) disable destructive actions.
- **User network operations** (push, pull, fetch) *do* allow credential prompts: GCM, plus our askpass helper.
- **Nothing is written to user repos or global config** (`safe.directory`, `fsmonitor`, commit-graph) without an explained opt-in.
- **Parent-repo watchers ignore** `.claude/worktrees/**` and `.t3-worktrees/**`, even when unlisted in `.gitignore` (4 of 10 repos here).

**Agent detection** (display only, never gates behaviour). A bundled signature table plus a local user-override file. Signals:

- worktree paths;
- branch prefixes (`claude/`, `worktree-`, `codex/`, `cursor/`, `copilot/`, `t3/`);
- trailers (positive signal only).

**Error states (v1 must handle):**

| State | UX |
|---|---|
| Git missing or < 2.37 | Onboarding screen with a winget command and a link |
| Dubious ownership (`safe.directory`; 10 repos here) | Row warning, an explanation, an opt-in fix that shows the exact config line |
| Invalid gitfile / broken worktree | Greyed row, "Forget" |
| Detached HEAD | Label "detached @ abc123" (normal for Codex) |
| Rebase or merge in progress | Read-only banner naming the operation |
| Lock contention | "Another tool is using git here", auto-retry, then a Retry button |
| Push rejected (non-fast-forward) | "Pull first" with guided pull |
| Auth failed | git stderr plus Retry; never store credentials |
| Hook failed | Show the hook output in a sheet |
| WSL or network path | "Slow repo" mode: status `-uno`, no watcher |
| Line-ending-only change | A notice instead of a full red/green diff |

---

## 6. UX and visual design

- **Layout:** one header with a `repo · branch` picker, one state-specific remote action, Open in, and Commands. The collapsed rail offers What's new, a stable project shortcut, Expand, and Settings. The review area shows Changes · History · Files, a list, and the unified diff or file viewer. Eligible Changes have one `Commit N files` action. [Control inventory and design debate](design/SIMPLICITY.md)
- **Default screen:** the last reviewed checkout on Changes, or the first available checkout after discovery. What's new opens from the rail. Split diff stays opt-in.
- **Visual language:** *a calm, near-monochrome reading surface: Linear's restraint, GitHub's diff vocabulary, Raycast's palette.*
  - Neutral OKLCH hue 265, chroma ≤ 0.012. The sidebar is dimmer than the content in both themes.
  - One blue accent (hue 258).
  - Diff colors derived from Primer, as opaque OKLCH, with text ≥ 8.7:1. The colorblind mode uses **teal additions (~hue 200)** and orange deletions, so it doesn't collide with the blue accent.
  - "Changing" is a **static** dot that pulses once on change.
  - Status always pairs color with a glyph.
- **Keyboard:**
  - Everything is reachable by mouse; shortcuts are accelerators, listed in the `?` sheet and in the palette.
  - `J/K` items, `N/P` files, `V` viewed, `C` commit, `E` editor, `Ctrl+P` file, `Ctrl+K` / `Ctrl+Shift+P` palette.
  - **Push has no default chord.** **Ctrl+Z is never git-undo.**
- **Mockup:** [`design/mockup.html`](design/mockup.html) (interactive, dark/light, colorblind toggle).

---

## 7. Roadmap and effort

| Phase | Goal | Exit criteria |
|---|---|---|
| **0. Spikes** (~2 wk) | De-risk and freeze the stack | (a) Rust toolchain, Tauri hello-world, then a Shiki-worker + virtual-list build. **Measure RAM** (app + WebView2 children), warm and cold start. **Freeze the shell.** (b) Recursive-watcher storm test on ~230 worktree roots (`npm install`, buffer overflow). (c) **Diff viewer bake-off** (buy by default). (d) Streaming discovery over a Tauri channel. (e) Blob-OID hashing parity under `core.autocrlf=true`. (f) AI commit CLI timing. (g) Cleanup safety on throwaway repos: junction hazard, partial removal, squash detection, sizing time, and agent tools' reactions. |
| **1. v1** (~9–13 wk solo, AI-assisted; a rough estimate from [06 §S9](research/06-challenge-review.md)) | Features 1–14 | The user reads agent changes across several repos **and commits and pushes** without opening VS Code. |
| **2. v1.1** | Comments to prompt, cleanup, search, branch ops | — |
| **3. v1.2** | `igc` CLI, deep link, session files, PR status | — |
| **4. Platforms & polish** | macOS, Linux, Mica, graph gutter, blame, gix if budgets are missed | — |

**Cut line, if time runs out around week 8:** ship 1–8, 10 and 14. "What's new" (11) degrades to bold-unread in History only. Hand-off (12) degrades to "Open in editor" plus "Copy path". "Changing" (13) is limited to the open repo.

---

## 8. Top risks

| Risk | Mitigation |
|---|---|
| WebView2 RAM higher than hoped | Measure in Phase 0 and freeze the shell then. The user-facing goal is relative (≤ 25% of VS Code) |
| Recursive watchers on ~230 worktrees are too costly | Phase 0 storm test. Fallback: hot repo watched, `.git` fingerprints elsewhere |
| A bought diff viewer is a young API (@pierre/diffs 1.2 → 1.7 in 2026) | Wrap it behind our own component. CodeMirror 6 is the stable alternative |
| Windows spawn cost (23–30 ms) | Persistent `cat-file --batch`, file reads for HEAD and refs, scheduler coalescing; gix later if needed |
| Convention churn (paths, prefixes, trailers) | Bundled signature table plus user overrides |
| Discovery noise (two-thirds of repos found are nested; 271 inside ignored paths) | Pass 1 only, ignored nested repos hidden, Active/Dormant grouping, Hide repo |
| GitButler or the Copilot app adds multi-repo review | Move fast on multi-repo + worktree-aware + unread; stay agent-agnostic |

---

## 9. Open questions for the user

1. **Browse or triage?** GitHub Desktop-style repo browsing with unread dots (the current default), or an inbox you work through to zero?
2. **Is "seen" automatic on open** (the current default), or only when you tick "Viewed"?
3. ~~Which agent tools must be recognized on day one?~~ **Answered:** Claude, Codex and **T3 Code**, all first-class.
4. **Is Windows-only acceptable for v1?**
5. **Does "lightweight" mean a tiny download?** If a ~100 MB installer bought a TypeScript-only codebase (Electron), would that be acceptable?
6. **Push credentials:** HTTPS through Git Credential Manager, SSH keys with passphrases, or both?
7. **Smaller v1 in ~2–3 months, or a fuller one in ~5–6?**
8. **Open source?** And a real name: "intuitive-git-client" is a working title.

New questions (AI commit, visual clutter) are tracked in [CONCERNS.md §5](CONCERNS.md).

---

## 10. Decision log: v0.1 → v0.2 (from the challenge review)

| Changed | From → To | Reason |
|---|---|---|
| Write path | v1.1 → **v1**, with a visible commit box | The user asked for it; 80+ dirty trees here; 01 listed it as core |
| Default screen | Inbox triage → **GitHub-Desktop-shaped repo view** plus "What's new" | "Intuitive" and "simplicity first"; triage is a power-user process |
| Seen model | Explicit `V` checkbox → **implicit on open**, optional Viewed | Email-unread is familiar; avoids nagging counts |
| Seen key | `(repo, commit)` + raw content hash → **blob ID through git's filters** | Avoids re-reviewing work after the agent commits it; CRLF correct |
| Snapshot cache, "Since last seen" scope | v1 → **cut** (v1.2, opt-in only) | Privacy (it would copy untracked `.env` files), unspecified retention, an extra concept |
| First run | Everything seen → **24 h baseline + Current changes** | An empty "All caught up" fails the first impression |
| "Agent live" | Violet pulse from `index.lock` and churn → **static "Changing" dot from real file events** | Claude Desktop's polling makes the lock flicker; the warm tier couldn't see file edits |
| Diff renderer | Custom → **buy** (bake-off) | The largest schedule risk; @pierre/diffs is Apache-2.0 |
| gix | v1 hybrid → **later optimization** | The data doesn't require it; churn and parity risk |
| Discovery | Pass 1 + Pass 2 → **Pass 1 + .git/worktrees + .gitmodules**; Pass 2 manual | Pass 2 mostly finds hidden repos (21.7 s cold) |
| Budgets | Fixed 150 MB → **measured + 60 MB; ≤ 25% of VS Code** | 150 MB was an unmeasured estimate |
| Shortcuts | Ctrl+Shift+P = Push, Ctrl+Z = git undo → **removed** | They collide with VS Code muscle memory and text undo |
| CB diffs | Blue additions → **teal** | Collided with the blue accent and selection |
| UI font | Bundled Inter → **Segoe UI Variable / system-ui** | Zero bytes, native rendering |
| Stats | "66% of commits AI" → **median 26% per repo (66% by count)** | Two team repos skewed the aggregate |

### Later user decisions (2026-11-30, after v0.2)

| Changed | From → To | Reason |
|---|---|---|
| Commit | Manual fields first; "draft message" in v1.1 → **AI-first one-button commit in v1**; manual fields are progressive disclosure | User rarely wants to write commit messages |
| AI rule | "No built-in LLM" → **"no in-app model calls or stored API keys"**; AI runs through the user's agent CLI | Allows AI commit while staying agent-hosted |
| T3 Code | Detection only → **first-class** (labels, Open in, session awareness) | Most-used agent tool on the user's machine |
| Diff view | Split when wide, unified when narrow → **unified always by default**; split opt-in | User preference; one view means less to process (simplicity first) |
| Settings button | Expanded sidebar only → **also in the collapsed rail** (leaning; confirm in review) | Settings shouldn't disappear when the sidebar collapses |
| Worktree cleanup | A small v1.1 assistant → **"Free up space" page; Step 1 proposed for v1** | User's SSD is full and freezing. 37.6 GB in 156 agent worktree folders measured here, 24 GB of it rebuildable. Agent tools' own cleanup is missing or buggy |
| Simplicity | Assumed solved by v0.2 → **open concern: needs a dedicated simplicity review (visual clutter / cognitive load) before UI build** | User feels too much is on screen at once ([CONCERNS §1](CONCERNS.md)) |

### Implementation defaults from the handoff

| Changed | From → To | Reason |
|---|---|---|
| Review workflow | Browse or inbox triage → **browse**, with unread dots and What's new available | Start with changes in one checkout and make catch-up optional |
| Viewed state | Open or tick → **mark after about one second** with optional explicit Viewed | Preserve progress during routine reading while allowing direct control |
| Day-one tools | Confirmed → **Claude, Codex and T3 Code** | The user explicitly requested all three |
| Platform | Open → **Windows first**, with portable code where practical | Windows is the user's daily environment |
| Download size | Open → **Tauri** under Phase 0 measurement | The user prioritizes a lightweight download and runtime |
| Credentials | HTTPS or SSH → **both**, with Git Credential Manager and SSH askpass | Use the system Git credentials for either remote type |
| Release scope | Schedule-dependent cut line → **full handoff v1** | The user authorized the full build and acceptance checks |
| AI commit CLI | Open → **detect Claude Code then Codex**, with a Settings override | Provide a default using the user's existing tool |
| Commit and push | Open → **commit locally** with a separate Commit & push choice | Give remote publication its own deliberate action |
| Missing agent CLI | Open → **manual message form** | Keep commits available with the system Git CLI |
| Free up space | Step 1 proposed → **Step 1 in v1** | Worktree disk pressure disrupted the user's machine |
| Quiet period | Open → **24 hours by default** | Recent activity is a conservative reason to keep a worktree |
| Regenerable content | Open → **confirm permanent removal**; use Recycle Bin for unique files | Free space from regenerable files while preserving recoverability of unique files |
| Branch restore | Open → **about two weeks**, subject to object retention | Git's eventual expiry bounds restore without persisting file copies |
| Protected branches | Open → **protect `archive/*` by default** | An explicit archive name signals deliberate retention |
| Checkout terminology | Workspace or worktree → **worktree** in technical copy and Settings; `repo · branch` in the review UI | Show the identity readers use to navigate and use Git terminology when needed |
| Size refresh | Open → **measure on opening Free up space**, with a separate cheap free-space check | Bound background IO during review |
| Name and publication | Open → **keep the working name and develop locally** | The handoff reserves publication decisions for the user |

### Challenge, simplicity review and Phase 0

| Changed | From → To | Reason |
|---|---|---|
| Differentiation | Worktree awareness and discovery alone → **cross-tool review with stable review state and exact hand-off** | Worktree switching, discovery and cleanup are available in parts of the competitive set. [Challenge round](research/09-challenge-round.md) |
| Default navigation | Competing layout candidates → **single `repo · branch` picker with current-repo rows, explicit repository browse, global search and a stable collapsed rail** | Reviewers converged after debating the discovery benefit of separate selectors. The combined layout gives a labeled Open in within 12 controls. [Simplicity review](design/SIMPLICITY.md) |
| Sidebar grouping | Pinned, root groups and Active/Dormant → **named repository list and stable shortcuts** | One browse path. Root can qualify duplicate names or filter search results. |
| Shell | Candidate → **Tauri 2.13** | Baseline measured 69.88 MiB private working set, 524 ms warm median, 1.09 MiB NSIS. [Shell spike](spikes/tauri/README.md) |
| Diff viewer | Open bake-off → **lazy Pierre candidate with mixed-side copy and WebView2 gates** | Preserved Git's hunks and found deletions. The full grammar set and syntax startup are costly. [Diff spike](spikes/diff-viewer/README.md) |
| Settings storage | JSON → **SQLite with roots and seen marks** | One versioned app state store, with tested persistence and safe refusal of future schemas. |
| AI provider verification | Installed CLI implies availability → **verify tool isolation for the supported deployment** | Both generated synthetic messages. The Codex probe found version-specific tool exposure and Claude managed settings still need verification. Offer manual entry where isolation cannot be verified. [CLI spike](spikes/ai-commit/README.md) |
| Worktree cleanup | Git exit status assumed authoritative → **verify checkout path and registration independently, require safe identity and recoverable content** | Git dropped registrations on apparent success and on partial failure. It also deleted unique ignored data. [Windows safety spike](spikes/cleanup/WINDOWS-SAFETY.md) |
| T3 hand-off | Protocol or exe with path unverified → **compatible `t3 app <path>` activates a folder and opens a draft when available**, with labeled copy-path fallback | Installed Nightly contains the activation service. The CLI is absent on PATH and exact live routing remains unverified. [Challenge round](research/09-challenge-round.md#t3-folder-open-verification) |
| Viewed state equivalence | Destination blob alone → **repository-scoped file transition**, including prior and final object, mode, and rename paths | A staged change, commit, or rebase can carry the same transition. When the base actually changes, its delta needs review. [Review state](../crates/igc-core/src/git/review.rs) |
| Windows discard | Path-based Shell recycling → **Explorer handoff until a file-identity-safe route is proven** | Scratch fixtures showed that the Shell can recycle a replacement file or follow a changed directory link. [Recycle Bin spike](spikes/cleanup/WINDOWS-RECYCLE-BOUNDARY.md) |
| Window title bar | Separate system title bar → **one compact toolbar with window controls and an optional system frame** | The user requested a single row to give more space to the diff. The integrated design keeps a drag area and a system title bar option. [Window toolbar research](design/WINDOW-TOOLBAR.md) |
| Clone discovery | Folder discovery → **folder discovery plus a distinct URL-first clone action** | The empty workspace makes the operation discoverable, and the palette keeps it reachable in a populated workspace. The app registers the finished checkout without adding its parent as a scan root. [Clone design](design/CLONE.md) |
