# 06 - Challenge review of PROPOSAL.md

*Adversarial review, 2026-11-30. Target: [`../PROPOSAL.md`](../PROPOSAL.md) (spike v0.1), checked against research docs 01-05 and a handful of independent checks. This review does not edit the proposal; every finding ends with the change it recommends.*

---

## 0. Verdict in one paragraph

The research is strong and most of the technical caution in the proposal is right. The proposal's problem is **product shape and scope, not stack**. It turned "GitHub Desktop's intuitiveness, for many repos, alongside AI tools" into "a keyboard-driven review inbox with persistent seen-state". That is a defensible wedge, but it is a power-user concept, and it postpones the things the user explicitly listed (commit, push, pull) to v1.1. Meanwhile v1 carries infrastructure that a solo developer doesn't need yet: a gix engine, a three-tier refresh, a content-addressed snapshot cache, a remotely updatable signature table and a hand-built diff renderer. The proposal also contains internal contradictions: the "agent live" badge can't work with the refresh design, and "seen" state doesn't survive the commit that agents make right after you review their work. Recommendation: **ship a GitHub-Desktop-shaped multi-repo client with an "unread" layer on top**, not an inbox-first app. The revised v1 is in §6.

## 1. What I verified independently

| Claim | Check | Result |
|---|---|---|
| Tauri 2.13 is current | crates.io API | **Confirmed**: 2.13.0, published 2026-11-28. |
| gix has no push; status lacks fsmonitor and untracked-cache acceleration | gitoxide `crate-status.md` | **Confirmed**: push unchecked, fsmonitor-for-status unchecked, untracked-cache-accelerated walk unchecked. |
| Tauri issue #5889 shows Tauri RAM ≥ Electron on Windows | Issue page | **Confirmed but misapplied.** It measured both shells *loading postman.com and vscode.dev* (399 vs 318 MB, 370 vs 312 MB). That is a heavy-website benchmark, not an idle lean-app baseline. It supports "no RAM win", but it says nothing about whether 150 MB is achievable. |
| An idle Tauri 2 Windows baseline is ~70-100 MB | Web search | **Unverifiable.** The blog figures (30, 42 and 80 MB) disagree and give no method. Microsoft's WebView2 docs only say memory depends on content and on the processes spawned. The 150 MB budget rests on an estimate. |
| @pierre/diffs licence "not confirmed" (03 open question) | npm registry | **Resolved: Apache-2.0**, v1.7.2. Buying it is legally fine. |
| Windows line endings matter here | `git config` on this machine | `core.autocrlf=true` (global and system), and `credential.helper=manager`. Working-tree bytes ≠ blob bytes for most text files on this machine. See M5. |
| `design/mockup.html` exists | File listing | **Missing.** The proposal (§6) links a mockup that doesn't exist in `docs/`. |

---

## 2. Must change

### M1. Commit, push, pull and fetch belong in v1, with a visible commit box

- **Claim (§3):** v1 is read-only. The commit composer, push and pull are deferred to v1.1.
- **Why it's a problem:**
  - The user listed "*optional* staging, committing, pushing and pulling" as part of the ask. "Optional" means *not forced on you*, not *not built*.
  - The evidence argues the other way: 45 of 142 main checkouts and 39 of 91 worktrees are dirty (02 §2). Agents routinely leave work uncommitted.
  - With a read-only v1, the review loop ends with "now go back to VS Code or a terminal to commit". Yet the proposal's own exit criterion is "the user stops opening VS Code".
  - Research doc 01 (§4 item 6, Recommendation 6) lists the minimal write path as **core**. The proposal overrode that without saying why.
  - Hidden behind `C` only, commit is undiscoverable for a GitHub Desktop user.
- **Change:**
  - Move into v1: commit (all changed files by default, per-file checkboxes, summary plus description), push, pull (`--ff-only` by default; on divergence, explain and offer "Pull with rebase"), fetch (manual, plus optional background), and discard file (to the Recycle Bin or with a confirm).
  - Show the commit box **visibly at the bottom of the Changes list**, GitHub Desktop style. It can be collapsed, but it is on screen. Keep `C` and `Ctrl+Enter` as accelerators.
  - Keep in v1.1: branch switch, the op-log undo, the cleanup assistant and the overlap warning.
  - Lock-aware writes (pre-check `*.lock`, backoff, never auto-delete) move into v1 with the write path. They are cheap.

