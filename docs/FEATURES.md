# Feature overview

*Every planned feature, grouped by purpose, AI-native features first. Status tags: **v1**, **v1.1**, **v1.2**, **later**, **out**. Rationale and evidence live in [PROPOSAL.md](PROPOSAL.md) and [research/](research/). Last updated 2026-11-30 (proposal v0.2).*

## The guiding idea

> **This app is part of the AI development experience, not its own workflow.**

The user works in Claude Desktop, Claude Code, Codex and T3 Code. Those tools do the work. This app is where the human **sees, understands and accepts** what the agents did, across every repo, and then **hands control straight back** to the agent. It never tries to become the place where work happens.

What that means in practice:

| The app does | The app does not |
|---|---|
| Understand how agents use git (worktrees, branches, trailers) | Launch, run, schedule or orchestrate agents |
| Show agent output clearly, live, across all repos | Host a terminal, chat panel or task queue |
| Hand context back to the agent in one click (prompts, "Open in…") | Make its own model calls or store API keys. AI help (e.g. commit messages) runs through the user's installed agent CLI |
| Stay out of the agents' way (lock-free reads, no repo writes) | Change agent config, hooks or repo settings on its own |
| Work with *any* agent tool | Tie itself to one vendor |

The user confirmed this direction: the agent-worktree focus and the hand-off model are exactly the improvements they wanted. **Keep future features on this side of the line.** If a feature idea makes the app a destination instead of a companion, it is out of scope.

---

## 1. AI-native features

### 1.1 Agent worktrees as first-class citizens: **v1**
- **Why:** each agent session works in its own git worktree. This machine has **91 linked worktrees across 10 repos**: 74% T3 Code, then Claude and Codex. Classic Git clients show one checkout per repo and hide the rest.
- **What:**
  - Worktrees are listed under their repo as **"repo · branch"** rows, each with a tool icon (Claude / Codex / T3 / Cursor / Copilot).
  - They are never shown as hex folder names, and the word "worktree" stays out of the main UI.
  - Worktrees are found by reading each repo's `.git/worktrees/`, so **Codex worktrees in `~/.codex/worktrees` (outside your folders) still show up**, as do worktrees in any custom location.
  - A repo with more than 3 worktrees collapses them to "+N".
  - Detached HEAD (normal for Codex) is labelled, not treated as an error.

### 1.2 Live view of agent changes: **v1**
- **Why:** agents leave a lot uncommitted (43% of worktrees here are dirty), and review increasingly happens *before* commit.
- **What:**
  - Each worktree's **Changes** tab updates live while the agent writes.
  - A **"Changing" dot** in the sidebar marks worktrees whose files changed recently. It is driven by real file events, is static, and pulses once on change.
  - **No reflow:** the diff never jumps under your eyes. A "3 files updated · R" pill appears instead.
  - Write storms (`npm install`, formatters) are debounced. Paths that sit inside a parent repo, such as `.claude/worktrees/**` and `.t3-worktrees/**`, are excluded from the parent's view.

### 1.3 The "unread" layer: **v1**
- **Why:** with many agents across many repos, the question is "what's new since I looked?"
- **What:**
  - Unread commits and files are bold, like email. Opening one for about 1 s marks it read. An optional "Viewed" checkbox gives GitHub-PR-style progress.
  - Read-state is keyed by **git blob ID** (file content), so:
    - **reviewing uncommitted work carries over when the agent commits it**, and you never re-read it;
    - it survives the agent amending or rebasing;
    - a file the agent edits again becomes unread, with a "changed since you looked" tag.
  - **What's new** is the first sidebar entry: unread commits and current changes across all repos.
  - First run: commits from the last 24 h are unread; uncommitted work shows as "Current changes".

### 1.4 Hand-off to agents: **v1**, expanded in **v1.1**
- **Why:** the app returns the human to the agent with context, instead of keeping them inside the app.
- **What:**
  - **Copy as prompt (v1):** `@path:line` plus the selected code, formatted the way Claude Code and Codex accept `@path` mentions. Paste it straight into the agent chat.
  - **Open in… (v1):** one click launches your tool *at that worktree's path*. Built-in presets: **Claude Code, Claude Desktop, Codex, T3 Code**, VS Code/Cursor, Windows Terminal, Explorer. These are user-editable command templates with `{path}`, `{branch}`, `{file}` and `{line}`. The tool that created a worktree is offered first. T3 Code's launch mechanism (the `t3code://` protocol or the exe with a path) is still to be verified; see [CONCERNS §3](CONCERNS.md).
  - **Review comments → prompt (v1.1):** select lines, press `A`, and type a note. Notes from several files collect in a tray labelled "3 comments for agent". **Send to…** offers:
    - Copy as prompt (works with every tool);
    - Open in Claude Code with the prompt;
    - Open in Codex with the prompt.
    
    This closes the loop: *agent writes → you review → feedback goes back to the agent*.
  - "Open in T3 Code with the prompt" joins the list once T3's launch mechanism is verified.

