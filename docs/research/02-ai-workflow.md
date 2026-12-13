# 02 — The AI-native development workflow, and what the Git client must do to complement it

> **⚠ Partly superseded by [PROPOSAL.md v0.2](../PROPOSAL.md) (§10, decision log).** The evidence, the detection signatures (§1.9), the measurements (§2), the concurrency rules (§5) and the "no built-in AI / hand-off" stance are all still valid. These parts changed:
> - **Review markers** are keyed by **git blob ID computed through git's filters** (`git hash-object --stdin-paths`, no `-w`), and commit seen-state is *derived* from its files, so review carries over when an agent commits reviewed work. "Since last review" diffs of uncommitted files (which need stored copies) are **cut from v1** (v1.2, opt-in only).
> - **"Agent busy/live"** is now a neutral **"Changing"** dot driven by real file events. `index.lock` flicker is not used as an agent signal, because Claude Desktop's polling also causes it.
> - **Stage, commit, push and pull are v1**, not secondary.
> - Feature status (v1 / v1.1 / v1.2) is authoritative in [FEATURES.md](../FEATURES.md).

Research date: 2026-11-30. Scope: how coding agents use git today, what this user's machine actually looks like, what a human reviewer needs, which integrations are worth building, and how to coexist safely with agents running git at the same time.

Verification labels used below:
- **[doc]**: confirmed in the vendor's official documentation, fetched for this report.
- **[local]**: observed on this machine with read-only commands.
- **[3p]**: forum posts, issues or third-party write-ups only. Plausible but not authoritative.
- **[unverified]**: could not be confirmed. Treat it as a hypothesis.

---

## 0. TL;DR

- Agents no longer share one working copy. Each agent session gets its own **linked worktree** in a tool-specific folder, usually on a tool-prefixed branch (`claude/…`, `worktree-…`, `codex/…`, `cursor/…`, `copilot/…`, `t3/…`) or on a detached HEAD. On this machine there are **91 linked worktrees across 10 repos**, mostly created by agent GUIs. The most important structure for the client is therefore **repo → worktrees → agent session**, not repo → branch.
- Commit attribution is inconsistent: some commits carry trailers, some don't, and the human is almost always the git author. So **use path and branch heuristics first and trailers second**. A trailer is a positive signal; a missing trailer proves nothing.
- The human's core loop is: *agent finishes → see what changed (committed and uncommitted) → read it → send feedback or accept → clean up*. The client should be excellent at **"what changed since I last looked", across every worktree of every repo**, and at **turning review notes into a paste-able prompt**. It should leave everything else to the agents.
- **Zero built-in AI.** Integrate through the clipboard, "open in…" launchers, and a tiny CLI that agent hooks (Claude `Stop`, Codex `notify`) can call. Skip an MCP server in v1.
- **Never take git locks in the background.** Run every read with `GIT_OPTIONAL_LOCKS=0`, debounce file-watcher storms, run writes only when the user asks and refuse them while `index.lock` exists, and never auto-delete lock files.

---

## 1. How each agent tool interacts with git (late 2026)

### 1.1 Claude Code: CLI, background sessions and subagents [doc]

| Aspect | Behaviour |
|---|---|
| Worktree flag | `claude --worktree <name>` / `-w`. Creates `<repo>/.claude/worktrees/<name>/` on a new branch **`worktree-<name>`**. If no name is given, it generates one like `bright-running-fox`. |
| PR worktrees | `claude --worktree "#1234"` (or a PR/MR URL) creates `.claude/worktrees/pr-<number>`. It fetches `pull/<n>/head` or `merge-requests/<n>/head`. |
| In-session | The `EnterWorktree`/`ExitWorktree` tools create or switch worktrees under `.claude/worktrees/`. |
| Subagents | `isolation: worktree` in the agent frontmatter gives each subagent its own worktree under the same folder. |
| Background sessions | `claude --bg`, `/bg`, and the `claude agents` "agent view" dashboard. A background session that writes files is moved into a worktree under `.claude/worktrees/`. Disable with `worktree.bgIsolation: "none"`. |
| Base | `worktree.baseRef`: `"fresh"` (default) branches from `origin/HEAD` and auto-fetches if the last fetch is older than 24 h; `"head"` branches from local HEAD. |
| Locks | Claude takes **`git worktree lock`** on agent and background worktrees while they run. A periodic sweep releases locks left by dead processes. |
| Cleanup | On interactive exit: a clean, unnamed worktree is removed together with its branch; otherwise Claude prompts keep/remove. `-p` (headless) runs never clean up. A sweep removes subagent and background worktrees older than `cleanupPeriodDays`, unless they hold changed or untracked files or unpushed commits. Gitignored files don't count as work and can be lost. |
| Gitignore advice | The docs recommend adding `.claude/worktrees/` to `.gitignore`. Otherwise nested worktrees show up as untracked in the main checkout. |
| `.worktreeinclude` | Gitignore-syntax list of ignored files (such as `.env`) to copy into new worktrees. Shared with Codex. |
| Checkpoints | Every prompt creates a checkpoint. `/rewind` (or `/undo`, or Esc Esc) restores code, conversation, or both. Snapshots live in `~/.claude/file-history/` with the transcript, **not in git**. Bash-made changes and most subagent edits aren't tracked. Snapshots are swept after about 30 days. |
| Commit attribution | `attribution.commit` / `attribution.pr` settings (the older `includeCoAuthoredBy` is deprecated). Default trailer: `Co-Authored-By: Claude <model> <noreply@anthropic.com>`. Set it to `""` to suppress. `attribution.sessionUrl` controls a `Claude-Session: https://claude.ai/code/session_…` trailer on commits from cloud or Remote Control sessions [3p for the exact trailer name; seen [local]]. |
| Hooks | About 30 events, including `SessionStart`, `Stop`, `SubagentStop`, `PostToolUse`, `FileChanged`, `CwdChanged`, `WorktreeCreate`/`WorktreeRemove` and `SessionEnd`. Command hooks get JSON on stdin with `session_id`, `transcript_path` and `cwd`. **HTTP hooks** (`type: "http"`) POST the same JSON to a URL. |
| Instructions | `CLAUDE.md`, `.claude/rules/`, and `@AGENTS.md` imports. Claude reads `AGENTS.md` as a fallback when there is no `CLAUDE.md` [doc/3p, details vary between doc versions]. |
| Known git pain | Several 2026 issues: Claude Code holds or leaves stale `.git/index.lock` on Windows; parallel worktree agents lose work on lock contention; concurrent sessions in one working tree plus a stale index silently delete files [3p, issues]. |

