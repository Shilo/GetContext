# Design spike: docs index

Research and design for a lightweight, AI-era Git client that reviews agent-written code across many repos. No app code exists yet. **To implement the project, start with [../HANDOFF.md](../HANDOFF.md).** The project guide for AI agents is [../AGENTS.md](../AGENTS.md) (`CLAUDE.md` imports it). It covers status, rules, the user's original brief and next steps.

| Doc | What it covers |
|---|---|
| [FEATURES.md](FEATURES.md) | **Start here.** Every feature by status, the AI-native features (including AI-first commit and T3 Code), and how to judge new ideas |
| [CONCERNS.md](CONCERNS.md) | **Open concerns and to-dos:** simplicity review (visual clutter / cognitive load), AI commit, T3 Code, risks, unanswered questions, backlog |
| [PROPOSAL.md](PROPOSAL.md) | **The authoritative decisions (v0.2):** positioning, scope, stack, architecture, concurrency rules, error states, roadmap, risks, decision log |
| [design/](design/README.md) | The working [mockup.html](design/mockup.html) (a baseline, not final) and the **archive** of past attempts with screenshots and user feedback ([v0.2 three-pane](design/archive/2026-11-30-v0.2-three-pane/README.md)) |
| [research/01-competitive-landscape.md](research/01-competitive-landscape.md) | About 25 Git GUIs and AI-era tools, a comparison matrix, gaps, patterns to steal |
| [research/02-ai-workflow.md](research/02-ai-workflow.md) | How Claude Code, Codex, Cursor, T3 and others use git; measured data from this machine. *Partly superseded; see its banner* |
| [research/03-app-shell-and-frontend.md](research/03-app-shell-and-frontend.md) | Tauri vs Electron vs native; web-only feasibility; Svelte; the diff and highlighting stack; bundle sizes; packaging |
| [research/04-git-engine-and-architecture.md](research/04-git-engine-and-architecture.md) | git CLI vs gix vs libgit2; repo discovery; refresh; agent concurrency safety; IPC; benchmarks on 500 local repos |
| [research/05-ux-and-visual-design.md](research/05-ux-and-visual-design.md) | Information architecture, flows, keyboard model, OKLCH tokens, wireframes. *Partly superseded; see its banner* |
| [research/06-challenge-review.md](research/06-challenge-review.md) | Adversarial review that produced proposal v0.2 |
| [research/07-stale-worktrees-and-branches-cleanup.md](research/07-stale-worktrees-and-branches-cleanup.md) | Why AI development leaks worktrees and branches; each tool's cleanup and its bugs; squash-merge detection; the safety model; the "Free up space" page design |
| [research/08-cleanup-disk-spike-results.md](research/08-cleanup-disk-spike-results.md) | Read-only measurements of worktree disk usage, safety tiers and stale branches on this machine |
| [spikes/](spikes/README.md) | Read-only benchmark and bundle-size scripts behind the numbers |

**Precedence:** where docs disagree, PROPOSAL v0.2 wins over FEATURES.md, which wins over the research docs. Keep FEATURES, PROPOSAL, CONCERNS and AGENTS.md in sync when scope changes.