### M2. The default experience should be GitHub-Desktop-shaped; "seen" should be implicit, like email unread

- **Claim (§2, §6):**
  - "'Seen' is the core primitive."
  - The primary screen is Review scoped to Inbox.
  - "Success means the user spends a morning pressing `J`, `N` and `V`."
- **Why it's a problem:**
  - The user asked for "intuitive", "simplicity first" and "GitHub Desktop's intuitiveness". A triage inbox with explicit per-file `V` checkboxes, scope switchers and `J/N/V` muscle memory is a Graphite or Linear power-user model.
  - It asks the user to adopt a *process*: mark every file seen, or the counts nag. People who don't adopt it see ever-growing unseen counts, which is the opposite of calm.
  - The user's stated pain is "read file contents and per-commit diffs across many repos, without VS Code's weight". That is a *browse* need first and a *triage* need second.
- **Change:**
  - Default landing is **Repos**: a sidebar of repos and worktrees (sorted by recent activity, see S3). Selecting one gives the familiar **Changes · History · Files** tabs with a list plus a diff.
  - "Unseen" becomes a **bold-row / dot** treatment, like unread mail. **Opening** a commit or file marks it seen implicitly, after it has been in view for about 1 s.
  - The explicit "Viewed" checkbox stays as an optional per-file control for people who want GitHub-PR-style progress.
  - **"What's new"** (the Inbox) stays as the *first sidebar entry* with a count. It is a view, not the mandatory home.
  - Rewrite the success metric: "the user reads agent changes across several repos and commits or pushes without opening VS Code."
  - Put the keyboard map in a `?` sheet and in palette hints. Never require it.

### M3. First run must not show an empty Inbox