### 1.2 Claude Desktop "Code" tab [doc]

- Worktree mode is **off by default**. When enabled, worktrees go to `<project-root>/.claude/worktrees/` by default, with a configurable "Worktree location" setting.
- A configurable **branch prefix** is prepended to every worktree branch. The docs don't state the default. On this machine the branches look like **`claude/<slug>-<hex>`**, with worktree folders named `<adjective>-<surname>-<hex>` or `<slug>-<hex>` [local].
- Built-in **diff pane with inline comments**: click `+` on a line, type, and Ctrl+Enter sends all comments to Claude, which edits and shows a new diff. There is also a `/code-review` card, PR creation through `gh`, CI status, auto-fix of review comments, and "merge when ready".
- **Archive** deletes the worktree. Uncommitted work can be discarded with "Archive anyway", and archived worktrees are removed about 30 days after archive or last open. An optional setting auto-archives after a PR merges.
- Right-click a path for "Open in" VS Code/Cursor/Zed, "Show in Explorer", or "Copy absolute/relative path".
- [3p] An issue reports that the Desktop app polls git about every 10 s and briefly holds `index.lock`, colliding with user commits.

> Implication: Claude Desktop already ships a per-session diff and comment loop. Our client should not duplicate it. Its edge is that it covers **all repos and all tools at once**, plus history review, without being tied to one chat.

### 1.3 Claude Code on the web (cloud) [doc + 3p]

- Runs in Anthropic's cloud, pushes a branch, and can open a PR. `--teleport` pulls a cloud session into the local terminal [doc].
- Branches are `claude/<slug>-<id>`; an open issue complains that the names ignore CLAUDE.md conventions [3p].
- Commits carry `Claude-Session: https://claude.ai/code/session_…` [local].

### 1.4 OpenAI Codex: app, CLI, cloud

| Aspect | Behaviour |
|---|---|
| App worktrees [doc] | Stored under **`$CODEX_HOME/worktrees`** (default `~/.codex/worktrees`), configurable as "Worktree root". On disk the layout is `~/.codex/worktrees/<4-hex>/<repo-name>/` [local]. Worktrees start on a **detached HEAD** at the selected branch's HEAD, with that branch's uncommitted changes carried over. |
| Branches [doc] | Only when the user clicks "Create branch here". The default prefix is **`codex/`** (for example `codex/add-requested-new-feature`) and is configurable. |
| Retention [doc] | Codex keeps the **15 most recent** managed worktrees. Archiving a chat deletes its worktree, after Codex saves a snapshot that it can restore. Pinned or running chats are kept. |
| Handoff [doc] | Moves a thread between Local and Worktree and does the git moves for you. Honors `.worktreeinclude`, and copies an ignored `AGENTS.override.md` automatically. |
| CLI | Does not auto-commit. Undo used "ghost commits": unreferenced snapshot commits with the message `codex snapshot` [3p/source]. Whether `/undo` currently ships is **unverified** (sources conflict). |
| Cloud [3p] | Runs each task in a container and creates PRs from **`codex/<description>`** branches, which are not configurable by prompt or AGENTS.md. PR creation is a manual button. |
| Attribution | No standard Codex trailer found; only 1 Codex co-author trailer in 6 months on this machine [local]. |
| Instructions | `AGENTS.md`, which became a Linux Foundation (Agentic AI Foundation) standard in Dec 2025 [doc]. |
| Hooks/notify | `notify` and `codex_hooks` keys exist in `~/.codex/config.toml` [local]. The notify program runs on turn completion [unverified details]. |
| Local state [local, internal] | `~/.codex/state_5.sqlite` has a `threads` table with `cwd`, `git_branch`, `git_sha`, `git_origin_url`, `title`, `archived` and `is_pinned`. It **maps a worktree path to a human-readable thread title**. This is undocumented and may change. |

### 1.5 Cursor [doc + 3p]

