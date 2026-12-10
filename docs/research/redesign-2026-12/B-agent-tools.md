# B. What the agent tools themselves already do across the loop (research as of 2026-12-10)

Labels: **[doc]** = official vendor doc/changelog/repo doc fetched today; **[3p]** = forum, issue, blog, press; **[unverified]** = could not confirm; **[memory, unverified]** = from prior knowledge only.
Most vendor doc pages carry no visible date; dates are given where shown.

## 0. Headline changes in 2026 that alter the landscape

1. **Cursor is now "Grok Build".** SpaceX completed its acquisition of Anysphere (Cursor) in August 2026. On ~1 Dec 2026 the Cursor desktop app was renamed **Grok Build** (desktop "Agents Window"), and the earlier xAI Grok Build terminal agent became its companion TUI (`grok`) running on Cursor's agent harness. `@Cursor` became `@Build` in Slack/GitHub/Linear/Jira from 7 Dec. [3p] https://analyticsindiamag.com/ai-news/goodbye-cursor-spacex-rebrands-ai-coding-tool-as-grok-build (1 Dec 2026). Confirmed by redirects: `cursor.com/docs/configuration/worktrees.md` → `docs.grok.com/build/agents-window/configuration/worktrees.md` (308) [doc, observed]. The deep-link scheme is still `cursor://`; "a link written as `grok://` opens nothing" [doc] https://docs.grok.com/build/agents-window/reference/deeplinks.md. Config paths still use `.cursor/` and `~/.cursor/` [doc]. **So "Cursor" and "Grok Build" are now one vendor with two surfaces: the Agents Window (GUI, ex-Cursor) and the `grok` TUI.**
2. **Codex app is folded into the ChatGPT desktop app** (July 2026); Codex docs moved from developers.openai.com to learn.chatgpt.com (308 redirects observed) [doc]; `codex://` scheme kept for compatibility [doc] https://learn.chatgpt.com/docs/reference/commands.md.
3. **Claude Code gained `claude agents` (agent view)** — a cross-project terminal dashboard of background sessions with status — and the desktop app was redesigned for parallel sessions (14 Apr 2026) [doc] https://code.claude.com/docs/en/agent-view.md, https://claude.com/blog/claude-code-desktop-redesign.
4. **T3 Code** is now a large multi-provider product (Codex, Claude, Grok Build via bundled Cursor SDK, OpenCode, Antigravity, Kiro, Pi, ACP...) with per-turn/branch/commit diffs, PR review, stacks, worktree cleanup, CLI `t3`, nightly builds daily (latest v0.1.16-nightly.20261210) [doc] https://github.com/pingdotgg/t3code/tree/main/docs/user, https://github.com/pingdotgg/t3code/releases.
5. **VS Code** has an "Agents window" listing sessions across workspaces, hosting Copilot, Claude and Codex harnesses, with worktree cleanup [doc] https://code.visualstudio.com/docs/agents/run/sessions/manage-sessions.md. **Google Jules** reportedly winding down into **Antigravity** [3p, unverified] (digg summary via search; no primary source fetched).

Net effect: every major agent tool now ships (a) worktree-per-session, (b) a session sidebar with status, (c) a diff/review pane with inline comments to the agent, and (d) some commit/PR flow. None of them shows other vendors' sessions, and their naming/worktree conventions are all different.

---

## 1. Claude Code (CLI) + Claude desktop app "Code" tab

### 1.1 Starting parallel sessions
- CLI: `claude --worktree <name>` / `-w`. Creates `.claude/worktrees/<name>/` at repo root on branch **`worktree-<name>`**; omitting name generates one like `bright-running-fox`. Base = remote default branch (`worktree.baseRef: "fresh"`), or `"head"`. `claude --worktree "#1234"` creates `.claude/worktrees/pr-1234` from a PR. `.worktreeinclude` copies gitignored files. [doc] https://code.claude.com/docs/en/worktrees.md
- Background sessions: `claude --bg "prompt"` (optional `--name`), or dispatch from `claude agents`. "Before editing files, a background session moves into an isolated git worktree under `.claude/worktrees/`." [doc] https://code.claude.com/docs/en/agent-view.md
- Desktop: "every new session gets its own worktree automatically"; default `<project-root>/.claude/worktrees/`, configurable **Worktree location** and **Branch prefix** in Settings > Code [doc] https://code.claude.com/docs/en/desktop.md. Default prefix appears to be `claude/`; a reported example: directory `.claude/worktrees/gifted-burnell-d761bd` but branch `claude/test-70fb8b` — the directory gets a random codename, the branch is re-slugged from the first message, and the original branch is abandoned (issue #85114, Aug 2026, closed "not planned" by stale bot) [3p] https://github.com/anthropics/claude-code/issues/85114.
- Naming: unnamed sessions get a default display name `<dir>-<2 chars>` (e.g. `my-app-3f`) plus a Haiku-generated title from the first prompt; `-n`/`/rename`/Ctrl+R to rename; desktop rename by clicking the title [doc] https://code.claude.com/docs/en/sessions.md.
- Concurrency: no documented cap.

