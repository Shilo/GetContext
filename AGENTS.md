# intuitive-git-client: project guide for AI agents

Read this file first. It says what the project is, where it stands, and which decisions are fixed. (`CLAUDE.md` imports this file, so Claude, Codex, T3 Code and other agents all read the same guide.)

## Status (2026-11-30)

- **Research and design are complete. No app code exists yet.** On 2026-11-30 the user **authorized full autonomous implementation** of the entire project. Read **[HANDOFF.md](HANDOFF.md) first**: it is the mandate (orchestrate with sub-agents on GPT Sol 6.2 at medium effort, challenge everything, implement, test on self-made sandbox repos and worktrees, iterate until done) and the summary of everything decided so far.
- **Before any UI is built**, the design must go through a dedicated **simplicity review targeting visual clutter and cognitive load**. The user is concerned the screen shows too many buttons and too much text at once. This is not about information density: dense *content* is fine, competing *chrome* is not ([docs/CONCERNS.md §1](docs/CONCERNS.md)).
- The next engineering step is **Phase 0 spikes** ([docs/PROPOSAL.md §7](docs/PROPOSAL.md), [docs/CONCERNS.md §6](docs/CONCERNS.md)):
  - Rust/Tauri RAM measurement;
  - watcher storm test;
  - diff viewer bake-off (**@pierre/diffs vs CodeMirror 6**, buy by default);
  - streaming discovery;
  - autocrlf blob hashing;
  - AI commit CLI timing;
  - cleanup safety (junction hazard, partial removal, squash detection, sizing, and tool reactions), on throwaway repos only.
- Several user questions are still open ([docs/CONCERNS.md §5](docs/CONCERNS.md)). When working autonomously, use the defaults in [HANDOFF.md §9](HANDOFF.md) and log each one in the PROPOSAL decision log.

## Read in this order

0. [HANDOFF.md](HANDOFF.md): the implementation mandate, product summary, plan, testing mandate and definition of done.
1. [docs/FEATURES.md](docs/FEATURES.md): every feature with v1/v1.1/v1.2 status, the AI-native philosophy, and the test for new ideas.
2. [docs/CONCERNS.md](docs/CONCERNS.md): open concerns (visual clutter / cognitive load, AI commit, T3 Code), risks, unanswered questions, and the to-do backlog.
3. [docs/PROPOSAL.md](docs/PROPOSAL.md) **v0.2**: authoritative decisions on stack, architecture, concurrency rules, error states and roadmap, with a decision log.
4. [docs/design/](docs/design/README.md): the working [mockup.html](docs/design/mockup.html) (a baseline, **not final**; it predates AI-first commit and the simplicity review) and the **archive of past attempts** with screenshots and user feedback.
5. [docs/research/](docs/research/) 01–08: the evidence (07–08 cover stale worktree and branch cleanup). **Where research conflicts with PROPOSAL v0.2 or FEATURES.md, those win.** Docs 02 and 05 have banners listing their superseded parts.
6. [docs/spikes/](docs/spikes/README.md): the read-only benchmark and bundle-size scripts.

**Precedence:** PROPOSAL v0.2 > FEATURES.md > research docs. **Keep FEATURES, PROPOSAL, CONCERNS and this file in sync when scope changes.**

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
- **GitHub Desktop is the model for progressive disclosure.** Its main screen is just repo ▾ · branch ▾ · fetch/push plus the changes and diff. The user wants that calm one-repo-at-a-time focus, but with **very easy, AI-native swapping between all repos and agent worktrees**. The leading candidate is a "switcher-first" layout: repo and worktree switchers sorted by agent activity, with the sidebar optional rather than always on ([CONCERNS.md §1](docs/CONCERNS.md)). It is not yet decided; it is evaluated in the simplicity review.
- **The collapsed icon-rail sidebar should be the default** (project tiles plus a What's new icon); expanding it is the progressive-disclosure step. The current sidebar categories (What's new / Pinned / folder groups / Active-Dormant) are **confusing** and need rethinking. The user stresses that **nothing is concrete yet**: everything needs heavy review and challenge.
- **Unified diff is the default, always**, at every window width. This is the user's own preference, even if many users prefer split: one view is less overload. Split is opt-in only.
- **The settings button stays visible when the sidebar collapses** to the rail (the user's leaning; confirm in the simplicity review).
- **Keep past design attempts.** Archive each mockup (HTML, screenshots, feedback) under [docs/design/archive/](docs/design/README.md) before a new direction replaces it. Never edit an archived attempt.
- **AI-first commit:** one button generates the message (through the user's agent CLI) and commits. Editing comes afterwards; manual message writing is progressive disclosure ([FEATURES.md §1.5](docs/FEATURES.md)).
- **Free up space is a priority feature.** AI development leaves stale worktrees and branches that filled the user's SSD and froze their screen. There is a "Free up space" page for safe cleanup (Finished / Review / Kept tiers, never `--force`, show exactly what is lost), and Step 1 is proposed for v1 ([FEATURES.md §1.8](docs/FEATURES.md), [CONCERNS.md §4b](docs/CONCERNS.md), research 07 and 08). **No delete code before the Phase 0 cleanup safety spikes**, and never on the user's real repos.
- **T3 Code is a first-class tool** alongside Claude and Codex: detection, labels and "Open in T3 Code". It is the most-used agent tool on the user's machine.

## Non-negotiable rules

- **Agent-agnostic, hands-off:**
  - no launching or orchestrating agents;
  - no embedded terminal or chat;
  - **no in-app model calls and no stored API keys**.
  
  AI features (today: commit messages only) run through the user's installed agent CLI (`claude -p`, `codex exec`).
- **Never fight the agents:**
  - every background git read uses `GIT_OPTIONAL_LOCKS=0` / `--no-optional-locks`, `-c gc.auto=0`, `-c maintenance.auto=false`, `-c core.fsmonitor=false`, `-c core.quotepath=off`, and `GIT_TERMINAL_PROMPT=0`;
  - writes happen only on a user click;
  - lock files are never auto-deleted.
- **Never write into user repos or global git config** (`safe.directory`, `fsmonitor`, commit-graph) without an explained opt-in. Store hashes, never copies of file contents.
- **Simplicity first:** a GitHub-Desktop-shaped default (Changes · History · Files), with power features behind the palette. **Every new always-visible control must be justified** against the visual-clutter concern. Follow Nielsen's "aesthetic and minimalist design" and progressive disclosure, and meet the success criteria in CONCERNS §1.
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

- Windows 11, Git 2.56 (`core.autocrlf=true`), Node 25, Bun 1.2. **No Rust toolchain installed yet.**
- T3 Code (Nightly) is installed at `%LOCALAPPDATA%\Programs\t3code\` and registers the `t3code://` protocol. Whether it can open a folder is unverified.
- The user's projects live under `C:\Programming_Files` (about 177 top-level repos, plus many agent worktrees). Treat them as **read-only** during research: never fetch, gc, checkout or change config.