- Local parallel agents use worktrees, configured with `.cursor/worktrees.json`. Cursor 3.5+ auto-deletes old worktrees, with a **default cap of 25 per machine** [3p summary of docs]. The worktree folder location was **not verified**; `~/.cursor/worktrees` did not exist on this machine [local].
- Cloud/background agents: branches use a **`cursor/` prefix** that can be changed in the dashboard. The name is generated before the agent reads AGENTS.md [3p, staff reply]. Commits are authored as "Cursor Agent" with the user as co-author [3p].
- Attribution: a **`Made with Cursor`** trailer on agent commits and on PRs made through `gh pr create`, on by default and toggled in Settings › Agent (or Git & PRs from 3.11) › Attribution [doc]. Forum reports also mention `Co-authored-by: Cursor <cursoragent@cursor.com>` [3p].
- On this machine: 3 local and 3 remote `cursor/*` branches [local].

### 1.6 GitHub Copilot coding agent [doc]

- Works from an issue or a request. It creates a **`copilot/…`** branch (the Microsoft Learn module names the prefix; changelog 2025-10 made the names more descriptive) and opens a **draft PR**. It pushes commits as it works, and **cannot mark the PR ready, approve it or merge it**.
- Commits are **authored by Copilot** (`copilot-swe-agent[bot]`) with the requester as `Co-authored-by` [doc + 3p]. Since 2026-03 each commit carries an **`Agent-Logs-Url`** trailer linking to the session logs [doc].
- Separately, VS Code began adding `Co-authored-by: GitHub Copilot <copilot@github.com>` to commits Copilot assisted with, which was controversial and is configurable [3p].

### 1.7 Google Jules [doc changelog + 3p]

- Cloud VM. At any point it can publish a branch and open a PR. A CI-fixer loop commits fixes to its own PRs.
- Since Feb 2026 there are **three authorship modes** (user-only, co-authored, Jules-authored), set per user and not per repo. So, like the others, attribution can't be relied on.

### 1.8 Others seen or worth detecting

- **T3 Code** (pingdotgg/t3code, a GUI over Codex/Claude) [local + 3p]. This is the dominant worktree creator on this machine: `~/.t3/worktrees/<repo>/t3-<8hex>-<16hex>/`, on branches `t3/<slug>`. Its commits carry a **`T3-Head-Moved-At: <unix-ts> <n>`** trailer (about 8k commits in 6 months). Third-party docs describe an older layout, `<repo>/.t3-worktrees/<thread-id>/` with `t3code/` branches, so detect both. The trailer's meaning is **unverified**.
- **GitButler** [doc]: Claude Code and Cursor hooks integration assigns each session's edits to its own virtual branch; there is also an "Agents tab". This is the closest existing product to "Git client that understands agent sessions", but it replaces the git workflow. Our client complements it instead.
- **Hand-made sibling worktrees** (`<repo>-<feature>` next to the repo) and `%TEMP%` worktrees made by agents for throwaway dogfooding [local].
- Branch namespaces used by multi-agent setups: `agent2/…`, `agent3/…`, `agent4/…`, `team/…` [local].

### 1.9 Detection signatures (what the client should match)

**Worktree path → tool** (match after normalizing slashes and case on Windows):

| Pattern | Tool | Confidence |
|---|---|---|
| `<repo>/.claude/worktrees/<name>` | Claude Code CLI or Desktop | high [doc] |
| `<repo>/.claude/worktrees/pr-<n>` | Claude Code PR worktree | high [doc] |
| `$CODEX_HOME/worktrees/<hex>/<repo>` (default `~/.codex/worktrees`) | Codex app | high [doc+local] |
| `~/.t3/worktrees/<repo>/t3-*`, `<repo>/.t3-worktrees/*` | T3 Code | medium [local/3p] |
| `.cursor/worktrees.json` present in the repo; folder unknown | Cursor | low [unverified path] |
| `%TEMP%/…`, `<parent>/<repo>-<suffix>` | Generic or manual | heuristic |
| User-configured roots | Any | always allow overrides |

**Branch regex → tool**: `^worktree-` (Claude CLI), `^claude/` (Claude Desktop/web), `^codex/`, `^cursor/`, `^copilot/`, `^t3(code)?/`, `^jules[-/]` [unverified], plus the user's own prefix settings.

**Trailers / message markers** (parse them with `git log --format=%(trailers:…)`):
`Co-Authored-By: Claude …`, `Claude-Session:`, `Co-authored-by: Cursor`, `Made with Cursor`, `Agent-Logs-Url:`, `Co-authored-by: GitHub Copilot`, `T3-Head-Moved-At:`, and the legacy `🤖 Generated with [Claude Code]` body line. Authors to match: `copilot-swe-agent[bot]`, `Cursor Agent`, `*@anthropic.com`, `*[bot]`.

**Live session state** (optional, read-only, internal formats, so guard behind feature flags):
- `~/.claude/sessions/<pid>.json` is a live registry with `cwd`, `status` (`busy`/`idle`), `name`, `entrypoint` (`claude-desktop`, CLI…) and `updatedAt`. It answers "is an agent working in this worktree right now?" Check that the pid is alive. Never read the sibling `.key` files.
- `~/.claude/projects/<path-with-dashes>/` holds per-cwd transcripts. Only directory names are needed to learn which paths had sessions; **never parse transcript contents**.
- `~/.codex/state_5.sqlite` `threads` gives cwd → title and branch. Open it read-only (`mode=ro`), tolerate schema changes, and only read when the user opts in.
- `~/.claude/ide/*.lock` contains an `authToken`. **Do not read it.**

