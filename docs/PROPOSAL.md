# Proposal: a lightweight, multi-repo Git client for the AI-agent era

*Status: design spike **v0.2**, 2026-11-30. Synthesized from the five research docs in [`research/`](research/) and revised after the adversarial review in [`research/06-challenge-review.md`](research/06-challenge-review.md) (see §10, decision log). **Amended 2026-12-10** by the [work-first redesign](design/REDESIGN.md) the owner approved: see the [last table of §10](#work-first-redesign-2026-12-10). The five steps are implemented, with [parallel review amendments on 2026-12-12](design/PARALLEL-REVIEW.md). [STATUS.md](STATUS.md) says what the app does today.*

> **Pitch:** *Every repo under your folders, and every worktree your agents spin up, in one calm, fast window. See what changed, read it, commit it, push it. No VS Code required.*

> **Confirmed direction (user feedback, 2026-11-30):** the agent-worktree focus and the hand-off model are exactly what's wanted. The app must stay **part of the AI development experience, not become its own workflow**: it shows what agents did and hands control back to them, and never orchestrates them. The full feature list, the AI-native features and the "is this feature in scope?" test are in [FEATURES.md](FEATURES.md).

> **Work first (owner decision, 2026-12-10):** with agents writing the code, the app is where you read what they did and decide what happens to it. It opens on recent work across all repos, shows one continuous Review per piece of work, and makes commit, pull request and a second-opinion review one AI-written click each, through the user's own CLI. [REDESIGN.md](design/REDESIGN.md) has the evidence and the chosen UI.

---

## 1. The reframe (what the research changed)

| Original assumption | What the evidence says | Consequence |
|---|---|---|
| "Auto-discovering repos from a parent folder is the novel idea." | Fork, Tower, SourceGit, GitKraken and Sourcetree (Mac) already offer a **one-shot scan**. Nobody keeps discovery **live** or shows changes **across** repos. ([01 §1, §7](research/01-competitive-landscape.md)) | Discovery is table stakes, but make it live and instant (177 repos in **0.2 s** here). The wedge is what sits on top of it. |
| "The human reviews diffs per commit." | Agent tools moved review to **uncommitted worktree changes**. Here, **45 of 142 checkouts** and **39 of 91 agent worktrees** are dirty. ([02 §2](research/02-ai-workflow.md)) | Uncommitted changes are as important as history, so the **commit path belongs in v1**. |
| "Organize by repo and branch." | There are **91 linked worktrees across 10 repos**: 74% T3 Code, then Claude and Codex. Codex keeps worktrees in `~/.codex/worktrees`, **outside any parent folder**. | Model it as **Root folder → Repo → Worktree**. List worktrees by reading `.git/worktrees`, not by walking the disk. Show them as "repo · branch" rows. |
| "Integrate with AI tools." | [Agent tools already offer review](research/12-parallel-review.md). A local checkout can include changes from several sessions. Git authorship and trailers are unreliable signals for identifying the tool. | **Agent-agnostic.** Use local Git state for navigation, give feedback via clipboard and Open in, and run selected AI routes only on a click. |
| "Is GitButler or GitKraken already this?" | GitButler uses the same stack but is single-project, built on virtual branches, and Fair Source. GitKraken is per-repo and heavy. | The open space: **multi-repo + worktree-aware + lightweight + "what's new" state**. |
| "Tauri is far lighter than Electron." | On Windows, WebView2 *is* Chromium, so idle RAM is about the same as Electron. Tauri's real wins are a **~4–10 MB installer** and a **Rust core**. VS Code here used **945 MB working set / 2.18 GB private**. | Keep Tauri. Make it light through **architecture**, and **measure** before setting a budget. |

**Positioning:** Git client for AI-assisted development. See the [approved product copy](brand.md#product-copy) for the catchphrase, description and GitHub About text.

---

## 2. Product principles

1. **Work first, in a familiar frame.** The app opens on a "Recent work" list across all repos. Each piece of work has the tabs Review · History · Files under a `repo · branch ▾` header. Power features (palette, J/K keys) are there but never required.
2. **Read first, and the next step is one click.** Reading diffs is the main activity. One button is always the next step (commit, then pull request), written by the user's agent CLI. Push, pull and fetch stay visible.
3. **A review mark follows the content.** "Mark reviewed" folds a file away. The mark survives the agent committing the file, and the file comes back if the agent edits it again.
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
| 2 | **Sidebar: Recent work** (redesign) | To review shows folders with unread files and activity in the last 3 days. Uncommitted shows local edits of any age, including reviewed edits. Each repository shows up to five matches plus the current match if needed. Rows identify the tool when known, branch or work name, age and file counts. To review can be emptied by folder or as a whole ([Review all](#review-all-2026-12-25)). The heading opens the main folder. Ctrl+P searches all checkouts. Open on first run, then as the user left it. The rail keeps Work and Settings. Hide repo, remove folder, and a greyed "missing" state with Locate… or Forget. |
| 3 | **Work view** (default, redesign) | Header `repo · branch ▾`: the combined switcher opens checkout search, folder details and Commands. The branch name has its own menu. Tabs **Review · History · Files**. |
| 4 | **Review** (redesign; replaces Changes) | Everything the work changed against its base branch on one page: Uncommitted, then each commit. Live, lock-free refresh. The diff never reflows under the reader; a "3 files updated · R" pill appears instead. "Mark reviewed" folds a file. A file changed again after review comes back as "Changed since you read it", with "Show only what is new". Generated files fold under one line. See [FEATURES §1.3](FEATURES.md). |
| 5 | **The next step** | One button offers Commit N files, then Open pull request or Push, then the pull request's status. The configured writer drafts the message, title and description. `gh` opens the pull request. **Edit message** and **Undo** follow eligible commits. The menu offers manual entry, file selection and push only when applicable. Selected-file drafts require separate confirmation. The button waits during recent writes with "Skip wait". Conflicts block it. See [FEATURES §1.5](FEATURES.md) and [CONCERNS §2](CONCERNS.md). |
| 6 | **Push / Pull / Fetch** | Visible buttons in the repo header: "Push ↑2" only when ahead, "Pull ↓1" when behind. Pull is `--ff-only`; a diverged branch offers a choice between merging the remote and replacing it. Credentials come from Git Credential Manager or the SSH agent. Nothing is fetched in the background. |
| 7 | **Discard / undo** | Discarded files go to the **Recycle Bin**. "Undo last commit" (`reset --soft`) is offered only while the commit is unpushed. |
| 8 | **History** | Virtualized commit list. Selecting a commit shows a multi-file diff in one scroll. Unread commits are marked. No agent badge: trailers are too inconsistent to trust. |
| 9 | **Diff viewer (bought, not built)** | Chosen in a Phase 0 bake-off: **@pierre/diffs** (Apache-2.0) vs **CodeMirror 6 MergeView**. **Unified by default at every width** (user decision, simplicity: one view to learn); split is opt-in and remembered. Word-level changes, syntax highlighting, find, copy. Placeholders for binary files, image previews, a big-file guardrail, and a "line endings only" notice. |
| 10 | **Files** (read-only) | Lazy tree plus viewer at any ref, with changed files marked. Ctrl+P fuzzy-finds a file. |
| 11 | **Review marks + Recent work** | Per-file review marks keyed by **git blob ID** (see §5), set by "Reviewed" on a file, on a folder or for the whole list. A commit is reviewed when its files are, so reviewing uncommitted work **carries over** when the agent commits it. First run: commits older than 24 h count as reviewed. Recent work replaces "What's new". |
| 12 | **Hand-off** | "Open in editor / terminal / Claude / Codex / **T3 Code** / Explorer" via editable command templates. Copy `@path:line` or the current selection as a ready-to-paste prompt. **Notes on lines** (redesign, was v1.1) collect beside the code and go to the agent's tool with one button, as one prompt in `path:line` form. |
| 13 | **Recent file changes** | Filesystem events update the row and briefly pause the commit action. The worktree tool is a hint. The writer and session state remain unknown. |
| 14 | **Shell basics** | Command palette (Ctrl+K, with Ctrl+Shift+P as an alias), dark/light/system themes, colorblind diffs, a Settings view, a "Git not installed" onboarding screen, and an error-state table (§5). |
| 15 | **Free up space** | Sidebar, rail, Settings and palette access to scoped local scans, agent hints, ignored build file compression, verified ordinary worktree removal, merged local branch deletion and branch name recovery. Confirm an exact selection and recheck each item. [Design](design/CLEANUP.md) · [FEATURES §1.8](FEATURES.md#18-free-up-space-on-windows) |
| 16 | **Clone repository** | Clone from a URL into an explicit Windows destination. Save the checkout directly into the catalog. [Clone design](design/CLONE.md) |
| 17 | **AI help with reading, on a click** (redesign) | Ask → Review changes runs the user's agent CLI over the unread changes and puts findings beside the lines, to add to the notes or dismiss. "Walk me through it" has the CLI order the files, with a sentence on each. Nothing runs without the click. See [FEATURES §1.3](FEATURES.md). |
| 18 | **Everyday Git** (redesign, was v1.1) | Branches, set aside, update from the base, merge into the base, conflicts and unfinished operations, revert, ignore. [Decision](#everyday-git-2026-12-22) · [FEATURES §4](FEATURES.md#4-git-actions) |

### v1.1
Overlap warning when two active worktrees touch the same file. Cross-repo search of commit subjects and file names. Opt-in notification when an agent stops writing.

### v1.2
`getcontext` CLI and `getcontext://` deep link (`open`, then `notify` for agent hooks). Opt-in reads of `~/.claude/sessions` and Codex threads to show "Agent working" and session titles. Pull requests from cloud agents that have no local folder, opt-in. Session titles on Recent work rows.

### Explicitly out (or much later)
Launching or orchestrating agents · embedded terminal · API keys outside Windows Credential Manager · AI fallback between routes · MCP server (revisit for "agent pulls my review notes") · full commit graph (maybe a single-lane gutter later) · interactive rebase or cherry-pick UI · hunk/line staging · blame · tags · merge editor · LFS, submodule and remote management UI · issues, team features · any AI run the user did not click for · plugins · general operation log (until more write verbs exist).

---

## 4. Technical stack

| Layer | Decision | Why | Rejected |
|---|---|---|---|
| Shell | **Tauri 2.13**, selected after the [Windows baseline](spikes/tauri/README.md) | Rust core, binary IPC and a 1.09 MiB baseline installer. | Electron, Avalonia, browser, terminal ([03](research/03-app-shell-and-frontend.md), [06 §6](research/06-challenge-review.md)) |
| Rust/TS split | **Thin Rust core**: spawn git, discovery, watchers, SQLite, IPC channels (~2–4k lines). Parsing, the seen model and grouping may live in TypeScript. | Solo developer, new to Rust, AI-assisted | A fat Rust core |
| Frontend | **Svelte 5 (runes) + plain Vite + TypeScript**, no SvelteKit | 13 KB runtime and fine-grained updates; a single window needs no router | React, Solid |
| UI kit | Native elements (`<dialog>`, `<button>`) with our CSS tokens; **Lucide** icons | Accessible and headless | Full component suites |
| Lists | **@tanstack/svelte-virtual** | Virtualizes history, file lists and the sidebar | — |
| Diff viewer | **@pierre/diffs 1.7.2** as the integration candidate, lazy-loaded through an app adapter | Preserved Git hunks, found deleted and added text, and reached 60 FPS in the [headless Edge bake-off](spikes/diff-viewer/README.md). Measure plain-text-first launch, mixed-side copy and reduced syntax assets on WebView2. | CodeMirror with Git ranges remains the fallback, with deleted-line find to be addressed. |
| Highlighting | Shiki core + JS regex engine in a worker, lazy languages (~53 KB gz), via whichever viewer wins | VS Code-quality grammars, light on weight | Shiki WASM, highlight.js |
| Git engine | **git CLI only in v1**, in one Rust module. HEAD, branch and in-progress state come from plain file reads; reads are coalesced and stop when idle. A persistent `git cat-file --batch` per open repo was planned and is not built: nothing measured needs it yet. **gix becomes a later optimization**, used only if measured latency misses budget. | Log is 28 ms p50 and status 31 ms p50. The real cost is the **23–30 ms Windows process spawn**, which file reads and coalescing avoid. gix ships breaking releases monthly and risks diff and CRLF parity. ([04](research/04-git-engine-and-architecture.md)) | libgit2/git2 |
| Git install | **System Git for Windows ≥ 2.47**, detected at first run with a winget one-liner if missing. Not bundled. | Saves ~40–50 MB and uses the user's credential, SSH and LFS config | Bundled MinGit (revisit if support load demands it) |
| Persistence | **SQLite** (rusqlite, WAL) in app data for repos, worktrees, settings, seen-marks and scan state. Persist Git identities and metadata. | One local store with indexed review state and schema versioning | Snapshot cache (cut, see §10) |
| Watching | **Recursive watcher per worktree root** (on Windows, one handle per root; ~230 here). Events are filtered through the ignore matcher, with a 300 ms trailing debounce, 2 s max wait, and storm or overflow fallback to polling. Fallback if the spike fails: watch the hot repo, plus `.git` fingerprints for the rest. | Live "Changing" state everywhere is the feature | Setting `core.fsmonitor` on user repos |
| Fonts | **Segoe UI Variable** for the UI and **Cascadia Code** for code, with Segoe UI, Cascadia Mono and Consolas fallbacks (2026-12-12). | Native rendering, no font payload and readable narrow rows | Bahnschrift and bundled fonts |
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
│ git runner (real git.exe; lock-free env for reads; -z porcelain;             │
│             one process per read; the user’s credential helper for network)   │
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

**Review and next step (redesign, 2026-12-10):**

- The Review is `git diff <merge-base>` against the base branch, plus untracked files from `git status`. The spike confirmed it is one continuous view across a commit ([research 10 §6.3](research/10-redesign-research.md)).
- A piece of work is in To review when it has unread files and changed in the last 3 days. The window is one constant to tune.
- A recent event in that folder pauses the next step with an explicit override. Opening another existing checkout is safe.
- AI actions use the chosen route on a click. Drafts can use a CLI or a direct API. Review and reading order use a read-only CLI. Pull requests go through `gh pr create`.
- Pull request state is read through `gh` when a checkout is opened or fetched. Nothing polls in the background.
- The manual pull request form offers generation when a verified CLI is available. It fills the fields and waits for a separate publish action.

**Concurrency rules (non-negotiable):**

- **Background reads:**
  - run with `GIT_OPTIONAL_LOCKS=0`, `--no-optional-locks`, `-c gc.auto=0`, `-c maintenance.auto=false`, `-c core.fsmonitor=false` (unless the user enabled it), `-c core.quotepath=off`, `GIT_TERMINAL_PROMPT=0`;
  - spawn the **real** `git.exe` resolved via `--exec-path`, which saves ~6.6 ms per spawn.
- **Writes:**
  - happen only on a click. Commit, push and opening a pull request each need one;
  - pre-check `*.lock`, then retry with jittered backoff;
  - **never auto-delete lock files**.
- **Repo state:**
  - an in-progress rebase or merge puts the repo in a read-only banner state;
  - locked worktrees (Claude locks running agents) disable destructive actions.
- **User network operations** (push, pull, fetch) *do* allow credential prompts: GCM, plus our askpass helper.
- **Nothing is written to user repos or global config** (`safe.directory`, `fsmonitor`, commit-graph) without an explained opt-in.
- A first publish shows a local Git config confirmation before recording the upstream. The push and pull request commands require that confirmation for a branch without an upstream.
- **Parent-repo watchers ignore** `.claude/worktrees/**` and `.t3-worktrees/**`, even when unlisted in `.gitignore` (4 of 10 repos here).

**Agent detection** (display only, never gates behaviour). A bundled signature table plus a local user-override file. Signals:

- worktree paths;
- branch prefixes (`claude/`, `worktree-`, `codex/`, `cursor/`, `copilot/`, `t3/`);
- trailers (positive signal only).

**Error states (v1 must handle):**

| State | UX |
|---|---|
| Git missing or < 2.47 | Onboarding screen with a winget command and a link |
| Dubious ownership (`safe.directory`; 10 repos here) | Row warning, an explanation, an opt-in fix that shows the exact config line |
| Invalid gitfile / broken worktree | Greyed row, "Forget" |
| Detached HEAD | Label "detached @ abc123" (normal for Codex) |
| Rebase or merge in progress | Read-only banner naming the operation |
| Lock contention | "Another tool is using git here", auto-retry, then a Retry button |
| Push rejected (non-fast-forward) | "Pull first" with guided pull |
| Auth failed | git stderr plus Retry; never store credentials |
| Hook failed | Show the hook output in a sheet |
| WSL or network path | Labeled "network folder": no watcher, read every 2 minutes, one at a time and last. Untracked files stay listed, since hiding new files would break a review |
| Line-ending-only change | A notice instead of a full red/green diff |

---

## 6. UX and visual design

*Rewritten 2026-12-10 for the redesign. The earlier layout is in the [simplicity review](design/SIMPLICITY.md) and the [archive](design/archive/2026-12-10-checkout-picker/README.md).*

- **Layout:** the owner chose "One page" ([REDESIGN §11](design/REDESIGN.md)).
  - A 48 px top bar with `repo · branch ▾`, Pull or Push when applicable and Open in. Find Commands inside the switcher or via Ctrl+K.
  - A 276 px Recent work sidebar or a 64 px rail that narrows to 52 px on small windows.
  - One page for the open work, with Review · History · Files, contextual review help and the next step on the right.
  - The active Review tab opens the searchable file list above the patch at every width. Notes and findings share a contextual margin or a lower shelf.
- **Default screen:** the last work the user had open, on Review, with Recent work beside it. On first run the sidebar is open.
- **Visual language:** *a calm reading surface with one loud thing on it.*
  - Graphite and pale gray surfaces with iris selection in [both themes](../DESIGN.md).
  - Keep commit available and quiet during review. Emphasize review or copying notes when those tasks are active.
  - **One letter per agent tool:** T for T3 Code (teal), C for Claude (orange), X for Codex (violet), a branch icon for other folders.
  - **Amber means one of two things:** "changed since you read it" or recent file activity.
  - Green and red identify additions and removals. Iris identifies selection, focus and the primary action.
  - The dot in the sidebar is static. Only a status the user is waiting on moves.
  - Settings offers teal additions and orange deletions.
- **Keyboard:**
  - Everything is reachable by mouse; shortcuts are accelerators, listed in the `?` sheet and in the palette.
  - `J/K` between files, `N` for the next unread file, `Enter` on a code line to start a note, arrow keys in menus, `Ctrl+P` checkout search, `Ctrl+Shift+J` next review, `Ctrl+K` / `Ctrl+Shift+P` palette. The rest of the list is not settled for the redesign.
  - **Push has no default chord.** **Ctrl+Z is never git-undo.**
- **Prototype:** [`design/redesign/ui/`](design/redesign/ui/index.html) (interactive, dark and light, simulated data). [Control counts and test results](design/REDESIGN.md#11-the-ui-round).

---

## 7. Roadmap and effort

| Phase | Goal | Exit criteria |
|---|---|---|
| **0. Spikes** (~2 wk) | De-risk and freeze the stack | (a) Rust toolchain, Tauri hello-world, then a Shiki-worker + virtual-list build. **Measure RAM** (app + WebView2 children), warm and cold start. **Freeze the shell.** (b) Recursive-watcher storm test on ~230 worktree roots (`npm install`, buffer overflow). (c) **Diff viewer bake-off** (buy by default). (d) Streaming discovery over a Tauri channel. (e) Blob-OID hashing parity under `core.autocrlf=true`. (f) AI commit CLI timing. (g) Cleanup safety on throwaway repos: junction hazard, partial removal, squash detection, sizing time, and agent tools' reactions. |
| **1. v1** (~9–13 wk solo, AI-assisted; a rough estimate from [06 §S9](research/06-challenge-review.md)) | Features 1–14 | The user reads agent changes across several repos **and commits and pushes** without opening VS Code. |
| **1b. Work-first redesign** (approved 2026-12-10, five steps merged on `main`) | Recent work list and header → continuous Review → next-step button → notes hand-off → AI review | The first-use tasks in [design/redesign/tests/](design/redesign/tests/) pass with people before release |
| **2. v1.1** | Cleanup Step 2, search, branch create | — |
| **3. v1.2** | `getcontext` CLI, deep link, session files, cloud-agent pull requests | — |
| **4. Platforms & polish** | macOS, Linux, Mica, graph gutter, blame, gix if budgets are missed | — |

**Cut line, if time runs out around week 8:** ship 1–8, 10 and 14. Recent work (11) degrades to bold-unread in History only. Hand-off (12) degrades to "Open in editor" plus "Copy path". "Changing" (13) is limited to the open repo.

---

## 8. Top risks

| Risk | Mitigation |
|---|---|
| WebView2 RAM higher than hoped | Measure in Phase 0 and freeze the shell then. The user-facing goal is relative (≤ 25% of VS Code) |
| Recursive watchers on ~230 worktrees are too costly | Phase 0 storm test. Fallback: hot repo watched, `.git` fingerprints elsewhere |
| A bought diff viewer is a young API (@pierre/diffs 1.2 → 1.7 in 2026) | Wrap it behind our own component. CodeMirror 6 is the stable alternative |
| Windows spawn cost (23–30 ms) | File reads for HEAD and refs, coalesced reads, none while idle; a persistent `cat-file --batch` or gix later if needed |
| Convention churn (paths, prefixes, trailers) | Bundled signature table plus user overrides |
| Discovery noise (two-thirds of repos found are nested; 271 inside ignored paths) | Pass 1 only, ignored nested repos hidden, Active/Dormant grouping, Hide repo |
| GitButler or the Copilot app adds multi-repo review | Move fast on multi-repo + worktree-aware + unread; stay agent-agnostic |
| The redesign measured 15 persistent app controls with the sidebar open and 14 collapsed in the browser fixture, against a target of about 12 | Compare reducing repeated file actions and test with people. [Clutter review](design/redesign/CLUTTER.md) |
| Pull requests need `gh`, a sign-in and the network, in an app that is otherwise local | On a click only; state read on open or fetch; Push remains without `gh` |
| AI review costs the user's subscription and takes tens of seconds | On a click only, with progress and Stop |
| File activity can have many causes | "Skip wait" reveals the actions after recent changes. Session state is an optional later overlay |

---

## 9. Open questions for the user

1. ~~Browse or triage?~~ **Answered 2026-12-10:** work first. The app opens on Recent work, grouped by repository.
2. ~~Is "seen" automatic on open, or only when you tick "Viewed"?~~ **Answered 2026-12-10:** explicit, with "Mark reviewed".
3. ~~Which agent tools must be recognized on day one?~~ **Answered:** Claude, Codex and **T3 Code**, all first-class.
4. **Is Windows-only acceptable for v1?**
5. **Does "lightweight" mean a tiny download?** If a ~100 MB installer bought a TypeScript-only codebase (Electron), would that be acceptable?
6. **Push credentials:** HTTPS through Git Credential Manager, SSH keys with passphrases, or both?
7. **Smaller v1 in ~2–3 months, or a fuller one in ~5–6?**
8. **Name and license.** GetContext is free and open source under the MIT license.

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
| Name and publication | Open → **GetContext, MIT licensed, developed locally** | The handoff reserves publication decisions for the user |
| Product copy | Follow the [brand guide](brand.md#product-copy) for the catchphrase and description | See the [naming decision](research/product-naming.md) |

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
| Viewed state equivalence | Destination blob alone → **repository-scoped file transition**, including prior and final object, mode, and rename paths | A staged change, commit, or rebase can carry the same transition. When the base actually changes, its delta needs review. [Review state](../crates/getcontext-core/src/git/review.rs) |
| Windows discard | Path-based Shell recycling → **Explorer handoff until a file-identity-safe route is proven** | Scratch fixtures showed that the Shell can recycle a replacement file or follow a changed directory link. [Recycle Bin spike](spikes/cleanup/WINDOWS-RECYCLE-BOUNDARY.md) |
| Window title bar | Separate system title bar → **one compact toolbar with window controls and an optional system frame** | The user requested a single row to give more space to the diff. The integrated design keeps a drag area and a system title bar option. [Window toolbar research](design/WINDOW-TOOLBAR.md) |
| Clone discovery | Folder discovery → **folder discovery plus a distinct URL-first clone action** | The empty workspace makes the operation discoverable, and the palette keeps it reachable in a populated workspace. The app registers the finished checkout without adding its parent as a scan root. [Clone design](design/CLONE.md) |

### Work-first redesign (2026-12-10)

The owner approved [REDESIGN.md](design/REDESIGN.md) with every recommended answer ("i approve of everything you recommend"), then chose the UI ("build layout A with your work-first AI-first design").

| Changed | From → To | Reason |
|---|---|---|
| What the app opens on | One checkout, with repositories in the sidebar → **Recent work across all repos, grouped by repository** | Parallel agent work was hard to find. Both test participants miscounted fresh work in the old layout. [REDESIGN §4](design/REDESIGN.md) |
| Sidebar default | Collapsed rail → **open on first run, then as the user left it** | First-use tests favored open; the header menu and the rail count work either way |
| Reading | Changes tab plus History, with a scope switch → **one continuous Review against the base branch**, grouped as Uncommitted and commits | Agent work arrives partly committed. A review mark already survives a commit |
| Viewed state | Marked about one second after opening, optional Viewed → **explicit "Mark reviewed"**, which folds the file and moves on | One page shows every file at once, so "opening" no longer means anything |
| Since-you-looked | v1.2, opt-in cache → **"Show only what is new" on a file that came back** | The amber "changed since you read it" needs it to be useful. The mechanism is open ([CONCERNS §2b](CONCERNS.md)) |
| Commit button | Under the file list → **one next-step button, top right**: commit, then pull request, then status | One place for the decision the human still makes |
| Pull requests | Creation out; read-only status in v1.2 → **create through `gh` on a click, with AI-written title and description; status for the open checkout** | Opening pull requests is delegated wherever agents are used ([research 10 §2](research/10-redesign-research.md)). Cloud-agent pull requests stay later and opt-in |
| AI review | Out → **findings and a reading order, on a click, through the user's CLI** | The owner's AI-first steer. Review is the bottleneck in every dataset found |
| AI rule | AI commit is the one sanctioned AI feature → **four: commit message, pull request text, review findings, reading order.** Still no in-app model call, no stored key, nothing without a click | Same mechanism as AI commit |
| Committing while an agent writes | Allowed → **the next step waits, with "Commit anyway"; the branch menu will not switch that folder** | "Never fight the agents" in practice |
| Notes to the agent | v1.1 tray → **v1: notes in a margin beside the code, one hand-off button whose label says what will happen** | It closes the loop the product exists for |
| Branch switch | v1.1 → **v1, from the branch name in the header** | Neither test participant could switch a folder's branch in the old layout |
| Layout | Checkout picker and collapsed rail, 12 controls → **layout A, "One page"**: sidebar, one page, notes margin | Owner's choice between two layouts shown side by side ([REDESIGN §11](design/REDESIGN.md)). It costs more on screen: 38 controls open, 21 collapsed |
| Fonts | Segoe UI Variable and bundled JetBrains Mono → **Bahnschrift and Cascadia Code**, both part of Windows 11 | Part of the chosen UI; nothing to bundle |
| Session titles on rows | Open → **later, optional** | The design works on what Git knows |
| AI routes (2026-12-11) | Claude Code subscription only, "no stored key" → **a chosen route per task: Claude Code, Codex, OpenCode, or the DeepSeek or OpenAI API for drafts; Claude Code or OpenCode for review. Keys only in Windows Credential Manager; no fallback between routes** | The owner asked for working Claude, Codex, OpenCode and DeepSeek paths in subscription and key modes. [Decision record](spikes/ai-commit/MODULAR-AI.md) |

### Parallel review (2026-12-12)

| Changed | From → To | Reason |
|---|---|---|
| Finding work | Two bottom disclosures → To review and Uncommitted filters, with Ctrl+P for all checkouts | Reviewed local edits were disappearing until they aged out. The filters answer different questions. |
| Moving on | Palette-only next changing checkout → Next review and Ctrl+Shift+J | Move through multiple projects by explicit choice and skip recent writes. |
| Reading | Empty margin → file overview on wide windows, compact menu otherwise | Show scope, reviewed count, generated paths and file states before deep reading, without model calls. |
| Density | Repeated mark buttons → current, hover, focus and touch access | Preserve direct action on the active file. Use Segoe UI Variable for UI and Cascadia for code. |
| Partial commits | Manual message only → optional draft on the exact prepared selection | Review and commit leftover files without including unrelated paths. Explicit form confirmation remains mandatory. |
| Conflicts | Conflict-only state could suggest publication → blocked next step | A conflict is unresolved even when no path can be committed. |
| Loading the viewer | Static import for note keys → shared line helper | Keep the diff renderer out of the entry script until a diff is mounted. |

See the [audit and screenshots](design/PARALLEL-REVIEW.md) and [research](research/12-parallel-review.md).

### Compact menus (2026-12-12)

The owner found permanent dropdown labels added clutter. Use a chevron on Review and on the separate commit menu button. Explain choices inside each menu and keep accessible names and hover hints. Retain the all-file scope on the immediate action. [Screenshots and rationale](design/REVIEW-ACTIONS.md)

### Review actions (2026-12-12)

[Design and tests](design/REVIEW-ACTIONS.md) · [Research and dissent](research/17-review-actions.md)

- Keep the two columns and twelve desktop controls. Label Changed files and Browse repo separately. Reveal revised work inside collapsed groups and avoid guessing between matching checkouts.
- Keep one-click commits when each path has one version. A mixed staged and working path requires the version form, including for commit and push. The multi-file subset route starts empty. Filter without changing selection.
- Skip wait reveals the current options. Reset on a new write event in that checkout, a checkout switch or commit. Recheck the checkout and writer after the disclosure. Distinguish unfinished notes from copied feedback.

### Simpler review (2026-12-12)

[Design and measurements](design/QUIET-REVIEW.md) · [Research](research/16-review-clutter.md)

- Keep both filters. A folder displays the file count for that filter. Show the other count, tool, path and age on demand.
- One active Review tab shows unread work and opens the file list. Move detailed progress, the base and path actions there. Keep N, J and K. Starting from another view, activate Review once to read and again to browse files.
- Retain the named reviewer, Open in and the separate commit choices. Remove the redundant toolbar, per-file outlines, repeated tool name and second sparkle. Keep feedback beside the code.

### Worktree reader (2026-12-12)

[Decision and native comparison](design/WORKTREE-READER.md) · [Research](research/15-review-layout.md)

- Keep one full-height work list. Either scope exceeding eight folders enables dense rows and a field that can find hidden siblings.
- Use Overview, progress and a next unread action across the page. Keep the right margin available for notes. Explicit marking and selected commit confirmation remain independent.
- One foreground request shares a status read between checkout actions and Review. Defer inactive review reads until selection. Background summaries still cover every affected checkout. Filesystem events can request a follow-up without discarding the first usable result.

### Return to review (2026-12-12)

The [interrupted review design](design/RETURN-TO-REVIEW.md) amends the workflow audit and earlier header and interaction specifications. See [interrupted review research](research/14-interrupted-review.md).

| Decision | Reason |
| --- | --- |
| One repository and branch switcher above Review, History and Files. Commands inside the switcher and on Ctrl+K. | The old menus duplicated work and suggested an in-place branch change. Search actual folders and keep branch identity visible. |
| Preserve both work filters. Show unsent notes and drafts inline or in a separate group. | A fully reviewed, clean checkout can still need a correction. Store counts with summaries and load note text for the selected checkout only. |
| Remember a file anchor and fold choices for the displayed revision. Hold drafts in memory and flag them after refresh. | Returning to another project should preserve reading intent without retaining new copies of patches. |
| Emphasize review and handoff while keeping one-click commit. Make review tasks explicit in one menu. | A user can finish by asking for changes, saving a stray file, publishing or simply moving on. Copying text still requires a manual paste. |
| Reconcile History marks against the aggregate comparison and refresh all views on accepted changes. | The same path can describe different patches. Never assume a per-commit mark covers all local work. |

### Readable review (2026-12-23)

[Evidence, measurements and costs](design/READABLE-REVIEW.md)

| Decision | Reason |
| --- | --- |
| Changed words are loudest, then the gutter, then the row. New and deleted files are plain code with a colored gutter. | Tint covered 40% of the window and the line outshouted the word that changed. |
| The app's own syntax colors, none of them red or green. | Keywords looked removed and tags looked added. |
| List the open folder's files in the sidebar. A long review then opens on its code. | Nothing visible said how many files there were or which were left. It replaces "no permanent file list" and takes no new column. |
| Say "reviewed" and "left", not "unread". | One state had five names. |
| Match lines by likeness before comparing their words. | An edit below an added line was compared with the wrong one. |
| Green and red that people with red-green color blindness can tell apart, plus a bar beside every changed line: solid for added, broken for removed. | The old pairs were 0.2 to 2 apart in simulation, so only the signs told them apart. Standard colors that work beat a setting people have to find. |
| Keep one colorblind setting, teal and orange, and make it stronger. | Blue would sit too close to the purple accent. People who miss blue cones are served by the standard colors. |
| Purple fill only for what is being read. Settings and Cleanup name no folder above them. | History filled four things at once. A folder's name above app-wide pages said they were about that folder. |

### Review all (2026-12-25)

To review works like an inbox, so it needed a way to be emptied. The owner asked for it "per folder or per all".

| Decision | Reason |
| --- | --- |
| Reviewing all is the Reviewed mark on many files, per folder or for the whole list. | One idea. A separate "cleared" state with its own way back was drafted first, and the owner found it confusing. |
| The folder's checkbox takes the place of the tool's letter under the pointer or the focus. | No column, no badge and no menu for something used now and then. |
| "Reviewed all" stands in the line above the list, only while that list has something to review. The rest of the line says only "Last 3 days". | It is the one new visible control. The label is the word on a file's own checkbox. The line used to say "Folders" and "Files to review" as well, which the owner found pointless. |
| No confirmation. Undo in the message takes back exactly the marks that click made. | A question before every click costs more than taking one back. Nothing in Git changes. |
| Only what the list had counted is marked. Files written later, new commits and conflicts stay. | An agent may write between the reading and the click. Nobody has seen that work, not even as a number. |
| The click marks what the app remembers of its last reading, by the files' sizes and write times. Git names the versions afterwards, in the background. | Reading 37 folders again took 19 to 37 seconds on a busy PC. A file that is committed before Git has named it comes back, which is the safe side. |
| Reviewed folders that wait for a push fold into one line under the list. | They kept rows in To review after everything was reviewed, so the list never looked done. |

### Workflow audit (2026-12-12)

| Decision | Reason |
| --- | --- |
| Preserve the one-checkout review. Use a path list on entry above eight unread files and let the reader expand. (Since 2026-12-23 only with the sidebar hidden.) | Give a large change a quick local overview without starting a model or reading every patch. |
| Identify files changed since review. Infer baseline age only from known commit ownership. | Newly edited and merge-only work can otherwise be skipped. |
| Track missing summaries by checkout, retry within bounds, and separate canonical traversal from promoted rows. | Partial scans and large worktree groups must remain navigable without implying complete coverage. |
| Scope marks and asynchronous results to their source. Expire findings on refresh. Freeze prompt text and note IDs during confirmation. | A moving checkout must not silently redirect an operation or change a preview. |
| Show the checkout in the selected commit form. Compare the selected version directly with HEAD for draft and preview. | A discarded index-only line must stay out of a working-file draft. |
| Use an available-width notes tray, larger code, explicit line announcements and on-demand credential fields. | Preserve reading space and distinguish changed lines across the supported window sizes. |

[Design and remaining tradeoffs](design/WORKFLOW-AUDIT.md) · [Research](research/13-ai-workflow-audit.md) · [Tests](STATUS.md#workflow-audit-december-12-2026)

### Free up space (2026-12-12)

| Changed | From → To | Reason |
| --- | --- | --- |
| Disk cleanup | Estimated savings and preselected tiers → actual drive capacity, measured lengths, action groups and empty selections | Earlier measurements included unique, shared and ignored data. Nothing changes from opening this page. |
| Build output | Permanent removal → file-only NTFS compression after confirmation | An ignored path and a lockfile cannot establish that every file is reproducible. |
| Linked checkout | Recursive Git removal → exclusive Windows handles for confirmed entries only | Ignored data, late files, junctions and partial registration loss reproduced in disposable fixtures. Keep the branch. |
| Branches | Deferred → compare expected tips, verify ancestry and reflog history, then permit create-only recovery | A local ref can be tidied with little effect on disk usage. Old reflog entries do not return. |
| Agent lifecycle | Generic app labels → probable host with evidence, opt-in Codex thread association, managed folders protected | A name cannot prove inactivity. Owners can share, snapshot or reuse worktrees. |
| Confirmation | Display-only scan → expiring native plans, explicit review, one-use confirmation, stop on failure, local receipts | Background discovery and other Git writers can change what the user reviewed. |
| Bulk review | Direct shortcuts for matching results by type or all eligible folders on the chosen drive. Branches require a separate choice. | Branch deletion has little storage benefit. A project and its checkout can live on different drives. |
| Scan scope | Check registration pointers before enumeration, avoid split-index reads and allow skipping remaining branch proofs. | Git can probe other drives or touch shared index files. Completed disk checks remain useful when branch enumeration runs long. |
| Branch outcomes | Guard the parent directories and leaf files and verify both the ref and log after the transaction. | [Windows tests](research/15-cleanup-review.md#five-findings-checked) reproduced metadata loss and a partial change despite a successful Git response. |
| Cleanup alongside review | Pause new status and Recent work checks, finish the current reads and protect folders with pending feedback. Keep Select all for every nonempty eligible group. | [Integrated checks](research/15-cleanup-review.md#integrated-review) covered a split index, an unfinished draft, a late note and the single-result case. |
| Cleanup discovery | One Cleanup shortcut in the workspace footer and rail. Keep Settings and palette access. | The owner found the feature hard to locate. Its scope crosses checkouts, and [one footer button](design/CLEANUP.md#workspace-shortcut) keeps the diff and commit controls unchanged. |

[Interaction design](design/CLEANUP.md) · [Sources](research/14-agent-cleanup.md) · [Safety limits](CONCERNS.md#4b-free-up-space)

### Everyday Git (2026-12-22)

The owner asked for a production-ready app that also works for everyday Git, and left the choice of features open. The measure was the loop an AI-assisted developer repeats all day: see what an agent did, accept it, reject it, or send it back, across several folders at once.

| Decision | Reason |
| --- | --- |
| Accepting work without a pull request is part of the app: merge into the base, keeping the commits or as one. | Many projects have no pull requests. Without it, reviewed work could only be finished in a terminal. |
| Rejecting is as easy as accepting: discard to the Recycle Bin with Undo, revert, undo the last commit. | Half of reviewing agents' work is saying no. Nothing may be lost on the way. |
| Branches get a menu on the branch name, the one new always-visible control. A branch open elsewhere opens that folder. | Git refuses to check out a branch twice, and with agent worktrees that is the normal case, not an error. |
| Stash is called "set aside", belongs to its branch in the UI and is found by commit ID. | The stash list is shared by all worktrees, so positions move while agents work. |
| Setting aside builds the stash entry itself, and Git then clears the folder only where every file is still the saved one. | `git stash push` stops halfway on an open file and deletes files that an agent creates while it runs. The entry stays an ordinary stash. |
| Conflicts get a list, whole-file choices and a prompt for the agent, but no merge editor. | The agent that wrote the code resolves them best. The app shows what is left and finishes the operation. |
| Merges are predicted with `git merge-tree` before they start. | A preview that touches nothing beats cleaning up afterwards. |
| Every write goes through one checked context: expected branch and commit, one write per repository, lock retries, no time limit, no `--force`. | Agents write in the same repositories at the same moment. A timer that kills Git mid-checkout destroys work. |
| The app's own background reads and the writes that change files take turns, each waiting at most four seconds. | Windows does not let Git replace a file that is being read. The app's own status reads could make its Discard or Set aside fail halfway. |
| The interface says "folder", not "checkout". The code and these documents keep "checkout". | A reader knows folders. "Checkout" names a Git command, a branch switch and a working copy at once. |
| Left out: partial-file staging, amend, blame, graph, tags, rebase and cherry-pick UI, merge editor, LFS and submodule management. | An agent does these on request. Each would add screens that reviewing does not need. |

[Feature list](FEATURES.md#4-git-actions)
