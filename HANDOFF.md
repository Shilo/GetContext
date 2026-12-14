# HANDOFF: build the whole product, autonomously

*Written 2026-11-30 at the end of the research and design phase. Audience: the AI agent that takes over this project as **orchestrator, project manager and lead implementer**. Read this file completely before doing anything else, then follow its reading list.*

---

## 0. Your mandate (from the user, explicit)

You are being handed this project to **finish it, end to end**. The user's instructions, restated precisely:

1. **You are the orchestrator and project manager.** Plan the work, split it, delegate it, integrate it, review it, and own the outcome.
2. **Use as many sub-agents as necessary, running GPT Sol 6.2 at medium reasoning effort** (the user's exact model choice). Spawn them freely for research, design, implementation, review and testing. Run independent work in parallel. You integrate and decide.
3. **Work fully autonomously.** Don't wait for the user between steps. Where a decision is open, choose the option that best serves the two biggest goals (below), record it in the decision log (§13), and keep going.
4. **Commit regularly**: small, coherent commits with clear messages, on branches, merged into `main` when a slice is green (§12).
5. **Implement the entire project**: complete in **design** *and* **functionality**. Not a demo, not a skeleton.
6. **Take the prototype and challenge everything**: the idea, the design, the scope, the stack, the existing decisions. Come up with the best approach, then build it.
7. **Then challenge and review everything again, and test everything thoroughly**, on **live repos, branches and worktrees that you create yourself** for testing (§10).
8. **Iterate:** implement → challenge → review → test → fix, and repeat **until you are confident no issues are left**.

### The two biggest goals (they win every tie)
1. **AI-native**: the app is part of the AI development experience (Claude, Codex, T3 Code), not its own workflow. Agent worktrees are first-class. The app hands off to agents instead of doing its own thing.
2. **Simplicity first**: low visual clutter and low cognitive load. Calm, GitHub Desktop-like progressive disclosure. Every function reachable, but very little chrome visible at once.

Secondary but required: **extremely lightweight**, **multi-repo with automatic discovery from parent folders**, and a **very modern, pretty dark and light mode**.

---

## 1. Reading list (in order)

| # | File | Why |
|---|---|---|
| 1 | This file | Mandate, summary, plan, rules |
| 2 | [AGENTS.md](AGENTS.md) | Project guide: the user's **verbatim original brief**, all user feedback, non-negotiable rules. (`CLAUDE.md` just imports it.) |
| 3 | [docs/FEATURES.md](docs/FEATURES.md) | Every feature with status, the AI-native philosophy, and the **six-question test for any new feature idea** (§6 there) |
| 4 | [docs/CONCERNS.md](docs/CONCERNS.md) | Open concerns (the **visual clutter** concern is the most important), risks, unanswered questions, to-do backlog |
| 5 | [docs/PROPOSAL.md](docs/PROPOSAL.md) v0.2 | Decisions on stack, architecture, concurrency rules, error states, roadmap, plus the **decision log** of everything that changed and why |
| 6 | [docs/design/](docs/design/README.md) | The working mockup, the archive of past attempts, and screenshots |
| 7 | [docs/research/01–08](docs/research/) | The evidence. 02 and 05 carry "superseded" banners. Where they conflict with PROPOSAL or FEATURES, those win |
| 8 | [docs/spikes/](docs/spikes/README.md) | The read-only measurement scripts behind every number |

**Precedence:** user instructions > AGENTS.md rules > PROPOSAL v0.2 > FEATURES.md > research docs. You *may* overturn PROPOSAL and FEATURES decisions after challenging them (that's part of the mandate), but log each change with its reason in the decision log.

---

## 2. The product in one page

**The problem.** Most code and commits are now written by AI agents working in chat sessions (Claude Desktop/Code, Codex, T3 Code). The human's job has shifted to **reviewing** what agents changed, across **many repos at once**, and agents spawn a new **git worktree per session**. Classic Git clients are built around one repo and one checkout at a time, are heavy (GitKraken) or blind to agents (GitHub Desktop), and make you import each repo by hand. The user currently reviews in VS Code, which is heavy (measured here: **945 MB working set, 2.18 GB private, 20 processes**) and file-viewer-centric. AI development also leaks worktrees and branches until the disk fills: the user's SSD filled and froze their screen.

**The product.** A lightweight desktop Git client that is:
- **Multi-repo, with zero setup:** add one or more parent folders, and repos stream in automatically and stay live.
- **Worktree-aware:** every agent worktree (Claude, Codex, T3, Cursor, Copilot) appears under its repo as "repo · branch" with a tool icon. That includes Codex worktrees stored outside your folders.
- **Review-first:** live uncommitted changes, history, a file viewer, and a calm unified diff, with an email-like "unread" layer keyed by git blob ID, so reviewed work stays read when an agent commits it.
- **Hands back to the agent:** copy as prompt (`@path:line` plus snippet), "Open in Claude / Codex / T3 Code / editor / terminal", and later, review comments become a prompt.
- **AI-first commit:** one button. The user's own agent CLI writes the message, the app commits, and you edit afterwards if you want. Writing the message by hand is the progressive-disclosure path.
- **Free up space:** safely finds stale agent worktrees, leftover folders, rebuildable dependencies and build output, and stale branches, then frees disk with proof that nothing unique is lost.
- **Calm:** GitHub Desktop-shaped, a collapsed icon rail by default, unified diff by default, minimal chrome, and pretty dark and light themes.

**It is not** an IDE, an agent orchestrator, a chat or terminal host, or GitKraken. AI actions run only on request through the configured route. API keys are stored only in the OS credential store.

**Positioning:** Git client for AI-assisted development. See the [approved product copy](docs/brand.md#product-copy) for the catchphrase, description and GitHub About text.

---

## 3. What exists today (state of the repo)

**No application code exists.** Everything is research, design and planning.

| Artifact | Where | Notes |
|---|---|---|
| Verbatim brief, feedback, rules | `AGENTS.md` | Keep it current; it's what every future session reads |
| Feature list | `docs/FEATURES.md` | v1 / v1.1 / v1.2 / out, with the AI-native features first |
| Concerns, questions, backlog | `docs/CONCERNS.md` | §1 visual clutter; §2 AI commit; §3 T3 Code; §4 and §4b risks and cleanup; §5 questions; §6 to-dos |
| Decisions | `docs/PROPOSAL.md` | v0.2 plus the decision log in §10 |
| **Working prototype** | `docs/design/mockup.html` | A single self-contained interactive HTML file. Open it in a browser (it uses Google Fonts) |
| Archived prototype | `docs/design/archive/2026-11-30-v0.2-three-pane/` | Frozen first attempt, with 10 screenshots and the user's verdict |
| Free up space screenshots | `docs/design/screenshots/free-up-space/` | 12 screenshots of the cleanup page |
| Screenshot tools | `docs/design/tools/*.mjs` | Headless Edge via `playwright-core`, driving the mockup's global `S` state |
| Research | `docs/research/01–08` | Competitors, AI workflow, shell and frontend, git engine, UX and tokens, challenge review, cleanup research, cleanup disk spike |
| Spike scripts | `docs/spikes/` | All read-only: discovery, spawn cost, status/log timing, AI-trailer scan, bundle sizes, cleanup scan |

### 3.1 What the current prototype demonstrates
The mockup is a functional baseline, **not the final design**. It shows:
- **Layout:**
  - title bar with breadcrumb and Ctrl+K search;
  - sidebar (expandable, or collapsible to an **icon rail** with project tiles, a What's new icon, Add folder, Settings and Expand);
  - repo header with branch/worktree picker, tool label, "Changing" state, Fetch / Push ↑n / Open in ▾;
  - list pane with **Changes · History · Files** tabs and an `Uncommitted · Branch vs main` scope switcher;
  - diff pane (**unified by default**; split is opt-in);
  - status bar.
- **The unread layer:** opening a file or commit for about 1 s marks it read; an optional "Viewed" checkbox; a "changed since you looked" tag.
- **Interactions:**
  - a commit box (manual fields; it **predates AI-first commit**);
  - command palette (Ctrl+K) with shortcuts;
  - keyboard J/K/N/P/V;
  - an ask-agent comment box with "Send to…";
  - "3 files updated · R" no-reflow pill;
  - first-run "Add a folder" with simulated repo streaming.
- **Free up space page:** scan progress, hero number, primary "Remove rebuildable files", second "Remove N finished worktrees", collapsible sections, confirmations, result and restore. Plus a low-disk indicator in the rail.
- **Visuals:** dark and light themes from OKLCH tokens; colorblind (teal/orange) diffs; reduced-motion support.

### 3.2 What the user said about the prototype
- The **workflow and functionality make sense**.
- **There is too much on screen at once.** It suffers from visual clutter and cognitive load: roughly 25–35 chrome elements are visible on the main screen.
- **The collapsed icon-rail sidebar is much closer to what they want**, and should be the default. Expanding it is the progressive-disclosure step.
- **The sidebar categories are confusing:** What's new, Pinned, root-folder groups, Active/Dormant, and nested worktrees are four organizing ideas in one list.
- **GitHub Desktop is the model:** repo ▾ · branch ▾ · fetch/push, then the changes and diff. Keep that calm one-repo focus, but make swapping between **all repos and agent worktrees very easy and AI-native**.
- **Unified diff always by default.** Settings stays reachable when the sidebar is collapsed.
- **Nothing is concrete.** Everything needs heavy challenge and review.

---

## 4. Features (summary; details in FEATURES.md)

| Area | v1 (must ship) | Later |
|---|---|---|
| **Repos** | Root folders, live streaming discovery (Pass 1 stops at repo roots); worktrees read from `.git/worktrees`; submodules from `.gitmodules`; hide/remove; missing-repo state | Scan inside repos (nested), cross-repo search (v1.1) |
| **Worktrees (AI-native)** | First-class "repo · branch" rows with tool icons (Claude / Codex / T3 / Cursor / Copilot); detached HEAD labelled; fast switching (type-to-filter, last-two toggle, "next changing worktree") | Session titles and "agent working" from session files (v1.2, opt-in) |
| **Live changes** | Recursive watcher per worktree, debounced; "Changing" dot (static, pulses once); no-reflow "N files updated · R" pill | — |
| **Review** | Changes · History · Files; unified diff (bought viewer); word-level changes; syntax highlighting; find; copy; binary/image/large-file/line-ending handling; scopes `Uncommitted · Branch vs base` | Single-lane graph, blame, "since you looked" interdiff (opt-in) |
| **Unread layer** | Seen-state keyed by `(repo, path, blob OID)` via `git hash-object` without `-w`; commit read = all its blobs read; "What's new" cross-repo view; first run: 24 h baseline plus "Current changes" | — |
| **Hand-off** | Copy `@path:line` / selection as prompt; "Open in" Claude Code, Claude Desktop, Codex, **T3 Code**, VS Code/Cursor, terminal, Explorer (editable templates) | Line comments → one prompt (v1.1); `getcontext` CLI + `getcontext://` deep link + agent-hook "ready for review" (v1.2) |
| **Git actions** | **AI-first commit** (one button, edit/undo after; manual fields are disclosure); push/pull/fetch buttons shown when relevant; discard to Recycle Bin; undo last unpushed commit; lock-aware writes; GCM + askpass credentials | Branch switch/create (v1.1); hunk staging, stash and similar via palette, later |
| **Free up space** | Step 1 (proposed for v1): scan and size; remove rebuildable files; remove Finished worktrees; leftover folders; cleanup log; palette/settings entry | Step 2 (v1.1): Idle tier, squash detection, branch tidying, Restore, rail indicator refinements |
| **Shell** | Ctrl+K palette (Ctrl+Shift+P alias); dark/light/system; colorblind diffs; settings view; "git not installed" onboarding; error-state table | macOS, Linux, Mica/vibrancy |
| **Explicitly out** | Launching or orchestrating agents · embedded terminal or chat · in-app model calls or stored API keys · AI review or summaries · MCP server in v1 · GitKraken-scale features (graph-first, interactive rebase UI, conflict editor, LFS/submodule/remote management UI, PR creation, issues, team features, plugins) · auto or scheduled cleanup · `--force` · `git gc` | |

---

## 5. Design direction and the review you must run first

### 5.1 The core design problem
The user's top concern is **visual clutter and cognitive load**: too many buttons and too much text competing at once. It is **not** information density (dense code is fine; it's content). The goal, stated precisely in CONCERNS §1:

> *Low visual clutter and low cognitive load: show the content plus only the chrome needed right now, with one obvious focal point, keeping every function reachable.*

Guidelines that apply:
- Nielsen's heuristic #8, aesthetic and minimalist design;
- progressive disclosure;
- Hick's law;
- visual hierarchy and signal-to-noise;
- Apple's "defer to content".

**Success criteria:**
- one focal point per screen;
- **≤ ~12 always-visible chrome elements**;
- a first-time GitHub Desktop user knows what changed and what to do next within **5 seconds**;
- no function becomes unreachable (features move between tiers, they don't disappear);
- no chrome animation unless something just changed.

### 5.2 Leading candidate direction (challenge it; don't just adopt it)
**"Switcher-first + collapsed rail"** (CONCERNS §1):
- **One chrome row:** `[repo ▾ ·3] [worktree/branch ✦tool ▾] [sync button] [Open in]`.
- **Below it:** the changes list plus the unified diff, with one **✦ Commit N files** button.
- **The repo switcher** is a searchable list sorted by **agent relevance**: changing now › unread › dirty › recent. It shows each repo's active agent worktrees. A `·3` badge means activity in other repos. "What's new" is the switcher's top section, or a full-screen overview on launch after a long absence.
- **The worktree switcher** replaces GitHub Desktop's branch dropdown. It lists the main checkout plus every agent worktree with tool, changing, dirty and unread state. One click swaps.
- **Collapsed icon rail by default**, expandable to a full list. Settings is always reachable from it.
- **Fix the category model:** pick **one** organizing principle (e.g. activity-sorted, with folders as a filter) instead of the four in the current sidebar.

### 5.3 The required first design step
Before writing UI code:
1. **Archive** the current `docs/design/mockup.html` per [docs/design/README.md](docs/design/README.md): copy the HTML, capture screenshots, write a feedback README, and add an index row.
2. Run the **simplicity review**:
   - list every element, assign it a tier (1 always / 2 on hover or selection / 3 menus or palette), and target ≤ 12 in tier 1;
   - benchmark against GitHub Desktop, Linear and Arc;
   - run an adversarial "remove things" critique (sub-agents);
   - build **2–3 alternative layouts** in mockups (switcher-first, rail-first, and one wild card);
   - compare them side by side and run a five-second test.
3. Also redesign:
   - the **AI-first commit** flow (one button → message toast with Edit / Undo);
   - **T3 Code** in "Open in";
   - the **Free up space** page, which currently has about 14 elements, over target.
4. Pick the winner, log why, and make it the new working mockup. The real Svelte UI then implements *that*.

### 5.4 Visual system (keep unless the review finds better)
- **Colors:**
  - OKLCH tokens (full CSS block in [research 05 §5.7](docs/research/05-ux-and-visual-design.md), already updated for teal colorblind additions and a hover fix);
  - neutral hue 265, chroma ≤ 0.012; sidebar dimmer than content in both themes;
  - one blue accent (hue 258); violet (hue 300) reserved for "changing";
  - Primer-derived diff colors with text ≥ 8.7:1.
- **Typography:**
  - UI font: Segoe UI Variable / system-ui (0 bytes; Inter optional);
  - code font: bundled JetBrains Mono;
  - 13 px UI, 12.5 px code, tabular numbers.
- **Icons:** Lucide, 16 px, stroke 1.75, used sparingly. Git verbs get text labels.
- **Motion:** 80–320 ms; respects reduced motion; never animate diff content.
- **Window materials:** Mica/vibrancy off in v1.

---

## 6. Technical stack (decided in PROPOSAL §4; challenge it with evidence, don't churn)

| Layer | Choice | Key reason |
|---|---|---|
| Shell | **Tauri 2** (2.13 at time of writing) | ~4–10 MB installer, Rust core, binary IPC. On Windows, RAM is about Electron's: lightness comes from architecture |
| Core | **Thin Rust core**: spawn git, discovery, watchers, SQLite, IPC channels | Solo-scale; logic that can live in TS may |
| Frontend | **Svelte 5 (runes) + plain Vite + TypeScript**, **no SvelteKit** | 13 KB runtime, fine-grained updates, single window |
| UI kit | bits-ui primitives + our CSS tokens; Lucide | Accessible, headless |
| Lists | @tanstack/svelte-virtual | Everything virtualized |
| Diff viewer | **Buy**: bake-off between **@pierre/diffs** (Apache-2.0) and **CodeMirror 6 MergeView**; build only if both fail (a 50k-line diff at 60 fps, copying 200 lines, find) | A custom renderer is the biggest schedule risk |
| Highlighting | Shiki core + JS regex engine in a Web Worker, lazy languages | Quality at ~53 KB gz. **No Monaco** |
| Git engine | **git CLI** (system Git for Windows ≥ 2.37) behind `GitRead`/`GitWrite` traits; persistent `git cat-file --batch`; file reads for HEAD/refs/in-progress state; gix only later if budgets are missed | Windows spawn costs 23–30 ms per process; correctness and credentials come from the real git |
| Persistence | SQLite (rusqlite, WAL) in app data; settings JSON; **hashes only, never file contents** | Seen-state queries; privacy |
| Watching | Recursive watcher per worktree root (`ReadDirectoryChangesW`); ignore-filtered; 300 ms debounce, 2 s max wait; storm fallback | Live "Changing" everywhere |
| AI commit | The user's installed agent CLI (`claude -p`, `codex exec`), non-interactive, no tools; diff on stdin | No in-app model calls, no keys |
| Packaging | NSIS per-user installer, signing, tauri-plugin-updater, winget | Windows-first |

**Budgets** (set after measuring; start here):
- installer ≤ 10 MB;
- idle memory = measured baseline + 60 MB and ≤ 25% of VS Code;
- warm launch ≤ 1 s to the cached sidebar;
- hot-repo refresh ≤ 100 ms p50;
- frontend ≤ 150 KB gz initial.

**Environment:** Windows 11; Git 2.56 with `core.autocrlf=true`; Node 25; Bun 1.2. **No Rust toolchain is installed.** Install rustup with the MSVC toolchain and the Visual Studio Build Tools as the first step of Phase 0. That is authorized by the mandate to implement the whole project. WebView2 is present. T3 Code (Nightly) is installed and registers the `t3code://` protocol.

---

## 7. Architecture essentials (PROPOSAL §5)

- **Domain model:** `RootFolder → Repo (common_dir) → Worktree (path, branch, head_oid, locked, tool_hint)`. Status, branches and commits are derived and cached in memory. Repos, worktrees, seen-marks, scan state and the cleanup log are persisted in SQLite.
- **Discovery:**
  - Pass 1 is a breadth-first walk that stops at repo roots, applies a skip list (node_modules, target, .venv, Library, etc.) and streams results over a Tauri channel.
  - Worktrees come from each repo's `.git/worktrees/*/gitdir`, because Codex stores them in `~/.codex/worktrees` and T3 in `~/.t3/worktrees`.
  - Ignored nested repos are hidden.
  - Don't follow junctions or symlinks; dedupe by canonical path.
  - Cache the list and render it instantly on next launch.
- **Scheduler:** priority queue (visible > user action > background), about 8 concurrent git processes, coalescing per repo, cancellation.
- **IPC:**
  - **commands** for queries;
  - **channels** for streams (scan, status, progress);
  - raw byte responses for blobs.
  
  Never send a whole diff as JSON.
- **Agent detection** (labels only; a bundled signature table plus a user-override file):
  - worktree paths;
  - branch prefixes (`claude/`, `worktree-`, `codex/`, `cursor/`, `copilot/`, `t3/`);
  - trailers (`Co-Authored-By: Claude`, `Claude-Session`, `T3-Head-Moved-At`, …).
- **Error states** (PROPOSAL §5 table): git missing or too old; dubious ownership; invalid gitfile; detached HEAD; rebase or merge in progress (read-only banner); lock contention; push rejected; auth failed; hook failed; WSL or network path ("slow repo"); line-ending-only change.

### 7.1 Non-negotiable safety rules (from AGENTS.md; never relax them)
- **Background reads never take locks:**
  - `GIT_OPTIONAL_LOCKS=0` plus `--no-optional-locks`;
  - `-c gc.auto=0 -c maintenance.auto=false -c core.fsmonitor=false -c core.quotepath=off`;
  - `GIT_TERMINAL_PROMPT=0`;
  - spawn the real `git.exe`, resolved via `--exec-path`.
- **Writes only on a user click.** Pre-check `*.lock`; retry with backoff; **never auto-delete lock files**. In-progress operations make the repo read-only. Worktrees an agent has locked disable destructive actions.
- **Never write into user repos or global git config** without an explained opt-in (`safe.directory`, `fsmonitor`, commit-graph). Store hashes, never copies of file contents.
- **Parent-repo watchers ignore** `.claude/worktrees/**` and `.t3-worktrees/**`.
- **Cleanup:**
  - never `--force`;
  - re-verify every item right before removal;
  - junction-safe deletion;
  - Recycle Bin for anything unique;
  - permanent delete only for regenerable bulk (with clear copy);
  - defer to tools with real cleanup (Codex);
  - never touch agent app data or transcripts.
- **The user's real repos under `C:\Programming_Files` are read-only** for you, during development *and* testing. All write testing happens in your sandbox (§10).

---

## 8. Key research findings and numbers (so you don't redo them)

**Competitors** ([01](docs/research/01-competitive-landscape.md)):
- Folder scanning exists as a one-shot feature (Fork, Tower, SourceGit, GitKraken), but **nobody ships live discovery plus a cross-repo "what changed" view plus agent worktrees**.
- GitButler shares the stack but is single-project, uses virtual branches and is Fair Source.
- Agent apps' review panes only see their own sessions.

**AI workflow on this machine** ([02](docs/research/02-ai-workflow.md)):
- 142 main checkouts, 32% dirty.
- **91 linked worktrees**: 74% T3, then Claude and Codex.
- 99 `t3/*` branches.
- AI-marked commits: median 26% per repo (66% by count).
- Agents almost never appear as the git *author*, and trailers are inconsistent, so use them for display only.

**Shell and frontend** ([03](docs/research/03-app-shell-and-frontend.md)):
- Pure web or PWA is not viable: no folder auto-discovery, no worktrees or SSH, Chromium-only folder access.
- Measured bundle sizes (gzip): Svelte 13 KB, CodeMirror merge 190 KB, Shiki JS 53 KB, @pierre/diffs 93 KB, Monaco diff 800 KB.

**Git engine** ([04](docs/research/04-git-engine-and-architecture.md)), measured on 500 local repos:
- 177 top-level repos found in **0.2 s** warm.
- Process spawn costs **23–30 ms**.
- `status` p50 is 31 ms; all 500 repos take 3.9 s at 8 in parallel.
- `log -200` p50 is 28 ms.
- 10 repos fail with dubious ownership.

**UX** ([05](docs/research/05-ux-and-visual-design.md)): information architecture, flows, keyboard map, full OKLCH token CSS. Partly superseded (see its banner).

**Challenge review** ([06](docs/research/06-challenge-review.md)) drove v0.2:
- write path in v1;
- GitHub Desktop-shaped default;
- implicit unread keyed by blob OID;
- no content snapshot cache;
- buy the diff viewer;
- CLI-only git in v1.

**Cleanup** ([07](docs/research/07-stale-worktrees-and-branches-cleanup.md), [08](docs/research/08-cleanup-disk-spike-results.md)):
- **156 agent worktree folders, 37.6 GB** (T3 27 GB), including **70 leftover folders** git no longer tracks.
- **24 GB (64%) is rebuildable dependencies and build output**; only 3.9 GB is provably safe whole-worktree removal today.
- 140 of 284 branches are provably safe to delete; squash detection with `git cherry` finds about 5× more merged worktrees than ancestry alone.
- A full scan takes about 3½ minutes (sizing 1.78 million files: 40 s cold).
- Hazards:
  - `git worktree remove` may follow NTFS junctions;
  - it may drop the registration even when deleting the folder fails;
  - file modification times are a weak "active" signal.

---

## 9. Open questions: how to proceed without the user

The user's open questions are in CONCERNS §5. Since you work autonomously, **use these defaults**, log each one, and make each easy to change in Settings:

| Question | Default to use |
|---|---|
| Browse vs triage | **Browse** (GitHub Desktop shape) with unread dots; "What's new" available |
| Seen on open vs tick | **Automatic on open (~1 s)**, optional Viewed checkbox |
| Agent tools on day one | **Claude, Codex, T3 Code** (answered by the user) |
| Windows-only v1 | ~~Yes, Windows first~~ Superseded 2026-12-14: Windows, macOS and Linux ([PROPOSAL](docs/PROPOSAL.md)) |
| Lightweight = tiny download | **Yes**, so stay on Tauri |
| Push credentials | Support **both** GCM (HTTPS) and SSH with an askpass helper |
| AI commit CLI | **Auto-detect**; prefer whichever is installed (Claude Code, then Codex); configurable |
| Commit also pushes? | **No**; "Commit & push" as a split-button option |
| No agent CLI installed | **Manual message fields** become the default; no API-key provider |
| Free up space Step 1 in v1 | **Yes** (disk is full) |
| Quiet period | **24 h** |
| Permanent delete of rebuildable files | **Yes, with explicit copy in the confirmation**; Recycle Bin for anything unique |
| Branch restore window | "Restorable for about two weeks; the changes are in main forever" |
| `archive/*` branches | **Protected by default** |
| "Workspace" vs "worktree" | Use **"worktree"** in Settings and technical copy; main UI shows "repo · branch" rows |
| Size refresh | **Only when the page opens**, plus a cheap free-space check for the low-disk indicator |
| Open source / name | GetContext, MIT licensed. Do not publish without user approval. |

---

## 10. Testing mandate: build your own live test world

**Never test writes on the user's real repos.** Create a dedicated sandbox, for example `C:\Programming_Files\Shilocity\igc-sandbox\` (outside this repo, so it is never committed) or under `%TEMP%`, and script it so it can be torn down and rebuilt.

### 10.1 Build a realistic fixture world (scripted, reproducible)
- **Bare remotes and clones:** create local bare repos as "remotes" (`git init --bare`), clone them, push and pull between them. This tests push, pull, fetch, ahead/behind, rejected pushes and upstream-gone branches without any network.
- **Two or three root folders** containing about 20–200 repos of varied sizes. Include nested repos (some inside ignored paths), submodules, a bare repo, a repo with dubious ownership if it can be simulated, a broken gitfile, and junctions or symlinks.
- **Agent worktrees in each tool's real layout:**
  - `<repo>/.claude/worktrees/<name>` on `claude/<slug>` and `worktree-<name>` branches, some `git worktree lock`ed;
  - `<fake-home>/.codex/worktrees/<hex>/<repo>` with detached HEADs (point the app's tool roots at a fake home in tests);
  - `<fake-home>/.t3/worktrees/<repo>/t3-<hex>-<hex>` on `t3/<slug>` branches.
  
  Give commits realistic trailers (`Co-Authored-By: Claude …`, `Claude-Session:`, `T3-Head-Moved-At:`).
- **Stale and cleanup states:**
  - merged by ancestry;
  - **squash-merged** (merge with `--squash` into main);
  - unmerged;
  - dirty;
  - untracked only;
  - ignored-only including a fake `.env`;
  - large fake `node_modules`, `target` and `build` trees (sparse or generated files, sized for sizing tests);
  - **leftover folders** (delete a worktree's `.git` file or registration to make orphans);
  - stale registrations (folder deleted);
  - **NTFS junctions** inside worktrees pointing at a "precious" folder elsewhere, to prove cleanup never follows them;
  - files held open during removal.
- **Agent simulation scripts:**
  - processes that edit files in bursts (hundreds of files, `npm install`-like storms);
  - run `git add` and `git commit` concurrently while the app refreshes, to prove there is no `index.lock` contention caused by the app;
  - hold `index.lock` for a while;
  - start a rebase and leave it in progress;
  - amend and rebase reviewed commits (seen-state must carry over);
  - commit previously reviewed uncommitted work (it must stay read).
- **CRLF:** repos with `core.autocrlf=true` and mixed line endings, plus line-ending-only changes.
- **Big content:** a 50k-line diff, a binary file, an image, an LFS pointer, a minified file, a non-ASCII path.

### 10.2 Test layers
- **Rust:**
  - unit tests (porcelain parsing, discovery classification, tier classification, lock handling, path normalization);
  - integration tests against the fixture world;
  - a property or fuzz test for the porcelain parser.
- **Frontend:** unit and component tests (Vitest); Playwright against the Vite dev build with a mocked transport.
- **End to end:** drive the real Tauri app (tauri-driver/WebDriver, or Playwright against WebView2 via CDP) on the fixture world. Cover every flow in §11.
- **Concurrency and soak:** run the agent simulators while the app is open for 30+ minutes. Assert:
  - no lock errors caused by the app;
  - no missed updates;
  - no reflow under the reader;
  - stable memory.
- **Cleanup safety suite (blocking):** prove that nothing unique is ever deleted. Assert that:
  - junction targets survive;
  - open-file and partial-removal cases are handled;
  - squash detection is accurate;
  - re-verification catches changes made between scan and removal;
  - restore works.
- **Performance:**
  - measure installer size, idle RAM (app plus all `msedgewebview2` children, private working set) and warm/cold start;
  - hot refresh latency, scroll fps on a 50k-line diff, and discovery time on the fixture world;
  - enforce the budgets in §6.
- **Visual and accessibility:**
  - screenshot every screen in dark and light, and colorblind mode;
  - contrast checks; keyboard-only run-through; screen-reader names for badges and glyphs; reduced-motion check;
  - rerun the **five-second test** and the **≤ 12 tier-1 elements** check on the real UI.
- **Read-only smoke test on the real machine** (allowed, read-only): point the built app at `C:\Programming_Files` to verify discovery, worktrees, badges and Free up space *scanning* at real scale. **No write actions there.**

---

## 11. Plan of work (suggested; adapt it, but cover all of it)

| Phase | Work | Exit criteria |
|---|---|---|
| **A. Challenge** (parallel sub-agents) | Re-challenge the idea, scope, stack and design with fresh eyes; check for newer competitors or agent-tool changes since 2026-11-30 (T3/Claude/Codex worktree conventions change often) | A short "challenge round" doc in `docs/research/09-…`; decision-log entries for any changes |
| **B. Simplicity redesign** | §5.3: archive the mockup, element inventory, 2–3 alternative layouts, critique, pick the winner. Include the AI-first commit, T3 Open-in and Free up space redesign | New working mockup that meets the §5.1 criteria; screenshots; user-goal check |
| **C. Phase 0 spikes** | Rust and Tauri setup and RAM measurement; watcher storm test; diff viewer bake-off; streaming discovery; autocrlf blob hashing; AI-commit CLI timing and flags; **cleanup safety spikes on the sandbox**; T3 `t3code://` folder-open check | Shell and diff viewer frozen; budgets set from measurements |
| **D. Scaffold** | Tauri + Svelte 5 + Vite + TS app; Rust core crates (discovery, scheduler, git runner, watch, store, ipc); design tokens; CI-style local scripts (lint, typecheck, test, build) | App launches; empty state; tests run |
| **E. Vertical slices** (each: implement → review → test → commit) | 1 discovery + repo/worktree list/switchers · 2 Changes + diff + live updates · 3 History + Files · 4 unread layer + What's new · 5 AI-first commit + push/pull/fetch + credentials · 6 hand-off (copy as prompt, Open in incl. T3) · 7 Free up space Step 1 · 8 palette, settings, onboarding, error states · then v1.1 items (comments → prompt, Free up space Step 2, branch switch, cross-repo search) and v1.2 items (`getcontext` CLI/deep link, session awareness) | Each slice passes its tests on the fixture world |
| **F. Harden** | Full test suite, soak, performance, accessibility, visual review, adversarial review sub-agents per area | All budgets met; no known bugs |
| **G. Package** | NSIS installer, updater config, icons, README for users | Installer builds and installs; app runs from install |
| **H. Iterate** | Loop challenge → review → test → fix | **You are confident no issues remain** (see §14) |

**Sub-agent usage pattern:**
- Fan out independent work (spikes, slices that don't touch the same files, reviews per area).
- Give each sub-agent a crisp brief with files, goal and definition of done.
- **Have a different sub-agent review each implementation** (don't let authors grade their own work).
- Run adversarial "find what's wrong / remove what's unnecessary" passes after every major slice.

---

## 12. Git workflow for this repo

- No remote is configured. **Commit locally; don't add a remote or push** unless the user asks.
- Work on branches (`feat/<slice>`, `spike/<name>`, `design/<direction>`). Merge into `main` when the slice is green. Keep `main` always building.
- Agents working in parallel should use **git worktrees** of this repo for isolation. That's fitting, given the product. Clean them up when done; the app's own Free up space page should be able to show them.
- Commit small and often with clear messages (what and why). Don't commit build output, `node_modules`, sandbox repos or secrets. Extend `.gitignore`.
- Keep `AGENTS.md`, `docs/FEATURES.md`, `docs/CONCERNS.md`, `docs/PROPOSAL.md` and the decision log current as you go. Archive each mockup before replacing it.

---

## 13. Decision log and documentation duties

- Every decision you make that changes or settles something in PROPOSAL, FEATURES or CONCERNS gets a row in **PROPOSAL §10** (`Changed | From → To | Reason`).
- When an open question from CONCERNS §5 is settled by a default (§9), mark it there as "decided by default (autonomous), revisit with the user".
- Update `AGENTS.md` "Status" as phases complete. Future sessions read it first.
- Keep a short `docs/STATUS.md` (create it) with: current phase, what's done, what's next, known issues, and how to run, test and build.

---

## 14. Definition of done (all must be true)

**Design**
- [ ] The simplicity review is done, and the final UI meets the §5.1 criteria (≤ ~12 tier-1 elements per screen, one focal point, five-second test) in dark and light.
- [ ] Every v1 feature in §4 is implemented and reachable; the v1.1 and v1.2 items are implemented, or explicitly deferred with a logged reason.
- [ ] The visual polish is at "shipped 2026 product" level; colorblind mode, reduced motion and keyboard-only use all work.

**Functionality**
- [ ] Multi-root live discovery, worktree awareness (Claude / Codex / T3 layouts), live changes, unread layer, review, history, files, AI-first commit, push/pull/fetch, hand-off and Free up space all work on the fixture world.
- [ ] All error states in the PROPOSAL §5 table are handled with the specified UX.
- [ ] The concurrency rules are proven: no app-caused `index.lock` contention under agent simulation; no writes without a click; locks never deleted.
- [ ] The cleanup safety suite passes: nothing unique is ever deleted, junction targets survive, and re-verification works.

**Quality**
- [ ] Rust, frontend and end-to-end tests are green; the soak test is clean; budgets are met and recorded.
- [ ] The installer builds and installs on Windows 11; the app runs from the installed build.
- [ ] A read-only smoke run on the real `C:\Programming_Files` succeeds with no write actions.
- [ ] A final independent adversarial review (fresh sub-agents) finds no blocking issues.
- [ ] The docs are current (AGENTS, FEATURES, CONCERNS, PROPOSAL decision log, STATUS, and a user README).

If anything blocks completion that only the user can resolve (for example code-signing credentials), finish everything else, document the blocker in `docs/STATUS.md`, and stop there.