---

## 2. Empirical look at this machine (read-only, aggregate)

Method: `find` for `.git` up to 4 levels under `C:\Programming_Files`. All commands were `git --no-optional-locks …` read-only: `log`, `status --porcelain`, `worktree list --porcelain`, `for-each-ref`, `merge-base --is-ancestor`, `check-ignore`. No fetch, gc, checkout or config. The scripts are in the scratchpad (`…\scratchpad\ai-workflow\scan.sh`).

**Inventory**
- 177 git checkouts found: **142 main checkouts** and 35 linked worktrees inside scan depth. 66 of the main checkouts are under `Shilocity`.
- 50 main repos had commits in the last 6 months. 25 are mostly authored by the user's git identity, and 25 are team or third-party clones.

**AI share of commits** (non-merge, all refs, last 90 days, 22,007 commits):
- **66% carry an agent marker** (an AI co-author trailer, `Claude-Session`, `T3-Head-Moved-At`, `Made with Cursor` or `Agent-Logs-Url`), commit-weighted. Two large team repos dominate this figure.
- Per repo (31 repos with ≥10 commits): **median 26%**. 13 repos are ≥50% marked and 8 are 0%.
- Repos mostly authored by the user: **36%** have an AI `Co-Authored-By` trailer (1,150 / 3,211).
- Trailer mix (6 months): about 9.7k `Co-Authored-By: Claude <model>` across more than 10 model strings; about 8.0k `T3-Head-Moved-At`; about 2.3k `Claude-Session`; **1** Codex co-author; no `Made with Cursor` or `Agent-Logs-Url` found.
- **AI identities as git *author*: almost none** (3 Claude, 1 Codex out of about 22k). Agents commit as the human.
- The user's global Claude `attribution.commit` is set to empty (trailer off), yet trailers keep appearing from other surfaces and in earlier history. **Trailer presence is a weak, inconsistent signal.**
- The real share of AI-written code is therefore higher than the trailer counts. Treat the numbers above as a lower bound.

**Worktrees**
- **91 linked worktrees in 10 repos** (plus 30 submodule entries, excluded).
  - 67 (74%) `~/.t3/worktrees/<repo>/t3-<hex>-<hex>` (T3 Code)
  - 7 `<repo>/.claude/worktrees/…` (Claude)
  - 5 `~/.codex/worktrees/<hex>/<repo>` (Codex)
  - 8 sibling dirs `<repo>-<feature>`
  - 4 in `%TEMP%`
- 14 have a detached HEAD (Codex style). **39 of 91 (43%) have uncommitted changes.**
- 87 of 91 have a HEAD commit from the last 30 days, so these are active and not abandoned.
- **45 worktree branches are already fully merged into main/master.** These are cleanup candidates, but 39 worktrees are dirty, so cleanup must check per worktree.
- `~/.codex/worktrees` holds 29 folders but only 5 are registered in scanned repos. The rest belong to repos outside the scan or are orphans [unverified which].
- In 4 of the 10 repos with worktrees, `.claude/worktrees/` is not gitignored.

**Branch naming** (local heads across main repos): `main` 102, `master` 36, **`t3/*` 99**, `archive/*` 48, `feature/*` 27, `feat/*` 19, **`claude/*` 13**, plain kebab 17, `agentN/*` 9, `team/*` 6, `fix/*` 6, **`cursor/*` 3**, `worktree-*` 2. Remote: **`origin/codex/*` 28**, `origin/claude/*` 3, `origin/cursor/*` 3.
- The user's own `archive/*` namespace is another reason the branch list needs filtering and folding.

**Uncommitted changes**
- **45 of 142 main checkouts (32%) are dirty**: 39 with tracked modifications, the rest untracked only. Under Shilocity, 14 of 66.
- Combined with the 39 dirty worktrees, more than 80 working trees hold uncommitted work at any moment. A per-repo "open one at a time" UI won't scale; an **overview list** is required.

**Agent state dirs**
- `~/.claude/projects` has 235 path-encoded project dirs, and 67 of them are worktree paths. That confirms worktree sessions are routine.
- `~/.claude/sessions` had 5 live Desktop sessions (3 busy) at scan time.
- `~/.codex` has 6.8k threads, about 84% with `git_branch` recorded.

---

## 3. The human reviewer's needs: evaluation

Rating: **M** = must-have, **S** = should-have, **G** = gimmick, skip, or later.