### 1.2 Discovering changes
- `claude agents` lists background sessions **across all projects** by default; states: working (animated), needs input (yellow), idle, completed (green), failed (red), stopped; grouped Pinned / Ready for review / Needs input / Working / Completed; linked PR shown as `#1234` coloured by status. `Space` peeks, `Enter` attaches [doc] agent-view.md.
- Desktop: OS notification "when a Code session finishes a task and you aren't currently viewing that session"; sidebar filter by status/project/environment, group by project; sessions auto-archive when PR merges/closes [doc] desktop.md, redesign blog (14 Apr 2026).
- Gap: desktop sidebar does not reliably show which branch/worktree a session is on; "Group by project" folds worktree sessions under the main repo; indicators go stale after `EnterWorktree` (issues #85997, #46574, #83040 etc., mostly closed by stale bot) [3p] https://github.com/anthropics/claude-code/issues/85997.
- Only Claude sessions; no view of Codex/Cursor/T3 work.

### 1.3 Reviewing before commit
- Desktop: diff pane opened from the **Changes** card (`+12 -1`) or Cmd/Ctrl+Shift+D; hover a line, click **+** to comment; submit all with Ctrl+Enter; "Claude reads your comments and makes the requested changes, which appear as a new diff" [doc] desktop.md. Diff viewer "rebuilt for performance on large changesets" [doc] redesign blog.
- Not documented: per-turn vs cumulative scope selector, unified/split toggle, viewed tracking, file tree [unverified]. Cloud diffs "against the base branch can leave out changes that aren't pushed yet" [doc].
- CLI: no diff UI; `/rewind` checkpoints [doc] (checkpointing page referenced from sessions.md). Agent view has **no in-app diff viewer**; docs point to the PR or attaching [doc] agent-view.md.

### 1.4 History after commit
- No history/commit browser documented in either surface. Review is working diff + PR (with CI status) [doc]. [unverified: whether desktop diff can pick a single commit]

### 1.5 Sending feedback / hand-off entry points (Windows-relevant)
- **Desktop deep link** [doc] https://support.claude.com/en/articles/14729294-open-claude-desktop-with-a-link.md:
  `claude://code/new?q=<urlencoded prompt>&folder=<urlencoded absolute path>` (`prompt` alias for `q`; ~14,000 char cap; folder always confirmed in a dialog, "even if you've trusted that folder before"; only first `folder` used; `file` "accepted but not currently supported"). No documented link to open an **existing** Code session. SSH variant `claude://code/new?ssh_host=...&ssh_folder=...&q=...` (Desktop ≥ v2.110.0) [doc] desktop.md.
- **CLI deep link** [doc] https://code.claude.com/docs/en/deep-links.md: `claude-cli://open?cwd=<abs path>&q=<prompt>` or `?repo=owner/name`; `q` max 5,000 chars; opens a new terminal (Windows: Windows Terminal → PowerShell → cmd); registered at `HKCU\Software\Classes\claude-cli` after the first interactive prompt; Windows launch: `Start-Process "claude-cli://open?cwd=...&q=..."` or `start "" "claude-cli://..."`. Prompt is pre-filled, never auto-sent; UNC/network paths and `..` rejected.
- CLI flags: `claude --resume <id|name>`, `claude --worktree <name> --resume <id>`, `claude --resume <id> "prompt"` (sends to a running background session then attaches), `claude attach <id>`, `claude -p --resume <id> "..."` [doc] sessions.md.
- VS Code: `vscode://anthropic.claude-code/open` [doc] deep-links.md.

### 1.6 Finishing work
- Claude (the agent) commits; desktop has **Create PR**, PR status with CI, **Auto-fix** review comments, **Merge when ready** (GitHub auto-merge, squash by default), requires `gh` [doc] desktop.md.
- Cleanup: CLI exit prompts keep/remove; clean unnamed worktrees removed automatically; `-p` runs never cleaned; periodic sweep removes subagent/background worktrees older than `cleanupPeriodDays` (default 30) unless they hold changes/unpushed commits; gitignored files "don't count, so you can lose them" [doc] worktrees.md. Desktop removes a local session's worktree ~30 days after archive/last open; "Auto-archive after PR merge or close" option [doc] desktop.md. Worktrees are `git worktree lock`ed while running [doc].

### 1.7 Local state (read-only candidates)
- Transcripts: `~/.claude/projects/<cwd with non-alnum→'->/<session-id>.jsonl`; format "internal ... changes between versions" — vendor discourages parsing [doc] sessions.md. Retention 30 days default.
- Desktop session registry: community reverse-engineering says `%APPDATA%\Claude\claude-code-sessions\<accountId>\<orgId>\local_*.json` (renamed from `local-agent-mode-sessions` early 2026) [3p, unverified] (search results: skillsmp / dev.to). Not documented.
- `claude agents --json` lists running sessions with display names [doc] sessions.md — a supported, scriptable read path (spawns the CLI).
- Hooks: 34 events incl. `SessionStart`, `Stop`, `Notification`, `SessionEnd`, `CwdChanged`, `WorktreeCreate/Remove`; common inputs `session_id`, `transcript_path`, `cwd` [doc] https://code.claude.com/docs/en/hooks.md. (Hooks are user config; installing them = writing user config → opt-in only.)

---

## 2. OpenAI Codex (ChatGPT desktop app / Codex app, CLI, cloud)

### 2.1 Starting parallel sessions
- App: thread modes Local / Worktree (/ Cloud). Managed worktrees in **`$CODEX_HOME/worktrees`** (Windows default `%USERPROFILE%\.codex`), configurable "Worktree root"; **detached HEAD** at the selected branch's HEAD, carrying over uncommitted changes; **Create branch here** button names a branch (example prefix `codex/`) [doc] https://learn.chatgpt.com/docs/environments/git-worktrees, https://learn.chatgpt.com/docs/app/windows.
- CLI: experimental `--worktree` / `/worktree` since 0.154 (Sep 2026); 0.162 (Oct 2026) lets the agent create/list worktrees in trusted projects [3p] https://ai-tldr.dev/releases/openai-codex-cli-0-162/index.md. Not verified in official docs.
- Cloud: tasks run in OpenAI sandboxes; results come back as diffs/PRs; `codex cloud`, `codex apply <task-id>` [3p] https://www.simplified.guide/codex/task-diff-apply.
- Naming: thread title (reportedly from first message) [3p]; branch only if you click Create branch; worktree folder is opaque.

### 2.2 Discovering changes
- ChatGPT desktop: turn-completion notifications (never / background only / always) and separate permission/question toggles; **Activity** bell (Ctrl+Alt+U on Windows) lists unread, running, waiting chats; "Mark all as read"; floating pet with Running / Needs input / Ready / Blocked [doc] https://learn.chatgpt.com/docs/notifications.
- Known problems: worktree threads not shown in project list (Feb 2026), threads missing after restart (Mar 2026 →), projects "detached" after a Sep 2026 update, SQLite/session-index drift on Windows (#22452) [3p] https://community.openai.com/t/codex-app-does-not-display-worktree-threads/1373261, https://community.openai.com/t/openai-chatgpt-codex-desktop-app-update-v26-831-21537-sep-1-2026-wiped-projects/1394486.
- Codex-only.

### 2.3 Reviewing before commit (strongest built-in reviewer of the vendor apps)
- Review pane scopes: **Unstaged** (default), **Staged**, **Commit** (a selected commit), **Branch** (vs base), **Last turn**; multi-repo selector ("Last turn" shows all repos); stage/unstage/revert at diff, file and hunk level; inline **+** comments then send a chat message; `/review` puts review comments inline; click filename opens editor [doc] https://learn.chatgpt.com/docs/code-review?surface=app.
- Not documented: unified/split toggle, viewed tracking (only for PR review: "Mark as viewed"), file tree [doc/unverified].
- PR review in side panel with inline diff editing (Jul 2026) [doc via search summary of What's New] https://learn.chatgpt.com/docs/whats-new.

### 2.4 History after commit
- "Commit" scope shows one selected commit [doc]. No full history graph documented.

### 2.5 Feedback / deep links / CLI
- [doc] https://learn.chatgpt.com/docs/reference/commands.md:
  - `codex://threads/new?prompt=<text>&path=<absolute local dir>&originUrl=<git remote url>`
  - `codex://new?...` (needs ≥1 of prompt/path/originUrl)
  - `codex://threads/<thread-id>` opens an existing local chat
  - No documented CLI flag to open the app on a folder (Ctrl+O in-app). Community: `Codex --open-project <path>` (macOS bundle inspection) [3p, unverified].
- CLI: `codex resume`, `codex exec` (non-interactive) [memory, unverified for current flags].

### 2.6 Finishing work
- Commit, push and create PR for local and worktree tasks from the app; advanced git → integrated terminal [doc via search summary of features page]. A "Commit and push" button moved/disappeared in one release [3p] https://community.openai.com/t/chatgpt-macos-app-where-did-the-commit-and-push-button-go/1387702.
- **Hand off** button in chat header moves a chat between Local and its worktree using git ops; a branch can't be checked out in both [doc] git-worktrees.
- Retention: keeps **15** most recent managed worktrees; not deleted if pinned or in progress; deleted on archive or over limit; **snapshot saved before deletion**, restorable from the chat [doc].

### 2.7 Local state
- Rollouts: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` [doc mentions `$CODEX_HOME/sessions`; layout 3p]; SQLite index `~/.codex/state_5.sqlite` with a `threads` table (id, title, cwd, rollout path, archived, pinned, updated_at) [3p] https://codex.danielvaughan.com/2026/07/26/codex-cli-paginated-thread-history-sqlite-search-resume-persisted-names-memories/ (updated 10 Dec 2026). Version suffix will change; undocumented.
- Hooks (enabled by default): `SessionStart`, `SessionEnd`, `Stop`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, ...; inputs `session_id`, `transcript_path`, `cwd`; legacy `notify` (agent-turn-complete) [doc] https://learn.chatgpt.com/docs/hooks.md; notify behaviour [3p].

---

## 3. Cursor → now "Grok Build" desktop (Agents Window)

### 3.1 Starting parallel sessions
- Agents Window (Cursor 3.0, Apr 2026): agents "locally, in worktrees, in the cloud, and on remote SSH"; sidebar of "repositories and their agents"; "work with agents across all your projects from one place" [doc] https://cursor.com/changelog/04-02-26, https://docs.grok.com/build/agents-window/agent/agents-window.
- 3.2 (24 Apr 2026): native worktrees, background jobs on different branches, "move it into your local foreground with one click"; `/multitask`; multi-root workspaces [doc] https://www.cursor.com/changelog/04-24-26.
- Worktree setup `.cursor/worktrees.json` (`setup-worktree-windows` etc.); IDE `/apply-worktree`, `/delete-worktree`, `/best-of-n` [doc] https://docs.grok.com/build/agents-window/configuration/worktrees.
- Disk path for Agents Window worktrees **not documented**; widely reported `~/.cursor/worktrees/<repo>/<id>` [memory, unverified]. Branch naming not documented ("on its own branch").

### 3.2 Discovering changes
- Sidebar lists repos and agents; status/notification specifics not documented [doc gap]. Agents survive app restart (Desktop 3.31, 20 Nov 2026) [doc] https://grok.com/product/build/changelog.
- Forum: agents disappear from sidebar while transcripts remain under `~/.cursor/projects/<project>/agent-transcripts/` [3p] (forum search results).

### 3.3 Review before commit
- Agent Review (`/agent-review`, Quick/Deep; auto after each task optional; Source Control tab reviews all local changes vs main); Find Issues; BUGBOT.md rules [doc] https://docs.grok.com/build/agents-window/agent/agent-review. Faster large-file diffs (3.0) [doc]. PR tab with Diff Options menu, per-agent Pull Requests tab (3.31) [doc] changelog.
- Not documented: per-turn vs cumulative scope, inline-comment→agent mechanics, viewed tracking.

### 3.4 History
- PR-centric; no history browser documented [unverified].

### 3.5 Feedback / deep links
- `cursor://anysphere.cursor-deeplink/prompt?text=<urlencoded>` (pre-fills chat, needs confirmation), `/command?name=&text=`, `/rule?name=&text=`; web form `https://cursor.com/link/...`; max 10,000 chars; **no folder/workspace parameter** [doc] https://docs.grok.com/build/agents-window/reference/deeplinks.md. Forum bugs: text after `&` lost, Windows deeplink bugs [3p] https://forum.cursor.com/t/deeplinks-bug-in-windows/134286.
- Open a folder: `cursor <path>` shell command (VS Code fork) [memory, unverified post-rebrand].

### 3.6 Finishing
- Commit/PR from worktree or "bring the result back into your main workspace"; cleanup: `cursor.worktreeCleanupIntervalHours` (e.g. 6), `cursor.worktreeMaxCount` default **25 per machine**; protects only <10 min old / held by another window / running agent. **"Cleanup does not check git status. Uncommitted changes, untracked files, and unpushed commits can be removed"** [doc] worktrees page.
- Archive deletes worktree ~30 s later, even dirty (Cursor 3.14.7, Jul–Oct 2026) [3p] https://forum.cursor.com/t/archiving-an-agent-deletes-its-dirty-worktree-without-confirmation/167129. Many other lost-work threads [3p] (forum search).

### 3.7 Local state
- Hooks `~/.cursor/hooks.json` / `<repo>/.cursor/hooks.json`: `sessionStart`, `sessionEnd`, `stop`, `afterFileEdit`, `afterAgentResponse`, `workspaceOpen`...; inputs `conversation_id`, `workspace_roots`, `transcript_path` [doc] https://docs.grok.com/build/agents-window/hooks.
- Transcripts `~/.cursor/projects/<project>/agent-transcripts/` [3p]; chat DB in VS Code-style `state.vscdb` SQLite [memory, unverified].

---

## 4. Grok Build TUI (`grok`, ex-xAI CLI)

- What it is now: terminal agent `grok` (interactive TUI, headless `grok -p`, ACP); companion to the Grok Build desktop Agents Window; Windows via PowerShell or WSL; Windows installer bundles Git (2.0.9, 3 Dec 2026) [doc] https://docs.grok.com/build/overview, changelog.
- Worktrees: `grok -w`, `grok --worktree=feat "..."`, `grok -w --ref main "..."`, `grok -w -r <session-id>`, `/fork --worktree`, Ctrl+W in dashboard. Location **`~/.grok/worktrees/<repo>/<name>`**, "a real git checkout, **detached** at its base commit", starts from current HEAD **including uncommitted changes**. Land with "ordinary git". Auto-GC at session start (≤ every 6 h) removes session worktrees >7 days old unless uncommitted/unpushed/unique ignored content/running process; `grok worktree list|show|rm [--dry-run]|gc [--max-age 7d]` [doc] https://docs.grok.com/build/features/worktrees.
- Sessions: `/rename`, `/sessions`, `grok --resume <id>`, `grok -c`, `grok sessions list|search|delete`, `grok export <id>`; storage location undocumented [doc] https://docs.grok.com/build/features/sessions. Agent Dashboard groups sessions by state [doc] overview.
- Worktree forks keep original session title (1.0.90) [doc] changelog.
- Review: none in TUI beyond plan mode; desktop provides review.
- `grok worktree list` is the only vendor CLI found that **lists its worktrees as data** — a candidate read source (spawns a CLI; [unverified] JSON flag).

---

## 5. T3 Code (pingdotgg/t3code)

### 5.1 Starting
- Threads per project; "New worktree" gives a task its own branch and directory; threads sharing a checkout share its branch and T3 blocks branch switches while one runs; Scratch threads hide git controls [doc] https://github.com/pingdotgg/t3code/blob/main/docs/user/thread-sidebar.md.
- Worktree location: per machine setting (absolute path, e.g. `D:\worktrees`); default not documented — PR discussion says `~/.t3/worktrees` [3p/unverified]. Branch prefix: static (default **`t3/`**), model-selected semantic (`feat/`, `fix/`), or custom; falls back to a temporary branch name [doc] https://github.com/pingdotgg/t3code/blob/main/docs/user/project-settings.md.
- CLI: `t3 app [path]` opens a directory as a project/thread in the running desktop app; `t3 thread start --worktree ... --provider ... --json`, `t3 thread list|show|send --json` [doc] https://github.com/pingdotgg/t3code/blob/main/docs/user/cli.md.
- Multi-provider: Codex, Claude, Grok Build (via bundled Cursor SDK; on Windows no filesystem sandbox) and others [doc] providers-grok.md.

### 5.2 Discovering changes
- Sidebar: Active / beta **Working** section (running or waiting threads; return to top of Active when they finish, fail or need input), Pinned, Snoozed, Settled; optional "group by project"; **Thread groups** across projects and machines [doc] thread-sidebar.md. Mobile notifications / iOS Live Activity [doc] releases. Unread markers not documented.
- Cross-tool: only threads T3 launched; outside agents can connect *into* T3 via MCP, but T3 does not detect other tools' sessions/worktrees [doc] https://github.com/pingdotgg/t3code/blob/main/docs/user/outside-agents.md.

### 5.3 Review before commit (most complete of all tools)
- Diff sources: **Turn changes** (only that turn's edits/commits/conflict fixes), **Uncommitted**, **Changes** (branch vs base), **Commits** (newest 100, one at a time); repo picker for multi-repo; unified or split; whitespace hide; expanded/collapsed default; Ctrl+F across files; select lines → review comment chips → send in one message [doc] https://github.com/pingdotgg/t3code/blob/main/docs/user/diffs.md. Generated files/lock files sorted last [doc] releases. No viewed-tracking documented.

### 5.4 History
- Commits view (latest 100 local commits); PR view with diffs, comments, checks, commits; local commit links open in Diff pane [doc] source-control.md.

### 5.5 Feedback / links
- `https://app.t3.codes/new?prompt=...&repo=owner/name&provider=codex&model=...` and `?pr=owner/name/123`; existing thread `https://app.t3.codes/<environment>/<thread>?prompt=...`; links never auto-send or change branch/worktree [doc] https://github.com/pingdotgg/t3code/blob/main/docs/user/prompt-links.md. **No documented `t3code://` scheme or path parameter** (the protocol registration exists per project notes; behaviour unverified). For a local folder use `t3 app <path>` [doc].

### 5.6 Finishing
- Commit, push, open PR from a thread's Git actions; AI-generated commit/PR text with "Repository conventions"/"Custom instructions"; PR merge, auto-merge, "Merge stack"/"Rebase stack", strip agent co-author trailers [doc] source-control.md.
- Cleanup (off by default): triggers inactive days, days after settle, merged PRs (incl. squash/rebase), settled/archived with no commits beyond default; "Active sessions and shared worktrees are never removed"; default keeps worktrees with uncommitted tracked edits and untracked files but removes ignored files; "Untracked folders are listed but never auto-deleted" [doc] project-settings.md. Orphan worktree scan (Dec 2026) [doc] releases.

### 5.7 Local state
- `~/.t3/userdata/state.sqlite` (event-sourced, WAL) [3p] https://mintlify.wiki/pingdotgg/t3code/api/server/persistence. Supported read path: `t3 thread list --json` [doc] cli.md.

---

## 6. Brief: GitHub Copilot / VS Code Agents window; Google Antigravity / Jules
- VS Code Agents window lists sessions **across workspaces** (grouped by workspace), status/unread per chat, **Changes** pill per session, New Worktree per session; archive commits uncommitted changes to the session branch then removes the folder; auto cleanup removes a worktree only when its branch tracks an upstream with no outgoing commits or uncommitted changes; hosts Copilot, Claude and Codex harnesses [doc] https://code.visualstudio.com/docs/agents/run/sessions/manage-sessions.md, https://code.visualstudio.com/docs/copilot/agents/background-agents. This is the closest thing to a cross-agent session list — but only for sessions started inside VS Code.
- Antigravity: Manager surface for many agents across workspaces; Artifacts (plans, walkthroughs, diffs, recordings) for review; uses git worktrees for subagents [3p/doc changelog] https://antigravity.google/docs/changelog/. Jules winding down into Antigravity [3p, unverified].

---

## 7. Matrix: loop step × tool

Legend: W = handled well, P = partial, M = missing.

| Step | Claude Code (CLI + desktop) | Codex (app/CLI/cloud) | Grok Build desktop (ex-Cursor) | Grok Build TUI | T3 Code |
|---|---|---|---|---|---|
| 1 Start parallel | **W** auto worktree per session, `--worktree`, `--bg` | **W** Local/Worktree/Cloud, detached worktrees | **W** local/worktree/cloud/SSH | **W** `grok -w`, fork to worktree | **W** New worktree, prefix options, `t3 thread start` |
| 2 Discover (own tool) | **W** `claude agents` cross-project states; desktop notify | **W** Activity bell, unread, notifications | P sidebar per repo; status undocumented; agents vanish (3p) | P dashboard by state | **W** Working section, groups, mobile notify |
| 2b Discover across tools/repos | M | M | M | M | M (MCP inbound only) |
| 3 Review pre-commit | P inline comments; no scope/split documented; agent view has no diff | **W** 5 scopes, hunk stage/revert, inline comments | P Agent Review/Find Issues; diff details undocumented | M | **W** turn/uncommitted/branch/commits, unified/split, comment chips |
| 3b Viewed tracking | M | M (PR only) | M [unverified] | M | M |
| 4 History after commit | M (PR only) | P single-commit scope | P PR tab | M | P last 100 commits, PR view |
| 5 Feedback → agent | **W** inline comments, `claude://code/new?folder&q`, `claude-cli://open?cwd&q`, `--resume <id> "prompt"` | **W** comments, `codex://threads/new?path&prompt`, `codex://threads/<id>` | P comments; `cursor://...prompt?text` but **no folder param** | P `grok -r <id>` | **W** comment chips, `app.t3.codes` links, `t3 thread send`, `t3 app <path>` |
| 6 Commit/push/PR | **W** Create PR, CI, auto-fix, merge-when-ready | **W** commit/push/PR, Hand off | **W** commit/PR from worktree, apply to local | P "ordinary git" | **W** commit/push/PR, stacks, AI messages |
| 6b Worktree cleanup safety | P safe-ish sweeps; ignored files lost; branches abandoned | **W** cap 15 + snapshot restore | **M/unsafe** cap 25, "does not check git status"; archive deletes dirty | **W** GC checks dirty/unpushed/unique ignored | **W** off by default, protects dirty, lists orphans |
| 7 Readable local state | P JSONL documented but "internal"; desktop registry undocumented; `claude agents --json` | P rollouts + `state_5.sqlite` (3p, versioned) | P transcripts dir (3p); hooks | P `grok worktree list` | P `t3 thread list --json`; SQLite (3p) |

---

## 8. Where multi-tool, multi-repo users lose time/context (evidence)

1. **"Which worktree / which branch is this session on?"** Claude desktop: no persistent branch/worktree indicator; values change mid-session silently (#85997, Aug 2026); directory and branch names diverge, abandoned branches (#85114); group-by-project folds worktrees into main repo (#83040); requests for better worktree names (#75031) and branch+PR in session list (#75844) — most auto-closed as stale [3p] https://github.com/anthropics/claude-code/issues/85997, /85114.
2. **Sessions disappearing from the tool's own list** while data remains on disk: Codex (worktree threads not listed; threads missing after restart; Sep 2026 update detached projects; Windows SQLite/index drift) [3p]; Cursor/Grok Build agents vanish while transcripts remain [3p]; Claude desktop "Recents empty after reinstall despite hundreds of sessions on disk" [3p, search title only].
3. **Lost work from cleanup/archive**: Cursor archive deletes dirty worktree after ~30 s; periodic cleanup ignores git status; worktrees in /tmp wiped on macOS; agents writing into base project instead of worktree [3p] forum.cursor.com threads (Jul–Oct 2026) + [doc] cleanup "does not check git status". Claude: gitignored files lost at removal [doc].
4. **Disk bloat** from many worktrees each with node_modules/.venv; "20 stale worktrees after three weeks" [3p] dev.to / search results. Each tool puts them somewhere different: `.claude/worktrees/` (in repo), `%USERPROFILE%\.codex\worktrees`, `~/.cursor/worktrees` [unverified], `~/.grok/worktrees/<repo>/`, T3's configured root.
5. **Review throughput is the bottleneck**: "three chats produce faster than one person can review"; move from 2 to ~12 agents shifted bottleneck to review [3p] https://mergify.com/blog/how-agents-work-with-parallel-agents, https://www.coderabbit.ai/guides/ai-pair-programming.
6. **Detached HEAD by design** (Codex, Grok TUI) means work has no branch name until someone clicks "Create branch here" — easy to lose and hard to recognise in `git worktree list` [doc + general git].

## 9. What no agent tool does well (a cross-tool Git client could own) vs what not to duplicate

**Own (lead):**
- **One inventory of all checkouts across all repos and all tools** — main checkouts + `.claude/worktrees/*`, `~/.codex/worktrees/*`, `~/.grok/worktrees/*`, Cursor/T3 worktree roots — with "what's changed / unpushed / dirty / ahead of base" per checkout. Every vendor list is single-tool, and several are unreliable (sessions vanish, stale branch labels).
- **Labelling opaque checkouts with human titles** (read-only, best-effort): Claude `sessions` title / `claude agents --json`, Codex `threads.title`+`cwd`, T3 `t3 thread list --json`, Grok `grok worktree list`. Fall back to branch, then last commit subject, then folder.
- **Cross-session review queue**: "N checkouts have unreviewed changes since you last looked" with **viewed tracking** (no tool has it for local work) and branch-vs-base + per-commit history (tools are weak after commit; only T3/Codex partially).
- **Safe, tool-agnostic cleanup** ("Free up space"): tools' own policies range from snapshot-safe (Codex) to explicitly unsafe (Grok desktop cap ignores git status). A neutral view that shows exactly what would be lost (dirty, unpushed, unique ignored files, abandoned `claude/*` branches with no worktree, detached worktrees with unreferenced commits) is unique.
- **Detached-HEAD / orphan-branch rescue visibility**: commits on detached worktrees and abandoned branches.
- **History browsing** across repos (commit list, per-commit diff, compare to base) — vendors are PR-centric.

**Hand off (do not duplicate):**
- Inline comment → agent loop, per-turn diffs, follow-up prompts: every tool has this inside its own context. The client should **deep-link** back: `claude://code/new?folder=...&q=...`, `claude-cli://open?cwd=...&q=...`, `codex://threads/<id>` or `codex://threads/new?path=...&prompt=...`, `t3 app <path>` / `app.t3.codes/<env>/<thread>?prompt=`, `cursor://anysphere.cursor-deeplink/prompt?text=` (no folder → open folder separately). Optionally pre-fill a prompt with file:line references; never auto-send (no vendor allows it anyway).
- PR creation, CI monitoring, auto-fix, merge-when-ready, AI commit messages (all four GUI tools do these).
- Hunk staging/revert is done well by Codex/T3; keep it optional/progressive in the client.

**Stay entirely inside agent tools:** starting sessions, choosing worktree vs local, plan approval, permission prompts, applying worktree to local ("Hand off", `/apply-worktree`) — these depend on each tool's session state.

## 10. Naming: what identifiers users must recognise

| Tool | Session label | Branch | Folder |
|---|---|---|---|
| Claude CLI | name / Haiku title / `my-app-3f` | `worktree-<name>` | `.claude/worktrees/<name>` |
| Claude desktop | generated title (renamable) | `claude/<slug-of-first-msg>-<hex>` (3p) | `.claude/worktrees/<codename>-<hex>` (diverges from branch) |
| Codex app | thread title | none (detached) until "Create branch here" (`codex/...`) | `$CODEX_HOME/worktrees/<opaque>` |
| Grok TUI | session title (kept on fork) | none (detached) | `~/.grok/worktrees/<repo>/<name>` |
| Grok desktop | agent/chat name | "own branch" (undocumented) | undocumented |
| T3 Code | regenerable thread title | `t3/...` or semantic `feat/`/`fix/` | configured root |

**Conclusion:** the identifier humans naturally use to find "that piece of work" is the **session/thread title (what I asked for)** plus **repo name** and **recency**; branch names are inconsistent (missing for detached worktrees, slugs from different moments in Claude desktop), and folder names are random codenames/hashes. A client should therefore show *title (if known) → repo → age → change summary*, with branch and path as secondary detail, and must degrade gracefully to branch/last-commit subject when no title can be read.

## 11. Biggest uncertainties
- Claude desktop diff pane capabilities (scope, split, viewed) and its on-disk session registry (only 3p reverse-engineering).
- Grok Build desktop (ex-Cursor) worktree path/branch naming, status UI, and whether its docs still match post-rebrand behaviour (docs say "Cursor" in many places).
- Codex `state_5.sqlite` schema is third-party and versioned; Codex CLI `--worktree` is experimental and third-party-sourced.
- T3 Code default worktree root and `t3code://` protocol behaviour undocumented.
- Jules shutdown and Antigravity 2.0 details not verified from primary sources.