### 1.5 AI-first commit: **v1** (user request, 2026-11-30)
- **Why:** the user rarely wants to write commit summaries by hand. Most Git clients put empty text fields first and treat automation as an extra. This app **inverts that**: automatic is the default, and manual writing is the progressive-disclosure path.
- **Default flow:**
  1. The Changes list ends with one primary button: **"✦ Commit 5 files"**, with no text fields shown.
  2. Clicking it sends the included files' diff (plus the last ~10 commit subjects and any `AGENTS.md`/`CLAUDE.md` commit conventions) to the user's **installed agent CLI** (Claude Code `claude -p`, Codex `codex exec`; T3 if it offers a CLI). The CLI writes a summary and a description. Inline progress reads "Writing message…" and can be cancelled.
  3. The app commits immediately. Hooks run normally.
  4. A result toast or row shows the message with **Edit** and **Undo commit**. **Edit** opens the message inline; saving it amends the message only, which is allowed while the commit is HEAD and unpushed.
  5. Optional: **"✦ Commit & push"** as a split-button choice.
- **Progressive disclosure for manual commits:** "Write message myself" (a small link, or `C`) expands the classic summary and description fields. A setting, "Review message before committing", shows the generated message for approval first (off by default).
- **Fallback:** if no agent CLI is detected, the manual fields are the default and the ✦ button explains how to enable it.
- **Rules:** the app makes no model calls of its own and stores no API keys. The CLI runs non-interactively with no tool use (flags to be verified). There is a one-time disclosure naming which tool receives the diff. Large diffs are capped and summarized. No AI attribution trailer by default (a setting).
- Concerns and open questions: [CONCERNS §2](CONCERNS.md).

### 1.6 Agent recognition: **v1** (labels only)
- **Signals:**
  - **Worktree paths:** `<repo>/.claude/worktrees/*`, `~/.codex/worktrees/<hex>/<repo>`, `~/.t3/worktrees/*`.
  - **Branch prefixes:** `claude/`, `worktree-`, `codex/`, `cursor/`, `copilot/`, `t3/`.
  - **Commit trailers:** `Co-Authored-By: Claude`, `Claude-Session`, `Made with Cursor`, …
- **How it's used:**
  - Commits get a ✦ badge, with a tooltip naming the signal.
  - Signals are **display only** and never change behaviour. Agents almost always commit as the human, and trailers are inconsistent: a 26% median per repo here.
  - The signature table ships with each release, plus a local override file for your own conventions.

- **First-class tools:** Claude (Code and Desktop), Codex, and **T3 Code**, the most-used tool on this machine (67 of 91 worktrees). Cursor and Copilot are recognized too.

### 1.7 Coexisting safely with running agents: **v1**
- Background reads never take git locks (`--no-optional-locks`), so the app can't cause the "`index.lock` exists" failures agents hit with other tools.
- Writes happen only on your click. They check for locks first, retry politely, and **never delete lock files**.
- Worktrees an agent has locked (Claude locks running sessions) have destructive actions disabled.
- An in-progress rebase or merge puts the repo in a read-only banner state ("Agent is rebasing").
- Nothing is written into your repos or global git config without an explained opt-in.

### 1.8 Agent hygiene helpers: **v1.1**
- **Worktree cleanup assistant:** lists worktrees that are merged, clean and unlocked (45 merged worktree branches exist here). It shows exactly what would be lost, uses `git worktree remove`, never `--force`, and defers to the owning tool's own cleanup where one exists.
- **Overlap warning:** flags files touched by more than one active worktree of the same repo, before parallel agents collide.
- **"Settled" notification (opt-in):** an OS toast such as "web-app: 12 files changed, settled", sent when an agent stops writing.

### 1.9 Deeper agent integration: **v1.2**
- **`igc` CLI and `igc://` deep links:** `igc open <path>` focuses a worktree. `igc notify --cwd … --event done` lets a **Claude Code `Stop` hook** or **Codex `notify`** mark a worktree "ready for review". The app provides copy-paste hook snippets but never edits agent config itself.
- **Session awareness (opt-in, read-only):** reads `~/.claude/sessions`, Codex's thread list and T3 Code's local state (to be researched) to show "Agent working" and a readable session title. It reads only cwd, status and title; never transcripts or credentials.
- **PR status** via `gh`, if installed (read-only).