| Need | Rating | Reasoning / design note |
|---|---|---|
| **Cross-repo overview of worktrees and branches**: one list of every repo and its worktrees, with tool badge, branch or detached state, ahead/behind of base, dirty count, last activity, and "agent busy" if known | **M** | 91 worktrees across 10 repos and 80+ dirty trees is the reality. This is the home screen. |
| **Live view of uncommitted changes while an agent works** | **M** | The biggest gap in VS Code (one window per folder). Debounced file watching (§5), read-only status, an auto-refreshing diff that keeps the scroll position, and a "settling…" indicator during write storms. |
| **"What changed since I last reviewed"** | **M** | Store a per-worktree review marker in the app's own DB: last reviewed commit SHA plus a blob hash per dirty file (`git hash-object` **without `-w`**, so nothing is written to the repo). The diff then shows "new since last review" = commits after the marker plus files whose hash changed. This beats agent checkpoints, which are per-tool, per-session and expire after about 30 days. |
| **Mark files or commits as reviewed** (GitHub's "Viewed" checkbox) | **M** | Key it by blob hash so it resets automatically when the agent changes the file again. Same storage as above. A cheap, high-value pair with the previous row. |
| **Per-commit diff and history browsing** (fast, side-by-side or unified, word diff, file at revision) | **M** | This is the "VS Code is heavy" complaint. Covered in other research docs; it matters most here. |
| **Copy `path:line` or a hunk as agent-ready context** | **M** | Zero integration, works with every agent. The format should be `@relative/path.ts:42-58` plus a fenced hunk, because Claude Code and Codex both accept `@path` mentions. |
| **Review comments on the diff → one prompt** | **M** (as clipboard) / **S** (direct send) | Collect inline notes, then "Copy as prompt", which produces a markdown block of `@file:line — comment` items plus optional hunks. It mirrors Claude Desktop's inline-comment flow but works for any tool. Sending directly into a running session would need internal APIs (§4), so start with the clipboard. |
| **One-click "Open in…"** Claude, Codex, VS Code, terminal, Explorer, scoped to the worktree folder | **M** | Configurable command templates such as `wt.exe -d {path} claude`, `code {path}` and `explorer {path}`. Open the *worktree* path, not the main repo. |
| **Group changes by agent session or worktree** | **M** (by worktree) / **S** (by session) | A worktree is a reliable, git-native grouping. Mapping to a session title (from `~/.codex` threads or `~/.claude/sessions`) is a nice label but uses internal formats, so make it optional. |
| **Safe cleanup of stale worktrees and branches** | **S** (close to M) | 45 merged worktree branches exist, but 43% of worktrees are dirty. Rules: show merged, clean and unlocked worktrees as candidates; never offer `--force`; respect `git worktree lock` (Claude locks running agents); show untracked and ignored files that would be lost (Claude warns that gitignored `.env` files are lost); and leave tool-managed worktrees (Codex snapshot and restore, Claude sweeps) to their tool by default, or at least warn. Use `git worktree remove` (never `rm -rf`), then `git branch -d` (not `-D`). Offer `git worktree prune` for missing directories. |
| **Conflict detection between parallel agents** | **S** | Cheap version: for each worktree, list the changed paths against its base; flag files touched by more than one active worktree of the same repo. Deeper version: dry-run `git merge-tree --write-tree` between worktree HEADs. It is read-only for refs but writes objects, so run it on demand only. |
| **Agent-done notification → "ready for review" badge** | **S** | Fed by user-installed hooks that call our CLI (§4). Without hooks, infer it: no file writes for N seconds, and the session status goes idle when known. |
| Auto-detect AI authorship per commit (badges) | **S** | Display only. Use the trailer, author and branch heuristics; never make decisions from it. |
| PR status per branch (via `gh`) | **S** (later) | Useful, but Claude Desktop, GitHub Desktop and the web already cover it. Read-only `gh pr list --json` only if `gh` is present. |
| Built-in "explain this diff", AI review, AI summaries | **G** | Duplicates the agents the user already pays for. Instead, provide "Copy diff as prompt" and "Open in Claude with this diff" through the user's CLI. |
| Built-in chat or agent launcher with task UI | **G** | That is Claude Desktop, Codex app and T3 Code territory. Out of scope ("not replace them"). |
| Replaying agent transcripts in the client | **G** | Privacy-sensitive, internal formats that change constantly, and it duplicates the agent apps. |
| Checkpoint/rewind UI for agent snapshots | **G** | Tool-internal (`~/.claude/file-history`, Codex ghost snapshots). Use git-level "discard file or hunk" plus our own review markers instead. |
| Token or cost dashboards | **G** | Not a git client concern. |

---

## 4. Integration surfaces: what is essential and what is a gimmick

**Essential (v1)**
1. **Clipboard formats**: `@path:line`, a hunk as a fenced diff, "review notes → prompt", and a commit range as `git diff A..B` text. Universal, with no coupling to any tool.
2. **"Open in…" launchers**: user-editable command templates with `{path}`, `{repo}`, `{branch}` and `{file}`/`{line}`. Ship presets for VS Code, Cursor, Explorer, Windows Terminal, `claude` and `codex`.
3. **Read-only detection** of tool conventions (§1.9), with user overrides for extra worktree roots and branch prefixes.

**Should-have (cheap, high leverage)**
4. **A tiny CLI or URL handler** (`getcontext` / `getcontext://`), used for:
   - `getcontext open <path>`, which focuses the repo or worktree in the running client. Agents and users can call it.
   - `getcontext notify --cwd <path> --event done|busy`, which sets a "ready for review" badge. The user can wire it into a Claude Code `Stop`/`SessionEnd` hook (command hook, or an HTTP hook to a localhost port) or into Codex `notify`. The client never edits agent config itself; at most it offers copy-paste snippets.
   - Deep links like `getcontext://open?path=…&commit=…` so an agent can print a clickable "review in client" link. Register them per user; validate and normalize paths, open only folders that are git repos, and never execute anything from a URL.

**Defer or skip**
5. **MCP server: skip for v1.** Agents already run git directly and get better data that way. The only unique data the client holds is *human review state*: reviewed markers and pending review comments. An MCP tool like `get_review_feedback(cwd)` could later let an agent pull the human's notes. That is a real but niche win; revisit after v1 proves the review-notes feature. It is also a standing local server with security surface (prompt-injection relay, port exposure).
6. **Sending messages into running sessions**: Claude Code has cross-session messaging and `messagingSocketPath` in the session registry, and Codex has an app-server. Both are internal and unstable. **Skip**; use the clipboard and "Open in Claude" with a pre-filled prompt where the CLI supports it (`claude "<prompt>"`, `codex "<prompt>"`).
7. **Launching agents**: only through the "Open in…" templates above, as a terminal in the worktree. No orchestration, no task queue.

**Built-in LLM features**
- Default: **none**, with no API keys and no network.
- Optional, off by default: a "Generate commit message" button that pipes the staged diff to a **user-configured command** (`claude -p "…"`, `codex exec "…"`, or any other) and reads stdout. It costs nothing to build and uses the user's existing subscription. It is justified only because commit is a secondary feature; most commits are made by agents anyway. Show the exact command before the first run.
- Reject anything that needs our own model calls: AI review, summaries, risk scoring. These are gimmicks for this product's positioning ("lightweight", "complement, not replace").

---

## 5. Concurrency hazards and safe behaviours

**Hazards observed in the wild** [3p, issues 2026]:
- A stale or held `.git/index.lock` from Claude Code on Windows blocks other tools.
- Claude Desktop polls git about every 10 s, so `index.lock` exists briefly and collides with commits.
- Parallel worktree agents fail with `index.lock: File exists`.
- Concurrent sessions in one working tree plus a stale index silently delete files.
- Agents leave stale locks after timeouts (Cursor).

**Rules for our client**
1. **All background reads use `GIT_OPTIONAL_LOCKS=0`** (equivalent to `git --no-optional-locks`). Otherwise `git status` opportunistically rewrites `.git/index` (stat refresh) and takes `index.lock`, which is exactly the collision agents hit. Background polling must never write anything: no fetch, no `gc --auto` (set `gc.auto=0` per invocation with `-c gc.auto=0`; maintenance can trigger from some commands), no `index.lock`, no `update-index --refresh`.
2. **Prefer plumbing with explicit, read-only semantics**: `status --porcelain=v2 -z --no-renames` (rename detection on demand), `diff-index`/`diff-files`, `ls-files`, `cat-file --batch` as a persistent process for blobs, and `for-each-ref`. Per worktree, use `git -C <worktree>`. Remember that linked worktrees share the object DB and refs but have their own index (`.git/worktrees/<id>/index`).
3. **User-initiated writes** (stage, commit, discard, worktree remove):
   - Before the write, check for `index.lock` (or `.git/worktrees/<id>/index.lock`). If present, show "An agent or another tool is using git here" and offer Retry. Don't queue silently.
   - Retry transient lock failures 3 times with backoff (about 200/400/800 ms), then surface the error.
   - **Never auto-delete lock files.** Offer "Remove stale lock" only if the lock is older than a few minutes **and** no `git.exe` process has that repo as cwd (best effort on Windows). Even then, require a click.
   - If the "agent busy" signal says an agent is working in that worktree, warn before discard or commit.
4. **File-watcher storms** (agents rewrite hundreds of files, run formatters, `npm install`):
   - Watch the working tree recursively, plus the git dir's `HEAD`, `index`, `refs/`, `packed-refs`, `logs/HEAD` and `worktrees/*/HEAD|index`. **Ignore** `.git/objects/**`, `*.lock` churn, `node_modules`, and gitignored build dirs. Exclude nested `.claude/worktrees/**` and `.t3-worktrees/**` from the *parent* repo's watcher, because they are separate worktrees.
   - Debounce with a trailing timer of about 300–500 ms plus a max-wait of about 2 s. Coalesce events into one refresh per worktree, and allow **at most one git process in flight per worktree**. If events keep arriving for more than about 5 s, show "agent is writing…" and refresh at a slower cadence. Refresh is cheap to drop; staleness is acceptable for a second.
   - Pause watchers for repos that aren't visible and poll them slowly (for example every 30–60 s, or only on focus) for the overview badges.
   - Windows: don't hold file handles open. Read and close immediately, and avoid memory-mapping working-tree files. Open handles cause `EBUSY`/`EPERM` for agents that rename-over-write. Use a `ReadDirectoryChangesW`-based watcher; handle buffer overflow with a full rescan.
5. **Do not change repo config** (no turning on `core.fsmonitor`/`untrackedCache` automatically). At most suggest it. Large repos (Godot or aseprite-sized clones are on this machine) may need a "slow repo" mode that runs status without untracked files (`-uno`) until the user asks.
6. **Respect agent ownership**: when a worktree is `git worktree lock`ed (Claude does this for running agents), show a lock badge and disable destructive actions there.
7. **Multi-repo scale**: cap concurrent git processes globally (for example 4) and prioritize the visible repo.

---

## 6. Feature ranking

### Must-have
1. Multi-repo overview with **worktree-aware tree**: repo → worktrees (tool badge, branch or detached, dirty count, ahead/behind, last change, lock and busy state).
2. Live uncommitted-diff view per worktree, safe under agent write storms.
3. Fast commit-history and per-commit diff viewer (file at revision, side-by-side).
4. **Review markers**: "new since last review" plus per-file and per-commit "Viewed", keyed by blob hash and stored outside the repo.
5. **Copy for agent**: `@path:line`, hunk, and collected review comments → prompt.
6. "Open in…" (VS Code, Cursor, terminal, Explorer, `claude`, `codex`) at the worktree path.
7. Lock-safe git execution (`GIT_OPTIONAL_LOCKS=0`, lock checks, no auto lock deletion, one git process per worktree).
8. Tool-convention detection (paths, branch prefixes, trailers), with user overrides.

### Should-have
- Safe worktree and branch cleanup assistant (merged + clean + unlocked; shows what would be lost).
- Overlap and conflict warning between active worktrees of a repo.
- `getcontext` CLI and URL deep links for "open" and "ready for review" notifications from agent hooks, with copy-paste hook snippets for Claude Code and Codex.
- Optional session-title labels from `~/.codex` threads and `~/.claude/sessions` (opt-in, read-only, defensive).
- AI-authorship badges on commits (informational).
- Basic stage, commit, push and pull; an optional commit-message button via the user's CLI command.
- Read-only PR status via `gh`, if installed.

### Gimmick / skip
- Built-in LLM review, summaries or chat, and any feature that needs API keys.
- Launching or orchestrating agents beyond "open terminal here".
- An MCP server in v1 (revisit for "agent pulls human review notes").
- Injecting messages into running agent sessions through internal sockets.
- Transcript viewing, agent checkpoint/rewind UI, token or cost stats.
- Auto-cleanup of worktrees without the user's confirmation.

---

## Recommendations

1. **Model the domain as Repo → Worktree → (optional) Session.** Make worktrees first-class in the UI and data model from day one. On this machine they outnumber feature branches.
2. **Detect, don't integrate.** Ship a declarative "tool signatures" table (path globs, branch regexes, trailer keys) in a JSON file that can be updated without a release, because these conventions changed several times in 2025–26.
3. **Make review state the product's unique asset.** "New since last review" and "Viewed" markers, stored in the app's own DB keyed by repo common-dir plus worktree path plus SHA or blob hash. It never writes to the repo and survives agent rewrites.
4. **The clipboard is the integration bus.** Polish the "copy as prompt" formats; they work with Claude, Codex, Cursor, T3 and whatever ships next.
5. **Read-only by default, write on explicit click, lock-aware always.** Treat agent worktrees as owned by the agent: show a lock and busy badge, and warn before any write.
6. **Zero built-in AI.** At most a user-configured shell command for commit messages.
7. **Add a minimal `getcontext` CLI and deep link early.** It is cheap, and it lets power users wire Claude `Stop` and Codex `notify` hooks to get "ready for review" badges, without us touching their agent config.
8. Default-ignore `.claude/worktrees/`, `.t3-worktrees/` and other nested worktree dirs in the parent repo's status and watcher, even when the repo's `.gitignore` doesn't list them. 4 of the 10 repos here don't ignore `.claude/worktrees/`.

## Open questions / risks

- **Convention churn**: Claude Desktop's default branch prefix, Cursor's local worktree folder, T3 Code's path (`~/.t3/worktrees` vs `.t3-worktrees`), and whether Codex CLI `/undo` still exists could not be verified from official docs. Mitigate with a data-driven signatures file and user overrides.
- **Internal state formats** (`~/.claude/sessions/*.json`, `~/.codex/state_5.sqlite`) are undocumented. Reading them could break, and SQLite reads during writes need `mode=ro` plus WAL tolerance. Keep them opt-in. Privacy: read only cwd, status and title fields, never transcripts or `.key`/`auth.json`/`ide/*.lock`.
- **Attribution is unreliable**: trailers depend on per-tool settings that change over time, and the human is the git author. Never gate behaviour on "is this AI-written".
- **Scale**: more than 140 repos and about 90 worktrees, some of them huge third-party clones. Status on every repo is expensive on Windows. A lazy, visible-first refresh strategy is needed, plus a per-repo "slow" mode.
- **Lock removal**: Windows can't easily tell which process owns `index.lock`. Even a "remove stale lock" button can corrupt an in-flight agent commit, so keep the threshold conservative.
- **Cleanup semantics differ by tool**: Codex snapshots before deleting and can restore, while Claude deletes the branch with the worktree. Our cleanup should defer to the owning tool or clearly say "this cannot be restored by <tool>".
- **`git merge-tree` for conflict prediction** writes objects to the repo (no refs). That is acceptable on demand, but it violates "never write in background". Run it only on click.
- **Hook-based notifications** require user setup. Most users won't do it, so the inferred idle and busy signal must be good enough on its own.
- The `T3-Head-Moved-At` trailer's semantics are unknown. It appears on about 8k commits here, so it is worth confirming in the t3code source before relying on it.

## Sources

Claude Code / Anthropic
- Worktrees: https://code.claude.com/docs/en/worktrees.md
- Desktop app (worktrees, diff comments, archive, open-in): https://code.claude.com/docs/en/desktop.md
- Checkpointing / rewind: https://code.claude.com/docs/en/checkpointing.md
- Hooks reference: https://code.claude.com/docs/en/hooks.md
- Agent view / background sessions: https://code.claude.com/docs/en/agent-view.md , https://claude.com/blog/agent-view-in-claude-code
- Memory / CLAUDE.md / AGENTS.md import: https://code.claude.com/docs/en/memory , https://code.claude.com/docs/en/claude-md.md
- Claude Code on the web: https://code.claude.com/docs/en/claude-code-on-the-web.md , https://support.claude.com/en/articles/12618689-claude-code-on-the-web
- Attribution setting (third-party summaries): https://dev.classmethod.jp/en/articles/claude-code-attribution-setting/ , https://deku.posstree.com/en/generative_ai/claude-code-attribution/ , https://github.com/anthropics/claude-code/issues/14241
- Branch naming complaint: https://claudeissues.com/issue/85998-feature-honor-the-repositorys-documented-branch-naming-convention-claude-md-for
- Lock issues: https://claudeissues.com/issue/37198-bug-claude-desktop-app-spawns-git-subprocess-every-10s-causing-index-lock-confli , https://claudeissues.com/issue/28546-bug-stale-git-index-lock-left-behind-after-bash-tool-git-commands-on-windows , https://claudeissues.com/issue/55724-agent-isolation-worktree-parallel-agents-lose-work-due-to-git-lock-contention-au , https://claudeissues.com/issue/90943-bug-concurrent-sessions-in-one-working-tree-a-stale-git-index-silently-deletes-a

OpenAI Codex
- Worktrees (app): https://learn.chatgpt.com/docs/environments/git-worktrees (redirect from https://developers.openai.com/codex/app/worktrees)
- Worktree location issue: https://github.com/openai/codex/issues/10599
- Branch naming (cloud): https://community.openai.com/t/branch-naming-is-there-any-way-to-set-it/1315157
- Ghost-commit undo source: https://docs.rs/codex-utils-git/0.63.0/src/codex_git/ghost_commits.rs.html ; conflicting status: https://codex.danielvaughan.com/2026/04/25/codex-cli-error-recovery-rollback-patterns-git-safety-nets/
- AGENTS.md / Agentic AI Foundation: https://openai.com/index/agentic-ai-foundation/

Cursor
- Git attribution: https://cursor.com/docs/integrations/git
- Worktrees: https://cursor.com/docs/configuration/worktrees
- Branch prefix: https://forum.cursor.com/t/allow-disabling-branch-prefix-cursor-for-cloud-agent/161901 , https://forum.cursor.com/t/make-cursor-agents-follow-branch-naming-conventions/142102
- Cloud agent authorship: https://forum.cursor.com/t/cloud-agent-custom-branch-prefix-feat-fix-instead-of-cursor-and-commit-author-attribution/163698 , https://forum.cursor.com/t/disable-auto-co-authored-by-cursor-on-agent-commits-or-make-it-opt-in/168258
- Lock issues: https://forum.cursor.com/t/agent-shell-commands-timeout-on-git-operations-leaving-stale-lock-files/150282

GitHub Copilot
- Coding agent overview: https://docs.github.com/copilot/concepts/coding-agent/about-copilot-coding-agent
- Review Copilot PRs: https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/review-copilot-prs
- Branch names changelog: https://github.blog/changelog/2025-10-16-copilot-coding-agent-uses-better-branch-names-and-pull-request-titles
- Agent-Logs-Url trailer: https://github.blog/changelog/2026-03-20-trace-any-copilot-coding-agent-commit-to-its-session-logs
- copilot/ branch prefix: https://learn.microsoft.com/en-us/training/modules/github-copilot-code-agent/3-assign-track-troubleshoot-copilot-code-agent-tasks
- Bot author discussion: https://github.com/orgs/community/discussions/179983
- VS Code co-author default: https://heise.de/-11279554

Google Jules
- Changelog (authorship modes, Feb 2026): https://jules.google/docs/changelog/2026-02-19 , https://jules.google/docs/changelog
- Jules action: https://github.com/google-labs-code/jules-action

Others
- T3 Code git workflow (third-party): https://www.mintlify.com/pingdotgg/t3code/guides/git-workflow , https://flaviocopes.com/t3-code
- GitButler Claude Code hooks: https://docs.gitbutler.com/features/ai-integration/claude-code-hooks , https://blog.gitbutler.com/parallel-claude-code , critique: https://trigger.dev/blog/parallel-agents-gitbutler
- Git `--no-optional-locks`: https://code.googlesource.com/git/+/HEAD/Documentation/git.txt , patch rationale https://public-inbox.org/git/20170927064026.5xa3ydaggmknvulw@sigill.intra.peff.net/
- Index-lock troubleshooting guide: https://gitworktree-org.pages.dev/troubleshooting/index-lock
- git-worktree reference: https://git-scm.com/docs/git-worktree

Local evidence: read-only scans of `C:\Programming_Files` (scripts in the session scratchpad `ai-workflow\`) and directory and schema structure of `~/.claude`, `~/.codex`, `~/.t3` and `~/.cursor`. No credentials, tokens or transcript contents were read.