- **Claim (§3 #3):** "On first run everything is marked seen, so the Inbox starts at zero."
- **Why it's a problem:**
  - The first-impression moment is "add `C:\Programming_Files`, see what my agents have been doing". The proposal answers it with "All caught up" while about 80 working trees hold uncommitted agent work.
  - Implemented as specified, "mark all seen" for uncommitted files also means hashing (and, under the proposal's snapshot cache, *copying*) every dirty file in every discovered worktree at first launch. One repo alone has a 3,105-line status output (04 §6.3). That is a disk and CPU spike at exactly the moment "fast" is being judged.
- **Change:**
  - Baseline commits only: commits older than 24 h are seen, and newer ones are unseen.
  - Show **uncommitted changes as "Current changes"**, outside the seen/unseen accounting, until the user opens them.
  - Hash lazily, when a file is opened or marked, never in bulk at first run.

### M4. Cut the content-addressed snapshot cache and the "Since last seen" diff scope from v1

- **Claim (§3 #4, §4 Persistence):** a "content-addressed snapshot cache" stores old versions of uncommitted files, so "Since last seen" can diff old against current.
- **Why it's a problem:**
  - **Privacy.** It silently copies user source, *including untracked files* (this is where `.env`, keys and scratch notes live when not ignored), into `%APPDATA%`, unencrypted and outside the user's backup or deletion habits. That contradicts the spirit of "nothing is stored inside user repos" and the 02 guidance to avoid secrets.
  - **Cost.** It needs retention, garbage collection, size caps and binary exclusions. None of these are specified.
  - **Complexity.** It adds a third diff scope (`Uncommitted · Since last seen · Branch vs base`), which is one concept too many for an "intuitive" product.
  - Research doc 02 actually proposed storing **only blob hashes**. The snapshot cache was added in synthesis.
- **Change:**
  - v1 stores only `(worktree, path, blob-oid)` hashes. A file whose hash changed since you saw it shows "**changed since you looked**" and is re-shown in full.
  - The scopes are `Uncommitted · Branch vs base`.
  - Revisit since-seen interdiffs in v1.2, and only with an opt-in cache that is restricted to tracked text files, size-capped (e.g. 200 MB LRU), excludes untracked files, and has a "Clear review cache" button.
  - An alternative that avoids the copy: a private object directory owned by the app, written via `GIT_OBJECT_DIRECTORY`. It still copies content, so the same privacy rules apply.

### M5. Seen-state must carry across the commit, and must hash the way git does (CRLF)

- **Claim (§5 domain model):**
  - Commits are keyed `(repo, commit_oid)`.
  - Uncommitted files are keyed `(worktree, path, content_hash)`.
  - "A file whose content survives an amend or rebase keeps its seen state."
- **Why it's a problem:**
  - **Double review.** The commonest agent flow is: the agent edits, you review the uncommitted diff and mark it seen, then the agent commits. Under these keys the new commit is a fresh **unseen** item, and you are asked to re-review exactly what you just read. This happens every time an agent commits. That is 66% of commits by count here, and the user says "most commits are AI commits".
  - **CRLF.** This machine has `core.autocrlf=true`. A hash of raw working-tree bytes (CRLF) never equals the committed blob OID (LF), so even a smarter carry-over rule fails on Windows unless hashing applies git's clean filters.
  - The "survives an amend or rebase" claim only holds for per-file keys. A `(repo, commit_oid)` key is new after any amend or rebase.
- **Change:**
  - Key seen-state **per file by git blob OID**: compute `git hash-object --stdin-paths` (no `-w`, so filters apply and nothing is written), or the gix equivalent.
  - Derive commit seen-state: a commit is seen when every `(path, new blob oid)` it introduces was seen. This gives automatic carry-over from uncommitted to committed, and across amend and rebase. Research doc 04 Recommendation 6 already proposed `(commit oid, path, blob oid)`.
  - Treat LFS pointers and binary files by OID only.

### M6. The "agent live" badge contradicts the refresh architecture

- **Claim (§5 Agent detection #4; badge priority #1):** "Agent live" = file churn in the last ~30 s plus `index.lock` flicker. It is the top-priority sidebar badge, in violet.
- **Why it's a problem:**
  - **The proposal only watches the hot repo** (§4 Watching). Warm repos use `.git` stat fingerprints, which research doc 04 §3.2 itself admits are blind to working-tree edits ("dirty-worktree edits are invisible to it"). Agents editing files in a background worktree don't touch `.git/index` until they run git. So the badge can only light for the repo you are already looking at, which is the one place you don't need it.
  - **`index.lock` flicker is not agent-specific.** Claude Desktop polls git about every 10 s and briefly takes `index.lock` (02 §1.2, §5). So an idle Desktop session makes repos look "live", and so do editors, `npm install` and the user's own saves.
  - A violet "machine is working" claim that is wrong in both directions destroys trust in the first week.
- **Change:**
  1. Call the v1 badge "**Changing**" (neutral, not agent-branded), and drive it from real file events.
  2. Run a Phase 0 spike on Windows: **one recursive `ReadDirectoryChangesW` watch per worktree root** (about 230 here), filtered through the ignore matcher. On Windows a recursive watch is one handle per root, not one per directory, so the Linux/macOS limits that motivated the tiered design don't apply on the launch platform. If it holds up (CPU under `npm install` storms, overflow handling), it *replaces* fingerprint polling for dirty detection.
  3. Reserve "**Agent**" labelling for strong signals only: the opt-in `~/.claude/sessions` read (with a pid-alive check), hooks via `getcontext notify`, and worktree path conventions for *which tool*, not *whether it is live*.

### M7. Decide "buy" for the diff renderer in Phase 0, not "build"

- **Claim (§4):** a "custom virtualized Svelte component… The diff *is* the product, so own it". @pierre/diffs is only a fallback "if time-boxed".
- **Why it's a problem (solo developer):**
  - A production diff viewer is several months of edge cases, not a component:
    - unified and split views with synchronized horizontal scroll;
    - word-level ranges;
    - sticky multi-file headers;
    - collapsed context with expanders;
    - **text selection and copy across virtualized rows** (rows outside the window don't exist in the DOM);
    - **find-in-diff** (browser Ctrl+F can't see virtualized rows, so you must build search);
    - **screen-reader access** to a virtualized grid;
    - long-line handling, tab width, CRLF and no-newline-at-EOF markers;
    - binary and image placeholders;
    - syntax tokens mapped across both sides.
  - The proposal also plans line selection with `A` comments on top of it.
  - This is the single largest schedule item in v1, and it competes directly with the features the user asked for.
  - The recorded blocker on buying ("licence not confirmed", 03) is resolved: **@pierre/diffs is Apache-2.0**. It already ships Shiki highlighting in a worker pool, split and unified views, and a virtualized multi-file `CodeView`.
- **Change:**
  - Phase 0 item (c) becomes a **bake-off**: @pierre/diffs (vanilla, restricted language set) versus CodeMirror 6 `MergeView` (190 KB gz; gives search, selection and accessibility for free, at one instance per file, lazily mounted) versus a custom prototype.
  - The default is **buy**. Build only if both bought options fail a concrete test: a 50k-line diff at 60 fps, copying a 200-line selection, and find working.
  - Keep the Rust row model only if the bought renderer accepts precomputed hunks. Otherwise let it diff in a worker, which is fine for v1.

---

## 3. Should change

### S1. Remove gix from v1 entirely; simplify the refresh tiers

- **Claim (§4):** the hybrid `GitRead`/`GitWrite` engine uses gix for hot reads, gated on a benchmark spike, plus three refresh tiers and a global scheduler.
- **Why:**
  - The data doesn't demand gix for v1.
  - Per-repo log is 28 ms p50, and history is read only for the *selected* repo.
  - Blobs can come from one persistent `git cat-file --batch` process per open repo, which costs one spawn and is then microseconds per object.
  - HEAD, branch and in-progress state come from plain file reads.
  - Ahead/behind needs one `rev-list --left-right --count` *only when refs change*.
  - Status for 500 repos takes 3.9 s at parallelism 8, as a **background warm-up once**, not per tick.
  - Meanwhile gix brings monthly breaking releases, a write-back audit, and parity risk on CRLF and attributes (04 open questions).
- **Change:**
  - v1 is CLI-only behind the `GitRead` trait, which is still worth having.
  - Make the gix spike a Phase 4 optimization, triggered only if measured sidebar latency misses budget.
  - Collapse the tiers to **watched** (per M6) and **visible-on-demand**, with one scheduler of about 8 slots, kept as specified.

### S2. Don't hard-code a 150 MB RAM budget before measuring, and decide plan B at Phase 0

- **Claim (§4):** idle private memory (app plus all WebView2 children) ≤ 150 MB with 50 repos, CI-enforced. Avalonia is "the plan B shell" if exceeded.
- **Why:**
  - The only number behind 150 MB is 03's *estimate* (90-150 MB). My web check found no credible measured idle Tauri 2 baseline on Windows.
  - The budget leaves no headroom for a Shiki worker (a second JS heap), two self-hosted variable fonts, and a few thousand diff rows.
  - "Plan B = Avalonia" *after* building a Svelte UI is a full rewrite, not a mitigation. Also, the user's real comparison is VS Code at **945 MB working set / 2.18 GB private**, so even 200 MB is a 4-10x win.
- **Change:**
  - Phase 0 (a) measures a hello-world, then a Shiki-worker plus virtual-list build.
  - Set the budget at *measured baseline + 60 MB*, and state the user-facing goal as "**≤ 25% of VS Code**".
  - The shell decision is final at the end of Phase 0. No plan B after Phase 1.
  - Also measure **cold start after reboot**. A first WebView2 launch is slower than warm, so the ≤ 1 s target should be "warm launch".

### S3. The sidebar will drown in repos; design for 177 repos and 91 worktrees

- **Claim (§3 #2):** repos are grouped by root folder with worktrees nested, plus two badges.
- **Why:**
  - Pass 1 alone yields 177 repos here. Only 50 had commits in 6 months, and half of those are team or third-party clones.
  - 67 of the 91 worktrees are T3 worktrees named `t3-<8hex>-<16hex>`, which are unreadable.
  - An alphabetical folder tree of 177 rows is not "intuitive". The 05 doc mentions sort-by-activity, but the proposal doesn't adopt it.
- **Change:**
  - Within each root, show an **Active** section (activity in the last 14 days, or dirty) and a collapsed **Dormant (n)** section.
  - Add pinning.
  - Label worktrees by **branch name** (or the opt-in session title), never by folder hash, and collapse more than 3 worktrees as "+N".
  - Add "Hide repo" and "Remove folder" to v1.
  - Show "missing" repos (moved or deleted) greyed, with "Locate…" or "Forget". 04 already has `missing_since`, but the UI was never specified.

### S4. Missing pieces the write path makes v1-critical

These are absent from the proposal, or present only in research docs:

- **Git not installed or too old.** The proposal never decides between system git and bundled MinGit (04 left it open). Recommendation:
  - Require Git for Windows ≥ 2.37.
  - Detect it at first run and show one screen with a winget command and a link.
  - Don't bundle (it saves about 40-50 MB and avoids "which git").
  - Revisit if support load demands it.
- **Credentials for push and pull.**
  - Background reads set `GIT_TERMINAL_PROMPT=0`. User-initiated network operations must **not**, or HTTPS pushes fail silently.
  - Rely on Git Credential Manager (`credential.helper=manager` here), which shows its own window.
  - For SSH keys with passphrases, set `GIT_ASKPASS`/`SSH_ASKPASS` to a small helper that prompts in-app. SourceGit uses itself as askpass (04 §1.2).
  - Never store credentials.
  - Show "authentication failed" errors with the git stderr and a "Retry" button.
- **CRLF and autocrlf.** Hashing per M5. Show a "line endings only" notice instead of a full red/green diff when the only changes are CR/LF (`--ignore-cr-at-eol` toggle).
- **Large and binary files, LFS.**
  - Binary gets a placeholder with size, plus an "Open" action.
  - Images get a side-by-side preview (cheap in a webview).
  - LFS pointers are labelled.
  - The 1-2 MB / 20k-line highlighting guardrails from 03 apply.
- **WSL and network paths** (`\\wsl$\…`, mapped drives). Spawning Windows git on them is very slow. Detect them and mark them "slow repo" (status `-uno`, no watch).
- **Error states.** Write one table covering:
  - dubious ownership (10 repos here);
  - invalid gitfile;
  - detached HEAD;
  - in-progress rebase or merge (read-only banner);
  - push rejected (non-fast-forward);
  - hook failure (show hook output);
  - lock contention.
- **Settings model.**
  - One JSON settings file in app data, edited through a Settings view.
  - Covers: roots, exclusions, depth, editor and agent launch templates, theme, density, diff options, background fetch on/off.
  - No per-repo settings in v1.
- **Accessibility.** Covered for colours. Missing for the virtualized diff and list (M7), focus order across three panes, and screen-reader names for badge glyphs.
- **i18n.** English-only is fine for v1. Still pass `-c core.quotepath=off` and use `-z` everywhere so non-ASCII paths render; 04 includes this, the proposal's rules don't.
- **Onboarding without agent tools.** The pitch and empty states say "agents" everywhere. Make agent features show up only when detected. Without agents, it should read as a plain, nice multi-repo Git client.

### S5. Keyboard choices collide with the user's existing muscle memory

- **Claim (05 §3.7):** `Ctrl+Shift+P` = Push, `Ctrl+Z` = undo last git operation, and bare letters `A/C/E/V/J/K`.
- **Why:**
  - The user lives in VS Code, where `Ctrl+Shift+P` opens the command palette. Mapping it to **push**, a network write that is hard to undo, is a trap.
  - `Ctrl+Z` as "undo git op" collides with text undo in the commit message box, and v1 has no op log anyway.
  - Bare-letter shortcuts are fine, but only if every one also exists as a visible button or menu item.
- **Change:**
  - Give push **no default shortcut** (it is a visible button), or a deliberately unusual chord such as `Ctrl+Shift+K`. Leave `Ctrl+P` as go-to-file, which already matches VS Code.
  - Make `Ctrl+Shift+P` an **alias for the palette**.
  - Drop `Ctrl+Z` for git undo until the op log exists, and even then only when focus isn't in a text field.

### S6. Three panes don't fit common laptop widths

- **Why:**
  - The sidebar (240) plus list (340) leaves about 700 px for the diff at 1280 px, which is a 1920 px laptop at 150% scaling.
  - Split view there gives about 45 monospace columns per side, so most agent code wraps or scrolls.
- **Change:**
  - Below about 1400 px of effective width, default to unified diff.
  - Auto-collapse the sidebar to an icon rail when a diff is focused (`Ctrl+\` already exists).
  - Let the list pane collapse into a file dropdown in the diff header.
  - Spec breakpoints in the design doc.

### S7. Colour semantics: too much blue, and a pulsing violet in a "calm" UI

- **Why:**
  - Accent (258), selection (258), hunk header (258), info status (240) and colourblind-mode additions (250) are all blue. In CB mode, an added line under a selected or focused row, or next to a hunk header, loses its distinct meaning.
  - Violet (300) next to a blue unseen pill is a known tritan confusion pair. A glyph is paired, but only at 6 px.
  - If agents author most work, a **continuously pulsing** violet dot across several worktrees all day contradicts principle 8 ("Calm UI") and becomes noise.
- **Change:**
  - In CB mode, move the accent and selection to a neutral-plus-outline treatment, or shift the CB addition hue to teal (about 200).
  - The "Changing" dot (M6) is static by default. Pulse for 3 s on change, then hold.
  - Give the ✦ agent-commit badge a text tooltip.
  - Test all tokens under a deuteranopia/tritanopia simulator before freezing them.

### S8. Accuracy and hygiene fixes in the proposal text

- "66% of commits are marked" is commit-weighted and dominated by two team repos. The **per-repo median is 26%**, and the user's own repos are 36% (02 §2). Quote the median, or both.
- The mockup link (`design/mockup.html`) points to a file that doesn't exist. Remove it or create the mockup.
- "Signature table … JSON-updatable" implies a remote update channel, which contradicts "no network beyond git". Bundle it with releases, plus a local user-override file.

### S9. Add a solo-developer effort estimate and a cut line

- **Why:** the proposal has no estimate. The developer has no Rust toolchain installed yet (03), and v1 as specified is large.
- **My estimate (solo, AI-assisted, Rust newcomer):**

| Plan | Rough effort |
|---|---|
| Proposed Phase 0 + v1 | **~18-26 weeks** |
| Revised v1 (§6) | **~9-13 weeks** |

Breakdown of the proposed v1:

| Work | Effort |
|---|---|
| Phase 0 | 2 wk |
| Discovery, registry, watchers and scheduler | 3 wk |
| Status, history and diff model | 3 wk |
| Custom renderer (selection, find, accessibility) | 5-7 wk |
| Seen model with snapshot cache and Inbox | 3 wk |
| Files viewer | 1-2 wk |
| Hand-off and palette | 1-2 wk |
| Theming, packaging, signing and updater | 2-3 wk |

These are estimates, not measurements.
- **Change:** put an estimate in §7, and define a cut line: what ships if time runs out at week 8.

---

## 4. Consider

- **C1. System UI font.** Use `Segoe UI Variable` on Windows (with system-ui elsewhere) instead of bundling Inter. It is zero bytes, matches native rendering, and fits "extremely lightweight". Keep a bundled mono (JetBrains Mono), since Windows has no good default.
- **C2. Defer discovery Pass 2.**
  - Here Pass 2 costs 3.4 s warm / 21.7 s cold to find mostly ignored repos (hidden anyway), 33 submodules (enumerable from `.gitmodules`) and 12 untracked nested repos.
  - v1: Pass 1, worktrees from `.git/worktrees`, and submodules from `.gitmodules`, plus a manual "Scan inside repos" action.
  - The default of hiding ignored nested repos is right.
- **C3. Cross-repo search.**
  - Missing entirely; the palette only finds names.
  - A cheap v1.1: search commit subjects across active repos (`git log --grep` fanned out through the scheduler), and fuzzy file search across repos.
- **C4. OS notifications.** An opt-in toast "repo-x: 12 files changed and settled" (no events for N s) would give most of the value of v1.2 hooks with zero setup. Off by default.
- **C5. Keep `getcontext` small.**
  - `getcontext open <path>` plus the deep link is enough for v1.2.
  - `getcontext notify` needs a running-instance IPC channel. That is fine, but it makes hooks a support surface.
  - Gate it on whether the user actually wires up hooks (02 notes most won't).
- **C6. Worktree vocabulary.**
  - Users who don't think in worktrees will see "the same repo three times".
  - Render worktrees as "**repo-name · branch**" rows with a tool icon, and keep the word "worktree" in tooltips and Settings only.
- **C7. Op log scope.** With only commit, push, pull and discard in v1, Recycle Bin discards plus "Undo last commit" (`reset --soft HEAD~1`, offered only when the commit is unpushed) cover 90% of it. Build a general op log only when more write verbs arrive.
- **C8. "Draft commit message" via the user's CLI.** It is cheap, and it is the one place AI help fits a human-made commit. Consider pulling it into v1.1, not v1.2.

---

## 5. Agree / validated

- **Tauri + Svelte 5 + plain Vite, no SvelteKit.** The reasoning is honest (no RAM win on Windows; the win is installer size, a Rust core and architecture). The version is verified. GitButler and GG are real precedents.
- **Web-only / PWA rejected.** It can't discover folders, has no worktrees or SSH, and needs a CORS proxy. Correct.
- **Monaco rejected; Shiki core with the JS engine in a worker.** The measured weights justify it.
- **Agent-agnostic, zero built-in LLM, no orchestration, no MCP in v1.** Strongly agree. This is the clearest product-boundary decision in the doc.
- **Lock-free reads** (`--no-optional-locks`, `GIT_OPTIONAL_LOCKS=0`, `gc.auto=0`), never auto-deleting locks, and in-progress operations making the repo read-only. Matches GitHub Desktop and Lazygit practice, and fixes real 2026 agent collisions.
- **Spawning the real `git.exe`** (−6.6 ms/spawn) and **~8 concurrent processes**. Measured, cheap and correct.
- **Enumerating worktrees from `.git/worktrees`.** The only way to catch Codex's `~/.codex/worktrees`. An excellent finding.
- **Pinning views to OIDs; nothing written into user repos or global config** (including `safe.directory` and `fsmonitor`) without opt-in.
- **Parent-repo watchers ignore `.claude/worktrees/**` and `.t3-worktrees/**`.** A real problem, measured (4 of 10 repos).
- **Hiding ignored nested repos by default.**
- **Clipboard "Copy as prompt" and "Open in…" templates** as the integration bus.
- **SQLite for review state** is justified once review marks exist. It is cheap, and the indexed queries are real.
- **Colourblind diff mode, glyphs alongside colour, reduced motion, opaque OKLCH diff tokens, text labels on git verbs.** Good accessibility hygiene. Mica off in v1 is right.
- **NSIS per-user installer, signed, updater on GitHub Releases.**

---

## 6. Stack alternatives, steelmanned

**Electron (the strongest alternative).**
- **Steelman:**
  - The proposal concedes Tauri gives no RAM win on Windows.
  - One language end to end (TypeScript) suits a solo developer with no Rust toolchain who leans on AI codegen, where TypeScript familiarity is highest.
  - It has identical Chromium on every OS, so no WKWebView or WebKitGTK quirks later.
  - `dugite` is a proven git-CLI wrapper (GitHub Desktop).
  - `@parcel/watcher` handles recursive watching well on all three OSes.
- **Judgement:**
  - The installer is about 100 MB versus about 8 MB (GG measured 8.2 MB). The user said "extremely lightweight", and a 100 MB download contradicts the pitch at the first click.
  - Node's main process adds a second JS heap.
  - The Rust burden can be kept *thin*: spawn git, watch, SQLite, and channels, which is roughly 2-4k lines.
- **Verdict:** **Keep Tauri**, but explicitly adopt a "thin Rust core" rule. Any logic that can live in TypeScript without perf cost (parsing porcelain, the seen model, grouping) may live there. Revisit Electron only if Phase 0 shows WebView2 problems.

**Avalonia (C#).**
- **Steelman:** lower idle RAM, native rendering, and AvaloniaEdit for code. SourceGit proves a fast multi-repo Avalonia Git client at about 25 MB.
- **Judgement:**
  - "Very modern and pretty" costs more in XAML than in CSS.
  - There is no Shiki-quality highlighting ecosystem.
  - The user proposed Svelte and is presumably web-fluent.
- **Verdict:** a credible plan B only if chosen *at Phase 0* (S2).

**TUI (Lazygit-style, Rust or Go).**
- **Steelman:** the lightest possible footprint, and it runs inside the terminals the agents already use.
- **Judgement:** it fails "very modern and pretty dark and light mode", file viewing with syntax highlighting, and GitHub-Desktop intuitiveness.
- **Verdict:** reject.

---

## 7. Proposed revised v1 scope

1. **Folders and repos:** add 1..n root folders. Pass 1 streaming discovery, plus worktrees via `.git/worktrees` and submodules via `.gitmodules`. Active/Dormant grouping, pin, hide, remove folder, and missing-repo state.
2. **Repo view, GitHub-Desktop-shaped:** Changes · History · Files tabs, list plus diff, worktrees shown as "repo · branch" rows.
3. **Diff viewer (bought):** @pierre/diffs or CodeMirror 6 per the Phase 0 bake-off. Unified (split when wide), word-level, syntax highlighting, find, copy, plus binary, image and big-file guardrails and a CRLF notice.
4. **Unread layer:** per-file blob-OID seen-state. Opening a file marks it seen implicitly; an optional Viewed checkbox; commit seen derived from its blobs. "What's new" as the first sidebar entry; a 24 h commit baseline on first run.
5. **Write path:** a visible commit box (all files by default, per-file checkboxes), push, pull (ff-only, then guided rebase), fetch, discard to the Recycle Bin, "Undo last commit" if unpushed. All lock-aware, with credentials through GCM and askpass.
6. **Live updates:** a recursive watcher per worktree (if the Phase 0 spike passes) driving a static "Changing" dot and live Changes refresh with the no-reflow pill. CLI-only git engine, ~8-slot scheduler.
7. **Hand-off:** "Open in editor / terminal / Claude / Codex / Explorer" templates, and copy `@path:line` or the selection as a prompt. Line comments go to v1.1.
8. **Shell basics:** command palette (actions plus go-to-repo), dark/light/system themes, colourblind diffs, a Settings view, a git-missing onboarding screen, and an error-state table.

**Deferred:** gix (Phase 4 optimization), snapshot cache and since-seen interdiffs, op log, cleanup assistant, overlap warning, `getcontext` CLI and hooks, session-file reads, Pass 2 nested discovery, cross-repo search (v1.1), Mica, the graph gutter, macOS and Linux.

**Revised Phase 0 (2 wk):**
- (a) WebView2 RAM and cold-start measurement, then freeze the shell decision.
- (b) A recursive-watcher storm test on about 230 worktree roots.
- (c) The diff renderer bake-off, defaulting to buy.
- (d) A streaming discovery channel.
- (e) A blob-OID hashing check under `autocrlf=true`.

---

## 8. Questions to put to the user

1. **When you review, do you want a list to clear (an inbox you mark through), or do you want to browse repos and see what's changed (GitHub Desktop with "unread" dots)?** This decides M2.
2. **Do you commit agents' leftover uncommitted work yourself today, and how often?** If often, the write path is v1 (M1). We think it is.
3. **Should "seen" be automatic when you open a file or commit, or only when you tick a box?**
4. **Are you comfortable with the app keeping copies of changed file contents in its own data folder** to show "what changed since I last looked" inside a file? Or are hashes only, showing the whole file again, acceptable?
5. **Which agent tools must be recognized on day one?** The machine is dominated by T3 Code worktrees (74%), not Claude or Codex Desktop.
6. **Which roots would you add on day one, and roughly how many repos do you actively touch in a week?** This sets the sidebar design (S3).
7. **Is Windows-only acceptable for v1?** (Repeats proposal Q2; still open.)
8. **Is a ~100 MB installer a dealbreaker** if it bought a TypeScript-only codebase (Electron)? Or is "tiny download" part of what "lightweight" means to you?
9. **Do you use SSH keys with passphrases, HTTPS through Git Credential Manager, or both,** for pushing?
10. **Would you rather have a smaller v1 in ~2-3 months, or the full reviewer feature set in ~5-6 months?**

---

## Sources (checks made for this review)

- Tauri crate metadata (version 2.13.0, 2026-11-28): https://crates.io/api/v1/crates/tauri
- Tauri issue #5889 (Tauri vs Electron memory, website-loading methodology): https://github.com/tauri-apps/tauri/issues/5889
- gitoxide crate status (push, fsmonitor, untracked cache): https://raw.githubusercontent.com/GitoxideLabs/gitoxide/main/crate-status.md
- @pierre/diffs npm metadata (Apache-2.0, 1.7.2): https://registry.npmjs.org/@pierre/diffs/latest
- WebView2 performance concepts (multi-process memory depends on content): https://learn.microsoft.com/microsoft-edge/webview2/concepts/performance
- Unverified blog idle-RAM figures for Tauri 2 on Windows (30-80 MB, no method), for context only: https://tech-insider.org/tauri-tutorial-cross-platform-rust-app-2026/
- Local: `git config --get core.autocrlf` → `true` (global, system); `credential.helper` → `manager` (system); `docs/` listing (no `design/` folder).
