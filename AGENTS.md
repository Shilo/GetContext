# intuitive-git-client: project guide for AI agents

Read this file first. It says what the project is, where it stands, and which decisions are fixed. (`CLAUDE.md` imports this file, so Claude, Codex, T3 Code and other agents all read the same guide.)

## Status (2026-12-12)

- **[Less text across the workspace](docs/design/QUIETER-SCREENS.md)** applies the owner's feedback on familiar controls beyond Review and Commit. Keep routine instructions near the interaction. Retain keyboard and touch cues, checkout identity, write scope and warnings. [Before and after](docs/design/QUIETER-SCREENS.md#same-fixtures-before-and-after).

- [Free up space](docs/design/CLEANUP.md) opens directly from **Cleanup** beside Settings in the sidebar or above Settings on the rail. Keep Settings and Ctrl+K access. Keep Select all for one or more eligible results in a group. Protect folders with pending feedback and pause Recent work checks during the scan. See the [follow-up safety and usability review](docs/research/15-cleanup-review.md), [agent lifecycle research](docs/research/14-agent-cleanup.md), the [three safety studies](docs/spikes/cleanup/README.md), [verification](docs/STATUS.md) and [remaining limits](docs/CONCERNS.md#4b-free-up-space). The former inventory-only view and earlier tier mockups are historical.

- **[Review actions](docs/design/REVIEW-ACTIONS.md)** is current. Use the arrows on Review and Commit for their menus. Keep the file list on Review and Browse repo for the full tree. Familiar controls should speak for themselves. Put extra explanations in tooltips, accessible names and menus. Keep the scope of immediate writes visible. Choosing a subset of multiple paths starts empty. Mixed staged and working versions require a preview before drafting or committing. Skip wait expires on the next save, checkout switch or commit. [Expert reviews and evidence](docs/research/17-review-actions.md) explain the choices.

- **[Simpler review](docs/design/QUIET-REVIEW.md)** established the control budget. Keep the active Review tab as the entry to the file list, progress and reading actions. The desktop default now has 13 persistent buttons including the commit split and the workspace Cleanup shortcut, or 11 with the rail. Keep both sidebar filters and show one file count per row. [Usability research](docs/research/16-review-clutter.md) and [checks](docs/STATUS.md) record the limits.

- **[Worktree reader](docs/design/WORKTREE-READER.md)** established the two columns. Keep the work list full height, the searchable file overview above the diff and the margin for feedback. See [layout research](docs/research/15-review-layout.md), [visual system](DESIGN.md) and [Windows comparison](docs/STATUS.md).

- **[Return to review](docs/design/RETURN-TO-REVIEW.md)** updates the workflow audit. One repository and branch control opens checkout search. Keep feedback discoverable across both filters and restore unfinished reading per checkout. Review and copying notes take visual precedence while one-click committing remains available. [Research](docs/research/14-interrupted-review.md) and [checks](docs/STATUS.md) cover scope and remaining gates.

- The [workflow audit](docs/design/WORKFLOW-AUDIT.md) updates the [first pass](docs/design/PARALLEL-REVIEW.md). More than eight unread files start folded. Changed files can be revisited. Failed summaries remain visible. Draft exactly the selected version against HEAD and keep every asynchronous result with its checkout. [Evidence](docs/research/13-ai-workflow-audit.md) and [Windows verification](docs/STATUS.md#workflow-audit-december-12-2026) record the decisions, budgets and open checks.

- **[Parallel review](docs/design/PARALLEL-REVIEW.md)** updates the implemented One page layout. Recent work separates unread folders from all uncommitted folders. Ctrl+P searches checkouts and Ctrl+Shift+J moves to the next recent review outside the write window. The review overview shares space with notes. Selected-file drafting reuses the prepared commit and always waits for confirmation in that form. [Research](docs/research/12-parallel-review.md) and [verification](docs/STATUS.md) supersede older mockup details.

- **All five work-first redesign steps are merged on `main`.** The [audit](docs/STATUS.md#work-first-redesign-audit-on-main) records fresh verification and open gates. A first push now asks before saving an upstream in local Git config. [The clutter recommendation](docs/design/redesign/CLUTTER.md) is implemented for file actions. Participant validation remains open.
- **Native Claude and GitHub verification passed on private fixtures.** The manual pull request form also offers Generate title and description when Claude Code is available. **AI routes (2026-12-11, merged on `main`):** Settings › AI picks the writer (Claude Code subscription or Anthropic key, Codex ChatGPT plan or OpenAI key, OpenCode with a chosen model, or the DeepSeek or OpenAI API) and the reviewer (Claude Code or OpenCode). Each route names who receives the text and who pays, and none falls back to another. Keys live only in Windows Credential Manager ([decision record](docs/spikes/ai-commit/MODULAR-AI.md)). The [native follow-up](docs/STATUS.md#native-windows-follow-up) records what ran.

- **The native Windows app is in integration and hardening.** Read **[HANDOFF.md](HANDOFF.md) first** for the mandate, then [STATUS.md](docs/STATUS.md) for implementation and release gates.
- The [simplicity review](docs/design/SIMPLICITY.md) selected one `repo · branch` picker, a collapsed rail, visible Open in, and a unified diff. The handoff prototype is frozen in the archive. The work-first redesign supersedes that layout. First-time participant testing remains open.
- [Clone repository](docs/design/CLONE.md) is available from the empty workspace and command palette on Windows.
- The [Phase 0 spikes](docs/spikes/README.md) selected Tauri 2.13 and Pierre as the diff integration candidate. Windows watch, AI commit, T3 hand-off and cleanup still have production verification gates in [STATUS.md](docs/STATUS.md).
- The owner approved [One page](docs/design/REDESIGN.md) on 2026-12-10. The [original prototype](docs/design/redesign/ui/index.html) records that decision. Later changes follow [PROPOSAL §10](docs/PROPOSAL.md), including the AI route choices and the review update.
- The autonomous defaults from [HANDOFF.md §9](HANDOFF.md) are recorded in [CONCERNS §5](docs/CONCERNS.md) and the [PROPOSAL decision log](docs/PROPOSAL.md).

## Read in this order

0. [HANDOFF.md](HANDOFF.md): the implementation mandate, product summary, plan, testing mandate and definition of done. Then [TODO.md](TODO.md): the one list of what is left and the open concerns; add new items there first.
1. [docs/FEATURES.md](docs/FEATURES.md): every feature with v1/v1.1/v1.2 status, the AI-native philosophy, and the test for new ideas.
2. [docs/CONCERNS.md](docs/CONCERNS.md): open concerns (visual clutter / cognitive load, AI commit, the redesign's pull requests and AI review, T3 Code), risks, unanswered questions, and the to-do backlog.
3. [docs/PROPOSAL.md](docs/PROPOSAL.md) **v0.2**: authoritative decisions on stack, architecture, concurrency rules, error states and roadmap, with a decision log.
4. [docs/design/](docs/design/README.md): the [approved redesign](docs/design/REDESIGN.md) and its working prototype, the simplicity review, and the **archive of past attempts** with screenshots and user feedback.
5. [docs/research/](docs/research/) 01–10: the evidence (07–08 cover stale worktree and branch cleanup, 10 the redesign). **Where research conflicts with PROPOSAL v0.2 or FEATURES.md, those win.** Docs 02 and 05 have banners listing their superseded parts.
   - [11](docs/research/11-remote-environments.md) (2026-12-10): repositories on remote machines (SSH, T3 Code environments). Possible over plain SSH; **deferred indefinitely by the owner on 2026-12-10**. Do not plan or build it; §9 says how to revive it ([CONCERNS §2c](docs/CONCERNS.md)).
6. [docs/spikes/](docs/spikes/README.md): the read-only benchmark and bundle-size scripts.

**Precedence:** PROPOSAL v0.2 (as amended 2026-12-10) > FEATURES.md > research docs. HANDOFF.md predates the redesign: where it describes the older layout or lists AI review as out, PROPOSAL and FEATURES win. **Keep FEATURES, PROPOSAL, CONCERNS and this file in sync when scope changes.**

## The user's original brief (verbatim)

> I want to make an intuitive Git client application that is maybe web-based using Svelte Framework, Vite and Tauri? I don't know what's possible to have web-based Git client, or if it should be entirely native.
>
> However, the issue I'm having is now that the development industry has moved to AI development. All coding has moved into AI chat sessions as well as all commits are most commits are AI commits. So a lot of stuff regarding the Git clients are no longer very necessary. So having a large scale application like Git Kraken to manage files and create manual commits or any of the other fully functionality features that they have is no longer necessary
>
> My goal is to create a fully intuitive Git client that's similar goal to GitHub desktop client where it's intuitive and simplicity first. However, it should be extremely lightweight and easy to use and also work intuitively with AI development. Right now, due to AI development, there is now multiple projects being worked on at once. So, it's important that the Git clients allow managing and viewing the history and files of multiple Git projects
>
> Currently I've been using VS Code to read the contents of files as well as reading the diffs of each commits, and that's my process of reviewing the changes from AI, but this isn't very intuitive. For one thing, VS Code is very high demand on the system in many aspects, so I want to have a lightweight system that's not heavily file viewer focused, but also have integrated file viewing as well as integrated viewing of the git history, as well as optional staging and git committing and pushing and pulling or anything else of that sort. But the primary focus should be on working intuitively and complementary with AI development tools like Claude Desktop and Codex Desktop.
>
> The major goals are:
> * simplicity first
> * lightweight
> * works along side the new AI development tooling and standards
> * works with multiple git repositories
> * maybe even intuitively lists all repositories progressively from a parent folder or multiple parent folders. Because clients such as GitHub Desktop and Git Kraken require you to import each individual repository, which is not very intuitive and requires a lot more setup
>
> The design must be simplicity first, intuitive and modern, with a very modern and pretty dark and light mode

## Feedback the user gave after the spike

- They **love the AI-native direction**: agent worktrees as first-class citizens, and **handing off to the agent** instead of the app doing its own thing.
- **The app must stay part of the AI development experience, not become its own workflow.** Use the test in [FEATURES.md §6](docs/FEATURES.md) for every new idea.
- **Too much on screen at once (visual clutter / cognitive load) is a real concern.** Simplicity first, but without losing functionality. It must be challenged and reviewed; this has not been solved yet ([CONCERNS.md §1](docs/CONCERNS.md)).
- **GitHub Desktop is the model for progressive disclosure.** Its main screen is just repo ▾ · branch ▾ · fetch/push plus the changes and diff. The user wants that calm one-repo-at-a-time focus, but with **very easy, AI-native swapping between all repos and agent worktrees**. The leading candidate is a "switcher-first" layout: repo and worktree switchers sorted by agent activity, with the sidebar optional rather than always on ([CONCERNS.md §1](docs/CONCERNS.md)). It was evaluated in the simplicity review, and the approved redesign keeps the `repo ▾ · branch ▾` header beside a Recent work list.
- **The collapsed icon-rail sidebar should be the default** (project tiles plus a What's new icon); expanding it is the progressive-disclosure step. The current sidebar categories (What's new / Pinned / folder groups / Active-Dormant) are **confusing** and need rethinking. The user stresses that **nothing is concrete yet**: everything needs heavy review and challenge. **Changed 2026-12-10:** the owner approved the sidebar open on first run and then as they left it, with one list, Recent work, in place of the four categories.
- **Unified diff is the default, always**, at every window width. This is the user's own preference, even if many users prefer split: one view is less overload. Split is opt-in only.
- **The settings button stays visible when the sidebar collapses** to the rail (the user's leaning; confirm in the simplicity review).
- **Keep past design attempts.** Archive each mockup (HTML, screenshots, feedback) under [docs/design/archive/](docs/design/README.md) before a new direction replaces it. Never edit an archived attempt.
- **AI-first commit:** one button generates the message (through the user's agent CLI) and commits. Editing comes afterwards; manual message writing is progressive disclosure ([FEATURES.md §1.5](docs/FEATURES.md)).
- **Free up space is a priority feature.** Scan on request. Keep selections empty, review exact paths, recheck native proofs on confirmation and record outcomes. Compress eligible ignored build files in place. Protect managed and uncertain folders from removal. Never use forced or recursive cleanup. Test only on disposable projects. See [FEATURES §1.8](docs/FEATURES.md#18-free-up-space-on-windows).
- **T3 Code is a first-class tool** alongside Claude and Codex: detection, labels and "Open in T3 Code". It is the most-used agent tool on the user's machine.

## Decisions the owner made on 2026-12-10

In their words: "i approve of everything you recommend", then "build layout A with your work-first AI-first design". The steer behind it: "everything AI first while allowing the user to review AI commits and unstaged changes".

- **Work first.** The app opens on Recent work across all repos, grouped by repository. One continuous Review per piece of work, with the tabs Review · History · Browse repo.
- **AI-first Git actions, always on a click.** One next-step button: commit, then pull request (through `gh`), then its status. Review findings and a reading order on request. All of it through the user's agent CLI. **Nothing commits, pushes or opens a pull request without a click.**
- **The next step waits after a file change**. Skip wait reveals the options without committing.
- **Only dark and light.** The UI is layout A in [docs/design/redesign/ui/](docs/design/redesign/ui/index.html).
- **When showing design options:** one side-by-side sheet, one thing varied at a time, both themes, and one recommendation.

## Non-negotiable rules

- **Agent-agnostic, hands-off:**
  - no launching or orchestrating agents;
  - no embedded terminal or chat;
  - **AI runs only on a click, through the route the user chose in Settings › AI**, with no fallback to another tool, model or account.
  - **API keys only in Windows Credential Manager**, never in the app database, logs, command lines or prompts. Prefer the provider tool's own sign-in.
  
  AI features (commit messages, pull request text, review findings, a reading order) run through the user's installed agent CLI (`claude -p`, `codex exec`, `opencode run`) or, for drafts only, a direct OpenAI-compatible API call (DeepSeek, OpenAI). Changed with the owner's request of 2026-12-11; see the [decision record](docs/spikes/ai-commit/MODULAR-AI.md). Pull requests go through `gh`.
- **Never fight the agents:**
  - every background git read uses `GIT_OPTIONAL_LOCKS=0` / `--no-optional-locks`, `-c gc.auto=0`, `-c maintenance.auto=false`, `-c core.fsmonitor=false`, `-c core.quotepath=off`, and `GIT_TERMINAL_PROMPT=0`;
  - writes happen only on a user click;
  - lock files are never auto-deleted.
- **Never write into user repos or global git config** (`safe.directory`, `fsmonitor`, commit-graph) without an explained opt-in. Store hashes, never copies of file contents.
- **Simplicity first:** a familiar default (`repo · branch ▾` over Review · History · Files), with power features behind the palette. **Every new always-visible control must be justified** against the visual-clutter concern. Follow Nielsen's "aesthetic and minimalist design" and progressive disclosure, and meet the success criteria in CONCERNS §1.
- **Stack** (PROPOSAL §4):
  - Tauri 2 with a thin Rust core;
  - Svelte 5 (runes) + plain Vite + TypeScript, **no SvelteKit**;
  - git CLI engine in v1 (gix is a later optimization);
  - SQLite for state;
  - a bought diff viewer;
  - Shiki JS engine in a worker;
  - **no Monaco**.
- Windows 11 is the primary platform. macOS and Linux come later.

## Environment notes

- Windows 11, Git 2.56 (`core.autocrlf=true`), Node 25, Bun 1.2, Rust 1.100.1 MSVC, Visual Studio Community 2026 C++ tools, and Windows SDK 10.0.26100.0.
- T3 Code (Nightly) is installed at `%LOCALAPPDATA%\Programs\t3code\` and registers the `t3code://` protocol. A shell launch through its bundled CLI previously reached a disposable folder. Native app-button verification is pending.
- The user's projects live under `C:\Programming_Files` (about 177 top-level repos, plus many agent worktrees). Treat them as **read-only** during research: never fetch, gc, checkout or change config.