### 1.10 Deliberately **out**
Launching or orchestrating agents · built-in chat or terminal · in-app model calls or stored API keys · AI review, diff summaries, risk scores (AI commit messages are the one sanctioned AI feature, and they go through the user's CLI) · transcript or checkpoint viewers · injecting messages into running agent sessions · auto-deleting worktrees · MCP server in v1. An MCP endpoint that lets an agent *pull the human's review notes* is the one idea worth revisiting later, and it fits the hand-off philosophy.

---

## 2. Multi-repo features

| Feature | Status | Notes |
|---|---|---|
| Add 1..n root folders; repos **stream in** as found | v1 | 177 repos in 0.2 s here; no import step |
| Live discovery | v1 | Watches root folders for new or removed repos |
| Submodules | v1 | Read from `.gitmodules` |
| Nested repos inside ignored paths | v1 | Hidden by default; "Scan inside repos" is manual |
| Sidebar | v1 | **Leaning: collapsed icon rail by default** (project tiles, What's new icon, changing/unread dots); expanding it is the progressive-disclosure step. *The category model (Pinned / folder groups / Active-Dormant) is confusing and under review, as is the switcher-first direction ([CONCERNS §1](CONCERNS.md))* |
| Fast repo and worktree switching | v1 | Type-to-filter switchers sorted by agent activity; jump between the last two worktrees; "next changing worktree" (layout per the simplicity review) |
| Two-badge rule | v1 | Priority: Changing › conflict › unread › dirty › ahead/behind |
| Hide repo, remove folder | v1 | — |
| Missing repo | v1 | Greyed state with Locate… / Forget |
| Cross-repo search (commit subjects, file names) | v1.1 | — |

## 3. Reading and reviewing

| Feature | Status | Notes |
|---|---|---|
| Repo tabs: **Changes · History · Files** | v1 | GitHub-Desktop-shaped default |
| Diff viewer | v1 | **Unified is always the default** (user decision); split is opt-in via the diff menu or `S` and remembered once chosen. Word-level changes; syntax highlighting; find; copy |
| Multi-file diff | v1 | One scroll with sticky headers |
| Large or awkward files | v1 | Binary placeholder; image preview; big-file guardrail; "line endings only" notice; generated/lock files collapsed |
| Diff scopes | v1 | `Uncommitted · Branch vs base` |
| History | v1 | Virtualized, unread commits bold, ✦ agent badges |
| Files | v1 | Lazy tree plus read-only viewer at any ref; changed files marked; Ctrl+P go-to-file |
| Blame | later | — |
| Single-lane graph gutter | later | — |
| "Since you looked" interdiff | v1.2 | Opt-in cache only, tracked files only |

## 4. Git actions (optional, but always visible)

| Feature | Status | Notes |
|---|---|---|
| **✦ AI-first commit** | v1 | One button generates the message via the user's agent CLI and commits. Edit or undo afterwards. Manual fields are progressive disclosure (see §1.5) |
| Commit list | v1 | Bottom of Changes; all files included; per-file checkboxes |
| Push / Pull / Fetch | v1 | Header buttons, shown when relevant. Pull is ff-only, with guided rebase. Credentials via Git Credential Manager plus SSH askpass |
| Discard | v1 | Goes to the Recycle Bin |
| Undo last commit | v1 | Only while unpushed |
| Branch switch and create | v1.1 | — |
| Hunk staging, stash, cherry-pick, interactive rebase, conflict editor, LFS/submodule/remote management UI | out / later | — |

## 5. Shell and experience

| Feature | Status | Notes |
|---|---|---|
| Command palette | v1 | Ctrl+K, with Ctrl+Shift+P as an alias; every action with its shortcut shown |
| Keyboard accelerators | v1 | J/K, N/P, V, C, E, Ctrl+P; listed in a `?` sheet; everything also clickable |
| Themes | v1 | Dark / light / system; colorblind diff mode (teal/orange) |
| Responsive | v1 | The sidebar collapses to an icon rail on narrow windows. The diff stays unified at every width unless the user chose split |
| Settings access | v1 | A settings button in the sidebar footer, **visible in both the expanded sidebar and the collapsed rail** (the user leans toward keeping it; to be confirmed in the simplicity review). Also reachable from the palette |
| Settings and onboarding | v1 | Settings view; "Git not installed" onboarding; clear error states |
| Mica / vibrancy window materials | later | — |
| macOS and Linux | later | — |

---

## 6. How to judge a new feature idea

Ask, in order:
1. **Does it help the human see, understand or accept what an agent did?** → candidate.
2. **Does it hand control back to the agent with better context?** → strong candidate.
3. **Does it make the app a place where work happens** (running agents, chatting, editing code, terminals)? → **out**.
4. **Does it need an in-app model call or API key?** → out. Delegate to the user's installed agent CLI instead, as AI commit does.
5. **Would a GitHub Desktop user understand it without a tutorial?** If not, hide it behind the palette.
6. **Does it add another always-visible control?** → justify it against the visual-clutter and cognitive-load criteria ([CONCERNS §1](CONCERNS.md)), or put it in tier 2 (hover/selection) or tier 3 (menus/palette).
